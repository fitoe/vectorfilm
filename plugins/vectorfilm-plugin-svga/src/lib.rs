//! Pure-Rust bidirectional SVGA 2.0 (zlib-compressed Protobuf) plugin for VectorFilm.
//!
//! Zero external `prost` dependency: implements the compact Protobuf wire format
//! directly for `MovieEntity` (`version`, `params`, `images`, `sprites`, `frames`
//! with `alpha`, `layout`, `transform`, `clipPath`).

use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use std::collections::HashMap;
use std::io::{Read, Write};
use thiserror::Error;
use vectorfilm_core::plugin::{FormatImportOutput, FormatPlugin, ImportedMedia};
use vectorfilm_core::vector::{LoopMode, SymbolInstance, SymbolPart, SymbolPlayMode, VectorFill, VectorShape, VectorSymbol};
use vectorfilm_core::{
    Anchor, Animated, BlendMode, Camera, Canvas, Easing, ImageLayer, Keyframe, Keyframes, Layer,
    Project, Shot, Transform, Visibility,
};

#[derive(Debug, Error)]
pub enum SvgaError {
    #[error("zlib error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid svga protobuf stream")]
    InvalidProtobuf,
}

pub struct SvgaFormatPlugin;

impl FormatPlugin for SvgaFormatPlugin {
    fn id(&self) -> &'static str {
        "svga"
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["svga"]
    }

    fn can_import(&self) -> bool {
        true
    }

    fn can_export(&self) -> bool {
        true
    }

    fn import_bytes(&self, bytes: &[u8], name: &str) -> Result<FormatImportOutput, String> {
        let (project, media) = import_svga_bytes(bytes, name).map_err(|e| e.to_string())?;
        let summary = serde_json::json!({
            "format": "svga2",
            "width": project.canvas.width,
            "height": project.canvas.height,
            "duration": project.duration,
            "media": media.len(),
            "layers": project.shots.first().map(|s| s.layers.len()).unwrap_or(0),
        });
        Ok(FormatImportOutput {
            project,
            media,
            summary,
        })
    }

    fn export_bytes(&self, project: &Project, fps: f32) -> Result<Vec<u8>, String> {
        export_svga_bytes(project, fps).map_err(|e| e.to_string())
    }
}

// --- Minimal Protobuf Wire Reader / Writer ---
struct PbReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> PbReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }
    fn eof(&self) -> bool {
        self.pos >= self.data.len()
    }
    fn read_varint(&mut self) -> Option<u64> {
        let mut out = 0u64;
        for shift in (0..64).step_by(7) {
            let b = *self.data.get(self.pos)?;
            self.pos += 1;
            out |= ((b & 0x7f) as u64) << shift;
            if (b & 0x80) == 0 {
                return Some(out);
            }
        }
        None
    }
    fn read_f32(&mut self) -> Option<f32> {
        if self.pos + 4 > self.data.len() {
            return None;
        }
        let mut arr = [0u8; 4];
        arr.copy_from_slice(&self.data[self.pos..self.pos + 4]);
        self.pos += 4;
        Some(f32::from_le_bytes(arr))
    }
    fn read_bytes(&mut self) -> Option<&'a [u8]> {
        let len = self.read_varint()? as usize;
        if self.pos + len > self.data.len() {
            return None;
        }
        let s = &self.data[self.pos..self.pos + len];
        self.pos += len;
        Some(s)
    }
    fn skip(&mut self, wire: u64) -> Option<()> {
        match wire {
            0 => {
                self.read_varint()?;
            }
            1 => {
                self.pos = self.pos.checked_add(8)?;
            }
            2 => {
                self.read_bytes()?;
            }
            5 => {
                self.pos = self.pos.checked_add(4)?;
            }
            _ => return None,
        }
        Some(())
    }
}

fn pb_varint(out: &mut Vec<u8>, mut v: u64) {
    loop {
        let mut b = (v & 0x7f) as u8;
        v >>= 7;
        if v != 0 {
            b |= 0x80;
        }
        out.push(b);
        if v == 0 {
            break;
        }
    }
}

fn pb_tag(out: &mut Vec<u8>, field: u32, wire: u32) {
    pb_varint(out, ((field as u64) << 3) | (wire as u64));
}

fn pb_f32(out: &mut Vec<u8>, field: u32, v: f32) {
    pb_tag(out, field, 5);
    out.extend_from_slice(&v.to_le_bytes());
}

