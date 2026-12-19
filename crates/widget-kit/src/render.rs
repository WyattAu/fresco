//! Renderer contract and the stock paint-kit implementation.
//!
//! Widgets compute; renderers paint. The stock implementation uses
//! paint-kit directly. Label text pixels are a placeholder box in the
//! stock renderer (documented limitation): the consumer wires the
//! text-kit glyph path through this same trait at integration
//! (kestrel overrides `label_text` with real font glyphs).

use crate::{WidgetKind, WidgetRef, WidgetTree};
use layout_kit::engine::Rect2D;
use paint_kit::painter::PaintBackend;
use paint_kit::{Paint, Painter, Rect, Solid, Surface};
use scene_kit::FramePlan;
use text_kit::microfont;

/// Paints widgets onto a target. Object-safe; consumers may implement
/// richer text handling.
pub trait WidgetRenderer {
    /// Static text: draws readable micro-font glyphs inside `rect`.
    /// The stock implementation blits 3×5 micro-font bitmaps scaled to
    /// `px_size`; consumers override for real font rendering.
    fn label_text(&mut self, rect: Rect2D, text: &str, px_size: f64, color: [u8; 4]) {
        // Fallback: solid box (the pre-glyph placeholder).
        let _ = (text, px_size);
        self.label_box(rect, color);
    }

    /// Static text placeholder retained for API compat; prefer
    /// `label_text`.
    fn label_box(&mut self, rect: Rect2D, color: [u8; 4]);

    /// Button chrome: base fill, pressed overlay, focus ring.
    fn button_frame(&mut self, rect: Rect2D, colors: &WidgetColors, focused: bool, pressed: bool);

    /// Checkbox chrome: box plus check mark when checked.
    fn checkbox(&mut self, rect: Rect2D, colors: &WidgetColors, checked: bool, focused: bool);

    /// Container panel fill.
    fn panel(&mut self, rect: Rect2D, color: [u8; 4]);

    /// Text entry chrome: entry box, caret when focused.
    fn text_field(&mut self, rect: Rect2D, colors: &WidgetColors, focused: bool);

    /// Push a clip rect (scissor) for a clipped container.
    ///
    /// Required: a renderer that cannot compose clips must fail to
    /// compile, not silently paint unclipped (the ScrollPane rebuild
    /// contract, ADR-0009-class lesson applied to the trait).
    fn push_clip(&mut self, rect: Rect2D);

    /// Pop the last clip.
    fn pop_clip(&mut self);

    /// Hover hint box (REQ-W6): dark chip with the hint text, drawn
    /// after the tree paint (topmost). Required like the clip pair.
    fn tooltip_box(&mut self, rect: Rect2D, text: &str, colors: &WidgetColors);

    /// Tab strip chrome: strip fill, per-tab boxes, active tab marker.
    fn tab_strip(
        &mut self,
        rect: Rect2D,
        tabs: &[String],
        active: usize,
        colors: &WidgetColors,
        focused: bool,
    ) {
        let _ = (rect, tabs, active, colors, focused);
    }

    /// Menu: one row per item, the selected row highlighted with a
    /// left marker bar (state survives CVD simulation and greyscale).
    /// Required: a renderer without real clip/menu support must fail
    /// to compile, not silently paint nothing (the ADR-0009-class
    /// lesson applied to chrome).
    fn menu_strip(
        &mut self,
        rect: Rect2D,
        items: &[String],
        selected: usize,
        colors: &WidgetColors,
        focused: bool,
    );

    /// Status bar: a bottom strip of evenly spread text segments
    /// (the D-04 chrome). Deterministic: segments in, pinned pixels
    /// out.
    fn status_bar(&mut self, rect: Rect2D, segments: &[String], colors: &WidgetColors) {
        let _ = (rect, segments, colors);
    }

    /// Dropdown: header with the selected option and a caret marker;
    /// when open, one row per option below with the selected row
    /// highlighted.
    fn select(
        &mut self,
        rect: Rect2D,
        options: &[String],
        selected: usize,
        open: bool,
        colors: &WidgetColors,
        focused: bool,
    ) {
        let _ = (rect, options, selected, open, colors, focused);
    }

    /// Tree rows: one row per visible item, selection highlight,
    /// expand markers, focus border.
    fn tree_list(
        &mut self,
        rect: Rect2D,
        items: &[crate::TreeItem],
        selected: usize,
        colors: &WidgetColors,
        focused: bool,
    ) {
        let _ = (rect, items, selected, colors, focused);
    }
}

/// Default palette (neutral dark); callers override with theme-kit
/// resolved roles at integration time.
#[derive(Clone, Copy, Debug)]
pub struct WidgetColors {
    /// Container surface.
    pub surface: [u8; 4],
    /// Text placeholder color.
    pub text: [u8; 4],
    /// Button base.
    pub button: [u8; 4],
    /// Focus ring.
    pub focus_ring: [u8; 4],
    /// Pressed overlay.
    pub pressed_overlay: [u8; 4],
    /// Checkbox box.
    pub checkbox_box: [u8; 4],
    /// Check mark.
    pub check: [u8; 4],
}

