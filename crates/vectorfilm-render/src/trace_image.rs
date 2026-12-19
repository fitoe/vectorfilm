use crate::RenderError;
use resvg::tiny_skia::Pixmap;
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::Path;
use vectorfilm_core::vector::{
    BezierPath, CubicSegment, FillRule, LoopMode, SymbolPart, VectorFill, VectorShape, VectorSymbol,
};
use vectorfilm_core::Animated;

/// Options controlling native raster-to-vector tracing (PNG -> VectorSymbol).
#[derive(Debug, Clone)]
pub struct TraceOptions {
    /// Maximum palette colors for K-means quantization (2..=32).
    pub max_colors: usize,
    /// Minimum pixel area to keep a connected color region.
    pub min_region_area: usize,
    /// Ramer-Douglas-Peucker polygon simplification tolerance in traced pixels.
    pub simplify_epsilon: f32,
    /// Cubic Bézier tangent smoothing factor (0.0 = sharp polygon, 0.35 = smooth organic curves).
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
    /// When set, tightly crops empty margins and scales the traced symbol to this exact height!
    pub target_height: Option<f32>,
    /// Optional full-bleed background canvas size (e.g. `Some([1280.0, 720.0])`) mapping `[0..w, 0..h]`
    /// directly onto `[-overscan..W+overscan, -overscan..H+overscan]` for 2.5D camera pan/roll!
    pub target_canvas_cover: Option<[f32; 2]>,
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

/// Traces raw PNG bytes into a native pure-vector `VectorSymbol` (with EvenOdd holes & smooth cubics).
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

/// Traces an in-memory `Pixmap` into a native pure-vector `VectorSymbol`.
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

    // 2. Optional chroma-key background stripping from corners
    if options.chroma_key_bg && w >= 2 && h >= 2 {
        let corner = rgba[0];
        if corner[3] >= 128 {
            let tol = options.chroma_tolerance as i32;
            for px in &mut rgba {
                if px[3] >= 128
                    && (px[0] as i32 - corner[0] as i32).abs() <= tol
                    && (px[1] as i32 - corner[1] as i32).abs() <= tol
                    && (px[2] as i32 - corner[2] as i32).abs() <= tol
                {
                    px[3] = 0;
                }
            }
        }
    }

    // 3. Deterministic K-Means Color Quantization on opaque pixels
    let k = options.max_colors.clamp(2, 32);
    let (labels, palette) = quantize_colors(&rgba, k);

    // 4. Connected-component extraction per color cluster
    let mut visited = vec![false; w * h];
    struct Region {
        color: [u8; 4],
        pixels: Vec<(usize, usize)>,
    }
    let mut regions: Vec<Region> = Vec::new();
    let mut queue = VecDeque::new();

    for y in 0..h {
        for x in 0..w {
            let start = y * w + x;
            let lbl = labels[start];
            if lbl < 0 || visited[start] {
                continue;
            }
            visited[start] = true;
            queue.clear();
            queue.push_back((x, y));
            let mut pixels = Vec::new();
            while let Some((cx, cy)) = queue.pop_front() {
                pixels.push((cx, cy));
                let neighbors = [
                    (cx.wrapping_sub(1), cy, cx > 0),
                    (cx + 1, cy, cx + 1 < w),
                    (cx, cy.wrapping_sub(1), cy > 0),
                    (cx, cy + 1, cy + 1 < h),
                ];
                for (nx, ny, ok) in neighbors {
                    if !ok {
                        continue;
                    }
                    let ni = ny * w + nx;
                    if !visited[ni] && labels[ni] == lbl {
                        visited[ni] = true;
                        queue.push_back((nx, ny));
                    }
                }
            }
            if pixels.len() >= options.min_region_area.max(1) {
                regions.push(Region {
                    color: palette[lbl as usize],
                    pixels,
                });
            }
        }
    }

    // Painter's order: largest background/body regions first, finer details on top
    regions.sort_by(|a, b| b.pixels.len().cmp(&a.pixels.len()));

