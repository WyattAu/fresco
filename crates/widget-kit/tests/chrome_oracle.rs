//! D-04 chrome oracles: corpus pins PER WIDGET. The tab strip, the
//! select (closed + open), and the status bar each render alone into
//! its own surface; each render is double-render asserted and
//! FNV-pinned. State changes (active tab, open menu, segments) must
//! change the pixels.

use widget_kit::{Size2D, WidgetColors, WidgetKind, WidgetTree, paint_tree};

const W: usize = 200;
const H: usize = 60;

/// The pins record the default (per-char, embedded-font) render; the
/// shaping feature changes glyph output, so exact pins apply only
/// without it (the gallery's recorded doctrine).
fn shaping_with_fonts() -> bool {
    #[cfg(feature = "shaping")]
    {
        true
    }
    #[cfg(not(feature = "shaping"))]
    {
        false
    }
}

fn fnv(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in data {
        h ^= u64::from(*byte);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn render(kind: WidgetKind) -> Vec<u8> {
    let mut tree = WidgetTree::new();
    let root = tree.push(WidgetKind::Column { gap: 0.0 });
    let w = tree.push(kind);
    tree.add_child(root, w);
    tree.compute(Size2D {
        width: W as f64,
        height: H as f64,
    });
    if std::env::var_os("CHROME_DEBUG").is_some() {
        println!(
            "rect: {:?} focused: {:?}",
            tree.widget(w).map(|x| x.rect),
            tree.widget(w).map(|x| x.focused)
        );
    }
    let mut surface = paint_kit::Surface::new(W, H).unwrap_or_default();
    let mut painter = paint_kit::Painter::default();
    paint_tree(&tree, &mut surface, &mut painter, &WidgetColors::default());
    surface.data().to_vec()
}

#[test]
fn the_tab_strip_pin_is_stable_and_state_changes_pixels() {
    let tabs = || WidgetKind::TabList {
        tabs: vec![
            "Markets".to_string(),
            "Blotter".to_string(),
            "Strats".to_string(),
        ],
        active: 1,
    };
    let a = render(tabs());
    let b = render(tabs());
    assert_eq!(a, b, "same tab state must render the same pixels");
    let pin = fnv(&a);
    const PIN: u64 = 7_517_159_008_452_067_611;
    if !shaping_with_fonts() {
        assert_eq!(pin, PIN, "the tab strip corpus drifted");
    }
    let moved = render(WidgetKind::TabList {
        tabs: vec![
            "Markets".to_string(),
            "Blotter".to_string(),
            "Strats".to_string(),
        ],
        active: 2,
    });
    assert_ne!(a, moved, "moving the active tab must change the pixels");
}

#[test]
fn the_select_pin_is_stable_and_opening_changes_pixels() {
    let closed = || WidgetKind::Select {
        options: vec![
            "Priority".to_string(),
            "Normal".to_string(),
            "Low".to_string(),
        ],
        selected: 0,
        open: false,
    };
    let a = render(closed());
    let b = render(closed());
    assert_eq!(a, b, "same select state must render the same pixels");
    let pin = fnv(&a);
    const PIN: u64 = 7_317_487_461_654_742_252;
    if !shaping_with_fonts() {
        assert_eq!(pin, PIN, "the closed select corpus drifted");
    }
    let open = render(WidgetKind::Select {
        options: vec![
            "Priority".to_string(),
            "Normal".to_string(),
            "Low".to_string(),
        ],
        selected: 0,
        open: true,
    });
    assert_ne!(a, open, "opening the menu must change the pixels");
}

#[test]
fn the_status_bar_pin_is_stable_and_segments_change_pixels() {
    let bar = || WidgetKind::StatusBar {
        segments: vec![
            "cursor 50".to_string(),
            "ticks 1200".to_string(),
            "renders 6".to_string(),
            "skip 17%".to_string(),
        ],
    };
    let a = render(bar());
    let b = render(bar());
    assert_eq!(a, b, "same segments must render the same pixels");
    let pin = fnv(&a);
    const PIN: u64 = 18_226_989_538_606_780_226;
    if !shaping_with_fonts() {
        assert_eq!(pin, PIN, "the status bar corpus drifted");
    }
    let other = render(WidgetKind::StatusBar {
        segments: vec![
            "cursor 51".to_string(),
            "ticks 1200".to_string(),
            "renders 6".to_string(),
            "skip 17%".to_string(),
        ],
    });
    assert_ne!(a, other, "changing a segment must change the pixels");
}
