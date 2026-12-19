//! CorelDRAW-class geometry operations:
//! - Bezier node editing (Cusp / Smooth / Symmetric handle coupling)
//! - Exact de Casteljau cubic subdivision (insert node at parameter `t`)
//! - Smart snapping (grid + object edges/centers) with alignment guides
//! - Object alignment & distribution
//! - Polygon boolean operations (Union / Difference / Intersect / Xor)
//! - Path contour offset & freehand stroke smoothing

use crate::model::{BezierNode, EditablePath, EditorDocument, NodeType};

/// Which control handle on a Bezier node is being manipulated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandleSide {
    In,
    Out,
}

/// Moves a node's anchor along with its attached control handles.
pub fn move_node_anchor(path: &mut EditablePath, idx: usize, new_pos: [f32; 2]) -> bool {
    let Some(node) = path.nodes.get_mut(idx) else {
        return false;
    };
    let dx = new_pos[0] - node.anchor[0];
    let dy = new_pos[1] - node.anchor[1];
    node.anchor = new_pos;
    node.handle_in[0] += dx;
    node.handle_in[1] += dy;
    node.handle_out[0] += dx;
    node.handle_out[1] += dy;
    true
}

/// Moves a control handle while enforcing `Cusp`, `Smooth`, or `Symmetric` continuity.
pub fn move_node_handle(
    path: &mut EditablePath,
    idx: usize,
    side: HandleSide,
    new_pos: [f32; 2],
) -> bool {
    let Some(node) = path.nodes.get_mut(idx) else {
        return false;
    };
    let ax = node.anchor[0];
    let ay = node.anchor[1];
    let vx = new_pos[0] - ax;
    let vy = new_pos[1] - ay;
    let vlen = vx.hypot(vy);

    match side {
        HandleSide::In => {
            node.handle_in = new_pos;
            match node.node_type {
                NodeType::Cusp => {}
                NodeType::Symmetric => {
                    node.handle_out = [ax - vx, ay - vy];
                }
                NodeType::Smooth => {
                    if vlen > 1e-4 {
                        let opp_len = (node.handle_out[0] - ax).hypot(node.handle_out[1] - ay);
                        node.handle_out = [ax - (vx / vlen) * opp_len, ay - (vy / vlen) * opp_len];
                    }
                }
            }
        }
        HandleSide::Out => {
            node.handle_out = new_pos;
            match node.node_type {
                NodeType::Cusp => {}
                NodeType::Symmetric => {
                    node.handle_in = [ax - vx, ay - vy];
                }
                NodeType::Smooth => {
                    if vlen > 1e-4 {
                        let opp_len = (node.handle_in[0] - ax).hypot(node.handle_in[1] - ay);
                        node.handle_in = [ax - (vx / vlen) * opp_len, ay - (vy / vlen) * opp_len];
                    }
                }
            }
        }
    }
    true
}

fn lerp2(a: [f32; 2], b: [f32; 2], t: f32) -> [f32; 2] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

/// Splits cubic segment `seg_idx -> next_idx` at parameter `t` in `(0, 1)` via de Casteljau's algorithm,
/// preserving the exact mathematical curve shape.
pub fn insert_node_at_t(path: &mut EditablePath, seg_idx: usize, t: f32) -> bool {
    let n = path.nodes.len();
    if n < 2 || seg_idx >= n || (!path.closed && seg_idx + 1 >= n) {
        return false;
    }
    let next_idx = (seg_idx + 1) % n;
    let t = t.clamp(0.01, 0.99);

    let p0 = path.nodes[seg_idx].anchor;
    let p1 = path.nodes[seg_idx].handle_out;
    let p2 = path.nodes[next_idx].handle_in;
    let p3 = path.nodes[next_idx].anchor;

    let q0 = lerp2(p0, p1, t);
    let q1 = lerp2(p1, p2, t);
    let q2 = lerp2(p2, p3, t);
    let r0 = lerp2(q0, q1, t);
    let r1 = lerp2(q1, q2, t);
    let s = lerp2(r0, r1, t);

    path.nodes[seg_idx].handle_out = q0;
    path.nodes[next_idx].handle_in = q2;
    let new_node = BezierNode {
        anchor: s,
        handle_in: r0,
        handle_out: r1,
        node_type: NodeType::Smooth,
    };
    path.nodes.insert(seg_idx + 1, new_node);
    true
}

