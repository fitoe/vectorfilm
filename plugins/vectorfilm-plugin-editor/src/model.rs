//! Core document, path, primitive, gradient, outline, shadow, PowerClip, and page model
//! for the CorelDRAW-class VectorFilm Editor Framework.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Measurement unit for rulers and document dimensions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    #[default]
    Px,
    Mm,
    Cm,
    In,
    Pt,
}

impl Unit {
    /// Converts a value in this unit to CSS pixels at 96 DPI.
    pub fn to_px(self, value: f32) -> f32 {
        match self {
            Unit::Px => value,
            Unit::In => value * 96.0,
            Unit::Cm => value * (96.0 / 2.54),
            Unit::Mm => value * (96.0 / 25.4),
            Unit::Pt => value * (96.0 / 72.0),
        }
    }
}

/// Bezier node continuity constraint (CorelDRAW Cusp / Smooth / Symmetric).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum NodeType {
    /// Independent incoming and outgoing handles (sharp corner).
    #[default]
    Cusp,
    /// Collinear handles with independent lengths.
    Smooth,
    /// Collinear handles with equal lengths.
    Symmetric,
}

/// Single anchor node on an editable cubic Bezier path.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BezierNode {
    pub anchor: [f32; 2],
    /// Incoming control handle in absolute coordinates.
    pub handle_in: [f32; 2],
    /// Outgoing control handle in absolute coordinates.
    pub handle_out: [f32; 2],
    #[serde(default)]
    pub node_type: NodeType,
}

impl BezierNode {
    pub fn corner(x: f32, y: f32) -> Self {
        Self {
            anchor: [x, y],
            handle_in: [x, y],
            handle_out: [x, y],
            node_type: NodeType::Cusp,
        }
    }
}

/// Editable cubic Bezier path supporting open curves and closed shapes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct EditablePath {
    pub nodes: Vec<BezierNode>,
    pub closed: bool,
}

impl EditablePath {
    /// Formats the path into a standard SVG `d` string.
    pub fn to_svg_d(&self) -> String {
        if self.nodes.is_empty() {
            return String::new();
        }
        let mut out = format!(
            "M {:.2} {:.2}",
            self.nodes[0].anchor[0], self.nodes[0].anchor[1]
        );
        let seg_count = if self.closed {
            self.nodes.len()
        } else {
            self.nodes.len().saturating_sub(1)
        };
        for i in 0..seg_count {
            let a = self.nodes[i];
            let b = self.nodes[(i + 1) % self.nodes.len()];
            out.push_str(&format!(
                " C {:.2} {:.2}, {:.2} {:.2}, {:.2} {:.2}",
                a.handle_out[0],
                a.handle_out[1],
                b.handle_in[0],
                b.handle_in[1],
                b.anchor[0],
                b.anchor[1]
            ));
        }
        if self.closed {
            out.push_str(" Z");
        }
        out
    }

    /// Computes axis-aligned bounding box `[min_x, min_y, max_x, max_y]`.
    pub fn bounds(&self) -> [f32; 4] {
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for n in &self.nodes {
            for p in [n.anchor, n.handle_in, n.handle_out] {
                min_x = min_x.min(p[0]);
                min_y = min_y.min(p[1]);
                max_x = max_x.max(p[0]);
                max_y = max_y.max(p[1]);
            }
        }
        if !min_x.is_finite() {
            [0.0, 0.0, 0.0, 0.0]
        } else {
            [min_x, min_y, max_x, max_y]
        }
    }

    pub fn translate(&mut self, dx: f32, dy: f32) {
        for n in &mut self.nodes {
            n.anchor[0] += dx;
            n.anchor[1] += dy;
            n.handle_in[0] += dx;
            n.handle_in[1] += dy;
            n.handle_out[0] += dx;
            n.handle_out[1] += dy;
        }
    }
}

/// CorelDRAW Fountain Fill (Linear or Radial gradient).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FountainFill {
    /// `"linear"` or `"radial"`
    pub kind: String,
    pub angle_deg: f32,
    pub start_color: [u8; 4],
    pub end_color: [u8; 4],
}

