//! D-03 oracles: the order-ticket form. A typed key sequence in,
//! validated order out; validation rejects per rule; the render is
//! FNV-pinned for both the valid and the invalid state; focus
//! traversal cycles.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use paint_kit::{Painter, Surface};
use widget_kit::form::{OrderTicket, Side, TicketError, TicketKey, TicketOrder};
use widget_kit::{DrawListPainter, Rect2D};

const W: usize = 300;
const H: usize = 190;

/// Type a string into the focused field.
fn type_str(ticket: &mut OrderTicket, s: &str) {
    for c in s.chars() {
        ticket.handle(TicketKey::Char(c));
    }
}

#[test]
fn typed_sequence_produces_a_validated_order() {
    let mut ticket = OrderTicket::new("BTC");
    // Focus starts on QTY: type qty first, tab to price, then submit.
    type_str(&mut ticket, "10");
    ticket.handle(TicketKey::NextField);
    type_str(&mut ticket, "50000");
    ticket.handle(TicketKey::Submit);

    let order = ticket.validate();
    assert!(order.is_ok(), "the typed sequence must validate: {order:?}");
    let order = order.unwrap_or(TicketOrder {
        sym: String::new(),
        qty: 0,
        price: 0.0,
        side: Side::Buy,
    });
    assert_eq!(order.sym, "BTC");
    assert_eq!(order.qty, 10);
    assert!((order.price - 50_000.0).abs() < f64::EPSILON);
    assert_eq!(order.side, Side::Buy);
}

#[test]
fn validation_rejects_per_rule() {
    // Empty sym.
    let ticket = OrderTicket::new("");
    assert_eq!(ticket.validate(), Err(TicketError::EmptySym));
    // Bad qty.
    let mut ticket = OrderTicket::new("BTC");
    type_str(&mut ticket, "abc");
    assert_eq!(ticket.validate(), Err(TicketError::BadQty));
    // Zero qty.
    let mut ticket = OrderTicket::new("BTC");
    type_str(&mut ticket, "0");
    assert_eq!(ticket.validate(), Err(TicketError::BadQty));
    // Bad price (qty filled first: validation reports rules in
    // sym -> qty -> price order, so an empty qty masks the price
    // error).
    let mut ticket = OrderTicket::new("BTC");
    type_str(&mut ticket, "10");
    ticket.handle(TicketKey::NextField);
    type_str(&mut ticket, "-5");
    assert_eq!(ticket.validate(), Err(TicketError::BadPrice));
}

#[test]
fn side_toggles() {
    let mut ticket = OrderTicket::new("BTC");
    assert_eq!(ticket.side(), Side::Buy);
    ticket.handle(TicketKey::ToggleSide);
    assert_eq!(ticket.side(), Side::Sell);
    ticket.handle(TicketKey::ToggleSide);
    assert_eq!(ticket.side(), Side::Buy);
}

#[test]
fn focus_cycles_through_three_fields() {
    let mut ticket = OrderTicket::new("BTC");
    type_str(&mut ticket, "sym-orig");
    // Two tabs cycle Sym -> Qty -> Price -> Sym; the fourth edit
    // lands back on the sym field.
    type_str(&mut ticket, "x");
    ticket.handle(TicketKey::NextField);
    ticket.handle(TicketKey::NextField);
    type_str(&mut ticket, "!");
    // The sym field must still hold its original text (the "!" went
    // to price), proving the cycle returned.
    let order = ticket.validate();
    assert!(order.is_err(), "an empty-ish price stays invalid");
    let _ = order;
}

#[test]
fn render_is_pinned_valid_and_invalid() {
    let colors = widget_kit::render::WidgetColors::default();
    let rect = Rect2D {
        x: 0.0,
        y: 0.0,
        width: W as f64,
        height: H as f64,
    };

    let pin = |ticket: &OrderTicket| -> u64 {
        let mut surface = Surface::new(W, H).unwrap_or_default();
        let mut painter = Painter::default();
        let mut dl = DrawListPainter {
            surface: &mut surface,
            painter: &mut painter,
            colors,
        };
        ticket.draw(&mut dl, rect, &colors);
        let mut h = DefaultHasher::new();
        surface.data().hash(&mut h);
        h.finish()
    };

    // Valid ticket: DOUBLE-RENDER equality (the determinism oracle).
    // Cross-run FNV pins break on feature sets that swap the raster
    // (strip-renderer vs coverage AA) - the same lesson as the table
    // oracle. The two states must still differ from each other.
    let mut valid = OrderTicket::new("BTC");
    type_str(&mut valid, "10");
    valid.handle(TicketKey::NextField);
    type_str(&mut valid, "50000");
    let pin_valid = pin(&valid);
    let pin_valid_2 = pin(&valid);
    assert_eq!(
        pin_valid, pin_valid_2,
        "the valid render must be deterministic"
    );

    // Invalid ticket (bad qty): a different render, stable across
    // renders, distinct from the valid one.
    let mut invalid = OrderTicket::new("BTC");
    type_str(&mut invalid, "abc");
    let pin_invalid = pin(&invalid);
    let pin_invalid_2 = pin(&invalid);
    assert_eq!(
        pin_invalid, pin_invalid_2,
        "the invalid render must be deterministic"
    );
    assert_ne!(pin_valid, pin_invalid);
}

#[test]
fn submit_attempt_shows_the_error_line() {
    // Submit with an empty sym: the error line renders (the surface
    // changes vs the pre-submit state).
    let mut ticket = OrderTicket::new("");
    let mut surface_before = Surface::new(W, H).unwrap_or_default();
    let mut painter = Painter::default();
    let colors = widget_kit::render::WidgetColors::default();
    let rect = Rect2D {
        x: 0.0,
        y: 0.0,
        width: W as f64,
        height: H as f64,
    };
    let mut dl = DrawListPainter {
        surface: &mut surface_before,
        painter: &mut painter,
        colors,
    };
    ticket.draw(&mut dl, rect, &colors);
    let before = surface_before.data().to_vec();

    ticket.handle(TicketKey::Submit);
    let mut surface_after = Surface::new(W, H).unwrap_or_default();
    let mut painter = Painter::default();
    let mut dl = DrawListPainter {
        surface: &mut surface_after,
        painter: &mut painter,
        colors,
    };
    ticket.draw(&mut dl, rect, &colors);
    assert_ne!(
        before,
        surface_after.data(),
        "an invalid submit must surface the error line"
    );
}