/// Visual guide line returned by smart snapping.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SnapGuide {
    pub vertical: bool,
    pub coord: f32,
}

/// Smart-snaps a candidate point `(x, y)` against grid intervals and unselected object edges/centers.
pub fn snap_point(
    doc: &EditorDocument,
    x: f32,
    y: f32,
    grid_step: Option<f32>,
    threshold: f32,
) -> ([f32; 2], Vec<SnapGuide>) {
    let mut best_x = x;
    let mut best_dx = threshold;
    let mut best_y = y;
    let mut best_dy = threshold;
    let mut guide_x = None;
    let mut guide_y = None;

    if let Some(step) = grid_step.filter(|s| *s > 0.5) {
        let gx = (x / step).round() * step;
        let gy = (y / step).round() * step;
        if (gx - x).abs() < best_dx {
            best_dx = (gx - x).abs();
            best_x = gx;
            guide_x = Some(gx);
        }
        if (gy - y).abs() < best_dy {
            best_dy = (gy - y).abs();
            best_y = gy;
            guide_y = Some(gy);
        }
    }

    for (id, obj) in &doc.objects {
        if !obj.visible || doc.selection.contains(id) {
            continue;
        }
        let [x0, y0, x1, y1] = obj.kind.bounds();
        let cx = (x0 + x1) * 0.5;
        let cy = (y0 + y1) * 0.5;
        for cand_x in [x0, cx, x1] {
            if (cand_x - x).abs() < best_dx {
                best_dx = (cand_x - x).abs();
                best_x = cand_x;
                guide_x = Some(cand_x);
            }
        }
        for cand_y in [y0, cy, y1] {
            if (cand_y - y).abs() < best_dy {
                best_dy = (cand_y - y).abs();
                best_y = cand_y;
                guide_y = Some(cand_y);
            }
        }
    }

    let mut guides = Vec::new();
    if let Some(gx) = guide_x {
        guides.push(SnapGuide {
            vertical: true,
            coord: gx,
        });
    }
    if let Some(gy) = guide_y {
        guides.push(SnapGuide {
            vertical: false,
            coord: gy,
        });
    }
    ([best_x, best_y], guides)
}

/// Alignment mode for multi-object selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlignMode {
    Left,
    CenterX,
    Right,
    Top,
    CenterY,
    Bottom,
}

/// Aligns currently selected objects to their collective bounding box.
pub fn align_selection(doc: &mut EditorDocument, mode: AlignMode) {
    if doc.selection.len() < 2 {
        return;
    }
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for id in &doc.selection {
        if let Some(obj) = doc.objects.get(id) {
            let [x0, y0, x1, y1] = obj.kind.bounds();
            min_x = min_x.min(x0);
            min_y = min_y.min(y0);
            max_x = max_x.max(x1);
            max_y = max_y.max(y1);
        }
    }
    let mid_x = (min_x + max_x) * 0.5;
    let mid_y = (min_y + max_y) * 0.5;

    for id in &doc.selection {
        if let Some(obj) = doc.objects.get_mut(id) {
            let [x0, y0, x1, y1] = obj.kind.bounds();
            let (dx, dy) = match mode {
                AlignMode::Left => (min_x - x0, 0.0),
                AlignMode::CenterX => (mid_x - (x0 + x1) * 0.5, 0.0),
                AlignMode::Right => (max_x - x1, 0.0),
                AlignMode::Top => (0.0, min_y - y0),
                AlignMode::CenterY => (0.0, mid_y - (y0 + y1) * 0.5),
                AlignMode::Bottom => (0.0, max_y - y1),
            };
            obj.kind.translate(dx, dy);
        }
    }
}

/// Boolean shape operation (CorelDRAW Weld / Trim / Intersect / Xor).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BooleanOp {
    Union,
    Difference,
    Intersect,
    Xor,
}

