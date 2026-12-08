//! The GPU widget renderer (1.1 increment 1): an adapter that feeds
//! widget-kit's [`WidgetRenderer`] draw calls into the Vello-recording
//! [`GpuPainter`], so the widget tree can be painted entirely on the
//! GPU. Text (`label_text`) is skipped in increment 1 (the glyph
//! atlas is increment 2) and the text-bearing chrome helpers
//! (tab_strip / select / tree_list) draw their frames only - both
//! counted, never silently dropped.
//!
//! Parity is oracle-checked: a text-free widget corpus renders
//! through the CPU `DrawListPainter` and through this renderer +
//! [`OffscreenGpu`], compared with the GP-3 block-mean metric.

use paint_kit::{Rect, Solid};
use widget_kit::Rect2D;
use widget_kit::render::{WidgetColors, WidgetRenderer};

use crate::GpuPainter;
use paint_kit::painter::PaintBackend;

/// Counters for the ops this renderer cannot yet draw.
#[derive(Clone, Copy, Debug, Default)]
pub struct GpuRenderCounters {
    /// Glyph draws skipped (the text glyph atlas is increment 2).
    pub text_skipped: u64,
    /// Text-bearing chrome helpers drawn as frames only.
    pub composite_approximated: u64,
}

/// The GPU-side [`WidgetRenderer`]: records widget draw calls into a
/// [`GpuPainter`] scene.
pub struct GpuWidgetRenderer {
    /// The recording backend.
    pub painter: GpuPainter,
    /// What was skipped or approximated.
    pub counters: GpuRenderCounters,
}

impl Default for GpuWidgetRenderer {
    fn default() -> Self {
        Self {
            painter: GpuPainter::new(0.25),
            counters: GpuRenderCounters::default(),
        }
    }
}

fn to_rect(r: Rect2D) -> Rect {
    Rect::from_size(
        paint_kit::Vec2::new(r.x, r.y),
        paint_kit::Vec2::new(r.width.max(0.0), r.height.max(0.0)),
    )
}

fn solid(color: [u8; 4]) -> paint_kit::Paint {
    paint_kit::Paint::from(Solid::new(color))
}

/// A no-op surface: the GpuPainter records into its scene and never
/// touches the surface argument.
fn dummy_surface() -> paint_kit::Surface {
    paint_kit::Surface::new(1, 1).unwrap_or_default()
}

impl WidgetRenderer for GpuWidgetRenderer {
    fn label_text(&mut self, _rect: Rect2D, _text: &str, _px_size: f64, _color: [u8; 4]) {
        // Increment 2: the glyph atlas. Counted, never silent.
        self.counters.text_skipped += 1;
    }

    fn label_box(&mut self, rect: Rect2D, color: [u8; 4]) {
        let mut s = dummy_surface();
        self.painter.fill_rect(&mut s, to_rect(rect), &solid(color));
    }

    fn button_frame(&mut self, rect: Rect2D, colors: &WidgetColors, focused: bool, pressed: bool) {
        let mut s = dummy_surface();
        if focused {
            // Focus ring: a slightly larger round rect under the button.
            let ring = Rect2D {
                x: rect.x - 2.0,
                y: rect.y - 2.0,
                width: rect.width + 4.0,
                height: rect.height + 4.0,
            };
            self.painter
                .fill_round_rect(&mut s, to_rect(ring), 6.0, &solid(colors.focus_ring));
        }
        self.painter
            .fill_round_rect(&mut s, to_rect(rect), 4.0, &solid(colors.button));
        if pressed {
            self.painter.fill_round_rect(
                &mut s,
                to_rect(rect),
                4.0,
                &solid(colors.pressed_overlay),
            );
        }
    }

