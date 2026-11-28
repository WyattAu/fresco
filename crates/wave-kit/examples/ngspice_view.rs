//! EC-3 example: parse an embedded ngspice raw fixture and render
//! the traces through the chart catalog into a BMP.

use std::io::Write;

use paint_kit::{Painter, Rect, Surface, Vec2};
use wave_kit::parse_ngspice_raw;

const FIXTURE: &str = ".title rc discharge
.flags real
.no. variables 2
.no. points 6
.variables
\t0\ttime\ttime
\t1\tv(out)\tvoltage
.values
0.000000000000000e+00
5.000000000000000e+00
1.000000000000000e-03
3.000000000000000e+00
2.000000000000000e-03
1.800000000000000e+00
3.000000000000000e-03
1.100000000000000e+00
4.000000000000000e-03
6.000000000000000e-01
5.000000000000000e-03
3.500000000000000e-01
";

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
        .join("examples-out/wave-kit")
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let sweep = parse_ngspice_raw(FIXTURE)?;
    let dir = out_dir();
    std::fs::create_dir_all(&dir)?;
    let mut surface = Surface::new(320, 180).unwrap_or_default();
    surface.fill_solid([14, 16, 22, 255]);
    let mut painter = Painter::default();
    wave_kit::render_sweep(
        &sweep,
        &mut surface,
        &mut painter,
        Rect::from_size(Vec2::new(12.0, 12.0), Vec2::new(296.0, 156.0)),
        0.0,
    );
    let path = dir.join("ngspice_view.bmp");
    write_bmp24(&path, 320, 180, surface.data(), surface.stride())?;
    println!("wrote {}", path.display());
    Ok(())
}
