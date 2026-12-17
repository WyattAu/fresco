//! Bounded shaping cache over any [`TextEngine`] (REQ-T6).
//!
//! Retained-mode UI re-shapes the same label strings every frame; the
//! cache turns repeats into keyed lookups and is invisible by
//! contract: the cached result is byte-identical to the engine's
//! (oracle `cache_is_invisible_cold_vs_warm`). One generic bounded
//! LRU ([`ShapingCache`]) serves both [`TextEngine`] paths through
//! [`CachedTextEngine`]: layout queries and shape queries cache
//! independently, because the two paths' relationship is a backend
//! property, not a trait property (the fake engine's layout applies
//! its default spacing; the Parley backend ignores spacing). Sharing
//! entries across paths would leak one path's answer into the other.
//!
//! The replacement policy is the atlas's deterministic clock LRU
//! (REQ-T4's shape). Query identity is keyed by bit pattern: identical
//! queries produce identical bits, and the cache contract
//! (invisible, byte-equal) has no notion of numeric tolerance. Letter
//! spacing is part of the shape key even where a backend ignores it
//! (the Parley backend does, the 0.3.x fidelity gap): the cache must
//! not collide distinct queries.

use std::collections::HashMap;

use crate::{FontId, LayoutQuery, LayoutResult, ShapeQuery, ShapeResult, TextEngine};

/// Default capacity: entries, not bytes (one entry = one label's
/// glyph run; widget labels are short).
pub const DEFAULT_CAPACITY: usize = 256;

/// Layout query identity (fully owned).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct LayoutKey {
    text: Box<str>,
    font: FontId,
    px_bits: u64,
    /// `None` is `u64::MAX` (never an `f64::to_bits` value).
    max_width_bits: u64,
    line_height_bits: u64,
}

impl LayoutKey {
    fn of(query: &LayoutQuery<'_>) -> Self {
        LayoutKey {
            text: Box::from(query.text),
            font: query.font,
            px_bits: query.px_size.to_bits(),
            max_width_bits: query.max_width.map_or(u64::MAX, |w| w.to_bits()),
            line_height_bits: query.line_height.to_bits(),
        }
    }
}

/// Shape query identity (fully owned).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct ShapeKey {
    text: Box<str>,
    font: FontId,
    px_bits: u64,
    /// Part of the key even for backends that ignore spacing.
    spacing_bits: u64,
}

impl ShapeKey {
    fn of(query: &ShapeQuery<'_>) -> Self {
        ShapeKey {
            text: Box::from(query.text),
            font: query.font,
            px_bits: query.px_size.to_bits(),
            spacing_bits: query.letter_spacing.to_bits(),
        }
    }
}

#[derive(Debug)]
struct Slot<K, V> {
    key: K,
    value: V,
    last_used: u64,
}

/// Bounded LRU cache keyed by an owned query identity.
///
/// Deterministic clock LRU (the atlas's policy): a monotonically
/// increasing tick stamps every hit; eviction scans for the minimum.
/// Values clone out, which is cheap relative to shaping.
#[derive(Debug)]
pub struct ShapingCache<K, V> {
    slots: Vec<Option<Slot<K, V>>>,
    index: HashMap<K, usize>,
    free: Vec<usize>,
    clock: u64,
    capacity: usize,
    hits: u64,
    misses: u64,
    evictions: u64,
}

impl<K: Clone + Eq + std::hash::Hash, V: Clone> ShapingCache<K, V> {
    /// Snapshot of the current statistics.
    #[must_use]
    pub fn stats(&self) -> CacheStats {
        CacheStats {
            hits: self.hits,
            misses: self.misses,
            evictions: self.evictions,
            entries: self.index.len(),
            hit_rate: self.hit_rate(),
        }
    }

    /// New cache with the default capacity.
    #[must_use]
    pub fn new() -> Self {
        Self::with_capacity(DEFAULT_CAPACITY)
    }

