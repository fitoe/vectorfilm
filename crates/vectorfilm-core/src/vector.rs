use crate::{Animated, Easing};
use i_overlay::core::fill_rule::FillRule as OverlayFillRule;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::float::single::SingleFloatOverlay;
use kurbo::{BezPath as KurboBezPath, PathEl as KurboPathEl, Point as KurboPoint, Shape as KurboShape};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// A single cubic Bézier curve segment from the previous anchor to `to`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct CubicSegment {
    pub ctrl1: [f32; 2],
    pub ctrl2: [f32; 2],
    pub to: [f32; 2],
}

/// Winding / fill rule for compound vector paths (supports EvenOdd holes like Adobe Flash).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum FillRule {
    #[default]
    NonZero,
    EvenOdd,
}

/// Native cubic Bézier vector path (supports single or multi-subpath compound shapes with holes).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct BezierPath {
    pub start: [f32; 2],
    pub segments: Vec<CubicSegment>,
    #[serde(default = "default_closed")]
    pub closed: bool,
    /// Additional subpaths for compound shapes (e.g. `M ... Z M ... Z` holes or disjoint islands).
    #[serde(default)]
    pub subpaths: Vec<BezierPath>,
    #[serde(default)]
    pub fill_rule: FillRule,
}

fn default_closed() -> bool {
    true
}

impl BezierPath {
    /// Parses a standard W3C SVG `d` path string (`M/m, L/l, H/h, V/v, C/c, S/s, Q/q, T/t, A/a, Z/z`)
    /// into a native cubic `BezierPath` via `kurbo::BezPath::from_svg`.
    pub fn from_svg_d(d: &str) -> Result<Self, String> {
        let trimmed = d.trim();
        if trimmed.is_empty() {
            return Ok(Self {
                start: [0.0, 0.0],
                segments: Vec::new(),
                closed: false,
                subpaths: Vec::new(),
                fill_rule: FillRule::NonZero,
            });
        }
        let kpath = KurboBezPath::from_svg(trimmed)
            .map_err(|e| format!("kurbo SVG path parse error: {e:?}"))?;

        let mut start = [0.0_f32; 2];
        let mut cur = [0.0_f32; 2];
        let mut segments = Vec::new();
        let mut closed = false;
        let mut has_start = false;
        let mut finished_subpaths: Vec<BezierPath> = Vec::new();

        for el in kpath.elements() {
            match *el {
                KurboPathEl::MoveTo(p) => {
                    let pt = [p.x as f32, p.y as f32];
                    if has_start && !segments.is_empty() {
                        finished_subpaths.push(BezierPath {
                            start,
                            segments: std::mem::take(&mut segments),
                            closed,
                            subpaths: Vec::new(),
                            fill_rule: FillRule::NonZero,
                        });
                        closed = false;
                    }
                    start = pt;
                    cur = pt;
                    has_start = true;
                }
                KurboPathEl::LineTo(p) => {
                    let to = [p.x as f32, p.y as f32];
                    let c1 = [cur[0] + (to[0] - cur[0]) / 3.0, cur[1] + (to[1] - cur[1]) / 3.0];
                    let c2 = [cur[0] + (to[0] - cur[0]) * 2.0 / 3.0, cur[1] + (to[1] - cur[1]) * 2.0 / 3.0];
                    segments.push(CubicSegment { ctrl1: c1, ctrl2: c2, to });
                    cur = to;
                }
                KurboPathEl::QuadTo(q, p) => {
                    let qp = [q.x as f32, q.y as f32];
                    let to = [p.x as f32, p.y as f32];
                    let ctrl1 = [cur[0] + (qp[0] - cur[0]) * (2.0 / 3.0), cur[1] + (qp[1] - cur[1]) * (2.0 / 3.0)];
                    let ctrl2 = [to[0] + (qp[0] - to[0]) * (2.0 / 3.0), to[1] + (qp[1] - to[1]) * (2.0 / 3.0)];
                    segments.push(CubicSegment { ctrl1, ctrl2, to });
                    cur = to;
                }
                KurboPathEl::CurveTo(c1, c2, p) => {
                    let ctrl1 = [c1.x as f32, c1.y as f32];
                    let ctrl2 = [c2.x as f32, c2.y as f32];
                    let to = [p.x as f32, p.y as f32];
                    segments.push(CubicSegment { ctrl1, ctrl2, to });
                    cur = to;
                }
                KurboPathEl::ClosePath => {
                    closed = true;
                    if (cur[0] - start[0]).hypot(cur[1] - start[1]) > 0.5 {
                        let c1 = [cur[0] + (start[0] - cur[0]) / 3.0, cur[1] + (start[1] - cur[1]) / 3.0];
                        let c2 = [cur[0] + (start[0] - cur[0]) * 2.0 / 3.0, cur[1] + (start[1] - cur[1]) * 2.0 / 3.0];
                        segments.push(CubicSegment { ctrl1: c1, ctrl2: c2, to: start });
                    }
                    cur = start;
                }
            }
        }

        if finished_subpaths.is_empty() {
            Ok(Self {
                start,
                segments,
                closed,
                subpaths: Vec::new(),
                fill_rule: FillRule::NonZero,
            })
        } else {
            if !segments.is_empty() {
                finished_subpaths.push(BezierPath {
                    start,
                    segments,
                    closed,
                    subpaths: Vec::new(),
                    fill_rule: FillRule::NonZero,
                });
            }
            let mut primary = finished_subpaths.remove(0);
            primary.subpaths = finished_subpaths;
            primary.fill_rule = FillRule::EvenOdd;
            Ok(primary)
        }
    }

    /// Serializes this `BezierPath` (including compound `subpaths` holes/islands) into a compact SVG `d` string.
    pub fn to_svg_d(&self) -> String {
        fn write_single(p: &BezierPath, out: &mut String) {
            use std::fmt::Write;
            if p.segments.is_empty() {
                return;
            }
            if !out.is_empty() {
                out.push(' ');
            }
            let _ = write!(out, "M {:.2},{:.2}", p.start[0], p.start[1]);
            for seg in &p.segments {
                let _ = write!(
                    out,
                    " C {:.2},{:.2} {:.2},{:.2} {:.2},{:.2}",
                    seg.ctrl1[0],
                    seg.ctrl1[1],
                    seg.ctrl2[0],
                    seg.ctrl2[1],
                    seg.to[0],
                    seg.to[1]
                );
            }
            if p.closed {
                out.push_str(" Z");
            }
        }
        let mut out = String::with_capacity((self.segments.len() + 1) * 44);
        write_single(self, &mut out);
        for sub in &self.subpaths {
            write_single(sub, &mut out);
        }
        out
    }

    /// Builds a smooth closed or open cubic Bézier path from control points using Catmull-Rom tangents.
    pub fn smooth_from_points(points: &[[f32; 2]], closed: bool, tension: f32) -> Self {
        if points.len() < 2 {
            return Self {
                start: points.first().copied().unwrap_or([0.0, 0.0]),
                segments: Vec::new(),
                closed,
                subpaths: Vec::new(),
                fill_rule: FillRule::NonZero,
            };
        }
        let n = points.len();
        let t = tension.clamp(0.05, 1.0) / 6.0;
        let seg_count = if closed { n } else { n - 1 };
        let mut segments = Vec::with_capacity(seg_count);

        for i in 0..seg_count {
            let p0 = if i == 0 {
                if closed { points[n - 1] } else { points[0] }
            } else {
                points[i - 1]
            };
            let p1 = points[i];
            let p2 = points[(i + 1) % n];
            let p3 = if i + 2 < n {
                points[i + 2]
            } else if closed {
                points[(i + 2) % n]
            } else {
                points[n - 1]
            };

            let ctrl1 = [p1[0] + (p2[0] - p0[0]) * t, p1[1] + (p2[1] - p0[1]) * t];
            let ctrl2 = [p2[0] - (p3[0] - p1[0]) * t, p2[1] - (p3[1] - p1[1]) * t];
            segments.push(CubicSegment { ctrl1, ctrl2, to: p2 });
        }

        Self {
            start: points[0],
            segments,
            closed,
            subpaths: Vec::new(),
            fill_rule: FillRule::NonZero,
        }
    }

    fn split_cubic(
        p0: [f32; 2],
        seg: CubicSegment,
        t: f32,
    ) -> (CubicSegment, CubicSegment) {
        let lerp = |a: [f32; 2], b: [f32; 2]| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
        let p01 = lerp(p0, seg.ctrl1);
        let p12 = lerp(seg.ctrl1, seg.ctrl2);
        let p23 = lerp(seg.ctrl2, seg.to);
        let p012 = lerp(p01, p12);
        let p123 = lerp(p12, p23);
        let mid = lerp(p012, p123);
        (
            CubicSegment { ctrl1: p01, ctrl2: p012, to: mid },
            CubicSegment { ctrl1: p123, ctrl2: p23, to: seg.to },
        )
    }