/// CorelDRAW Drop Shadow effect metadata.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DropShadow {
    pub dx: f32,
    pub dy: f32,
    pub blur: f32,
    pub color: [u8; 4],
}

/// Visual paint & outline pen style for a vector object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ObjectStyle {
    pub fill: Option<[u8; 4]>,
    #[serde(default)]
    pub fountain_fill: Option<FountainFill>,
    pub stroke: Option<[u8; 4]>,
    pub stroke_width: f32,
    /// Dash pattern (empty = solid line, e.g. `[8.0, 4.0]` = dashed).
    #[serde(default)]
    pub stroke_dash: Vec<f32>,
    /// `"butt"` | `"round"` | `"square"`
    #[serde(default = "default_cap")]
    pub stroke_cap: String,
    /// `"miter"` | `"round"` | `"bevel"`
    #[serde(default = "default_join")]
    pub stroke_join: String,
    pub opacity: f32,
    #[serde(default)]
    pub drop_shadow: Option<DropShadow>,
}

fn default_cap() -> String {
    "round".to_string()
}

fn default_join() -> String {
    "round".to_string()
}

impl Default for ObjectStyle {
    fn default() -> Self {
        Self {
            fill: Some([99, 102, 241, 255]),
            fountain_fill: None,
            stroke: Some([226, 232, 240, 255]),
            stroke_width: 2.0,
            stroke_dash: Vec::new(),
            stroke_cap: default_cap(),
            stroke_join: default_join(),
            opacity: 1.0,
            drop_shadow: None,
        }
    }
}

/// Primitive or curve geometry kind (covering CorelDRAW's full toolbox).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ObjectKind {
    Path(EditablePath),
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
    },
    Ellipse {
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
    },
    Polygon {
        cx: f32,
        cy: f32,
        radius: f32,
        sides: usize,
        /// `< 1.0` produces a star shape (e.g. `0.45`).
        inner_ratio: f32,
    },
    /// CorelDRAW Spiral Tool (symmetrical or logarithmic).
    Spiral {
        cx: f32,
        cy: f32,
        radius: f32,
        turns: f32,
        logarithmic: bool,
    },
    /// CorelDRAW Graph Paper Tool (rows x cols grid).
    GraphPaper {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        cols: usize,
        rows: usize,
    },
    Text {
        x: f32,
        y: f32,
        content: String,
        font_size: f32,
    },
    /// Text fitted along a Bezier curve (CorelDRAW "Fit Text to Path").
    PathText {
        content: String,
        font_size: f32,
        path: EditablePath,
    },
}