    fn checkbox(&mut self, rect: Rect2D, colors: &WidgetColors, checked: bool, focused: bool) {
        let mut s = dummy_surface();
        let box_rect = Rect2D {
            x: rect.x,
            y: rect.y + (rect.height - 14.0) * 0.5,
            width: 14.0,
            height: 14.0,
        };
        self.painter
            .fill_round_rect(&mut s, to_rect(box_rect), 3.0, &solid(colors.checkbox_box));
        if checked {
            let mark = Rect2D {
                x: box_rect.x + 3.0,
                y: box_rect.y + 3.0,
                width: 8.0,
                height: 8.0,
            };
            self.painter
                .fill_rect(&mut s, to_rect(mark), &solid(colors.check));
        }
        if focused {
            self.painter
                .fill_rect(&mut s, to_rect(rect), &solid(colors.focus_ring));
        }
    }

    fn panel(&mut self, rect: Rect2D, color: [u8; 4]) {
        let mut s = dummy_surface();
        self.painter.fill_rect(&mut s, to_rect(rect), &solid(color));
    }

    fn text_field(&mut self, rect: Rect2D, colors: &WidgetColors, focused: bool) {
        let mut s = dummy_surface();
        self.painter
            .fill_rect(&mut s, to_rect(rect), &solid(colors.checkbox_box));
        if focused {
            let caret = Rect2D {
                x: rect.x + 4.0,
                y: rect.y + 4.0,
                width: 1.5,
                height: rect.height - 8.0,
            };
            self.painter
                .fill_rect(&mut s, to_rect(caret), &solid(colors.text));
        }
    }

    fn push_clip(&mut self, rect: Rect2D) {
        self.painter.push_clip(to_rect(rect));
    }

    fn pop_clip(&mut self) {
        self.painter.pop_clip();
    }

    fn tab_strip(
        &mut self,
        rect: Rect2D,
        tabs: &[String],
        active: usize,
        colors: &WidgetColors,
        _focused: bool,
    ) {
        self.counters.composite_approximated += 1;
        let mut s = dummy_surface();
        self.painter
            .fill_rect(&mut s, to_rect(rect), &solid(colors.surface));
        let n = tabs.len().max(1);
        let width = rect.width / n as f64;
        for i in 0..tabs.len() {
            let x = rect.x + width * i as f64;
            let tab = Rect2D {
                x,
                y: rect.y,
                width,
                height: rect.height,
            };
            let color = if i == active {
                colors.button
            } else {
                colors.surface
            };
            self.painter.fill_rect(&mut s, to_rect(tab), &solid(color));
        }
    }

    fn select(
        &mut self,
        rect: Rect2D,
        options: &[String],
        selected: usize,
        open: bool,
        colors: &WidgetColors,
        _focused: bool,
    ) {
        self.counters.composite_approximated += 1;
        let mut s = dummy_surface();
        let header = Rect2D {
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: 24.0_f64.min(rect.height),
        };
        self.painter
            .fill_rect(&mut s, to_rect(header), &solid(colors.button));
        if open {
            let row_h = 24.0_f64.min(rect.height);
            for i in 0..options.len() {
                if i >= 20 {
                    break; // bounded output
                }
                let row = Rect2D {
                    x: rect.x,
                    y: rect.y + row_h * (i as f64 + 1.0),
                    width: rect.width,
                    height: row_h,
                };
                let color = if i == selected {
                    colors.focus_ring
                } else {
                    colors.surface
                };
                self.painter.fill_rect(&mut s, to_rect(row), &solid(color));
            }
        }
    }

    fn tree_list(
        &mut self,
        rect: Rect2D,
        items: &[widget_kit::TreeItem],
        selected: usize,
        colors: &WidgetColors,
        _focused: bool,
    ) {
        self.counters.composite_approximated += 1;
        let mut s = dummy_surface();
        self.painter
            .fill_rect(&mut s, to_rect(rect), &solid(colors.surface));
        let row_h = 24.0_f64;
        for (i, item) in items.iter().enumerate() {
            if i >= 20 {
                break; // bounded output
            }
            let row = Rect2D {
                x: rect.x,
                y: rect.y + row_h * i as f64,
                width: rect.width,
                height: row_h,
            };
            let color = if i == selected {
                colors.focus_ring
            } else {
                colors.surface
            };
            self.painter.fill_rect(&mut s, to_rect(row), &solid(color));
            let _ = item;
        }
    }
}