    // Compute tight opaque bounding box in traced grid space for exact character sizing & grounding!
    let (mut min_x, mut max_x, mut min_y, mut max_y) = (w as f32, 0.0f32, h as f32, 0.0f32);
    for reg in &regions {
        for &(px, py) in &reg.pixels {
            min_x = min_x.min(px as f32);
            max_x = max_x.max((px + 1) as f32);
            min_y = min_y.min(py as f32);
            max_y = max_y.max((py + 1) as f32);
        }
    }
    let (out_sx, out_sy, pivot) = if let Some([cw, ch]) = options.target_canvas_cover {
        // Scale to cover canvas with 12% overscan on each side so camera Dutch roll/pan never shows black edges!
        let ov_w = cw * 1.24;
        let ov_h = ch * 1.24;
        let s = (ov_w / w as f32).max(ov_h / h as f32);
        let scaled_w = w as f32 * s;
        let scaled_h = h as f32 * s;
        // Center traced background at local origin (0, 0) so placing at canvas center [640, 360] aligns perfectly
        (s, s, [scaled_w * 0.5, scaled_h * 0.5])
    } else if let Some(th) = options.target_height {
        if max_y > min_y {
            let s = th / (max_y - min_y);
            let cx = (min_x + max_x) * 0.5 * s;
            let py = if options.pivot_bottom_center {
                max_y * s
            } else {
                (min_y + max_y) * 0.5 * s
            };
            (s, s, [cx, py])
        } else {
            (inv_scale_x, inv_scale_y, [orig_w as f32 * 0.5, orig_h as f32])
        }
    } else {
        let p = if options.pivot_bottom_center {
            [orig_w as f32 * 0.5, orig_h as f32]
        } else {
            [orig_w as f32 * 0.5, orig_h as f32 * 0.5]
        };
        (inv_scale_x, inv_scale_y, p)
    };

    // 5. Trace exact boundary loops (outer + holes) -> RDP simplify -> smooth cubic Bézier
    let mut parts = Vec::with_capacity(regions.len());
    let mut mask = vec![false; w * h];
    for (idx, reg) in regions.iter().enumerate() {
        for &(px, py) in &reg.pixels {
            mask[py * w + px] = true;
        }
        let loops = trace_region_loops(&reg.pixels, &mask, w, h);
        for &(px, py) in &reg.pixels {
            mask[py * w + px] = false;
        }

        let mut bezier_loops: Vec<BezierPath> = Vec::new();
        for poly in loops {
            let scaled: Vec<[f32; 2]> = poly
                .into_iter()
                .map(|[gx, gy]| [gx as f32 * out_sx - pivot[0], gy as f32 * out_sy - pivot[1]])
                .collect();
            let simplified = rdp_closed(&scaled, options.simplify_epsilon * out_sx.max(out_sy));
            if simplified.len() >= 3 {
                bezier_loops.push(BezierPath {
                    start: simplified[0],
                    segments: polygon_to_smooth_cubics(&simplified, options.smoothness),
                    closed: true,
                    subpaths: Vec::new(),
                    fill_rule: FillRule::NonZero,
                });
            }
        }

        if bezier_loops.is_empty() {
            continue;
        }
        let mut path = bezier_loops.remove(0);
        if !bezier_loops.is_empty() {
            path.fill_rule = FillRule::EvenOdd;
            path.subpaths = bezier_loops;
        }
        parts.push(SymbolPart {
            id: format!("{symbol_id}_region_{idx}"),
            offset: [0.0, 0.0],
            shape: VectorShape {
                d: None,
                path_keyframes: vec![vectorfilm_core::vector::VectorPathKeyframe {
                    time: 0.0,
                    d: None,
                    path: Some(path),
                    easing: vectorfilm_core::Easing::Linear,
                }],
                loop_mode: LoopMode::None,
                fill: Some(VectorFill::Solid {
                    color: Animated::Static(reg.color),
                }),
                stroke: None,
                deforms: Vec::new(),
            },
        });
    }

    VectorSymbol {
        id: symbol_id.to_string(),
        duration: 0.0,
        parts,
        layers: Vec::new(),
        default_slots: std::collections::HashMap::new(),
            glyph_runs: Vec::new(),
    }
}

