//! Layout probe (tracked finding: menu content anchors off-left on
//! tall aspect ratios on A53 + Pixel): lay the menu out at
//! phone-logical viewports, dump every laid-out rect, and write the
//! rendered frame for visual inspection.

use fresco_game::menu::MenuScreen;
use paint_kit::{Painter, Surface};
use render_conformance::{SurfaceRef, write_bmp};
use std::path::Path;

#[test]
fn probe_menu_rects_at_phone_sizes() {
    for (w, h) in [
        (360usize, 800usize),
        (360, 740),
        (393, 852),
        (412, 915),
        (300, 700),
    ] {
        let mut menu = MenuScreen::new();
        menu.resize(w, h);
        let play = menu.play_rect();
        println!("{w}x{h}: play_rect={play:?}");
        if let Some((x, y, rw, rh)) = play {
            assert!(
                x >= 0.0 && y >= 0.0 && x + rw <= f64::from(u32::try_from(w).unwrap_or(1)),
                "{w}x{h}: play rect out of viewport: ({x},{y},{rw},{rh})"
            );
        }
    }
}

#[test]
fn probe_menu_frame_png() {
    // A53-class logical viewport: render the exact menu frame and
    // write it for inspection (the blit to physical is a proven
    // exact nearest-neighbor mapping).
    let (w, h) = (465usize, 853usize);
    let mut menu = MenuScreen::new();
    menu.resize(w, h);
    let mut surface = Surface::new(w, h).unwrap_or_default();
    let mut painter = Painter::default();
    menu.paint(&mut surface, &mut painter);
    let path = "/tmp/opencode/menu_probe.bmp";
    let (w2, h2) = (surface.width(), surface.height());
    let stride = w2 * 4;
    assert!(
        write_bmp(
            Path::new(path),
            &SurfaceRef::new(surface.data(), w2, h2, stride),
        )
        .is_ok(),
        "write probe bmp failed"
    );
    println!("wrote {path}");
}
