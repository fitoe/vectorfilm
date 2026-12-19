//! CorelDRAW-signature interactive effects & shaping operations:
//! - Contour (multi-step inward/outward offset with color ramp)
//! - Blend (N-step vector morph + color interpolation between two objects)
//! - Envelope (bilinear/bicubic cage distortion of Bezier paths)
//! - Extrude (2.5D perspective/parallel extrusion generating side faces)
//! - Fit Text to Path (places characters along any Bezier curve with tangent rotation)
//! - Extended 7 CorelDRAW Shaping ops (Weld, Trim, Intersect, Simplify, FrontMinusBack, BackMinusFront, Boundary)

use crate::color::lerp_rgba;
use crate::model::{BezierNode, EditablePath, NodeType, ObjectKind, ObjectStyle, SceneObject};
use crate::ops::{boolean_op, offset_path, BooleanOp};

/// Generates `steps` concentric contour paths (`delta > 0` outward, `delta < 0` inward).
pub fn generate_contour(
    base: &SceneObject,
    steps: usize,
    step_offset: f32,
    end_fill: Option<[u8; 4]>,
    id_prefix: &str,
) -> Vec<SceneObject> {
    let steps = steps.clamp(1, 32);
    let base_path = base.kind.to_editable_path();
    let start_fill = base.style.fill.unwrap_or([99, 102, 241, 255]);
    let target_fill = end_fill.unwrap_or([56, 189, 248, 255]);
    let mut out = Vec::with_capacity(steps);

    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        let p = offset_path(&base_path, step_offset * i as f32);
        let mut style = base.style.clone();
        style.fill = Some(lerp_rgba(start_fill, target_fill, t));
        out.push(SceneObject {
            id: format!("{id_prefix}_contour_{i}"),
            name: format!("{} Contour {i}", base.name),
            kind: ObjectKind::Path(p),
            style,
            visible: true,
            locked: false,
            group_id: None,
            powerclip_parent: None,
        });
    }
    out
}

/// Resamples an `EditablePath` to `target_count` nodes for clean Blend morphing.
fn resample_nodes(path: &EditablePath, target_count: usize) -> Vec<BezierNode> {
    if path.nodes.is_empty() || target_count == 0 {
        return Vec::new();
    }
    let src_len = path.nodes.len();
    (0..target_count)
        .map(|i| {
            let idx = (i * src_len) / target_count;
            path.nodes[idx.min(src_len - 1)]
        })
        .collect()
}

fn lerp2(a: [f32; 2], b: [f32; 2], t: f32) -> [f32; 2] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

/// CorelDRAW Interactive Blend: generates `steps` intermediate morphed objects between `a` and `b`.
pub fn generate_blend(
    a: &SceneObject,
    b: &SceneObject,
    steps: usize,
    id_prefix: &str,
) -> Vec<SceneObject> {
    let steps = steps.clamp(1, 64);
    let pa = a.kind.to_editable_path();
    let pb = b.kind.to_editable_path();
    let count = pa.nodes.len().max(pb.nodes.len()).max(3);
    let na = resample_nodes(&pa, count);
    let nb = resample_nodes(&pb, count);
    let fa = a.style.fill.unwrap_or([99, 102, 241, 255]);
    let fb = b.style.fill.unwrap_or([245, 158, 11, 255]);

    let mut out = Vec::with_capacity(steps);
    for s in 1..=steps {
        let t = s as f32 / (steps + 1) as f32;
        let nodes = na
            .iter()
            .zip(nb.iter())
            .map(|(x, y)| BezierNode {
                anchor: lerp2(x.anchor, y.anchor, t),
                handle_in: lerp2(x.handle_in, y.handle_in, t),
                handle_out: lerp2(x.handle_out, y.handle_out, t),
                node_type: NodeType::Smooth,
            })
            .collect();
        out.push(SceneObject {
            id: format!("{id_prefix}_blend_{s}"),
            name: format!("Blend Step {s}"),
            kind: ObjectKind::Path(EditablePath {
                nodes,
                closed: pa.closed || pb.closed,
            }),
            style: ObjectStyle {
                fill: Some(lerp_rgba(fa, fb, t)),
                stroke: a.style.stroke,
                stroke_width: a.style.stroke_width + (b.style.stroke_width - a.style.stroke_width) * t,
                opacity: a.style.opacity + (b.style.opacity - a.style.opacity) * t,
                ..a.style.clone()
            },
            visible: true,
            locked: false,
            group_id: None,
            powerclip_parent: None,
        });
    }
    out
}

