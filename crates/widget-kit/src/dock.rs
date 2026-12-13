//! The D-05 panel framework core: a deterministic dock tree. Panels
//! live as leaves of an H/V split tree; ratios are clamped to a
//! fixed range; the layout partitions the viewport exactly (no
//! gaps, no overlaps); serialization is canonical text, and a
//! round-trip is byte-exact. No wall clock, no RNG: the same tree
//! in, the same layout and the same bytes out.

use crate::{Rect2D, Size2D};

/// The split ratio clamp: a splitter never collapses a panel fully.
pub const MIN_RATIO: f64 = 0.1;
/// The upper clamp (1 - MIN_RATIO).
pub const MAX_RATIO: f64 = 0.9;

/// A dock tree: leaves are panels (indices into the app's panel
/// list), splits carry one clamped ratio each.
#[derive(Debug, Clone, PartialEq)]
pub enum Dock {
    /// One panel filling the viewport.
    Leaf(usize),
    /// Side by side: first child left, second right, `ratio` is the
    /// left child's share of the width.
    HSplit(Box<Dock>, f64, Box<Dock>),
    /// Stacked: first child top, second bottom, `ratio` is the top
    /// child's share of the height.
    VSplit(Box<Dock>, f64, Box<Dock>),
}

impl Dock {
    /// Set a split's ratio, clamped to [MIN_RATIO, MAX_RATIO].
    /// Deterministic: the same input clamps to the same value.
    pub fn set_ratio(&mut self, ratio: f64) {
        match self {
            Dock::Leaf(_) => {}
            Dock::HSplit(_, r, _) | Dock::VSplit(_, r, _) => {
                *r = ratio.clamp(MIN_RATIO, MAX_RATIO);
            }
        }
    }

    /// The number of leaves.
    #[must_use]
    pub fn leaves(&self) -> usize {
        match self {
            Dock::Leaf(_) => 1,
            Dock::HSplit(a, _, b) | Dock::VSplit(a, _, b) => a.leaves() + b.leaves(),
        }
    }

    /// Lay out into `viewport`. Returns one rect per leaf, in leaf
    /// order. The rects partition the viewport exactly: zero-width
    /// splits are rounded to whole pixels without gaps or overlaps
    /// (the last leaf absorbs the remainder).
    #[must_use]
    pub fn layout(&self, viewport: Size2D) -> Vec<Rect2D> {
        let mut out = Vec::new();
        self.layout_into(viewport, &mut out);
        out
    }

    fn layout_into(&self, vp: Size2D, out: &mut Vec<Rect2D>) {
        match self {
            Dock::Leaf(_) => {
                out.push(Rect2D {
                    x: 0.0,
                    y: 0.0,
                    width: vp.width,
                    height: vp.height,
                });
            }
            Dock::HSplit(a, r, b) => {
                let left_w = (vp.width * *r).floor().max(1.0);
                let right_w = (vp.width - left_w).max(1.0);
                a.layout_into(
                    Size2D {
                        width: left_w,
                        height: vp.height,
                    },
                    out,
                );
                // Right children rebase onto their origin.
                let mut rb = Vec::new();
                b.layout_into(
                    Size2D {
                        width: right_w,
                        height: vp.height,
                    },
                    &mut rb,
                );
                let x0 = left_w;
                for rect in rb {
                    out.push(Rect2D {
                        x: rect.x + x0,
                        ..rect
                    });
                }
            }
            Dock::VSplit(a, r, b) => {
                let top_h = (vp.height * *r).floor().max(1.0);
                let bot_h = (vp.height - top_h).max(1.0);
                a.layout_into(
                    Size2D {
                        width: vp.width,
                        height: top_h,
                    },
                    out,
                );
                let mut rb = Vec::new();
                b.layout_into(
                    Size2D {
                        width: vp.width,
                        height: bot_h,
                    },
                    &mut rb,
                );
                let y0 = top_h;
                for rect in rb {
                    out.push(Rect2D {
                        y: rect.y + y0,
                        ..rect
                    });
                }
            }
        }
    }

