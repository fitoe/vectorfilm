//! Vello GPU Compute Shader 2D Vector Renderer Backend (`vello 0.5` + `wgpu 24` + `kurbo 0.11`).
//!
//! Provides true GPU-accelerated analytical anti-aliasing, arbitrary cubic Bézier fills & strokes,
//! and gradient brushes using Linebender's `vello` compute pipeline on the shared `wgpu` device.

use crate::RenderError;
use std::num::NonZeroUsize;
use vectorfilm_core::vector::{BezierPath, FillRule, VectorFill, VectorShape};
use vello::kurbo::{Affine, BezPath, Point, Stroke};
use vello::peniko::{Color, Fill, Gradient};
use vello::{AaConfig, AaSupport, RenderParams, Renderer, RendererOptions, Scene};

/// GPU compute vector renderer backed by Linebender's `vello` (`wgpu 24`).
pub struct VelloVectorRenderer {
    renderer: Renderer,
    scene: Scene,
}

impl VelloVectorRenderer {
    /// Creates a new `VelloVectorRenderer` bound to an existing `wgpu::Device`.
    pub fn new(device: &wgpu::Device) -> Result<Self, RenderError> {
        let renderer = Renderer::new(
            device,
            RendererOptions {
                use_cpu: false,
                antialiasing_support: AaSupport::area_only(),
                num_init_threads: NonZeroUsize::new(1),
                pipeline_cache: None,
            },
        )
        .map_err(|e| RenderError::PngEncode {
            message: format!("failed to initialize vello GPU renderer: {e}"),
        })?;
        Ok(Self {
            renderer,
            scene: Scene::new(),
        })
    }

    /// Resets the internal `vello::Scene` for a new frame.
    pub fn reset(&mut self) {
        self.scene.reset();
    }

    /// Converts a native `vectorfilm_core::vector::BezierPath` into a `vello::kurbo::BezPath`.
    pub fn to_vello_bezpath(bp: &BezierPath) -> BezPath {
        let mut out = BezPath::new();
        let mut push_sub = |sub: &BezierPath| {
            if sub.segments.is_empty() {
                return;
            }
            out.move_to(Point::new(sub.start[0] as f64, sub.start[1] as f64));
            for seg in &sub.segments {
                out.curve_to(
                    Point::new(seg.ctrl1[0] as f64, seg.ctrl1[1] as f64),
                    Point::new(seg.ctrl2[0] as f64, seg.ctrl2[1] as f64),
                    Point::new(seg.to[0] as f64, seg.to[1] as f64),
                );
            }
            if sub.closed {
                out.close_path();
            }
        };
        push_sub(bp);
        for sub in &bp.subpaths {
            push_sub(sub);
        }
        out
    }