impl Default for WidgetColors {
    fn default() -> Self {
        WidgetColors {
            surface: [24, 26, 32, 255],
            text: [200, 204, 214, 255],
            button: [56, 60, 72, 255],
            focus_ring: [120, 170, 255, 255],
            pressed_overlay: [0, 0, 0, 90],
            checkbox_box: [40, 44, 54, 255],
            check: [140, 220, 160, 255],
        }
    }
}

/// Paint widgets through paint-kit onto a surface.
pub struct DrawListPainter<'p> {
    /// Target surface.
    pub surface: &'p mut Surface,
    /// The drawing backend (CPU raster or a recorded GPU scene).
    pub painter: &'p mut dyn PaintBackend,
    /// Palette.
    pub colors: WidgetColors,
}

impl DrawListPainter<'_> {
    fn fill(&mut self, rect: Rect2D, color: [u8; 4]) {
        self.painter.fill_rect(
            self.surface,
            into_rect(rect),
            &Paint::from(Solid::premul(color)),
        );
    }

    fn fill_round(&mut self, rect: Rect2D, radius: f64, color: [u8; 4]) {
        self.painter.fill_round_rect(
            self.surface,
            into_rect(rect),
            radius,
            &Paint::from(Solid::premul(color)),
        );
    }

    fn fill_shadow(&mut self, rect: Rect2D, radius: f64) {
        // Fixed near-black, luminance-only: identical under every CVD
        // variant and every theme, so no palette field is needed.
        self.painter.fill_shadow_round_rect(
            self.surface,
            into_rect(rect),
            radius,
            3.0,
            [0, 0, 0, 170],
        );
    }

    fn border(&mut self, rect: Rect2D, thickness: f64, color: [u8; 4]) {
        let t = thickness.max(1.0);
        let edges = [
            Rect2D {
                x: rect.x,
                y: rect.y,
                width: rect.width,
                height: t,
            },
            Rect2D {
                x: rect.x,
                y: rect.y + rect.height - t,
                width: rect.width,
                height: t,
            },
            Rect2D {
                x: rect.x,
                y: rect.y,
                width: t,
                height: rect.height,
            },
            Rect2D {
                x: rect.x + rect.width - t,
                y: rect.y,
                width: t,
                height: rect.height,
            },
        ];
        for edge in edges {
            self.fill(edge, color);
        }
    }
}

/// Shrink (positive) or grow (negative) a rect on all sides.
fn inflate(rect: Rect2D, d: f64) -> Rect2D {
    Rect2D {
        x: rect.x + d,
        y: rect.y + d,
        width: (rect.width - 2.0 * d).max(0.0),
        height: (rect.height - 2.0 * d).max(0.0),
    }
}

fn into_rect(rect: Rect2D) -> paint_kit::Rect {
    paint_kit::Rect::from_size(
        paint_kit::Vec2::new(rect.x, rect.y),
        paint_kit::Vec2::new(rect.width, rect.height),
    )
}

impl DrawListPainter<'_> {
    /// Clip check for a text pixel: `blend_pixel` bypasses the
    /// painter's clip, and alpha blending is order-dependent - a
    /// repeated damage-region pass must not re-blend pixels outside
    /// its region, or AA glyph ink diverges from the full render.
    fn text_pixel_clipped(&self, x: f64, y: f64) -> bool {
        match self.painter.clip() {
            Some(c) => x < c.x0 || x >= c.x1 || y < c.y0 || y >= c.y1,
            None => false,
        }
    }
}

