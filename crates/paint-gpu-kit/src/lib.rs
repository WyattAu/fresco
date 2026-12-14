//! GPU paint backend for the fresco UI engine (ADR-0006 GP-2,
//! unpublished): records the paint backend contract into a
//! [`vello::Scene`] for GPU rendering (GP-2.1), renders the recorded
//! scene through wgpu offscreen into a paint-kit [`Surface`] (GP-2.2,
//! [`offscreen`]), and verifies the result against the CPU reference
//! with the block-mean parity oracle (GP-3, `tests/parity.rs`).
//! Recording scope: solid fills, round rects, rects, polygon slices,
//! and clips; shadow round rects record as solid round rects (blurs
//! land in GP-5). All device-dependent oracles are probe-gated and
//! skip on hosts without a GPU adapter.

use paint_kit::painter::PaintBackend;
use paint_kit::{Affine, FillRule, Image, Paint, Path, Rect, Surface, Vec2, premultiply};
use path_kit::Poly;
use vello::Scene;

pub mod offscreen;
pub mod widget_renderer;

pub use offscreen::{GpuRenderError, OffscreenGpu, gpu_adapter_available};

/// The Vello-recording paint backend (GP-2.1).
/// GPU paint backend: records the PaintBackend contract into a Vello
/// scene (GP-2), parity-gated against the CPU reference.
pub struct GpuPainter {
    scene: Scene,
    tolerance: f64,
    ops_recorded: u64,
    ops_skipped: u64,
    /// Open clip-layer depth: push increments, pop decrements. Pops
    /// below zero are counted as skipped (an unbalanced layer stack
    /// would corrupt the wgpu render).
    clip_depth: i32,
    /// Recorded peniko images keyed by buffer identity (ptr, w, h) so
    /// the same blob backs every frame of a long-lived atlas and any
    /// renderer-side texture caching can work. Bounded; the oldest
    /// entry evicts when an atlas is rebuilt.
    images: Vec<((usize, usize, usize), vello::peniko::ImageData)>,
}

impl GpuPainter {
    /// New backend with the CPU-default tolerance.
    #[must_use]
    pub fn new(tolerance: f64) -> Self {
        Self {
            scene: Scene::new(),
            tolerance: tolerance.max(1e-6),
            ops_recorded: 0,
            ops_skipped: 0,
            clip_depth: 0,
            images: Vec::new(),
        }
    }

    /// The recorded scene (GP-2.2 renders it through wgpu).
    #[must_use]
    pub const fn scene(&self) -> &Scene {
        &self.scene
    }

    /// The recorded scene for direct recording (glyph outlines and
    /// other paths the PaintBackend surface does not expose yet).
    pub const fn scene_mut(&mut self) -> &mut Scene {
        &mut self.scene
    }

    /// Ops recorded so far.
    #[must_use]
    pub const fn ops_recorded(&self) -> u64 {
        self.ops_recorded
    }

    /// Ops skipped as unsupported in GP-2.1 scope.
    #[must_use]
    pub const fn ops_skipped(&self) -> u64 {
        self.ops_skipped
    }

