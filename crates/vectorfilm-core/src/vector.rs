use crate::{Animated, Easing};
use serde::{Deserialize, Serialize};

/// A single cubic Bézier curve segment from the previous anchor to `to`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct CubicSegment {
    pub ctrl1: [f32; 2],
    pub ctrl2: [f32; 2],
    pub to: [f32; 2],
}

/// Native cubic Bézier vector path (open or closed).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BezierPath {
    pub start: [f32; 2],
    pub segments: Vec<CubicSegment>,
    #[serde(default = "default_closed")]
    pub closed: bool,
}

fn default_closed() -> bool {
    true
}

impl BezierPath {
    /// Builds a smooth closed or open cubic Bézier path from control points using Catmull-Rom tangents.
    pub fn smooth_from_points(points: &[[f32; 2]], closed: bool, tension: f32) -> Self {
        if points.len() < 2 {
            return Self {
                start: points.first().copied().unwrap_or([0.0, 0.0]),
                segments: Vec::new(),
                closed,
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
        }
    }

    /// Splits a single cubic Bézier segment at `t` via de Casteljau's algorithm.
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
            CubicSegment {
                ctrl1: p01,
                ctrl2: p012,
                to: mid,
            },
            CubicSegment {
                ctrl1: p123,
                ctrl2: p23,
                to: seg.to,
            },
        )
    }

    /// Subdivides segments until the path has `target_segs` cubic segments so any two paths can morph smoothly.
    pub fn resample_to_segment_count(&self, target_segs: usize) -> Self {
        if self.segments.is_empty() || self.segments.len() >= target_segs {
            return self.clone();
        }
        let mut out = self.clone();
        while out.segments.len() < target_segs {
            // Split the longest chord segment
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

/// Morphs between two arbitrary cubic Bézier paths (automatically aligning segment counts!).
pub fn morph_bezier_paths(a: &BezierPath, b: &BezierPath, alpha: f32) -> BezierPath {
    let t = alpha.clamp(0.0, 1.0);
    let target = a.segments.len().max(b.segments.len());
    let pa = a.resample_to_segment_count(target);
    let pb = b.resample_to_segment_count(target);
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

    BezierPath {
        start,
        segments,
        closed: pa.closed || pb.closed,
    }
}

/// Keyframe for native Shape Morphing (Cubic Bézier path tweening).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VectorPathKeyframe {
    pub time: f32,
    pub path: BezierPath,
    #[serde(default)]
    pub easing: Easing,
}

/// Vector fill style (solid color, linear gradient, or radial gradient).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum VectorFill {
    Solid {
        color: [u8; 4],
    },
    LinearGradient {
        start: [f32; 2],
        end: [f32; 2],
        color_start: [u8; 4],
        color_end: [u8; 4],
    },
    RadialGradient {
        center: [f32; 2],
        radius: f32,
        color_inner: [u8; 4],
        color_outer: [u8; 4],
    },
}

/// Animated vector stroke with native Trim Paths (stroke drawing / flowing animation).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VectorStroke {
    pub color: [u8; 4],
    #[serde(default = "default_stroke_width")]
    pub width: Animated<f32>,
    #[serde(default = "default_trim_start")]
    pub trim_start: Animated<f32>,
    #[serde(default = "default_trim_end")]
    pub trim_end: Animated<f32>,
    #[serde(default = "default_trim_offset")]
    pub trim_offset: Animated<f32>,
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

/// Control-point level vector deformers (deform every Bézier control point organically without rigid cutout seams!).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum VectorDeform {
    /// Sinusoidal travelling wave along control points (ideal for ribbons, flames, water, foliage).
    Wave {
        amplitude: f32,
        frequency: f32,
        speed: f32,
        #[serde(default)]
        vertical: bool,
    },
    /// Smooth rubber-hose bend around a pivot point.
    Bend {
        angle_deg: Animated<f32>,
        #[serde(default)]
        pivot: [f32; 2],
        #[serde(default = "default_bend_span")]
        span: f32,
    },
    /// Volume-preserving elastic squash & stretch around a pivot.
    SquashStretch {
        amount: Animated<f32>,
        #[serde(default)]
        pivot: [f32; 2],
    },
    /// Organic wind sway pinned at `anchor_y` (free ends bend smoothly in the breeze).
    WindFlow {
        strength: f32,
        speed: f32,
        #[serde(default)]
        anchor_y: f32,
        #[serde(default = "default_wind_span")]
        span: f32,
    },
}

fn default_bend_span() -> f32 {
    200.0
}
fn default_wind_span() -> f32 {
    240.0
}

