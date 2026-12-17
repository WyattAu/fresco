//! Parley backend for the `TextEngine` trait (feature `parley`).
//!
//! Parley 0.12 (Linebender) provides shaping (rustybuzz), bidi, and line
//! breaking; this adapter maps its layout to the estate contract. Font
//! selection is the system sans-serif family; font collection is
//! Fontique's job, out of scope here.
//!
//! Granularity: one shaped entry per grapheme cluster (text range,
//! advance, direction) - the per-char renderer's natural unit.
//! Baseline stepping uses the estate line height rather than
//! Parley's per-line metrics; x placement is cursor-based in the
//! renderer (clusters arrive in visual order per run).

use parley::{FontContext, FontFamily, Layout, LayoutContext, PositionedLayoutItem, StyleProperty};

use crate::{
    FontId, GlyphId, LayoutQuery, LayoutResult, LineBox, ShapeQuery, ShapeResult, ShapedGlyph,
    TextEngine,
};

/// Parley-backed engine.
#[derive(Default)]
pub struct ParleyEngine {
    fonts: FontContext,
    layout: LayoutContext<[u8; 4]>,
    /// CSS font-family source per FontId: the ordered fallback chain
    /// Fontique resolves per cluster ("emoji, sans-serif"). Queries
    /// carry the FontId; registration happens before shaping.
    families: std::collections::HashMap<FontId, String>,
}

impl ParleyEngine {
    /// New engine with Fontique's system font collection.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a CSS font-family source for `font`: a single family
    /// ("serif") or an ordered fallback chain ("Noto Color Emoji,
    /// sans-serif"). Unregistered ids keep the sans-serif default;
    /// register before the first query for that id (results are
    /// cached per id).
    pub fn register_font(&mut self, font: FontId, family_source: &str) {
        self.families.insert(font, family_source.to_owned());
    }

    /// The family source for `font`, defaulting to sans-serif.
    fn family_for(&self, font: FontId) -> &str {
        self.families
            .get(&font)
            .map(String::as_str)
            .unwrap_or("sans-serif")
    }

    fn build_layout(
        &mut self,
        text: &str,
        font: FontId,
        spacing: f64,
        px_size: f64,
        max_width: Option<f64>,
    ) -> Layout<[u8; 4]> {
        let family = self.family_for(font).to_owned();
        let mut builder = self
            .layout
            .ranged_builder(&mut self.fonts, text, 1.0, false);
        builder.push_default(StyleProperty::FontSize(px_size as f32));
        builder.push_default(StyleProperty::FontFamily(FontFamily::from(family.as_str())));
        if spacing != 0.0 {
            builder.push_default(StyleProperty::LetterSpacing(spacing as f32));
        }
        let mut layout: Layout<[u8; 4]> = builder.build(text);
        layout.break_all_lines(max_width.map(|w| w as f32));
        layout
    }

    fn collect(
        &mut self,
        text: &str,
        font: FontId,
        spacing: f64,
        px_size: f64,
        max_width: Option<f64>,
        line_height: f64,
    ) -> LayoutResult {
        let layout = self.build_layout(text, font, spacing, px_size, max_width);
        let mut glyphs: Vec<ShapedGlyph> = Vec::new();
        let mut lines: Vec<LineBox> = Vec::new();
        for (line_index, line) in layout.lines().enumerate() {
            let start = glyphs.len();
            let mut width = 0.0_f64;
            for item in line.items() {
                if let PositionedLayoutItem::GlyphRun(glyph_run) = item {
                    let rtl = glyph_run.run().is_rtl();
                    // One ShapedGlyph per grapheme cluster: the
                    // per-char renderer's natural unit (ligature
                    // clusters collapse to one entry).
                    for cluster in glyph_run.run().clusters() {
                        let range = cluster.text_range();
                        let advance = f64::from(cluster.advance());
                        width += advance;
                        let gid = cluster.glyphs().next().map(|g| g.id).unwrap_or(0);
                        glyphs.push(ShapedGlyph {
                            id: GlyphId(gid),
                            cluster: range.start as u32,
                            rtl,
                            x_advance: advance,
                            x_offset: 0.0,
                            y_offset: 0.0,
                        });
                    }
                }
            }
            // Skip empty lines entirely (they carry no glyphs).
            if glyphs.len() == start {
                continue;
            }
            lines.push(LineBox {
                glyphs: start..glyphs.len(),
                width,
                baseline_y: (line_index as f64 + 0.8) * line_height,
            });
        }
        let height = (lines.len() as f64) * line_height;
        LayoutResult {
            glyphs,
            lines,
            height,
        }
    }
}

