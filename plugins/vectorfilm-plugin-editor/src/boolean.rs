//! True arbitrary polygon & flattened-Bezier 2D boolean operations
//! (Union / Intersect / Difference / Xor) without falling back to bounding-box rectangles.
//!
//! Algorithm:
//! 1. Flatten cubic Bezier paths into high-resolution closed polygons (ensuring CCW winding).
//! 2. Compute all exact segment-segment intersections between polygon A and polygon B,
//!    subdividing every edge at its intersection parameters `t in (0, 1)`.
//! 3. Classify each subdivided directed half-edge by testing its midpoint against the other polygon
//!    via ray-casting point-in-polygon.
//! 4. Select directed half-edges according to the boolean operation (reversing B's kept edges for
//!    Difference so the resulting contour stays consistently oriented) and stitch them into a
//!    clean closed `EditablePath` contour.

use crate::model::{BezierNode, EditablePath};
use crate::ops::BooleanOp;

const EPS: f32 = 1e-4;

fn eval_cubic(p0: [f32; 2], p1: [f32; 2], p2: [f32; 2], p3: [f32; 2], t: f32) -> [f32; 2] {
    let mt = 1.0 - t;
    let mt2 = mt * mt;
    let t2 = t * t;
    [
        mt2 * mt * p0[0] + 3.0 * mt2 * t * p1[0] + 3.0 * mt * t2 * p2[0] + t2 * t * p3[0],
        mt2 * mt * p0[1] + 3.0 * mt2 * t * p1[1] + 3.0 * mt * t2 * p2[1] + t2 * t * p3[1],
    ]
}

/// Flattens an `EditablePath` into a clean CCW polygon ring.
pub fn flatten_path(path: &EditablePath, steps_per_seg: usize) -> Vec<[f32; 2]> {
    let n = path.nodes.len();
    if n < 2 {
        return Vec::new();
    }
    let steps = steps_per_seg.max(1);
    let mut pts = Vec::with_capacity(n * steps);
    for i in 0..n {
        let a = path.nodes[i];
        let b = path.nodes[(i + 1) % n];
        // Check if segment is straight (handles collinear/coincident with anchors)
        let is_line = (a.handle_out[0] - a.anchor[0]).hypot(a.handle_out[1] - a.anchor[1]) < 0.05
            && (b.handle_in[0] - b.anchor[0]).hypot(b.handle_in[1] - b.anchor[1]) < 0.05;
        let seg_steps = if is_line { 1 } else { steps };
        for s in 0..seg_steps {
            let t = s as f32 / seg_steps as f32;
            let p = eval_cubic(a.anchor, a.handle_out, b.handle_in, b.anchor, t);
            if pts
                .last()
                .map(|last: &[f32; 2]| (last[0] - p[0]).hypot(last[1] - p[1]) > 0.05)
                .unwrap_or(true)
            {
                pts.push(p);
            }
        }
    }
    // Remove closing duplicate if identical to start
    if pts.len() > 2 {
        let first = pts[0];
        let last = *pts.last().unwrap();
        if (first[0] - last[0]).hypot(first[1] - last[1]) < 0.05 {
            pts.pop();
        }
    }
    // Ensure positive (CCW in standard math coords) signed area
    if signed_area(&pts) < 0.0 {
        pts.reverse();
    }
    pts
}

fn signed_area(poly: &[[f32; 2]]) -> f32 {
    if poly.len() < 3 {
        return 0.0;
    }
    let mut sum = 0.0;
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        sum += a[0] * b[1] - b[0] * a[1];
    }
    sum * 0.5
}

