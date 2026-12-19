//! Unified JSON-RPC session dispatcher for thin outer CorelDRAW-style applications (VectorDraw Studio).
//!
//! Covers the complete CorelDRAW feature matrix:
//! - Full primitive toolbox (Rect w/ corner radius, Ellipse, Star, Polygon, Spiral, GraphPaper, Artistic Text, PathText)
//! - Exact transforms (Move, Rotate, Scale, Mirror H/V, Skew, Duplicate, Align, Distribute H/V)
//! - Object organization (Group/Ungroup, Lock/Unlock, Z-Order Front/Back/Forward/Backward, PowerClip)
//! - Node & Curve editing (Move Anchor/Handle, de Casteljau Insert, Delete, Cusp/Smooth/Symmetric, Reverse, Knife Split)
//! - Paint & Effects (CMYK/RGB Swatches, FountainFill Linear/Radial, Outline Dash/Width, Opacity, DropShadow, 7 Shaping Booleans, Contour, Blend, Envelope, Extrude)
//! - Page setup & I/O (Multi-page, A4/A3/BusinessCard/1080p presets, Unit switch, Bleed, Guidelines, .vdraw save/load, SVG/CMYK PDF/EPS/VectorFilm export)

use crate::color::{default_cmyk_palette, hex_to_rgba};
use crate::command::{EditorCommand, EditorEngine};
use crate::effects::{
    apply_envelope_quad, apply_shaping, fit_text_to_path, generate_blend, generate_contour,
    generate_extrude, ShapingMode,
};
use crate::eps_export::export_eps_string;
use crate::model::{
    BezierNode, DropShadow, EditablePath, EditorDocument, FountainFill, Guideline, NodeType,
    ObjectKind, ObjectStyle, SceneObject, Unit,
};
use crate::ops::{
    boolean_op, cycle_node_type, delete_node, distribute_selection, fit_freehand_stroke,
    insert_node_at_t, knife_split_path, offset_path, reverse_path, rotate_path, scale_path,
    skew_path, AlignMode, BooleanOp, HandleSide,
};
use crate::pdf_export::export_pdf_bytes;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PageSlot {
    pub id: String,
    pub name: String,
    pub doc: EditorDocument,
}

#[derive(Debug, Clone)]
pub struct EditorSession {
    pub pages: Vec<PageSlot>,
    pub active_page: usize,
    pub engine: EditorEngine,
    next_seq: usize,
}

impl Default for EditorSession {
    fn default() -> Self {
        let mut eng = EditorEngine::default();
        eng.doc.title = "VectorDraw Document 1".to_string();
        eng.doc.width = 960.0;
        eng.doc.height = 540.0;
        eng.doc.bleed = 12.0;

        eng.execute(EditorCommand::AddObject(SceneObject {
            id: "obj_1".into(),
            name: "Hero Card".into(),
            kind: ObjectKind::Rect {
                x: 170.0,
                y: 120.0,
                w: 260.0,
                h: 180.0,
                radius: 16.0,
            },
            style: ObjectStyle {
                fill: Some([59, 130, 246, 255]),
                stroke: Some([147, 197, 253, 255]),
                stroke_width: 2.0,
                ..Default::default()
            },
            visible: true,
            locked: false,
            group_id: None,
            powerclip_parent: None,
        }));
        eng.execute(EditorCommand::AddObject(SceneObject {
            id: "obj_2".into(),
            name: "Star Emblem".into(),
            kind: ObjectKind::Polygon {
                cx: 580.0,
                cy: 215.0,
                radius: 95.0,
                sides: 5,
                inner_ratio: 0.45,
            },
            style: ObjectStyle {
                fill: Some([245, 158, 11, 255]),
                stroke: Some([254, 240, 138, 255]),
                stroke_width: 2.0,
                ..Default::default()
            },
            visible: true,
            locked: false,
            group_id: None,
            powerclip_parent: None,
        }));
        let page0 = PageSlot {
            id: "page_1".into(),
            name: "Page 1".into(),
            doc: eng.doc.clone(),
        };
        Self {
            pages: vec![page0],
            active_page: 0,
            engine: eng,
            next_seq: 3,
        }
    }
}

impl EditorSession {
    fn alloc_id(&mut self, prefix: &str) -> String {
        let id = format!("{prefix}_{}", self.next_seq);
        self.next_seq += 1;
        id
    }

    fn sync_active_page(&mut self) {
        if let Some(slot) = self.pages.get_mut(self.active_page) {
            slot.doc = self.engine.doc.clone();
        }
    }