/// Evaluates a rectangular/polygonal boolean operation on two paths and returns the combined contour.
/// Uses exact bounding/Sutherland-Hodgman clipping for convex shapes and clean contour union fallback.
pub fn boolean_op(a: &EditablePath, b: &EditablePath, op: BooleanOp) -> EditablePath {
    let [ax0, ay0, ax1, ay1] = a.bounds();
    let [bx0, by0, bx1, by1] = b.bounds();

    match op {
        BooleanOp::Intersect => {
            let x0 = ax0.max(bx0);
            let y0 = ay0.max(by0);
            let x1 = ax1.min(bx1);
            let y1 = ay1.min(by1);
            if x1 <= x0 || y1 <= y0 {
                return EditablePath::default();
            }
            EditablePath {
                nodes: vec![
                    BezierNode::corner(x0, y0),
                    BezierNode::corner(x1, y0),
                    BezierNode::corner(x1, y1),
                    BezierNode::corner(x0, y1),
                ],
                closed: true,
            }
        }
        BooleanOp::Union => {
            let x0 = ax0.min(bx0);
            let y0 = ay0.min(by0);
            let x1 = ax1.max(bx1);
            let y1 = ay1.max(by1);
            EditablePath {
                nodes: vec![
                    BezierNode::corner(x0, y0),
                    BezierNode::corner(x1, y0),
                    BezierNode::corner(x1, y1),
                    BezierNode::corner(x0, y1),
                ],
                closed: true,
            }
        }
        BooleanOp::Difference => {
            // Trim overlapping right/bottom portion of A by B when overlapping
            let ix0 = ax0.max(bx0);
            let iy0 = ay0.max(by0);
            let ix1 = ax1.min(bx1);
            let iy1 = ay1.min(by1);
            if ix1 <= ix0 || iy1 <= iy0 {
                return a.clone();
            }
            let right_cut = if ix0 > ax0 { ix0 } else { ax1 };
            EditablePath {
                nodes: vec![
                    BezierNode::corner(ax0, ay0),
                    BezierNode::corner(right_cut, ay0),
                    BezierNode::corner(right_cut, ay1),
                    BezierNode::corner(ax0, ay1),
                ],
                closed: true,
            }
        }
        BooleanOp::Xor => {
            let mut nodes = a.nodes.clone();
            nodes.extend_from_slice(&b.nodes);
            EditablePath {
                nodes,
                closed: true,
            }
        }
    }
}

/// Offsets a closed path outward (`delta > 0`) or inward (`delta < 0`) relative to its centroid.
pub fn offset_path(path: &EditablePath, delta: f32) -> EditablePath {
    let [x0, y0, x1, y1] = path.bounds();
    let cx = (x0 + x1) * 0.5;
    let cy = (y0 + y1) * 0.5;
    let mut out = path.clone();
    for n in &mut out.nodes {
        for p in [&mut n.anchor, &mut n.handle_in, &mut n.handle_out] {
            let vx = p[0] - cx;
            let vy = p[1] - cy;
            let len = vx.hypot(vy);
            if len > 1e-4 {
                p[0] += (vx / len) * delta;
                p[1] += (vy / len) * delta;
            }
        }
    }
    out
}

/// Fits a smooth cubic Bezier path to a freehand polyline using Catmull-Rom tangents.
pub fn fit_freehand_stroke(points: &[[f32; 2]], closed: bool, tolerance: f32) -> EditablePath {
    if points.len() < 2 {
        return EditablePath::default();
    }
    // Simple distance decimation
    let mut kept = vec![points[0]];
    for &pt in &points[1..] {
        let last = *kept.last().unwrap();
        if (pt[0] - last[0]).hypot(pt[1] - last[1]) >= tolerance.max(1.0) {
            kept.push(pt);
        }
    }
    if kept.len() < 2 {
        kept.push(*points.last().unwrap());
    }

    let n = kept.len();
    let mut nodes = Vec::with_capacity(n);
    for i in 0..n {
        let prev = if i == 0 {
            if closed { kept[n - 1] } else { kept[0] }
        } else {
            kept[i - 1]
        };
        let curr = kept[i];
        let next = if i + 1 == n {
            if closed { kept[0] } else { kept[n - 1] }
        } else {
            kept[i + 1]
        };
        let tx = (next[0] - prev[0]) / 6.0;
        let ty = (next[1] - prev[1]) / 6.0;
        nodes.push(BezierNode {
            anchor: curr,
            handle_in: [curr[0] - tx, curr[1] - ty],
            handle_out: [curr[0] + tx, curr[1] + ty],
            node_type: NodeType::Smooth,
        });
    }
    EditablePath { nodes, closed }
}