impl ObjectKind {
    /// Converts any parametric shape into an editable cubic Bezier path ("Convert to Curves").
    pub fn to_editable_path(&self) -> EditablePath {
        match self {
            ObjectKind::Path(p) => p.clone(),
            ObjectKind::Rect { x, y, w, h, radius } => {
                let r = radius.clamp(0.0, w.min(*h) * 0.5);
                if r <= 0.5 {
                    EditablePath {
                        nodes: vec![
                            BezierNode::corner(*x, *y),
                            BezierNode::corner(*x + *w, *y),
                            BezierNode::corner(*x + *w, *y + *h),
                            BezierNode::corner(*x, *y + *h),
                        ],
                        closed: true,
                    }
                } else {
                    let k = r * 0.5522848;
                    let x1 = *x + *w;
                    let y1 = *y + *h;
                    EditablePath {
                        nodes: vec![
                            BezierNode { anchor: [*x + r, *y], handle_in: [*x + r - k, *y], handle_out: [*x + r, *y], node_type: NodeType::Cusp },
                            BezierNode { anchor: [x1 - r, *y], handle_in: [x1 - r, *y], handle_out: [x1 - r + k, *y], node_type: NodeType::Cusp },
                            BezierNode { anchor: [x1, *y + r], handle_in: [x1, *y + r - k], handle_out: [x1, *y + r], node_type: NodeType::Cusp },
                            BezierNode { anchor: [x1, y1 - r], handle_in: [x1, y1 - r], handle_out: [x1, y1 - r + k], node_type: NodeType::Cusp },
                            BezierNode { anchor: [x1 - r, y1], handle_in: [x1 - r + k, y1], handle_out: [x1 - r, y1], node_type: NodeType::Cusp },
                            BezierNode { anchor: [*x + r, y1], handle_in: [*x + r, y1], handle_out: [*x + r - k, y1], node_type: NodeType::Cusp },
                            BezierNode { anchor: [*x, y1 - r], handle_in: [*x, y1 - r + k], handle_out: [*x, y1 - r], node_type: NodeType::Cusp },
                            BezierNode { anchor: [*x, *y + r], handle_in: [*x, *y + r], handle_out: [*x, *y + r - k], node_type: NodeType::Cusp },
                        ],
                        closed: true,
                    }
                }
            }
            ObjectKind::Ellipse { cx, cy, rx, ry } => {
                let kx = rx * 0.5522848;
                let ky = ry * 0.5522848;
                EditablePath {
                    nodes: vec![
                        BezierNode {
                            anchor: [*cx + *rx, *cy],
                            handle_in: [*cx + *rx, *cy - ky],
                            handle_out: [*cx + *rx, *cy + ky],
                            node_type: NodeType::Symmetric,
                        },
                        BezierNode {
                            anchor: [*cx, *cy + *ry],
                            handle_in: [*cx + kx, *cy + *ry],
                            handle_out: [*cx - kx, *cy + *ry],
                            node_type: NodeType::Symmetric,
                        },
                        BezierNode {
                            anchor: [*cx - *rx, *cy],
                            handle_in: [*cx - *rx, *cy + ky],
                            handle_out: [*cx - *rx, *cy - ky],
                            node_type: NodeType::Symmetric,
                        },
                        BezierNode {
                            anchor: [*cx, *cy - *ry],
                            handle_in: [*cx - kx, *cy - *ry],
                            handle_out: [*cx + kx, *cy - *ry],
                            node_type: NodeType::Symmetric,
                        },
                    ],
                    closed: true,
                }
            }
            ObjectKind::Polygon {
                cx,
                cy,
                radius,
                sides,
                inner_ratio,
            } => {
                let n = (*sides).max(3);
                let is_star = *inner_ratio > 0.05 && *inner_ratio < 0.99;
                let total = if is_star { n * 2 } else { n };
                let mut nodes = Vec::with_capacity(total);
                for i in 0..total {
                    let ang = -std::f32::consts::FRAC_PI_2
                        + (i as f32) * std::f32::consts::TAU / (total as f32);
                    let r = if is_star && i % 2 == 1 {
                        *radius * *inner_ratio
                    } else {
                        *radius
                    };
                    nodes.push(BezierNode::corner(*cx + ang.cos() * r, *cy + ang.sin() * r));
                }
                EditablePath {
                    nodes,
                    closed: true,
                }
            }
            ObjectKind::Spiral {
                cx,
                cy,
                radius,
                turns,
                logarithmic,
            } => {
                let steps = ((*turns).clamp(1.0, 12.0) * 16.0) as usize;
                let mut pts = Vec::with_capacity(steps + 1);
                for i in 0..=steps {
                    let t = i as f32 / steps as f32;
                    let ang = t * turns.clamp(1.0, 12.0) * std::f32::consts::TAU;
                    let r = if *logarithmic {
                        *radius * (t * t)
                    } else {
                        *radius * t
                    };
                    pts.push([*cx + ang.cos() * r, *cy + ang.sin() * r]);
                }
                crate::ops::fit_freehand_stroke(&pts, false, 1.0)
            }
            ObjectKind::GraphPaper {
                x,
                y,
                w,
                h,
                cols,
                rows,
            } => {
                let c = (*cols).clamp(1, 20);
                let r = (*rows).clamp(1, 20);
                let mut nodes = vec![
                    BezierNode::corner(*x, *y),
                    BezierNode::corner(*x + *w, *y),
                    BezierNode::corner(*x + *w, *y + *h),
                    BezierNode::corner(*x, *y + *h),
                    BezierNode::corner(*x, *y),
                ];
                // Serpentine internal grid lines so it renders as a single valid vector path
                for ci in 1..c {
                    let gx = *x + (*w) * (ci as f32 / c as f32);
                    nodes.push(BezierNode::corner(gx, *y));
                    nodes.push(BezierNode::corner(gx, *y + *h));
                    nodes.push(BezierNode::corner(gx, *y));
                }
                for ri in 1..r {
                    let gy = *y + (*h) * (ri as f32 / r as f32);
                    nodes.push(BezierNode::corner(*x, gy));
                    nodes.push(BezierNode::corner(*x + *w, gy));
                    nodes.push(BezierNode::corner(*x, gy));
                }
                EditablePath {
                    nodes,
                    closed: false,
                }
            }
            ObjectKind::Text {
                x,
                y,
                content,
                font_size,
            } => {
                let approx_w = (content.chars().count().max(1) as f32) * font_size * 0.6;
                EditablePath {
                    nodes: vec![
                        BezierNode::corner(*x, *y),
                        BezierNode::corner(*x + approx_w, *y),
                        BezierNode::corner(*x + approx_w, *y + *font_size),
                        BezierNode::corner(*x, *y + *font_size),
                    ],
                    closed: true,
                }
            }
            ObjectKind::PathText { path, .. } => path.clone(),
        }
    }

