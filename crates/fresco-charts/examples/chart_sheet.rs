//! EC-3 example: render the chart catalog onto a surface and write a
//! viewable BMP into examples-out/fresco-charts/.

use fresco_charts::{BarChart, ChartFx, Histogram, LineChart, Multiline};
use std::io::Write;

use paint_kit::{Painter, Rect, Surface, Vec2};



fn out_dir() -> std::path::PathBuf {
    std::env::current_dir().unwrap_or_default().join("examples-out/fresco-charts")
}

fn main() -> std::io::Result<()> {
    let dir = out_dir();
    std::fs::create_dir_all(&dir)?;
    let mut surface = Surface::new(320, 240).unwrap_or_default();
    surface.fill_solid([14, 16, 22, 255]);
    let mut painter = Painter::default();
    let mut fx = ChartFx::new(&mut surface, &mut painter, 0.0);
    let sine: Vec<f64> = (0..40)
        .map(|i| {
            let theta = f64::from(i) * 0.35;
            60.0 * theta.sin() + 64.0
        })
        .collect();
    LineChart::new(sine.clone()).draw(&mut fx, Rect::from_size(Vec2::new(8.0, 8.0), Vec2::new(144.0, 100.0)), 0.0);
    BarChart::new(vec![4.0, 9.0, 2.0, 7.0, 5.0])
        .draw(&mut fx, Rect::from_size(Vec2::new(164.0, 8.0), Vec2::new(148.0, 100.0)), 0.0);
    Histogram::new(vec![1.0, 2.0, 2.0, 3.0, 3.0, 3.0, 8.0, 9.0])
        .draw(&mut fx, Rect::from_size(Vec2::new(8.0, 120.0), Vec2::new(144.0, 110.0)), 0.0);
    Multiline::new(vec![sine, vec![1.0, 3.0, 2.0, 5.0, 4.0, 6.0]])
        .draw(&mut fx, Rect::from_size(Vec2::new(164.0, 120.0), Vec2::new(148.0, 110.0)), 0.0);
    let path = dir.join("chart_sheet.bmp");
    write_bmp24(&path, 320, 240, surface.data(), surface.stride())?;
    println!("wrote {}", path.display());
    Ok(())
}