    /// Subdivides segments until the path has `target_segs` cubic segments so any two paths can morph smoothly.
    pub fn resample_to_segment_count(&self, target_segs: usize) -> Self {
        if self.segments.is_empty() || self.segments.len() >= target_segs {
            return self.clone();
        }
        let mut out = self.clone();
        while out.segments.len() < target_segs {
            let mut best_idx = 0usize;
            let mut best_len = -1.0_f32;
            let mut cur = out.start;
            for (i, seg) in out.segments.iter().enumerate() {
                let d = (seg.to[0] - cur[0]).hypot(seg.to[1] - cur[1])
                    + (seg.ctrl1[0] - cur[0]).hypot(seg.ctrl1[1] - cur[1]) * 0.25;
                if d > best_len {
                    best_len = d;
                    best_idx = i;
                }
                cur = seg.to;
            }
            let p0 = if best_idx == 0 {
                out.start
            } else {
                out.segments[best_idx - 1].to
            };
            let seg = out.segments[best_idx];
            let (left, right) = Self::split_cubic(p0, seg, 0.5);
            out.segments[best_idx] = left;
            out.segments.insert(best_idx + 1, right);
        }
        out
    }

    /// Evaluates a polyline approximation of this cubic Bézier path for arc-length trimming & rendering.
    pub fn flatten(&self, steps_per_seg: usize) -> Vec<[f32; 2]> {
        let steps = steps_per_seg.clamp(4, 32);
        let mut pts = Vec::with_capacity(1 + self.segments.len() * steps);
        pts.push(self.start);
        let mut p0 = self.start;
        for seg in &self.segments {
            for s in 1..=steps {
                let t = s as f32 / steps as f32;
                let u = 1.0 - t;
                let x = u * u * u * p0[0]
                    + 3.0 * u * u * t * seg.ctrl1[0]
                    + 3.0 * u * t * t * seg.ctrl2[0]
                    + t * t * t * seg.to[0];
                let y = u * u * u * p0[1]
                    + 3.0 * u * u * t * seg.ctrl1[1]
                    + 3.0 * u * t * t * seg.ctrl2[1]
                    + t * t * t * seg.to[1];
                pts.push([x, y]);
            }
            p0 = seg.to;
        }
        pts
    }
}

/// Rotates the starting segment of a closed Bézier path by `shift` segments (anti-twist / Shape Hints).
pub fn rotate_closed_bezier(path: &BezierPath, shift: usize) -> BezierPath {
    let n = path.segments.len();
    if !path.closed || n <= 1 {
        return path.clone();
    }
    let s = shift % n;
    if s == 0 {
        return path.clone();
    }
    let new_start = path.segments[s - 1].to;
    let mut new_segs = Vec::with_capacity(n);
    new_segs.extend_from_slice(&path.segments[s..]);
    new_segs.extend_from_slice(&path.segments[..s]);
    BezierPath {
        start: new_start,
        segments: new_segs,
        closed: true,
        subpaths: path.subpaths.clone(),
        fill_rule: path.fill_rule,
    }
}

/// Finds the cyclic segment shift of closed path `b` that minimizes total squared anchor travel distance
/// from `a` (automatic anti-twist alignment for smooth Adobe Flash-style shape morphing).
fn best_anti_twist_shift(a: &BezierPath, b: &BezierPath) -> usize {
    let n = a.segments.len();
    if !a.closed || !b.closed || n <= 1 || b.segments.len() != n {
        return 0;
    }
    let mut best_shift = 0usize;
    let mut best_cost = f32::MAX;
    for shift in 0..n {
        let mut cost = 0.0f32;
        for i in 0..n {
            let pa = a.segments[i].to;
            let pb = b.segments[(i + shift) % n].to;
            let dx = pa[0] - pb[0];
            let dy = pa[1] - pb[1];
            cost += dx * dx + dy * dy;
        }
        if cost < best_cost {
            best_cost = cost;
            best_shift = shift;
        }
    }
    best_shift
}

/// Morphs between two arbitrary cubic Bézier paths with optional Flash-style `shape_hints`
/// (`[from_seg_idx, to_seg_idx]`) and automatic anti-twist cyclic alignment for closed contours!
pub fn morph_bezier_paths_with_hints(
    a: &BezierPath,
    b: &BezierPath,
    alpha: f32,
    shape_hints: &[[usize; 2]],
) -> BezierPath {
    let t = alpha.clamp(0.0, 1.0);
    let target = a.segments.len().max(b.segments.len());
    let pa = a.resample_to_segment_count(target);
    let mut pb = b.resample_to_segment_count(target);

    if pa.closed && pb.closed && target > 1 {
        let shift = if let Some(&[from_idx, to_idx]) = shape_hints.first() {
            (to_idx + target - (from_idx % target)) % target
        } else {
            best_anti_twist_shift(&pa, &pb)
        };
        if shift > 0 {
            pb = rotate_closed_bezier(&pb, shift);
        }
    }

    let lerp2 = |u: [f32; 2], v: [f32; 2]| [u[0] + (v[0] - u[0]) * t, u[1] + (v[1] - u[1]) * t];

    let start = lerp2(pa.start, pb.start);
    let segments = pa
        .segments
        .iter()
        .zip(pb.segments.iter())
        .map(|(sa, sb)| CubicSegment {
            ctrl1: lerp2(sa.ctrl1, sb.ctrl1),
            ctrl2: lerp2(sa.ctrl2, sb.ctrl2),
            to: lerp2(sa.to, sb.to),
        })
        .collect();

    let subpaths = if !pa.subpaths.is_empty() && pa.subpaths.len() == pb.subpaths.len() {
        pa.subpaths
            .iter()
            .zip(pb.subpaths.iter())
            .map(|(sa, sb)| morph_bezier_paths(sa, sb, t))
            .collect()
    } else if !pa.subpaths.is_empty() {
        pa.subpaths.clone()
    } else {
        pb.subpaths.clone()
    };

    BezierPath {
        start,
        segments,
        closed: pa.closed || pb.closed,
        subpaths,
        fill_rule: if pa.fill_rule == FillRule::EvenOdd || pb.fill_rule == FillRule::EvenOdd {
            FillRule::EvenOdd
        } else {
            FillRule::NonZero
        },
    }
}

/// Morphs between two arbitrary cubic Bézier paths (automatically aligning segment counts & preventing closed-contour twist!).
pub fn morph_bezier_paths(a: &BezierPath, b: &BezierPath, alpha: f32) -> BezierPath {
    morph_bezier_paths_with_hints(a, b, alpha, &[])
}

/// Loop mode for shape-morphing keyframe tracks.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum LoopMode {
    #[default]
    None,
    Cycle,
    PingPong,
}

/// Keyframe for native Shape Morphing: supports either concise SVG `d` string OR explicit `BezierPath`!
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VectorPathKeyframe {
    pub time: f32,
    #[serde(default)]
    pub d: Option<String>,
    #[serde(default)]
    pub path: Option<BezierPath>,
    #[serde(default)]
    pub easing: Easing,
}

impl VectorPathKeyframe {
    pub fn resolve_path(&self) -> Option<BezierPath> {
        if let Some(d) = &self.d {
            BezierPath::from_svg_d(d).ok()
        } else {
            self.path.clone()
        }
    }
}

/// Multi-stop gradient color stop (0.0..=1.0).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GradientStop {
    pub offset: f32,
    pub color: Animated<[u8; 4]>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct EvaluatedGradientStop {
    pub offset: f32,
    pub color: [u8; 4],
}

/// Vector fill style with animated color morphing & multi-stop gradient support!
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum VectorFill {
    Solid {
        color: Animated<[u8; 4]>,
    },
    LinearGradient {
        start: [f32; 2],
        end: [f32; 2],
        #[serde(default = "default_white_animated")]
        color_start: Animated<[u8; 4]>,
        #[serde(default = "default_white_animated")]
        color_end: Animated<[u8; 4]>,
        #[serde(default)]
        stops: Vec<GradientStop>,
    },
    RadialGradient {
        center: [f32; 2],
        radius: f32,
        #[serde(default = "default_white_animated")]
        color_inner: Animated<[u8; 4]>,
        #[serde(default = "default_white_animated")]
        color_outer: Animated<[u8; 4]>,
        #[serde(default)]
        stops: Vec<GradientStop>,
    },
    /// Elliptical / rotated / focal radial gradient defined by a full 2×3 affine matrix
    /// mapping the unit Flash gradient square `[-819.2..819.2]` into local shape pixels.
    MatrixRadialGradient {
        matrix: [f32; 6],
        #[serde(default)]
        focal_point: f32,
        #[serde(default = "default_white_animated")]
        color_inner: Animated<[u8; 4]>,
        #[serde(default = "default_white_animated")]
        color_outer: Animated<[u8; 4]>,
        #[serde(default)]
        stops: Vec<GradientStop>,
    },
    /// Native bitmap texture fill (SWF FillStyle `0x40..=0x43`) with full 2×3 affine matrix.
    Bitmap {
        source: String,
        /// 2×3 affine matrix `[a, b, c, d, tx, ty]` mapping bitmap pixels into shape space.
        matrix: [f32; 6],
        #[serde(default)]
        repeat: bool,
        #[serde(default = "default_true_fill")]
        smoothed: bool,
    },
}

fn default_true_fill() -> bool {
    true
}

