//! Native Raster-to-Vector Image Tracer powered by VisionCortex `vtracer` + `kurbo`.
//!
//! Replaces hand-rolled K-means quantization, marching-squares contour tracing, RDP simplification,
//! and Catmull-Rom fitting with the industrial-grade `vtracer` spline vectorization engine while
//! preserving 100% of VectorFilm's chroma-key stripping, target-height/canvas-cover scaling,
//! and bottom-center pivot conventions.

use crate::RenderError;
use resvg::tiny_skia::Pixmap;
use std::collections::VecDeque;
use std::fs;
use std::path::Path;
use vectorfilm_core::vector::{
    BezierPath, LoopMode, SymbolPart, VectorFill, VectorPathKeyframe, VectorShape, VectorSymbol,
};
use vectorfilm_core::Animated;
use vtracer::{ColorImage, ColorMode, Config, Hierarchical};

/// Options controlling native raster-to-vector tracing (PNG -> VectorSymbol).
#[derive(Debug, Clone)]
pub struct TraceOptions {
    /// Maximum palette colors (mapped to `vtracer` color precision / layer difference).
    pub max_colors: usize,
    /// Minimum pixel area (`filter_speckle`) to keep a traced color region.
    pub min_region_area: usize,
    /// Spline / polygon simplification tolerance.
    pub simplify_epsilon: f32,
    /// Cubic Bézier smoothness factor (`0.0` = polygon, `>0.0` = spline).
    pub smoothness: f32,
    /// When true, automatically strips uniform corner background color (e.g. white/chroma-key).
    pub chroma_key_bg: bool,
    /// Per-channel RGB tolerance for chroma-key background removal.
    pub chroma_tolerance: u8,
    /// Place symbol pivot at bottom-center (characters) instead of center (props/icons).
    pub pivot_bottom_center: bool,
    /// Downscale images larger than this dimension before tracing (preserves original scale in output).
    pub max_dimension: u32,
    /// Optional target height in canvas pixels (e.g. `Some(270.0)` for standing characters).
    pub target_height: Option<f32>,
    /// Optional full-bleed background canvas size (e.g. `Some([1280.0, 720.0])`).
    pub target_canvas_cover: Option<[f32; 2]>,
    /// Use `Hierarchical::Cutout` (non-overlapping hollow rings) instead of `Stacked` (ideal for isolated ink linework!).
    pub cutout: bool,
}

impl Default for TraceOptions {
    fn default() -> Self {
        Self {
            max_colors: 14,
            min_region_area: 12,
            simplify_epsilon: 1.2,
            smoothness: 0.34,
            chroma_key_bg: false,
            chroma_tolerance: 32,
            pivot_bottom_center: true,
            max_dimension: 280,
            target_height: None,
            target_canvas_cover: None,
            cutout: false,
        }
    }
}

/// Slices a uniform `cols x rows` multi-pose character sprite sheet PNG into `cols * rows`
/// individual pure-vector `VectorSymbol`s (`{base_id}_pose_0`, `{base_id}_pose_1`, ...).
pub fn trace_pose_sheet_png(
    png_path: &Path,
    base_id: &str,
    cols: u32,
    rows: u32,
    options: &TraceOptions,
) -> Result<Vec<VectorSymbol>, RenderError> {
    let bytes = fs::read(png_path).map_err(|source| RenderError::AssetRead {
        path: png_path.to_path_buf(),
        source,
    })?;
    let sheet = Pixmap::decode_png(&bytes).map_err(|e| RenderError::PngEncode {
        message: format!("failed to decode pose sheet PNG: {e}"),
    })?;
    let cols = cols.max(1);
    let rows = rows.max(1);
    let cell_w = (sheet.width() / cols).max(1);
    let cell_h = (sheet.height() / rows).max(1);
    let mut symbols = Vec::with_capacity((cols * rows) as usize);
    let src = sheet.data();
    let sw = sheet.width() as usize;

    for r in 0..rows {
        for c in 0..cols {
            let mut cell = Pixmap::new(cell_w, cell_h).ok_or(RenderError::PixmapAlloc {
                width: cell_w,
                height: cell_h,
            })?;
            let dst = cell.data_mut();
            let ox = (c * cell_w) as usize;
            let oy = (r * cell_h) as usize;
            for y in 0..(cell_h as usize) {
                let s_off = ((oy + y) * sw + ox) * 4;
                let d_off = y * (cell_w as usize) * 4;
                let row_bytes = (cell_w as usize) * 4;
                dst[d_off..d_off + row_bytes].copy_from_slice(&src[s_off..s_off + row_bytes]);
            }
            let idx = (r * cols + c) as usize;
            let sym = trace_pixmap_as_symbol(&cell, &format!("{base_id}_pose_{idx}"), options);
            symbols.push(sym);
        }
    }
    Ok(symbols)
}

