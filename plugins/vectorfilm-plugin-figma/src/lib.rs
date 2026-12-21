//! Pure-Rust Figma REST / JSON node tree bridge plugin for VectorFilm.
//!
//! Converts Figma document JSON (`DOCUMENT` -> `CANVAS` -> `FRAME` / `GROUP` /
//! `RECTANGLE` / `ELLIPSE` / `VECTOR` / `TEXT` / `COMPONENT` / `INSTANCE`)
//! into native `vectorfilm_core::Project` symbols and layers, and supports
//! exporting a VectorFilm `Project` back into a Figma-compatible node tree JSON.

use serde_json::Value;
use std::collections::HashMap;
use thiserror::Error;
use vectorfilm_core::plugin::{FormatImportOutput, FormatPlugin};
use vectorfilm_core::vector::{
    LoopMode, SymbolInstance, SymbolPart, SymbolPlayMode, VectorFill, VectorShape, VectorStroke,
    VectorSymbol,
};
use vectorfilm_core::{
    Anchor, Animated, BlendMode, Camera, Canvas, Layer, Project, Shot, TextAlign, TextStyle,
    Transform, Visibility,
};

#[derive(Debug, Error)]
pub enum FigmaPluginError {
    #[error("invalid figma json: {0}")]
    InvalidJson(#[from] serde_json::Error),
    #[error("missing root node or document in figma json")]
    MissingDocument,
}

pub struct FigmaFormatPlugin;

impl FormatPlugin for FigmaFormatPlugin {
    fn id(&self) -> &'static str {
        "figma"
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["figma.json", "fig.json"]
    }

    fn can_import(&self) -> bool {
        true
    }

    fn can_export(&self) -> bool {
        true
    }

    fn import_bytes(&self, bytes: &[u8], name: &str) -> Result<FormatImportOutput, String> {
        let project = import_figma_bytes(bytes, name).map_err(|e| e.to_string())?;
        let summary = serde_json::json!({
            "project": project.project,
            "width": project.canvas.width,
            "height": project.canvas.height,
            "symbols": project.symbols.len(),
            "layers": project.shots.first().map(|s| s.layers.len()).unwrap_or(0),
        });
        Ok(FormatImportOutput {
            project,
            media: Vec::new(),
            summary,
        })
    }

    fn export_bytes(&self, project: &Project, _fps: f32) -> Result<Vec<u8>, String> {
        export_figma_bytes(project).map_err(|e| e.to_string())
    }
}

fn f32_val(v: Option<&Value>, fallback: f32) -> f32 {
    v.and_then(|x| x.as_f64()).map(|x| x as f32).unwrap_or(fallback)
}

fn parse_figma_rgba(paint: &Value) -> Option<[u8; 4]> {
    if paint.get("visible").and_then(|v| v.as_bool()) == Some(false) {
        return None;
    }
    let color = paint.get("color")?;
    let r = (f32_val(color.get("r"), 1.0) * 255.0).clamp(0.0, 255.0).round() as u8;
    let g = (f32_val(color.get("g"), 1.0) * 255.0).clamp(0.0, 255.0).round() as u8;
    let b = (f32_val(color.get("b"), 1.0) * 255.0).clamp(0.0, 255.0).round() as u8;
    let a_color = f32_val(color.get("a"), 1.0);
    let a_paint = f32_val(paint.get("opacity"), 1.0);
    let a = (a_color * a_paint * 255.0).clamp(0.0, 255.0).round() as u8;
    Some([r, g, b, a])
}

fn first_fill_rgba(node: &Value) -> Option<[u8; 4]> {
    let fills = node.get("fills").and_then(|v| v.as_array())?;
    for f in fills {
        if let Some(rgba) = parse_figma_rgba(f) {
            return Some(rgba);
        }
    }
    None
}

fn first_stroke(node: &Value) -> Option<VectorStroke> {
    let strokes = node.get("strokes").and_then(|v| v.as_array())?;
    let width = f32_val(node.get("strokeWeight"), 1.0).max(0.5);
    for s in strokes {
        if let Some(rgba) = parse_figma_rgba(s) {
            return Some(VectorStroke {
                color: Animated::Static(rgba),
                width: Animated::Static(width),
                trim_start: Animated::Static(0.0),
                trim_end: Animated::Static(1.0),
                trim_offset: Animated::Static(0.0),
                taper_start: 0.0,
                taper_end: 0.0,
            });
        }
    }
    None
}

