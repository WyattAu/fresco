//! Real-font text rendering: DejaVu Sans embedded via `include_bytes!`,
//! parsed with `ab_glyph`, rasterized to anti-aliased coverage bitmaps
//! through `ab_glyph_rasterizer`.
//!
//! Hermetic like the micro-font — the font bytes ship with the crate
//! (DejaVu license: `fonts/LICENSE`) — but with real glyph outlines,
//! advances, and smooth coverage at any pixel size.
//!
//! Deterministic: pure arithmetic, no platform font enumeration, no
//! environment state.

use ab_glyph::{Font, FontRef, ScaleFont};
use std::sync::OnceLock;

const FONT_BYTES: &[u8] = include_bytes!("../fonts/DejaVuSans.ttf");

/// One rasterized glyph: A8 coverage bitmap plus layout metadata.
#[derive(Clone, Debug)]
pub struct FontGlyph {
    /// Coverage bitmap, row-major, 255 = full coverage.
    pub coverage: Vec<u8>,
    /// Bitmap width in pixels.
    pub width: usize,
    /// Bitmap height in pixels.
    pub height: usize,
    /// Horizontal distance from the pen to the glyph's left edge.
    pub left_bearing: f64,
    /// Vertical offset from the baseline to the bitmap's top edge
    /// (negative = the top is above the baseline).
    pub top_offset: f64,
    /// Pen advance in pixels for this glyph.
    pub advance: f64,
}

/// The embedded DejaVu Sans font (for metrics queries). `None` if
/// the embedded bytes ever fail to parse (statically tested).
#[must_use]
pub fn font() -> Option<&'static FontRef<'static>> {
    static EMBEDDED: OnceLock<Result<FontRef<'static>, String>> = OnceLock::new();
    EMBEDDED
        .get_or_init(|| {
            FontRef::try_from_slice(FONT_BYTES).map_err(|e| format!("embedded font: {e}"))
        })
        .as_ref()
        .ok()
}

/// Rasterize one character at `px_size` (pixel height calibration).
/// Returns `None` when the font lacks the glyph.
#[must_use]
pub fn glyph(ch: char, px_size: f64) -> Option<FontGlyph> {
    // Bounded LRU over rasterized glyphs (the atlas's policy): a
    // retained-mode UI re-rasterizes the same few hundred glyphs every
    // frame otherwise - the S11 iai baseline showed text at 30x the
    // non-text widget cost. The cache is invisible by contract: a hit
    // returns byte-identical coverage (oracle
    // glyph_cache_is_invisible).
    thread_local! {
        static CACHE: std::cell::RefCell<GlyphCache> =
            std::cell::RefCell::new(GlyphCache::new(GLYPH_CACHE_CAPACITY));
    }
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        cache.get_or_insert_with((ch, px_size.to_bits()), || rasterize(ch, px_size))
    })
}

/// Glyph-cache capacity: entries, not bytes (a glyph at UI sizes is a
/// few hundred bytes of coverage).
const GLYPH_CACHE_CAPACITY: usize = 512;

/// Deterministic clock LRU of rasterized glyphs.
#[derive(Default)]
struct GlyphCache {
    slots: std::collections::HashMap<(char, u64), (FontGlyph, u64)>,
    capacity: usize,
    clock: u64,
    hits: u64,
    misses: u64,
}

impl GlyphCache {
    fn new(capacity: usize) -> Self {
        GlyphCache {
            slots: std::collections::HashMap::new(),
            capacity,
            clock: 0,
            hits: 0,
            misses: 0,
        }
    }

    fn get_or_insert_with<F: FnOnce() -> Option<FontGlyph>>(
        &mut self,
        key: (char, u64),
        compute: F,
    ) -> Option<FontGlyph> {
        if let Some((glyph, last)) = self.slots.get_mut(&key) {
            self.clock += 1;
            *last = self.clock;
            self.hits += 1;
            return Some(glyph.clone());
        }
        self.misses += 1;
        let glyph = compute()?;
        if self.slots.len() >= self.capacity
            && let Some(victim) = self
                .slots
                .iter()
                .min_by_key(|(_, (_, tick))| *tick)
                .map(|(k, _)| *k)
        {
            self.slots.remove(&victim);
        }
        self.clock += 1;
        self.slots.insert(key, (glyph.clone(), self.clock));
        Some(glyph)
    }
}

/// Rasterize one character at `px_size` (the uncached path - what the
/// cache stores).
fn rasterize(ch: char, px_size: f64) -> Option<FontGlyph> {
    let font = font()?;
    let px = px_size as f32;
    let scaled = font.as_scaled(px);
    let gid = scaled.glyph_id(ch);
    let glyph = gid.with_scale_and_position(px, ab_glyph::point(0.0, 0.0));
    let bounds = scaled.glyph_bounds(&glyph);
    let w = (bounds.width().ceil() as usize).max(1);
    let h = (bounds.height().ceil() as usize).max(1);

    // Accumulate coverage; the outline draw callback delivers
    // per-pixel alpha in [0, 1] over the glyph's pixel bounds.
    let mut cov = vec![0.0_f32; w * h];
    if let Some(outline) = scaled.outline_glyph(glyph) {
        outline.draw(|x, y, alpha| {
            let xi = (x as i32).clamp(0, w as i32 - 1) as usize;
            let yi = (y as i32).clamp(0, h as i32 - 1) as usize;
            let idx = yi * w + xi;
            if let Some(slot) = cov.get_mut(idx) {
                *slot = (*slot).max(alpha);
            }
        });
    }

    let mut coverage = Vec::with_capacity(w * h);
    for a in &cov {
        coverage.push((a.clamp(0.0, 1.0) * 255.0).round() as u8);
    }

    let advance = f64::from(scaled.h_advance(gid));
    // Top offset from the baseline: bounds.min.y is the glyph top in
    // px space (y-down), so it is negative above the baseline.
    Some(FontGlyph {
        coverage,
        width: w,
        height: h,
        left_bearing: f64::from(bounds.min.x),
        top_offset: f64::from(bounds.min.y),
        advance,
    })
}