/// Native live vector shape layer (Shape Morphing + Gradient Fill + Trim Paths + Control-Point Deformers).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VectorShape {
    pub path_keyframes: Vec<VectorPathKeyframe>,
    #[serde(default)]
    pub fill: Option<VectorFill>,
    #[serde(default)]
    pub stroke: Option<VectorStroke>,
    #[serde(default)]
    pub deforms: Vec<VectorDeform>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct EvaluatedStroke {
    pub color: [u8; 4],
    pub width: f32,
    pub trim_start: f32,
    pub trim_end: f32,
    pub trim_offset: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EvaluatedVectorShape {
    pub path: BezierPath,
    pub fill: Option<VectorFill>,
    pub stroke: Option<EvaluatedStroke>,
}

/// Evaluates a `VectorShape` at `local_time`: Shape Morphing + Control-Point Deformers + Trim Paths.
pub fn evaluate_vector_shape(shape: &VectorShape, local_time: f32) -> Option<EvaluatedVectorShape> {
    if shape.path_keyframes.is_empty() {
        return None;
    }

    let mut path = sample_path_keyframes(&shape.path_keyframes, local_time);

    // Apply control-point deformers directly to every anchor & Bézier handle!
    for deform in &shape.deforms {
        apply_deform_to_path(&mut path, deform, local_time);
    }

    let stroke = shape.stroke.as_ref().map(|st| EvaluatedStroke {
        color: st.color,
        width: st.width.sample(local_time).unwrap_or(3.0).max(0.1),
        trim_start: st.trim_start.sample(local_time).unwrap_or(0.0).clamp(0.0, 1.0),
        trim_end: st.trim_end.sample(local_time).unwrap_or(1.0).clamp(0.0, 1.0),
        trim_offset: st.trim_offset.sample(local_time).unwrap_or(0.0),
    });

    Some(EvaluatedVectorShape {
        path,
        fill: shape.fill.clone(),
        stroke,
    })
}

fn sample_path_keyframes(kfs: &[VectorPathKeyframe], time: f32) -> BezierPath {
    if kfs.len() == 1 || time <= kfs[0].time {
        return kfs[0].path.clone();
    }
    for pair in kfs.windows(2) {
        let k0 = &pair[0];
        let k1 = &pair[1];
        if time <= k1.time {
            let span = k1.time - k0.time;
            let raw = if span <= f32::EPSILON {
                1.0
            } else {
                ((time - k0.time) / span).clamp(0.0, 1.0)
            };
            let alpha = k1.easing.apply(raw);
            return morph_bezier_paths(&k0.path, &k1.path, alpha);
        }
    }
    kfs.last().unwrap().path.clone()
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

/// Evaluates vertex color for a `VectorFill` at local point `[x, y]`.
pub fn sample_vector_fill_color(fill: &VectorFill, pos: [f32; 2]) -> [f32; 4] {
    match fill {
        VectorFill::Solid { color } => [
            color[0] as f32 / 255.0,
            color[1] as f32 / 255.0,
            color[2] as f32 / 255.0,
            color[3] as f32 / 255.0,
        ],
        VectorFill::LinearGradient {
            start,
            end,
            color_start,
            color_end,
        } => {
            let dx = end[0] - start[0];
            let dy = end[1] - start[1];
            let len2 = (dx * dx + dy * dy).max(1e-4);
            let t = (((pos[0] - start[0]) * dx + (pos[1] - start[1]) * dy) / len2).clamp(0.0, 1.0);
            [
                (color_start[0] as f32 + (color_end[0] as f32 - color_start[0] as f32) * t) / 255.0,
                (color_start[1] as f32 + (color_end[1] as f32 - color_start[1] as f32) * t) / 255.0,
                (color_start[2] as f32 + (color_end[2] as f32 - color_start[2] as f32) * t) / 255.0,
                (color_start[3] as f32 + (color_end[3] as f32 - color_start[3] as f32) * t) / 255.0,
            ]
        }
        VectorFill::RadialGradient {
            center,
            radius,
            color_inner,
            color_outer,
        } => {
            let dist = (pos[0] - center[0]).hypot(pos[1] - center[1]);
            let t = (dist / radius.max(1e-3)).clamp(0.0, 1.0);
            [
                (color_inner[0] as f32 + (color_outer[0] as f32 - color_inner[0] as f32) * t) / 255.0,
                (color_inner[1] as f32 + (color_outer[1] as f32 - color_inner[1] as f32) * t) / 255.0,
                (color_inner[2] as f32 + (color_outer[2] as f32 - color_inner[2] as f32) * t) / 255.0,
                (color_inner[3] as f32 + (color_outer[3] as f32 - color_inner[3] as f32) * t) / 255.0,
            ]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bezier_shape_morph_trim_paths_and_deformers_work() {
        let tri = BezierPath::smooth_from_points(&[[0.0, -50.0], [50.0, 40.0], [-50.0, 40.0]], true, 0.6);
        let quad = BezierPath::smooth_from_points(
            &[[-40.0, -40.0], [40.0, -40.0], [40.0, 40.0], [-40.0, 40.0]],
            true,
            0.5,
        );
        let shape = VectorShape {
            path_keyframes: vec![
                VectorPathKeyframe {
                    time: 0.0,
                    path: tri,
                    easing: Easing::Linear,
                },
                VectorPathKeyframe {
                    time: 2.0,
                    path: quad,
                    easing: Easing::EaseInOut,
                },
            ],
            fill: Some(VectorFill::Solid {
                color: [56, 189, 248, 255],
            }),
            stroke: Some(VectorStroke {
                color: [255, 255, 255, 255],
                width: Animated::Static(4.0),
                trim_start: Animated::Static(0.1),
                trim_end: Animated::Static(0.8),
                trim_offset: Animated::Static(0.3),
            }),
            deforms: vec![VectorDeform::Wave {
                amplitude: 8.0,
                frequency: 2.0,
                speed: 1.0,
                vertical: false,
            }],
        };

        let eval = evaluate_vector_shape(&shape, 1.0).expect("evaluated vector shape");
        assert_eq!(eval.path.segments.len(), 4);
        let poly = eval.path.flatten(10);
        let trimmed = trim_polyline(&poly, 0.1, 0.8, 0.3);
        assert!(!trimmed.is_empty());
    }
}
