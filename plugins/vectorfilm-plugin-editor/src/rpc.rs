//! Unified JSON-RPC session dispatcher for thin outer applications (e.g. VectorDraw Studio).
//!
//! Outer shells (Web, Tauri, Electron, native GUI) hold ZERO geometry, boolean, color,
//! effect, or PDF logic—every operation dispatches directly into `EditorSession`.

use crate::color::{default_cmyk_palette, hex_to_rgba};
use crate::command::{EditorCommand, EditorEngine};
use crate::effects::{
    apply_envelope_quad, apply_shaping, generate_blend, generate_contour, generate_extrude,
    ShapingMode,
};
use crate::model::{EditorDocument, ObjectKind, ObjectStyle, SceneObject};
use crate::ops::AlignMode;
use crate::pdf_export::export_pdf_bytes;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Multi-page CorelDRAW-style workspace session wrapping `EditorEngine` per page.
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
        // Seed two editable showcase objects so the canvas opens alive
        eng.execute(EditorCommand::AddObject(SceneObject {
            id: "obj_1".into(),
            name: "Hero Card".into(),
            kind: ObjectKind::Rect {
                x: 170.0,
                y: 120.0,
                w: 260.0,
                h: 180.0,
                radius: 0.0,
            },
            style: ObjectStyle {
                fill: Some([59, 130, 246, 255]),
                stroke: Some([147, 197, 253, 255]),
                stroke_width: 2.0,
                opacity: 1.0,
            },
            visible: true,
            locked: false,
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
                opacity: 1.0,
            },
            visible: true,
            locked: false,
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

    /// Returns a full UI-ready state snapshot (pages, objects with SVG `d` + nodes, palette, history flags).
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
                json!({
                    "id": o.id,
                    "name": o.name,
                    "kind": o.kind,
                    "svg_d": path.to_svg_d(),
                    "path": path,
                    "bounds": o.kind.bounds(),
                    "style": o.style,
                    "visible": o.visible,
                    "locked": o.locked,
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
            "active_page": self.active_page,
            "pages": page_tabs,
            "selection": self.engine.doc.selection,
            "can_undo": self.engine.can_undo(),
            "can_redo": self.engine.can_redo(),
            "objects": objs,
            "palette": default_cmyk_palette(),
        })
    }

    /// Dispatches a JSON command from an outer UI shell and returns the updated state or export payload.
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
                self.engine.doc.selection = ids;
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
                        radius: 0.0,
                    },
                };

                self.engine.execute(EditorCommand::AddObject(SceneObject {
                    id: id.clone(),
                    name: format!("{} {}", kind_str.to_uppercase(), self.next_seq - 1),
                    kind,
                    style: ObjectStyle {
                        fill,
                        stroke,
                        stroke_width,
                        opacity: 1.0,
                    },
                    visible: true,
                    locked: false,
                }));
                Ok(self.snapshot_json())
            }
            "move_selected" => {
                let dx = params.get("dx").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                let dy = params.get("dy").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                self.engine.execute(EditorCommand::MoveSelected { dx, dy });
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
                        }
                        self.engine.execute(EditorCommand::SetStyle {
                            ids: vec![id],
                            style: st,
                        });
                    }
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
                        let path = apply_shaping(
                            &a.kind.to_editable_path(),
                            &b.kind.to_editable_path(),
                            mode,
                        );
                        let res_id = self.alloc_id("shape");
                        self.engine.execute(EditorCommand::DeleteSelected);
                        self.engine.execute(EditorCommand::AddObject(SceneObject {
                            id: res_id,
                            name: format!("Shaped ({mode:?})"),
                            kind: ObjectKind::Path(path),
                            style: a.style,
                            visible: true,
                            locked: false,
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
                        let warped = apply_envelope_quad(
                            &p,
                            [[x0 + inset, y0], [x1 - inset, y0], [x1, y1], [x0, y1]],
                        );
                        let res_id = self.alloc_id("env");
                        self.engine.execute(EditorCommand::DeleteSelected);
                        self.engine.execute(EditorCommand::AddObject(SceneObject {
                            id: res_id,
                            name: format!("{} (Envelope)", base.name),
                            kind: ObjectKind::Path(warped),
                            style: base.style,
                            visible: true,
                            locked: false,
                        }));
                    }
                }
                Ok(self.snapshot_json())
            }
            "add_page" => {
                self.sync_active_page();
                let idx = self.pages.len() + 1;
                let mut doc = EditorDocument::default();
                doc.width = 960.0;
                doc.height = 540.0;
                doc.title = format!("Page {idx}");
                self.pages.push(PageSlot {
                    id: format!("page_{idx}"),
                    name: format!("Page {idx}"),
                    doc: doc.clone(),
                });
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
            "export_svg" => Ok(json!({ "svg": self.engine.export_svg() })),
            "export_vectorfilm" => Ok(serde_json::to_value(self.engine.export_vectorfilm_project())
                .map_err(|e| e.to_string())?),
            "export_pdf_base64" => {
                let cmyk = params.get("cmyk").and_then(|v| v.as_bool()).unwrap_or(true);
                let pdf = export_pdf_bytes(&self.engine.doc, cmyk);
                Ok(json!({
                    "bytes": pdf.len(),
                    "cmyk": cmyk,
                    "header": String::from_utf8_lossy(&pdf[..8.min(pdf.len())]),
                    "raw_ascii": String::from_utf8_lossy(&pdf),
                }))
            }
            other => Err(format!("unknown rpc method: {other}")),
        }
    }
}