impl DrawListPainter<'_> {
    /// Draw `text` through Parley shaping: bidi-correct glyph order
    /// and font-metric advances (line-absolute x offsets), with
    /// realfont bitmaps and the micro-font fallback for ink. Returns
    /// false when shaping cannot serve the label (fontless runner,
    /// mixed-direction line), so the caller falls back to the
    /// per-char path.
    #[cfg(feature = "shaping")]
    fn shaped_label(&mut self, rect: Rect2D, text: &str, px_size: f64, color: [u8; 4]) -> bool {
        use std::cell::RefCell;
        use text_kit::{LayoutQuery, TextEngine};
        thread_local! {
            // REQ-T6: repeat labels (same text, size, direction)
            // answer from the shaping cache across frames.
            static ENGINE: RefCell<
                text_kit::cache::CachedTextEngine<text_kit::parley_backend::ParleyEngine>,
            > = RefCell::new(text_kit::cache::CachedTextEngine::new(
                text_kit::parley_backend::ParleyEngine::new(),
            ));
        }
        let result = ENGINE.with(|engine| {
            engine.borrow_mut().layout(&LayoutQuery {
                text,
                font: text_kit::parley_backend::PARLEY_FONT,
                px_size,
                max_width: None,
                line_height: px_size * 1.2,
            })
        });
        let Some(line) = result.lines.first() else {
            return false;
        };
        if line.glyphs.is_empty() {
            return false;
        }
        let Some(edges) = result.cluster_edges(0) else {
            return false;
        };
        let baseline_y = rect.y + (rect.height * 0.5) + (px_size * 0.35);
        let start_x = rect.x + 2.0;
        for edge in edges {
            // The char under the glyph's cluster (floor to a char
            // boundary). Edges are run-aware: mixed-direction lines
            // place per run (REQ-T7), so no direction bail here.
            let mut idx = (edge.cluster as usize).min(text.len());
            while idx > 0 && !text.is_char_boundary(idx) {
                idx -= 1;
            }
            let Some(ch) = text[idx..].chars().next() else {
                continue;
            };
            let x0 = start_x + edge.x_left;
            let rg = text_kit::realfont::glyph(ch, px_size);
            match rg {
                Some(g) => {
                    self.blit_font_glyph(&g, x0 + g.left_bearing, baseline_y, color);
                }
                None => {
                    let scale = ((px_size / 5.0).round() as u32).max(1);
                    if let Some(bitmap) = microfont::micro_bitmap(ch, scale) {
                        self.blit_micro_glyph(&bitmap, x0, baseline_y + px_size * 0.35, color);
                    }
                }
            }
        }
        true
    }

    /// Blend one realfont coverage bitmap at (x0, baseline_y +
    /// top_offset).
    #[cfg(feature = "shaping")]
    fn blit_font_glyph(
        &mut self,
        g: &text_kit::realfont::FontGlyph,
        x0: f64,
        baseline_y: f64,
        color: [u8; 4],
    ) {
        let y0 = baseline_y + g.top_offset;
        for gy in 0..g.height {
            for gx in 0..g.width {
                let idx = gy * g.width + gx;
                let cov = match g.coverage.get(idx) {
                    Some(&c) => c,
                    None => continue,
                };
                if cov == 0 {
                    continue;
                }
                let alpha = f64::from(cov) / 255.0 * (f64::from(color[3]) / 255.0);
                let px = [
                    ((f64::from(color[0]) / 255.0).sqrt() * 255.0).round() as u8,
                    ((f64::from(color[1]) / 255.0).sqrt() * 255.0).round() as u8,
                    ((f64::from(color[2]) / 255.0).sqrt() * 255.0).round() as u8,
                    (alpha * 255.0).round() as u8,
                ];
                let dx = x0 + gx as f64;
                let dy = y0 + gy as f64;
                if self.text_pixel_clipped(dx, dy) {
                    continue;
                }
                self.surface.blend_pixel(
                    usize::try_from(dx as i64).unwrap_or(0),
                    usize::try_from(dy as i64).unwrap_or(0),
                    px,
                );
            }
        }
    }

    /// Blend one micro-font bitmap whose top-left sits at
    /// (x0, y0).
    #[cfg(feature = "shaping")]
    fn blit_micro_glyph(
        &mut self,
        bitmap: &text_kit::GlyphBitmap,
        x0: f64,
        y0: f64,
        color: [u8; 4],
    ) {
        for gy in 0..bitmap.height {
            for gx in 0..bitmap.width {
                let idx = gy as usize * bitmap.width as usize + gx as usize;
                let cov = match bitmap.coverage.get(idx) {
                    Some(&c) => c,
                    None => continue,
                };
                if cov == 0 {
                    continue;
                }
                let alpha = f64::from(cov) / 255.0 * (f64::from(color[3]) / 255.0);
                let px = [
                    ((f64::from(color[0]) / 255.0).sqrt() * 255.0).round() as u8,
                    ((f64::from(color[1]) / 255.0).sqrt() * 255.0).round() as u8,
                    ((f64::from(color[2]) / 255.0).sqrt() * 255.0).round() as u8,
                    (alpha * 255.0).round() as u8,
                ];
                let dx = x0 + gx as f64;
                let dy = y0 + gy as f64;
                if self.text_pixel_clipped(dx, dy) {
                    continue;
                }
                self.surface.blend_pixel(
                    usize::try_from(dx as i64).unwrap_or(0),
                    usize::try_from(dy as i64).unwrap_or(0),
                    px,
                );
            }
        }
    }
}