/// Traces a PNG image file into a native, live-deformable pure-vector `VectorSymbol`.
pub fn trace_png_file_as_symbol(
    png_path: &Path,
    symbol_id: &str,
    options: &TraceOptions,
) -> Result<VectorSymbol, RenderError> {
    let bytes = fs::read(png_path).map_err(|source| RenderError::AssetRead {
        path: png_path.to_path_buf(),
        source,
    })?;
    trace_png_bytes_as_symbol(&bytes, symbol_id, options)
}

/// Traces raw PNG bytes into a native pure-vector `VectorSymbol` via VisionCortex `vtracer`.
pub fn trace_png_bytes_as_symbol(
    png_bytes: &[u8],
    symbol_id: &str,
    options: &TraceOptions,
) -> Result<VectorSymbol, RenderError> {
    let pixmap = Pixmap::decode_png(png_bytes).map_err(|e| RenderError::PngEncode {
        message: format!("failed to decode PNG for tracing: {e}"),
    })?;
    Ok(trace_pixmap_as_symbol(&pixmap, symbol_id, options))
}

fn transform_bezier_path(bp: &mut BezierPath, ox: f32, oy: f32, px: f32, py: f32, sx: f32, sy: f32) {
    let map_pt = |pt: [f32; 2]| -> [f32; 2] { [(pt[0] + ox - px) * sx, (pt[1] + oy - py) * sy] };
    bp.start = map_pt(bp.start);
    for seg in &mut bp.segments {
        seg.ctrl1 = map_pt(seg.ctrl1);
        seg.ctrl2 = map_pt(seg.ctrl2);
        seg.to = map_pt(seg.to);
    }
    for sub in &mut bp.subpaths {
        transform_bezier_path(sub, ox, oy, px, py, sx, sy);
    }
}