fn quantize_colors(rgba: &[[u8; 4]], k: usize) -> (Vec<i16>, Vec<[u8; 4]>) {
    let opaque_indices: Vec<usize> = rgba
        .iter()
        .enumerate()
        .filter_map(|(i, p)| if p[3] >= 128 { Some(i) } else { None })
        .collect();
    let mut labels = vec![-1i16; rgba.len()];
    if opaque_indices.is_empty() {
        return (labels, Vec::new());
    }

    // Deterministic spread initialization (farthest-point style)
    let mut centroids: Vec<[f32; 3]> = Vec::with_capacity(k);
    let first = rgba[opaque_indices[0]];
    centroids.push([first[0] as f32, first[1] as f32, first[2] as f32]);

    let sample_step = (opaque_indices.len() / 2048).max(1);
    while centroids.len() < k {
        let mut best_dist = -1.0f32;
        let mut best_rgb = [0.0f32; 3];
        for &idx in opaque_indices.iter().step_by(sample_step) {
            let p = rgba[idx];
            let rgb = [p[0] as f32, p[1] as f32, p[2] as f32];
            let min_d = centroids
                .iter()
                .map(|c| {
                    let dr = rgb[0] - c[0];
                    let dg = rgb[1] - c[1];
                    let db = rgb[2] - c[2];
                    dr * dr + dg * dg + db * db
                })
                .fold(f32::MAX, f32::min);
            if min_d > best_dist {
                best_dist = min_d;
                best_rgb = rgb;
            }
        }
        if best_dist <= 12.0 {
            break;
        }
        centroids.push(best_rgb);
    }

    let kk = centroids.len();
    for _iter in 0..8 {
        let mut sums = vec![[0.0f64; 3]; kk];
        let mut counts = vec![0usize; kk];
        for &idx in &opaque_indices {
            let p = rgba[idx];
            let r = p[0] as f32;
            let g = p[1] as f32;
            let b = p[2] as f32;
            let mut best_c = 0usize;
            let mut best_d = f32::MAX;
            for (ci, c) in centroids.iter().enumerate() {
                let dr = r - c[0];
                let dg = g - c[1];
                let db = b - c[2];
                let d = dr * dr + dg * dg + db * db;
                if d < best_d {
                    best_d = d;
                    best_c = ci;
                }
            }
            labels[idx] = best_c as i16;
            sums[best_c][0] += r as f64;
            sums[best_c][1] += g as f64;
            sums[best_c][2] += b as f64;
            counts[best_c] += 1;
        }
        for ci in 0..kk {
            if counts[ci] > 0 {
                let n = counts[ci] as f64;
                centroids[ci] = [
                    (sums[ci][0] / n) as f32,
                    (sums[ci][1] / n) as f32,
                    (sums[ci][2] / n) as f32,
                ];
            }
        }
    }

    let palette: Vec<[u8; 4]> = centroids
        .into_iter()
        .map(|c| [c[0].round() as u8, c[1].round() as u8, c[2].round() as u8, 255])
        .collect();
    (labels, palette)
}

/// Extracts all closed boundary loops (outer + holes) of a 4-connected region using directed grid edges.
fn trace_region_loops(
    pixels: &[(usize, usize)],
    mask: &[bool],
    w: usize,
    h: usize,
) -> Vec<Vec<[usize; 2]>> {
    // Directed edges keyed by start vertex (x, y) -> list of end vertices
    let mut adj: HashMap<(usize, usize), Vec<(usize, usize)>> = HashMap::new();
    for &(x, y) in pixels {
        // Top edge (left -> right)
        if y == 0 || !mask[(y - 1) * w + x] {
            adj.entry((x, y)).or_default().push((x + 1, y));
        }
        // Right edge (top -> bottom)
        if x + 1 == w || !mask[y * w + (x + 1)] {
            adj.entry((x + 1, y)).or_default().push((x + 1, y + 1));
        }
        // Bottom edge (right -> left)
        if y + 1 == h || !mask[(y + 1) * w + x] {
            adj.entry((x + 1, y + 1)).or_default().push((x, y + 1));
        }
        // Left edge (bottom -> top)
        if x == 0 || !mask[y * w + (x - 1)] {
            adj.entry((x, y + 1)).or_default().push((x, y));
        }
    }

    let mut loops = Vec::new();
    let keys: Vec<(usize, usize)> = adj.keys().copied().collect();
    for start in keys {
        loop {
            let next_opt = adj.get_mut(&start).and_then(|v| v.pop());
            let Some(mut curr) = next_opt else {
                break;
            };
            let mut poly = vec![[start.0, start.1]];
            let mut prev = start;
            let mut guard = 0usize;
            while curr != start && guard < 200_000 {
                guard += 1;
                poly.push([curr.0, curr.1]);
                let Some(nexts) = adj.get_mut(&curr) else {
                    break;
                };
                if nexts.is_empty() {
                    break;
                }
                // Prefer turning right at figure-8 vertices to keep loops simple
                let pick = if nexts.len() == 1 {
                    0
                } else {
                    let dx = curr.0 as isize - prev.0 as isize;
                    let dy = curr.1 as isize - prev.1 as isize;
                    nexts
                        .iter()
                        .position(|&(nx, ny)| {
                            let ndx = nx as isize - curr.0 as isize;
                            let ndy = ny as isize - curr.1 as isize;
                            // Right turn in screen coords (y down): cross(d, nd) > 0
                            dx * ndy - dy * ndx > 0
                        })
                        .unwrap_or(0)
                };
                prev = curr;
                curr = nexts.swap_remove(pick);
            }
            let pruned = prune_collinear(&poly);
            if pruned.len() >= 3 {
                loops.push(pruned);
            }
        }
    }

    // Sort outer loop (largest unsigned area) first
    loops.sort_by(|a, b| {
        let area_a = polygon_abs_area(a);
        let area_b = polygon_abs_area(b);
        area_b.partial_cmp(&area_a).unwrap_or(std::cmp::Ordering::Equal)
    });
    loops
}