fn default_white_animated() -> Animated<[u8; 4]> {
    Animated::Static([255, 255, 255, 255])
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EvaluatedVectorFill {
    Solid {
        color: [u8; 4],
    },
    LinearGradient {
        start: [f32; 2],
        end: [f32; 2],
        color_start: [u8; 4],
        color_end: [u8; 4],
        #[serde(default)]
        stops: Vec<EvaluatedGradientStop>,
    },
    RadialGradient {
        center: [f32; 2],
        radius: f32,
        color_inner: [u8; 4],
        color_outer: [u8; 4],
        #[serde(default)]
        stops: Vec<EvaluatedGradientStop>,
    },
    MatrixRadialGradient {
        matrix: [f32; 6],
        #[serde(default)]
        focal_point: f32,
        color_inner: [u8; 4],
        color_outer: [u8; 4],
        #[serde(default)]
        stops: Vec<EvaluatedGradientStop>,
    },
    Bitmap {
        source: String,
        matrix: [f32; 6],
        repeat: bool,
        smoothed: bool,
    },
}

impl EvaluatedVectorFill {
    /// Samples the gradient color at normalized parameter `t` in `[0.0, 1.0]`, supporting multi-stop gradients.
    pub fn sample_stops(stops: &[EvaluatedGradientStop], fallback_a: [u8; 4], fallback_b: [u8; 4], t: f32) -> [u8; 4] {
        let u = t.clamp(0.0, 1.0);
        if stops.len() < 2 {
            return [
                (fallback_a[0] as f32 + (fallback_b[0] as f32 - fallback_a[0] as f32) * u) as u8,
                (fallback_a[1] as f32 + (fallback_b[1] as f32 - fallback_a[1] as f32) * u) as u8,
                (fallback_a[2] as f32 + (fallback_b[2] as f32 - fallback_a[2] as f32) * u) as u8,
                (fallback_a[3] as f32 + (fallback_b[3] as f32 - fallback_a[3] as f32) * u) as u8,
            ];
        }
        if u <= stops[0].offset {
            return stops[0].color;
        }
        for pair in stops.windows(2) {
            let s0 = pair[0];
            let s1 = pair[1];
            if u <= s1.offset {
                let span = (s1.offset - s0.offset).max(1e-5);
                let a = ((u - s0.offset) / span).clamp(0.0, 1.0);
                return [
                    (s0.color[0] as f32 + (s1.color[0] as f32 - s0.color[0] as f32) * a) as u8,
                    (s0.color[1] as f32 + (s1.color[1] as f32 - s0.color[1] as f32) * a) as u8,
                    (s0.color[2] as f32 + (s1.color[2] as f32 - s0.color[2] as f32) * a) as u8,
                    (s0.color[3] as f32 + (s1.color[3] as f32 - s0.color[3] as f32) * a) as u8,
                ];
            }
        }
        stops.last().map(|s| s.color).unwrap_or(fallback_b)
    }
}

impl VectorFill {
    pub fn evaluate(&self, t: f32) -> EvaluatedVectorFill {
        match self {
            VectorFill::Solid { color } => EvaluatedVectorFill::Solid {
                color: color.sample(t).unwrap_or([255, 255, 255, 255]),
            },
            VectorFill::LinearGradient {
                start,
                end,
                color_start,
                color_end,
                stops,
            } => {
                let mut eval_stops: Vec<EvaluatedGradientStop> = stops
                    .iter()
                    .map(|s| EvaluatedGradientStop {
                        offset: s.offset.clamp(0.0, 1.0),
                        color: s.color.sample(t).unwrap_or([255, 255, 255, 255]),
                    })
                    .collect();
                eval_stops.sort_by(|a, b| a.offset.partial_cmp(&b.offset).unwrap_or(std::cmp::Ordering::Equal));
                let cs = eval_stops
                    .first()
                    .map(|s| s.color)
                    .unwrap_or_else(|| color_start.sample(t).unwrap_or([255, 255, 255, 255]));
                let ce = eval_stops
                    .last()
                    .map(|s| s.color)
                    .unwrap_or_else(|| color_end.sample(t).unwrap_or([255, 255, 255, 255]));
                EvaluatedVectorFill::LinearGradient {
                    start: *start,
                    end: *end,
                    color_start: cs,
                    color_end: ce,
                    stops: eval_stops,
                }
            }
            VectorFill::RadialGradient {
                center,
                radius,
                color_inner,
                color_outer,
                stops,
            } => {
                let mut eval_stops: Vec<EvaluatedGradientStop> = stops
                    .iter()
                    .map(|s| EvaluatedGradientStop {
                        offset: s.offset.clamp(0.0, 1.0),
                        color: s.color.sample(t).unwrap_or([255, 255, 255, 255]),
                    })
                    .collect();
                eval_stops.sort_by(|a, b| a.offset.partial_cmp(&b.offset).unwrap_or(std::cmp::Ordering::Equal));
                let ci = eval_stops
                    .first()
                    .map(|s| s.color)
                    .unwrap_or_else(|| color_inner.sample(t).unwrap_or([255, 255, 255, 255]));
                let co = eval_stops
                    .last()
                    .map(|s| s.color)
                    .unwrap_or_else(|| color_outer.sample(t).unwrap_or([255, 255, 255, 255]));
                EvaluatedVectorFill::RadialGradient {
                    center: *center,
                    radius: *radius,
                    color_inner: ci,
                    color_outer: co,
                    stops: eval_stops,
                }
            }
            VectorFill::MatrixRadialGradient {
                matrix,
                focal_point,
                color_inner,
                color_outer,
                stops,
            } => {
                let mut eval_stops: Vec<EvaluatedGradientStop> = stops
                    .iter()
                    .map(|s| EvaluatedGradientStop {
                        offset: s.offset.clamp(0.0, 1.0),
                        color: s.color.sample(t).unwrap_or([255, 255, 255, 255]),
                    })
                    .collect();
                eval_stops.sort_by(|a, b| a.offset.partial_cmp(&b.offset).unwrap_or(std::cmp::Ordering::Equal));
                let ci = eval_stops
                    .first()
                    .map(|s| s.color)
                    .unwrap_or_else(|| color_inner.sample(t).unwrap_or([255, 255, 255, 255]));
                let co = eval_stops
                    .last()
                    .map(|s| s.color)
                    .unwrap_or_else(|| color_outer.sample(t).unwrap_or([255, 255, 255, 255]));
                EvaluatedVectorFill::MatrixRadialGradient {
                    matrix: *matrix,
                    focal_point: *focal_point,
                    color_inner: ci,
                    color_outer: co,
                    stops: eval_stops,
                }
            }
            VectorFill::Bitmap {
                source,
                matrix,
                repeat,
                smoothed,
            } => EvaluatedVectorFill::Bitmap {
                source: source.clone(),
                matrix: *matrix,
                repeat: *repeat,
                smoothed: *smoothed,
            },
        }
    }

    pub fn with_color_override(&self, color: [u8; 4]) -> Self {
        match self {
            VectorFill::Solid { .. } => VectorFill::Solid {
                color: Animated::Static(color),
            },
            VectorFill::LinearGradient { start, end, .. } => VectorFill::LinearGradient {
                start: *start,
                end: *end,
                color_start: Animated::Static(color),
                color_end: Animated::Static([
                    (color[0] as f32 * 0.62) as u8,
                    (color[1] as f32 * 0.62) as u8,
                    (color[2] as f32 * 0.68) as u8,
                    color[3],
                ]),
                stops: Vec::new(),
            },
            VectorFill::RadialGradient { center, radius, .. } => VectorFill::RadialGradient {
                center: *center,
                radius: *radius,
                color_inner: Animated::Static(color),
                color_outer: Animated::Static([
                    (color[0] as f32 * 0.65) as u8,
                    (color[1] as f32 * 0.65) as u8,
                    (color[2] as f32 * 0.72) as u8,
                    color[3],
                ]),
                stops: Vec::new(),
            },
            VectorFill::MatrixRadialGradient {
                matrix,
                focal_point,
                ..
            } => VectorFill::MatrixRadialGradient {
                matrix: *matrix,
                focal_point: *focal_point,
                color_inner: Animated::Static(color),
                color_outer: Animated::Static([
                    (color[0] as f32 * 0.65) as u8,
                    (color[1] as f32 * 0.65) as u8,
                    (color[2] as f32 * 0.72) as u8,
                    color[3],
                ]),
                stops: Vec::new(),
            },
            VectorFill::Bitmap { .. } => self.clone(),
        }
    }
}

/// Animated vector stroke with native Trim Paths & Variable-Width Brush Tapering!
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VectorStroke {
    pub color: Animated<[u8; 4]>,
    #[serde(default = "default_stroke_width")]
    pub width: Animated<f32>,
    #[serde(default = "default_trim_start")]
    pub trim_start: Animated<f32>,
    #[serde(default = "default_trim_end")]
    pub trim_end: Animated<f32>,
    #[serde(default = "default_trim_offset")]
    pub trim_offset: Animated<f32>,
    /// Start brush taper ratio in [0.0, 1.0] (e.g. 0.4 tapers the first 40% to a sharp point).
    #[serde(default)]
    pub taper_start: f32,
    /// End brush taper ratio in [0.0, 1.0] (e.g. 0.4 tapers the last 40% to a sharp point).
    #[serde(default)]
    pub taper_end: f32,
}

fn default_stroke_width() -> Animated<f32> {
    Animated::Static(3.0)
}
fn default_trim_start() -> Animated<f32> {
    Animated::Static(0.0)
}
fn default_trim_end() -> Animated<f32> {
    Animated::Static(1.0)
}
fn default_trim_offset() -> Animated<f32> {
    Animated::Static(0.0)
}

/// Control-point level vector deformers.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum VectorDeform {
    Wave {
        amplitude: f32,
        frequency: f32,
        speed: f32,
        #[serde(default)]
        vertical: bool,
    },
    Bend {
        angle_deg: Animated<f32>,
        #[serde(default)]
        pivot: [f32; 2],
        #[serde(default = "default_bend_span")]
        span: f32,
    },
    SquashStretch {
        amount: Animated<f32>,
        #[serde(default)]
        pivot: [f32; 2],
    },
    /// 2D Free-Form Puppet Pin / Cage Warp deformer (Gaussian RBF influence per pin for 2.5D head turns & organic motion!).
    PuppetPins {
        pins: Vec<PuppetPin>,
    },
    WindFlow {
        strength: f32,
        speed: f32,
        #[serde(default)]
        anchor_y: f32,
        #[serde(default = "default_wind_span")]
        span: f32,
    },
}