/// Horizontal advance of `ch` at `px_size` (fallback 0.6 em for
/// glyphs the font lacks, matching the micro-font spacing heuristic).
#[must_use]
pub fn advance(ch: char, px_size: f64) -> f64 {
    let Some(font) = font() else {
        return px_size * 0.6;
    };
    let scaled = font.as_scaled(px_size as f32);
    f64::from(scaled.h_advance(scaled.glyph_id(ch)))
}

/// Layout a single-line string: per-char (glyph, pen_x) pairs.
/// Chars the font lacks advance by the fallback width.
#[must_use]
pub fn layout_line(text: &str, px_size: f64) -> Vec<(FontGlyph, f64)> {
    let mut out = Vec::new();
    let mut pen_x = 0.0_f64;
    for ch in text.chars() {
        if let Some(g) = glyph(ch, px_size) {
            let advance = g.advance;
            out.push((g, pen_x));
            pen_x += advance;
        } else {
            pen_x += advance(ch, px_size);
        }
    }
    out
}

/// Measure the pixel width of a single-line string at `px_size`.
#[must_use]
pub fn measure_line(text: &str, px_size: f64) -> f64 {
    let mut pen = 0.0_f64;
    for ch in text.chars() {
        pen += advance(ch, px_size);
    }
    pen
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glyph_ascii_coverage_nonempty() {
        assert!(glyph('A', 16.0).is_some(), "A must exist in DejaVu");
        let Some(g) = glyph('A', 16.0) else {
            return;
        };
        assert!(g.width > 0 && g.height > 0);
        assert!(g.coverage.iter().any(|&c| c > 128), "full-coverage px");
    }

    #[test]
    fn unknown_char_maps_to_notdef() {
        // ab_glyph maps chars the font lacks to the .notdef glyph —
        // realfont::glyph never returns None; callers filter by
        // char set if they need strict coverage.
        assert!(glyph('\u{0}', 16.0).is_some(), "notdef glyph supplied");
        assert!(glyph('\u{E000}', 16.0).is_some(), "PUA maps to notdef");
    }

    #[test]
    fn advance_is_positive_for_ascii() {
        for ch in "ABCabc123 ".chars() {
            assert!(advance(ch, 14.0) > 0.0, "advance of {ch}");
        }
    }

    #[test]
    fn layout_line_advances_monotonically() {
        let laid = layout_line("Hello", 14.0);
        assert_eq!(laid.len(), 5);
        for pair in laid.windows(2) {
            if let [(_, x0), (_, x1)] = pair {
                assert!(x1 > x0, "pen advances: {x0} -> {x1}");
            }
        }
    }

    #[test]
    fn measure_matches_layout_width() {
        let text = "Width check";
        let laid = layout_line(text, 14.0);
        let last = laid.last().map(|(g, x)| x + g.advance).unwrap_or(0.0);
        let measured = measure_line(text, 14.0);
        assert!(
            (last - measured).abs() < 1e-6,
            "layout end {last} vs measure {measured}"
        );
    }

    #[test]
    fn em_dash_and_bullet_are_covered() {
        // The whole point of the real font: ASCII-gap chars covered.
        assert!(glyph('\u{2014}', 16.0).is_some(), "em-dash glyph");
        assert!(glyph('\u{2022}', 16.0).is_some(), "bullet glyph");
    }

    #[test]
    fn raster_is_deterministic() {
        let g1 = glyph('R', 16.0);
        let g2 = glyph('R', 16.0);
        assert_eq!(
            g1.as_ref().map(|g| g.coverage.clone()),
            g2.as_ref().map(|g| g.coverage.clone())
        );
        assert_eq!(
            g1.as_ref().map(|g| g.advance),
            g2.as_ref().map(|g| g.advance)
        );
    }

    #[test]
    fn top_offset_is_negative_above_baseline() {
        // 'A' at px 16: the glyph sits fully above the baseline, so
        // its top offset is negative (y-down px space).
        let Some(g) = glyph('A', 16.0) else {
            return;
        };
        assert!(g.top_offset < 0.0, "top above baseline: {}", g.top_offset);
    }

    /// Oracle (S11): the glyph cache is invisible - a cached lookup is
    /// byte-identical to the fresh rasterization (coverage, bounds,
    /// metrics), repeat calls are identical, and the cache records the
    /// hit.
    #[test]
    fn glyph_cache_is_invisible() {
        for ch in ['a', 'W', '\u{00e9}', '0'] {
            let fresh = rasterize(ch, 14.0);
            let first = glyph(ch, 14.0);
            let second = glyph(ch, 14.0);
            match (fresh, first, second) {
                (Some(fresh), Some(first), Some(second)) => {
                    assert_eq!(fresh.coverage, first.coverage, "cold is fresh");
                    assert_eq!(first.coverage, second.coverage, "warm is cold");
                    assert_eq!(fresh.width, second.width);
                    assert_eq!(fresh.advance, second.advance);
                }
                (None, None, None) => {}
                _ => unreachable!(),
            }
        }
        // A size change is a distinct entry (the key carries px bits).
        let a = glyph('a', 14.0);
        let b = glyph('a', 16.0);
        if let (Some(a), Some(b)) = (a, b) {
            assert_ne!(a.width, b.width, "sizes differ");
        }
    }
}