impl WidgetRenderer for DrawListPainter<'_> {
    fn push_clip(&mut self, rect: Rect2D) {
        // Delegate to the painter's clip stack: fills intersect with
        // any enclosing clip (nested ScrollPane regions compose), and
        // label_text checks the same active clip for glyph pixels.
        self.painter.push_clip(paint_kit::Rect::from_size(
            paint_kit::Vec2::new(rect.x, rect.y),
            paint_kit::Vec2::new(rect.width, rect.height),
        ));
    }

    fn pop_clip(&mut self) {
        self.painter.pop_clip();
    }

    fn label_text(&mut self, rect: Rect2D, text: &str, px_size: f64, color: [u8; 4]) {
        // Shaped path first (TX-1): Parley gives bidi-correct glyph
        // order and font-metric advances; realfont supplies the
        // bitmaps. Falls back to the per-char path when shaping is
        // off, yields nothing (fontless runner), or the line mixes
        // directions (mixed runs need per-run placement, not yet
        // implemented). Both paths fully deterministic.
        #[cfg(feature = "shaping")]
        if self.shaped_label(rect, text, px_size, color) {
            return;
        }
        // Real-font glyphs first (embedded DejaVu Sans, anti-aliased
        // coverage at any px size); micro-font fallback for chars the
        // real font lacks. Both paths fully deterministic.
        let baseline_y = rect.y + (rect.height * 0.5) + (px_size * 0.35);
        let mut pen_x = rect.x + 2.0;
        let mut all_real = true;
        for ch in text.chars() {
            match text_kit::realfont::glyph(ch, px_size) {
                Some(g) => {
                    // Blit the coverage bitmap blended with the text
                    // color, positioned by bearings off the baseline.
                    let x0 = pen_x + g.left_bearing;
                    let y0 = baseline_y + g.top_offset;
                    for gy in 0..g.height {
                        for gx in 0..g.width {
                            let idx = gy * g.width + gx;
                            let cov = match g.coverage.get(idx) {
                                Some(&c) => c,
                                None => continue,
                            };
                            if cov == 0 {
                                continue;
                            }
                            let alpha = f64::from(cov) / 255.0 * (f64::from(color[3]) / 255.0);
                            let px = [
                                ((f64::from(color[0]) / 255.0).sqrt() * 255.0).round() as u8,
                                ((f64::from(color[1]) / 255.0).sqrt() * 255.0).round() as u8,
                                ((f64::from(color[2]) / 255.0).sqrt() * 255.0).round() as u8,
                                (alpha * 255.0).round() as u8,
                            ];
                            let dx = x0 + gx as f64;
                            let dy = y0 + gy as f64;
                            if self.text_pixel_clipped(dx, dy) {
                                continue;
                            }
                            self.surface.blend_pixel(
                                usize::try_from(dx as i64).unwrap_or(0),
                                usize::try_from(dy as i64).unwrap_or(0),
                                px,
                            );
                        }
                    }
                    pen_x += g.advance;
                }
                None => {
                    all_real = false;
                    // Micro-font fallback for this char.
                    let scale = ((px_size / 5.0).round() as u32).max(1);
                    let advance = px_size * 0.6;
                    if let Some(bitmap) = microfont::micro_bitmap(ch, scale) {
                        for gy in 0..bitmap.height {
                            for gx in 0..bitmap.width {
                                let idx = gy as usize * bitmap.width as usize + gx as usize;
                                let cov = match bitmap.coverage.get(idx) {
                                    Some(&c) => c,
                                    None => continue,
                                };
                                if cov == 0 {
                                    continue;
                                }
                                let alpha = f64::from(cov) / 255.0 * (f64::from(color[3]) / 255.0);
                                let px = [
                                    ((f64::from(color[0]) / 255.0).sqrt() * 255.0).round() as u8,
                                    ((f64::from(color[1]) / 255.0).sqrt() * 255.0).round() as u8,
                                    ((f64::from(color[2]) / 255.0).sqrt() * 255.0).round() as u8,
                                    (alpha * 255.0).round() as u8,
                                ];
                                let dx = pen_x + f64::from(gx);
                                let dy = baseline_y - f64::from(scale) * 5.0 + f64::from(gy);
                                if self.text_pixel_clipped(dx, dy) {
                                    continue;
                                }
                                self.surface.blend_pixel(
                                    usize::try_from(dx as i64).unwrap_or(0),
                                    usize::try_from(dy as i64).unwrap_or(0),
                                    px,
                                );
                            }
                        }
                    }
                    pen_x += advance;
                }
            }
        }
        let _ = all_real;
    }

    fn tab_strip(
        &mut self,
        rect: Rect2D,
        tabs: &[String],
        active: usize,
        colors: &WidgetColors,
        focused: bool,
    ) {
        // Strip background, then one box per tab; the active tab gets
        // the button fill plus an underline marker in the text color so
        // the active state survives CVD simulation and greyscale.
        self.fill(rect, colors.checkbox_box);
        let count = tabs.len().max(1);
        let tab_w = rect.width / f64::from(u16::try_from(count).unwrap_or(u16::MAX));
        for (i, name) in tabs.iter().enumerate() {
            let i_f = f64::from(u16::try_from(i).unwrap_or(u16::MAX));
            let tr = Rect2D {
                x: rect.x + i_f * tab_w,
                y: rect.y,
                width: tab_w,
                height: rect.height,
            };
            if i == active {
                self.fill(tr, colors.button);
                self.fill(
                    Rect2D {
                        x: tr.x,
                        y: tr.y + tr.height - 2.0,
                        width: tr.width,
                        height: 2.0,
                    },
                    colors.text,
                );
            }
            let label_rect = Rect2D {
                x: tr.x + 4.0,
                y: tr.y,
                width: (tr.width - 8.0).max(0.0),
                height: tr.height,
            };
            self.label_text(label_rect, name, 13.0, colors.text);
        }
        if focused {
            self.border(rect, 1.0, colors.focus_ring);
        }
    }

    fn tooltip_box(&mut self, rect: Rect2D, text: &str, colors: &WidgetColors) {
        // Hint chip: dark fill, text color, 1px border - readable on
        // any surface and surviving CVD/greyscale (fill + outline).
        self.fill(rect, colors.checkbox_box);
        self.border(rect, 1.0, colors.focus_ring);
        let label = Rect2D {
            x: rect.x + 6.0,
            y: rect.y,
            width: (rect.width - 10.0).max(0.0),
            height: rect.height,
        };
        self.label_text(label, text, 13.0, colors.text);
    }

    fn menu_strip(
        &mut self,
        rect: Rect2D,
        items: &[String],
        selected: usize,
        colors: &WidgetColors,
        focused: bool,
    ) {
        // Panel fill, then one row per item at MENU_ROW_H; the
        // selected row gets the button fill plus a 2px left marker
        // bar in the text color so the selection survives CVD
        // simulation and greyscale (the tab underline philosophy,
        // vertical).
        self.fill(rect, colors.checkbox_box);
        for (i, name) in items.iter().enumerate() {
            let i_f = f64::from(u16::try_from(i).unwrap_or(u16::MAX));
            let row = Rect2D {
                x: rect.x,
                y: rect.y + i_f * crate::MENU_ROW_H,
                width: rect.width,
                height: crate::MENU_ROW_H,
            };
            if i == selected {
                self.fill(row, colors.button);
                self.fill(
                    Rect2D {
                        x: row.x,
                        y: row.y,
                        width: 2.0,
                        height: row.height,
                    },
                    colors.text,
                );
            }
            let label_rect = Rect2D {
                x: row.x + 8.0,
                y: row.y,
                width: (row.width - 12.0).max(0.0),
                height: row.height,
            };
            self.label_text(label_rect, name, 14.0, colors.text);
        }
        if focused {
            self.border(rect, 1.0, colors.focus_ring);
        }
    }

    fn select(
        &mut self,
        rect: Rect2D,
        options: &[String],
        selected: usize,
        open: bool,
        colors: &WidgetColors,
        focused: bool,
    ) {
        // Header: button fill, selected option + caret, focus border.
        let header = Rect2D {
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: crate::SELECT_HEADER_H.min(rect.height),
        };
        self.fill_shadow(header, 6.0);
        if focused {
            self.fill_round(header, 6.0, colors.focus_ring);
            self.fill_round(inflate(header, -1.5), 4.5, colors.button);
        } else {
            self.fill_round(header, 6.0, colors.button);
        }
        let label = options
            .get(selected)
            .map(|s| format!(" {s} v"))
            .unwrap_or_else(|| " v".to_string());
        self.label_text(header, &label, 14.0, colors.text);
        if open {
            for (i, opt) in options.iter().enumerate() {
                let y = header.y
                    + crate::SELECT_HEADER_H
                    + f64::from(u16::try_from(i).unwrap_or(u16::MAX)) * crate::TREE_ROW_H;
                let row = Rect2D {
                    x: rect.x,
                    y,
                    width: rect.width,
                    height: crate::TREE_ROW_H,
                };
                if i == selected {
                    self.fill(row, colors.checkbox_box);
                }
                let text = format!(" {opt}");
                self.label_text(row, &text, 13.0, colors.text);
            }
            self.border(rect, 1.0, colors.focus_ring);
        } else if focused {
            self.border(header, 1.0, colors.focus_ring);
        }
    }

    fn status_bar(&mut self, rect: Rect2D, segments: &[String], colors: &WidgetColors) {
        // Strip background, then the segments spread evenly across the
        // bar (the workshop's bar math, promoted to the reusable
        // widget). CVD-safe: plain text on the button fill.
        if segments.is_empty() || rect.width <= 0.0 || rect.height <= 0.0 {
            return;
        }
        self.fill(rect, colors.button);
        let seg_w = rect.width / segments.len() as f64;
        for (i, seg) in segments.iter().enumerate() {
            self.label_text(
                Rect2D {
                    x: rect.x + seg_w * i as f64 + 4.0,
                    y: rect.y + (rect.height - 14.0) * 0.5,
                    width: (seg_w - 8.0).max(0.0),
                    height: 14.0,
                },
                seg,
                12.0,
                colors.text,
            );
        }
    }

    fn tree_list(
        &mut self,
        rect: Rect2D,
        items: &[crate::TreeItem],
        selected: usize,
        colors: &WidgetColors,
        focused: bool,
    ) {
        for (pos, idx) in crate::tree_visible_rows(items).into_iter().enumerate() {
            let Some(item) = items.get(idx) else {
                continue;
            };
            let y = rect.y + f64::from(u32::try_from(pos).unwrap_or(u32::MAX)) * crate::TREE_ROW_H;
            let row = Rect2D {
                x: rect.x,
                y,
                width: rect.width,
                height: crate::TREE_ROW_H,
            };
            if pos == selected {
                self.fill(row, colors.button);
            }
            let marker = if item.has_children {
                if item.expanded { "- " } else { "+ " }
            } else {
                "  "
            };
            let indent =
                4.0 + f64::from(u32::try_from(item.depth).unwrap_or(u32::MAX)) * crate::TREE_INDENT;
            let label_rect = Rect2D {
                x: row.x + indent,
                y: row.y,
                width: (row.width - indent).max(0.0),
                height: row.height,
            };
            let text = format!("{marker}{}", item.label);
            self.label_text(label_rect, &text, 14.0, colors.text);
        }
        if focused {
            self.border(rect, 1.0, colors.focus_ring);
        }
    }

    fn label_box(&mut self, rect: Rect2D, color: [u8; 4]) {
        self.fill(rect, color);
    }

    fn button_frame(&mut self, rect: Rect2D, colors: &WidgetColors, focused: bool, pressed: bool) {
        // Soft drop shadow first (extends SHADOW_MARGIN beyond the
        // rect; damage regions touching shadowed widgets must be
        // inflated - see paint_tree_plan).
        self.fill_shadow(rect, 6.0);
        // Rounded corners; when focused the fill insets so the ring
        // color shows as a border INSIDE the widget rect (damage
        // regions are the widget rect - nothing may paint outside).
        if focused {
            self.fill_round(rect, 6.0, colors.focus_ring);
            self.fill_round(inflate(rect, -1.5), 4.5, colors.button);
        } else {
            self.fill_round(rect, 6.0, colors.button);
        }
        if pressed {
            self.fill_round(rect, 6.0, colors.pressed_overlay);
        }
    }

    fn checkbox(&mut self, rect: Rect2D, colors: &WidgetColors, checked: bool, focused: bool) {
        let box_side = rect.height.min(rect.width).min(16.0);
        let box_rect = Rect2D {
            x: rect.x,
            y: rect.y + (rect.height - box_side) * 0.5,
            width: box_side,
            height: box_side,
        };
        self.fill(box_rect, colors.checkbox_box);
        if checked {
            let px = (box_side * 0.14).ceil();
            self.fill(
                Rect2D {
                    x: box_rect.x + box_side * 0.2,
                    y: box_rect.y + box_side * 0.55,
                    width: box_side * 0.35,
                    height: px,
                },
                colors.check,
            );
            self.fill(
                Rect2D {
                    x: box_rect.x + box_side * 0.5,
                    y: box_rect.y + box_side * 0.25,
                    width: px,
                    height: box_side * 0.4,
                },
                colors.check,
            );
        }
        if focused {
            self.border(box_rect, 1.0, colors.focus_ring);
        }
    }

    fn panel(&mut self, rect: Rect2D, color: [u8; 4]) {
        self.fill(rect, color);
    }

    fn text_field(&mut self, rect: Rect2D, colors: &WidgetColors, focused: bool) {
        // Entry box (inset 2 px) plus caret line at the leading edge
        // when focused.
        let inset = 2.0;
        let box_rect = Rect2D {
            x: rect.x + inset,
            y: rect.y + inset,
            width: rect.width - inset * 2.0,
            height: rect.height - inset * 2.0,
        };
        self.fill(box_rect, colors.checkbox_box);
        if focused {
            let caret_h = (box_rect.height * 0.7).ceil();
            let caret_y = box_rect.y + (box_rect.height - caret_h) * 0.5;
            self.fill(
                Rect2D {
                    x: box_rect.x + 3.0,
                    y: caret_y,
                    width: 1.0,
                    height: caret_h,
                },
                colors.focus_ring,
            );
        }
    }
}

