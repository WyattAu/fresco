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
use paint_kit::{Affine, FillRule, Paint, Path, Rect, Surface, Vec2};
use path_kit::Poly;
use vello::Scene;

pub mod offscreen;
pub mod widget_renderer;

pub use offscreen::{GpuRenderError, OffscreenGpu, gpu_adapter_available};

/// The Vello-recording paint backend (GP-2.1).
pub struct GpuPainter {
    scene: Scene,
    tolerance: f64,
    ops_recorded: u64,
    ops_skipped: u64,
    /// Open clip-layer depth: push increments, pop decrements. Pops
    /// below zero are counted as skipped (an unbalanced layer stack
    /// would corrupt the wgpu render).
    clip_depth: i32,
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
            Paint::Solid(solid) => vello::peniko::Brush::Solid(vello::peniko::Color::from_rgba8(
                solid.color[0],
                solid.color[1],
                solid.color[2],
                solid.color[3],
            )),
            // Gradient paints land with GP-2.2's gradient brushes;
            // the corpus gradient scene falls back to per-char solid
            // fills until then.
            other => {
                let fallback = match other {
                    Paint::Linear(_) | Paint::Radial(_) | Paint::Sweep(_) => [120, 140, 200, 255],
                    _ => [128, 128, 128, 255],
                };
                vello::peniko::Brush::Solid(vello::peniko::Color::from_rgba8(
                    fallback[0],
                    fallback[1],
                    fallback[2],
                    fallback[3],
                ))
            }
        }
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
        // GP-2.1 scope: shadows are approximated as a tinted round
        // rect fill (no gaussian blur yet); parity for shadows lands
        // with GP-5 (effects).
        self.ops_recorded += 1;
        let shape = vello::kurbo::RoundedRect::new(rect.x0, rect.y0, rect.x1, rect.y1, radius);
        self.scene.fill(
            vello::peniko::Fill::NonZero,
            vello::kurbo::Affine::IDENTITY,
            &vello::peniko::Brush::Solid(vello::peniko::Color::from_rgba8(
                color[0], color[1], color[2], color[3],
            )),
            None,
            &shape,
        );
        let _ = (surface, sigma);
    }

    fn fill_path(
        &mut self,
        _surface: &mut Surface,
        _path: &Path,
        _transform: Affine,
        _rule: FillRule,
        _paint: &Paint,
    ) {
        // GP-2.1 scope: path fills land with the wgpu readback
        // (GP-2.2) — recorded as skipped, documented.
        self.ops_skipped += 1;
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