    /// New cache holding at most `capacity` entries.
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        ShapingCache {
            slots: Vec::new(),
            index: HashMap::new(),
            free: Vec::new(),
            clock: 0,
            capacity,
            hits: 0,
            misses: 0,
            evictions: 0,
        }
    }

    /// Cached entry count.
    #[must_use]
    pub fn len(&self) -> usize {
        self.index.len()
    }

    /// True when nothing is cached.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.index.is_empty()
    }

    /// Cache hits since construction.
    #[must_use]
    pub const fn hits(&self) -> u64 {
        self.hits
    }

    /// Cache misses since construction.
    #[must_use]
    pub const fn misses(&self) -> u64 {
        self.misses
    }

    /// Evictions since construction.
    #[must_use]
    pub const fn evictions(&self) -> u64 {
        self.evictions
    }

    /// Hit rate over all queries; `None` before the first query.
    #[must_use]
    pub fn hit_rate(&self) -> Option<f64> {
        let total = self.hits + self.misses;
        if total == 0 {
            None
        } else {
            Some(
                f64::from(u32::try_from(self.hits).unwrap_or(u32::MAX))
                    / f64::from(u32::try_from(total).unwrap_or(u32::MAX)),
            )
        }
    }

    /// Drop every entry; counters survive (they back the evidence).
    pub fn flush(&mut self) {
        self.index.clear();
        self.slots.clear();
        self.free.clear();
    }

    /// Answer from cache, or compute through `compute` and store.
    pub fn get_or_insert_with<F: FnOnce() -> V>(&mut self, key: K, compute: F) -> V {
        if let Some(&slot_id) = self.index.get(&key) {
            self.clock += 1;
            self.hits += 1;
            let mut value = None;
            if let Some(slot) = self.slots.get_mut(slot_id)
                && let Some(entry) = slot.as_mut()
            {
                entry.last_used = self.clock;
                value = Some(entry.value.clone());
            }
            return match value {
                Some(v) => v,
                None => compute(),
            };
        }
        self.misses += 1;
        let value = compute();
        self.insert(key, value.clone());
        value
    }

    /// Remove the least-recently-used slot and return its id.
    fn take_lru_slot(&mut self) -> Option<usize> {
        let mut lru_tick = u64::MAX;
        let mut victim = None;
        for (id, slot) in self.slots.iter().enumerate() {
            if let Some(entry) = slot
                && entry.last_used <= lru_tick
            {
                lru_tick = entry.last_used;
                victim = Some(id);
            }
        }
        victim.inspect(|&id| {
            if let Some(Some(entry)) = self.slots.get(id) {
                self.index.remove(&entry.key);
            }
            self.evictions += 1;
        })
    }

    /// Store a value under an absent key.
    fn insert(&mut self, key: K, value: V) {
        if self.capacity == 0 {
            return;
        }
        let evicted = if self.index.len() >= self.capacity {
            self.take_lru_slot()
        } else {
            None
        };
        let slot_id = match evicted.or_else(|| self.free.pop()) {
            Some(id) => id,
            None => {
                self.slots.push(None);
                self.slots.len().wrapping_sub(1)
            }
        };
        self.clock += 1;
        let slot = Slot {
            key: key.clone(),
            value,
            last_used: self.clock,
        };
        if let Some(target) = self.slots.get_mut(slot_id) {
            *target = Some(slot);
        }
        self.index.insert(key, slot_id);
    }
}

impl<K: Clone + Eq + std::hash::Hash, V: Clone> Default for ShapingCache<K, V> {
    fn default() -> Self {
        Self::new()
    }
}

/// Aggregate cache statistics for one path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CacheStats {
    /// Cache hits since construction.
    pub hits: u64,
    /// Cache misses since construction.
    pub misses: u64,
    /// Evictions since construction.
    pub evictions: u64,
    /// Entries currently held.
    pub entries: usize,
    /// Hit rate over all queries; `None` before the first query.
    pub hit_rate: Option<f64>,
}

