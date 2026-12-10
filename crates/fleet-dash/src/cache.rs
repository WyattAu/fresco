//! ADR-0007 L0: the no-damage skip. A frame is identified by a
//! 64-bit FNV signature over its render inputs (feed lines, pacing
//! rows, canvas dims). When the signature repeats, paint and present
//! are both skipped - the compositor holds the last frame. Rendering
//! is memoized: the last painted bytes are kept and re-handed out if
//! a present is required without a data change (resizes invalidate
//! via the signature; evicted buffers re-present from the cache).

use std::cell::RefCell;

/// Standard FNV-1a 64 over bytes.
#[must_use]
pub fn fnv64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01B3);
    }
    h
}

/// Memoized frame paint. `R` is the rendered frame bytes.
pub struct DamageCache<T> {
    last_sig: u64,
    last_dims: (u32, u32),
    frame: RefCell<Option<T>>,
    renders: std::cell::Cell<u64>,
}

impl<T: Clone> Default for DamageCache<T> {
    fn default() -> Self {
        Self {
            last_sig: 0,
            last_dims: (0, 0),
            frame: RefCell::new(None),
            renders: std::cell::Cell::new(0),
        }
    }
}

impl<T: Clone> DamageCache<T> {
    /// New empty cache (the first `frame` call always paints).
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// True when `sig`/`dims` match the last painted frame - paint
    /// and present can both be skipped.
    #[must_use]
    pub fn unchanged(&self, sig: u64, dims: (u32, u32)) -> bool {
        self.last_sig == sig && self.last_dims == dims && self.frame.borrow().is_some()
    }

    /// Record a freshly painted frame under its signature.
    /// Renders since construction (the ADR-0007 skip-ratio metric).
    #[must_use]
    pub fn renders(&self) -> u64 {
        self.renders.get()
    }

    /// Record a freshly painted frame under its signature.
    pub fn store(&mut self, sig: u64, dims: (u32, u32), frame: T) {
        self.renders.set(self.renders.get() + 1);
        self.last_sig = sig;
        self.last_dims = dims;
        *self.frame.borrow_mut() = Some(frame);
    }

    /// The cached frame bytes (for a re-present after an evicted
    /// buffer). None before the first paint.
    pub fn frame(&self) -> Option<T> {
        self.frame.borrow().clone()
    }
}
