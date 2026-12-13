//! A-03 oracles: query in, ranked list out, deterministic. Prefix
//! matches beat word-prefix matches beat subsequences, shorter
//! names win ties, equal scores keep registration order, and
//! activation surfaces the registered action.

use widget_kit::palette::{Command, Palette};

#[test]
fn the_empty_query_ranks_everything_in_registration_order() {
    let mut p = Palette::new();
    for (name, action) in [
        ("blotter.filter", 1_u32),
        ("chart.sma", 2),
        ("dock.save", 3),
    ] {
        p.register(Command::new(name, action));
    }
    p.set_query("");
    assert_eq!(p.ranked(), &[0, 1, 2], "registration order");
}

#[test]
fn prefix_beats_word_prefix_beats_subsequence() {
    let mut p = Palette::new();
    // Registration order deliberately reversed relative to score.
    p.register(Command::new("trade replay", 1));
    p.register(Command::new("trace export", 2));
    p.register(Command::new("tra", 3));
    p.set_query("tra");
    assert_eq!(p.name_at(0), Some("tra"), "exact prefix ranks first");
    assert_eq!(
        p.name_at(1),
        Some("trade replay"),
        "word prefixes tie on score; registration order breaks the tie"
    );
    assert_eq!(p.name_at(2), Some("trace export"));
}

#[test]
fn ranking_is_deterministic_across_instances() {
    let build = || {
        let mut p = Palette::new();
        for (name, action) in [
            ("order ticket", 1_u32),
            ("order book", 2),
            ("replay scrub", 3),
            ("reload feed", 4),
        ] {
            p.register(Command::new(name, action));
        }
        p
    };
    let mut a = build();
    let mut b = build();
    a.set_query("orde");
    b.set_query("orde");
    assert_eq!(a.ranked(), b.ranked(), "the same query ranks identically");
    // Prefix on "order ticket"/"order book": word-prefix both,
    // shorter name wins, registration breaks the exact tie.
    assert_eq!(a.name_at(0), Some("order book"));
    assert_eq!(a.name_at(1), Some("order ticket"));
}

#[test]
fn non_matches_drop_out_and_cases_fold() {
    let mut p = Palette::new();
    p.register(Command::new("Order Ticket", 1));
    p.register(Command::new("replay scrub", 2));
    p.set_query("ORDER");
    assert_eq!(p.ranked().len(), 1, "only the case-folded match");
    assert_eq!(p.name_at(0), Some("Order Ticket"));
    p.set_query("zzz");
    assert!(p.ranked().is_empty(), "no match, empty ranking");
    assert_eq!(p.activate(0), None, "activating nothing is None");
}

#[test]
fn activation_surfaces_the_registered_action() {
    let mut p = Palette::new();
    p.register(Command::new("order ticket", 41));
    p.register(Command::new("order book", 42));
    p.set_query("order");
    assert_eq!(p.activate(0), Some(42), "order book ranks first");
    p.set_query("ticket");
    assert_eq!(p.activate(0), Some(41));
}
