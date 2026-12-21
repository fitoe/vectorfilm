//! Atomic Command Pattern, Unlimited Undo/Redo History, and SVG / VectorFilm Export.

use crate::model::{EditorDocument, ObjectKind, ObjectStyle, SceneObject};
use crate::ops::{align_selection, boolean_op, move_node_anchor, move_node_handle, AlignMode, BooleanOp, HandleSide};
use std::collections::HashMap;
use vectorfilm_core::vector::{
    LoopMode, SymbolInstance, SymbolPart, SymbolPlayMode, VectorFill, VectorShape, VectorStroke,
    VectorSymbol,
};
use vectorfilm_core::{
    Anchor, Animated, BlendMode, Camera, Canvas, Layer, Project, Shot, TextAlign, TextStyle,
    Transform, Visibility,
};

/// Reversible command executed against `EditorEngine`.
#[derive(Debug, Clone)]
pub enum EditorCommand {
    AddObject(SceneObject),
    DeleteSelected,
    MoveSelected { dx: f32, dy: f32 },
    SetStyle { ids: Vec<String>, style: ObjectStyle },
    ConvertSelectedToCurves,
    MoveNodeAnchor { object_id: String, node_idx: usize, pos: [f32; 2] },
    MoveNodeHandle { object_id: String, node_idx: usize, side: HandleSide, pos: [f32; 2] },
    AlignSelected(AlignMode),
    ApplyBoolean { op: BooleanOp, result_id: String },
}

/// Stateful headless vector editor engine with snapshot-backed unlimited Undo/Redo.
#[derive(Debug, Clone)]
pub struct EditorEngine {
    pub doc: EditorDocument,
    undo_stack: Vec<EditorDocument>,
    redo_stack: Vec<EditorDocument>,
    max_history: usize,
}

impl Default for EditorEngine {
    fn default() -> Self {
        Self::new(EditorDocument::default())
    }
}