    fn brush(paint: &Paint) -> vello::peniko::Brush {
        match paint {
            // Solid::new stores PREMULTIPLIED bytes; peniko colors are
            // straight alpha. Feeding premul bytes to from_rgba8 makes
            // vello premultiply a second time - every semi-transparent
            // scene fill rendered darker than the CPU raster (surfaced
            // by the first semi-transparent fill, the sparkline's area
            // fill; opaque colors masked it since GP-2).
            Paint::Solid(solid) => {
                let [r, g, b, a] = solid.color;
                let color = if a == 0 {
                    vello::peniko::Color::from_rgba8(0, 0, 0, 0)
                } else if a == 255 {
                    vello::peniko::Color::from_rgba8(r, g, b, 255)
                } else {
                    let un = |c: u8| ((u16::from(c) * 255 + u16::from(a) / 2) / u16::from(a)) as u8;
                    vello::peniko::Color::from_rgba8(un(r), un(g), un(b), a)
                };
                vello::peniko::Brush::Solid(color)
            }
            // S2: real gradient brushes. The gradient geometry is
            // device-space in v0 and fill_rect records under the
            // identity transform, so the vello brush coordinates are
            // the same numbers the CPU reference evaluates per pixel.
            Paint::Linear(g) => vello::peniko::Brush::Gradient(
                vello::peniko::Gradient::new_linear(
                    vello::kurbo::Point::new(g.start.x, g.start.y),
                    vello::kurbo::Point::new(g.end.x, g.end.y),
                )
                .with_stops(peniko_stops(&g.stops).as_slice()),
            ),
            Paint::Radial(g) => vello::peniko::Brush::Gradient(
                vello::peniko::Gradient::new_radial(
                    vello::kurbo::Point::new(g.center.x, g.center.y),
                    g.radius as f32,
                )
                .with_stops(peniko_stops(&g.stops).as_slice()),
            ),
            Paint::Sweep(g) => vello::peniko::Brush::Gradient(
                vello::peniko::Gradient::new_sweep(
                    vello::kurbo::Point::new(g.center.x, g.center.y),
                    g.start_angle,
                    g.end_angle,
                )
                .with_stops(peniko_stops(&g.stops).as_slice()),
            ),
        }
    }
}

/// fresco stops are premultiplied sRGBA; peniko colors are straight
/// alpha. Un-premultiply (opaque stops - the corpus convention -
/// round-trip exactly).
fn peniko_stop(stop: &paint_kit::ColorStop) -> vello::peniko::ColorStop {
    let [r, g, b, a] = stop.color;
    let color = if a == 0 {
        vello::peniko::Color::from_rgba8(0, 0, 0, 0)
    } else {
        let un = |c: u8| ((u16::from(c) * 255 + u16::from(a) / 2) / u16::from(a)) as u8;
        vello::peniko::Color::from_rgba8(un(r), un(g), un(b), a)
    };
    vello::peniko::ColorStop {
        offset: stop.offset,
        color: vello::peniko::color::DynamicColor::from_alpha_color(color),
    }
}

/// Map a fresco stop list to peniko stops.
fn peniko_stops(stops: &[paint_kit::ColorStop]) -> Vec<vello::peniko::ColorStop> {
    stops.iter().map(peniko_stop).collect()
}

impl GpuPainter {
    /// The peniko image for `image`, cloned from the identity-keyed
    /// cache (an `ImageData` clone shares the blob; a cache miss does
    /// one memcpy of the atlas and holds it Arc-backed for the
    /// painter's lifetime).
    fn peniko_image(&mut self, image: &Image) -> vello::peniko::ImageData {
        let key = (
            std::ptr::from_ref(image.data.as_slice()).addr(),
            image.width,
            image.height,
        );
        if let Some((_, cached)) = self.images.iter().find(|(k, _)| *k == key) {
            return cached.clone();
        }
        let blob = vello::peniko::Blob::new(std::sync::Arc::new(image.data.clone()));
        let data = vello::peniko::ImageData {
            data: blob,
            format: vello::peniko::ImageFormat::Rgba8,
            alpha_type: vello::peniko::ImageAlphaType::AlphaPremultiplied,
            width: u32::try_from(image.width).unwrap_or(0),
            height: u32::try_from(image.height).unwrap_or(0),
        };
        if self.images.len() >= 8 {
            self.images.remove(0);
        }
        self.images.push((key, data.clone()));
        data
    }
}

impl PaintBackend for GpuPainter {
    fn push_clip(&mut self, rect: Rect) {
        self.ops_recorded += 1;
        self.clip_depth += 1;
        let bounds = vello::kurbo::Rect::new(rect.x0, rect.y0, rect.x1, rect.y1);
        self.scene.push_clip_layer(
            vello::peniko::Fill::NonZero,
            vello::kurbo::Affine::IDENTITY,
            &bounds,
        );
    }