fn parse_bbox(node: &Value) -> (f32, f32, f32, f32) {
    let bb = node.get("absoluteBoundingBox");
    let x = f32_val(bb.and_then(|b| b.get("x")), 0.0);
    let y = f32_val(bb.and_then(|b| b.get("y")), 0.0);
    let w = f32_val(bb.and_then(|b| b.get("width")), 100.0).max(1.0);
    let h = f32_val(bb.and_then(|b| b.get("height")), 100.0).max(1.0);
    (x, y, w, h)
}

fn ellipse_svg_d(cx: f32, cy: f32, rx: f32, ry: f32) -> String {
    let kx = rx * 0.5522848;
    let ky = ry * 0.5522848;
    format!(
        "M {:.2} {:.2} C {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} C {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} C {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} C {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} Z",
        cx + rx, cy,
        cx + rx, cy + ky, cx + kx, cy + ry, cx, cy + ry,
        cx - kx, cy + ry, cx - rx, cy + ky, cx - rx, cy,
        cx - rx, cy - ky, cx - kx, cy - ry, cx, cy - ry,
        cx + kx, cy - ry, cx + rx, cy - ky, cx + rx, cy
    )
}

fn make_base_layer(id: String, x: f32, y: f32, opacity: f32) -> Layer {
    Layer {
        id,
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
            position: Animated::Static([x, y]),
            scale: Animated::Static([1.0, 1.0]),
            rotation: Animated::Static(0.0),
            opacity: Animated::Static(opacity),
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
    }
}