/// A single 2D control pin for `VectorDeform::PuppetPins` free-form cage deformation.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PuppetPin {
    /// Rest position `[x, y]` in local shape coordinates.
    pub rest: [f32; 2],
    /// Animated displacement `[dx, dy]` applied around `rest`.
    pub offset: Animated<[f32; 2]>,
    /// Gaussian influence falloff radius in pixels (default 120.0).
    #[serde(default = "default_pin_radius")]
    pub radius: f32,
}

fn default_pin_radius() -> f32 {
    120.0
}

fn default_bend_span() -> f32 {
    200.0
}
fn default_wind_span() -> f32 {
    240.0
}

/// Native live vector shape layer (SVG `d` + Shape Morphing + Animated Gradients + Tapered Trim Paths + Control-Point Deformers).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VectorShape {
    /// Shorthand single static SVG `d` path string (optional alternative to `path_keyframes`).
    #[serde(default)]
    pub d: Option<String>,
    #[serde(default)]
    pub path_keyframes: Vec<VectorPathKeyframe>,
    #[serde(default)]
    pub loop_mode: LoopMode,
    #[serde(default)]
    pub fill: Option<VectorFill>,
    #[serde(default)]
    pub stroke: Option<VectorStroke>,
    #[serde(default)]
    pub deforms: Vec<VectorDeform>,
}

/// Motion path driver: moves a layer smoothly along a Bézier curve and optionally aligns rotation to tangent!
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FollowPath {
    #[serde(default)]
    pub d: Option<String>,
    #[serde(default)]
    pub path: Option<BezierPath>,
    pub progress: Animated<f32>,
    #[serde(default)]
    pub orient_to_path: bool,
}

impl FollowPath {
    pub fn evaluate(&self, local_time: f32) -> Option<([f32; 2], f32)> {
        let bp = if let Some(d) = &self.d {
            BezierPath::from_svg_d(d).ok()?
        } else {
            self.path.clone()?
        };
        let pts = bp.flatten(16);
        if pts.len() < 2 {
            return None;
        }
        let mut cum = Vec::with_capacity(pts.len());
        cum.push(0.0_f32);
        let mut total = 0.0_f32;
        for pair in pts.windows(2) {
            total += (pair[1][0] - pair[0][0]).hypot(pair[1][1] - pair[0][1]);
            cum.push(total);
        }
        if total <= 1e-4 {
            return Some((pts[0], 0.0));
        }
        let prog = self.progress.sample(local_time).unwrap_or(0.0).clamp(0.0, 1.0);
        let target = prog * total;
        for i in 0..(cum.len() - 1) {
            if target <= cum[i + 1] || i + 2 == cum.len() {
                let seg_len = (cum[i + 1] - cum[i]).max(1e-5);
                let f = ((target - cum[i]) / seg_len).clamp(0.0, 1.0);
                let p = [
                    pts[i][0] + (pts[i + 1][0] - pts[i][0]) * f,
                    pts[i][1] + (pts[i + 1][1] - pts[i][1]) * f,
                ];
                let ang = (pts[i + 1][1] - pts[i][1])
                    .atan2(pts[i + 1][0] - pts[i][0])
                    .to_degrees();
                return Some((p, ang));
            }
        }
        Some((*pts.last().unwrap(), 0.0))
    }
}

/// Playback mode for Flash MovieClip / Graphic Symbol instances.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum SymbolPlayMode {
    /// Loop the symbol's internal timeline continuously (Flash MovieClip / Graphic Loop).
    #[default]
    Loop,
    /// Play the symbol's internal timeline once and hold the final frame (Flash Play Once).
    PlayOnce,
    /// Display a specific frame time (static or keyframed) from the symbol (Flash Graphic Frame Picker!).
    SingleFrame,
}

/// Per-layer Adobe Flash style vector filters (DropShadow, Glow, Blur).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LayerFilter {
    DropShadow {
        #[serde(default = "default_shadow_offset")]
        offset: [f32; 2],
        #[serde(default = "default_filter_blur")]
        blur: f32,
        #[serde(default = "default_shadow_color")]
        color: Animated<[u8; 4]>,
    },
    Glow {
        #[serde(default = "default_filter_blur")]
        blur: f32,
        #[serde(default = "default_glow_color")]
        color: Animated<[u8; 4]>,
        #[serde(default = "default_glow_strength")]
        strength: f32,
    },
    Blur {
        #[serde(default = "default_filter_blur")]
        radius: f32,
    },
}

fn default_shadow_offset() -> [f32; 2] {
    [6.0, 8.0]
}
fn default_filter_blur() -> f32 {
    8.0
}
fn default_shadow_color() -> Animated<[u8; 4]> {
    Animated::Static([10, 14, 28, 120])
}
fn default_glow_color() -> Animated<[u8; 4]> {
    Animated::Static([255, 240, 160, 160])
}
fn default_glow_strength() -> f32 {
    1.0
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EvaluatedLayerFilter {
    DropShadow {
        offset: [f32; 2],
        blur: f32,
        color: [u8; 4],
    },
    Glow {
        blur: f32,
        color: [u8; 4],
        strength: f32,
    },
    Blur {
        radius: f32,
    },
}

impl LayerFilter {
    pub fn evaluate(&self, t: f32) -> EvaluatedLayerFilter {
        match self {
            LayerFilter::DropShadow { offset, blur, color } => EvaluatedLayerFilter::DropShadow {
                offset: *offset,
                blur: blur.max(0.0),
                color: color.sample(t).unwrap_or([10, 14, 28, 120]),
            },
            LayerFilter::Glow { blur, color, strength } => EvaluatedLayerFilter::Glow {
                blur: blur.max(0.0),
                color: color.sample(t).unwrap_or([255, 240, 160, 160]),
                strength: strength.clamp(0.1, 3.0),
            },
            LayerFilter::Blur { radius } => EvaluatedLayerFilter::Blur {
                radius: radius.max(0.0),
            },
        }
    }
}

/// Evaluated hardware/software clipping mask (path + world-space transform of the mask).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EvaluatedClipMask {
    pub path: BezierPath,
    pub transform: crate::EvaluatedTransform,
}

/// Reusable vector prefab/symbol part (e.g. "hat", "body", "beard" inside a "dwarf" symbol).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SymbolPart {
    pub id: String,
    #[serde(default)]
    pub offset: [f32; 2],
    pub shape: VectorShape,
}

/// Compact static vector glyph run (replaces hundreds of per-letter Layer objects with 1 flat array).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GlyphRun {
    pub font: u16,
    pub color: [u8; 4],
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    /// Flat interleaved `[glyph_idx, advance_px_x10, ...]` pairs.
    pub g: Vec<i32>,
}

/// Project-level reusable Adobe Flash MovieClip / Graphic Symbol definition!
/// Supports both shorthand `parts` AND full nested `layers` with their own independent `duration` timeline!
#[derive(Debug, Clone)]
pub struct VectorSymbol {
    pub id: String,
    /// Independent timeline duration in seconds (for Flash MovieClip looping / Graphic frame picking).
    pub duration: f32,
    pub parts: Vec<SymbolPart>,
    /// Full Flash MovieClip internal layers (keyframes, hierarchy, masks, filters, nested symbols!).
    pub layers: Vec<crate::Layer>,
    /// Compact static vector text glyph runs referencing `Project.glyph_fonts`.
    pub glyph_runs: Vec<GlyphRun>,
    /// Default active slot variants (e.g. `expression -> "neutral"`, `prop -> "none"`).
    pub default_slots: HashMap<String, String>,
}