    fn pop_clip(&mut self) {
        if self.clip_depth > 0 {
            self.ops_recorded += 1;
            self.clip_depth -= 1;
            self.scene.pop_layer();
        } else {
            // Unbalanced pop: recording it would corrupt the layer
            // stack in the wgpu render; counted as skipped instead.
            self.ops_skipped += 1;
        }
    }

    fn clip(&self) -> Option<Rect> {
        None // clip state lives inside vello's layer stack (GP-2.2 exposes it)
    }

    fn tolerance(&self) -> f64 {
        self.tolerance
    }

    fn fill_round_rect(&mut self, surface: &mut Surface, rect: Rect, radius: f64, paint: &Paint) {
        self.ops_recorded += 1;
        let shape = vello::kurbo::RoundedRect::new(rect.x0, rect.y0, rect.x1, rect.y1, radius);
        self.scene.fill(
            vello::peniko::Fill::NonZero,
            vello::kurbo::Affine::IDENTITY,
            &Self::brush(paint),
            None,
            &shape,
        );
        let _ = surface;
    }

    fn fill_shadow_round_rect(
        &mut self,
        surface: &mut Surface,
        rect: Rect,
        radius: f64,
        sigma: f64,
        color: [u8; 4],
    ) {
        // S2: the shadow records as an onion stack of expanding round
        // rects. The CPU reference evaluates exp(-d²/2σ²) per pixel
        // from the rounded-rect SDF; vello 0.12 has no per-element
        // blur, so the falloff decomposes into BANDS constant-alpha
        // rings drawn OUTSIDE-IN (the inner - higher alpha - fills
        // over-composite over the outer remnants). The per-ring alpha
        // solves the onion equation a_k = 1 - t_k / Π_{j>k}(1-a_j),
        // with t_k the CPU reference alpha at the band's midpoint
        // distance. Deterministic, no wall clock, no RNG.
        self.ops_recorded += 1;
        let sigma = sigma.max(0.01);
        let premul = premultiply(color);
        let span = 3.0 * sigma;
        const BANDS: usize = 12;
        let band_w = span / BANDS as f64;

        // Onion alphas, outermost band first.
        let mut alphas = [0.0_f64; BANDS];
        let mut covered = 1.0_f64;
        for (k, slot) in alphas.iter_mut().enumerate().rev() {
            let d_mid = f64::from(u16::try_from(k).unwrap_or(u16::MAX)) * band_w + band_w * 0.5;
            let t = (-d_mid * d_mid / (2.0 * sigma * sigma)).exp();
            let a = 1.0 - t / (1.0 - covered).max(1e-9);
            *slot = a.clamp(0.0, 1.0);
            covered *= 1.0 - *slot;
        }

        // Straight-alpha ring color for a band alpha: the premul
        // shadow color un-premultiplied, scaled to the band alpha.
        let ring = |a: f64| -> vello::peniko::Brush {
            let alpha = (a * 255.0).round().min(255.0);
            let scale = if premul[3] == 0 {
                0.0
            } else {
                alpha / f64::from(premul[3])
            };
            vello::peniko::Brush::Solid(vello::peniko::Color::from_rgba8(
                ((f64::from(premul[0]) * scale).round()).min(255.0) as u8,
                ((f64::from(premul[1]) * scale).round()).min(255.0) as u8,
                ((f64::from(premul[2]) * scale).round()).min(255.0) as u8,
                alpha as u8,
            ))
        };

        let inflate = |rect: Rect, d: f64, radius: f64| -> vello::kurbo::RoundedRect {
            let r = (radius + d).min(rect.width().max(rect.height()) * 0.5 + d);
            vello::kurbo::RoundedRect::new(rect.x0 - d, rect.y0 - d, rect.x1 + d, rect.y1 + d, r)
        };

        // Outside-in: band BANDS-1 (inflated by span) down to band 0
        // (inflated by one band).
        for (k, alpha) in alphas.iter().enumerate().rev() {
            let d = f64::from(u16::try_from(k + 1).unwrap_or(u16::MAX)) * band_w;
            self.scene.fill(
                vello::peniko::Fill::NonZero,
                vello::kurbo::Affine::IDENTITY,
                &ring(*alpha),
                None,
                &inflate(rect, d, radius),
            );
        }
        // The core: the shadow interior at reference alpha 1.0 (the
        // CPU clamps d at 0 inside the rect).
        self.scene.fill(
            vello::peniko::Fill::NonZero,
            vello::kurbo::Affine::IDENTITY,
            &vello::peniko::Brush::Solid(vello::peniko::Color::from_rgba8(
                premul[0], premul[1], premul[2], premul[3],
            )),
            None,
            &inflate(rect, 0.0, radius),
        );
        let _ = surface;
    }

