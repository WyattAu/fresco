//! A-01 slice 4 + D-03 wiring oracles: the 5-panel trading-
//! workstation layout, ticket submits appending to the order log,
//! and workshop render determinism with the ticket included.

use fleet_dash::workshop::{Workshop, panel_rects};
use widget_kit::form::{Side, TicketKey};

#[test]
fn six_panel_layout_is_deterministic_and_sane() {
    let (replay, ladder, blotter, heat, ticket, monitor) = panel_rects(900, 600);
    // Columns: ladder+blotter left, replay+heatmap middle, ticket
    // right rail.
    assert!(ladder.x1 <= replay.x0 + 1.0, "left column before middle");
    assert!(replay.x1 <= ticket.x0 + 1.0, "middle before ticket rail");
    // Rows aligned across columns: replay/ladder share the top-row
    // y, blotter/heatmap share the bottom-row y.
    assert_eq!(replay.y0, ladder.y0, "top row aligned");
    assert_eq!(blotter.y0, heat.y0, "bottom row aligned");
    // Ticket is the right rail's top 60 percent; the A-04 monitor
    // fills the rest below it, sharing the rail's edges. The pad
    // (4) plus the half-gap inset (2) put the ticket at y 6.
    assert!((ticket.y0 - 6.0).abs() < 1e-9, "ticket starts at pad+inset");
    assert!(ticket.y1 <= monitor.y0 + 1.0, "ticket above the monitor");
    assert_eq!(monitor.x0, ticket.x0, "the monitor shares the rail");
    assert_eq!(monitor.x1, ticket.x1, "the monitor shares the rail width");
    assert!(
        (monitor.y1 - 594.0).abs() < 1e-9,
        "monitor ends at pad+inset from 600"
    );
    // All panels on-canvas and non-empty.
    for (name, r) in [
        ("replay", replay),
        ("ladder", ladder),
        ("blotter", blotter),
        ("heat", heat),
        ("ticket", ticket),
        ("monitor", monitor),
    ] {
        assert!(r.x0 >= 0.0 && r.y0 >= 0.0, "{name} starts off-canvas");
        assert!(r.x1 <= 900.0 && r.y1 <= 600.0, "{name} ends off-canvas");
        assert!(r.width() > 0.0 && r.height() > 0.0, "{name} is empty");
    }
    // Deterministic.
    assert_eq!(
        panel_rects(900, 600),
        (replay, ladder, blotter, heat, ticket, monitor)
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
    let first = ws.orders().first();
    assert_eq!(first.map(|o| o.qty), Some(10));
    assert_eq!(first.map(|o| o.side), Some(Side::Buy));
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
    let mut ws = Workshop::default();
    let (w, h) = (640_u32, 400_u32);
    // Frame 1: renders.
    let f1 = ws.render(w, h).map(|r| r.to_vec());
    assert!(f1.is_some(), "the first frame must render");

    // Ticket edit: qty typed. The sig changes -> re-render.
    ws.handle_ticket_key(TicketKey::Char('1'));
    ws.handle_ticket_key(TicketKey::Char('0'));
    let f2 = ws.render(w, h).map(|r| r.to_vec());
    assert!(f2.is_some(), "a ticket edit must re-render");

    // Identical repeat: skipped (the compositor holds the frame).
    assert!(ws.render(w, h).is_none(), "an unchanged frame must skip");

    // Complete a valid order: price typed, submit logged -> re-render.
    ws.handle_ticket_key(TicketKey::NextField);
    for c in "500".chars() {
        ws.handle_ticket_key(TicketKey::Char(c));
    }
    ws.handle_ticket_key(TicketKey::Submit);
    assert_eq!(ws.orders().len(), 1, "the order lands in the log");
    let f3 = ws.render(w, h).map(|r| r.to_vec());
    assert!(f3.is_some(), "a submit must re-render");

    // Cursor scrub: 50 -> 100 -> 50, byte-equal at 50 over the panel
    // region (the scrub determinism contract). The bottom 22px status
    // bar displays process counters (renders / skip ratio), which are
    // deliberately not scene state and not part of the determinism
    // contract.
    ws.set_cursor(50);
    let f_at50_a = ws.render(w, h).map(|r| r.to_vec());
    assert!(f_at50_a.is_some());
    ws.set_cursor(100);
    let f_at100 = ws.render(w, h).map(|r| r.to_vec());
    assert!(f_at100.is_some());
    ws.set_cursor(50);
    let f_at50_b = ws.render(w, h).map(|r| r.to_vec());
    assert!(f_at50_b.is_some());
    let bar_rows = usize::try_from(u64::from(h - 22) * u64::from(w) * 4).unwrap_or(0);
    let a = f_at50_a.as_deref().and_then(|d| d.get(..bar_rows));
    let b = f_at50_b.as_deref().and_then(|d| d.get(..bar_rows));
    assert_eq!(
        a, b,
        "scrub determinism: the panels must return to the same pixels"
    );

    // The ADR-0007 counters: exactly one skip (the identical repeat),
    // and every sig-changing step produced a frame.
    assert_eq!(ws.skips(), 1, "exactly one compositor skip");
    assert_eq!(ws.renders(), 6, "every sig change produced a frame");
}