#[derive(Serialize, Deserialize)]
struct VectorSymbolWire {
    id: String,
    #[serde(default)]
    duration: f32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    parts: Vec<SymbolPart>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    layers: Vec<crate::Layer>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    glyph_runs: Vec<GlyphRun>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    default_slots: HashMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    auto_lip_sync: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lip_sync_speaker: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rig3d: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    vrm: Option<serde_json::Value>,
}

impl<'de> Deserialize<'de> for VectorSymbol {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut w = VectorSymbolWire::deserialize(deserializer)?;
        if let Some(auto) = w.auto_lip_sync {
            w.default_slots
                .insert("__auto_lip_sync".to_string(), if auto { "true" } else { "false" }.to_string());
        }
        if let Some(spk) = w.lip_sync_speaker {
            if !spk.is_empty() {
                w.default_slots.insert("__lip_sync_speaker".to_string(), spk);
            }
        }
        if let Some(r3) = w.rig3d {
            if let Ok(raw) = serde_json::to_string(&r3) {
                w.default_slots.insert("__rig3d".to_string(), raw);
            }
        }
        if let Some(vrm_val) = w.vrm {
            if let Ok(raw) = serde_json::to_string(&vrm_val) {
                w.default_slots.insert("__vrm".to_string(), raw);
            }
        }
        Ok(Self {
            id: w.id,
            duration: w.duration,
            parts: w.parts,
            layers: w.layers,
            glyph_runs: w.glyph_runs,
            default_slots: w.default_slots,
        })
    }
}

impl Serialize for VectorSymbol {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut clean_slots = self.default_slots.clone();
        let auto_lip_sync = clean_slots
            .remove("__auto_lip_sync")
            .map(|v| v == "true");
        let lip_sync_speaker = clean_slots.remove("__lip_sync_speaker");
        let rig3d = clean_slots
            .remove("__rig3d")
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok());
        let vrm = clean_slots
            .remove("__vrm")
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok());
        let wire = VectorSymbolWire {
            id: self.id.clone(),
            duration: self.duration,
            parts: self.parts.clone(),
            layers: self.layers.clone(),
            glyph_runs: self.glyph_runs.clone(),
            default_slots: clean_slots,
            auto_lip_sync,
            lip_sync_speaker,
            rig3d,
            vrm,
        };
        wire.serialize(serializer)
    }
}

impl VectorSymbol {
    pub fn auto_lip_sync(&self) -> Option<bool> {
        self.default_slots.get("__auto_lip_sync").map(|v| v == "true")
    }
    pub fn lip_sync_speaker(&self) -> Option<&str> {
        self.default_slots.get("__lip_sync_speaker").map(|s| s.as_str())
    }
    pub fn rig3d_value(&self) -> Option<serde_json::Value> {
        self.default_slots
            .get("__rig3d")
            .and_then(|raw| serde_json::from_str(raw).ok())
    }
}

/// Instantiates a reusable `VectorSymbol` (MovieClip / Graphic) on a layer!
#[derive(Debug, Clone, PartialEq)]
pub struct SymbolInstance {
    pub symbol: String,
    pub color_overrides: HashMap<String, [u8; 4]>,
    pub play_mode: SymbolPlayMode,
    pub time_offset: f32,
    pub speed: f32,
    pub frame_time: Option<Animated<f32>>,
    /// Per-instance active slot overrides (static string or `{ keyframes: [[t, "variant"], ...] }`).
    pub slots: HashMap<String, serde_json::Value>,
}

#[derive(Serialize, Deserialize)]
struct SymbolInstanceWire {
    symbol: String,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    color_overrides: HashMap<String, [u8; 4]>,
    #[serde(default)]
    play_mode: SymbolPlayMode,
    #[serde(default)]
    time_offset: f32,
    #[serde(default = "default_symbol_speed")]
    speed: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    frame_time: Option<Animated<f32>>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    slots: HashMap<String, serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    auto_lip_sync: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lip_sync_speaker: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    expression: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rig3d_track: Option<serde_json::Value>,
}

impl<'de> Deserialize<'de> for SymbolInstance {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut w = SymbolInstanceWire::deserialize(deserializer)?;
        if let Some(auto) = w.auto_lip_sync {
            w.slots.insert("__auto_lip_sync".to_string(), serde_json::Value::Bool(auto));
        }
        if let Some(spk) = w.lip_sync_speaker {
            if !spk.is_empty() {
                w.slots.insert("__lip_sync_speaker".to_string(), serde_json::Value::String(spk));
            }
        }
        if let Some(expr) = w.expression {
            w.slots.insert("__expression".to_string(), expr);
        }
        if let Some(rtrack) = w.rig3d_track {
            w.slots.insert("__rig3d_track".to_string(), rtrack);
        }
        Ok(Self {
            symbol: w.symbol,
            color_overrides: w.color_overrides,
            play_mode: w.play_mode,
            time_offset: w.time_offset,
            speed: w.speed,
            frame_time: w.frame_time,
            slots: w.slots,
        })
    }
}

impl Serialize for SymbolInstance {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut clean_slots = self.slots.clone();
        let auto_lip_sync = clean_slots.remove("__auto_lip_sync").and_then(|v| v.as_bool());
        let lip_sync_speaker = clean_slots
            .remove("__lip_sync_speaker")
            .and_then(|v| v.as_str().map(|s| s.to_string()));
        let expression = clean_slots.remove("__expression");
        let rig3d_track = clean_slots.remove("__rig3d_track");
        let wire = SymbolInstanceWire {
            symbol: self.symbol.clone(),
            color_overrides: self.color_overrides.clone(),
            play_mode: self.play_mode,
            time_offset: self.time_offset,
            speed: self.speed,
            frame_time: self.frame_time.clone(),
            slots: clean_slots,
            auto_lip_sync,
            lip_sync_speaker,
            expression,
            rig3d_track,
        };
        wire.serialize(serializer)
    }
}

impl SymbolInstance {
    pub fn auto_lip_sync(&self) -> Option<bool> {
        self.slots.get("__auto_lip_sync").and_then(|v| v.as_bool())
    }
    pub fn lip_sync_speaker(&self) -> Option<&str> {
        self.slots.get("__lip_sync_speaker").and_then(|v| v.as_str())
    }
    pub fn expression_at(&self, local_time: f32) -> Option<String> {
        self.slots
            .get("__expression")
            .and_then(|v| resolve_slot_value(v, local_time))
    }
    pub fn rig3d_track(&self) -> Option<&serde_json::Value> {
        self.slots.get("__rig3d_track")
    }
}

/// Resolves a static or keyframed slot variant value at `local_time`.
pub fn resolve_slot_value(v: &serde_json::Value, local_time: f32) -> Option<String> {
    if let Some(s) = v.as_str() {
        return Some(s.to_string());
    }
    if let Some(kfs) = v.get("keyframes").and_then(|k| k.as_array()) {
        let mut active: Option<String> = None;
        for kf in kfs {
            if let Some(arr) = kf.as_array() {
                if arr.len() >= 2 {
                    let kt = arr[0].as_f64().unwrap_or(0.0) as f32;
                    if let Some(val) = arr[1].as_str() {
                        if active.is_none() || local_time >= kt {
                            active = Some(val.to_string());
                        }
                    }
                }
            }
        }
        return active;
    }
    None
}

fn default_symbol_speed() -> f32 {
    1.0
}