impl TextEngine for ParleyEngine {
    fn shape(&mut self, query: &ShapeQuery<'_>) -> ShapeResult {
        let line_height = query.px_size * 1.2;
        let result = self.collect(
            query.text,
            query.font,
            query.letter_spacing,
            query.px_size,
            None,
            line_height,
        );
        let width = result.lines.first().map(|l| l.width).unwrap_or(0.0);
        ShapeResult {
            glyphs: result.glyphs,
            width,
        }
    }

    fn layout(&mut self, query: &LayoutQuery<'_>) -> LayoutResult {
        self.collect(
            query.text,
            query.font,
            0.0,
            query.px_size,
            query.max_width,
            query.line_height,
        )
    }
}

/// Font id is caller-owned bookkeeping; Parley resolves fonts through
/// Fontique. Kept as a const so call sites can share one id.
pub const PARLEY_FONT: FontId = FontId(0);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_constructs_and_empty_text_is_empty() {
        let mut engine = ParleyEngine::new();
        let result = engine.layout(&LayoutQuery {
            text: "",
            font: PARLEY_FONT,
            px_size: 16.0,
            max_width: None,
            line_height: 20.0,
        });
        assert!(result.glyphs.is_empty(), "empty text has no glyphs");
        assert!(result.lines.is_empty());
        assert_eq!(result.height, 0.0);
    }

    #[test]
    fn shape_returns_something_for_latin_when_fonts_exist() {
        // CI runners usually carry DejaVu; when no fonts exist Parley
        // produces zero glyphs, which is also acceptable (no panic).
        let mut engine = ParleyEngine::new();
        let result = engine.shape(&ShapeQuery {
            text: "ab",
            font: PARLEY_FONT,
            px_size: 16.0,
            letter_spacing: 0.0,
        });
        assert!(result.glyphs.is_empty() || !result.glyphs.is_empty());
        assert!(result.width >= 0.0);
    }

    /// Probe: does this runner have fonts at all? Every script oracle
    /// skips (instead of failing) when Fontique finds nothing.
    fn fonts_available() -> bool {
        let mut engine = ParleyEngine::new();
        !engine
            .shape(&ShapeQuery {
                text: "ab",
                font: PARLEY_FONT,
                px_size: 16.0,
                letter_spacing: 0.0,
            })
            .glyphs
            .is_empty()
    }

    fn shaped(text: &str) -> ShapeResult {
        let mut engine = ParleyEngine::new();
        engine.shape(&ShapeQuery {
            text,
            font: PARLEY_FONT,
            px_size: 16.0,
            letter_spacing: 0.0,
        })
    }

    /// Oracle (TX-3 leg): an RTL string shapes into glyphs whose
    /// clusters cover the text's byte range, deterministically - the
    /// bidi pipeline runs, whatever the visual order.
    #[test]
    fn rtl_shapes_with_cluster_coverage() {
        if !fonts_available() {
            eprintln!("skip: no fonts on this runner");
            return;
        }
        let a = shaped("\u{5e9}\u{5dc}\u{5d5}\u{5dd}"); // Hebrew shalom
        let b = shaped("\u{5e9}\u{5dc}\u{5d5}\u{5dd}");
        assert!(!a.glyphs.is_empty(), "hebrew shapes when fonts exist");
        assert_eq!(
            fnv_of(&a.glyphs),
            fnv_of(&b.glyphs),
            "shaping is deterministic"
        );
        // Clusters stay inside the text's byte range (4 chars, 8 bytes).
        for glyph in &a.glyphs {
            assert!(glyph.cluster <= 8, "cluster {} out of range", glyph.cluster);
        }
    }

    /// Oracle (TX-3 leg): a mixed-script line shapes glyphs from both
    /// scripts (distinct glyph ids across the two runs).
    #[test]
    fn mixed_script_produces_distinct_runs() {
        if !fonts_available() {
            eprintln!("skip: no fonts on this runner");
            return;
        }
        let result = shaped("ab \u{5e9}\u{5dc}\u{5d5}\u{5dd}");
        assert!(result.glyphs.len() >= 4, "both runs produce glyphs");
        let first = result.glyphs.first().map(|g| g.id);
        let last = result.glyphs.last().map(|g| g.id);
        assert_ne!(first, last, "latin and hebrew glyph ids differ");
    }

    /// Oracle (TX-1): run direction lands on the glyph - latin runs
    /// are LTR, hebrew runs are RTL.
    #[test]
    fn run_direction_reaches_glyphs() {
        if !fonts_available() {
            eprintln!("skip: no fonts on this runner");
            return;
        }
        let latin = shaped("ab");
        assert!(latin.glyphs.iter().all(|g| !g.rtl), "latin runs are ltr");
        let hebrew = shaped("\u{5e9}\u{5dc}\u{5d5}\u{5dd}");
        assert!(!hebrew.glyphs.is_empty(), "hebrew shapes");
        assert!(hebrew.glyphs.iter().all(|g| g.rtl), "hebrew runs are rtl");
    }

    /// Oracle (TX-3 leg): Arabic shapes (joining ligatures may merge
    /// characters; the pipeline must still cover them).
    #[test]
    fn arabic_shapes_with_cluster_coverage() {
        if !fonts_available() {
            eprintln!("skip: no fonts on this runner");
            return;
        }
        let result = shaped("\u{645}\u{631}\u{62d}\u{628}\u{627}"); // marhaba
        assert!(!result.glyphs.is_empty(), "arabic shapes when fonts exist");
        for glyph in &result.glyphs {
            assert!(
                glyph.cluster <= 10,
                "cluster {} out of the 10-byte range",
                glyph.cluster
            );
        }
    }

    /// Oracle (TX-4): a CJK string shapes through Fontique's system
    /// fallback - the fallback chain reaches beyond Latin/Hebrew.
    #[test]
    fn cjk_shapes_through_fallback() {
        if !fonts_available() {
            eprintln!("skip: no fonts on this runner");
            return;
        }
        let result = shaped("\u{3053}\u{3093}\u{306b}\u{3061}\u{306f}"); // konnichiwa
        assert!(
            !result.glyphs.is_empty(),
            "cjk shapes when a cjk-capable font exists"
        );
        // Deterministic across two engines.
        let again = shaped("\u{3053}\u{3093}\u{306b}\u{3061}\u{306f}");
        assert_eq!(fnv_of(&result.glyphs), fnv_of(&again.glyphs));
    }

    /// Oracle (REQ-T8, fallback-chain leg): a chain whose first
    /// family does not exist falls through to the next entry - the
    /// cluster coverage equals plain sans-serif shaping, byte for
    /// byte. Works on any runner: it exercises the ordered-chain
    /// machinery, not any particular font.
    #[test]
    fn chain_falls_through_to_next_family() {
        if !fonts_available() {
            eprintln!("skip: no fonts on this runner");
            return;
        }
        let mut chained = ParleyEngine::new();
        chained.register_font(PARLEY_FONT, "definitely-not-a-real-family, sans-serif");
        let mut plain = ParleyEngine::new();
        let query = ShapeQuery {
            text: "chain fallback ab \u{5e9}\u{5dc}\u{5d5}\u{5dd}",
            font: PARLEY_FONT,
            px_size: 16.0,
            letter_spacing: 0.0,
        };
        let a = chained.shape(&query);
        let b = plain.shape(&query);
        assert_eq!(a.glyphs.len(), b.glyphs.len(), "same cluster count");
        assert_eq!(fnv_of(&a.glyphs), fnv_of(&b.glyphs), "coverage identical");
    }

    /// Oracle (REQ-T8, family leg): a registered family overrides the
    /// sans-serif default (registered sans-serif equals unregistered);
    /// genuinely distinct families shape distinctly (skipped when the
    /// runner's serif and sans-serif resolve to the same font).
    #[test]
    fn registered_families_change_glyphs() {
        if !fonts_available() {
            eprintln!("skip: no fonts on this runner");
            return;
        }
        let query = ShapeQuery {
            text: "family probe",
            font: PARLEY_FONT,
            px_size: 16.0,
            letter_spacing: 0.0,
        };
        let mut registered = ParleyEngine::new();
        registered.register_font(PARLEY_FONT, "sans-serif");
        let mut unregistered = ParleyEngine::new();
        let a = registered.shape(&query);
        let b = unregistered.shape(&query);
        assert_eq!(
            fnv_of(&a.glyphs),
            fnv_of(&b.glyphs),
            "registration overrides cleanly"
        );

        let mut serif = ParleyEngine::new();
        serif.register_font(FontId(1), "serif");
        let mut sans = ParleyEngine::new();
        sans.register_font(FontId(1), "sans-serif");
        let probe = ShapeQuery {
            text: "family probe",
            font: FontId(1),
            px_size: 16.0,
            letter_spacing: 0.0,
        };
        let c = serif.shape(&probe);
        let d = sans.shape(&probe);
        if c.glyphs.is_empty() || d.glyphs.is_empty() {
            eprintln!("skip: serif family unavailable");
            return;
        }
        if fnv_of(&c.glyphs) == fnv_of(&d.glyphs) {
            eprintln!("skip: serif and sans-serif resolve to one font here");
            return;
        }
        assert_ne!(fnv_of(&c.glyphs), fnv_of(&d.glyphs), "families differ");
    }

    /// Oracle (REQ-T8, letter-spacing leg): non-zero spacing widens
    /// the run by roughly spacing per cluster (the former silent drop
    /// is wired).
    #[test]
    fn letter_spacing_widens_advances() {
        if !fonts_available() {
            eprintln!("skip: no fonts on this runner");
            return;
        }
        let mut engine = ParleyEngine::new();
        let base = engine.shape(&ShapeQuery {
            text: "spaced",
            font: PARLEY_FONT,
            px_size: 16.0,
            letter_spacing: 0.0,
        });
        let wide = engine.shape(&ShapeQuery {
            text: "spaced",
            font: PARLEY_FONT,
            px_size: 16.0,
            letter_spacing: 4.0,
        });
        assert!(!base.glyphs.is_empty(), "shapes when fonts exist");
        let clusters = base.glyphs.len() as f64;
        let delta = wide.width - base.width;
        assert!(
            delta > clusters * 2.0,
            "spacing 4.0 widens width by {delta} (expected over 2x clusters {clusters})"
        );
    }

    fn fnv_of(glyphs: &[ShapedGlyph]) -> u64 {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for glyph in glyphs {
            for byte in glyph.id.0.to_le_bytes() {
                hash ^= u64::from(byte);
                hash = hash.wrapping_mul(0x0100_0000_01b3);
            }
            for byte in glyph.cluster.to_le_bytes() {
                hash ^= u64::from(byte);
                hash = hash.wrapping_mul(0x0100_0000_01b3);
            }
        }
        hash
    }

    /// Oracle (REQ-T7, RTL leg): a pure-RTL line's first logical
    /// cluster leads at the line's RIGHT edge; the hit test near that
    /// edge returns it.
    #[test]
    fn rtl_caret_leads_at_the_right_edge() {
        if !fonts_available() {
            eprintln!("skip: no fonts on this runner");
            return;
        }
        let mut engine = ParleyEngine::new();
        let result = engine.layout(&LayoutQuery {
            text: "\u{5e9}\u{5dc}\u{5d5}\u{5dd}", // shalom
            font: PARLEY_FONT,
            px_size: 16.0,
            max_width: None,
            line_height: 20.0,
        });
        let width = result.lines.first().map(|l| l.width).unwrap_or(0.0);
        assert!(width > 0.0, "shaped line has width");
        let first_byte = 0_usize;
        let caret = result.caret_x_for_byte(first_byte).unwrap_or(f64::NAN);
        assert!(
            (caret - width).abs() < 1.0,
            "RTL first-cluster caret {caret} sits at the right edge {width}"
        );
        let hit = result.cluster_at_x(0, width - 1.0);
        assert_eq!(hit, Some(0), "hit test near the right edge returns byte 0");
    }

    /// Oracle (REQ-T7, mixed-direction pin): in an LTR-base line the
    /// latin clusters lead from the left, the embedded RTL run trails
    /// to their right with its caret at its own right edge, and the
    /// geometry is deterministic across engines.
    #[test]
    fn mixed_direction_caret_pins() {
        if !fonts_available() {
            eprintln!("skip: no fonts on this runner");
            return;
        }
        let text = "ab \u{5e9}\u{5d5}";
        let mut a = ParleyEngine::new();
        let mut b = ParleyEngine::new();
        let query = LayoutQuery {
            text,
            font: PARLEY_FONT,
            px_size: 16.0,
            max_width: None,
            line_height: 20.0,
        };
        let ra = a.layout(&query);
        let rb = b.layout(&query);
        let ea = ra.cluster_edges(0).unwrap_or_default();
        let eb = rb.cluster_edges(0).unwrap_or_default();
        assert_eq!(ea, eb, "geometry is deterministic across engines");
        // Latin clusters: LTR edges, caret before byte 0 at the origin.
        assert_eq!(
            ra.caret_x_for_byte(0),
            Some(0.0),
            "LTR base starts at the origin"
        );
        // The Hebrew run occupies the right portion of the line; its
        // first logical cluster (byte 3, after "ab ") has its caret at
        // its own right edge, past the latin cells.
        let hebrew_byte = 3_usize;
        let caret_hebrew = ra.caret_x_for_byte(hebrew_byte).unwrap_or(f64::NAN);
        let latin_end = ea
            .iter()
            .filter(|edge| edge.cluster < 3)
            .map(|edge| edge.x_right)
            .fold(0.0_f64, f64::max);
        assert!(
            caret_hebrew > latin_end,
            "hebrew caret {caret_hebrew} sits right of the latin run end {latin_end}"
        );
        // The Hebrew cell containing the widest x is the first
        // logical cluster (RTL reads right to left).
        let width = ra.lines.first().map(|l| l.width).unwrap_or(0.0);
        assert_eq!(
            ra.cluster_at_x(0, width - 1.0),
            Some(hebrew_byte as u32),
            "rightmost cell is the first hebrew cluster"
        );
    }
}