/// How far a shadowed widget's shadow extends beyond its rect
/// (sigma 3, so 3 sigma = 9 px, rounded up to 10). Damage regions
/// touching a shadowed widget must be inflated by this much or stale
/// shadow bytes remain.
pub const SHADOW_MARGIN: f64 = 10.0;

/// Paint the tree constrained to a scene-kit damage plan through any
/// renderer. Region clips are inflated by [`SHADOW_MARGIN`] and
/// pixel-aligned; `take_plan` emits non-overlapping regions, so every
/// pixel is drawn exactly once and the result is byte-identical to a
/// full re-render (proven for both backends by `tests/damage.rs` and
/// `tests/widget_parity.rs`).
pub fn paint_tree_plan_with(
    tree: &WidgetTree,
    renderer: &mut dyn WidgetRenderer,
    colors: &WidgetColors,
    plan: &FramePlan,
) {
    match plan {
        FramePlan::None => {}
        FramePlan::Full => paint_tree_with(tree, renderer, colors),
        FramePlan::Regions(regions) => {
            for region in regions {
                // Inflate by the shadow margin first: shadowed widgets
                // (buttons, select headers) paint up to SHADOW_MARGIN
                // beyond their rect, and a sub-widget-rect region would
                // leave stale shadow bytes. Then pixel-align the clip:
                // a widget rect edge at a fractional pixel still blends
                // into that pixel on a full render, so the damage clip
                // must include it (floor the leading edges, ceil the
                // trailing ones).
                let clip = Rect {
                    x0: (region.x0 - SHADOW_MARGIN).floor(),
                    y0: (region.y0 - SHADOW_MARGIN).floor(),
                    x1: (region.x1 + SHADOW_MARGIN).ceil(),
                    y1: (region.y1 + SHADOW_MARGIN).ceil(),
                };
                renderer.push_clip(Rect2D {
                    x: clip.x0,
                    y: clip.y0,
                    width: clip.x1 - clip.x0,
                    height: clip.y1 - clip.y0,
                });
                paint_tree_with(tree, renderer, colors);
                renderer.pop_clip();
            }
        }
    }
}