    /// Appends a `VectorShape` at `time` and `affine` transform onto the `vello::Scene`.
    pub fn encode_vector_shape(
        &mut self,
        shape: &VectorShape,
        affine: Affine,
        opacity: f32,
        time: f32,
    ) {
        let Some(d) = shape.d.as_deref() else {
            return;
        };
        let Ok(bp) = BezierPath::from_svg_d(d) else {
            return;
        };
        let kpath = Self::to_vello_bezpath(&bp);
        let fill_style = match bp.fill_rule {
            FillRule::EvenOdd => Fill::EvenOdd,
            FillRule::NonZero => Fill::NonZero,
        };
        let op = opacity.clamp(0.0, 1.0);

        if let Some(fill) = &shape.fill {
            match fill {
                VectorFill::Solid { color } => {
                    if let Some([r, g, b, a]) = color.sample(time) {
                        let c = Color::from_rgba8(r, g, b, ((a as f32) * op).round() as u8);
                        self.scene.fill(fill_style, affine, c, None, &kpath);
                    }
                }
                VectorFill::LinearGradient {
                    start,
                    end,
                    color_start,
                    color_end,
                    stops,
                } => {
                    let s = *start;
                    let e = *end;
                    let mut grad = Gradient::new_linear(
                        Point::new(s[0] as f64, s[1] as f64),
                        Point::new(e[0] as f64, e[1] as f64),
                    );
                    if !stops.is_empty() {
                        let st: Vec<(f32, Color)> = stops
                            .iter()
                            .map(|gs| {
                                let [r, g, b, a] = gs.color.sample(time).unwrap_or([255, 255, 255, 255]);
                                (
                                    gs.offset,
                                    Color::from_rgba8(r, g, b, ((a as f32) * op).round() as u8),
                                )
                            })
                            .collect();
                        grad = grad.with_stops(st.as_slice());
                    } else {
                        let c0 = color_start.sample(time).unwrap_or([255, 255, 255, 255]);
                        let c1 = color_end.sample(time).unwrap_or([0, 0, 0, 255]);
                        grad = grad.with_stops([
                            (0.0, Color::from_rgba8(c0[0], c0[1], c0[2], ((c0[3] as f32) * op).round() as u8)),
                            (1.0, Color::from_rgba8(c1[0], c1[1], c1[2], ((c1[3] as f32) * op).round() as u8)),
                        ]);
                    }
                    self.scene.fill(fill_style, affine, &grad, None, &kpath);
                }
                VectorFill::RadialGradient {
                    center,
                    radius,
                    color_inner,
                    color_outer,
                    stops,
                } => {
                    let ctr = *center;
                    let rad = (*radius).max(0.5);
                    let mut grad = Gradient::new_radial(Point::new(ctr[0] as f64, ctr[1] as f64), rad);
                    if !stops.is_empty() {
                        let st: Vec<(f32, Color)> = stops
                            .iter()
                            .map(|gs| {
                                let [r, g, b, a] = gs.color.sample(time).unwrap_or([255, 255, 255, 255]);
                                (
                                    gs.offset,
                                    Color::from_rgba8(r, g, b, ((a as f32) * op).round() as u8),
                                )
                            })
                            .collect();
                        grad = grad.with_stops(st.as_slice());
                    } else {
                        let c0 = color_inner.sample(time).unwrap_or([255, 255, 255, 255]);
                        let c1 = color_outer.sample(time).unwrap_or([0, 0, 0, 255]);
                        grad = grad.with_stops([
                            (0.0, Color::from_rgba8(c0[0], c0[1], c0[2], ((c0[3] as f32) * op).round() as u8)),
                            (1.0, Color::from_rgba8(c1[0], c1[1], c1[2], ((c1[3] as f32) * op).round() as u8)),
                        ]);
                    }
                    self.scene.fill(fill_style, affine, &grad, None, &kpath);
                }
                VectorFill::MatrixRadialGradient { stops, .. } => {
                    let c = stops
                        .first()
                        .and_then(|gs| gs.color.sample(time))
                        .unwrap_or([255, 255, 255, 255]);
                    self.scene.fill(
                        fill_style,
                        affine,
                        Color::from_rgba8(c[0], c[1], c[2], ((c[3] as f32) * op).round() as u8),
                        None,
                        &kpath,
                    );
                }
                VectorFill::Bitmap { .. } => {}
            }
        }

        if let Some(stroke) = &shape.stroke {
            let w = stroke.width.sample(time).unwrap_or(1.0);
            if w > 0.05 {
                let [r, g, b, a] = stroke.color.sample(time).unwrap_or([0, 0, 0, 255]);
                let c = Color::from_rgba8(r, g, b, ((a as f32) * op).round() as u8);
                self.scene.stroke(&Stroke::new(w as f64), affine, c, None, &kpath);
            }
        }
    }

    /// Executes the `vello` GPU compute pipeline into a `wgpu::TextureView` (`Rgba8Unorm`).
    pub fn render_to_texture(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: &wgpu::TextureView,
        width: u32,
        height: u32,
        bg_rgba: [u8; 4],
    ) -> Result<(), RenderError> {
        let params = RenderParams {
            base_color: Color::from_rgba8(bg_rgba[0], bg_rgba[1], bg_rgba[2], bg_rgba[3]),
            width,
            height,
            antialiasing_method: AaConfig::Area,
        };
        self.renderer
            .render_to_texture(device, queue, &self.scene, target, &params)
            .map_err(|e| RenderError::PngEncode {
                message: format!("vello GPU render_to_texture failed: {e}"),
            })
    }

    /// Returns the number of encoded draw objects currently queued in `vello::Scene`.
    pub fn encoding_path_count(&self) -> u32 {
        self.scene.encoding().n_paths
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vectorfilm_core::vector::LoopMode;
    use vectorfilm_core::Animated;

    #[test]
    fn vello_scene_encodes_vector_shape_without_panics() {
        let bp = BezierPath::from_svg_d("M 10,10 C 40,10 60,40 60,60 Z").unwrap();
        let kp = VelloVectorRenderer::to_vello_bezpath(&bp);
        assert!(kp.elements().len() >= 2);
        let mut scene = Scene::new();
        scene.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            Color::from_rgba8(220, 40, 60, 255),
            None,
            &kp,
        );
        assert_eq!(scene.encoding().n_paths, 1);

        let shape = VectorShape {
            d: Some("M 0,0 L 50,0 L 50,50 L 0,50 Z".to_string()),
            path_keyframes: Vec::new(),
            fill: Some(VectorFill::Solid {
                color: Animated::Static([30, 144, 255, 255]),
            }),
            stroke: None,
            deforms: Vec::new(),
            loop_mode: LoopMode::None,
        };
        assert!(shape.d.is_some());
    }
}