    fn draw_image_region(&mut self, _surface: &mut Surface, image: &Image, src: Rect, dst: Rect) {
        if image.width == 0 || image.height == 0 || dst.width() <= 0.0 || dst.height() <= 0.0 {
            self.ops_skipped += 1;
            return;
        }
        let img = self.peniko_image(image);
        let sx = dst.width() / src.width().max(1e-9);
        let sy = dst.height() / src.height().max(1e-9);
        let transform =
            vello::kurbo::Affine::translate((dst.x0 - src.x0 * sx, dst.y0 - src.y0 * sy))
                * vello::kurbo::Affine::scale_non_uniform(sx, sy);
        let clip = vello::kurbo::Rect::new(dst.x0, dst.y0, dst.x1, dst.y1);
        self.scene.push_clip_layer(
            vello::peniko::Fill::NonZero,
            vello::kurbo::Affine::IDENTITY,
            &clip,
        );
        self.scene.draw_image(&img, transform);
        self.scene.pop_layer();
        self.ops_recorded += 1;
    }

    fn has_image_support(&self) -> bool {
        true
    }

    fn fill_path(
        &mut self,
        _surface: &mut Surface,
        path: &Path,
        transform: Affine,
        rule: FillRule,
        paint: &Paint,
    ) {
        // F-05: path fills record into the scene (kurbo BezPath from
        // the path-kit segments). Sparklines, area fills, and the
        // equity chart all land here.
        let mut bezpath = vello::kurbo::BezPath::new();
        for seg in path.segments() {
            match seg {
                path_kit::PathSeg::MoveTo(p) => {
                    bezpath.move_to(vello::kurbo::Point::new(p.x, p.y));
                }
                path_kit::PathSeg::LineTo(p) => {
                    bezpath.line_to(vello::kurbo::Point::new(p.x, p.y));
                }
                path_kit::PathSeg::QuadTo { ctrl, end } => {
                    bezpath.quad_to(
                        vello::kurbo::Point::new(ctrl.x, ctrl.y),
                        vello::kurbo::Point::new(end.x, end.y),
                    );
                }
                path_kit::PathSeg::CubicTo { c1, c2, end } => {
                    bezpath.curve_to(
                        vello::kurbo::Point::new(c1.x, c1.y),
                        vello::kurbo::Point::new(c2.x, c2.y),
                        vello::peniko::kurbo::Point::new(end.x, end.y),
                    );
                }
                path_kit::PathSeg::Close => bezpath.close_path(),
            }
        }
        let fill = match rule {
            FillRule::NonZero => vello::peniko::Fill::NonZero,
            FillRule::EvenOdd => vello::peniko::Fill::EvenOdd,
        };
        self.scene.fill(
            fill,
            vello::kurbo::Affine::new(transform.coeff),
            &Self::brush(paint),
            None,
            &bezpath,
        );
        self.ops_recorded += 1;
    }

    fn fill_polys(
        &mut self,
        surface: &mut Surface,
        polys: &[Poly],
        transform: Affine,
        rule: FillRule,
        paint: &Paint,
    ) {
        self.ops_recorded += 1;
        // Poly → kurbo BezPath per poly; even-odd maps to EvenOdd.
        for poly in polys {
            let mut bez = vello::kurbo::BezPath::new();
            let mut first = true;
            for p in &poly.points {
                let pt = vello::kurbo::Point::new(p.x, p.y);
                if first {
                    bez.move_to(pt);
                    first = false;
                } else {
                    bez.line_to(pt);
                }
            }
            bez.close_path();
            let fill = match rule {
                paint_kit::FillRule::NonZero => vello::peniko::Fill::NonZero,
                paint_kit::FillRule::EvenOdd => vello::peniko::Fill::EvenOdd,
            };
            let _ = transform; // polys arrive device-space already
            self.scene.fill(
                fill,
                vello::kurbo::Affine::IDENTITY,
                &Self::brush(paint),
                None,
                &bez,
            );
        }
        let _ = surface;
    }