/// Paint the tree constrained to a scene-kit damage plan.
///
/// [`FramePlan::Full`] behaves like [`paint_tree`]; [`FramePlan::None`]
/// is a no-op (the surface keeps the previous frame); [`FramePlan::Regions`]
/// paints the whole tree once per region with the painter clipped to
/// that region. `take_plan` emits non-overlapping regions, so every
/// pixel is drawn exactly once and the result is byte-identical to a
/// full re-render (proven by `tests/damage.rs`).
pub fn paint_tree_plan(
    tree: &WidgetTree,
    surface: &mut Surface,
    painter: &mut Painter,
    colors: &WidgetColors,
    plan: &FramePlan,
) {
    match plan {
        FramePlan::None => {}
        FramePlan::Full => paint_tree(tree, surface, painter, colors),
        FramePlan::Regions(regions) => {
            for region in regions {
                // Inflate by the shadow margin first: shadowed widgets
                // (buttons, select headers) paint up to SHADOW_MARGIN
                // beyond their rect, and a sub-widget-rect region would
                // leave stale shadow bytes. Then pixel-align the clip:
                // a widget rect edge at a fractional pixel still blends
                // into that pixel on a full render, so the damage clip
                // must include it (floor the leading edges, ceil the
                // trailing ones).
                let clip = Rect {
                    x0: (region.x0 - SHADOW_MARGIN).floor(),
                    y0: (region.y0 - SHADOW_MARGIN).floor(),
                    x1: (region.x1 + SHADOW_MARGIN).ceil(),
                    y1: (region.y1 + SHADOW_MARGIN).ceil(),
                };
                painter.push_clip(clip);
                paint_tree(tree, surface, painter, colors);
                painter.pop_clip();
            }
        }
    }
}