    pub fn bounds(&self) -> [f32; 4] {
        match self {
            ObjectKind::Rect { x, y, w, h, .. } | ObjectKind::GraphPaper { x, y, w, h, .. } => {
                [*x, *y, *x + *w, *y + *h]
            }
            ObjectKind::Ellipse { cx, cy, rx, ry } => [*cx - *rx, *cy - *ry, *cx + *rx, *cy + *ry],
            other => other.to_editable_path().bounds(),
        }
    }

    pub fn translate(&mut self, dx: f32, dy: f32) {
        match self {
            ObjectKind::Path(p) => p.translate(dx, dy),
            ObjectKind::Rect { x, y, .. }
            | ObjectKind::GraphPaper { x, y, .. }
            | ObjectKind::Text { x, y, .. } => {
                *x += dx;
                *y += dy;
            }
            ObjectKind::Ellipse { cx, cy, .. }
            | ObjectKind::Polygon { cx, cy, .. }
            | ObjectKind::Spiral { cx, cy, .. } => {
                *cx += dx;
                *cy += dy;
            }
            ObjectKind::PathText { path, .. } => path.translate(dx, dy),
        }
    }
}

/// Single selectable layer/object inside an `EditorDocument`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneObject {
    pub id: String,
    pub name: String,
    pub kind: ObjectKind,
    pub style: ObjectStyle,
    pub visible: bool,
    pub locked: bool,
    /// Optional Group ID shared by grouped objects (CorelDRAW Ctrl+G / Ctrl+U).
    #[serde(default)]
    pub group_id: Option<String>,
    /// Optional PowerClip container object ID clipping this object.
    #[serde(default)]
    pub powerclip_parent: Option<String>,
}

/// Guide line placed on a page (vertical or horizontal).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Guideline {
    pub vertical: bool,
    pub coord: f32,
}

/// Top-level vector design document.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditorDocument {
    pub title: String,
    pub width: f32,
    pub height: f32,
    pub unit: Unit,
    /// Print bleed margin in document units (e.g. 3mm -> ~11px).
    #[serde(default)]
    pub bleed: f32,
    #[serde(default)]
    pub guidelines: Vec<Guideline>,
    pub objects: HashMap<String, SceneObject>,
    /// Bottom-to-top Z-order list of object IDs.
    pub order: Vec<String>,
    pub selection: Vec<String>,
}

impl Default for EditorDocument {
    fn default() -> Self {
        Self {
            title: "Untitled Vector Design".to_string(),
            width: 1280.0,
            height: 720.0,
            unit: Unit::Px,
            bleed: 0.0,
            guidelines: Vec::new(),
            objects: HashMap::new(),
            order: Vec::new(),
            selection: Vec::new(),
        }
    }
}