impl EditorEngine {
    pub fn new(doc: EditorDocument) -> Self {
        Self {
            doc,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            max_history: 200,
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn execute(&mut self, cmd: EditorCommand) {
        self.undo_stack.push(self.doc.clone());
        if self.undo_stack.len() > self.max_history {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();

        match cmd {
            EditorCommand::AddObject(obj) => {
                let id = obj.id.clone();
                self.doc.objects.insert(id.clone(), obj);
                if !self.doc.order.contains(&id) {
                    self.doc.order.push(id.clone());
                }
                self.doc.selection = vec![id];
            }
            EditorCommand::DeleteSelected => {
                let to_del = std::mem::take(&mut self.doc.selection);
                for id in &to_del {
                    self.doc.objects.remove(id);
                }
                self.doc.order.retain(|id| !to_del.contains(id));
            }
            EditorCommand::MoveSelected { dx, dy } => {
                for id in &self.doc.selection {
                    if let Some(obj) = self.doc.objects.get_mut(id) {
                        if !obj.locked {
                            obj.kind.translate(dx, dy);
                        }
                    }
                }
            }
            EditorCommand::SetStyle { ids, style } => {
                for id in ids {
                    if let Some(obj) = self.doc.objects.get_mut(&id) {
                        obj.style = style.clone();
                    }
                }
            }
            EditorCommand::ConvertSelectedToCurves => {
                for id in &self.doc.selection {
                    if let Some(obj) = self.doc.objects.get_mut(id) {
                        let path = obj.kind.to_editable_path();
                        obj.kind = ObjectKind::Path(path);
                    }
                }
            }
            EditorCommand::MoveNodeAnchor {
                object_id,
                node_idx,
                pos,
            } => {
                if let Some(obj) = self.doc.objects.get_mut(&object_id) {
                    if let ObjectKind::Path(p) = &mut obj.kind {
                        move_node_anchor(p, node_idx, pos);
                    }
                }
            }
            EditorCommand::MoveNodeHandle {
                object_id,
                node_idx,
                side,
                pos,
            } => {
                if let Some(obj) = self.doc.objects.get_mut(&object_id) {
                    if let ObjectKind::Path(p) = &mut obj.kind {
                        move_node_handle(p, node_idx, side, pos);
                    }
                }
            }
            EditorCommand::AlignSelected(mode) => {
                align_selection(&mut self.doc, mode);
            }
            EditorCommand::ApplyBoolean { op, result_id } => {
                if self.doc.selection.len() >= 2 {
                    let id_a = self.doc.selection[0].clone();
                    let id_b = self.doc.selection[1].clone();
                    if let (Some(a), Some(b)) =
                        (self.doc.objects.get(&id_a), self.doc.objects.get(&id_b))
                    {
                        let style = a.style.clone();
                        let res_path = boolean_op(
                            &a.kind.to_editable_path(),
                            &b.kind.to_editable_path(),
                            op,
                        );
                        self.doc.objects.remove(&id_a);
                        self.doc.objects.remove(&id_b);
                        self.doc.order.retain(|x| x != &id_a && x != &id_b);
                        self.doc.objects.insert(
                            result_id.clone(),
                            SceneObject {
                                id: result_id.clone(),
                                name: format!("Boolean_{result_id}"),
                                kind: ObjectKind::Path(res_path),
                                style,
                                visible: true,
                                locked: false,
                                group_id: None,
                                powerclip_parent: None,
                            },
                        );
                        self.doc.order.push(result_id.clone());
                        self.doc.selection = vec![result_id];
                    }
                }
            }
        }
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            let current = std::mem::replace(&mut self.doc, prev);
            self.redo_stack.push(current);
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            let current = std::mem::replace(&mut self.doc, next);
            self.undo_stack.push(current);
            true
        } else {
            false
        }
    }

    /// Exports the current vector document to clean standalone SVG markup.
    pub fn export_svg(&self) -> String {
        let mut s = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\">\n",
            self.doc.width, self.doc.height, self.doc.width, self.doc.height
        );
        for id in &self.doc.order {
            let Some(obj) = self.doc.objects.get(id) else {
                continue;
            };
            if !obj.visible {
                continue;
            }
            let fill = obj
                .style
                .fill
                .map(|c| format!("rgba({},{},{},{:.3})", c[0], c[1], c[2], c[3] as f32 / 255.0))
                .unwrap_or_else(|| "none".to_string());
            let stroke = obj
                .style
                .stroke
                .map(|c| format!("rgba({},{},{},{:.3})", c[0], c[1], c[2], c[3] as f32 / 255.0))
                .unwrap_or_else(|| "none".to_string());

            match &obj.kind {
                ObjectKind::Text {
                    x,
                    y,
                    content,
                    font_size,
                } => {
                    s.push_str(&format!(
                        "  <text id=\"{}\" x=\"{:.2}\" y=\"{:.2}\" font-size=\"{:.1}\" fill=\"{}\" opacity=\"{:.3}\">{}</text>\n",
                        obj.id, x, y, font_size, fill, obj.style.opacity, content
                    ));
                }
                _ => {
                    let d = obj.kind.to_editable_path().to_svg_d();
                    s.push_str(&format!(
                        "  <path id=\"{}\" d=\"{}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"{:.2}\" opacity=\"{:.3}\" />\n",
                        obj.id, d, fill, stroke, obj.style.stroke_width, obj.style.opacity
                    ));
                }
            }
        }
        s.push_str("</svg>\n");
        s
    }

    /// Converts the current vector design directly into a native `vectorfilm_core::Project`
    /// ready for 60fps animation, physics, or VF02 export.
    pub fn export_vectorfilm_project(&self) -> Project {
        let mut symbols = Vec::new();
        let mut layers = Vec::new();

        for id in &self.doc.order {
            let Some(obj) = self.doc.objects.get(id) else {
                continue;
            };
            if !obj.visible {
                continue;
            }
            let mut layer = Layer {
                id: obj.id.clone(),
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
                vector_shape: None,
                symbol_instance: None,
                follow_path: None,
                clip_mask_d: None,
                is_mask: false,
                masked_by: None,
                filters: Vec::new(),
                screen_space: false,
                asset: String::new(),
                text: None,
                particles: None,
                clip_rect: None,
                anchor: Anchor::TopLeft,
                behaviors: Vec::new(),
                transform: Transform {
                    position: Animated::Static([0.0, 0.0]),
                    scale: Animated::Static([1.0, 1.0]),
                    rotation: Animated::Static(0.0),
                    opacity: Animated::Static(obj.style.opacity),
                    z: Animated::Static(0.0),
                    rotation_x: Animated::Static(0.0),
                    rotation_y: Animated::Static(0.0),
                },
                visibility: Visibility { from: 0.0, to: 5.0 },
                blend_mode: BlendMode::Normal,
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
            };

            if let ObjectKind::Text {
                x,
                y,
                content,
                font_size,
            } = &obj.kind
            {
                layer.transform.position = Animated::Static([*x, *y]);
                layer.text = Some(TextStyle {
                    content: content.clone(),
                    font_size: *font_size,
                    color: obj.style.fill.unwrap_or([255, 255, 255, 255]),
                    align: TextAlign::Left,
                    ..Default::default()
                });
            } else {
                let sym_id = format!("editor_sym_{}", obj.id);
                let d = obj.kind.to_editable_path().to_svg_d();
                let fill = obj.style.fill.map(|c| VectorFill::Solid {
                    color: Animated::Static(c),
                });
                let stroke = obj.style.stroke.map(|c| VectorStroke {
                    color: Animated::Static(c),
                    width: Animated::Static(obj.style.stroke_width),
                    trim_start: Animated::Static(0.0),
                    trim_end: Animated::Static(1.0),
                    trim_offset: Animated::Static(0.0),
                    taper_start: 0.0,
                    taper_end: 0.0,
                });
                symbols.push(VectorSymbol {
                    id: sym_id.clone(),
                    duration: 5.0,
                    parts: vec![SymbolPart {
                        id: format!("part_{}", obj.id),
                        offset: [0.0, 0.0],
                        shape: VectorShape {
                            d: Some(d),
                            path_keyframes: Vec::new(),
                            fill,
                            stroke,
                            deforms: Vec::new(),
                            loop_mode: LoopMode::None,
                        },
                    }],
                    layers: Vec::new(),
                    default_slots: HashMap::new(),
                    glyph_runs: Vec::new(),
                });
                layer.symbol_instance = Some(SymbolInstance {
                    symbol: sym_id,
                    color_overrides: HashMap::new(),
                    slots: HashMap::new(),
                    time_offset: 0.0,
                    speed: 1.0,
                    play_mode: SymbolPlayMode::SingleFrame,
                    frame_time: None,
                });
            }
            layers.push(layer);
        }

        Project {
            schema: "vectorfilm.scene/v1".to_string(),
            project: self.doc.title.clone(),
            duration: 5.0,
            canvas: Canvas {
                width: self.doc.width.round().max(16.0) as u32,
                height: self.doc.height.round().max(16.0) as u32,
                background: [15, 23, 42, 255],
            },
            assets: Vec::new(),
            audio: Vec::new(),
            symbols,
            glyph_fonts: HashMap::new(),
            state_machines: Vec::new(),
            data_bindings: Vec::new(),
            tracks: Vec::new(),
            shots: vec![Shot {
                id: "artboard_1".to_string(),
                start: 0.0,
                duration: 5.0,
                background: Some([15, 23, 42, 255]),
                ground_y: None,
                transition_in: None,
                transition_out: None,
                camera: Camera::default(),
                skeletons: Vec::new(),
                physics_world: None,
                post_process: None,
                camera_shake: None,
                on_enter: Vec::new(),
                on_exit: Vec::new(),
                on_key: Vec::new(),
                on_event: Vec::new(),
                on_tick: Vec::new(),
                layers,
            }],
        }
    }
}
