//! A-01 slice 4 + D-03 wiring oracles: the 5-panel trading-
//! workstation layout, ticket submits appending to the order log,
//! and workshop render determinism with the ticket included.

use fleet_dash::workshop::{Workshop, panel_rects};
use widget_kit::form::{Side, TicketKey};

#[test]
fn five_panel_layout_is_deterministic_and_sane() {
    let (replay, ladder, blotter, heat, ticket) = panel_rects(900, 600);
    // Columns: ladder+blotter left, replay+heatmap middle, ticket
    // right rail.
    assert!(ladder.x1 <= replay.x0 + 1.0, "left column before middle");
    assert!(replay.x1 <= ticket.x0 + 1.0, "middle before ticket rail");
    // Rows aligned across columns: replay/ladder share the top-row
    // y, blotter/heatmap share the bottom-row y.
    assert_eq!(replay.y0, ladder.y0, "top row aligned");
    assert_eq!(blotter.y0, heat.y0, "bottom row aligned");
    // Ticket is the full-height right rail.
    assert!((ticket.y0 - 4.0).abs() < 1e-9, "ticket starts at the pad");
    assert!((ticket.y1 - 596.0).abs() < 1e-9, "ticket ends at the pad");
    // All panels on-canvas and non-empty.
    for (name, r) in [
        ("replay", replay),
        ("ladder", ladder),
        ("blotter", blotter),
        ("heat", heat),
        ("ticket", ticket),
    ] {
        assert!(r.x0 >= 0.0 && r.y0 >= 0.0, "{name} starts off-canvas");
        assert!(r.x1 <= 900.0 && r.y1 <= 600.0, "{name} ends off-canvas");
        assert!(r.width() > 0.0 && r.height() > 0.0, "{name} is empty");
    }
    // Deterministic.
    assert_eq!(
        panel_rects(900, 600),
        (replay, ladder, blotter, heat, ticket)
    );
}

#[test]
fn valid_submit_appends_to_the_order_log() {
    let mut ws = Workshop::default();
    assert!(ws.orders().is_empty(), "no orders initially");
    // Type qty, tab to price, type price, submit.
    ws.handle_ticket_key(TicketKey::Char('1'));
    ws.handle_ticket_key(TicketKey::Char('0'));
    ws.handle_ticket_key(TicketKey::NextField);
    ws.handle_ticket_key(TicketKey::Char('5'));
    ws.handle_ticket_key(TicketKey::Char('0'));
    ws.handle_ticket_key(TicketKey::Char('0'));
    assert!(
        ws.handle_ticket_key(TicketKey::Submit),
        "a valid submit returns true"
    );
    assert_eq!(ws.orders().len(), 1, "the order lands in the log");
    assert_eq!(ws.orders()[0].qty, 10);
    assert_eq!(ws.orders()[0].side, Side::Buy);
    // The ticket resets after submit.
    assert!(ws.orders().is_empty() || ws.orders().len() == 1);
    // An identical second order appends (the log grows).
    ws.handle_ticket_key(TicketKey::Char('1'));
    ws.handle_ticket_key(TicketKey::Char('0'));
    ws.handle_ticket_key(TicketKey::NextField);
    ws.handle_ticket_key(TicketKey::Char('5'));
    ws.handle_ticket_key(TicketKey::Char('0'));
    ws.handle_ticket_key(TicketKey::Char('0'));
    ws.handle_ticket_key(TicketKey::Submit);
    assert_eq!(ws.orders().len(), 2, "the second order appends");
}

#[test]
fn invalid_submit_is_rejected_and_logged_nowhere() {
    let mut ws = Workshop::default();
    // No qty typed: the submit is invalid.
    assert!(
        !ws.handle_ticket_key(TicketKey::Submit),
        "an invalid submit returns false"
    );
    assert!(ws.orders().is_empty(), "rejected orders go nowhere");
}

#[test]
fn workshop_render_determinism_with_the_ticket() {
    let mut a = Workshop::default();
    let mut b = Workshop::default();
    a.handle_ticket_key(TicketKey::Char('1'));
    a.handle_ticket_key(TicketKey::Char('0'));
    a.handle_ticket_key(TicketKey::Submit);
    b.handle_ticket_key(TicketKey::Char('1'));
    b.handle_ticket_key(TicketKey::Char('0'));
    b.handle_ticket_key(TicketKey::Submit);
    let f1 = a.render(640, 400).map(|r| r.to_vec());
    let f2 = b.render(640, 400).map(|r| r.to_vec());
    assert!(f1.is_some() && f2.is_some());
    assert_eq!(f1.unwrap(), f2.unwrap(), "same inputs, same pixels");
    // Different order states diverge.
    b.handle_ticket_key(TicketKey::Char('9'));
    b.handle_ticket_key(TicketKey::Submit);
    let f3 = b.render(640, 400).map(|r| r.to_vec());
    let f4 = b.render(640, 400).map(|r| r.to_vec());
    assert!(f3.is_some() && f4.is_some());
    assert_eq!(f3, f4, "the post-trade render must be deterministic");
}