/// A [`TextEngine`] wrapped in per-path [`ShapingCache`] instances:
/// identical queries are answered from cache, everything else
/// delegates untouched.
#[derive(Debug)]
pub struct CachedTextEngine<E> {
    engine: E,
    layout_cache: ShapingCache<LayoutKey, LayoutResult>,
    shape_cache: ShapingCache<ShapeKey, ShapeResult>,
}

impl<E> CachedTextEngine<E> {
    /// Wrap `engine` with the default cache capacities.
    #[must_use]
    pub fn new(engine: E) -> Self {
        Self::with_capacity(engine, DEFAULT_CAPACITY)
    }

    /// Wrap `engine` with an explicit cache capacity (both paths).
    #[must_use]
    pub fn with_capacity(engine: E, capacity: usize) -> Self {
        CachedTextEngine {
            engine,
            layout_cache: ShapingCache::with_capacity(capacity),
            shape_cache: ShapingCache::with_capacity(capacity),
        }
    }

    /// Layout-path cache statistics.
    #[must_use]
    pub fn layout_stats(&self) -> CacheStats {
        self.layout_cache.stats()
    }

    /// Shape-path cache statistics.
    #[must_use]
    pub fn shape_stats(&self) -> CacheStats {
        self.shape_cache.stats()
    }

    /// Flush both paths' caches; counters survive.
    pub fn flush(&mut self) {
        self.layout_cache.flush();
        self.shape_cache.flush();
    }

    /// Unwrap the underlying engine (caches discarded).
    #[must_use]
    pub fn into_inner(self) -> E {
        self.engine
    }
}

impl<E: TextEngine> TextEngine for CachedTextEngine<E> {
    fn shape(&mut self, query: &ShapeQuery<'_>) -> ShapeResult {
        let engine = &mut self.engine;
        self.shape_cache
            .get_or_insert_with(ShapeKey::of(query), || engine.shape(query))
    }

    fn layout(&mut self, query: &LayoutQuery<'_>) -> LayoutResult {
        let engine = &mut self.engine;
        self.layout_cache
            .get_or_insert_with(LayoutKey::of(query), || engine.layout(query))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::FakeEngine;

    fn layout_query(text: &str, px_size: f64) -> LayoutQuery<'_> {
        LayoutQuery {
            text,
            font: FontId(0),
            px_size,
            max_width: None,
            line_height: px_size * 1.2,
        }
    }