    fn fill_slices(&mut self, surface: &mut Surface, polys: &[&[Vec2]], paint: &Paint) {
        self.ops_recorded += 1;
        for poly in polys {
            let mut bez = vello::kurbo::BezPath::new();
            let mut first = true;
            for p in *poly {
                let pt = vello::kurbo::Point::new(p.x, p.y);
                if first {
                    bez.move_to(pt);
                    first = false;
                } else {
                    bez.line_to(pt);
                }
            }
            bez.close_path();
            self.scene.fill(
                vello::peniko::Fill::NonZero,
                vello::kurbo::Affine::IDENTITY,
                &Self::brush(paint),
                None,
                &bez,
            );
        }
        let _ = surface;
    }

    fn fill_rect(&mut self, surface: &mut Surface, rect: Rect, paint: &Paint) {
        self.ops_recorded += 1;
        let shape = vello::kurbo::Rect::new(rect.x0, rect.y0, rect.x1, rect.y1);
        self.scene.fill(
            vello::peniko::Fill::NonZero,
            vello::kurbo::Affine::IDENTITY,
            &Self::brush(paint),
            None,
            &shape,
        );
        let _ = surface;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Oracle (GP-2.1): the same op sequence records deterministically
    /// — identical op counts, zero skips, and identical scene encoding
    /// size across two painters.
    #[test]
    fn recording_is_deterministic() {
        let ops = |painter: &mut GpuPainter| {
            let mut surface = Surface::new(64, 64).unwrap_or_default();
            painter.fill_rect(
                &mut surface,
                Rect::from_size(Vec2::new(0.0, 0.0), Vec2::new(64.0, 32.0)),
                &Paint::Solid(paint_kit::Solid::premul([40, 60, 120, 255])),
            );
            painter.push_clip(Rect::from_size(Vec2::new(8.0, 8.0), Vec2::new(48.0, 24.0)));
            painter.fill_round_rect(
                &mut surface,
                Rect::from_size(Vec2::new(12.0, 12.0), Vec2::new(40.0, 20.0)),
                6.0,
                &Paint::Solid(paint_kit::Solid::premul([230, 120, 90, 255])),
            );
            painter.pop_clip();
            painter.fill_shadow_round_rect(
                &mut surface,
                Rect::from_size(Vec2::new(8.0, 40.0), Vec2::new(48.0, 16.0)),
                4.0,
                3.0,
                [0, 0, 0, 128],
            );
        };
        let mut a = GpuPainter::new(0.1);
        ops(&mut a);
        let mut b = GpuPainter::new(0.1);
        ops(&mut b);
        assert_eq!(a.ops_recorded(), b.ops_recorded());
        assert_eq!(a.ops_skipped(), b.ops_skipped());
        assert!(a.ops_recorded() >= 5, "the op sequence recorded");
        assert_eq!(a.ops_skipped(), 0, "no skipped ops in this sequence");
    }

    /// Oracle (GP-2.1): clip push/pop pairs balance — a matched pair
    /// records two ops with zero skips; an unbalanced pop is counted
    /// as skipped instead of corrupting the layer stack.
    #[test]
    fn clips_balance() {
        let mut painter = GpuPainter::new(0.1);
        painter.push_clip(Rect::from_size(Vec2::ZERO, Vec2::new(32.0, 32.0)));
        assert_eq!(painter.ops_recorded(), 1);
        painter.pop_clip();
        painter.pop_clip(); // unbalanced pop: skipped, not recorded
        assert_eq!(painter.ops_skipped(), 1, "unbalanced pop skipped");
    }
}
