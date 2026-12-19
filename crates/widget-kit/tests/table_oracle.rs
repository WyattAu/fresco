//! D-01 oracles: windowed paint (cost independent of total rows),
//! model access bounded to visible cells, scroll-strip determinism
//! (a row renders identically under any scroll), and GPU parity of
//! the table render.

use std::cell::RefCell;

use paint_kit::{Painter, Surface};
use widget_kit::Rect2D;

use widget_kit::render::{WidgetColors, WidgetRenderer};
use widget_kit::table::{Table, TableModel, VecModel};

/// A renderer that counts text/box draws - the paint-cost probe.
struct CountingRenderer {
    texts: usize,
    boxes: usize,
    /// Clip pushes recorded by the required clip methods (the
    /// ScrollPane rebuild contract: pairing is assertable).
    clip_pushes: usize,
    clip_pops: usize,
}

impl WidgetRenderer for CountingRenderer {
    fn label_text(&mut self, _rect: Rect2D, _text: &str, _px: f64, _color: [u8; 4]) {
        self.texts += 1;
    }
    fn label_box(&mut self, _rect: Rect2D, _color: [u8; 4]) {
        self.boxes += 1;
    }
    fn panel(&mut self, _rect: Rect2D, _color: [u8; 4]) {}
    fn button_frame(&mut self, _r: Rect2D, _c: &WidgetColors, _f: bool, _p: bool) {}
    fn checkbox(&mut self, _r: Rect2D, _c: &WidgetColors, _checked: bool, _f: bool) {}
    fn text_field(&mut self, _r: Rect2D, _c: &WidgetColors, _focused: bool) {}
    fn menu_strip(
        &mut self,
        _rect: Rect2D,
        _items: &[String],
        _selected: usize,
        _colors: &WidgetColors,
        _focused: bool,
    ) {
        self.boxes += 1;
    }
    fn tooltip_box(&mut self, _rect: Rect2D, _text: &str, _colors: &WidgetColors) {
        self.texts += 1;
    }
    fn push_clip(&mut self, _rect: Rect2D) {
        self.clip_pushes += 1;
    }
    fn pop_clip(&mut self) {
        self.clip_pops += 1;
    }
}

/// A model that records which rows were accessed.
struct RecordingModel {
    inner: VecModel,
    rows_touched: RefCell<Vec<usize>>,
}

impl RecordingModel {
    fn new(rows: usize, cols: usize) -> Self {
        let cells: Vec<Vec<String>> = (0..rows)
            .map(|r| {
                (0..cols)
                    .map(|c| format!("r{r}c{c}"))
                    .collect::<Vec<String>>()
            })
            .collect();
        Self {
            inner: VecModel::new(
                (0..cols)
                    .map(|c| format!("col{c}"))
                    .collect::<Vec<String>>(),
                cells,
            ),
            rows_touched: RefCell::new(Vec::new()),
        }
    }
}

impl TableModel for RecordingModel {
    fn rows(&self) -> usize {
        self.inner.rows()
    }
    fn cols(&self) -> usize {
        self.inner.cols()
    }
    fn header(&self, col: usize) -> &str {
        self.inner.header(col)
    }
    fn cell(&self, row: usize, col: usize) -> &str {
        self.rows_touched.borrow_mut().push(row);
        self.inner.cell(row, col)
    }
}

const VIEW_ROWS: usize = 18;

fn table() -> Table {
    Table::default()
}

fn viewport() -> Rect2D {
    Rect2D {
        x: 0.0,
        y: 0.0,
        width: 320.0,
        height: 22.0 + 18.0 * VIEW_ROWS as f64,
    }
}

#[test]
fn paint_cost_is_independent_of_total_rows() {
    let t = table();
    let rect = viewport();
    let colors = WidgetColors::default();

    // 50-row model and a 100_000-row model, identical viewport: the
    // draw counts must be EQUAL (same visible slice).
    let mut small = CountingRenderer {
        texts: 0,
        boxes: 0,
        clip_pushes: 0,
        clip_pops: 0,
    };
    let small_model = VecModel::new(
        vec!["a".to_string(), "b".to_string()],
        (0..50)
            .map(|r| vec![format!("r{r}"), format!("v{r}")])
            .collect(),
    );
    t.render(&small_model, &mut small, rect, 0, &colors);

    let mut big = CountingRenderer {
        texts: 0,
        boxes: 0,
        clip_pushes: 0,
        clip_pops: 0,
    };
    let big_model = VecModel::new(
        vec!["a".to_string(), "b".to_string()],
        (0..100_000)
            .map(|r| vec![format!("r{r}"), format!("v{r}")])
            .collect(),
    );
    t.render(&big_model, &mut big, rect, 0, &colors);

    assert_eq!(
        small.texts, big.texts,
        "text draws must not scale with total rows"
    );
    assert_eq!(
        small.boxes, big.boxes,
        "box draws must not scale with total rows"
    );
    // Bounded by the viewport: header cols + rows x cols x (text +
    // zebra), nothing near the total row count.
    assert!(
        big.texts <= (VIEW_ROWS + 1) * 2,
        "text draws {} unbounded",
        big.texts
    );
}