    fn shape_query(text: &str, px_size: f64, spacing: f64) -> ShapeQuery<'_> {
        ShapeQuery {
            text,
            font: FontId(0),
            px_size,
            letter_spacing: spacing,
        }
    }

    /// Oracle (REQ-T6): the cache is invisible. Cold results equal the
    /// bare engine's byte for byte, warm repeats equal the cold
    /// results, and the two paths count independently.
    #[test]
    fn cache_is_invisible_cold_vs_warm() {
        let mut bare = FakeEngine {
            default_spacing: 0.0,
        };
        let mut cached = CachedTextEngine::new(FakeEngine {
            default_spacing: 0.0,
        });
        let texts = ["fps 60.4", "paddle", "ball 23 of 24"];
        for text in texts {
            let cold = cached.layout(&layout_query(text, 16.0));
            let direct = bare.layout(&layout_query(text, 16.0));
            assert_eq!(cold, direct, "cold layout matches the engine");
            let warm = cached.layout(&layout_query(text, 16.0));
            assert_eq!(warm, cold, "warm layout is byte-identical");

            let cold_shape = cached.shape(&shape_query(text, 16.0, 0.0));
            let direct_shape = bare.shape(&shape_query(text, 16.0, 0.0));
            assert_eq!(cold_shape, direct_shape, "cold shape matches");
            let warm_shape = cached.shape(&shape_query(text, 16.0, 0.0));
            assert_eq!(warm_shape, cold_shape, "warm shape is byte-identical");
        }
        assert_eq!(cached.layout_stats().misses, 3, "three layouts miss");
        assert_eq!(cached.layout_stats().hits, 3, "three layout repeats hit");
        assert_eq!(cached.shape_stats().misses, 3, "three shapes miss");
        assert_eq!(cached.shape_stats().hits, 3, "three shape repeats hit");
    }

    /// The two paths cache independently: a shape query never answers
    /// a layout query, and each path's first query is a miss.
    #[test]
    fn shape_and_layout_cache_independently() {
        let mut engine = CachedTextEngine::new(FakeEngine {
            default_spacing: 0.0,
        });
        let shaped = engine.shape(&shape_query("shared", 14.0, 0.0));
        let laid = engine.layout(&layout_query("shared", 14.0));
        assert_eq!(engine.shape_stats().misses, 1, "shape missed");
        assert_eq!(engine.layout_stats().misses, 1, "layout missed");
        assert_eq!(engine.shape_stats().hits, 0);
        assert_eq!(engine.layout_stats().hits, 0);
        assert_eq!(
            shaped.width,
            laid.lines.first().map_or(0.0, |l| l.width),
            "both paths agree on width for the same text"
        );
    }

    /// Distinct parameters never collide: size and spacing are shape
    /// key material even where a backend would ignore them.
    #[test]
    fn distinct_params_are_distinct_entries() {
        let mut engine = CachedTextEngine::new(FakeEngine {
            default_spacing: 0.0,
        });
        engine.shape(&shape_query("ab", 16.0, 0.0));
        engine.shape(&shape_query("ab", 14.0, 0.0));
        engine.shape(&shape_query("ab", 16.0, 2.0));
        assert_eq!(engine.shape_stats().misses, 3, "no false sharing");
        assert_eq!(engine.shape_stats().entries, 3);
    }

    /// The bound evicts the least-recently-used entry, and eviction
    /// never changes answers (the cache stays invisible under churn).
    #[test]
    fn capacity_evicts_lru_and_stays_invisible() {
        let mut engine = CachedTextEngine::with_capacity(
            FakeEngine {
                default_spacing: 0.0,
            },
            2,
        );
        let a = engine.layout(&layout_query("alpha", 16.0));
        let b = engine.layout(&layout_query("beta", 16.0));
        // Refresh alpha: beta becomes the victim.
        let _again = engine.layout(&layout_query("alpha", 16.0));
        let c = engine.layout(&layout_query("gamma", 16.0));
        assert_eq!(engine.layout_stats().evictions, 1, "one eviction");
        // Beta was the victim: a fresh miss recomputes the same bytes.
        let b_again = engine.layout(&layout_query("beta", 16.0));
        assert_eq!(b_again, b, "evicted entry recomputes identically");
        let a_again = engine.layout(&layout_query("alpha", 16.0));
        assert_eq!(a_again, a, "refreshed entry survives");
        assert_eq!(c, engine.layout(&layout_query("gamma", 16.0)));
    }

    /// Flush clears entries but keeps counters (they back evidence).
    #[test]
    fn flush_clears_entries_keeps_counters() {
        let mut engine = CachedTextEngine::new(FakeEngine {
            default_spacing: 0.0,
        });
        engine.layout(&layout_query("one", 16.0));
        engine.layout(&layout_query("one", 16.0));
        assert!(engine.layout_stats().hit_rate.is_some());
        engine.flush();
        assert!(engine.layout_stats().entries == 0);
        assert!(engine.shape_stats().entries == 0);
        assert_eq!(engine.layout_stats().hits, 1, "counters survive");
        let _ = engine.layout(&layout_query("one", 16.0));
        assert_eq!(engine.layout_stats().misses, 2, "flushed entry re-misses");
    }
}
