//! D-01: the virtualized table. Windowed paint over arbitrarily
//! large models - the render touches only the visible rows, so paint
//! cost is independent of total row count (the oracle proves it with
//! a counting renderer). Renders through `&mut dyn WidgetRenderer`:
//! the CPU raster and the recorded GPU scene take identical code.
//!
//! Scroll is in whole rows (deterministic, no px rounding); the row
//! strip at scroll N renders identically to the same rows under any
//! other scroll offset (the strip oracle pins that).

use crate::render::{WidgetColors, WidgetRenderer};
use crate::{Rect2D, Size2D};

/// The table's data. `cell` is called only for visible cells - a
/// model may lazily fetch, and the oracle asserts no full scan
/// happens.
pub trait TableModel {
    /// Total row count (may be huge; nothing iterates it).
    fn rows(&self) -> usize;
    /// Column count.
    fn cols(&self) -> usize;
    /// Header text for a column.
    fn header(&self, col: usize) -> &str;
    /// Cell text. `row` < [`Self::rows`], `col` < [`Self::cols`].
    fn cell(&self, row: usize, col: usize) -> &str;
}

/// A [`TableModel`] over owned strings.
#[derive(Debug, Clone, Default)]
pub struct VecModel {
    headers: Vec<String>,
    rows: Vec<Vec<String>>,
}

impl VecModel {
    /// Build from headers and a rectangular row set. Rows shorter
    /// than `headers` render empty cells; longer rows truncate.
    #[must_use]
    pub fn new(headers: Vec<String>, rows: Vec<Vec<String>>) -> Self {
        Self { headers, rows }
    }
}

impl TableModel for VecModel {
    fn rows(&self) -> usize {
        self.rows.len()
    }

    fn cols(&self) -> usize {
        self.headers.len()
    }

    fn header(&self, col: usize) -> &str {
        self.headers.get(col).map(String::as_str).unwrap_or("")
    }

    fn cell(&self, row: usize, col: usize) -> &str {
        self.rows
            .get(row)
            .and_then(|r| r.get(col))
            .map(String::as_str)
            .unwrap_or("")
    }
}

/// Virtualized table geometry + rendering.
#[derive(Debug, Clone)]
pub struct Table {
    /// Row height in px.
    pub row_h: f64,
    /// Header height in px (0 hides the header).
    pub header_h: f64,
    /// Text size in px.
    pub px_size: f64,
}

impl Default for Table {
    fn default() -> Self {
        Self {
            row_h: 18.0,
            header_h: 22.0,
            px_size: 13.0,
        }
    }
}

/// Zebra background for even rows.
const ZEBRA: [u8; 4] = [30, 33, 41, 255];

impl Table {
    /// Visible rows for a viewport of `rect` (excludes the header).
    #[must_use]
    pub fn visible_rows(&self, rect: Rect2D) -> usize {
        let body_h = (rect.height - self.header_h).max(0.0);
        (body_h / self.row_h).floor() as usize
    }

    /// Render the table over `model` into `rect`, starting at
    /// `scroll` (the first visible row index, clamped).
    pub fn render(
        &self,
        model: &dyn TableModel,
        renderer: &mut dyn WidgetRenderer,
        rect: Rect2D,
        scroll: usize,
        colors: &WidgetColors,
    ) {
        if rect.width <= 0.0 || rect.height <= 0.0 {
            return;
        }
        let cols = model.cols();
        if cols == 0 {
            return;
        }
        renderer.panel(rect, colors.surface);
        renderer.push_clip(rect);
        let col_w = rect.width / cols as f64;
        let mut y = rect.y;
        let total_rows = model.rows();
        let scroll = scroll.min(total_rows);
        // Header.
        if self.header_h > 0.0 {
            for col in 0..cols {
                let hx = rect.x + col_w * col as f64;
                renderer.label_box(
                    Rect2D {
                        x: hx,
                        y,
                        width: col_w,
                        height: self.header_h,
                    },
                    colors.button,
                );
                renderer.label_text(
                    Rect2D {
                        x: hx + 4.0,
                        y,
                        width: col_w - 8.0,
                        height: self.header_h,
                    },
                    model.header(col),
                    self.px_size,
                    colors.text,
                );
            }
            y += self.header_h;
        }
        // Windowed rows: only the visible slice is drawn. The model
        // never sees a row index outside [scroll, scroll + visible).
        let visible = self.visible_rows(rect);
        let last = (scroll + visible).min(total_rows);
        for row in scroll..last {
            // Zebra by ABSOLUTE row: a row keeps its stripe under any
            // scroll (the strip oracle pins this).
            let zebra = row % 2 == 1;
            for col in 0..cols {
                let cx = rect.x + col_w * col as f64;
                let cell_rect = Rect2D {
                    x: cx,
                    y,
                    width: col_w,
                    height: self.row_h,
                };
                if zebra {
                    renderer.label_box(cell_rect, ZEBRA);
                }
                renderer.label_text(
                    Rect2D {
                        x: cx + 4.0,
                        y,
                        width: col_w - 8.0,
                        height: self.row_h,
                    },
                    model.cell(row, col),
                    self.px_size,
                    colors.text,
                );
            }
            y += self.row_h;
        }
        renderer.pop_clip();
    }

    /// Convenience: the viewport size that fits `rows` rows.
    #[must_use]
    pub fn viewport_for(&self, rows: usize) -> Size2D {
        Size2D {
            width: 320.0,
            height: self.header_h + self.row_h * rows as f64,
        }
    }
}