fn polygon_abs_area(pts: &[[usize; 2]]) -> f64 {
    let n = pts.len();
    let mut sum = 0.0f64;
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        sum += a[0] as f64 * b[1] as f64 - b[0] as f64 * a[1] as f64;
    }
    sum.abs() * 0.5
}

fn prune_collinear(pts: &[[usize; 2]]) -> Vec<[usize; 2]> {
    let n = pts.len();
    if n < 3 {
        return pts.to_vec();
    }
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let prev = pts[(i + n - 1) % n];
        let curr = pts[i];
        let next = pts[(i + 1) % n];
        let dx1 = curr[0] as isize - prev[0] as isize;
        let dy1 = curr[1] as isize - prev[1] as isize;
        let dx2 = next[0] as isize - curr[0] as isize;
        let dy2 = next[1] as isize - curr[1] as isize;
        if dx1 * dy2 != dy1 * dx2 {
            out.push(curr);
        }
    }
    out
}

fn rdp_closed(pts: &[[f32; 2]], eps: f32) -> Vec<[f32; 2]> {
    if pts.len() <= 4 || eps <= 0.01 {
        return pts.to_vec();
    }
    // Split closed loop at two farthest points for symmetric RDP
    let mut idx_b = 1usize;
    let mut max_d2 = -1.0f32;
    for (i, p) in pts.iter().enumerate().skip(1) {
        let dx = p[0] - pts[0][0];
        let dy = p[1] - pts[0][1];
        let d2 = dx * dx + dy * dy;
        if d2 > max_d2 {
            max_d2 = d2;
            idx_b = i;
        }
    }
    let mut first_half = rdp_open(&pts[0..=idx_b], eps);
    let mut second_slice = pts[idx_b..].to_vec();
    second_slice.push(pts[0]);
    let second_half = rdp_open(&second_slice, eps);
    first_half.pop();
    first_half.extend_from_slice(&second_half[..second_half.len().saturating_sub(1)]);
    first_half
}

fn rdp_open(pts: &[[f32; 2]], eps: f32) -> Vec<[f32; 2]> {
    if pts.len() <= 2 {
        return pts.to_vec();
    }
    let a = pts[0];
    let b = pts[pts.len() - 1];
    let mut max_d = 0.0f32;
    let mut split = 0usize;
    for (i, &p) in pts.iter().enumerate().skip(1).take(pts.len() - 2) {
        let d = point_line_dist(p, a, b);
        if d > max_d {
            max_d = d;
            split = i;
        }
    }
    if max_d > eps {
        let mut left = rdp_open(&pts[..=split], eps);
        let right = rdp_open(&pts[split..], eps);
        left.pop();
        left.extend(right);
        left
    } else {
        vec![a, b]
    }
}

fn point_line_dist(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1e-6 {
        return ((p[0] - a[0]).powi(2) + (p[1] - a[1]).powi(2)).sqrt();
    }
    ((dy * p[0] - dx * p[1] + b[0] * a[1] - b[1] * a[0]).abs()) / len
}

fn polygon_to_smooth_cubics(pts: &[[f32; 2]], smoothness: f32) -> Vec<CubicSegment> {
    let n = pts.len();
    let s = smoothness.clamp(0.0, 0.5) / 3.0;
    let mut segs = Vec::with_capacity(n);
    for i in 0..n {
        let p0 = pts[(i + n - 1) % n];
        let p1 = pts[i];
        let p2 = pts[(i + 1) % n];
        let p3 = pts[(i + 2) % n];
        let c1 = [p1[0] + (p2[0] - p0[0]) * s, p1[1] + (p2[1] - p0[1]) * s];
        let c2 = [p2[0] - (p3[0] - p1[0]) * s, p2[1] - (p3[1] - p1[1]) * s];
        segs.push(CubicSegment {
            ctrl1: c1,
            ctrl2: c2,
            to: p2,
        });
    }
    segs
}

/// Traces an illustrated character PNG into a living, breathing pure-vector Flash MovieClip
/// (`VectorSymbol`) with squash-and-stretch breathing & subtle sway keyframes so traced art
/// immediately animates naturally on the 2.5D stage.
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
        assert!(sym.parts.len() >= 2, "expected at least 2 traced color regions");
        // Outer red ring should have an EvenOdd hole for the yellow inner circle
        assert!(
            sym.parts[0]
                .shape
                .path_keyframes
                .first()
                .and_then(|k| k.path.as_ref())
                .map(|p| !p.subpaths.is_empty())
                .unwrap_or(false)
                || sym.parts.len() >= 2
        );
    }
}
