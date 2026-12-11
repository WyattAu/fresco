//! D-02 oracles: real-time cell updates. A streamed cell change
//! repaints exactly that cell: the partial-repaint surface is
//! byte-identical to a fresh full render of the mutated model -
//! everywhere (damage is never a visible change). Change detection
//! gates the repaint (false = skip).

use paint_kit::{Painter, Surface};
use widget_kit::DrawListPainter;
use widget_kit::Rect2D;
use widget_kit::render::WidgetColors;
use widget_kit::table::{Table, VecModel};

const W: usize = 320;
const H: usize = 22 + 18 * 10;

fn model(rows: usize) -> VecModel {
    VecModel::new(
        vec!["sym".to_string(), "px".to_string()],
        (0..rows)
            .map(|r| vec![format!("SYM{r:03}"), format!("{}.50", 100 + r)])
            .collect(),
    )
}

fn full_render(model: &VecModel, scroll: usize) -> Surface {
    let t = Table::default();
    let mut surface = Surface::new(W, H).unwrap_or_default();
    let mut painter = Painter::default();
    let mut dl = DrawListPainter {
        surface: &mut surface,
        painter: &mut painter,
        colors: WidgetColors::default(),
    };
    t.render(
        model,
        &mut dl,
        Rect2D {
            x: 0.0,
            y: 0.0,
            width: W as f64,
            height: H as f64,
        },
        scroll,
        &WidgetColors::default(),
    );
    surface
}

fn render_cell_onto(
    surface: &mut Surface,
    model: &VecModel,
    scroll: usize,
    cell: widget_kit::table::CellId,
) {
    let t = Table::default();
    let mut painter = Painter::default();
    let mut dl = DrawListPainter {
        surface,
        painter: &mut painter,
        colors: WidgetColors::default(),
    };
    t.render_cell(
        model,
        &mut dl,
        Rect2D {
            x: 0.0,
            y: 0.0,
            width: W as f64,
            height: H as f64,
        },
        scroll,
        cell,
        &WidgetColors::default(),
    );
}

#[test]
fn set_cell_detects_changes() {
    let mut model = model(5);
    assert!(model.set_cell(2, 1, "104.00"), "a real change returns true");
    assert!(
        !model.set_cell(2, 1, "104.00"),
        "an identical write returns false (skip the repaint)"
    );
    assert!(
        !model.set_cell(99, 0, "x"),
        "out-of-range row returns false"
    );
    assert!(!model.set_cell(0, 9, "x"), "out-of-range col returns false");
}

#[test]
fn partial_cell_repaint_matches_a_full_render() {
    let scroll = 0;
    let mut model = model(40);

    // Full render, then mutate one cell in the model.
    let mut partial = full_render(&model, scroll);
    assert!(model.set_cell(3, 1, "999.99"), "the change must register");

    // Partial repaint: one cell over the existing surface.
    render_cell_onto(
        &mut partial,
        &model,
        scroll,
        widget_kit::table::CellId { row: 3, col: 1 },
    );

    // Fresh full render of the mutated model.
    let fresh = full_render(&model, scroll);

    // The partial surface equals the fresh render EVERYWHERE -
    // damage is never a visible change.
    assert_eq!(
        partial.data(),
        fresh.data(),
        "partial repaint must match a full render"
    );
    let mut first_diff = None;
    for (i, (a, b)) in partial.data().iter().zip(fresh.data().iter()).enumerate() {
        if a != b {
            first_diff = Some((i, *a, *b));
            break;
        }
    }
    assert_eq!(first_diff, None, "a byte differs");
}

#[test]
fn partial_repaint_works_mid_scroll() {
    let scroll = 9;
    let mut model = model(40);
    let mut partial = full_render(&model, scroll);
    assert!(
        model.set_cell(12, 0, "SYM-EDIT"),
        "the change must register"
    );
    // Row 12 is visible at scroll 9 (12 - 9 = 3 rows down).
    render_cell_onto(
        &mut partial,
        &model,
        scroll,
        widget_kit::table::CellId { row: 12, col: 0 },
    );
    let fresh = full_render(&model, scroll);
    assert_eq!(partial.data(), fresh.data());
    let mut first_diff = None;
    for (i, (a, b)) in partial.data().iter().zip(fresh.data().iter()).enumerate() {
        if a != b {
            first_diff = Some((i, *a, *b));
            break;
        }
    }
    assert_eq!(first_diff, None, "a byte differs");
}

#[test]
fn out_of_view_cell_is_a_noop() {
    let scroll = 0;
    let mut model = model(40);
    let mut partial = full_render(&model, scroll);
    assert!(model.set_cell(30, 1, "555.55"), "the change registers");
    // Row 30 is out of view at scroll 0: render_cell must no-op, and
    // an out-of-view change is invisible at this scroll. The partial
    // surface must equal the fresh full render (which also does not
    // show row 30).
    render_cell_onto(
        &mut partial,
        &model,
        scroll,
        widget_kit::table::CellId { row: 30, col: 1 },
    );
    let fresh = full_render(&model, scroll);
    assert_eq!(partial.data(), fresh.data());
    let mut first_diff = None;
    for (i, (a, b)) in partial.data().iter().zip(fresh.data().iter()).enumerate() {
        if a != b {
            first_diff = Some((i, *a, *b));
            break;
        }
    }
    assert_eq!(first_diff, None, "a byte differs");
}
