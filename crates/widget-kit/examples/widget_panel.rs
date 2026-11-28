//! EC-3 example: paint a widget panel through the stock renderer and
//! write a viewable BMP into examples-out/widget-kit/.

use std::io::Write;

use paint_kit::{Painter, Surface};
use widget_kit::{Size2D, WidgetColors, WidgetKind, WidgetTree, paint_tree};

/// Write a 24-bit BMP (bottom-up, BGR) so the artifact is viewable.
fn write_bmp24(
    path: &std::path::Path,
    width: usize,
    height: usize,
    data: &[u8],
    stride: usize,
) -> std::io::Result<()> {
    let row_bytes = width * 3;
    let pad = (4 - (row_bytes % 4)) % 4;
    let image_size = (row_bytes + pad) * height;
    let mut out = Vec::with_capacity(54 + image_size);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&((54 + image_size) as u32).to_le_bytes());
    out.extend_from_slice(&0_u32.to_le_bytes());
    out.extend_from_slice(&54_u32.to_le_bytes());
    out.extend_from_slice(&40_u32.to_le_bytes());
    out.extend_from_slice(&(width as u32).to_le_bytes());
    out.extend_from_slice(&(height as i32).to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&24_u16.to_le_bytes());
    out.extend_from_slice(&0_u32.to_le_bytes());
    out.extend_from_slice(&(image_size as u32).to_le_bytes());
    out.extend_from_slice(&2835_i32.to_le_bytes());
    out.extend_from_slice(&2835_i32.to_le_bytes());
    out.extend_from_slice(&0_u32.to_le_bytes());
    out.extend_from_slice(&0_u32.to_le_bytes());
    for y in (0..height).rev() {
        for x in 0..width {
            let base = y * stride + x * 4;
            let px = data
                .get(base..base + 4)
                .and_then(|q| <[u8; 4]>::try_from(q).ok())
                .unwrap_or([0; 4]);
            out.extend_from_slice(&[px[2], px[1], px[0]]);
        }
        out.resize(out.len() + pad, 0);
    }
    std::fs::File::create(path)?.write_all(&out)
}

fn out_dir() -> std::path::PathBuf {
    std::env::current_dir()
        .unwrap_or_default()
        .join("examples-out/widget-kit")
}

fn main() -> std::io::Result<()> {
    let dir = out_dir();
    std::fs::create_dir_all(&dir)?;
    let mut tree = WidgetTree::new();
    let root = tree.push(WidgetKind::Column { gap: 8.0 });
    let title = tree.push(WidgetKind::Label {
        text: "kestrel panel".to_string(),
        px_size: 16.0,
    });
    tree.add_child(root, title);
    let row = tree.push(WidgetKind::Row { gap: 8.0 });
    let button = tree.push(WidgetKind::Button {
        label: "Activate".to_string(),
        action: 1,
    });
    tree.add_child(row, button);
    let checkbox = tree.push(WidgetKind::Checkbox {
        label: "checked".to_string(),
        checked: true,
    });
    tree.add_child(row, checkbox);
    let field = tree.push(WidgetKind::TextField {
        placeholder: "type here".to_string(),
        field: ui_text_edit::TextField::new(ui_text_edit::StringBuffer::new()),
    });
    tree.add_child(root, field);
    tree.compute(Size2D {
        width: 240.0,
        height: 140.0,
    });
    let mut surface = Surface::new(240, 140).unwrap_or_default();
    surface.fill_solid([16, 18, 26, 255]);
    let mut painter = Painter::default();
    paint_tree(&tree, &mut surface, &mut painter, &WidgetColors::default());
    let path = dir.join("widget_panel.bmp");
    write_bmp24(&path, 240, 140, surface.data(), surface.stride())?;
    println!("wrote {}", path.display());
    Ok(())
}