/// Paint the whole tree: root panel fill, then every widget.
/// Paint the whole tree through any renderer (the strip backend
/// drives its own [`crate::strip_renderer::StripListPainter`] through
/// this).
pub fn paint_tree_with(
    tree: &WidgetTree,
    renderer: &mut dyn WidgetRenderer,
    colors: &WidgetColors,
) {
    let Some(root) = tree.root() else {
        return;
    };
    if let Some(rect) = tree.widget(root).map(|w| w.rect) {
        renderer.panel(rect, colors.surface);
    }
    let root_scroll = match tree.widget(root).map(|w| &w.kind) {
        Some(WidgetKind::ScrollPane { scroll_y }) => Some(*scroll_y),
        _ => None,
    };
    match root_scroll {
        Some(scroll_y) => {
            renderer.push_clip(tree.widget(root).map(|w| w.rect).unwrap_or_default());
            let (pane_y, pane_h) = tree
                .widget(root)
                .map(|w| (w.rect.y, w.rect.height.max(0.0)))
                .unwrap_or((0.0, 0.0));
            let window = (pane_y + scroll_y, pane_y + scroll_y + pane_h);
            paint_children(
                tree,
                Some(root),
                (0.0, -scroll_y),
                &mut *renderer,
                colors,
                Some(window),
            );
            renderer.pop_clip();
        }
        None => paint_children(tree, Some(root), (0.0, 0.0), &mut *renderer, colors, None),
    }
}

/// Paint the whole tree: root panel, then widgets back-to-front.
pub fn paint_tree(
    tree: &WidgetTree,
    surface: &mut Surface,
    painter: &mut Painter,
    colors: &WidgetColors,
) {
    let mut renderer = DrawListPainter {
        surface,
        painter,
        colors: *colors,
    };
    paint_tree_with(tree, &mut renderer, colors);
}