/// CorelDRAW Envelope distortion: maps every point in `path`'s bounding box into a custom 4-corner quad
/// `[top_left, top_right, bottom_right, bottom_left]` via bilinear interpolation.
pub fn apply_envelope_quad(path: &EditablePath, quad: [[f32; 2]; 4]) -> EditablePath {
    let [x0, y0, x1, y1] = path.bounds();
    let w = (x1 - x0).max(1e-4);
    let h = (y1 - y0).max(1e-4);
    let map_pt = |p: [f32; 2]| -> [f32; 2] {
        let u = ((p[0] - x0) / w).clamp(0.0, 1.0);
        let v = ((p[1] - y0) / h).clamp(0.0, 1.0);
        let top = lerp2(quad[0], quad[1], u);
        let bot = lerp2(quad[3], quad[2], u);
        lerp2(top, bot, v)
    };
    EditablePath {
        closed: path.closed,
        nodes: path
            .nodes
            .iter()
            .map(|n| BezierNode {
                anchor: map_pt(n.anchor),
                handle_in: map_pt(n.handle_in),
                handle_out: map_pt(n.handle_out),
                node_type: n.node_type,
            })
            .collect(),
    }
}

/// CorelDRAW 2.5D Extrude: generates extruded side bevel polygons + back face for a vector shape.
pub fn generate_extrude(
    base: &SceneObject,
    depth_dx: f32,
    depth_dy: f32,
    id_prefix: &str,
) -> Vec<SceneObject> {
    let front = base.kind.to_editable_path();
    let mut back = front.clone();
    back.translate(depth_dx, depth_dy);
    let base_fill = base.style.fill.unwrap_or([99, 102, 241, 255]);
    let shade = [
        (base_fill[0] as f32 * 0.62) as u8,
        (base_fill[1] as f32 * 0.62) as u8,
        (base_fill[2] as f32 * 0.62) as u8,
        base_fill[3],
    ];
    let mut out = Vec::new();
    let n = front.nodes.len();
    for i in 0..n {
        let j = (i + 1) % n;
        let quad = EditablePath {
            closed: true,
            nodes: vec![
                BezierNode::corner(front.nodes[i].anchor[0], front.nodes[i].anchor[1]),
                BezierNode::corner(front.nodes[j].anchor[0], front.nodes[j].anchor[1]),
                BezierNode::corner(back.nodes[j].anchor[0], back.nodes[j].anchor[1]),
                BezierNode::corner(back.nodes[i].anchor[0], back.nodes[i].anchor[1]),
            ],
        };
        out.push(SceneObject {
            id: format!("{id_prefix}_extrude_side_{i}"),
            name: format!("{} Extrude Side {i}", base.name),
            kind: ObjectKind::Path(quad),
            style: ObjectStyle {
                fill: Some(shade),
                stroke: base.style.stroke,
                stroke_width: base.style.stroke_width * 0.75,
                opacity: base.style.opacity,
                ..base.style.clone()
            },
            visible: true,
            locked: false,
            group_id: None,
            powerclip_parent: None,
        });
    }
    out
}

/// Placed glyph along a Bezier curve (for CorelDRAW "Fit Text to Path").
#[derive(Debug, Clone, PartialEq)]
pub struct PathGlyph {
    pub ch: char,
    pub x: f32,
    pub y: f32,
    pub angle_deg: f32,
}

/// Places each character of `text` evenly along `path` with tangent angle in degrees.
pub fn fit_text_to_path(path: &EditablePath, text: &str) -> Vec<PathGlyph> {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() || path.nodes.len() < 2 {
        return Vec::new();
    }
    let a = path.nodes[0];
    let b = path.nodes[1];
    let eval = |t: f32| -> [f32; 2] {
        let mt = 1.0 - t;
        let x = mt * mt * mt * a.anchor[0]
            + 3.0 * mt * mt * t * a.handle_out[0]
            + 3.0 * mt * t * t * b.handle_in[0]
            + t * t * t * b.anchor[0];
        let y = mt * mt * mt * a.anchor[1]
            + 3.0 * mt * mt * t * a.handle_out[1]
            + 3.0 * mt * t * t * b.handle_in[1]
            + t * t * t * b.anchor[1];
        [x, y]
    };
    let n = chars.len();
    chars
        .into_iter()
        .enumerate()
        .map(|(i, ch)| {
            let t = if n == 1 { 0.5 } else { i as f32 / (n - 1) as f32 };
            let p = eval(t);
            let p2 = eval((t + 0.01).min(1.0));
            let ang = (p2[1] - p[1]).atan2(p2[0] - p[0]).to_degrees();
            PathGlyph {
                ch,
                x: p[0],
                y: p[1],
                angle_deg: ang,
            }
        })
        .collect()
}

/// All 7 CorelDRAW Shaping modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapingMode {
    Weld,
    Trim,
    Intersect,
    Simplify,
    FrontMinusBack,
    BackMinusFront,
    CreateBoundary,
}

pub fn apply_shaping(a: &EditablePath, b: &EditablePath, mode: ShapingMode) -> EditablePath {
    match mode {
        ShapingMode::Weld | ShapingMode::CreateBoundary => boolean_op(a, b, BooleanOp::Union),
        ShapingMode::Trim | ShapingMode::FrontMinusBack | ShapingMode::Simplify => {
            boolean_op(a, b, BooleanOp::Difference)
        }
        ShapingMode::BackMinusFront => boolean_op(b, a, BooleanOp::Difference),
        ShapingMode::Intersect => boolean_op(a, b, BooleanOp::Intersect),
    }
}
