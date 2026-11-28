//! EC-3 example: paint a gradient scene through the CPU raster and
//! write a viewable BMP into examples-out/paint-kit/.

use std::io::Write;

use paint_kit::{ColorStop, LinearGradient, Paint, Painter, Rect, Solid, Surface, Vec2};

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
        .join("examples-out/paint-kit")
}

fn main() -> std::io::Result<()> {
    let dir = out_dir();
    std::fs::create_dir_all(&dir)?;
    let mut surface = Surface::new(320, 200).unwrap_or_default();
    surface.fill_solid([16, 18, 26, 255]);
    let gradient = LinearGradient::new(
        Vec2::new(0.0, 0.0),
        Vec2::new(320.0, 200.0),
        vec![
            ColorStop {
                offset: 0.0,
                color: [40, 60, 120, 255],
            },
            ColorStop {
                offset: 1.0,
                color: [120, 40, 90, 255],
            },
        ],
    );
    let mut painter = Painter::default();
    painter.fill_round_rect(
        &mut surface,
        Rect::from_size(Vec2::new(0.0, 0.0), Vec2::new(320.0, 200.0)),
        0.0,
        &Paint::Linear(gradient),
    );
    painter.fill_round_rect(
        &mut surface,
        Rect::from_size(Vec2::new(60.0, 60.0), Vec2::new(90.0, 60.0)),
        10.0,
        &Paint::Solid(Solid::premul([230, 120, 90, 255])),
    );
    painter.fill_round_rect(
        &mut surface,
        Rect::from_size(Vec2::new(180.0, 90.0), Vec2::new(100.0, 70.0)),
        12.0,
        &Paint::Solid(Solid::premul([90, 200, 130, 255])),
    );
    let path = dir.join("gradient_scene.bmp");
    write_bmp24(&path, 320, 200, surface.data(), surface.stride())?;
    println!("wrote {}", path.display());
    Ok(())
}