    /// Lay out into `viewport`, returning one (panel id, rect) pair
    /// per leaf in tree order. The ids are the leaves' panel ids.
    #[must_use]
    pub fn layout_tagged(&self, viewport: Size2D) -> Vec<(usize, Rect2D)> {
        let mut out = Vec::new();
        self.layout_tagged_into(viewport, &mut out);
        out
    }

    fn layout_tagged_into(&self, vp: Size2D, out: &mut Vec<(usize, Rect2D)>) {
        match self {
            Dock::Leaf(id) => out.push((
                *id,
                Rect2D {
                    x: 0.0,
                    y: 0.0,
                    width: vp.width,
                    height: vp.height,
                },
            )),
            Dock::HSplit(a, r, b) => {
                let left_w = (vp.width * *r).floor().max(1.0);
                let right_w = (vp.width - left_w).max(1.0);
                a.layout_tagged_into(
                    Size2D {
                        width: left_w,
                        height: vp.height,
                    },
                    out,
                );
                let mark = out.len();
                b.layout_tagged_into(
                    Size2D {
                        width: right_w,
                        height: vp.height,
                    },
                    out,
                );
                for rect in out.iter_mut().skip(mark) {
                    rect.1.x += left_w;
                }
            }
            Dock::VSplit(a, r, b) => {
                let top_h = (vp.height * *r).floor().max(1.0);
                let bot_h = (vp.height - top_h).max(1.0);
                a.layout_tagged_into(
                    Size2D {
                        width: vp.width,
                        height: top_h,
                    },
                    out,
                );
                let mark = out.len();
                b.layout_tagged_into(
                    Size2D {
                        width: vp.width,
                        height: bot_h,
                    },
                    out,
                );
                for rect in out.iter_mut().skip(mark) {
                    rect.1.y += top_h;
                }
            }
        }
    }

    /// Canonical serialization: fixed-precision ratios, fixed
    /// grammar. The same tree saves to the same bytes, always.
    #[must_use]
    pub fn save(&self) -> String {
        match self {
            Dock::Leaf(i) => format!("leaf({i})"),
            Dock::HSplit(a, r, b) => format!("h({:.6},{}, {})", r, a.save(), b.save()),
            Dock::VSplit(a, r, b) => format!("v({:.6},{}, {})", r, a.save(), b.save()),
        }
    }

    /// Parse a canonical serialization. Returns None on any
    /// malformed input (deterministic: bad bytes are rejected, not
    /// guessed at).
    #[must_use]
    pub fn load(text: &str) -> Option<Self> {
        let t = text.trim();
        if let Some(rest) = t.strip_prefix("leaf(") {
            let inner = rest.strip_suffix(')')?;
            let i = inner.trim().parse::<usize>().ok()?;
            return Some(Dock::Leaf(i));
        }
        for (prefix, vsplit) in [("h(", false), ("v(", true)] {
            if let Some(rest) = t.strip_prefix(prefix) {
                let inner = rest.strip_suffix(')')?;
                let (ratio_txt, tail) = inner.split_once(',')?;
                let ratio = ratio_txt.trim().parse::<f64>().ok()?;
                if !ratio.is_finite() {
                    return None;
                }
                let (a_txt, b_txt) = split_top(tail)?;
                let a = Dock::load(a_txt)?;
                let b = Dock::load(b_txt)?;
                let mut d = if vsplit {
                    Dock::VSplit(Box::new(a), ratio, Box::new(b))
                } else {
                    Dock::HSplit(Box::new(a), ratio, Box::new(b))
                };
                d.set_ratio(ratio);
                return Some(d);
            }
        }
        None
    }
}

/// Split `s` at the top-level comma (parentheses depth 0), returning
/// the two halves.
fn split_top(s: &str) -> Option<(&str, &str)> {
    let mut depth = 0usize;
    for (i, ch) in s.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => return Some((&s[..i], &s[i + 1..])),
            _ => {}
        }
    }
    None
}