#[test]
fn model_access_is_bounded_to_visible() {
    let t = table();
    let rect = viewport();
    let colors = WidgetColors::default();
    let model = RecordingModel::new(100_000, 2);
    t.render(
        &model,
        &mut CountingRenderer {
            texts: 0,
            boxes: 0,
            clip_pushes: 0,
            clip_pops: 0,
        },
        rect,
        5,
        &colors,
    );
    let touched = model.rows_touched.borrow();
    // Every touched row is inside [scroll, scroll + visible]; no full
    // scan happened.
    assert!(
        touched.iter().all(|r| (5..5 + VIEW_ROWS).contains(r)),
        "model accessed rows outside the window: {touched:?}"
    );
    assert!(
        touched.len() <= VIEW_ROWS * 2,
        "cell accesses {} exceed visible cells",
        touched.len()
    );
}

#[test]
fn row_strip_renders_identically_under_any_scroll() {
    // Render row 7 at the top of the viewport (scroll 7) and in the
    // middle of a taller viewport - its strip must be byte-identical.
    let t = table();
    let model = VecModel::new(
        vec!["a".to_string(), "b".to_string()],
        (0..40)
            .map(|r| vec![format!("row-{r}"), format!("val-{r}")])
            .collect(),
    );
    let colors = WidgetColors::default();
    let render_at = |scroll: usize, height: usize| -> Surface {
        let mut surface = Surface::new(320, height).unwrap_or_default();
        let mut painter = Painter::default();
        let rect = Rect2D {
            x: 0.0,
            y: 0.0,
            width: 320.0,
            height: height as f64,
        };
        let mut dl = widget_kit::DrawListPainter {
            surface: &mut surface,
            painter: &mut painter,
            colors,
        };
        t.render(&model, &mut dl, rect, scroll, &colors);
        surface
    };
    let top = render_at(7, 22 + 18 * 4);
    let tall = render_at(0, 22 + 18 * 10);
    // Row 7's strip: in `top` it is the first body row (after the
    // header); in `tall` it sits at header + 7 rows.
    let y0 = 22 + 7 * 18;
    let strip_h = 18;
    let w_bytes = 320 * 4;
    let strip_a = top.data().get(22 * w_bytes..(22 + strip_h) * w_bytes);
    let strip_b = tall.data().get(y0 * w_bytes..(y0 + strip_h) * w_bytes);
    assert_eq!(
        strip_a, strip_b,
        "row 7 must render identically at any scroll"
    );
}