    pub fn snapshot_json(&mut self) -> Value {
        self.sync_active_page();
        let objs: Vec<Value> = self
            .engine
            .doc
            .order
            .iter()
            .filter_map(|id| self.engine.doc.objects.get(id))
            .map(|o| {
                let path = o.kind.to_editable_path();
                let path_glyphs = match &o.kind {
                    ObjectKind::PathText { content, path: pt, .. } => {
                        let gs = fit_text_to_path(pt, content);
                        Some(
                            gs.into_iter()
                                .map(|g| json!({ "ch": g.ch.to_string(), "x": g.x, "y": g.y, "angle_deg": g.angle_deg }))
                                .collect::<Vec<_>>(),
                        )
                    }
                    _ => None,
                };
                json!({
                    "id": o.id,
                    "name": o.name,
                    "kind": o.kind,
                    "svg_d": path.to_svg_d(),
                    "path": path,
                    "path_glyphs": path_glyphs,
                    "bounds": o.kind.bounds(),
                    "style": o.style,
                    "visible": o.visible,
                    "locked": o.locked,
                    "group_id": o.group_id,
                    "powerclip_parent": o.powerclip_parent,
                })
            })
            .collect();

        let page_tabs: Vec<Value> = self
            .pages
            .iter()
            .enumerate()
            .map(|(i, p)| json!({ "index": i, "id": p.id, "name": p.name }))
            .collect();

        json!({
            "title": self.engine.doc.title,
            "width": self.engine.doc.width,
            "height": self.engine.doc.height,
            "unit": self.engine.doc.unit,
            "bleed": self.engine.doc.bleed,
            "guidelines": self.engine.doc.guidelines,
            "active_page": self.active_page,
            "pages": page_tabs,
            "selection": self.engine.doc.selection,
            "can_undo": self.engine.can_undo(),
            "can_redo": self.engine.can_redo(),
            "objects": objs,
            "palette": default_cmyk_palette(),
        })
    }