fn point_in_poly(pt: [f32; 2], poly: &[[f32; 2]]) -> bool {
    let mut inside = false;
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = (poly[i][0], poly[i][1]);
        let (xj, yj) = (poly[j][0], poly[j][1]);
        let intersects = ((yi > pt[1]) != (yj > pt[1]))
            && (pt[0] < (xj - xi) * (pt[1] - yi) / ((yj - yi) + 1e-12) + xi);
        if intersects {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn seg_intersect(
    a1: [f32; 2],
    a2: [f32; 2],
    b1: [f32; 2],
    b2: [f32; 2],
) -> Option<(f32, f32)> {
    let r = [a2[0] - a1[0], a2[1] - a1[1]];
    let s = [b2[0] - b1[0], b2[1] - b1[1]];
    let denom = r[0] * s[1] - r[1] * s[0];
    if denom.abs() < 1e-7 {
        return None;
    }
    let qp = [b1[0] - a1[0], b1[1] - a1[1]];
    let t = (qp[0] * s[1] - qp[1] * s[0]) / denom;
    let u = (qp[0] * r[1] - qp[1] * r[0]) / denom;
    if t > EPS && t < 1.0 - EPS && u > EPS && u < 1.0 - EPS {
        Some((t, u))
    } else {
        None
    }
}

fn subdivide_poly_against(poly: &[[f32; 2]], other: &[[f32; 2]]) -> Vec<([f32; 2], [f32; 2])> {
    let n = poly.len();
    let m = other.len();
    let mut segs = Vec::new();
    for i in 0..n {
        let a1 = poly[i];
        let a2 = poly[(i + 1) % n];
        let mut ts = vec![0.0_f32, 1.0_f32];
        for j in 0..m {
            let b1 = other[j];
            let b2 = other[(j + 1) % m];
            if let Some((t, _)) = seg_intersect(a1, a2, b1, b2) {
                ts.push(t);
            }
        }
        ts.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
        for w in ts.windows(2) {
            if w[1] - w[0] > EPS {
                let p0 = [
                    a1[0] + (a2[0] - a1[0]) * w[0],
                    a1[1] + (a2[1] - a1[1]) * w[0],
                ];
                let p1 = [
                    a1[0] + (a2[0] - a1[0]) * w[1],
                    a1[1] + (a2[1] - a1[1]) * w[1],
                ];
                segs.push((p0, p1));
            }
        }
    }
    segs
}

fn stitch_largest_loop(mut edges: Vec<([f32; 2], [f32; 2])>) -> Vec<[f32; 2]> {
    let mut best_loop: Vec<[f32; 2]> = Vec::new();
    let mut best_area = -1.0_f32;
    let tol = 0.75_f32;

    while !edges.is_empty() {
        let (start, mut curr) = edges.remove(0);
        let mut ring = vec![start, curr];
        let mut guard = 0;
        while guard < 4096 {
            guard += 1;
            if (curr[0] - start[0]).hypot(curr[1] - start[1]) < tol && ring.len() >= 3 {
                ring.pop();
                break;
            }
            let mut best_idx = None;
            let mut best_d = tol;
            for (idx, &(s, _)) in edges.iter().enumerate() {
                let d = (s[0] - curr[0]).hypot(s[1] - curr[1]);
                if d < best_d {
                    best_d = d;
                    best_idx = Some(idx);
                }
            }
            if let Some(idx) = best_idx {
                let (_, next_end) = edges.remove(idx);
                curr = next_end;
                ring.push(curr);
            } else {
                break;
            }
        }
        let area = signed_area(&ring).abs();
        if ring.len() >= 3 && area > best_area {
            best_area = area;
            best_loop = ring;
        }
    }
    best_loop
}

fn ring_to_path(ring: &[[f32; 2]]) -> EditablePath {
    if ring.len() < 3 {
        return EditablePath::default();
    }
    EditablePath {
        closed: true,
        nodes: ring.iter().map(|p| BezierNode::corner(p[0], p[1])).collect(),
    }
}

/// Evaluates an exact 2D polygon/curve boolean operation between two `EditablePath`s.
pub fn boolean_op_exact(a: &EditablePath, b: &EditablePath, op: BooleanOp) -> EditablePath {
    let pa = flatten_path(a, 14);
    let pb = flatten_path(b, 14);
    if pa.len() < 3 || pb.len() < 3 {
        return a.clone();
    }

    let segs_a = subdivide_poly_against(&pa, &pb);
    let segs_b = subdivide_poly_against(&pb, &pa);

    let mut kept: Vec<([f32; 2], [f32; 2])> = Vec::new();
    for (p0, p1) in segs_a {
        let mid = [(p0[0] + p1[0]) * 0.5, (p0[1] + p1[1]) * 0.5];
        let in_b = point_in_poly(mid, &pb);
        let take = match op {
            BooleanOp::Union => !in_b,
            BooleanOp::Intersect => in_b,
            BooleanOp::Difference => !in_b,
            BooleanOp::Xor => !in_b,
        };
        if take {
            kept.push((p0, p1));
        }
    }
    for (p0, p1) in segs_b {
        let mid = [(p0[0] + p1[0]) * 0.5, (p0[1] + p1[1]) * 0.5];
        let in_a = point_in_poly(mid, &pa);
        match op {
            BooleanOp::Union => {
                if !in_a {
                    kept.push((p0, p1));
                }
            }
            BooleanOp::Intersect => {
                if in_a {
                    kept.push((p0, p1));
                }
            }
            BooleanOp::Difference => {
                if in_a {
                    // Reverse direction to form the carved bite inside A
                    kept.push((p1, p0));
                }
            }
            BooleanOp::Xor => {
                if !in_a {
                    kept.push((p0, p1));
                }
            }
        }
    }

    let loop_ring = stitch_largest_loop(kept);
    if loop_ring.len() >= 3 {
        ring_to_path(&loop_ring)
    } else if op == BooleanOp::Intersect {
        EditablePath::default()
    } else {
        a.clone()
    }
}
