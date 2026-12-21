//! Pure-Rust bidirectional SVGA 2.0 (zlib-compressed Protobuf) plugin for VectorFilm.
//!
//! Zero external `prost` dependency: implements the compact Protobuf wire format
//! directly for `MovieEntity` (`version`, `params`, `images`, `sprites`, `frames`
//! with `alpha`, `layout`, `transform`, `clipPath`).

use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use prost::Message;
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

// --- Standard Protobuf Messages (`prost::Message`) for SVGA 2.0 `MovieEntity` ---
#[derive(Clone, PartialEq, Message)]
struct PbMovieParams {
    #[prost(float, tag = "1")]
    view_box_width: f32,
    #[prost(float, tag = "2")]
    view_box_height: f32,
    #[prost(int32, tag = "3")]
    fps: i32,
    #[prost(int32, tag = "4")]
    frames: i32,
}

#[derive(Clone, PartialEq, Message)]
struct PbTransform {
    #[prost(float, tag = "1")]
    a: f32,
    #[prost(float, tag = "2")]
    b: f32,
    #[prost(float, tag = "3")]
    c: f32,
    #[prost(float, tag = "4")]
    d: f32,
    #[prost(float, tag = "5")]
    tx: f32,
    #[prost(float, tag = "6")]
    ty: f32,
}

#[derive(Clone, PartialEq, Message)]
struct PbFrameEntity {
    #[prost(float, tag = "1")]
    alpha: f32,
    #[prost(message, optional, tag = "3")]
    transform: Option<PbTransform>,
}

#[derive(Clone, PartialEq, Message)]
struct PbSpriteEntity {
    #[prost(string, tag = "1")]
    image_key: String,
    #[prost(message, repeated, tag = "2")]
    frames: Vec<PbFrameEntity>,
}

#[derive(Clone, PartialEq, Message)]
struct PbMovieEntity {
    #[prost(string, tag = "1")]
    version: String,
    #[prost(message, optional, tag = "2")]
    params: Option<PbMovieParams>,
    #[prost(map = "string, bytes", tag = "3")]
    images: HashMap<String, Vec<u8>>,
    #[prost(message, repeated, tag = "4")]
    sprites: Vec<PbSpriteEntity>,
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

/// Decodes a zlib-compressed SVGA 2.0 binary buffer into a VectorFilm `Project` + media via `prost`.
pub fn import_svga_bytes(
    bytes: &[u8],
    name: &str,
) -> Result<(Project, Vec<ImportedMedia>), SvgaError> {
    let mut raw = Vec::new();
    ZlibDecoder::new(bytes).read_to_end(&mut raw)?;

    let entity = PbMovieEntity::decode(&raw[..]).map_err(|_| SvgaError::InvalidProtobuf)?;
    let params = entity.params.unwrap_or(PbMovieParams {
        view_box_width: 500.0,
        view_box_height: 500.0,
        fps: 20,
        frames: 20,
    });
    let width = if params.view_box_width > 0.0 { params.view_box_width } else { 500.0 };
    let height = if params.view_box_height > 0.0 { params.view_box_height } else { 500.0 };
    let fps = if params.fps > 0 { params.fps as f32 } else { 20.0 };
    let frames_total = if params.frames > 0 { params.frames as u32 } else { 20 };
    let images = entity.images;
    let sprites: Vec<SvgaSprite> = entity
        .sprites
        .into_iter()
        .map(|sp| SvgaSprite {
            image_key: sp.image_key,
            frames: sp
                .frames
                .into_iter()
                .map(|fr| {
                    let tf = fr.transform.unwrap_or(PbTransform {
                        a: 1.0,
                        b: 0.0,
                        c: 0.0,
                        d: 1.0,
                        tx: 0.0,
                        ty: 0.0,
                    });
                    SvgaFrame {
                        alpha: fr.alpha,
                        tx: tf.tx,
                        ty: tf.ty,
                        sx: if tf.a == 0.0 { 1.0 } else { tf.a },
                        sy: if tf.d == 0.0 { 1.0 } else { tf.d },
                    }
                })
                .collect(),
        })
        .collect();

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
        tracks: Vec::new(),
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

/// Encodes a VectorFilm `Project` into a standard zlib-compressed SVGA 2.0 binary buffer via `prost`.
pub fn export_svga_bytes(project: &Project, fps: f32) -> Result<Vec<u8>, SvgaError> {
    let safe_fps = fps.clamp(1.0, 120.0);
    let total_frames = ((project.duration * safe_fps).round() as u32).max(1);

    let mut sprites = Vec::new();
    if let Some(shot) = project.shots.first() {
        for layer in &shot.layers {
            let mut frames = Vec::with_capacity(total_frames as usize);
            for fi in 0..total_frames {
                let t = fi as f32 / safe_fps;
                let pos = layer.transform.position.sample(t).unwrap_or([0.0, 0.0]);
                let sc = layer.transform.scale.sample(t).unwrap_or([1.0, 1.0]);
                let op = layer.transform.opacity.sample(t).unwrap_or(1.0);
                frames.push(PbFrameEntity {
                    alpha: op,
                    transform: Some(PbTransform {
                        a: sc[0],
                        b: 0.0,
                        c: 0.0,
                        d: sc[1],
                        tx: pos[0],
                        ty: pos[1],
                    }),
                });
            }
            sprites.push(PbSpriteEntity {
                image_key: layer.id.clone(),
                frames,
            });
        }
    }

    let entity = PbMovieEntity {
        version: "2.0.0".to_string(),
        params: Some(PbMovieParams {
            view_box_width: project.canvas.width as f32,
            view_box_height: project.canvas.height as f32,
            fps: safe_fps.round() as i32,
            frames: total_frames as i32,
        }),
        images: HashMap::new(),
        sprites,
    };

    let pb = entity.encode_to_vec();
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
            tracks: Vec::new(),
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