/// Traces an in-memory `Pixmap` into a native pure-vector `VectorSymbol` using `vtracer`.
pub fn trace_pixmap_as_symbol(
    pixmap: &Pixmap,
    symbol_id: &str,
    options: &TraceOptions,
) -> VectorSymbol {
    let orig_w = pixmap.width();
    let orig_h = pixmap.height();
    let max_dim = options.max_dimension.max(32);
    let scale = if orig_w > max_dim || orig_h > max_dim {
        (max_dim as f32 / orig_w.max(orig_h) as f32).min(1.0)
    } else {
        1.0
    };
    let w = ((orig_w as f32 * scale).round() as usize).max(1);
    let h = ((orig_h as f32 * scale).round() as usize).max(1);
    let inv_scale_x = orig_w as f32 / w as f32;
    let inv_scale_y = orig_h as f32 / h as f32;

    // 1. Un-premultiply RGBA and optionally downscale
    let mut rgba = vec![[0u8; 4]; w * h];
    let src_data = pixmap.data();
    for y in 0..h {
        let sy = ((y as f32 * inv_scale_y) as u32).min(orig_h - 1);
        for x in 0..w {
            let sx = ((x as f32 * inv_scale_x) as u32).min(orig_w - 1);
            let idx = ((sy * orig_w + sx) * 4) as usize;
            let a = src_data[idx + 3];
            if a == 0 {
                rgba[y * w + x] = [0, 0, 0, 0];
            } else {
                let af = a as f32 / 255.0;
                rgba[y * w + x] = [
                    ((src_data[idx] as f32 / af).min(255.0)) as u8,
                    ((src_data[idx + 1] as f32 / af).min(255.0)) as u8,
                    ((src_data[idx + 2] as f32 / af).min(255.0)) as u8,
                    a,
                ];
            }
        }
    }

    // 2. Optional border flood-fill chroma-key background stripping
    if options.chroma_key_bg && w >= 2 && h >= 2 {
        let corners = [
            rgba[0],
            rgba[w - 1],
            rgba[(h - 1) * w],
            rgba[(h - 1) * w + (w - 1)],
        ];
        if let Some(&bg) = corners.iter().find(|c| c[3] >= 128) {
            let tol = (options.chroma_tolerance as i32).max(8);
            let matches_bg = |px: [u8; 4]| -> bool {
                if px[3] < 128 {
                    return false;
                }
                (px[0] as i32 - bg[0] as i32).abs() <= tol
                    && (px[1] as i32 - bg[1] as i32).abs() <= tol
                    && (px[2] as i32 - bg[2] as i32).abs() <= tol
            };
            let mut bg_vis = vec![false; w * h];
            let mut bq = VecDeque::new();
            for x in 0..w {
                for &y in &[0usize, h - 1] {
                    let i = y * w + x;
                    if !bg_vis[i] && matches_bg(rgba[i]) {
                        bg_vis[i] = true;
                        bq.push_back((x, y));
                    }
                }
            }
            for y in 0..h {
                for &x in &[0usize, w - 1] {
                    let i = y * w + x;
                    if !bg_vis[i] && matches_bg(rgba[i]) {
                        bg_vis[i] = true;
                        bq.push_back((x, y));
                    }
                }
            }
            while let Some((cx, cy)) = bq.pop_front() {
                rgba[cy * w + cx][3] = 0;
                let nbrs = [
                    (cx.wrapping_sub(1), cy, cx > 0),
                    (cx + 1, cy, cx + 1 < w),
                    (cx, cy.wrapping_sub(1), cy > 0),
                    (cx, cy + 1, cy + 1 < h),
                ];
                for (nx, ny, ok) in nbrs {
                    if !ok {
                        continue;
                    }
                    let ni = ny * w + nx;
                    if !bg_vis[ni] && matches_bg(rgba[ni]) {
                        bg_vis[ni] = true;
                        bq.push_back((nx, ny));
                    }
                }
            }
        }
    }

    // Compute opaque foreground bounding box for pivot & target scaling
    let mut min_x = w as f32;
    let mut min_y = h as f32;
    let mut max_x = 0.0_f32;
    let mut max_y = 0.0_f32;
    let mut flat_pixels = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let p = rgba[y * w + x];
            if p[3] >= 128 {
                min_x = min_x.min(x as f32);
                min_y = min_y.min(y as f32);
                max_x = max_x.max((x + 1) as f32);
                max_y = max_y.max((y + 1) as f32);
                flat_pixels.extend_from_slice(&p);
            } else {
                flat_pixels.extend_from_slice(&[0, 0, 0, 0]);
            }
        }
    }
    if min_x >= max_x || min_y >= max_y {
        min_x = 0.0;
        min_y = 0.0;
        max_x = w as f32;
        max_y = h as f32;
    }

    let (pivot_x, pivot_y, out_scale_x, out_scale_y) =
        if let Some([cw, ch]) = options.target_canvas_cover {
            let sx = cw / (w as f32).max(1.0);
            let sy = ch / (h as f32).max(1.0);
            (w as f32 * 0.5, h as f32 * 0.5, sx, sy)
        } else if let Some(th) = options.target_height {
            let fg_h = (max_y - min_y).max(1.0);
            let s = th / fg_h;
            let px = (min_x + max_x) * 0.5;
            let py = if options.pivot_bottom_center {
                max_y
            } else {
                (min_y + max_y) * 0.5
            };
            (px, py, s, s)
        } else {
            let px = (min_x + max_x) * 0.5;
            let py = if options.pivot_bottom_center {
                max_y
            } else {
                (min_y + max_y) * 0.5
            };
            (px, py, inv_scale_x, inv_scale_y)
        };

    // 3. Run VisionCortex `vtracer` spline vectorization (v37 HD Cinema Precision!)
    let color_precision = if options.max_colors <= 6 {
        4
    } else if options.max_colors <= 16 {
        5
    } else if options.max_colors <= 28 {
        6
    } else if options.max_colors <= 44 {
        7
    } else {
        8
    };
    let mut config = Config::default();
    config.color_mode = ColorMode::Color;
    config.hierarchical = if options.cutout {
        Hierarchical::Cutout
    } else {
        Hierarchical::Stacked
    };
    config.filter_speckle = options.min_region_area.max(2);
    config.color_precision = color_precision;
    config.layer_difference = if options.max_colors <= 10 {
        24
    } else if options.max_colors <= 24 {
        16
    } else if options.max_colors <= 40 {
        11
    } else {
        8
    };
    config.path_precision = Some(2);

    let img = ColorImage {
        pixels: flat_pixels,
        width: w,
        height: h,
    };

    let mut parts = Vec::new();
    if let Ok(svg_file) = vtracer::convert(img, config) {
        for (idx, sp) in svg_file.paths.iter().enumerate() {
            if sp.color.a < 16 {
                continue;
            }
            let svg_tag = sp.to_string();
            let d_str = svg_tag
                .split("d=\"")
                .nth(1)
                .and_then(|s| s.split('"').next())
                .unwrap_or("");
            let (ox, oy) = svg_tag
                .split("translate(")
                .nth(1)
                .and_then(|s| s.split(')').next())
                .and_then(|pair| {
                    let mut it = pair.split(',');
                    let x = it.next()?.trim().parse::<f32>().ok()?;
                    let y = it.next()?.trim().parse::<f32>().ok()?;
                    Some((x, y))
                })
                .unwrap_or((0.0, 0.0));
            let Ok(mut bp) = BezierPath::from_svg_d(d_str) else {
                continue;
            };
            if bp.segments.is_empty() && bp.subpaths.is_empty() {
                continue;
            }
            transform_bezier_path(
                &mut bp,
                ox,
                oy,
                pivot_x,
                pivot_y,
                out_scale_x,
                out_scale_y,
            );
            let final_d = bp.to_svg_d();
            parts.push(SymbolPart {
                id: format!("{symbol_id}_vtracer_{idx}"),
                shape: VectorShape {
                    d: Some(final_d),
                    path_keyframes: vec![VectorPathKeyframe {
                        time: 0.0,
                        d: None,
                        path: Some(bp),
                        easing: vectorfilm_core::Easing::Linear,
                    }],
                    fill: Some(VectorFill::Solid {
                        color: Animated::Static([sp.color.r, sp.color.g, sp.color.b, sp.color.a]),
                    }),
                    stroke: None,
                    deforms: Vec::new(),
                    loop_mode: LoopMode::None,
                },
                offset: [0.0, 0.0],
            });
        }
    }

    VectorSymbol {
        id: symbol_id.to_string(),
        duration: 1.0,
        parts,
        layers: Vec::new(),
        default_slots: std::collections::HashMap::new(),
        glyph_runs: Vec::new(),
    }
}