impl SymbolInstance {
    pub fn resolve_internal_time(&self, parent_time: f32, symbol_duration: f32) -> f32 {
        match self.play_mode {
            SymbolPlayMode::SingleFrame => {
                let t = self
                    .frame_time
                    .as_ref()
                    .and_then(|ft| ft.sample(parent_time))
                    .unwrap_or(self.time_offset);
                if symbol_duration > 0.0 {
                    t.clamp(0.0, symbol_duration)
                } else {
                    t.max(0.0)
                }
            }
            SymbolPlayMode::Loop => {
                let raw = parent_time * self.speed + self.time_offset;
                if symbol_duration > 0.0 {
                    raw.rem_euclid(symbol_duration)
                } else {
                    raw.max(0.0)
                }
            }
            SymbolPlayMode::PlayOnce => {
                let raw = parent_time * self.speed + self.time_offset;
                if symbol_duration > 0.0 {
                    raw.clamp(0.0, symbol_duration)
                } else {
                    raw.max(0.0)
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct EvaluatedStroke {
    pub color: [u8; 4],
    pub width: f32,
    pub trim_start: f32,
    pub trim_end: f32,
    pub trim_offset: f32,
    pub taper_start: f32,
    pub taper_end: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EvaluatedVectorShape {
    pub path: BezierPath,
    pub fill: Option<EvaluatedVectorFill>,
    pub stroke: Option<EvaluatedStroke>,
}

/// Evaluates a `VectorShape` at `local_time`: SVG `d` / Shape Morphing + LoopMode + Control-Point Deformers + Animated Colors + Tapered Trim Paths.
pub fn evaluate_vector_shape(shape: &VectorShape, local_time: f32) -> Option<EvaluatedVectorShape> {
    let mut path = if !shape.path_keyframes.is_empty() {
        sample_path_keyframes(&shape.path_keyframes, local_time, shape.loop_mode)?
    } else if let Some(d) = &shape.d {
        BezierPath::from_svg_d(d).ok()?
    } else {
        return None;
    };

    for deform in &shape.deforms {
        apply_deform_to_path(&mut path, deform, local_time);
    }

    let fill = shape.fill.as_ref().map(|f| f.evaluate(local_time));
    let stroke = shape.stroke.as_ref().map(|st| EvaluatedStroke {
        color: st.color.sample(local_time).unwrap_or([255, 255, 255, 255]),
        width: st.width.sample(local_time).unwrap_or(3.0).max(0.1),
        trim_start: st.trim_start.sample(local_time).unwrap_or(0.0).clamp(0.0, 1.0),
        trim_end: st.trim_end.sample(local_time).unwrap_or(1.0).clamp(0.0, 1.0),
        trim_offset: st.trim_offset.sample(local_time).unwrap_or(0.0),
        taper_start: st.taper_start.clamp(0.0, 1.0),
        taper_end: st.taper_end.clamp(0.0, 1.0),
    });

    Some(EvaluatedVectorShape { path, fill, stroke })
}

fn sample_path_keyframes(
    kfs: &[VectorPathKeyframe],
    time: f32,
    loop_mode: LoopMode,
) -> Option<BezierPath> {
    if kfs.is_empty() {
        return None;
    }
    if kfs.len() == 1 {
        return kfs[0].resolve_path();
    }
    let t0 = kfs.first()?.time;
    let t1 = kfs.last()?.time;
    let span = (t1 - t0).max(f32::EPSILON);
    let eff_t = match loop_mode {
        LoopMode::None => time,
        LoopMode::Cycle => {
            if time <= t0 {
                t0
            } else {
                t0 + (time - t0).rem_euclid(span)
            }
        }
        LoopMode::PingPong => {
            if time <= t0 {
                t0
            } else {
                let cycle = (time - t0).rem_euclid(span * 2.0);
                if cycle <= span {
                    t0 + cycle
                } else {
                    t1 - (cycle - span)
                }
            }
        }
    };

    if eff_t <= kfs[0].time {
        return kfs[0].resolve_path();
    }
    for pair in kfs.windows(2) {
        let k0 = &pair[0];
        let k1 = &pair[1];
        if eff_t <= k1.time {
            let s = k1.time - k0.time;
            let raw = if s <= f32::EPSILON {
                1.0
            } else {
                ((eff_t - k0.time) / s).clamp(0.0, 1.0)
            };
            let alpha = k1.easing.apply(raw);
            let p0 = k0.resolve_path()?;
            let p1 = k1.resolve_path()?;
            return Some(morph_bezier_paths(&p0, &p1, alpha));
        }
    }
    kfs.last()?.resolve_path()
}

fn apply_deform_to_path(path: &mut BezierPath, deform: &VectorDeform, local_time: f32) {
    let deform_pt = |p: [f32; 2]| -> [f32; 2] {
        match deform {
            VectorDeform::Wave {
                amplitude,
                frequency,
                speed,
                vertical,
            } => {
                if *vertical {
                    let dy = (p[0] * frequency * 0.02 + local_time * speed * std::f32::consts::TAU).sin()
                        * amplitude;
                    [p[0], p[1] + dy]
                } else {
                    let dx = (p[1] * frequency * 0.02 + local_time * speed * std::f32::consts::TAU).sin()
                        * amplitude;
                    [p[0] + dx, p[1]]
                }
            }
            VectorDeform::Bend {
                angle_deg,
                pivot,
                span,
            } => {
                let deg = angle_deg.sample(local_time).unwrap_or(0.0);
                let dx = p[0] - pivot[0];
                let dy = p[1] - pivot[1];
                let factor = (dy.abs() / span.max(1.0)).clamp(0.0, 1.5);
                let rad = (deg * factor).to_radians();
                let (s, c) = rad.sin_cos();
                [pivot[0] + dx * c - dy * s, pivot[1] + dx * s + dy * c]
            }
            VectorDeform::SquashStretch { amount, pivot } => {
                let amt = amount.sample(local_time).unwrap_or(0.0).clamp(-0.5, 0.8);
                let sx = (1.0 + amt).max(0.35);
                let sy = (1.0 / sx).clamp(0.35, 2.2);
                [
                    pivot[0] + (p[0] - pivot[0]) * sx,
                    pivot[1] + (p[1] - pivot[1]) * sy,
                ]
            }
            VectorDeform::PuppetPins { pins } => {
                let mut dx_sum = 0.0f32;
                let mut dy_sum = 0.0f32;
                for pin in pins {
                    let off = pin.offset.sample(local_time).unwrap_or([0.0, 0.0]);
                    let r = pin.radius.max(1.0);
                    let ddx = p[0] - pin.rest[0];
                    let ddy = p[1] - pin.rest[1];
                    let w = (-(ddx * ddx + ddy * ddy) / (2.0 * r * r)).exp();
                    dx_sum += off[0] * w;
                    dy_sum += off[1] * w;
                }
                [p[0] + dx_sum, p[1] + dy_sum]
            }
            VectorDeform::WindFlow {
                strength,
                speed,
                anchor_y,
                span,
            } => {
                let dist = (p[1] - anchor_y).abs();
                let flex = (dist / span.max(1.0)).powf(1.4).min(2.0);
                let wave = (local_time * speed * std::f32::consts::TAU + p[1] * 0.015).sin()
                    + 0.35 * (local_time * speed * 2.13 * std::f32::consts::TAU + p[0] * 0.01).cos();
                [p[0] + wave * strength * flex, p[1]]
            }
        }
    };

    path.start = deform_pt(path.start);
    for seg in &mut path.segments {
        seg.ctrl1 = deform_pt(seg.ctrl1);
        seg.ctrl2 = deform_pt(seg.ctrl2);
        seg.to = deform_pt(seg.to);
    }
    for sub in &mut path.subpaths {
        apply_deform_to_path(sub, deform, local_time);
    }
}

/// Trims a flattened polyline by normalized arc-length `[trim_start, trim_end]` with cyclic `trim_offset`.
pub fn trim_polyline(
    pts: &[[f32; 2]],
    trim_start: f32,
    trim_end: f32,
    trim_offset: f32,
) -> Vec<Vec<[f32; 2]>> {
    if pts.len() < 2 {
        return Vec::new();
    }
    let mut cum = Vec::with_capacity(pts.len());
    cum.push(0.0_f32);
    let mut total = 0.0_f32;
    for pair in pts.windows(2) {
        total += (pair[1][0] - pair[0][0]).hypot(pair[1][1] - pair[0][1]);
        cum.push(total);
    }
    if total <= 1e-4 {
        return Vec::new();
    }

    let s0 = trim_start.min(trim_end).clamp(0.0, 1.0);
    let s1 = trim_start.max(trim_end).clamp(0.0, 1.0);
    if (s1 - s0) <= 1e-4 {
        return Vec::new();
    }

    let off = trim_offset.rem_euclid(1.0);
    let a = s0 + off;
    let b = s1 + off;
    let ranges: Vec<(f32, f32)> = if b <= 1.0 {
        vec![(a, b)]
    } else if a >= 1.0 {
        vec![(a - 1.0, b - 1.0)]
    } else {
        vec![(a, 1.0), (0.0, b - 1.0)]
    };

    let sample_at = |target_len: f32| -> [f32; 2] {
        let d = target_len.clamp(0.0, total);
        for i in 0..(cum.len() - 1) {
            if d <= cum[i + 1] || i + 2 == cum.len() {
                let seg_len = (cum[i + 1] - cum[i]).max(1e-5);
                let f = ((d - cum[i]) / seg_len).clamp(0.0, 1.0);
                return [
                    pts[i][0] + (pts[i + 1][0] - pts[i][0]) * f,
                    pts[i][1] + (pts[i + 1][1] - pts[i][1]) * f,
                ];
            }
        }
        *pts.last().unwrap()
    };

    let mut pieces = Vec::new();
    for (r0, r1) in ranges {
        if (r1 - r0) <= 1e-4 {
            continue;
        }
        let d0 = r0 * total;
        let d1 = r1 * total;
        let mut sub = Vec::new();
        sub.push(sample_at(d0));
        for (i, &c) in cum.iter().enumerate() {
            if c > d0 && c < d1 {
                sub.push(pts[i]);
            }
        }
        sub.push(sample_at(d1));
        if sub.len() >= 2 {
            pieces.push(sub);
        }
    }
    pieces
}

/// Builds a variable-width tapered brush polygon outline from a polyline (`taper_start`, `taper_end` in `[0, 1]`).
/// Returns a closed outline polygon suitable for both GPU triangle strips and CPU PathBuilder fill.
pub fn build_tapered_stroke_outline(
    pts: &[[f32; 2]],
    width: f32,
    taper_start: f32,
    taper_end: f32,
) -> Vec<[f32; 2]> {
    if pts.len() < 2 {
        return Vec::new();
    }
    let n = pts.len();
    let mut left = Vec::with_capacity(n);
    let mut right = Vec::with_capacity(n);
    for i in 0..n {
        let u = i as f32 / (n - 1) as f32;
        let start_f = if taper_start > 1e-4 && u < taper_start {
            (u / taper_start).sqrt()
        } else {
            1.0
        };
        let end_f = if taper_end > 1e-4 && (1.0 - u) < taper_end {
            ((1.0 - u) / taper_end).sqrt()
        } else {
            1.0
        };
        let half_w = width * 0.5 * start_f.min(end_f);
        let prev = pts[i.saturating_sub(1)];
        let next = pts[(i + 1).min(n - 1)];
        let tx = next[0] - prev[0];
        let ty = next[1] - prev[1];
        let len = tx.hypot(ty).max(1e-4);
        let nx = -ty / len;
        let ny = tx / len;
        left.push([pts[i][0] + nx * half_w, pts[i][1] + ny * half_w]);
        right.push([pts[i][0] - nx * half_w, pts[i][1] - ny * half_w]);
    }
    right.reverse();
    left.extend(right);
    left
}

/// Evaluates vertex color for an `EvaluatedVectorFill` at local point `[x, y]`.
pub fn sample_vector_fill_color(fill: &EvaluatedVectorFill, pos: [f32; 2]) -> [f32; 4] {
    match fill {
        EvaluatedVectorFill::Solid { color } => [
            color[0] as f32 / 255.0,
            color[1] as f32 / 255.0,
            color[2] as f32 / 255.0,
            color[3] as f32 / 255.0,
        ],
        EvaluatedVectorFill::LinearGradient {
            start,
            end,
            color_start,
            color_end,
            stops,
        } => {
            let dx = end[0] - start[0];
            let dy = end[1] - start[1];
            let len2 = (dx * dx + dy * dy).max(1e-4);
            let t = (((pos[0] - start[0]) * dx + (pos[1] - start[1]) * dy) / len2).clamp(0.0, 1.0);
            let c = EvaluatedVectorFill::sample_stops(stops, *color_start, *color_end, t);
            [
                c[0] as f32 / 255.0,
                c[1] as f32 / 255.0,
                c[2] as f32 / 255.0,
                c[3] as f32 / 255.0,
            ]
        }
        EvaluatedVectorFill::RadialGradient {
            center,
            radius,
            color_inner,
            color_outer,
            stops,
        } => {
            let dist = (pos[0] - center[0]).hypot(pos[1] - center[1]);
            let t = (dist / radius.max(1e-3)).clamp(0.0, 1.0);
            let c = EvaluatedVectorFill::sample_stops(stops, *color_inner, *color_outer, t);
            [
                c[0] as f32 / 255.0,
                c[1] as f32 / 255.0,
                c[2] as f32 / 255.0,
                c[3] as f32 / 255.0,
            ]
        }
        EvaluatedVectorFill::MatrixRadialGradient {
            matrix,
            color_inner,
            color_outer,
            stops,
            ..
        } => {
            let [a, b, c, d, tx, ty] = *matrix;
            let det = a * d - b * c;
            let t = if det.abs() > 1e-6 {
                let dx = pos[0] - tx;
                let dy = pos[1] - ty;
                let ux = (d * dx - c * dy) / det / 819.2;
                let uy = (-b * dx + a * dy) / det / 819.2;
                ux.hypot(uy).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let col = EvaluatedVectorFill::sample_stops(stops, *color_inner, *color_outer, t);
            [
                col[0] as f32 / 255.0,
                col[1] as f32 / 255.0,
                col[2] as f32 / 255.0,
                col[3] as f32 / 255.0,
            ]
        }
        EvaluatedVectorFill::Bitmap { .. } => [1.0, 1.0, 1.0, 1.0],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_d_parser_shape_morph_tapered_stroke_and_follow_path_work() {
        let p = BezierPath::from_svg_d("M 0 -50 C 30 -50 50 -20 50 0 Q 50 40 0 50 L -50 0 Z")
            .expect("parse svg d");
        assert!(p.closed);
        assert_eq!(p.segments.len(), 4);

        let shape = VectorShape {
            d: None,
            path_keyframes: vec![
                VectorPathKeyframe {
                    time: 0.0,
                    d: Some("M -20 0 Q 0 -30 20 0 Z".to_string()),
                    path: None,
                    easing: Easing::Linear,
                },
                VectorPathKeyframe {
                    time: 1.0,
                    d: Some("M -30 -10 C -10 -40 10 -40 30 -10 L 0 30 Z".to_string()),
                    path: None,
                    easing: Easing::EaseInOut,
                },
            ],
            loop_mode: LoopMode::PingPong,
            fill: Some(VectorFill::Solid {
                color: Animated::Static([56, 189, 248, 255]),
            }),
            stroke: Some(VectorStroke {
                color: Animated::Static([255, 255, 255, 255]),
                width: Animated::Static(6.0),
                trim_start: Animated::Static(0.0),
                trim_end: Animated::Static(0.8),
                trim_offset: Animated::Static(0.2),
                taper_start: 0.35,
                taper_end: 0.35,
            }),
            deforms: vec![VectorDeform::Wave {
                amplitude: 6.0,
                frequency: 2.0,
                speed: 1.0,
                vertical: false,
            }],
        };

        let eval = evaluate_vector_shape(&shape, 1.5).expect("ping-pong morph");
        let poly = eval.path.flatten(10);
        let outline = build_tapered_stroke_outline(&poly, 6.0, 0.35, 0.35);
        assert_eq!(outline.len(), poly.len() * 2);

        let fp = FollowPath {
            d: Some("M 0 0 Q 100 -80 200 0".to_string()),
            path: None,
            progress: Animated::Static(0.5),
            orient_to_path: true,
        };
        let (pos, _) = fp.evaluate(0.5).expect("follow path");
        assert!((pos[0] - 100.0).abs() < 4.0);
        assert!(pos[1] < -20.0);

        // Compound path with hole (EvenOdd)
        let donut = BezierPath::from_svg_d("M -50 -50 L 50 -50 L 50 50 L -50 50 Z M -20 -20 L 20 -20 L 20 20 L -20 20 Z")
            .expect("compound path");
        assert_eq!(donut.subpaths.len(), 1);
        assert_eq!(donut.fill_rule, FillRule::EvenOdd);

        // Multi-stop gradient sampling
        let stops = vec![
            EvaluatedGradientStop { offset: 0.0, color: [255, 0, 0, 255] },
            EvaluatedGradientStop { offset: 0.5, color: [0, 255, 0, 255] },
            EvaluatedGradientStop { offset: 1.0, color: [0, 0, 255, 255] },
        ];
        let mid = EvaluatedVectorFill::sample_stops(&stops, [0; 4], [0; 4], 0.5);
        assert_eq!(mid, [0, 255, 0, 255]);

        // Flash MovieClip / Graphic Symbol playback modes
        let inst_loop = SymbolInstance {
            symbol: "walk".to_string(),
            color_overrides: HashMap::new(),
            play_mode: SymbolPlayMode::Loop,
            time_offset: 0.25,
            speed: 2.0,
            frame_time: None,
            slots: HashMap::new(),
        };
        assert!((inst_loop.resolve_internal_time(1.0, 1.0) - 0.25).abs() < 1e-4);

        let inst_single = SymbolInstance {
            symbol: "mouth".to_string(),
            color_overrides: HashMap::new(),
            play_mode: SymbolPlayMode::SingleFrame,
            time_offset: 0.0,
            speed: 1.0,
            frame_time: Some(Animated::Static(0.6)),
            slots: HashMap::new(),
        };
        assert!((inst_single.resolve_internal_time(3.5, 1.0) - 0.6).abs() < 1e-4);
    }

    #[test]
    fn anti_twist_morph_and_shape_hints_align_closed_contours() {
        // Two identical squares where square B starts 2 vertices shifted around the loop!
        let sq_a = BezierPath::from_svg_d("M 0 0 L 100 0 L 100 100 L 0 100 Z").unwrap();
        let sq_b = BezierPath::from_svg_d("M 100 100 L 0 100 L 0 0 L 100 0 Z").unwrap();
        // Without anti-twist, midpoint t=0.5 would collapse to center (50, 50); with anti-twist it stays the full square!
        let mid = morph_bezier_paths(&sq_a, &sq_b, 0.5);
        assert!(
            (mid.start[0] - 0.0).abs() < 1.0 && (mid.start[1] - 0.0).abs() < 1.0,
            "expected anti-twist alignment to keep start near (0,0), got {:?}",
            mid.start
        );
        // Explicit shape hint [0, 0] forces zero shift
        let hinted = morph_bezier_paths_with_hints(&sq_a, &sq_b, 0.5, &[[0, 0]]);
        assert!((hinted.start[0] - 50.0).abs() < 1.0);
    }

    #[test]
    fn puppet_pins_deform_bezier_anchors_smoothly() {
        let mut path = BezierPath::from_svg_d("M 0 0 L 100 0 L 100 100 L 0 100 Z").unwrap();
        let deform = VectorDeform::PuppetPins {
            pins: vec![PuppetPin {
                rest: [0.0, 0.0],
                offset: Animated::Static([30.0, -20.0]),
                radius: 40.0,
            }],
        };
        apply_deform_to_path(&mut path, &deform, 0.0);
        // Anchor directly on pin moves full [30, -20]; far anchor (100, 100) barely moves!
        assert!((path.start[0] - 30.0).abs() < 0.5);
        assert!((path.start[1] + 20.0).abs() < 0.5);
        let far = path.segments[1].to;
        assert!((far[0] - 100.0).abs() < 1.0);
    }

    #[test]
    fn boolean_union_merges_overlapping_contours_without_internal_seams() {
        let a = BezierPath::from_svg_d("M 0 0 L 60 0 L 60 40 L 0 40 Z").unwrap();
        let b = BezierPath::from_svg_d("M 40 10 L 100 10 L 100 30 L 40 30 Z").unwrap();
        let merged = boolean_union_bezier_paths(&[a, b], 4).expect("union path");
        assert!(merged.closed);
        assert!(merged.subpaths.is_empty(), "two overlapping rectangles should merge into 1 outer contour");
        let bbox = merged.bounding_box();
        assert!((bbox[0] - 0.0).abs() < 0.5 && (bbox[2] - 100.0).abs() < 0.5);
    }
}

/// Computes the exact 2D Boolean Union (`A ∪ B ∪ ...`) of multiple `BezierPath`s using `i_overlay`,
/// eliminating internal seam edges where connected limbs, fingers, or silhouettes overlap.
impl BezierPath {
    /// Computes the exact tight axis-aligned bounding box `[min_x, min_y, max_x, max_y]` via `kurbo::BezPath::bounding_box`.
    pub fn bounding_box(&self) -> [f32; 4] {
        let mut kp = KurboBezPath::new();
        let mut push_sub = |bp: &BezierPath| {
            if bp.segments.is_empty() {
                if bp.start[0].is_finite() && bp.start[1].is_finite() {
                    kp.move_to(KurboPoint::new(bp.start[0] as f64, bp.start[1] as f64));
                    kp.line_to(KurboPoint::new(bp.start[0] as f64, bp.start[1] as f64));
                }
                return;
            }
            kp.move_to(KurboPoint::new(bp.start[0] as f64, bp.start[1] as f64));
            for seg in &bp.segments {
                kp.curve_to(
                    KurboPoint::new(seg.ctrl1[0] as f64, seg.ctrl1[1] as f64),
                    KurboPoint::new(seg.ctrl2[0] as f64, seg.ctrl2[1] as f64),
                    KurboPoint::new(seg.to[0] as f64, seg.to[1] as f64),
                );
            }
            if bp.closed {
                kp.close_path();
            }
        };
        push_sub(self);
        for sp in &self.subpaths {
            push_sub(sp);
        }
        if kp.elements().is_empty() {
            return [0.0, 0.0, 0.0, 0.0];
        }
        let r = kp.bounding_box();
        if !r.x0.is_finite() || !r.y0.is_finite() || !r.x1.is_finite() || !r.y1.is_finite() {
            [0.0, 0.0, 0.0, 0.0]
        } else {
            [r.x0 as f32, r.y0 as f32, r.x1 as f32, r.y1 as f32]
        }
    }

    /// Resolves all self-intersections, pinch vertices, and overlapping holes into strictly simple
    /// polygons via `i_overlay` planar sweep so `lyon_tessellation` never drops a complex path.
    pub fn sanitize_self_intersections(&self, samples_per_seg: usize) -> Option<BezierPath> {
        let steps = samples_per_seg.clamp(2, 12);
        let mut subj_contours: Vec<Vec<[f32; 2]>> = Vec::new();
        let collect = |bp: &BezierPath, out: &mut Vec<Vec<[f32; 2]>>| {
            if bp.segments.is_empty() {
                return;
            }
            let mut pts = Vec::with_capacity(bp.segments.len() * steps + 1);
            let mut p0 = bp.start;
            for seg in &bp.segments {
                for s in 0..steps {
                    let t = (s as f32) / (steps as f32);
                    let mt = 1.0 - t;
                    let x = mt * mt * mt * p0[0]
                        + 3.0 * mt * mt * t * seg.ctrl1[0]
                        + 3.0 * mt * t * t * seg.ctrl2[0]
                        + t * t * t * seg.to[0];
                    let y = mt * mt * mt * p0[1]
                        + 3.0 * mt * mt * t * seg.ctrl1[1]
                        + 3.0 * mt * t * t * seg.ctrl2[1]
                        + t * t * t * seg.to[1];
                    pts.push([x, y]);
                }
                p0 = seg.to;
            }
            if pts.len() >= 3 {
                out.push(pts);
            }
        };
        collect(self, &mut subj_contours);
        for sp in &self.subpaths {
            collect(sp, &mut subj_contours);
        }
        if subj_contours.is_empty() {
            return None;
        }
        let fill_rule = match self.fill_rule {
            FillRule::EvenOdd => OverlayFillRule::EvenOdd,
            FillRule::NonZero => OverlayFillRule::NonZero,
        };
        let empty_clip: Vec<Vec<[f32; 2]>> = Vec::new();
        let shapes = subj_contours.overlay(&empty_clip, OverlayRule::Subject, fill_rule);
        let mut built: Vec<BezierPath> = Vec::new();
        for shape in shapes {
            for contour in shape {
                if contour.len() < 3 {
                    continue;
                }
                let start = contour[0];
                let mut segments = Vec::with_capacity(contour.len());
                for idx in 0..contour.len() {
                    let cur = contour[idx];
                    let nxt = contour[(idx + 1) % contour.len()];
                    segments.push(CubicSegment {
                        ctrl1: [cur[0] + (nxt[0] - cur[0]) / 3.0, cur[1] + (nxt[1] - cur[1]) / 3.0],
                        ctrl2: [cur[0] + (nxt[0] - cur[0]) * 2.0 / 3.0, cur[1] + (nxt[1] - cur[1]) * 2.0 / 3.0],
                        to: nxt,
                    });
                }
                built.push(BezierPath {
                    start,
                    segments,
                    closed: true,
                    subpaths: Vec::new(),
                    fill_rule: FillRule::EvenOdd,
                });
            }
        }
        let mut iter = built.into_iter();
        let mut primary = iter.next()?;
        primary.subpaths = iter.collect();
        Some(primary)
    }
}

pub fn boolean_union_bezier_paths(paths: &[BezierPath], samples_per_seg: usize) -> Option<BezierPath> {
    if paths.is_empty() {
        return None;
    }
    if paths.len() == 1 {
        return Some(paths[0].clone());
    }
    let steps = samples_per_seg.clamp(2, 16);
    let mut subj_contours: Vec<Vec<[f32; 2]>> = Vec::new();
    let collect_contour = |bp: &BezierPath, out: &mut Vec<Vec<[f32; 2]>>| {
        if bp.segments.is_empty() {
            return;
        }
        let mut pts = Vec::with_capacity(bp.segments.len() * steps + 1);
        let mut p0 = bp.start;
        for seg in &bp.segments {
            for s in 0..steps {
                let t = (s as f32) / (steps as f32);
                let mt = 1.0 - t;
                let x = mt * mt * mt * p0[0]
                    + 3.0 * mt * mt * t * seg.ctrl1[0]
                    + 3.0 * mt * t * t * seg.ctrl2[0]
                    + t * t * t * seg.to[0];
                let y = mt * mt * mt * p0[1]
                    + 3.0 * mt * mt * t * seg.ctrl1[1]
                    + 3.0 * mt * t * t * seg.ctrl2[1]
                    + t * t * t * seg.to[1];
                pts.push([x, y]);
            }
            p0 = seg.to;
        }
        if pts.len() >= 3 {
            out.push(pts);
        }
    };

    for p in paths {
        collect_contour(p, &mut subj_contours);
        for sp in &p.subpaths {
            collect_contour(sp, &mut subj_contours);
        }
    }
    if subj_contours.is_empty() {
        return None;
    }

    let empty_clip: Vec<Vec<[f32; 2]>> = Vec::new();
    let shapes = subj_contours.overlay(&empty_clip, OverlayRule::Union, OverlayFillRule::NonZero);
    let mut built_paths: Vec<BezierPath> = Vec::new();

    for shape in shapes {
        for contour in shape {
            if contour.len() < 3 {
                continue;
            }
            let start = contour[0];
            let mut segments = Vec::with_capacity(contour.len());
            for idx in 0..contour.len() {
                let cur = contour[idx];
                let nxt = contour[(idx + 1) % contour.len()];
                segments.push(CubicSegment {
                    ctrl1: [cur[0] + (nxt[0] - cur[0]) / 3.0, cur[1] + (nxt[1] - cur[1]) / 3.0],
                    ctrl2: [cur[0] + (nxt[0] - cur[0]) * 2.0 / 3.0, cur[1] + (nxt[1] - cur[1]) * 2.0 / 3.0],
                    to: nxt,
                });
            }
            built_paths.push(BezierPath {
                start,
                segments,
                closed: true,
                subpaths: Vec::new(),
                fill_rule: FillRule::EvenOdd,
            });
        }
    }

    let mut iter = built_paths.into_iter();
    let mut primary = iter.next()?;
    primary.subpaths = iter.collect();
    Some(primary)
}