fn collect_figma_nodes(
    node: &Value,
    origin_x: f32,
    origin_y: f32,
    symbols: &mut Vec<VectorSymbol>,
    layers: &mut Vec<Layer>,
    counter: &mut usize,
) {
    if node.get("visible").and_then(|v| v.as_bool()) == Some(false) {
        return;
    }
    let node_type = node.get("type").and_then(|v| v.as_str()).unwrap_or("");
    let raw_name = node
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("node");
    let opacity = f32_val(node.get("opacity"), 1.0).clamp(0.0, 1.0);
    let (bx, by, bw, bh) = parse_bbox(node);
    let rx = bx - origin_x;
    let ry = by - origin_y;

    match node_type {
        "RECTANGLE" | "ELLIPSE" | "VECTOR" | "STAR" | "REGULAR_POLYGON" => {
            *counter += 1;
            let idx = *counter;
            let sym_id = format!("figma_sym_{idx}");
            let fill = first_fill_rgba(node).map(|rgba| VectorFill::Solid {
                color: Animated::Static(rgba),
            });
            let stroke = first_stroke(node);

            let path_d = match node_type {
                "ELLIPSE" => ellipse_svg_d(bw * 0.5, bh * 0.5, bw * 0.5, bh * 0.5),
                "VECTOR" => node
                    .get("fillGeometry")
                    .and_then(|g| g.as_array())
                    .and_then(|a| a.first())
                    .and_then(|item| item.get("path"))
                    .and_then(|p| p.as_str())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| format!("M 0 0 H {bw:.1} V {bh:.1} H 0 Z")),
                _ => format!("M 0 0 H {bw:.1} V {bh:.1} H 0 Z"),
            };

            symbols.push(VectorSymbol {
                id: sym_id.clone(),
                duration: 5.0,
                parts: vec![SymbolPart {
                    id: format!("part_{idx}"),
                    offset: [0.0, 0.0],
                    shape: VectorShape {
                        d: Some(path_d),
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

            let mut layer = make_base_layer(format!("{raw_name}_{idx}"), rx, ry, opacity);
            layer.symbol_instance = Some(SymbolInstance {
                symbol: sym_id,
                color_overrides: HashMap::new(),
                slots: HashMap::new(),
                time_offset: 0.0,
                speed: 1.0,
                play_mode: SymbolPlayMode::SingleFrame,
                frame_time: None,
            });
            layers.push(layer);
        }
        "TEXT" => {
            *counter += 1;
            let idx = *counter;
            let content = node
                .get("characters")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let font_size = f32_val(
                node.get("style").and_then(|s| s.get("fontSize")),
                24.0,
            )
            .max(6.0);
            let color = first_fill_rgba(node).unwrap_or([255, 255, 255, 255]);
            let mut layer = make_base_layer(format!("{raw_name}_{idx}"), rx, ry, opacity);
            layer.text = Some(TextStyle {
                content,
                font_size,
                color,
                align: TextAlign::Left,
                max_width: Some(bw),
                ..Default::default()
            });
            layers.push(layer);
        }
        _ => {
            if let Some(children) = node.get("children").and_then(|v| v.as_array()) {
                for ch in children {
                    collect_figma_nodes(ch, origin_x, origin_y, symbols, layers, counter);
                }
            }
        }
    }
}

/// Imports a Figma REST API / JSON document buffer into a native VectorFilm `Project`.
pub fn import_figma_bytes(bytes: &[u8], name: &str) -> Result<Project, FigmaPluginError> {
    let root: Value = serde_json::from_slice(bytes)?;
    let doc = root.get("document").unwrap_or(&root);
    if !doc.is_object() {
        return Err(FigmaPluginError::MissingDocument);
    }

    let top_frame = doc
        .get("children")
        .and_then(|c| c.as_array())
        .and_then(|pages| pages.first())
        .and_then(|page| {
            page.get("children")
                .and_then(|c| c.as_array())
                .and_then(|nodes| nodes.first())
                .or(Some(page))
        })
        .unwrap_or(doc);

    let (origin_x, origin_y, frame_w, frame_h) = parse_bbox(top_frame);
    let bg = first_fill_rgba(top_frame).unwrap_or([15, 23, 42, 255]);

    let mut symbols = Vec::new();
    let mut layers = Vec::new();
    let mut counter = 0usize;
    collect_figma_nodes(top_frame, origin_x, origin_y, &mut symbols, &mut layers, &mut counter);

    Ok(Project {
        schema: "vectorfilm.scene/v1".to_string(),
        project: name.to_string(),
        duration: 5.0,
        canvas: Canvas {
            width: frame_w.round().max(16.0) as u32,
            height: frame_h.round().max(16.0) as u32,
            background: bg,
        },
        assets: Vec::new(),
        audio: Vec::new(),
        symbols,
        glyph_fonts: HashMap::new(),
        state_machines: Vec::new(),
        data_bindings: Vec::new(),
        tracks: Vec::new(),
        shots: vec![Shot {
            id: "figma_frame_1".to_string(),
            start: 0.0,
            duration: 5.0,
            background: Some(bg),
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
    })
}

fn static_or_first_pos(anim: &Animated<[f32; 2]>) -> [f32; 2] {
    match anim {
        Animated::Static(v) => *v,
        Animated::Keyframes(k) => k.keyframes.first().map(|kf| kf.value).unwrap_or([0.0, 0.0]),
    }
}

/// Exports a VectorFilm `Project` into a Figma-compatible node tree JSON buffer.
pub fn export_figma_bytes(project: &Project) -> Result<Vec<u8>, FigmaPluginError> {
    let mut children = Vec::new();
    if let Some(shot) = project.shots.first() {
        for (i, layer) in shot.layers.iter().enumerate() {
            let [x, y] = static_or_first_pos(&layer.transform.position);
            if let Some(text) = &layer.text {
                children.push(serde_json::json!({
                    "id": format!("1:{}", i + 10),
                    "name": layer.id,
                    "type": "TEXT",
                    "characters": text.content,
                    "absoluteBoundingBox": { "x": x, "y": y, "width": text.max_width.unwrap_or(200.0), "height": text.font_size * 1.4 },
                    "style": { "fontSize": text.font_size },
                    "fills": [{
                        "type": "SOLID",
                        "color": {
                            "r": text.color[0] as f32 / 255.0,
                            "g": text.color[1] as f32 / 255.0,
                            "b": text.color[2] as f32 / 255.0,
                            "a": text.color[3] as f32 / 255.0
                        }
                    }]
                }));
            } else {
                children.push(serde_json::json!({
                    "id": format!("1:{}", i + 10),
                    "name": layer.id,
                    "type": "RECTANGLE",
                    "absoluteBoundingBox": { "x": x, "y": y, "width": 100.0, "height": 100.0 },
                    "fills": [{ "type": "SOLID", "color": { "r": 0.25, "g": 0.55, "b": 0.95, "a": 1.0 } }]
                }));
            }
        }
    }

    let doc = serde_json::json!({
        "name": project.project,
        "document": {
            "id": "0:0",
            "name": "Document",
            "type": "DOCUMENT",
            "children": [{
                "id": "0:1",
                "name": "Page 1",
                "type": "CANVAS",
                "children": [{
                    "id": "1:1",
                    "name": project.project,
                    "type": "FRAME",
                    "absoluteBoundingBox": {
                        "x": 0.0,
                        "y": 0.0,
                        "width": project.canvas.width as f32,
                        "height": project.canvas.height as f32
                    },
                    "fills": [{
                        "type": "SOLID",
                        "color": {
                            "r": project.canvas.background[0] as f32 / 255.0,
                            "g": project.canvas.background[1] as f32 / 255.0,
                            "b": project.canvas.background[2] as f32 / 255.0,
                            "a": project.canvas.background[3] as f32 / 255.0
                        }
                    }],
                    "children": children
                }]
            }]
        }
    });
    Ok(serde_json::to_vec_pretty(&doc)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_and_exports_figma_frame() {
        let sample = serde_json::json!({
            "name": "HeroBanner",
            "document": {
                "id": "0:0",
                "type": "DOCUMENT",
                "children": [{
                    "id": "0:1",
                    "type": "CANVAS",
                    "children": [{
                        "id": "1:1",
                        "name": "Card",
                        "type": "FRAME",
                        "absoluteBoundingBox": { "x": 100.0, "y": 50.0, "width": 800.0, "height": 450.0 },
                        "fills": [{ "type": "SOLID", "color": { "r": 0.06, "g": 0.09, "b": 0.16, "a": 1.0 } }],
                        "children": [
                            {
                                "id": "1:2",
                                "name": "Badge",
                                "type": "RECTANGLE",
                                "cornerRadius": 12.0,
                                "absoluteBoundingBox": { "x": 140.0, "y": 90.0, "width": 160.0, "height": 48.0 },
                                "fills": [{ "type": "SOLID", "color": { "r": 0.2, "g": 0.5, "b": 1.0, "a": 1.0 } }]
                            },
                            {
                                "id": "1:3",
                                "name": "Avatar",
                                "type": "ELLIPSE",
                                "absoluteBoundingBox": { "x": 340.0, "y": 90.0, "width": 64.0, "height": 64.0 },
                                "fills": [{ "type": "SOLID", "color": { "r": 1.0, "g": 0.4, "b": 0.4, "a": 1.0 } }]
                            },
                            {
                                "id": "1:4",
                                "name": "Headline",
                                "type": "TEXT",
                                "characters": "VectorFilm Figma Bridge",
                                "absoluteBoundingBox": { "x": 140.0, "y": 180.0, "width": 420.0, "height": 40.0 },
                                "style": { "fontSize": 32.0 },
                                "fills": [{ "type": "SOLID", "color": { "r": 1.0, "g": 1.0, "b": 1.0, "a": 1.0 } }]
                            }
                        ]
                    }]
                }]
            }
        });

        let plugin = FigmaFormatPlugin;
        let out = plugin
            .import_bytes(&serde_json::to_vec(&sample).unwrap(), "hero_banner")
            .expect("figma import");
        assert_eq!(out.project.canvas.width, 800);
        assert_eq!(out.project.canvas.height, 450);
        assert_eq!(out.project.symbols.len(), 2);
        assert_eq!(out.project.shots[0].layers.len(), 3);
        assert_eq!(
            static_or_first_pos(&out.project.shots[0].layers[0].transform.position),
            [40.0, 40.0]
        );
        assert_eq!(
            out.project.shots[0].layers[2].text.as_ref().unwrap().content,
            "VectorFilm Figma Bridge"
        );

        let exported = plugin.export_bytes(&out.project, 24.0).expect("figma export");
        let reimported = plugin
            .import_bytes(&exported, "hero_banner_roundtrip")
            .expect("figma roundtrip");
        assert_eq!(reimported.project.shots[0].layers.len(), 3);
    }
}