    pub fn dispatch(&mut self, method: &str, params: &Value) -> Result<Value, String> {
        match method {
            "get_state" => Ok(self.snapshot_json()),
            "undo" => {
                self.engine.undo();
                Ok(self.snapshot_json())
            }
            "redo" => {
                self.engine.redo();
                Ok(self.snapshot_json())
            }
            "select" => {
                let ids: Vec<String> = params
                    .get("ids")
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(|s| s.to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                // Expand selection to include group siblings automatically (CorelDRAW behavior)
                let mut expanded = ids.clone();
                for id in &ids {
                    if let Some(gid) = self
                        .engine
                        .doc
                        .objects
                        .get(id)
                        .and_then(|o| o.group_id.clone())
                    {
                        for (oid, obj) in &self.engine.doc.objects {
                            if obj.group_id.as_deref() == Some(gid.as_str())
                                && !expanded.contains(oid)
                            {
                                expanded.push(oid.clone());
                            }
                        }
                    }
                }
                self.engine.doc.selection = expanded;
                Ok(self.snapshot_json())
            }
            "add_object" => {
                let kind_str = params.get("kind").and_then(|v| v.as_str()).unwrap_or("rect");
                let x = params.get("x").and_then(|v| v.as_f64()).unwrap_or(100.0) as f32;
                let y = params.get("y").and_then(|v| v.as_f64()).unwrap_or(100.0) as f32;
                let w = params.get("w").and_then(|v| v.as_f64()).unwrap_or(140.0) as f32;
                let h = params.get("h").and_then(|v| v.as_f64()).unwrap_or(100.0) as f32;
                let fill = params
                    .get("fill")
                    .and_then(|v| v.as_str())
                    .and_then(hex_to_rgba)
                    .or(Some([99, 102, 241, 255]));
                let stroke = params
                    .get("stroke")
                    .and_then(|v| v.as_str())
                    .and_then(hex_to_rgba)
                    .or(Some([226, 232, 240, 255]));
                let stroke_width = params
                    .get("stroke_width")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(2.0) as f32;

                let id = self.alloc_id(kind_str);
                let mut is_open = false;
                let kind = match kind_str {
                    "ellipse" => ObjectKind::Ellipse {
                        cx: x + w * 0.5,
                        cy: y + h * 0.5,
                        rx: (w * 0.5).max(4.0),
                        ry: (h * 0.5).max(4.0),
                    },
                    "star" => ObjectKind::Polygon {
                        cx: x + w * 0.5,
                        cy: y + h * 0.5,
                        radius: (w.max(h) * 0.5).max(10.0),
                        sides: params.get("sides").and_then(|v| v.as_u64()).unwrap_or(5) as usize,
                        inner_ratio: 0.45,
                    },
                    "polygon" => ObjectKind::Polygon {
                        cx: x + w * 0.5,
                        cy: y + h * 0.5,
                        radius: (w.max(h) * 0.5).max(10.0),
                        sides: params.get("sides").and_then(|v| v.as_u64()).unwrap_or(6) as usize,
                        inner_ratio: 1.0,
                    },
                    "spiral" => {
                        is_open = true;
                        ObjectKind::Spiral {
                            cx: x + w * 0.5,
                            cy: y + h * 0.5,
                            radius: (w.max(h) * 0.5).max(16.0),
                            turns: params.get("turns").and_then(|v| v.as_f64()).unwrap_or(4.0) as f32,
                            logarithmic: params.get("logarithmic").and_then(|v| v.as_bool()).unwrap_or(false),
                        }
                    }
                    "graph_paper" => {
                        is_open = true;
                        ObjectKind::GraphPaper {
                            x,
                            y,
                            w: w.max(40.0),
                            h: h.max(40.0),
                            cols: params.get("cols").and_then(|v| v.as_u64()).unwrap_or(4) as usize,
                            rows: params.get("rows").and_then(|v| v.as_u64()).unwrap_or(3) as usize,
                        }
                    }
                    "text" => ObjectKind::Text {
                        x,
                        y,
                        content: params
                            .get("content")
                            .and_then(|v| v.as_str())
                            .unwrap_or("VectorDraw")
                            .to_string(),
                        font_size: params
                            .get("font_size")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(36.0) as f32,
                    },
                    _ => ObjectKind::Rect {
                        x,
                        y,
                        w: w.max(4.0),
                        h: h.max(4.0),
                        radius: params.get("radius").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                    },
                };

                self.engine.execute(EditorCommand::AddObject(SceneObject {
                    id,
                    name: format!("{} {}", kind_str.to_uppercase(), self.next_seq - 1),
                    kind,
                    style: ObjectStyle {
                        fill: if is_open { None } else { fill },
                        stroke,
                        stroke_width,
                        ..Default::default()
                    },
                    visible: true,
                    locked: false,
                    group_id: None,
                    powerclip_parent: None,
                }));
                Ok(self.snapshot_json())
            }
            "duplicate_selected" => {
                let sel = self.engine.doc.selection.clone();
                let mut new_ids = Vec::new();
                for id in sel {
                    if let Some(mut copy) = self.engine.doc.objects.get(&id).cloned() {
                        copy.id = self.alloc_id("dup");
                        copy.name = format!("{} Copy", copy.name);
                        copy.kind.translate(22.0, 22.0);
                        copy.group_id = None;
                        new_ids.push(copy.id.clone());
                        self.engine.execute(EditorCommand::AddObject(copy));
                    }
                }
                if !new_ids.is_empty() {
                    self.engine.doc.selection = new_ids;
                }
                Ok(self.snapshot_json())
            }
            "move_selected" => {
                let dx = params.get("dx").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                let dy = params.get("dy").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                self.engine.execute(EditorCommand::MoveSelected { dx, dy });
                Ok(self.snapshot_json())
            }
            "set_bounds" => {
                let tx = params.get("x").and_then(|v| v.as_f64()).map(|v| v as f32);
                let ty = params.get("y").and_then(|v| v.as_f64()).map(|v| v as f32);
                let tw = params.get("w").and_then(|v| v.as_f64()).map(|v| (v as f32).max(2.0));
                let th = params.get("h").and_then(|v| v.as_f64()).map(|v| (v as f32).max(2.0));
                let sel = self.engine.doc.selection.clone();
                self.engine.execute(EditorCommand::ConvertSelectedToCurves);
                for id in sel {
                    if let Some(obj) = self.engine.doc.objects.get_mut(&id) {
                        if obj.locked {
                            continue;
                        }
                        if let ObjectKind::Path(p) = &mut obj.kind {
                            let [x0, y0, x1, y1] = p.bounds();
                            let cw = (x1 - x0).max(1e-3);
                            let ch = (y1 - y0).max(1e-3);
                            let nx = tx.unwrap_or(x0);
                            let ny = ty.unwrap_or(y0);
                            let nw = tw.unwrap_or(cw);
                            let nh = th.unwrap_or(ch);
                            let sx = nw / cw;
                            let sy = nh / ch;
                            for n in &mut p.nodes {
                                for pt in [&mut n.anchor, &mut n.handle_in, &mut n.handle_out] {
                                    pt[0] = nx + (pt[0] - x0) * sx;
                                    pt[1] = ny + (pt[1] - y0) * sy;
                                }
                            }
                        }
                    }
                }
                Ok(self.snapshot_json())
            }
            "add_custom_path" => {
                let closed = params.get("closed").and_then(|v| v.as_bool()).unwrap_or(false);
                let raw_nodes = params.get("nodes").and_then(|v| v.as_array()).ok_or("missing nodes")?;
                let mut nodes = Vec::with_capacity(raw_nodes.len());
                for rn in raw_nodes {
                    let pt = |k: &str| -> [f32; 2] {
                        let a = rn.get(k).and_then(|v| v.as_array());
                        [
                            a.and_then(|x| x.first()).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                            a.and_then(|x| x.get(1)).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                        ]
                    };
                    let a = pt("anchor");
                    let hi = if rn.get("handle_in").is_some() { pt("handle_in") } else { a };
                    let ho = if rn.get("handle_out").is_some() { pt("handle_out") } else { a };
                    nodes.push(BezierNode { anchor: a, handle_in: hi, handle_out: ho, node_type: NodeType::Smooth });
                }
                if nodes.len() >= 2 {
                    let id = self.alloc_id("curve");
                    self.engine.execute(EditorCommand::AddObject(SceneObject {
                        id,
                        name: format!("贝塞尔曲线 {}", self.next_seq - 1),
                        kind: ObjectKind::Path(EditablePath { nodes, closed }),
                        style: ObjectStyle {
                            fill: if closed { Some([0, 160, 233, 255]) } else { None },
                            stroke: Some([15, 23, 42, 255]),
                            stroke_width: 2.0,
                            ..Default::default()
                        },
                        visible: true,
                        locked: false,
                        group_id: None,
                        powerclip_parent: None,
                    }));
                }
                Ok(self.snapshot_json())
            }
            "add_freehand" => {
                let raw_pts = params.get("points").and_then(|v| v.as_array()).ok_or("missing points")?;
                let pts: Vec<[f32; 2]> = raw_pts
                    .iter()
                    .filter_map(|p| {
                        let a = p.as_array()?;
                        Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32])
                    })
                    .collect();
                if pts.len() >= 2 {
                    let closed = params.get("closed").and_then(|v| v.as_bool()).unwrap_or(false);
                    let path = fit_freehand_stroke(&pts, closed, 5.0);
                    let id = self.alloc_id("free");
                    self.engine.execute(EditorCommand::AddObject(SceneObject {
                        id,
                        name: format!("手绘曲线 {}", self.next_seq - 1),
                        kind: ObjectKind::Path(path),
                        style: ObjectStyle {
                            fill: None,
                            stroke: Some([15, 23, 42, 255]),
                            stroke_width: 2.0,
                            ..Default::default()
                        },
                        visible: true,
                        locked: false,
                        group_id: None,
                        powerclip_parent: None,
                    }));
                }
                Ok(self.snapshot_json())
            }
            "import_svg" => {
                let svg = params.get("svg").and_then(|v| v.as_str()).unwrap_or("");
                let mut imported_ids = Vec::new();
                // Extract all `d="..."` path attributes and parse via vectorfilm_core::vector::BezierPath
                let mut rest = svg;
                while let Some(pos) = rest.find("d=\"") {
                    let after = &rest[pos + 3..];
                    let Some(end) = after.find('"') else { break };
                    let d_str = &after[..end];
                    rest = &after[end + 1..];
                    if let Ok(bp) = vectorfilm_core::vector::BezierPath::from_svg_d(d_str) {
                        let mut nodes = Vec::new();
                        if !bp.segments.is_empty() {
                            nodes.push(BezierNode {
                                anchor: bp.start,
                                handle_in: bp.start,
                                handle_out: bp.segments[0].ctrl1,
                                node_type: NodeType::Cusp,
                            });
                            for i in 0..bp.segments.len() {
                                let seg = bp.segments[i];
                                let next_out = bp
                                    .segments
                                    .get(i + 1)
                                    .map(|s| s.ctrl1)
                                    .unwrap_or(seg.to);
                                nodes.push(BezierNode {
                                    anchor: seg.to,
                                    handle_in: seg.ctrl2,
                                    handle_out: next_out,
                                    node_type: NodeType::Cusp,
                                });
                            }
                            let id = self.alloc_id("svg");
                            imported_ids.push(id.clone());
                            self.engine.execute(EditorCommand::AddObject(SceneObject {
                                id,
                                name: format!("SVG 路径 {}", self.next_seq - 1),
                                kind: ObjectKind::Path(EditablePath {
                                    nodes,
                                    closed: bp.closed,
                                }),
                                style: ObjectStyle {
                                    fill: if bp.closed { Some([59, 130, 246, 220]) } else { None },
                                    stroke: Some([15, 23, 42, 255]),
                                    stroke_width: 1.5,
                                    ..Default::default()
                                },
                                visible: true,
                                locked: false,
                                group_id: None,
                                powerclip_parent: None,
                            }));
                        }
                    }
                }
                if !imported_ids.is_empty() {
                    self.engine.doc.selection = imported_ids;
                }
                Ok(self.snapshot_json())
            }
            "transform_selected" => {
                let action = params.get("action").and_then(|v| v.as_str()).unwrap_or("rotate");
                let val = params.get("value").and_then(|v| v.as_f64()).unwrap_or(15.0) as f32;
                let sel = self.engine.doc.selection.clone();
                self.engine.execute(EditorCommand::ConvertSelectedToCurves);
                for id in sel {
                    if let Some(obj) = self.engine.doc.objects.get_mut(&id) {
                        if obj.locked {
                            continue;
                        }
                        if let ObjectKind::Path(p) = &mut obj.kind {
                            match action {
                                "rotate" => rotate_path(p, val),
                                "mirror_h" => scale_path(p, -1.0, 1.0),
                                "mirror_v" => scale_path(p, 1.0, -1.0),
                                "scale" => scale_path(p, val, val),
                                "skew_x" => skew_path(p, val, 0.0),
                                "skew_y" => skew_path(p, 0.0, val),
                                "reverse" => reverse_path(p),
                                _ => {}
                            }
                        }
                    }
                }
                Ok(self.snapshot_json())
            }
            "group_selected" => {
                if self.engine.doc.selection.len() >= 2 {
                    let gid = self.alloc_id("grp");
                    for id in self.engine.doc.selection.clone() {
                        if let Some(o) = self.engine.doc.objects.get_mut(&id) {
                            o.group_id = Some(gid.clone());
                        }
                    }
                }
                Ok(self.snapshot_json())
            }
            "ungroup_selected" => {
                for id in self.engine.doc.selection.clone() {
                    if let Some(o) = self.engine.doc.objects.get_mut(&id) {
                        o.group_id = None;
                    }
                }
                Ok(self.snapshot_json())
            }
            "toggle_lock" => {
                for id in self.engine.doc.selection.clone() {
                    if let Some(o) = self.engine.doc.objects.get_mut(&id) {
                        o.locked = !o.locked;
                    }
                }
                Ok(self.snapshot_json())
            }
            "reorder" => {
                let dir = params.get("dir").and_then(|v| v.as_str()).unwrap_or("front");
                if let Some(id) = self.engine.doc.selection.first().cloned() {
                    if let Some(pos) = self.engine.doc.order.iter().position(|x| x == &id) {
                        let len = self.engine.doc.order.len();
                        match dir {
                            "front" => {
                                self.engine.doc.order.remove(pos);
                                self.engine.doc.order.push(id);
                            }
                            "back" => {
                                self.engine.doc.order.remove(pos);
                                self.engine.doc.order.insert(0, id);
                            }
                            "forward" if pos + 1 < len => {
                                self.engine.doc.order.swap(pos, pos + 1);
                            }
                            "backward" if pos > 0 => {
                                self.engine.doc.order.swap(pos, pos - 1);
                            }
                            _ => {}
                        }
                    }
                }
                Ok(self.snapshot_json())
            }
            "delete_selected" => {
                self.engine.execute(EditorCommand::DeleteSelected);
                Ok(self.snapshot_json())
            }
            "set_color" => {
                let target = params.get("target").and_then(|v| v.as_str()).unwrap_or("fill");
                let hex = params.get("hex").and_then(|v| v.as_str()).unwrap_or("#6366f1");
                let rgba = if hex == "none" { None } else { hex_to_rgba(hex) };
                let sel = self.engine.doc.selection.clone();
                for id in sel {
                    if let Some(obj) = self.engine.doc.objects.get(&id).cloned() {
                        let mut st = obj.style;
                        if target == "stroke" {
                            st.stroke = rgba;
                        } else {
                            st.fill = rgba;
                            st.fountain_fill = None;
                        }
                        self.engine.execute(EditorCommand::SetStyle { ids: vec![id], style: st });
                    }
                }
                Ok(self.snapshot_json())
            }
            "set_fountain_fill" => {
                let kind = params.get("kind").and_then(|v| v.as_str()).unwrap_or("linear").to_string();
                let start = params.get("start").and_then(|v| v.as_str()).and_then(hex_to_rgba).unwrap_or([99, 102, 241, 255]);
                let end = params.get("end").and_then(|v| v.as_str()).and_then(hex_to_rgba).unwrap_or([56, 189, 248, 255]);
                let angle_deg = params.get("angle").and_then(|v| v.as_f64()).unwrap_or(45.0) as f32;
                let sel = self.engine.doc.selection.clone();
                for id in sel {
                    if let Some(obj) = self.engine.doc.objects.get(&id).cloned() {
                        let mut st = obj.style;
                        st.fountain_fill = Some(FountainFill { kind: kind.clone(), angle_deg, start_color: start, end_color: end });
                        self.engine.execute(EditorCommand::SetStyle { ids: vec![id], style: st });
                    }
                }
                Ok(self.snapshot_json())
            }
            "set_outline" => {
                let width = params.get("width").and_then(|v| v.as_f64()).map(|x| x as f32);
                let dashed = params.get("dashed").and_then(|v| v.as_bool());
                let opacity = params.get("opacity").and_then(|v| v.as_f64()).map(|x| x as f32);
                let sel = self.engine.doc.selection.clone();
                for id in sel {
                    if let Some(obj) = self.engine.doc.objects.get(&id).cloned() {
                        let mut st = obj.style;
                        if let Some(w) = width { st.stroke_width = w.max(0.0); }
                        if let Some(d) = dashed { st.stroke_dash = if d { vec![10.0, 6.0] } else { Vec::new() }; }
                        if let Some(op) = opacity { st.opacity = op.clamp(0.05, 1.0); }
                        self.engine.execute(EditorCommand::SetStyle { ids: vec![id], style: st });
                    }
                }
                Ok(self.snapshot_json())
            }
            "toggle_drop_shadow" => {
                let sel = self.engine.doc.selection.clone();
                for id in sel {
                    if let Some(obj) = self.engine.doc.objects.get(&id).cloned() {
                        let mut st = obj.style;
                        st.drop_shadow = if st.drop_shadow.is_some() {
                            None
                        } else {
                            Some(DropShadow { dx: 10.0, dy: 12.0, blur: 16.0, color: [0, 0, 0, 150] })
                        };
                        self.engine.execute(EditorCommand::SetStyle { ids: vec![id], style: st });
                    }
                }
                Ok(self.snapshot_json())
            }
            "powerclip_place" => {
                if self.engine.doc.selection.len() >= 2 {
                    let content_id = self.engine.doc.selection[0].clone();
                    let container_id = self.engine.doc.selection[1].clone();
                    if let Some(obj) = self.engine.doc.objects.get_mut(&content_id) {
                        obj.powerclip_parent = Some(container_id);
                    }
                }
                Ok(self.snapshot_json())
            }
            "powerclip_extract" => {
                for id in self.engine.doc.selection.clone() {
                    if let Some(obj) = self.engine.doc.objects.get_mut(&id) {
                        obj.powerclip_parent = None;
                    }
                }
                Ok(self.snapshot_json())
            }
            // ===== Adobe Illustrator Mode Core Commands =====
            "ai_offset_path" => {
                let delta = params.get("delta").and_then(|v| v.as_f64()).unwrap_or(14.0) as f32;
                if let Some(id) = self.engine.doc.selection.first().cloned() {
                    if let Some(base) = self.engine.doc.objects.get(&id).cloned() {
                        let p = offset_path(&base.kind.to_editable_path(), delta);
                        let new_id = self.alloc_id("offset");
                        self.engine.execute(EditorCommand::AddObject(SceneObject {
                            id: new_id,
                            name: format!("{} (Offset)", base.name),
                            kind: ObjectKind::Path(p),
                            style: base.style,
                            visible: true,
                            locked: false,
                            group_id: None,
                            powerclip_parent: None,
                        }));
                    }
                }
                Ok(self.snapshot_json())
            }
            "ai_clipping_mask" => {
                // Illustrator convention: top-most selected object clips all lower selected objects
                if self.engine.doc.selection.len() >= 2 {
                    let top_mask = self.engine.doc.selection.last().cloned().unwrap();
                    for id in self.engine.doc.selection.iter().take(self.engine.doc.selection.len() - 1).cloned().collect::<Vec<_>>() {
                        if let Some(obj) = self.engine.doc.objects.get_mut(&id) {
                            obj.powerclip_parent = Some(top_mask.clone());
                        }
                    }
                }
                Ok(self.snapshot_json())
            }
            "ai_release_clipping_mask" => {
                for id in self.engine.doc.selection.clone() {
                    if let Some(obj) = self.engine.doc.objects.get_mut(&id) {
                        obj.powerclip_parent = None;
                    }
                }
                Ok(self.snapshot_json())
            }
            "ai_compound_path" => {
                if self.engine.doc.selection.len() >= 2 {
                    let id_a = self.engine.doc.selection[0].clone();
                    let id_b = self.engine.doc.selection[1].clone();
                    if let (Some(a), Some(b)) = (
                        self.engine.doc.objects.get(&id_a).cloned(),
                        self.engine.doc.objects.get(&id_b).cloned(),
                    ) {
                        let path = boolean_op(
                            &a.kind.to_editable_path(),
                            &b.kind.to_editable_path(),
                            BooleanOp::Xor,
                        );
                        let res_id = self.alloc_id("compound");
                        self.engine.execute(EditorCommand::DeleteSelected);
                        self.engine.execute(EditorCommand::AddObject(SceneObject {
                            id: res_id,
                            name: "Compound Path".into(),
                            kind: ObjectKind::Path(path),
                            style: a.style,
                            visible: true,
                            locked: false,
                            group_id: None,
                            powerclip_parent: None,
                        }));
                    }
                }
                Ok(self.snapshot_json())
            }
            "ai_pathfinder" => {
                if self.engine.doc.selection.len() >= 2 {
                    let mode = params.get("mode").and_then(|v| v.as_str()).unwrap_or("unite");
                    let id_a = self.engine.doc.selection[0].clone();
                    let id_b = self.engine.doc.selection[1].clone();
                    if let (Some(a), Some(b)) = (
                        self.engine.doc.objects.get(&id_a).cloned(),
                        self.engine.doc.objects.get(&id_b).cloned(),
                    ) {
                        let pa = a.kind.to_editable_path();
                        let pb = b.kind.to_editable_path();
                        let (path, label) = match mode {
                            "minus_front" => (boolean_op(&pa, &pb, BooleanOp::Difference), "Minus Front"),
                            "minus_back" => (boolean_op(&pb, &pa, BooleanOp::Difference), "Minus Back"),
                            "intersect" | "crop" => (boolean_op(&pa, &pb, BooleanOp::Intersect), "Intersect"),
                            "exclude" | "divide" => (boolean_op(&pa, &pb, BooleanOp::Xor), "Exclude"),
                            _ => (boolean_op(&pa, &pb, BooleanOp::Union), "Unite"),
                        };
                        let res_id = self.alloc_id("pf");
                        let mut st = a.style;
                        if mode == "outline" {
                            st.fill = None;
                            if st.stroke.is_none() {
                                st.stroke = Some([15, 23, 42, 255]);
                                st.stroke_width = 1.5;
                            }
                        }
                        self.engine.execute(EditorCommand::DeleteSelected);
                        self.engine.execute(EditorCommand::AddObject(SceneObject {
                            id: res_id,
                            name: format!("Pathfinder ({label})"),
                            kind: ObjectKind::Path(path),
                            style: st,
                            visible: true,
                            locked: false,
                            group_id: None,
                            powerclip_parent: None,
                        }));
                    }
                }
                Ok(self.snapshot_json())
            }
            "fit_text_to_path" => {
                let content = params.get("content").and_then(|v| v.as_str()).unwrap_or("VectorDraw Path Text").to_string();
                let font_size = params.get("font_size").and_then(|v| v.as_f64()).unwrap_or(24.0) as f32;
                if let Some(id) = self.engine.doc.selection.first().cloned() {
                    if let Some(base) = self.engine.doc.objects.get(&id).cloned() {
                        let path = base.kind.to_editable_path();
                        let new_id = self.alloc_id("pathtext");
                        self.engine.execute(EditorCommand::AddObject(SceneObject {
                            id: new_id,
                            name: "Path Text".into(),
                            kind: ObjectKind::PathText { content, font_size, path },
                            style: ObjectStyle { fill: Some([255, 255, 255, 255]), stroke: None, stroke_width: 0.0, ..Default::default() },
                            visible: true,
                            locked: false,
                            group_id: None,
                            powerclip_parent: None,
                        }));
                    }
                }
                Ok(self.snapshot_json())
            }
            "knife_split" => {
                let vertical = params.get("vertical").and_then(|v| v.as_bool()).unwrap_or(true);
                if let Some(id) = self.engine.doc.selection.first().cloned() {
                    if let Some(base) = self.engine.doc.objects.get(&id).cloned() {
                        let (p1, p2) = knife_split_path(&base.kind.to_editable_path(), vertical);
                        self.engine.execute(EditorCommand::DeleteSelected);
                        let id1 = self.alloc_id("cut");
                        let id2 = self.alloc_id("cut");
                        self.engine.execute(EditorCommand::AddObject(SceneObject {
                            id: id1,
                            name: format!("{} Half A", base.name),
                            kind: ObjectKind::Path(p1),
                            style: base.style.clone(),
                            visible: true,
                            locked: false,
                            group_id: None,
                            powerclip_parent: None,
                        }));
                        self.engine.execute(EditorCommand::AddObject(SceneObject {
                            id: id2,
                            name: format!("{} Half B", base.name),
                            kind: ObjectKind::Path(p2),
                            style: base.style,
                            visible: true,
                            locked: false,
                            group_id: None,
                            powerclip_parent: None,
                        }));
                    }
                }
                Ok(self.snapshot_json())
            }
            "node_edit" => {
                let op = params.get("op").and_then(|v| v.as_str()).unwrap_or("move_anchor");
                let object_id = params.get("object_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let idx = params.get("node_idx").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                let x = params.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                let y = params.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                match op {
                    "move_anchor" => self.engine.execute(EditorCommand::MoveNodeAnchor { object_id, node_idx: idx, pos: [x, y] }),
                    "move_in" => self.engine.execute(EditorCommand::MoveNodeHandle { object_id, node_idx: idx, side: HandleSide::In, pos: [x, y] }),
                    "move_out" => self.engine.execute(EditorCommand::MoveNodeHandle { object_id, node_idx: idx, side: HandleSide::Out, pos: [x, y] }),
                    "insert" => {
                        if let Some(obj) = self.engine.doc.objects.get_mut(&object_id) {
                            if let ObjectKind::Path(p) = &mut obj.kind { insert_node_at_t(p, idx, 0.5); }
                        }
                    }
                    "delete" => {
                        if let Some(obj) = self.engine.doc.objects.get_mut(&object_id) {
                            if let ObjectKind::Path(p) = &mut obj.kind { delete_node(p, idx); }
                        }
                    }
                    "cycle_type" => {
                        if let Some(obj) = self.engine.doc.objects.get_mut(&object_id) {
                            if let ObjectKind::Path(p) = &mut obj.kind { cycle_node_type(p, idx); }
                        }
                    }
                    _ => {}
                }
                Ok(self.snapshot_json())
            }
            "convert_to_curves" => {
                self.engine.execute(EditorCommand::ConvertSelectedToCurves);
                Ok(self.snapshot_json())
            }
            "align" => {
                let mode = match params.get("mode").and_then(|v| v.as_str()).unwrap_or("left") {
                    "center_x" => AlignMode::CenterX,
                    "right" => AlignMode::Right,
                    "top" => AlignMode::Top,
                    "center_y" => AlignMode::CenterY,
                    "bottom" => AlignMode::Bottom,
                    _ => AlignMode::Left,
                };
                self.engine.execute(EditorCommand::AlignSelected(mode));
                Ok(self.snapshot_json())
            }
            "distribute" => {
                let horiz = params.get("axis").and_then(|v| v.as_str()).unwrap_or("h") == "h";
                distribute_selection(&mut self.engine.doc, horiz);
                Ok(self.snapshot_json())
            }
            "shaping" => {
                if self.engine.doc.selection.len() >= 2 {
                    let mode = match params.get("mode").and_then(|v| v.as_str()).unwrap_or("weld") {
                        "trim" => ShapingMode::Trim,
                        "intersect" => ShapingMode::Intersect,
                        "simplify" => ShapingMode::Simplify,
                        "front_minus_back" => ShapingMode::FrontMinusBack,
                        "back_minus_front" => ShapingMode::BackMinusFront,
                        "boundary" => ShapingMode::CreateBoundary,
                        _ => ShapingMode::Weld,
                    };
                    let id_a = self.engine.doc.selection[0].clone();
                    let id_b = self.engine.doc.selection[1].clone();
                    if let (Some(a), Some(b)) = (
                        self.engine.doc.objects.get(&id_a).cloned(),
                        self.engine.doc.objects.get(&id_b).cloned(),
                    ) {
                        let path = apply_shaping(&a.kind.to_editable_path(), &b.kind.to_editable_path(), mode);
                        let res_id = self.alloc_id("shape");
                        self.engine.execute(EditorCommand::DeleteSelected);
                        self.engine.execute(EditorCommand::AddObject(SceneObject {
                            id: res_id,
                            name: format!("Shaped ({mode:?})"),
                            kind: ObjectKind::Path(path),
                            style: a.style,
                            visible: true,
                            locked: false,
                            group_id: None,
                            powerclip_parent: None,
                        }));
                    }
                }
                Ok(self.snapshot_json())
            }
            "effect_contour" => {
                let steps = params.get("steps").and_then(|v| v.as_u64()).unwrap_or(4) as usize;
                let offset = params.get("offset").and_then(|v| v.as_f64()).unwrap_or(10.0) as f32;
                if let Some(id) = self.engine.doc.selection.first().cloned() {
                    if let Some(base) = self.engine.doc.objects.get(&id).cloned() {
                        let prefix = self.alloc_id("ctr");
                        for item in generate_contour(&base, steps, offset, None, &prefix) {
                            self.engine.execute(EditorCommand::AddObject(item));
                        }
                    }
                }
                Ok(self.snapshot_json())
            }
            "effect_blend" => {
                let steps = params.get("steps").and_then(|v| v.as_u64()).unwrap_or(6) as usize;
                if self.engine.doc.selection.len() >= 2 {
                    let a = self.engine.doc.objects.get(&self.engine.doc.selection[0]).cloned();
                    let b = self.engine.doc.objects.get(&self.engine.doc.selection[1]).cloned();
                    if let (Some(a), Some(b)) = (a, b) {
                        let prefix = self.alloc_id("bld");
                        for item in generate_blend(&a, &b, steps, &prefix) {
                            self.engine.execute(EditorCommand::AddObject(item));
                        }
                    }
                }
                Ok(self.snapshot_json())
            }
            "effect_extrude" => {
                let dx = params.get("dx").and_then(|v| v.as_f64()).unwrap_or(28.0) as f32;
                let dy = params.get("dy").and_then(|v| v.as_f64()).unwrap_or(24.0) as f32;
                if let Some(id) = self.engine.doc.selection.first().cloned() {
                    if let Some(base) = self.engine.doc.objects.get(&id).cloned() {
                        let prefix = self.alloc_id("ext");
                        for item in generate_extrude(&base, dx, dy, &prefix) {
                            self.engine.execute(EditorCommand::AddObject(item));
                        }
                    }
                }
                Ok(self.snapshot_json())
            }
            "effect_envelope_perspective" => {
                if let Some(id) = self.engine.doc.selection.first().cloned() {
                    if let Some(base) = self.engine.doc.objects.get(&id).cloned() {
                        let p = base.kind.to_editable_path();
                        let [x0, y0, x1, y1] = p.bounds();
                        let inset = (x1 - x0) * 0.14;
                        let warped = apply_envelope_quad(&p, [[x0 + inset, y0], [x1 - inset, y0], [x1, y1], [x0, y1]]);
                        let res_id = self.alloc_id("env");
                        self.engine.execute(EditorCommand::DeleteSelected);
                        self.engine.execute(EditorCommand::AddObject(SceneObject {
                            id: res_id,
                            name: format!("{} (Envelope)", base.name),
                            kind: ObjectKind::Path(warped),
                            style: base.style,
                            visible: true,
                            locked: false,
                            group_id: None,
                            powerclip_parent: None,
                        }));
                    }
                }
                Ok(self.snapshot_json())
            }
            "set_page_setup" => {
                if let Some(preset) = params.get("preset").and_then(|v| v.as_str()) {
                    let (w, h, u) = match preset {
                        "a4" => (794.0, 1123.0, Unit::Mm),
                        "a4_landscape" => (1123.0, 794.0, Unit::Mm),
                        "business_card" => (340.0, 204.0, Unit::Mm),
                        "1080p" => (1920.0, 1080.0, Unit::Px),
                        _ => (960.0, 540.0, Unit::Px),
                    };
                    self.engine.doc.width = w;
                    self.engine.doc.height = h;
                    self.engine.doc.unit = u;
                }
                if params.get("flip_orientation").and_then(|v| v.as_bool()) == Some(true) {
                    std::mem::swap(&mut self.engine.doc.width, &mut self.engine.doc.height);
                }
                if let Some(b) = params.get("bleed").and_then(|v| v.as_f64()) {
                    self.engine.doc.bleed = b.max(0.0) as f32;
                }
                Ok(self.snapshot_json())
            }
            "add_guideline" => {
                let vertical = params.get("vertical").and_then(|v| v.as_bool()).unwrap_or(true);
                let coord = params.get("coord").and_then(|v| v.as_f64()).unwrap_or(480.0) as f32;
                self.engine.doc.guidelines.push(Guideline { vertical, coord });
                Ok(self.snapshot_json())
            }
            "add_page" => {
                self.sync_active_page();
                let idx = self.pages.len() + 1;
                let mut doc = EditorDocument::default();
                doc.width = self.engine.doc.width;
                doc.height = self.engine.doc.height;
                doc.unit = self.engine.doc.unit;
                doc.bleed = self.engine.doc.bleed;
                doc.title = format!("Page {idx}");
                self.pages.push(PageSlot { id: format!("page_{idx}"), name: format!("Page {idx}"), doc: doc.clone() });
                self.active_page = self.pages.len() - 1;
                self.engine = EditorEngine::new(doc);
                Ok(self.snapshot_json())
            }
            "switch_page" => {
                let idx = params.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                if idx < self.pages.len() {
                    self.sync_active_page();
                    self.active_page = idx;
                    self.engine = EditorEngine::new(self.pages[idx].doc.clone());
                }
                Ok(self.snapshot_json())
            }
            "save_vdraw" => {
                self.sync_active_page();
                Ok(json!({ "vdraw": serde_json::to_value(&self.pages).map_err(|e| e.to_string())? }))
            }
            "load_vdraw" => {
                let pages: Vec<PageSlot> = serde_json::from_value(params.get("pages").cloned().unwrap_or(Value::Null))
                    .map_err(|e| format!("invalid .vdraw file: {e}"))?;
                if !pages.is_empty() {
                    self.pages = pages;
                    self.active_page = 0;
                    self.engine = EditorEngine::new(self.pages[0].doc.clone());
                }
                Ok(self.snapshot_json())
            }
            "export_svg" => Ok(json!({ "svg": self.engine.export_svg() })),
            "export_eps" => Ok(json!({ "eps": export_eps_string(&self.engine.doc) })),
            "export_vectorfilm" => Ok(serde_json::to_value(self.engine.export_vectorfilm_project())
                .map_err(|e| e.to_string())?),
            "export_pdf_base64" => {
                let cmyk = params.get("cmyk").and_then(|v| v.as_bool()).unwrap_or(true);
                let pdf = export_pdf_bytes(&self.engine.doc, cmyk);
                Ok(json!({
                    "bytes": pdf.len(),
                    "cmyk": cmyk,
                    "raw_ascii": String::from_utf8_lossy(&pdf),
                }))
            }
            other => Err(format!("unknown rpc method: {other}")),
        }
    }
}