fn paint_children(
    tree: &WidgetTree,
    parent: Option<WidgetRef>,
    offset: (f64, f64),
    renderer: &mut dyn WidgetRenderer,
    colors: &WidgetColors,
    window: Option<(f64, f64)>,
) {
    let Some(parent) = parent else {
        return;
    };
    let mut queue: Vec<WidgetRef> = tree.children_of(parent);
    queue.reverse();
    for r in queue {
        paint_node(tree, r, offset, renderer, colors, window);
    }
}

fn paint_node(
    tree: &WidgetTree,
    r: WidgetRef,
    offset: (f64, f64),
    renderer: &mut dyn WidgetRenderer,
    colors: &WidgetColors,
    window: Option<(f64, f64)>,
) {
    let Some(w) = tree.widget(r) else {
        return;
    };
    // Virtualization-lite: a node whose content rect misses the
    // window band paints nothing (the windowing is pixel-invisible -
    // the node was fully clipped away anyway - and bounds the paint
    // cost by the visible rows, not the row count).
    if let Some((y0, y1)) = window
        && (w.rect.y + w.rect.height < y0 || w.rect.y > y1)
    {
        return;
    }
    let rect = Rect2D {
        x: w.rect.x + offset.0,
        y: w.rect.y + offset.1,
        width: w.rect.width,
        height: w.rect.height,
    };
    let is_scroll = matches!(&w.kind, WidgetKind::ScrollPane { .. });
    match &w.kind {
        WidgetKind::Label { text, px_size } => {
            renderer.label_text(rect, text, *px_size, colors.text);
        }
        WidgetKind::Button { label, .. } => {
            renderer.button_frame(rect, colors, w.focused, w.pressed);
            // The label renders inside the frame with the text color.
            // Previously the label string rode along dead and every
            // button rendered as a blank chip.
            let inset = 8.0;
            let label_rect = Rect2D {
                x: rect.x + inset,
                y: rect.y,
                width: (rect.width - inset * 2.0).max(0.0),
                height: rect.height,
            };
            renderer.label_text(label_rect, label, 14.0, colors.text);
        }
        WidgetKind::Checkbox { checked, .. } => {
            renderer.checkbox(rect, colors, *checked, w.focused);
        }
        WidgetKind::TextField { field, .. } => {
            renderer.text_field(rect, colors, w.focused);
            // The field's text renders inside the box; the focused
            // field's IME preedit renders appended inline (the stock
            // chrome only drew box + caret - typed text was
            // invisible).
            let mut display = field.text().to_string();
            if tree.is_focused(r)
                && let Some(preedit) = tree.preedit()
            {
                display.push_str(preedit);
            }
            let inset = 4.0;
            renderer.label_text(
                Rect2D {
                    x: rect.x + inset,
                    y: rect.y,
                    width: (rect.width - inset * 2.0).max(0.0),
                    height: rect.height,
                },
                &display,
                12.0,
                colors.text,
            );
        }
        WidgetKind::ScrollPane { scroll_y } => {
            renderer.push_clip(rect);
            // Virtualization-lite: the window is the pane's visible
            // content band in the SAME absolute space as the child
            // rects (pane origin + scroll); nested panes intersect it
            // with any enclosing window. The pane's rect.y must be
            // included - child rects are absolute, and a pane at
            // y=204 needs the band [204+scroll, 204+scroll+height],
            // not [scroll, scroll+height] (the kestrel feed lesson).
            let own = (
                rect.y + *scroll_y,
                rect.y + *scroll_y + rect.height.max(0.0),
            );
            let effective = window
                .map(|(y0, y1)| (y0.max(own.0), y1.min(own.1)))
                .unwrap_or(own);
            paint_children(
                tree,
                Some(r),
                (offset.0, offset.1 - *scroll_y),
                renderer,
                colors,
                Some(effective),
            );
            renderer.pop_clip();
        }
        WidgetKind::TabList { tabs, active } => {
            renderer.tab_strip(rect, tabs, *active, colors, w.focused);
        }
        WidgetKind::Menu {
            items, selected, ..
        } => {
            renderer.menu_strip(rect, items, *selected, colors, w.focused);
        }
        WidgetKind::TreeList { items, selected } => {
            renderer.tree_list(rect, items, *selected, colors, w.focused);
        }
        WidgetKind::Select {
            options,
            selected,
            open,
        } => {
            renderer.select(rect, options, *selected, *open, colors, w.focused);
        }
        WidgetKind::StatusBar { segments } => {
            renderer.status_bar(rect, segments, colors);
        }
        WidgetKind::Row { .. } | WidgetKind::Column { .. } | WidgetKind::Spacer => {}
    }
    if !is_scroll {
        paint_children(tree, Some(r), offset, renderer, colors, window);
    }
}

use std::vec::Vec;
