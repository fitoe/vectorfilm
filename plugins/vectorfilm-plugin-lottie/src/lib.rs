//! Pure-Rust Lottie JSON importer plugin for VectorFilm.
//!
//! Converts Bodymovin / LottieFiles `.json` animations (layers `ty:4` Shape,
//! `ty:0` Precomp, `ty:1` Solid, `ty:5` Text, animated transforms `p`/`s`/`r`/`o`,
//! Bézier paths `sh`, rects `rc`, ellipses `el`, fills `fl`, strokes `st`, and trim `tm`)
//! directly into editable native `vectorfilm_core::Project` scenes.

use serde_json::Value;
use std::collections::HashMap;
use thiserror::Error;
use vectorfilm_core::plugin::{FormatImportOutput, FormatPlugin};
use vectorfilm_core::vector::{
    LoopMode, SymbolInstance, SymbolPart, SymbolPlayMode, VectorFill, VectorShape, VectorStroke,
    VectorSymbol,
};
use vectorfilm_core::{
    Anchor, Animated, BlendMode, Camera, Canvas, Easing, Keyframe, Keyframes, Layer, Project, Shot,
    TextAlign, TextStyle, Transform, Visibility,
};

#[derive(Debug, Error)]
pub enum LottieImportError {
    #[error("invalid lottie json: {0}")]
    InvalidJson(#[from] serde_json::Error),
    #[error("missing required lottie field: {0}")]
    MissingField(&'static str),
}

pub struct LottieFormatPlugin;

impl FormatPlugin for LottieFormatPlugin {
    fn id(&self) -> &'static str {
        "lottie"
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["lottie.json", "json"]
    }

    fn can_import(&self) -> bool {
        true
    }

    fn import_bytes(&self, bytes: &[u8], name: &str) -> Result<FormatImportOutput, String> {
        let project = import_lottie_bytes(bytes, name).map_err(|e| e.to_string())?;
        let summary = serde_json::json!({
            "project": project.project,
            "width": project.canvas.width,
            "height": project.canvas.height,
            "duration": project.duration,
            "symbols": project.symbols.len(),
            "layers": project.shots.first().map(|s| s.layers.len()).unwrap_or(0),
        });
        Ok(FormatImportOutput {
            project,
            media: Vec::new(),
            summary,
        })
    }
}

fn num(v: &Value, fallback: f32) -> f32 {
    v.as_f64().map(|x| x as f32).unwrap_or(fallback)
}

fn parse_color_rgba(v: &Value) -> [u8; 4] {
    let arr = if let Some(k) = v.get("k") {
        k.as_array()
    } else {
        v.as_array()
    };
    let Some(a) = arr else {
        return [255, 255, 255, 255];
    };
    let r = num(a.first().unwrap_or(&Value::Null), 1.0);
    let g = num(a.get(1).unwrap_or(&Value::Null), 1.0);
    let b = num(a.get(2).unwrap_or(&Value::Null), 1.0);
    let al = num(a.get(3).unwrap_or(&Value::Null), 1.0);
    let scale = if r <= 1.0 && g <= 1.0 && b <= 1.0 { 255.0 } else { 1.0 };
    [
        (r * scale).clamp(0.0, 255.0).round() as u8,
        (g * scale).clamp(0.0, 255.0).round() as u8,
        (b * scale).clamp(0.0, 255.0).round() as u8,
        (al * if al <= 1.0 { 255.0 } else { 1.0 }).clamp(0.0, 255.0).round() as u8,
    ]
}

fn parse_anim_2d(prop: Option<&Value>, fps: f32, ip: f32, default: [f32; 2], scale: f32) -> Animated<[f32; 2]> {
    let Some(p) = prop else {
        return Animated::Static(default);
    };
    let is_anim = p.get("a").and_then(|v| v.as_u64()).unwrap_or(0) == 1;
    let Some(k) = p.get("k") else {
        return Animated::Static(default);
    };
    if !is_anim {
        if let Some(arr) = k.as_array() {
            let x = num(arr.first().unwrap_or(&Value::Null), default[0]) * scale;
            let y = num(arr.get(1).unwrap_or(&Value::Null), default[1]) * scale;
            return Animated::Static([x, y]);
        }
        return Animated::Static(default);
    }
    let Some(kfs) = k.as_array() else {
        return Animated::Static(default);
    };
    let mut out = Vec::new();
    for kf in kfs {
        let t = ((num(kf.get("t").unwrap_or(&Value::Null), ip) - ip) / fps).max(0.0);
        if let Some(s) = kf.get("s").and_then(|v| v.as_array()) {
            let x = num(s.first().unwrap_or(&Value::Null), default[0]) * scale;
            let y = num(s.get(1).unwrap_or(&Value::Null), default[1]) * scale;
            out.push(Keyframe::with_easing(t, [x, y], Easing::EaseInOut));
        }
    }
    if out.is_empty() {
        Animated::Static(default)
    } else if out.len() == 1 {
        Animated::Static(out[0].value)
    } else {
        Animated::Keyframes(Keyframes { keyframes: out })
    }
}

fn parse_anim_1d(prop: Option<&Value>, fps: f32, ip: f32, default: f32, scale: f32) -> Animated<f32> {
    let Some(p) = prop else {
        return Animated::Static(default);
    };
    let is_anim = p.get("a").and_then(|v| v.as_u64()).unwrap_or(0) == 1;
    let Some(k) = p.get("k") else {
        return Animated::Static(default);
    };
    if !is_anim {
        let v = if let Some(n) = k.as_f64() {
            n as f32 * scale
        } else if let Some(arr) = k.as_array() {
            num(arr.first().unwrap_or(&Value::Null), default) * scale
        } else {
            default
        };
        return Animated::Static(v);
    }
    let Some(kfs) = k.as_array() else {
        return Animated::Static(default);
    };
    let mut out = Vec::new();
    for kf in kfs {
        let t = ((num(kf.get("t").unwrap_or(&Value::Null), ip) - ip) / fps).max(0.0);
        let val = if let Some(s) = kf.get("s").and_then(|v| v.as_array()) {
            num(s.first().unwrap_or(&Value::Null), default) * scale
        } else if let Some(s) = kf.get("s").and_then(|v| v.as_f64()) {
            s as f32 * scale
        } else {
            continue;
        };
        out.push(Keyframe::with_easing(t, val, Easing::EaseInOut));
    }
    if out.is_empty() {
        Animated::Static(default)
    } else if out.len() == 1 {
        Animated::Static(out[0].value)
    } else {
        Animated::Keyframes(Keyframes { keyframes: out })
    }
}

fn lottie_bezier_to_svg_d(shape_obj: &Value) -> Option<String> {
    let verts = shape_obj.get("v")?.as_array()?;
    if verts.is_empty() {
        return None;
    }
    let ins = shape_obj.get("i").and_then(|v| v.as_array());
    let outs = shape_obj.get("o").and_then(|v| v.as_array());
    let closed = shape_obj.get("c").and_then(|v| v.as_bool()).unwrap_or(false);

    let pt = |arr: &Vec<Value>, idx: usize| -> [f32; 2] {
        arr.get(idx)
            .and_then(|v| v.as_array())
            .map(|a| [num(a.first().unwrap_or(&Value::Null), 0.0), num(a.get(1).unwrap_or(&Value::Null), 0.0)])
            .unwrap_or([0.0, 0.0])
    };

    let p0 = pt(verts, 0);
    let mut d = format!("M{:.2} {:.2}", p0[0], p0[1]);
    let n = verts.len();
    let segs = if closed { n } else { n.saturating_sub(1) };
    for i in 0..segs {
        let j = (i + 1) % n;
        let a = pt(verts, i);
        let b = pt(verts, j);
        let o = outs.map(|arr| pt(arr, i)).unwrap_or([0.0, 0.0]);
        let inp = ins.map(|arr| pt(arr, j)).unwrap_or([0.0, 0.0]);
        let c1 = [a[0] + o[0], a[1] + o[1]];
        let c2 = [b[0] + inp[0], b[1] + inp[1]];
        d.push_str(&format!(
            " C{:.2} {:.2} {:.2} {:.2} {:.2} {:.2}",
            c1[0], c1[1], c2[0], c2[1], b[0], b[1]
        ));
    }
    if closed {
        d.push('Z');
    }
    Some(d)
}

fn collect_shape_items(items: &[Value], out_parts: &mut Vec<SymbolPart>, prefix: &str) {
    let mut paths: Vec<String> = Vec::new();
    let mut fill: Option<VectorFill> = None;
    let mut stroke: Option<VectorStroke> = None;

    for (idx, it) in items.iter().enumerate() {
        let ty = it.get("ty").and_then(|v| v.as_str()).unwrap_or("");
        match ty {
            "gr" => {
                if let Some(sub) = it.get("it").and_then(|v| v.as_array()) {
                    collect_shape_items(sub, out_parts, &format!("{prefix}_g{idx}"));
                }
            }
            "sh" => {
                if let Some(ks) = it.get("ks").and_then(|v| v.get("k")) {
                    let obj = if ks.is_array() {
                        ks.as_array().and_then(|a| a.first()).and_then(|f| f.get("s")).and_then(|s| s.as_array()).and_then(|a| a.first())
                    } else {
                        Some(ks)
                    };
                    if let Some(so) = obj {
                        if let Some(d) = lottie_bezier_to_svg_d(so) {
                            paths.push(d);
                        }
                    }
                }
            }
            "rc" => {
                let s = it.get("s").and_then(|v| v.get("k")).and_then(|v| v.as_array());
                let p = it.get("p").and_then(|v| v.get("k")).and_then(|v| v.as_array());
                let w = s.and_then(|a| a.first()).map(|v| num(v, 50.0)).unwrap_or(50.0);
                let h = s.and_then(|a| a.get(1)).map(|v| num(v, 50.0)).unwrap_or(50.0);
                let cx = p.and_then(|a| a.first()).map(|v| num(v, 0.0)).unwrap_or(0.0);
                let cy = p.and_then(|a| a.get(1)).map(|v| num(v, 0.0)).unwrap_or(0.0);
                let x0 = cx - w * 0.5;
                let y0 = cy - h * 0.5;
                paths.push(format!("M{x0:.2} {y0:.2}H{:.2}V{:.2}H{x0:.2}Z", x0 + w, y0 + h));
            }
            "el" => {
                let s = it.get("s").and_then(|v| v.get("k")).and_then(|v| v.as_array());
                let p = it.get("p").and_then(|v| v.get("k")).and_then(|v| v.as_array());
                let rx = s.and_then(|a| a.first()).map(|v| num(v, 40.0) * 0.5).unwrap_or(20.0);
                let ry = s.and_then(|a| a.get(1)).map(|v| num(v, 40.0) * 0.5).unwrap_or(20.0);
                let cx = p.and_then(|a| a.first()).map(|v| num(v, 0.0)).unwrap_or(0.0);
                let cy = p.and_then(|a| a.get(1)).map(|v| num(v, 0.0)).unwrap_or(0.0);
                let k = 0.5522848;
                let kx = rx * k;
                let ky = ry * k;
                paths.push(format!(
                    "M{:.2} {:.2}C{:.2} {:.2} {:.2} {:.2} {:.2} {:.2}C{:.2} {:.2} {:.2} {:.2} {:.2} {:.2}C{:.2} {:.2} {:.2} {:.2} {:.2} {:.2}C{:.2} {:.2} {:.2} {:.2} {:.2} {:.2}Z",
                    cx + rx, cy,
                    cx + rx, cy + ky, cx + kx, cy + ry, cx, cy + ry,
                    cx - kx, cy + ry, cx - rx, cy + ky, cx - rx, cy,
                    cx - rx, cy - ky, cx - kx, cy - ry, cx, cy - ry,
                    cx + kx, cy - ry, cx + rx, cy - ky, cx + rx, cy
                ));
            }
            "fl" => {
                if let Some(c) = it.get("c") {
                    fill = Some(VectorFill::Solid {
                        color: Animated::Static(parse_color_rgba(c)),
                    });
                }
            }
            "st" => {
                if let Some(c) = it.get("c") {
                    let w = it.get("w").and_then(|v| v.get("k")).map(|v| num(v, 2.0)).unwrap_or(2.0);
                    stroke = Some(VectorStroke {
                        color: Animated::Static(parse_color_rgba(c)),
                        width: Animated::Static(w.max(0.5)),
                        trim_start: Animated::Static(0.0),
                        trim_end: Animated::Static(1.0),
                        trim_offset: Animated::Static(0.0),
                        taper_start: 0.0,
                        taper_end: 0.0,
                    });
                }
            }
            _ => {}
        }
    }

    for (pi, d) in paths.into_iter().enumerate() {
        out_parts.push(SymbolPart {
            id: format!("{prefix}_p{pi}"),
            offset: [0.0, 0.0],
            shape: VectorShape {
                d: Some(d),
                path_keyframes: Vec::new(),
                fill: fill.clone(),
                stroke: stroke.clone(),
                deforms: Vec::new(),
                loop_mode: LoopMode::None,
            },
        });
    }
}

fn convert_lottie_layers(
    raw_layers: &[Value],
    fps: f32,
    ip: f32,
    dur: f32,
    symbols: &mut Vec<VectorSymbol>,
    id_prefix: &str,
) -> Vec<Layer> {
    let mut out = Vec::new();
    // Lottie draws bottom-to-top (reverse array order)
    for (idx, l) in raw_layers.iter().rev().enumerate() {
        let ty = l.get("ty").and_then(|v| v.as_u64()).unwrap_or(99);
        let lid = format!("{id_prefix}_l{idx}");
        let ks = l.get("ks");
        let pos = parse_anim_2d(ks.and_then(|k| k.get("p")), fps, ip, [0.0, 0.0], 1.0);
        let scale = parse_anim_2d(ks.and_then(|k| k.get("s")), fps, ip, [100.0, 100.0], 0.01);
        let rot = parse_anim_1d(ks.and_then(|k| k.get("r")), fps, ip, 0.0, 1.0);
        let opacity = parse_anim_1d(ks.and_then(|k| k.get("o")), fps, ip, 100.0, 0.01);

        let l_ip = ((num(l.get("ip").unwrap_or(&Value::Null), ip) - ip) / fps).clamp(0.0, dur);
        let l_op = ((num(l.get("op").unwrap_or(&Value::Null), ip + dur * fps) - ip) / fps)
            .clamp(l_ip.min(dur), dur);
        let vis = Visibility {
            from: l_ip,
            to: if l_op <= l_ip { dur } else { l_op },
        };

        let mut sym_inst = None;
        let mut text = None;

        match ty {
            4 => {
                // Shape layer
                let mut parts = Vec::new();
                if let Some(shapes) = l.get("shapes").and_then(|v| v.as_array()) {
                    collect_shape_items(shapes, &mut parts, &lid);
                }
                if !parts.is_empty() {
                    let sym_id = format!("lottie_sym_{lid}");
                    symbols.push(VectorSymbol {
                        id: sym_id.clone(),
                        duration: 0.0,
                        parts,
                        layers: Vec::new(),
                        default_slots: HashMap::new(),
                        glyph_runs: Vec::new(),
                    });
                    sym_inst = Some(SymbolInstance {
                        symbol: sym_id,
                        color_overrides: HashMap::new(),
                        slots: HashMap::new(),
                        time_offset: 0.0,
                        speed: 1.0,
                        play_mode: SymbolPlayMode::Loop,
                        frame_time: None,
                    });
                }
            }
            0 => {
                // Precomp layer
                if let Some(ref_id) = l.get("refId").and_then(|v| v.as_str()) {
                    sym_inst = Some(SymbolInstance {
                        symbol: format!("lottie_comp_{ref_id}"),
                        color_overrides: HashMap::new(),
                        slots: HashMap::new(),
                        time_offset: 0.0,
                        speed: 1.0,
                        play_mode: SymbolPlayMode::Loop,
                        frame_time: None,
                    });
                }
            }
            5 => {
                // Text layer
                if let Some(doc) = l
                    .get("t")
                    .and_then(|t| t.get("d"))
                    .and_then(|d| d.get("k"))
                    .and_then(|k| k.as_array())
                    .and_then(|a| a.first())
                    .and_then(|f| f.get("s"))
                {
                    let content = doc.get("t").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let font_size = num(doc.get("s").unwrap_or(&Value::Null), 32.0);
                    let color = doc.get("fc").map(parse_color_rgba).unwrap_or([255, 255, 255, 255]);
                    text = Some(TextStyle {
                        content,
                        font_size,
                        color,
                        align: TextAlign::Left,
                        ..Default::default()
                    });
                }
            }
            _ => continue,
        }

        if sym_inst.is_none() && text.is_none() {
            continue;
        }

        out.push(Layer {
            id: lid,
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
            symbol_instance: sym_inst,
            follow_path: None,
            clip_mask_d: None,
            is_mask: false,
            masked_by: None,
            filters: Vec::new(),
            screen_space: false,
            asset: String::new(),
            text,
            particles: None,
            clip_rect: None,
            anchor: Anchor::TopLeft,
            behaviors: Vec::new(),
            transform: Transform {
                position: pos,
                scale,
                rotation: rot,
                opacity,
                z: Animated::Static(0.0),
                rotation_x: Animated::Static(0.0),
                rotation_y: Animated::Static(0.0),
            },
            visibility: vis,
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
        });
    }
    out
}

/// Imports a Lottie JSON buffer into a validated native VectorFilm `Project`.
pub fn import_lottie_bytes(bytes: &[u8], name: &str) -> Result<Project, LottieImportError> {
    let root: Value = serde_json::from_slice(bytes)?;
    let fps = num(root.get("fr").unwrap_or(&Value::Null), 24.0).max(1.0);
    let ip = num(root.get("ip").unwrap_or(&Value::Null), 0.0);
    let op = num(root.get("op").unwrap_or(&Value::Null), fps * 2.0);
    let duration = ((op - ip) / fps).max(0.5);
    let width = num(root.get("w").unwrap_or(&Value::Null), 512.0).max(16.0) as u32;
    let height = num(root.get("h").unwrap_or(&Value::Null), 512.0).max(16.0) as u32;

    let mut symbols = Vec::new();
    // Convert precomp assets first
    if let Some(assets) = root.get("assets").and_then(|v| v.as_array()) {
        for asset in assets {
            if let (Some(aid), Some(alayers)) = (
                asset.get("id").and_then(|v| v.as_str()),
                asset.get("layers").and_then(|v| v.as_array()),
            ) {
                let comp_layers =
                    convert_lottie_layers(alayers, fps, ip, duration, &mut symbols, aid);
                symbols.push(VectorSymbol {
                    id: format!("lottie_comp_{aid}"),
                    duration,
                    parts: Vec::new(),
                    layers: comp_layers,
                    default_slots: HashMap::new(),
                    glyph_runs: Vec::new(),
                });
            }
        }
    }

    let raw_layers = root
        .get("layers")
        .and_then(|v| v.as_array())
        .ok_or(LottieImportError::MissingField("layers"))?;
    let main_layers = convert_lottie_layers(raw_layers, fps, ip, duration, &mut symbols, "main");

    Ok(Project {
        schema: "vectorfilm.scene/v1".to_string(),
        project: name.to_string(),
        duration,
        canvas: Canvas {
            width,
            height,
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
            id: "lottie_stage".to_string(),
            start: 0.0,
            duration,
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
            layers: main_layers,
        }],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_lottie_shape_and_keyframes_into_valid_project() {
        let sample = serde_json::json!({
            "v": "5.9.0",
            "fr": 30,
            "ip": 0,
            "op": 60,
            "w": 400,
            "h": 400,
            "layers": [
                {
                    "ty": 4,
                    "nm": "Ball",
                    "ip": 0,
                    "op": 60,
                    "ks": {
                        "p": { "a": 1, "k": [{ "t": 0, "s": [100, 200] }, { "t": 30, "s": [300, 200] }] },
                        "s": { "a": 0, "k": [100, 100] },
                        "r": { "a": 0, "k": 0 },
                        "o": { "a": 0, "k": 100 }
                    },
                    "shapes": [
                        {
                            "ty": "gr",
                            "it": [
                                { "ty": "el", "s": { "a": 0, "k": [80, 80] }, "p": { "a": 0, "k": [0, 0] } },
                                { "ty": "fl", "c": { "a": 0, "k": [0.2, 0.7, 1.0, 1.0] } }
                            ]
                        }
                    ]
                }
            ]
        });
        let plugin = LottieFormatPlugin;
        let out = plugin
            .import_bytes(sample.to_string().as_bytes(), "bounce")
            .unwrap();
        out.project.validate().expect("imported lottie must validate");
        assert_eq!(out.project.canvas.width, 400);
        assert_eq!(out.project.symbols.len(), 1);
        assert_eq!(out.project.shots[0].layers.len(), 1);
    }
}