/// Traces an illustrated character PNG into a living, breathing pure-vector Flash MovieClip
/// (`VectorSymbol`) with squash-and-stretch breathing & subtle sway keyframes.
pub fn trace_png_to_breathing_rig_symbol(
    path: &Path,
    symbol_id: &str,
    options: &TraceOptions,
    cycle_secs: f32,
) -> Result<VectorSymbol, crate::RenderError> {
    let base = trace_png_file_as_symbol(path, symbol_id, options)?;
    let dur = cycle_secs.max(0.8);
    let mid = dur * 0.5;
    let mut layers = Vec::with_capacity(base.parts.len());
    for (idx, part) in base.parts.into_iter().enumerate() {
        layers.push(vectorfilm_core::Layer {
            id: format!("{}_{}", symbol_id, idx),
            parent: None,
            bone: None,
            rigid_body: None,
            spring: None,
            look_at: None,
            face_rig: None,
            skinned_ribbon: None,
            water: None,
            sph_fluid: None,
            god_rays: None,
            trail: None,
            light: None,
            weather: None,
            vector_shape: Some(part.shape),
            symbol_instance: None,
            follow_path: None,
            clip_mask_d: None,
            is_mask: false,
            masked_by: None,
            filters: Vec::new(),
            screen_space: false,
            asset: String::new(),
            transform: vectorfilm_core::Transform {
                position: vectorfilm_core::Animated::Keyframes(vectorfilm_core::Keyframes {
                    keyframes: vec![
                        vectorfilm_core::Keyframe { time: 0.0, value: part.offset, easing: vectorfilm_core::Easing::EaseInOut },
                        vectorfilm_core::Keyframe { time: mid, value: [part.offset[0], part.offset[1] - 3.5], easing: vectorfilm_core::Easing::EaseInOut },
                        vectorfilm_core::Keyframe { time: dur, value: part.offset, easing: vectorfilm_core::Easing::EaseInOut },
                    ],
                }),
                scale: vectorfilm_core::Animated::Keyframes(vectorfilm_core::Keyframes {
                    keyframes: vec![
                        vectorfilm_core::Keyframe { time: 0.0, value: [1.0, 1.0], easing: vectorfilm_core::Easing::EaseInOut },
                        vectorfilm_core::Keyframe { time: mid, value: [0.985, 1.018], easing: vectorfilm_core::Easing::EaseInOut },
                        vectorfilm_core::Keyframe { time: dur, value: [1.0, 1.0], easing: vectorfilm_core::Easing::EaseInOut },
                    ],
                }),
                z: vectorfilm_core::Animated::Static(idx as f32 * 0.01),
                ..vectorfilm_core::Transform::default()
            },
            visibility: vectorfilm_core::Visibility { from: 0.0, to: dur },
            text: None,
            particles: None,
            clip_rect: None,
            anchor: vectorfilm_core::Anchor::Center,
            behaviors: Vec::new(),
            blend_mode: vectorfilm_core::BlendMode::Normal,
            lip_sync: None,
            ground: false,
            ground_offset: 0.0,
            parallax: None,
            slot: None,
            slot_variant: None,
            interaction: None,
            video: None,
            image: None,
            color_transform: None,
            skew: None,
        });
    }
    Ok(VectorSymbol {
        id: symbol_id.to_string(),
        duration: dur,
        parts: Vec::new(),
        layers,
        default_slots: std::collections::HashMap::new(),
        glyph_runs: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use resvg::tiny_skia::{Color, FillRule as SkiaFillRule, Paint, PathBuilder, Transform};

    #[test]
    fn traces_two_color_png_into_native_vector_symbol() {
        let mut pixmap = Pixmap::new(128, 128).unwrap();
        let mut paint = Paint::default();
        paint.set_color(Color::from_rgba8(220, 60, 80, 255));
        let circle = PathBuilder::from_circle(64.0, 64.0, 44.0).unwrap();
        pixmap.fill_path(&circle, &paint, SkiaFillRule::Winding, Transform::identity(), None);

        paint.set_color(Color::from_rgba8(250, 220, 90, 255));
        let inner = PathBuilder::from_circle(64.0, 64.0, 16.0).unwrap();
        pixmap.fill_path(&inner, &paint, SkiaFillRule::Winding, Transform::identity(), None);

        let sym = trace_pixmap_as_symbol(&pixmap, "emblem", &TraceOptions::default());
        assert_eq!(sym.id, "emblem");
        assert!(sym.parts.len() >= 2, "expected at least 2 vtracer color regions, got {}", sym.parts.len());
    }
}