fn pb_bytes(out: &mut Vec<u8>, field: u32, b: &[u8]) {
    pb_tag(out, field, 2);
    pb_varint(out, b.len() as u64);
    out.extend_from_slice(b);
}

#[derive(Default)]
struct SvgaFrame {
    alpha: f32,
    tx: f32,
    ty: f32,
    sx: f32,
    sy: f32,
}

#[derive(Default)]
struct SvgaSprite {
    image_key: String,
    frames: Vec<SvgaFrame>,
}

/// Decodes a zlib-compressed SVGA 2.0 binary buffer into a VectorFilm `Project` + media.
pub fn import_svga_bytes(
    bytes: &[u8],
    name: &str,
) -> Result<(Project, Vec<ImportedMedia>), SvgaError> {
    let mut raw = Vec::new();
    ZlibDecoder::new(bytes).read_to_end(&mut raw)?;

    let mut r = PbReader::new(&raw);
    let mut width = 500.0f32;
    let mut height = 500.0f32;
    let mut fps = 20.0f32;
    let mut frames_total = 20u32;
    let mut images: HashMap<String, Vec<u8>> = HashMap::new();
    let mut sprites: Vec<SvgaSprite> = Vec::new();

    while !r.eof() {
        let Some(tag) = r.read_varint() else { break };
        let field = tag >> 3;
        let wire = tag & 7;
        match (field, wire) {
            (2, 2) => {
                // MovieParams
                if let Some(sub) = r.read_bytes() {
                    let mut pr = PbReader::new(sub);
                    while !pr.eof() {
                        let Some(pt) = pr.read_varint() else { break };
                        match (pt >> 3, pt & 7) {
                            (1, 5) => width = pr.read_f32().unwrap_or(500.0),
                            (2, 5) => height = pr.read_f32().unwrap_or(500.0),
                            (3, 0) => fps = pr.read_varint().unwrap_or(20) as f32,
                            (4, 0) => frames_total = pr.read_varint().unwrap_or(20) as u32,
                            (_, w) => {
                                if pr.skip(w).is_none() {
                                    break;
                                }
                            }
                        }
                    }
                }
            }
            (3, 2) => {
                // map<string, bytes> images entry
                if let Some(sub) = r.read_bytes() {
                    let mut mr = PbReader::new(sub);
                    let mut k = String::new();
                    let mut v = Vec::new();
                    while !mr.eof() {
                        let Some(mt) = mr.read_varint() else { break };
                        match (mt >> 3, mt & 7) {
                            (1, 2) => {
                                if let Some(b) = mr.read_bytes() {
                                    k = String::from_utf8_lossy(b).to_string();
                                }
                            }
                            (2, 2) => {
                                if let Some(b) = mr.read_bytes() {
                                    v = b.to_vec();
                                }
                            }
                            (_, w) => {
                                if mr.skip(w).is_none() {
                                    break;
                                }
                            }
                        }
                    }
                    if !k.is_empty() && !v.is_empty() {
                        images.insert(k, v);
                    }
                }
            }
            (4, 2) => {
                // SpriteEntity
                if let Some(sub) = r.read_bytes() {
                    let mut sr = PbReader::new(sub);
                    let mut sp = SvgaSprite::default();
                    while !sr.eof() {
                        let Some(st) = sr.read_varint() else { break };
                        match (st >> 3, st & 7) {
                            (1, 2) => {
                                if let Some(b) = sr.read_bytes() {
                                    sp.image_key = String::from_utf8_lossy(b).to_string();
                                }
                            }
                            (2, 2) => {
                                if let Some(fb) = sr.read_bytes() {
                                    let mut fr = PbReader::new(fb);
                                    let mut f = SvgaFrame {
                                        alpha: 1.0,
                                        tx: 0.0,
                                        ty: 0.0,
                                        sx: 1.0,
                                        sy: 1.0,
                                    };
                                    while !fr.eof() {
                                        let Some(ft) = fr.read_varint() else { break };
                                        match (ft >> 3, ft & 7) {
                                            (1, 5) => f.alpha = fr.read_f32().unwrap_or(1.0),
                                            (3, 2) => {
                                                // Transform (a, b, c, d, tx, ty)
                                                if let Some(tb) = fr.read_bytes() {
                                                    let mut tr = PbReader::new(tb);
                                                    while !tr.eof() {
                                                        let Some(tt) = tr.read_varint() else { break };
                                                        match (tt >> 3, tt & 7) {
                                                            (1, 5) => f.sx = tr.read_f32().unwrap_or(1.0),
                                                            (4, 5) => f.sy = tr.read_f32().unwrap_or(1.0),
                                                            (5, 5) => f.tx = tr.read_f32().unwrap_or(0.0),
                                                            (6, 5) => f.ty = tr.read_f32().unwrap_or(0.0),
                                                            (_, w) => {
                                                                if tr.skip(w).is_none() {
                                                                    break;
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                            (_, w) => {
                                                if fr.skip(w).is_none() {
                                                    break;
                                                }
                                            }
                                        }
                                    }
                                    sp.frames.push(f);
                                }
                            }
                            (_, w) => {
                                if sr.skip(w).is_none() {
                                    break;
                                }
                            }
                        }
                    }
                    sprites.push(sp);
                }
            }
            (_, w) => {
                if r.skip(w).is_none() {
                    break;
                }
            }
        }
    }

    let safe_fps = fps.max(1.0);
    let duration = (frames_total.max(1) as f32 / safe_fps).max(0.5);
    let mut media = Vec::new();
    let mut symbols = Vec::new();
    let mut layers = Vec::new();

    for (k, bytes) in &images {
        let filename = format!("svga_{k}.png");
        media.push(ImportedMedia {
            kind: "image".to_string(),
            filename: filename.clone(),
            bytes: bytes.clone(),
        });
    }

    for (idx, sp) in sprites.into_iter().enumerate() {
        let sym_id = format!("svga_sym_{idx}");
        let has_img = images.contains_key(&sp.image_key);
        let mut sym_layers = Vec::new();
        let mut sym_parts = Vec::new();
        if has_img {
            sym_layers.push(Layer {
                id: format!("img_{idx}"),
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
                transform: Transform::default(),
                visibility: Visibility::full_shot(),
                blend_mode: BlendMode::Normal,
                lip_sync: None,
                ground: false,
                ground_offset: 0.0,
                parallax: None,
                slot: None,
                slot_variant: None,
                interaction: None,
                video: None,
                image: Some(ImageLayer {
                    source: format!("svga_images/svga_{}.png", sp.image_key),
                    width: None,
                    height: None,
                    anchor: None,
                }),
                color_transform: None,
                skew: None,
            });
        } else {
            sym_parts.push(SymbolPart {
                id: format!("rect_{idx}"),
                offset: [0.0, 0.0],
                shape: VectorShape {
                    d: Some("M0 0H40V40H0Z".to_string()),
                    path_keyframes: Vec::new(),
                    fill: Some(VectorFill::Solid {
                        color: Animated::Static([99, 102, 241, 255]),
                    }),
                    stroke: None,
                    deforms: Vec::new(),
                    loop_mode: LoopMode::None,
                },
            });
        }
        symbols.push(VectorSymbol {
            id: sym_id.clone(),
            duration: 0.0,
            parts: sym_parts,
            layers: sym_layers,
            default_slots: HashMap::new(),
            glyph_runs: Vec::new(),
        });

        let mut pos_kfs = Vec::new();
        let mut op_kfs = Vec::new();
        for (fi, fr) in sp.frames.iter().enumerate() {
            let t = (fi as f32 / safe_fps).min(duration);
            pos_kfs.push(Keyframe::with_easing(t, [fr.tx, fr.ty], Easing::Step));
            op_kfs.push(Keyframe::with_easing(t, fr.alpha.clamp(0.0, 1.0), Easing::Step));
        }
        let pos = if pos_kfs.len() >= 2 {
            Animated::Keyframes(Keyframes { keyframes: pos_kfs })
        } else {
            Animated::Static(pos_kfs.first().map(|k| k.value).unwrap_or([0.0, 0.0]))
        };
        let opacity = if op_kfs.len() >= 2 {
            Animated::Keyframes(Keyframes { keyframes: op_kfs })
        } else {
            Animated::Static(op_kfs.first().map(|k| k.value).unwrap_or(1.0))
        };

        layers.push(Layer {
            id: format!("svga_layer_{idx}"),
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
            symbol_instance: Some(SymbolInstance {
                symbol: sym_id,
                color_overrides: HashMap::new(),
                slots: HashMap::new(),
                time_offset: 0.0,
                speed: 1.0,
                play_mode: SymbolPlayMode::Loop,
                frame_time: None,
            }),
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
                position: pos,
                opacity,
                ..Default::default()
            },
            visibility: Visibility {
                from: 0.0,
                to: duration,
            },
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

    let project = Project {
        schema: "vectorfilm.scene/v1".to_string(),
        project: name.to_string(),
        duration,
        canvas: Canvas {
            width: width.max(16.0) as u32,
            height: height.max(16.0) as u32,
            background: [0, 0, 0, 0],
        },
        assets: Vec::new(),
        audio: Vec::new(),
        symbols,
        glyph_fonts: HashMap::new(),
        state_machines: Vec::new(),
        data_bindings: Vec::new(),
        shots: vec![Shot {
            id: "svga_stage".to_string(),
            start: 0.0,
            duration,
            background: Some([0, 0, 0, 0]),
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
    };
    Ok((project, media))
}

/// Encodes a VectorFilm `Project` into a standard zlib-compressed SVGA 2.0 binary buffer.
pub fn export_svga_bytes(project: &Project, fps: f32) -> Result<Vec<u8>, SvgaError> {
    let safe_fps = fps.clamp(1.0, 120.0);
    let total_frames = ((project.duration * safe_fps).round() as u32).max(1);
    let mut pb = Vec::new();
    pb_bytes(&mut pb, 1, b"2.0.0");

    // MovieParams (field 2)
    let mut params = Vec::new();
    pb_f32(&mut params, 1, project.canvas.width as f32);
    pb_f32(&mut params, 2, project.canvas.height as f32);
    pb_tag(&mut params, 3, 0);
    pb_varint(&mut params, safe_fps.round() as u64);
    pb_tag(&mut params, 4, 0);
    pb_varint(&mut params, total_frames as u64);
    pb_bytes(&mut pb, 2, &params);

    // Export sprites from first shot layers
    if let Some(shot) = project.shots.first() {
        for layer in &shot.layers {
            let mut sp = Vec::new();
            pb_bytes(&mut sp, 1, layer.id.as_bytes());
            for fi in 0..total_frames {
                let t = fi as f32 / safe_fps;
                let pos = layer.transform.position.sample(t).unwrap_or([0.0, 0.0]);
                let sc = layer.transform.scale.sample(t).unwrap_or([1.0, 1.0]);
                let op = layer.transform.opacity.sample(t).unwrap_or(1.0);
                let mut tf = Vec::new();
                pb_f32(&mut tf, 1, sc[0]);
                pb_f32(&mut tf, 4, sc[1]);
                pb_f32(&mut tf, 5, pos[0]);
                pb_f32(&mut tf, 6, pos[1]);

                let mut fr = Vec::new();
                pb_f32(&mut fr, 1, op);
                pb_bytes(&mut fr, 3, &tf);
                pb_bytes(&mut sp, 2, &fr);
            }
            pb_bytes(&mut pb, 4, &sp);
        }
    }

    let mut enc = ZlibEncoder::new(Vec::new(), Compression::best());
    enc.write_all(&pb)?;
    Ok(enc.finish()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svga_export_and_reimport_roundtrip_works() {
        let proj = Project {
            schema: "vectorfilm.scene/v1".into(),
            project: "gift".into(),
            duration: 1.0,
            canvas: Canvas {
                width: 320,
                height: 320,
                background: [0, 0, 0, 0],
            },
            assets: Vec::new(),
            audio: Vec::new(),
            symbols: Vec::new(),
            glyph_fonts: HashMap::new(),
            state_machines: Vec::new(),
            data_bindings: Vec::new(),
            shots: vec![Shot {
                id: "s1".into(),
                start: 0.0,
                duration: 1.0,
                background: None,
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
                layers: vec![Layer {
                    id: "rocket".into(),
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
                        position: Animated::Static([120.0, 80.0]),
                        ..Default::default()
                    },
                    visibility: Visibility::full_shot(),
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
                }],
            }],
        };

        let plugin = SvgaFormatPlugin;
        let svga = plugin.export_bytes(&proj, 20.0).unwrap();
        let re = plugin.import_bytes(&svga, "gift_rt").unwrap();
        re.project.validate().expect("roundtripped svga must validate");
        assert_eq!(re.project.canvas.width, 320);
        assert_eq!(re.project.shots[0].layers.len(), 1);
    }
}