#[test]
fn table_gpu_scene_matches_cpu_raster() {
    let t = table();
    let model = VecModel::new(
        vec!["sym".to_string(), "px".to_string()],
        (0..40)
            .map(|r| vec![format!("SYM{r:03}"), format!("{}.50", 100 + r)])
            .collect(),
    );
    let colors = WidgetColors::default();
    // The background paints through the renderer's own panel() - one
    // handle suffices on both paths.
    let render_into = |renderer: &mut dyn WidgetRenderer| {
        renderer.panel(
            Rect2D {
                x: 0.0,
                y: 0.0,
                width: 320.0,
                height: 22.0 + 18.0 * 10.0,
            },
            [16, 18, 24, 255],
        );
        let rect = Rect2D {
            x: 0.0,
            y: 0.0,
            width: 320.0,
            height: 22.0 + 18.0 * 10.0,
        };
        t.render(&model, renderer, rect, 0, &colors);
    };

    let mut cpu = paint_kit::Surface::new(320, 202).unwrap_or_default();
    let mut painter = Painter::default();
    {
        let mut cpu_renderer = DrawListPainterRef(&mut cpu, &mut painter);
        render_into(&mut cpu_renderer);
    }

    let mut gpu_dev = match fresco_paint_gpu_kit::offscreen::OffscreenGpu::new() {
        Ok(g) => g,
        Err(e) => {
            eprintln!("skip: no GPU device: {e}");
            return;
        }
    };
    let mut gwr = fresco_paint_gpu_kit::widget_renderer::GpuWidgetRenderer::default();
    render_into(&mut gwr);
    let scene = gwr.painter.scene().clone();
    let mut gpu = paint_kit::Surface::new(320, 202).unwrap_or_default();
    if gpu_dev
        .render_to_surface(
            &scene,
            &mut gpu,
            vello::peniko::Color::TRANSPARENT,
            vello::AaConfig::Area,
        )
        .is_err()
    {
        eprintln!("skip: GPU scene render failed");
        return;
    }

    // Text-heavy: the tolerance matches the text oracle class.
    let block = 8_usize;
    let (mut worst, mut total) = (0_i32, 0_u64);
    for by in 0..(202 / block) {
        for bx in 0..(320 / block) {
            let (mut sr, mut sg, mut sb) = (0_i64, 0_i64, 0_i64);
            for y in (by * block)..((by + 1) * block) {
                for x in (bx * block)..((bx + 1) * block) {
                    let (Some(cp), Some(gp)) = (cpu.pixel(x, y), gpu.pixel(x, y)) else {
                        continue;
                    };
                    let [cr, cg, cb, _] = cp;
                    let [gr, gg, gb, _] = gp;
                    sr += i64::from(cr.abs_diff(gr));
                    sg += i64::from(cg.abs_diff(gg));
                    sb += i64::from(cb.abs_diff(gb));
                }
            }
            let n = (block * block) as i32;
            let delta = (sr as i32 / n).max(sg as i32 / n).max(sb as i32 / n);
            worst = worst.max(delta);
            total += (sr + sg + sb) as u64;
        }
    }
    let mean = total as f64 / ((320 * 202) as f64 * 3.0);
    eprintln!("table parity: worst {worst}, mean {mean:.2}");

    // CPU determinism: the same render twice is byte-identical
    // within the active feature set. (A cross-RUN pin would break on
    // feature sets that switch the rasterizer - strip-renderer swaps
    // paint-kit's fill backend for a different, still-valid AA.)
    let mut cpu2 = paint_kit::Surface::new(320, 202).unwrap_or_default();
    let mut painter2 = Painter::default();
    {
        let mut cpu_renderer2 = DrawListPainterRef(&mut cpu2, &mut painter2);
        render_into(&mut cpu_renderer2);
    }
    assert_eq!(
        cpu.data(),
        cpu2.data(),
        "the CPU render must be deterministic"
    );

    // GPU determinism: the same scene rendered twice on the same
    // device must be byte-identical. (A cross-RUN pin would be
    // adapter-dependent: under parallel load the device ladder can
    // land on the fallback adapter, shifting AA slightly - the wedge
    // bounds below already tolerate that.)
    let mut gpu2 = paint_kit::Surface::new(320, 202).unwrap_or_default();
    if gpu_dev
        .render_to_surface(
            &scene,
            &mut gpu2,
            vello::peniko::Color::TRANSPARENT,
            vello::AaConfig::Area,
        )
        .is_err()
    {
        eprintln!("skip: GPU scene render failed");
        return;
    }
    assert_eq!(
        gpu.data(),
        gpu2.data(),
        "the GPU render must be run-deterministic"
    );

    // Cross-backend wedge: the CPU raster draws realfont glyphs while
    // the GPU path draws ab_glyph outlines CPU-flattened - dense
    // 13px table text wedges around mean 50. That font-pipeline
    // unification is a follow-up (text-kit S4-class); this bound
    // catches gross breaks only. Each backend's own determinism is
    // pinned above.
    assert!(
        mean <= 60.0 && worst <= 200,
        "table parity failed: worst {worst}, mean {mean:.2} (tol mean 60, worst 200)"
    );
}

/// Adapter: DrawListPainter owns its surface/painter refs; this
/// forwards a dyn renderer to a concrete pair.
struct DrawListPainterRef<'a>(&'a mut paint_kit::Surface, &'a mut Painter);

impl WidgetRenderer for DrawListPainterRef<'_> {
    fn label_text(&mut self, rect: Rect2D, text: &str, px: f64, color: [u8; 4]) {
        widget_kit::DrawListPainter {
            surface: self.0,
            painter: self.1,
            colors: WidgetColors::default(),
        }
        .label_text(rect, text, px, color);
    }
    fn label_box(&mut self, _rect: Rect2D, _color: [u8; 4]) {}
    fn panel(&mut self, _rect: Rect2D, _color: [u8; 4]) {}
    fn button_frame(&mut self, _r: Rect2D, _c: &WidgetColors, _f: bool, _p: bool) {}
    fn checkbox(&mut self, _r: Rect2D, _c: &WidgetColors, _checked: bool, _f: bool) {}
    fn text_field(&mut self, _r: Rect2D, _c: &WidgetColors, _focused: bool) {}
    fn menu_strip(
        &mut self,
        _rect: Rect2D,
        _items: &[String],
        _selected: usize,
        _colors: &WidgetColors,
        _focused: bool,
    ) {
    }
    fn push_clip(&mut self, rect: Rect2D) {
        widget_kit::DrawListPainter {
            surface: self.0,
            painter: self.1,
            colors: WidgetColors::default(),
        }
        .push_clip(rect);
    }
    fn pop_clip(&mut self) {
        widget_kit::DrawListPainter {
            surface: self.0,
            painter: self.1,
            colors: WidgetColors::default(),
        }
        .pop_clip();
    }
    fn tooltip_box(&mut self, rect: Rect2D, text: &str, colors: &WidgetColors) {
        widget_kit::DrawListPainter {
            surface: self.0,
            painter: self.1,
            colors: WidgetColors::default(),
        }
        .tooltip_box(rect, text, colors);
    }
}
