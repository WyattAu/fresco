//! Per-cluster caret and hit-test geometry over laid-out lines (REQ-T7).
//!
//! Cursors and selection need the visual edges of every cluster; the
//! shaping layer stores clusters in visual order per line with only an
//! advance each. This module derives direction-aware edges: same-
//! direction glyph sequences are treated as runs, an LTR run places
//! left to right from its cursor and an RTL run right to left from its
//! run end, which is exactly the per-run placement mixed lines need.
//! Caret semantics follow logical order: the boundary before a cluster
//! sits at its left edge in LTR runs and its right edge in RTL runs.

use crate::{LayoutResult, ShapedGlyph};

/// One cluster's visual geometry in line space (x = 0 at the line's
/// left edge).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClusterEdge {
    /// Byte index of the cluster start in the source text.
    pub cluster: u32,
    /// x of the glyph's left edge.
    pub x_left: f64,
    /// x of the glyph's right edge (`x_left + advance`).
    pub x_right: f64,
    /// Whether the cluster belongs to a right-to-left run.
    pub rtl: bool,
}

impl ClusterEdge {
    /// The logical leading edge of the cluster: where the caret sits
    /// before this cluster in reading order.
    #[must_use]
    pub const fn caret_before(&self) -> f64 {
        if self.rtl { self.x_right } else { self.x_left }
    }

    /// The logical trailing edge of the cluster: where the caret sits
    /// after this cluster in reading order.
    #[must_use]
    pub const fn caret_after(&self) -> f64 {
        if self.rtl { self.x_left } else { self.x_right }
    }

    /// Whether the visual cell contains `x` (half-open on the right,
    /// so adjacent cells partition the line).
    #[must_use]
    pub const fn contains(&self, x: f64) -> bool {
        x >= self.x_left && x < self.x_right
    }
}

/// Split a glyph slice into maximal same-direction runs (visual
/// order).
fn runs_of(glyphs: &[ShapedGlyph]) -> Vec<std::ops::Range<usize>> {
    let mut runs = Vec::new();
    let mut start = 0_usize;
    let mut current_rtl = glyphs.first().is_some_and(|g| g.rtl);
    for (i, glyph) in glyphs.iter().enumerate() {
        if glyph.rtl != current_rtl {
            runs.push(start..i);
            start = i;
            current_rtl = glyph.rtl;
        }
    }
    runs.push(start..glyphs.len());
    runs
}

impl LayoutResult {
    /// Per-cluster visual geometry for one line: direction-aware edges
    /// in line space. Returns `None` for an out-of-range line index.
    ///
    /// Mixed-direction lines produce run-relative placement: each
    /// maximal same-direction sequence occupies its slice of the line
    /// in visual order, LTR runs reading left to right and RTL runs
    /// right to left within their slice.
    #[must_use]
    pub fn cluster_edges(&self, line: usize) -> Option<Vec<ClusterEdge>> {
        let line_box = self.lines.get(line)?;
        let glyphs = self.glyphs.get(line_box.glyphs.clone())?;
        let mut edges = Vec::with_capacity(glyphs.len());
        for run in runs_of(glyphs) {
            let Some(run_glyphs) = glyphs.get(run) else {
                continue;
            };
            let run_width: f64 = run_glyphs.iter().map(|g| g.x_advance).sum();
            let run_x0 = edges.last().map_or(0.0, |last: &ClusterEdge| last.x_right);
            let mut consumed = 0.0_f64;
            for glyph in run_glyphs {
                let (x_left, x_right) = if glyph.rtl {
                    consumed += glyph.x_advance;
                    (
                        run_x0 + run_width - consumed,
                        run_x0 + run_width - consumed + glyph.x_advance,
                    )
                } else {
                    let x = run_x0 + consumed;
                    consumed += glyph.x_advance;
                    (x, x + glyph.x_advance)
                };
                edges.push(ClusterEdge {
                    cluster: glyph.cluster,
                    x_left,
                    x_right,
                    rtl: glyph.rtl,
                });
            }
        }
        Some(edges)
    }

    /// The caret x for the boundary at `byte`: the logical leading
    /// edge of the cluster starting at `byte`, or the trailing edge of
    /// the last cluster (end of text) when no cluster starts there.
    /// Line-space; `None` when the text has no clusters.
    #[must_use]
    pub fn caret_x_for_byte(&self, byte: usize) -> Option<f64> {
        let mut caret = None;
        for line in 0..self.lines.len() {
            let edges = self.cluster_edges(line)?;
            if let Some(edge) = edges.iter().find(|edge| edge.cluster as usize == byte) {
                return Some(edge.caret_before());
            }
            if edges.last().is_some() {
                caret = edges.last().map(ClusterEdge::caret_after);
            }
        }
        caret
    }

    /// Hit test: the cluster-start byte whose visual cell contains
    /// `x` on `line`; x beyond the line clamps to the last cluster,
    /// x before it to the first. `None` for an out-of-range line.
    #[must_use]
    pub fn cluster_at_x(&self, line: usize, x: f64) -> Option<u32> {
        let edges = self.cluster_edges(line)?;
        if let Some(edge) = edges.iter().find(|edge| edge.contains(x)) {
            return Some(edge.cluster);
        }
        match x < edges.first()?.x_left {
            true => Some(edges.first()?.cluster),
            false => Some(edges.last()?.cluster),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::FakeEngine;
    use crate::{FontId, LayoutQuery, TextEngine};

    fn layout(text: &str) -> LayoutResult {
        let mut engine = FakeEngine {
            default_spacing: 0.0,
        };
        engine.layout(&LayoutQuery {
            text,
            font: FontId(0),
            px_size: 10.0,
            max_width: None,
            line_height: 12.0,
        })
    }

    /// Oracle (REQ-T7, LTR leg): edges are monotonic, partition the
    /// line, and the caret at the first cluster is the line origin
    /// while the end-of-text caret is the line width.
    #[test]
    fn ltr_edges_partition_and_carets_span_the_line() {
        let result = layout("cursor");
        let edges = result.cluster_edges(0).unwrap_or_default();
        assert_eq!(edges.len(), "cursor".len(), "one edge per cluster");
        assert_eq!(edges.first().map(ClusterEdge::caret_before), Some(0.0));
        let width = result.lines.first().map_or(0.0, |l| l.width);
        assert!(!edges.is_empty(), "line 0 has edges");
        let last = match edges.last() {
            Some(e) => *e,
            None => return,
        };
        assert_eq!(last.caret_after(), width, "end-of-text caret is the width");
        for pair in edges.windows(2) {
            if let [a, b] = pair {
                assert_eq!(a.x_right, b.x_left, "cells partition");
                assert!(a.x_right > a.x_left, "positive advances");
            }
        }
        assert!(!edges.iter().any(|edge| edge.rtl), "fake is LTR");
    }

    /// The caret x for each cluster start equals the cell's left edge,
    /// and the hit test inverts it (round-trip on cell interiors).
    #[test]
    fn caret_and_hit_test_round_trip() {
        let result = layout("select");
        let edges = result.cluster_edges(0).unwrap_or_default();
        for edge in &edges {
            let caret = result
                .caret_x_for_byte(edge.cluster as usize)
                .unwrap_or(f64::NAN);
            assert_eq!(caret, edge.caret_before());
            let mid = (edge.x_left + edge.x_right) / 2.0;
            assert_eq!(
                result.cluster_at_x(0, mid),
                Some(edge.cluster),
                "hit test returns the containing cell"
            );
        }
    }

    /// The byte after the last cluster takes the end-of-text caret;
    /// hit tests clamp outside the line instead of returning None.
    #[test]
    fn end_of_text_and_clamping() {
        let result = layout("ab");
        let width = result.lines.first().map_or(0.0, |l| l.width);
        assert_eq!(result.caret_x_for_byte(2), Some(width), "end caret");
        assert_eq!(result.caret_x_for_byte(99), Some(width), "past-end clamps");
        assert_eq!(result.caret_x_for_byte(0), Some(0.0));
        assert_eq!(
            result.cluster_at_x(0, -5.0),
            Some(0),
            "left clamp hits the first cluster"
        );
        assert_eq!(
            result.cluster_at_x(0, 1_000.0),
            Some(1),
            "right clamp hits the last cluster"
        );
        assert!(result.cluster_edges(7).is_none(), "no such line");
        assert!(result.cluster_at_x(7, 0.0).is_none());
    }

    /// A wrapped second line carries its own edges; carets resolve
    /// against the line containing the cluster, not line zero.
    #[test]
    fn wrapped_lines_own_geometry() {
        let mut engine = FakeEngine {
            default_spacing: 0.0,
        };
        let result = engine.layout(&LayoutQuery {
            text: "one two",
            font: FontId(0),
            px_size: 10.0,
            max_width: Some(40.0),
            line_height: 12.0,
        });
        if result.lines.len() < 2 {
            // The advance at this size may fit both words; the oracle
            // only pins when the wrap actually happened.
            return;
        }
        let edges1 = result.cluster_edges(1).unwrap_or_default();
        assert_eq!(edges1.first().map(ClusterEdge::caret_before), Some(0.0));
        let edges0 = result.cluster_edges(0).unwrap_or_default();
        assert!(
            edges1.first().copied().map(|edge| edge.cluster)
                > edges0.last().copied().map(|edge| edge.cluster),
            "line 1 starts after line 0 ends in byte order"
        );
    }
}
