//! Native pure-Rust lossless SWF (FWS / CWS) binary importer.
//!
//! Converts Adobe Flash `.swf` files directly into VectorFilm's high-performance native
//! `Project` / `VectorSymbol` / `Layer` representation:
//! - Decompresses `CWS` (zlib) and parses `FWS` (uncompressed) headers (`RECT`, `frame_rate`, `frame_count`).
//! - Decodes `SetBackgroundColor` (Tag 9).
//! - Decodes `DefineShape` / `DefineShape2` / `DefineShape3` / `DefineShape4` (Tags 2, 22, 32, 83)
//!   including solid RGBA fills, linear/radial gradients, variable strokes, quadratic Bézier curves,
//!   and Flash dual-fill (`fillStyle0` / `fillStyle1`) edge stitching into clean SVG `d` paths.
//! - Decodes `DefineSprite` (Tag 39) recursively into nested `VectorSymbol` MovieClips.
//! - Decodes `PlaceObject2` / `PlaceObject3` (Tags 26, 70), `RemoveObject2` (Tag 28),
//!   `FrameLabel` (Tag 43), and `ShowFrame` (Tag 1) into native `Transform` keyframes,
//!   `BlendMode`, and `is_mask` / `masked_by` clipping layers.

use vectorfilm_core::interactive::{InteractiveAction, LayerInteraction};
use vectorfilm_core::vector::{
    GlyphRun, GradientStop, LayerFilter, LoopMode, SymbolInstance, SymbolPart, SymbolPlayMode,
    VectorFill, VectorPathKeyframe, VectorShape, VectorStroke, VectorSymbol,
};
use vectorfilm_core::{
    Anchor, Animated, AudioTrack, BlendMode, Camera, Canvas, Easing, ImageLayer, Keyframe,
    Keyframes, Layer, Project, Shot, TextAlign, TextStyle, Transform, VideoLayer, Visibility,
};
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Write};
use std::path::Path;
use thiserror::Error;

const TWIPS_PER_PX: f32 = 20.0;

#[derive(Debug, Error)]
pub enum SwfImportError {
    #[error("failed to read SWF file: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid SWF header (expected FWS or CWS signature)")]
    InvalidHeader,
    #[error("unsupported SWF compression '{0}' (convert ZWS/LZMA to CWS or FWS first)")]
    UnsupportedCompression(String),
    #[error("failed to decompress CWS zlib payload: {0}")]
    DecompressFailed(String),
    #[error("unexpected end of SWF stream while reading {0}")]
    UnexpectedEof(&'static str),
}

#[derive(Debug, Clone)]
pub struct SwfExtractedAudio {
    pub id: String,
    pub filename: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct SwfExtractedVideo {
    pub char_id: u16,
    /// Target browser-playable filename (e.g. `swf_video_5.mp4` or `swf_video_5.webm` for VP6 Alpha).
    pub filename: String,
    pub width: u32,
    pub height: u32,
    pub fps: f32,
    pub codec_id: u8,
    pub has_alpha: bool,
    /// Standard FLV container bytes ready for local `ffmpeg` transcoding to MP4/WebM.
    pub flv_bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct SwfExtractedImage {
    pub char_id: u16,
    pub filename: String,
    pub width: u32,
    pub height: u32,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct SwfImportSummary {
    pub version: u8,
    pub compressed: bool,
    pub width: u32,
    pub height: u32,
    pub fps: f32,
    pub frame_count: u16,
    pub shape_count: usize,
    pub morph_count: usize,
    pub button_count: usize,
    pub text_count: usize,
    pub bitmap_count: usize,
    pub font_count: usize,
    pub sprite_count: usize,
    pub sound_count: usize,
    pub video_count: usize,
    pub action_count: usize,
    pub main_layer_count: usize,
    pub frame_labels: Vec<(u32, String)>,
    pub extracted_audio: Vec<SwfExtractedAudio>,
    pub extracted_videos: Vec<SwfExtractedVideo>,
    pub extracted_images: Vec<SwfExtractedImage>,
}

/// Imports a `.swf` file from disk into a native VectorFilm `Project`.
pub fn import_swf_file(path: &Path) -> Result<(Project, SwfImportSummary), SwfImportError> {
    let bytes = std::fs::read(path)?;
    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("imported_swf");
    import_swf_bytes(&bytes, name)
}

/// Imports raw `.swf` bytes (`FWS` or `CWS`) into a native VectorFilm `Project`.
pub fn import_swf_bytes(
    bytes: &[u8],
    project_name: &str,
) -> Result<(Project, SwfImportSummary), SwfImportError> {
    if bytes.len() < 8 {
        return Err(SwfImportError::InvalidHeader);
    }

    let sig = &bytes[0..3];
    let version = bytes[3];
    let (compressed, body): (bool, Vec<u8>) = match sig {
        b"FWS" => (false, bytes[8..].to_vec()),
        b"CWS" => {
            let mut decoder = ZlibDecoder::new(&bytes[8..]);
            let mut out = Vec::new();
            decoder
                .read_to_end(&mut out)
                .map_err(|e| SwfImportError::DecompressFailed(e.to_string()))?;
            (true, out)
        }
        b"ZWS" => (true, decompress_zws_body(bytes)?),
        _ => return Err(SwfImportError::InvalidHeader),
    };

    let mut r = SwfReader::new(&body);
    let stage_rect = r.read_rect()?;
    let frame_rate_fixed = r.read_u16()?;
    let fps = ((frame_rate_fixed as f32) / 256.0).max(1.0);
    let frame_count = r.read_u16()?.max(1);

    let width = ((stage_rect.x_max - stage_rect.x_min).max(20) as f32 / TWIPS_PER_PX).round() as u32;
    let height = ((stage_rect.y_max - stage_rect.y_min).max(20) as f32 / TWIPS_PER_PX).round() as u32;
    let stage_offset_x = stage_rect.x_min as f32 / TWIPS_PER_PX;
    let stage_offset_y = stage_rect.y_min as f32 / TWIPS_PER_PX;

    let mut ctx = SwfDecodeContext {
        swf_version: version,
        fps,
        background: [255, 255, 255, 255],
        symbols: Vec::new(),
        char_to_symbol: HashMap::new(),
        sprite_play_modes: HashMap::new(),
        sprite_sfx: HashMap::new(),
        sprite_streams: HashMap::new(),
        sprite_stream_audio: Vec::new(),
        button_interactions: HashMap::new(),
        sounds: HashMap::new(),
        stream_audio: None,
        videos: BTreeMap::new(),
        images: BTreeMap::new(),
        jpeg_tables: None,
        fonts: HashMap::new(),
        glyph_fonts: HashMap::new(),
        symbol_classes: HashMap::new(),
        abc_blocks: Vec::new(),
        audio_tracks: Vec::new(),
        shape_count: 0,
        morph_count: 0,
        button_count: 0,
        text_count: 0,
        sprite_count: 0,
        action_count: 0,
    };

    let main_timeline = parse_timeline_tags(
        &mut r,
        &mut ctx,
        frame_count as u32,
        true,
        [-stage_offset_x, -stage_offset_y],
    )?;

    let duration = (main_timeline.frame_count.max(1) as f32 / fps).max(1.0 / fps);
    let shot_id = main_timeline
        .frame_labels
        .first()
        .map(|(_, label)| sanitize_id(label))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "swf_stage".to_string());

    // Apply transpiled AS3 DoABC actions (frame scripts, instance listeners, drag, tick, key)
    let mut main_on_enter = main_timeline.on_enter;
    let main_on_exit = main_timeline.on_exit;
    let mut main_on_tick: Vec<InteractiveAction> = Vec::new();
    let mut main_on_key: Vec<vectorfilm_core::interactive::KeyTrigger> = Vec::new();
    let mut main_layers = main_timeline.layers;
    for abc in ctx.abc_blocks {
        if let Some(f0) = abc.frame_actions.get(&0) {
            ctx.action_count += f0.len();
            main_on_enter.extend(f0.clone());
        }
        if !abc.on_tick.is_empty() {
            ctx.action_count += abc.on_tick.len();
            main_on_tick.extend(abc.on_tick);
        }
        if !abc.on_key_down.is_empty() {
            ctx.action_count += abc.on_key_down.len();
            main_on_key.push(vectorfilm_core::interactive::KeyTrigger {
                key: "*".to_string(),
                event: "down".to_string(),
                actions: abc.on_key_down,
            });
        }
        for ((inst_name, ev_kind), acts) in abc.instance_events {
            if acts.is_empty() {
                continue;
            }
            if let Some(layer) = main_layers.iter_mut().find(|l| {
                l.id == inst_name || l.id.ends_with(&format!("_{inst_name}"))
            }) {
                ctx.action_count += acts.len();
                let inter = layer.interaction.get_or_insert_with(|| LayerInteraction {
                    cursor: Some("pointer".to_string()),
                    ..Default::default()
                });
                match ev_kind.as_str() {
                    "click" => inter.on_click.extend(acts),
                    "down" => inter.on_press.extend(acts),
                    "up" => inter.on_release.extend(acts),
                    "hover_in" => inter.on_hover_in.extend(acts),
                    "hover_out" => inter.on_hover_out.extend(acts),
                    _ => {}
                }
            }
        }
        for drag_inst in abc.draggable_instances {
            if let Some(layer) = main_layers.iter_mut().find(|l| {
                l.id == drag_inst || l.id.ends_with(&format!("_{drag_inst}"))
            }) {
                let inter = layer.interaction.get_or_insert_with(|| LayerInteraction {
                    cursor: Some("grab".to_string()),
                    ..Default::default()
                });
                inter.draggable = true;
                ctx.action_count += 1;
            }
        }
    }

    let main_layer_count = main_layers.len();
    let mut extracted_audio: Vec<SwfExtractedAudio> = ctx.sounds.into_values().collect();
    extracted_audio.extend(ctx.sprite_stream_audio);
    // Finalize timeline Stream Sound (Tags 18/45 + 19)
    if let Some(stream) = ctx.stream_audio.take() {
        if let Some((audio, track)) = stream.finalize(fps) {
            extracted_audio.push(audio);
            ctx.audio_tracks.push(track);
        }
    }
    // Finalize embedded Video Streams (Tags 60 + 61) -> standard FLV containers
    let extracted_videos: Vec<SwfExtractedVideo> = ctx
        .videos
        .into_values()
        .filter_map(|v| v.finalize(fps))
        .collect();
    let extracted_images: Vec<SwfExtractedImage> = ctx.images.values().cloned().collect();
    // Resolve any forward-referenced Bitmap Fills (`swf_bmp_ref:{id}`) now that all bitmaps are loaded
    for sym in &mut ctx.symbols {
        for part in &mut sym.parts {
            if let Some(VectorFill::Bitmap { source, .. }) = &mut part.shape.fill {
                if let Some(id_str) = source.strip_prefix("swf_bmp_ref:") {
                    if let Ok(bid) = id_str.parse::<u16>() {
                        if let Some(img) = ctx.images.get(&bid) {
                            *source = format!("swf_images/{}", img.filename);
                        }
                    }
                }
            }
        }
    }
    let bitmap_count = extracted_images.len();
    let font_count = ctx.fonts.len();
    let sound_count = extracted_audio.len();
    let video_count = extracted_videos.len();
    // Clamp all audio track start times safely to [0.0, duration] (sub-sprites can outlive root)
    for tr in &mut ctx.audio_tracks {
        tr.start = tr.start.clamp(0.0, duration);
    }
    let project = Project {
        schema: "vectorfilm.scene/1.0".to_string(),
        project: project_name.to_string(),
        duration,
        canvas: Canvas {
            width: width.max(16),
            height: height.max(16),
            background: ctx.background,
        },
        assets: Vec::new(),
        audio: ctx.audio_tracks,
        symbols: ctx.symbols,
        glyph_fonts: ctx.glyph_fonts,
        state_machines: Vec::new(),
        data_bindings: Vec::new(),
        shots: vec![Shot {
            id: shot_id,
            start: 0.0,
            duration,
            background: Some(ctx.background),
            ground_y: None,
            transition_in: None,
            transition_out: None,
            camera: Camera::default(),
            skeletons: Vec::new(),
            physics_world: None,
            post_process: None,
            camera_shake: None,
            on_enter: main_on_enter,
            on_exit: main_on_exit,
            on_key: main_on_key,
            on_event: Vec::new(),
            on_tick: main_on_tick,
            layers: main_layers,
        }],
    };

    let summary = SwfImportSummary {
        version,
        compressed,
        width: project.canvas.width,
        height: project.canvas.height,
        fps,
        frame_count: main_timeline.frame_count as u16,
        shape_count: ctx.shape_count,
        morph_count: ctx.morph_count,
        button_count: ctx.button_count,
        text_count: ctx.text_count,
        bitmap_count,
        font_count,
        sprite_count: ctx.sprite_count,
        sound_count,
        video_count,
        action_count: ctx.action_count,
        main_layer_count,
        frame_labels: main_timeline.frame_labels,
        extracted_audio,
        extracted_videos,
        extracted_images,
    };

    Ok((project, summary))
}

struct SwfStreamAudioAccum {
    format: u8,
    sample_rate: u32,
    channels: u16,
    bits_per_sample: u16,
    start_frame: Option<u32>,
    data: Vec<u8>,
}

impl SwfStreamAudioAccum {
    fn finalize(self, fps: f32) -> Option<(SwfExtractedAudio, AudioTrack)> {
        self.finalize_with_id(fps, "swf_stream_bgm", 0.0)
    }

    fn finalize_with_id(
        self,
        fps: f32,
        id: &str,
        offset_sec: f32,
    ) -> Option<(SwfExtractedAudio, AudioTrack)> {
        if self.data.is_empty() {
            return None;
        }
        let start_sec = self.start_frame.unwrap_or(0) as f32 / fps.max(1.0) + offset_sec;
        let (ext, bytes) = match self.format {
            2 => ("mp3", self.data),
            1 => {
                let pcm = decode_swf_adpcm(&self.data, self.channels as usize);
                ("wav", wrap_pcm_as_wav(&pcm, self.sample_rate, self.channels, 16))
            }
            _ => (
                "wav",
                wrap_pcm_as_wav(&self.data, self.sample_rate, self.channels, self.bits_per_sample),
            ),
        };
        let filename = format!("{id}.{ext}");
        let audio = SwfExtractedAudio {
            id: id.to_string(),
            filename: filename.clone(),
            bytes,
        };
        let track = AudioTrack {
            id: id.to_string(),
            source: format!("swf_audio/{filename}"),
            start: start_sec,
            volume: 0.9,
            kind: "bgm".to_string(),
            loop_count: None,
            stop_at: None,
        };
        Some((audio, track))
    }
}

struct SwfVideoStreamAccum {
    char_id: u16,
    width: u32,
    height: u32,
    codec_id: u8,
    frames: Vec<(u16, Vec<u8>)>,
}

impl SwfVideoStreamAccum {
    fn finalize(mut self, fps: f32) -> Option<SwfExtractedVideo> {
        if self.frames.is_empty() {
            return None;
        }
        self.frames.sort_by_key(|(n, _)| *n);
        let has_alpha = self.codec_id == 5; // On2 VP6 with Alpha
        let ext = if has_alpha { "webm" } else { "mp4" };
        let flv_bytes = pack_swf_video_as_flv(self.codec_id, fps, &self.frames);
        Some(SwfExtractedVideo {
            char_id: self.char_id,
            filename: format!("swf_video_{}.{ext}", self.char_id),
            width: self.width,
            height: self.height,
            fps,
            codec_id: self.codec_id,
            has_alpha,
            flv_bytes,
        })
    }
}

struct SwfFontDef {
    em_scale: f32,
    glyphs: Vec<Vec<SwfEdge>>,
}

struct SwfDecodeContext {
    swf_version: u8,
    fps: f32,
    background: [u8; 4],
    symbols: Vec<VectorSymbol>,
    char_to_symbol: HashMap<u16, String>,
    sprite_play_modes: HashMap<String, SymbolPlayMode>,
    sprite_sfx: HashMap<String, Vec<(f32, u16, Option<u32>, bool)>>,
    sprite_streams: HashMap<String, (String, f32)>,
    sprite_stream_audio: Vec<SwfExtractedAudio>,
    button_interactions: HashMap<u16, LayerInteraction>,
    sounds: HashMap<u16, SwfExtractedAudio>,
    stream_audio: Option<SwfStreamAudioAccum>,
    videos: BTreeMap<u16, SwfVideoStreamAccum>,
    images: BTreeMap<u16, SwfExtractedImage>,
    jpeg_tables: Option<Vec<u8>>,
    fonts: HashMap<u16, SwfFontDef>,
    glyph_fonts: HashMap<String, HashMap<String, String>>,
    symbol_classes: HashMap<u16, String>,
    abc_blocks: Vec<crate::swf_abc::TranspiledAbc>,
    audio_tracks: Vec<AudioTrack>,
    shape_count: usize,
    morph_count: usize,
    button_count: usize,
    text_count: usize,
    sprite_count: usize,
    action_count: usize,
}

struct ParsedTimeline {
    layers: Vec<Layer>,
    frame_count: u32,
    frame_labels: Vec<(u32, String)>,
    on_enter: Vec<InteractiveAction>,
    on_exit: Vec<InteractiveAction>,
    local_sfx: Vec<(f32, u16, Option<u32>, bool)>,
    local_stream: Option<SwfStreamAudioAccum>,
}

#[derive(Debug, Clone)]
struct ActiveInstance {
    layer_id: String,
    symbol_id: String,
    depth: u16,
    clip_depth: Option<u16>,
    blend_mode: BlendMode,
    filters: Vec<LayerFilter>,
    color_transform: Option<[f32; 8]>,
    skew: Option<[f32; 2]>,
    interaction: Option<LayerInteraction>,
    start_time: f32,
    end_time: f32,
    pos_samples: Vec<(f32, [f32; 2])>,
    scale_samples: Vec<(f32, [f32; 2])>,
    rot_samples: Vec<(f32, f32)>,
    opacity_samples: Vec<(f32, f32)>,
    ratio_samples: Vec<(f32, f32)>,
    current_pos: [f32; 2],
    current_scale: [f32; 2],
    current_rot: f32,
    current_opacity: f32,
    current_ratio: Option<f32>,
}

impl ActiveInstance {
    fn snapshot(&mut self, t: f32) {
        self.end_time = t;
        // Unwrap rotation relative to previous sample to prevent 358-degree flips across ±180°
        let mut rot = self.current_rot;
        if let Some(&(_, prev_rot)) = self.rot_samples.last() {
            while rot - prev_rot > 180.0 {
                rot -= 360.0;
            }
            while rot - prev_rot < -180.0 {
                rot += 360.0;
            }
        }
        push_sample_2d(&mut self.pos_samples, t, self.current_pos);
        push_sample_2d(&mut self.scale_samples, t, self.current_scale);
        push_sample_1d(&mut self.rot_samples, t, rot);
        push_sample_1d(&mut self.opacity_samples, t, self.current_opacity);
        if let Some(ratio) = self.current_ratio {
            push_sample_1d(&mut self.ratio_samples, t, ratio);
        }
    }

    fn into_layer(
        self,
        total_duration: f32,
        masked_by: Option<String>,
        frame_dt: f32,
        default_play_mode: SymbolPlayMode,
    ) -> Layer {
        // Use the exact same `round3` quantization as keyframe timestamps so frame-swapped bodies
        // and keyframed heads switch on the exact same millisecond with zero micro-gaps.
        let vis_from = round3(self.start_time.clamp(0.0, total_duration));
        let vis_to = round3((self.end_time + frame_dt).clamp(self.start_time, total_duration)).max(vis_from);
        let clamp_2d = |v: Vec<(f32, [f32; 2])>| -> Vec<(f32, [f32; 2])> {
            v.into_iter().map(|(t, p)| (t.clamp(0.0, total_duration), p)).collect()
        };
        let clamp_1d = |v: Vec<(f32, f32)>| -> Vec<(f32, f32)> {
            v.into_iter().map(|(t, p)| (t.clamp(0.0, total_duration), p)).collect()
        };
        // Per SWF spec, PlaceObject2.ratio ONLY drives morph progress on DefineMorphShape (`swf_morph_*`),
        // never on DefineSprite (otherwise sprites get frozen on frame 0!).
        let has_ratio = !self.ratio_samples.is_empty() && self.symbol_id.starts_with("swf_morph_");
        let (play_mode, frame_time) = if has_ratio {
            (
                SymbolPlayMode::SingleFrame,
                Some(samples_to_animated_1d(clamp_1d(self.ratio_samples), 0.0)),
            )
        } else if default_play_mode == SymbolPlayMode::SingleFrame {
            (SymbolPlayMode::SingleFrame, Some(Animated::Static(0.0)))
        } else {
            (default_play_mode, None)
        };
        Layer {
            id: self.layer_id,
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
                symbol: self.symbol_id,
                color_overrides: HashMap::new(),
                play_mode,
                time_offset: -vis_from,
                speed: 1.0,
                frame_time,
                slots: HashMap::new(),
            }),
            follow_path: None,
            clip_mask_d: None,
            is_mask: self.clip_depth.is_some(),
            masked_by,
            filters: self.filters,
            screen_space: false,
            asset: String::new(),
            text: None,
            particles: None,
            clip_rect: None,
            anchor: Anchor::TopLeft,
            behaviors: Vec::new(),
            transform: Transform {
                position: samples_to_animated_2d(clamp_2d(self.pos_samples), [0.0, 0.0]),
                scale: samples_to_animated_2d(clamp_2d(self.scale_samples), [1.0, 1.0]),
                rotation: samples_to_animated_1d(clamp_1d(self.rot_samples), 0.0),
                opacity: samples_to_animated_1d(clamp_1d(self.opacity_samples), 1.0),
                z: Animated::Static(0.0),
                rotation_x: Animated::Static(0.0),
                rotation_y: Animated::Static(0.0),
            },
            visibility: Visibility {
                from: vis_from,
                to: vis_to,
            },
            blend_mode: self.blend_mode,
            lip_sync: None,
            ground: false,
            ground_offset: 0.0,
            parallax: None,
            slot: None,
            slot_variant: None,
            interaction: self.interaction,
            video: None,
            image: None,
            color_transform: self.color_transform,
            skew: self.skew,
        }
    }
}

fn push_sample_2d(list: &mut Vec<(f32, [f32; 2])>, t: f32, v: [f32; 2]) {
    if let Some(last) = list.last() {
        if (last.0 - t).abs() < 1e-5 {
            return;
        }
    }
    list.push((t, v));
}

fn push_sample_1d(list: &mut Vec<(f32, f32)>, t: f32, v: f32) {
    if let Some(last) = list.last() {
        if (last.0 - t).abs() < 1e-5 {
            return;
        }
    }
    list.push((t, v));
}

fn round3(v: f32) -> f32 {
    (v * 1000.0).floor() / 1000.0
}

fn round2(v: f32) -> f32 {
    (v * 100.0).round() / 100.0
}

/// Losslessly prunes redundant constant runs & collinear linear-tween intermediate samples.
/// Lossless step-keyframe compression: removes consecutive identical samples only,
/// preserving exact per-frame SWF placement so moving symbols and frame-swapped shapes stay 100% lockstep.
fn prune_step_samples_2d(samples: Vec<(f32, [f32; 2])>, eps: f32) -> Vec<(f32, [f32; 2])> {
    if samples.len() <= 1 {
        return samples;
    }
    let mut out: Vec<(f32, [f32; 2])> = Vec::with_capacity(samples.len());
    out.push(samples[0]);
    for s in samples.into_iter().skip(1) {
        let prev = *out.last().unwrap();
        if (s.1[0] - prev.1[0]).abs() <= eps && (s.1[1] - prev.1[1]).abs() <= eps {
            continue;
        }
        out.push(s);
    }
    out
}

fn prune_step_samples_1d(samples: Vec<(f32, f32)>, eps: f32) -> Vec<(f32, f32)> {
    if samples.len() <= 1 {
        return samples;
    }
    let mut out: Vec<(f32, f32)> = Vec::with_capacity(samples.len());
    out.push(samples[0]);
    for s in samples.into_iter().skip(1) {
        let prev = *out.last().unwrap();
        if (s.1 - prev.1).abs() <= eps {
            continue;
        }
        out.push(s);
    }
    out
}

fn samples_to_animated_2d(samples: Vec<(f32, [f32; 2])>, default: [f32; 2]) -> Animated<[f32; 2]> {
    if samples.is_empty() {
        return Animated::Static(default);
    }
    let first = [round2(samples[0].1[0]), round2(samples[0].1[1])];
    let all_same = samples
        .iter()
        .all(|(_, v)| (v[0] - first[0]).abs() < 1e-2 && (v[1] - first[1]).abs() < 1e-2);
    if all_same || samples.len() == 1 {
        Animated::Static(first)
    } else {
        let pruned = prune_step_samples_2d(samples, 0.05);
        Animated::Keyframes(Keyframes {
            keyframes: pruned
                .into_iter()
                .map(|(t, v)| {
                    Keyframe::with_easing(round3(t), [round2(v[0]), round2(v[1])], Easing::Step)
                })
                .collect(),
        })
    }
}

fn samples_to_animated_1d(samples: Vec<(f32, f32)>, default: f32) -> Animated<f32> {
    if samples.is_empty() {
        return Animated::Static(default);
    }
    let first = round2(samples[0].1);
    let all_same = samples.iter().all(|(_, v)| (v - first).abs() < 1e-2);
    if all_same || samples.len() == 1 {
        Animated::Static(first)
    } else {
        let pruned = prune_step_samples_1d(samples, 0.05);
        Animated::Keyframes(Keyframes {
            keyframes: pruned
                .into_iter()
                .map(|(t, v)| Keyframe::with_easing(round3(t), round2(v), Easing::Step))
                .collect(),
        })
    }
}

fn parse_timeline_tags(
    r: &mut SwfReader<'_>,
    ctx: &mut SwfDecodeContext,
    expected_frames: u32,
    is_root: bool,
    stage_offset: [f32; 2],
) -> Result<ParsedTimeline, SwfImportError> {
    let mut frame_idx: u32 = 0;
    let mut frame_has_stop = false;
    let mut raw_frame_to_time: Vec<f32> = Vec::new();
    let mut frame_labels: Vec<(u32, String)> = Vec::new();
    let mut on_enter: Vec<InteractiveAction> = Vec::new();
    let mut last_nonzero_actions: Option<(u32, Vec<InteractiveAction>)> = None;
    let mut active_by_depth: BTreeMap<u16, ActiveInstance> = BTreeMap::new();
    let mut finished_instances: Vec<ActiveInstance> = Vec::new();
    let mut local_sfx: Vec<(f32, u16, Option<u32>, bool)> = Vec::new();
    let mut local_stream: Option<SwfStreamAudioAccum> = None;
    let mut instance_seq: usize = 0;
    let frame_dt = 1.0 / ctx.fps;

    while r.remaining() >= 2 {
        let code_and_len = r.read_u16()?;
        let tag_code = code_and_len >> 6;
        let short_len = (code_and_len & 0x3F) as usize;
        let tag_len = if short_len == 0x3F {
            r.read_u32()? as usize
        } else {
            short_len
        };

        if tag_len > r.remaining() {
            break;
        }
        let tag_bytes = r.read_slice(tag_len)?;

        match tag_code {
            0 => {
                // End tag
                break;
            }
            1 => {
                // ShowFrame
                let t = frame_idx as f32 * frame_dt;
                if is_root {
                    raw_frame_to_time.push(t);
                }
                for inst in active_by_depth.values_mut() {
                    inst.snapshot(t);
                }
                // Classic Flash pattern: a root frame with `stop()` hosting a multi-second MovieClip
                // (e.g., an ending finale sprite that calls `_root.play()` when done). Hold the root
                // timeline for the sprite's duration so it plays in full instead of flashing for 1 frame.
                if is_root && frame_has_stop && frame_idx > 0 {
                    let mut hold_dur: f32 = 0.0;
                    let mut has_new_button = false;
                    for inst in active_by_depth.values() {
                        if (inst.start_time - t).abs() < frame_dt * 0.5 {
                            if inst.interaction.is_some() {
                                has_new_button = true;
                            }
                            if inst.symbol_id.starts_with("swf_sprite_")
                                && ctx.sprite_play_modes.get(&inst.symbol_id)
                                    != Some(&SymbolPlayMode::SingleFrame)
                            {
                                if let Some(sym) = ctx.symbols.iter().find(|s| s.id == inst.symbol_id) {
                                    if sym.duration > frame_dt * 4.0 && sym.duration <= 360.0 {
                                        hold_dur = hold_dur.max(sym.duration);
                                    }
                                }
                            }
                        }
                    }
                    if hold_dur == 0.0 && has_new_button {
                        hold_dur = 2.5;
                    }
                    let extra_frames = ((hold_dur / frame_dt).round() as u32).saturating_sub(1);
                    if extra_frames > 0 {
                        let orig_frame_idx = frame_idx;
                        frame_idx += extra_frames;
                        let t_end = frame_idx as f32 * frame_dt;
                        for inst in active_by_depth.values_mut() {
                            inst.end_time = t_end;
                        }
                        if let Some((f, _)) = &mut last_nonzero_actions {
                            if *f == orig_frame_idx {
                                *f = frame_idx;
                            }
                        }
                    }
                }
                frame_has_stop = false;
                frame_idx += 1;
            }
            9 if is_root => {
                // SetBackgroundColor
                if tag_bytes.len() >= 3 {
                    ctx.background = [tag_bytes[0], tag_bytes[1], tag_bytes[2], 255];
                }
            }
            2 | 22 | 32 | 83 if is_root => {
                // DefineShape / DefineShape2 / DefineShape3 / DefineShape4
                let version = match tag_code {
                    2 => 1,
                    22 => 2,
                    32 => 3,
                    _ => 4,
                };
                if let Ok((char_id, symbol)) = parse_define_shape(tag_bytes, version, &ctx.images) {
                    ctx.char_to_symbol.insert(char_id, symbol.id.clone());
                    ctx.symbols.push(symbol);
                    ctx.shape_count += 1;
                }
            }
            46 | 84 if is_root => {
                // DefineMorphShape (46) / DefineMorphShape2 (84) -> native path_keyframes
                let is_v2 = tag_code == 84;
                if let Ok((char_id, symbol)) = parse_define_morph_shape(tag_bytes, is_v2) {
                    ctx.char_to_symbol.insert(char_id, symbol.id.clone());
                    ctx.symbols.push(symbol);
                    ctx.morph_count += 1;
                }
            }
            34 if is_root => {
                // DefineButton2 -> native VectorSymbol with button_state slots + LayerInteraction
                if let Ok((btn_id, symbol, interaction)) =
                    parse_define_button2(tag_bytes, &ctx.char_to_symbol, ctx.fps)
                {
                    ctx.char_to_symbol.insert(btn_id, symbol.id.clone());
                    ctx.button_interactions.insert(btn_id, interaction);
                    ctx.symbols.push(symbol);
                    ctx.button_count += 1;
                }
            }
            37 if is_root => {
                // DefineEditText -> native VectorSymbol carrying TextStyle
                if let Ok((txt_id, symbol)) = parse_define_edit_text(tag_bytes) {
                    ctx.char_to_symbol.insert(txt_id, symbol.id.clone());
                    ctx.symbols.push(symbol);
                    ctx.text_count += 1;
                }
            }
            12 => {
                // DoAction (AVM1 frame timeline actions -> native InteractiveAction)
                // Automatically bypasses classic Flash Loading Preloaders (`WaitForFrame` / `_framesloaded`)
                // on frames 0-2 so movies never freeze on the Loading screen.
                let acts = parse_avm1_actions(tag_bytes, ctx.fps, frame_idx);
                ctx.action_count += acts.len();
                if frame_idx == 0 {
                    on_enter.extend(acts);
                } else if !acts.is_empty() {
                    if acts.iter().any(|a| matches!(a, InteractiveAction::Stop)) {
                        frame_has_stop = true;
                    }
                    match &mut last_nonzero_actions {
                        Some((f, existing)) if *f == frame_idx => existing.extend(acts),
                        _ => last_nonzero_actions = Some((frame_idx, acts)),
                    }
                }
            }
            72 | 82 => {
                // DoABC (Tag 72) / DoABC2 (Tag 82) — AS3 AVM2 bytecode -> native VF-Action
                let abc = crate::swf_abc::parse_and_transpile_do_abc(
                    tag_bytes,
                    tag_code == 82,
                    ctx.fps,
                );
                ctx.abc_blocks.push(abc);
            }
            76 => {
                // SymbolClass — maps SWF character IDs to AS3 class names
                ctx.symbol_classes
                    .extend(crate::swf_abc::parse_symbol_class(tag_bytes));
            }
            14 if is_root => {
                // DefineSound (MP3 or uncompressed PCM -> WAV)
                if let Ok((sound_id, audio)) = parse_define_sound(tag_bytes) {
                    ctx.sounds.insert(sound_id, audio);
                }
            }
            15 => {
                // StartSound -> parse SoundInfo (SyncStop, HasInPoint, HasOutPoint, HasLoops)
                let mut sr = SwfReader::new(tag_bytes);
                if let Ok(sound_id) = sr.read_u16() {
                    let flags = sr.read_u8().unwrap_or(0);
                    let sync_stop = (flags & 0x20) != 0;
                    let has_in_point = (flags & 0x01) != 0;
                    let has_out_point = (flags & 0x02) != 0;
                    let has_loops = (flags & 0x04) != 0;
                    if has_in_point {
                        let _ = sr.read_u32();
                    }
                    if has_out_point {
                        let _ = sr.read_u32();
                    }
                    let loop_count = if has_loops {
                        sr.read_u16().ok().map(|v| v.max(1) as u32)
                    } else {
                        None
                    };
                    let t = frame_idx as f32 * frame_dt;
                    if !is_root {
                        local_sfx.push((t, sound_id, loop_count, sync_stop));
                    } else if sync_stop {
                        let prefix = format!("swf_sfx_{sound_id}_");
                        for tr in ctx.audio_tracks.iter_mut().rev() {
                            if tr.id.starts_with(&prefix) && tr.stop_at.is_none() {
                                tr.stop_at = Some(t);
                                break;
                            }
                        }
                    } else if let Some(audio) = ctx.sounds.get(&sound_id) {
                        ctx.audio_tracks.push(AudioTrack {
                            id: format!("swf_sfx_{}_{}", sound_id, ctx.audio_tracks.len() + 1),
                            source: format!("swf_audio/{}", audio.filename),
                            start: t,
                            volume: 0.9,
                            kind: "sfx".to_string(),
                            loop_count,
                            stop_at: None,
                        });
                    }
                }
            }
            18 | 45 => {
                // SoundStreamHead (18) / SoundStreamHead2 (45)
                if tag_bytes.len() >= 4 {
                    let stream_flags = tag_bytes[1];
                    let format = (stream_flags >> 4) & 0x0F;
                    let rate_code = (stream_flags >> 2) & 0x03;
                    let is_16bit = (stream_flags & 0x02) != 0;
                    let is_stereo = (stream_flags & 0x01) != 0;
                    let sample_rate = match rate_code {
                        0 => 5512,
                        1 => 11025,
                        2 => 22050,
                        _ => 44100,
                    };
                    let accum = SwfStreamAudioAccum {
                        format,
                        sample_rate,
                        channels: if is_stereo { 2 } else { 1 },
                        bits_per_sample: if is_16bit { 16 } else { 8 },
                        start_frame: None,
                        data: Vec::new(),
                    };
                    if is_root {
                        ctx.stream_audio = Some(accum);
                    } else {
                        local_stream = Some(accum);
                    }
                }
            }
            19 => {
                // SoundStreamBlock
                let target_stream = if is_root {
                    &mut ctx.stream_audio
                } else {
                    &mut local_stream
                };
                if let Some(stream) = target_stream {
                    if stream.start_frame.is_none() {
                        stream.start_frame = Some(frame_idx);
                    }
                    if stream.format == 2 {
                        // MP3 stream block: skip 4-byte SampleCount (u16) + SeekSamples (i16)
                        if tag_bytes.len() > 4 {
                            stream.data.extend_from_slice(&tag_bytes[4..]);
                        }
                    } else {
                        stream.data.extend_from_slice(tag_bytes);
                    }
                }
            }
            60 if is_root => {
                // DefineVideoStream (Tag 60) -> native VideoLayer VectorSymbol
                let mut vr = SwfReader::new(tag_bytes);
                if vr.remaining() >= 10 {
                    let char_id = vr.read_u16()?;
                    let _num_frames = vr.read_u16()?;
                    let width = vr.read_u16()? as u32;
                    let height = vr.read_u16()? as u32;
                    let _flags = vr.read_u8()?;
                    let codec_id = vr.read_u8()?;
                    let has_alpha = codec_id == 5;
                    let ext = if has_alpha { "webm" } else { "mp4" };
                    let sym_id = format!("swf_video_{char_id}");
                    let vid_layer = Layer {
                        id: format!("video_{char_id}"),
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
                        video: Some(VideoLayer {
                            source: format!("swf_video/swf_video_{char_id}.{ext}"),
                            width: width.max(16),
                            height: height.max(16),
                            start: 0.0,
                            loop_video: false,
                            muted: true,
                        }),
                        image: None,
                        color_transform: None,
                        skew: None,
                    };
                    ctx.char_to_symbol.insert(char_id, sym_id.clone());
                    ctx.symbols.push(VectorSymbol {
                        id: sym_id,
                        duration: 0.0,
                        parts: Vec::new(),
                        layers: vec![vid_layer],
                        default_slots: HashMap::new(),
            glyph_runs: Vec::new(),
                    });
                    ctx.videos.insert(
                        char_id,
                        SwfVideoStreamAccum {
                            char_id,
                            width: width.max(16),
                            height: height.max(16),
                            codec_id,
                            frames: Vec::new(),
                        },
                    );
                }
            }
            61 if is_root => {
                // VideoFrame (Tag 61)
                let mut vr = SwfReader::new(tag_bytes);
                if vr.remaining() >= 4 {
                    let stream_id = vr.read_u16()?;
                    let frame_num = vr.read_u16()?;
                    let pkt = vr.read_slice(vr.remaining())?.to_vec();
                    if let Some(acc) = ctx.videos.get_mut(&stream_id) {
                        acc.frames.push((frame_num, pkt));
                    }
                }
            }
            8 if is_root => {
                // JPEGTables (Tag 8): shared quantization/Huffman tables for Tag 6 DefineBits
                if !tag_bytes.is_empty() {
                    let mut tbl = tag_bytes.to_vec();
                    // Strip trailing EOI (FF D9) so it splices cleanly with Tag 6 image scan data
                    if tbl.len() >= 2 && tbl[tbl.len() - 2] == 0xFF && tbl[tbl.len() - 1] == 0xD9 {
                        tbl.truncate(tbl.len() - 2);
                    }
                    ctx.jpeg_tables = Some(tbl);
                }
            }
            6 if is_root => {
                // DefineBits (Tag 6): legacy Flash 4/5/6 JPEG referencing global JPEGTables (Tag 8)
                if let Ok((img, sym)) = parse_define_bits_v1(tag_bytes, ctx.jpeg_tables.as_deref()) {
                    ctx.char_to_symbol.insert(img.char_id, sym.id.clone());
                    ctx.symbols.push(sym);
                    ctx.images.insert(img.char_id, img);
                }
            }
            20 | 36 if is_root => {
                // DefineBitsLossless (20) / DefineBitsLossless2 (36) -> pure-Rust PNG + ImageLayer symbol
                let has_alpha = tag_code == 36;
                if let Ok((img, sym)) = parse_define_bits_lossless(tag_bytes, has_alpha) {
                    ctx.char_to_symbol.insert(img.char_id, sym.id.clone());
                    ctx.symbols.push(sym);
                    ctx.images.insert(img.char_id, img);
                }
            }
            21 | 35 if is_root => {
                // DefineBitsJPEG2 (21) / DefineBitsJPEG3 (35) -> JPEG/PNG + ImageLayer symbol
                let is_v3 = tag_code == 35;
                if let Ok((img, sym)) = parse_define_bits_jpeg(tag_bytes, is_v3) {
                    ctx.char_to_symbol.insert(img.char_id, sym.id.clone());
                    ctx.symbols.push(sym);
                    ctx.images.insert(img.char_id, img);
                }
            }
            10 | 48 | 75 if is_root => {
                // DefineFont (10) / DefineFont2 (48) / DefineFont3 (75) -> glyph Bézier contours
                let version = match tag_code {
                    10 => 1,
                    48 => 2,
                    _ => 3,
                };
                if let Ok((font_id, font_def)) = parse_define_font(tag_bytes, version) {
                    ctx.fonts.insert(font_id, font_def);
                }
            }
            11 | 33 if is_root => {
                // DefineText (11) / DefineText2 (33) -> ultra-compact GlyphRun + shared Project.glyph_fonts!
                let is_v2 = tag_code == 33;
                if let Ok((char_id, sym)) = parse_define_text(
                    tag_bytes,
                    is_v2,
                    &ctx.fonts,
                    &mut ctx.glyph_fonts,
                ) {
                    ctx.char_to_symbol.insert(char_id, sym.id.clone());
                    ctx.symbols.push(sym);
                    ctx.text_count += 1;
                }
            }
            39 if is_root => {
                // DefineSprite (MovieClip)
                let mut sr = SwfReader::new(tag_bytes);
                if sr.remaining() >= 4 {
                    let sprite_id = sr.read_u16()?;
                    let sprite_frames = sr.read_u16()?.max(1) as u32;
                    let sub = parse_timeline_tags(&mut sr, ctx, sprite_frames, false, [0.0, 0.0])?;
                    let sym_id = format!("swf_sprite_{sprite_id}");
                    let sym_dur = (sub.frame_count.max(1) as f32 * frame_dt).max(frame_dt);
                    if has_stop_without_play(&sub.on_enter) {
                        ctx.sprite_play_modes
                            .insert(sym_id.clone(), SymbolPlayMode::SingleFrame);
                    } else if has_stop_without_play(&sub.on_exit) {
                        ctx.sprite_play_modes
                            .insert(sym_id.clone(), SymbolPlayMode::PlayOnce);
                    }
                    if !sub.local_sfx.is_empty() {
                        ctx.sprite_sfx.insert(sym_id.clone(), sub.local_sfx);
                    }
                    if let Some(stream) = sub.local_stream {
                        let stream_id = format!("swf_stream_s{sprite_id}");
                        if let Some((audio, track)) = stream.finalize_with_id(ctx.fps, &stream_id, 0.0) {
                            ctx.sprite_streams
                                .insert(sym_id.clone(), (audio.filename.clone(), track.start));
                            ctx.sprite_stream_audio.push(audio);
                        }
                    }
                    ctx.char_to_symbol.insert(sprite_id, sym_id.clone());
                    ctx.symbols.push(VectorSymbol {
                        id: sym_id,
                        duration: sym_dur,
                        parts: Vec::new(),
                        layers: sub.layers,
                        default_slots: HashMap::new(),
            glyph_runs: Vec::new(),
                    });
                    ctx.sprite_count += 1;
                }
            }
            4 => {
                // PlaceObject v1 (Tag 4, used in SWF v1-v4): char_id(u16), depth(u16), matrix, optional cxform
                let mut pr = SwfReader::new(tag_bytes);
                if let (Ok(char_id), Ok(depth), Ok(mat)) =
                    (pr.read_u16(), pr.read_u16(), pr.read_matrix())
                {
                    let cxform = if pr.remaining() > 0 {
                        pr.read_cxform().ok()
                    } else {
                        None
                    };
                    let t = frame_idx as f32 * frame_dt;
                    if let Some(old) = active_by_depth.remove(&depth) {
                        finished_instances.push(old);
                    }
                    if let Some(sym_id) = ctx.char_to_symbol.get(&char_id).cloned() {
                        instance_seq += 1;
                        let layer_id = format!("d{depth}_{sym_id}_{instance_seq}");
                        let (pos, scale, rot, skew) = decompose_matrix_with_skew(mat, stage_offset);
                        let opacity = cxform.map(|c| c.alpha()).unwrap_or(1.0);
                        let color_transform = cxform.and_then(|c| c.to_rgb_tint());
                        let interaction = ctx.button_interactions.get(&char_id).cloned();
                        active_by_depth.insert(
                            depth,
                            ActiveInstance {
                                layer_id,
                                symbol_id: sym_id,
                                depth,
                                clip_depth: None,
                                blend_mode: BlendMode::Normal,
                                filters: Vec::new(),
                                color_transform,
                                skew,
                                interaction,
                                start_time: t,
                                end_time: t,
                                pos_samples: Vec::new(),
                                scale_samples: Vec::new(),
                                rot_samples: Vec::new(),
                                opacity_samples: Vec::new(),
                                ratio_samples: Vec::new(),
                                current_pos: pos,
                                current_scale: scale,
                                current_rot: rot,
                                current_opacity: opacity,
                                current_ratio: None,
                            },
                        );
                    }
                }
            }
            26 | 70 => {
                // PlaceObject2 (26) / PlaceObject3 (70)
                let is_v3 = tag_code == 70;
                if let Ok(place) = parse_place_object(tag_bytes, is_v3, ctx.swf_version) {
                    let t = frame_idx as f32 * frame_dt;
                    let decomposed = place.matrix.map(|m| decompose_matrix_with_skew(m, stage_offset));

                    if place.move_flag && place.character_id.is_none() {
                        // Modify existing instance at depth
                        if let Some(inst) = active_by_depth.get_mut(&place.depth) {
                            if let Some((pos, scale, rot, skew)) = decomposed {
                                inst.current_pos = pos;
                                inst.current_scale = scale;
                                inst.current_rot = rot;
                                inst.skew = skew;
                            }
                            if let Some(cx) = place.cxform {
                                inst.current_opacity = cx.alpha();
                                if let Some(ct) = cx.to_rgb_tint() {
                                    inst.color_transform = Some(ct);
                                }
                            }
                            if let Some(bm) = place.blend_mode {
                                inst.blend_mode = bm;
                            }
                            if !place.filters.is_empty() {
                                inst.filters = place.filters;
                            }
                            if let Some(ratio) = place.ratio {
                                inst.current_ratio = Some(ratio);
                            }
                        }
                    } else if let Some(char_id) = place.character_id {
                        // SWF spec: when `move_flag == true && has_character == true`, replace the character
                        // at `depth` while INHERITING any omitted matrix/cxform/blend/clip/filters/ratio
                        // from the previous instance at that depth!
                        let prev = active_by_depth.remove(&place.depth);
                        let inherited = if place.move_flag { prev.as_ref() } else { None };
                        if let Some(sym_id) = ctx.char_to_symbol.get(&char_id).cloned() {
                            instance_seq += 1;
                            let layer_id = place
                                .name
                                .as_deref()
                                .map(sanitize_id)
                                .filter(|s| !s.is_empty())
                                .map(|s| format!("{s}_d{}_{}", place.depth, instance_seq))
                                .unwrap_or_else(|| format!("d{}_{}_{}", place.depth, sym_id, instance_seq));
                            let (pos, scale, rot, skew) = decomposed.unwrap_or_else(|| {
                                if let Some(old) = inherited {
                                    (old.current_pos, old.current_scale, old.current_rot, old.skew)
                                } else {
                                    (stage_offset, [1.0, 1.0], 0.0, None)
                                }
                            });
                            let opacity = if place.initial_hidden {
                                0.0
                            } else {
                                place
                                    .cxform
                                    .map(|c| c.alpha())
                                    .or_else(|| inherited.map(|o| o.current_opacity))
                                    .unwrap_or(1.0)
                            };
                            let color_transform = place
                                .cxform
                                .and_then(|c| c.to_rgb_tint())
                                .or_else(|| inherited.and_then(|o| o.color_transform));
                            let blend_mode = place
                                .blend_mode
                                .or_else(|| inherited.map(|o| o.blend_mode))
                                .unwrap_or(BlendMode::Normal);
                            let clip_depth = place
                                .clip_depth
                                .or_else(|| inherited.and_then(|o| o.clip_depth));
                            let filters = if !place.filters.is_empty() {
                                place.filters
                            } else {
                                inherited.map(|o| o.filters.clone()).unwrap_or_default()
                            };
                            let current_ratio = place
                                .ratio
                                .or_else(|| inherited.and_then(|o| o.current_ratio));
                            let interaction = ctx.button_interactions.get(&char_id).cloned();
                            active_by_depth.insert(
                                place.depth,
                                ActiveInstance {
                                    layer_id,
                                    symbol_id: sym_id,
                                    depth: place.depth,
                                    clip_depth,
                                    blend_mode,
                                    filters,
                                    color_transform,
                                    skew,
                                    interaction,
                                    start_time: t,
                                    end_time: t,
                                    pos_samples: Vec::new(),
                                    scale_samples: Vec::new(),
                                    rot_samples: Vec::new(),
                                    opacity_samples: Vec::new(),
                                    ratio_samples: Vec::new(),
                                    current_pos: pos,
                                    current_scale: scale,
                                    current_rot: rot,
                                    current_opacity: opacity,
                                    current_ratio,
                                },
                            );
                        }
                        if let Some(old) = prev {
                            finished_instances.push(old);
                        }
                    }
                }
            }
            28 | 5 => {
                // RemoveObject2 (28) / RemoveObject (5)
                let mut rr = SwfReader::new(tag_bytes);
                let depth = if tag_code == 5 {
                    let _char_id = rr.read_u16()?;
                    rr.read_u16()?
                } else {
                    rr.read_u16()?
                };
                if let Some(old) = active_by_depth.remove(&depth) {
                    finished_instances.push(old);
                }
            }
            43 => {
                // FrameLabel
                let mut lr = SwfReader::new(tag_bytes);
                if let Ok(label) = lr.read_cstr() {
                    if !label.is_empty() {
                        frame_labels.push((frame_idx, label));
                    }
                }
            }
            _ => {
                // Unhandled metadata/script/font tags are skipped cleanly without failing import
            }
        }
    }

    // Flush remaining active instances
    let final_frames = frame_idx.max(expected_frames).max(1);
    let total_duration = final_frames as f32 / ctx.fps;
    for (_, mut inst) in active_by_depth {
        if inst.pos_samples.is_empty() {
            inst.snapshot(inst.start_time);
        }
        finished_instances.push(inst);
    }

    // Sort by SWF depth ascending (painter's order: low depth = background, high depth = foreground)
    finished_instances.sort_by_key(|i| (i.depth, (i.start_time * 1000.0) as i64));

    // Attach DefineSprite-local StartSound & SoundStream tracks offset by each root placement's start_time
    if is_root {
        for inst in &finished_instances {
            let play_mode = ctx
                .sprite_play_modes
                .get(&inst.symbol_id)
                .cloned()
                .unwrap_or(SymbolPlayMode::Loop);
            if play_mode == SymbolPlayMode::SingleFrame {
                continue;
            }
            if let Some(sfx_list) = ctx.sprite_sfx.get(&inst.symbol_id) {
                for &(local_t, sound_id, loop_count, sync_stop) in sfx_list {
                    let abs_t = inst.start_time + local_t;
                    if abs_t > inst.end_time + frame_dt {
                        continue;
                    }
                    if sync_stop {
                        let prefix = format!("swf_sfx_{sound_id}_");
                        for tr in ctx.audio_tracks.iter_mut().rev() {
                            if tr.id.starts_with(&prefix) && tr.stop_at.is_none() {
                                tr.stop_at = Some(abs_t);
                                break;
                            }
                        }
                    } else if let Some(audio) = ctx.sounds.get(&sound_id) {
                        ctx.audio_tracks.push(AudioTrack {
                            id: format!("swf_sfx_{}_{}", sound_id, ctx.audio_tracks.len() + 1),
                            source: format!("swf_audio/{}", audio.filename),
                            start: abs_t,
                            volume: 0.9,
                            kind: "sfx".to_string(),
                            loop_count,
                            stop_at: None,
                        });
                    }
                }
            }
            if let Some((filename, stream_offset)) = ctx.sprite_streams.get(&inst.symbol_id) {
                let abs_t = inst.start_time + *stream_offset;
                ctx.audio_tracks.push(AudioTrack {
                    id: format!("swf_stream_{}_{}", inst.symbol_id, ctx.audio_tracks.len() + 1),
                    source: format!("swf_audio/{filename}"),
                    start: abs_t,
                    volume: 0.9,
                    kind: "bgm".to_string(),
                    loop_count: None,
                    stop_at: None,
                });
            }
        }
    }

    // Resolve Flash clip_depth masks -> VectorFilm `is_mask` / `masked_by` (requiring BOTH depth range AND time overlap!)
    let mut active_masks: Vec<(u16, f32, f32, String)> = Vec::new();
    let mut layers = Vec::with_capacity(finished_instances.len());
    for inst in finished_instances {
        active_masks.retain(|(max_depth, _, _, _)| inst.depth <= *max_depth);
        let masked_by = if inst.clip_depth.is_some() {
            None
        } else {
            active_masks
                .iter()
                .rev()
                .find(|(_, m_start, m_end, _)| *m_start <= inst.end_time + frame_dt && inst.start_time <= *m_end + frame_dt)
                .map(|(_, _, _, id)| id.clone())
        };
        if let Some(cd) = inst.clip_depth {
            active_masks.push((cd, inst.start_time, inst.end_time, inst.layer_id.clone()));
        }
        let default_play_mode = ctx
            .sprite_play_modes
            .get(&inst.symbol_id)
            .cloned()
            .unwrap_or(SymbolPlayMode::Loop);
        layers.push(inst.into_layer(total_duration, masked_by, frame_dt, default_play_mode));
    }

    let mut on_exit = match last_nonzero_actions {
        Some((f, acts)) if frame_idx > 0 && f + 1 >= frame_idx => acts,
        _ => Vec::new(),
    };

    // If root `stop()`-frame holds extended `frame_idx`, remap raw SWF `GotoFrame(N)` timestamps
    // on root actions & button interactions so PLAY / REPLAY / scene-jump buttons land on the
    // exact remapped timestamp instead of an earlier frame.
    if is_root && !raw_frame_to_time.is_empty() && frame_idx > raw_frame_to_time.len() as u32 {
        let remap_acts = |acts: &mut [InteractiveAction]| {
            for a in acts.iter_mut() {
                match a {
                    InteractiveAction::GotoAndStop { time: Some(t), .. }
                    | InteractiveAction::GotoAndPlay { time: Some(t), .. } => {
                        let raw_f = (*t * ctx.fps).round() as usize;
                        if let Some(&mapped_t) = raw_frame_to_time.get(raw_f) {
                            *t = mapped_t;
                        }
                    }
                    _ => {}
                }
            }
        };
        let remap_inter = |inter: &mut LayerInteraction| {
            remap_acts(&mut inter.on_click);
            remap_acts(&mut inter.on_press);
            remap_acts(&mut inter.on_release);
        };
        remap_acts(&mut on_enter);
        remap_acts(&mut on_exit);
        for l in &mut layers {
            if let Some(inter) = &mut l.interaction {
                remap_inter(inter);
            }
        }
        for sym in &mut ctx.symbols {
            for l in &mut sym.layers {
                if let Some(inter) = &mut l.interaction {
                    remap_inter(inter);
                }
            }
        }
    }

    Ok(ParsedTimeline {
        layers,
        frame_count: final_frames,
        frame_labels,
        on_enter,
        on_exit,
        local_sfx,
        local_stream,
    })
}

// ============================================================================
// PlaceObject2 / PlaceObject3
// ============================================================================

struct PlaceObjectData {
    move_flag: bool,
    depth: u16,
    character_id: Option<u16>,
    matrix: Option<SwfMatrix>,
    cxform: Option<SwfColorTransform>,
    ratio: Option<f32>,
    name: Option<String>,
    clip_depth: Option<u16>,
    blend_mode: Option<BlendMode>,
    filters: Vec<LayerFilter>,
    initial_hidden: bool,
}

fn avm1_sets_self_invisible(bytes: &[u8]) -> bool {
    let mut r = SwfReader::new(bytes);
    let mut pushed_empty_target = false;
    let mut pushed_vis_prop = false;
    let mut pushed_zero_val = false;
    while r.remaining() >= 1 {
        let code = match r.read_u8() {
            Ok(c) => c,
            Err(_) => break,
        };
        if code == 0x00 {
            break;
        }
        let payload: &[u8] = if code >= 0x80 {
            let len = match r.read_u16() {
                Ok(l) => l as usize,
                Err(_) => break,
            };
            match r.read_slice(len) {
                Ok(s) => s,
                Err(_) => break,
            }
        } else {
            &[]
        };
        match code {
            0x96 => {
                // ActionPush: inspect typed values on stack
                let mut pr = SwfReader::new(payload);
                while pr.remaining() >= 1 {
                    let ty = match pr.read_u8() {
                        Ok(t) => t,
                        Err(_) => break,
                    };
                    match ty {
                        0 => {
                            if let Ok(s) = pr.read_cstr() {
                                if s.is_empty() {
                                    pushed_empty_target = true;
                                } else if s.eq_ignore_ascii_case("_visible") {
                                    pushed_vis_prop = true;
                                }
                            }
                        }
                        1 => {
                            if let Ok(b) = pr.read_slice(4) {
                                let v = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                                if (v - 7.0).abs() < 0.01 {
                                    pushed_vis_prop = true;
                                } else if v == 0.0 {
                                    pushed_zero_val = true;
                                }
                            }
                        }
                        2 | 3 => {}
                        4 => {
                            let _ = pr.read_u8();
                        }
                        5 => {
                            if let Ok(v) = pr.read_u8() {
                                if v == 0 {
                                    pushed_zero_val = true;
                                }
                            }
                        }
                        6 => {
                            if let Ok(b) = pr.read_slice(8) {
                                // SWF double is two u32 words in high-low order (IEEE 754)
                                let v = f64::from_le_bytes([b[4], b[5], b[6], b[7], b[0], b[1], b[2], b[3]]);
                                if (v - 7.0).abs() < 0.01 {
                                    pushed_vis_prop = true;
                                } else if v == 0.0 {
                                    pushed_zero_val = true;
                                }
                            }
                        }
                        7 => {
                            if let Ok(v) = pr.read_u32() {
                                if v == 7 {
                                    pushed_vis_prop = true;
                                } else if v == 0 {
                                    pushed_zero_val = true;
                                }
                            }
                        }
                        8 => {
                            let _ = pr.read_u8();
                        }
                        9 => {
                            let _ = pr.read_u16();
                        }
                        _ => break,
                    }
                }
            }
            0x23 => {
                // ActionSetProperty: setProperty("", 7 (_visible), 0)
                if pushed_empty_target && pushed_vis_prop && pushed_zero_val {
                    return true;
                }
                pushed_empty_target = false;
                pushed_vis_prop = false;
                pushed_zero_val = false;
            }
            0x4F => {
                // ActionSetMember: this._visible = false / 0
                if pushed_vis_prop && pushed_zero_val {
                    return true;
                }
                pushed_vis_prop = false;
                pushed_zero_val = false;
            }
            _ => {}
        }
    }
    false
}

fn parse_clip_actions_hides_on_load(r: &mut SwfReader<'_>, swf_version: u8) -> bool {
    if r.remaining() < 4 {
        return false;
    }
    let _reserved = match r.read_u16() {
        Ok(v) => v,
        Err(_) => return false,
    };
    let _all_flags = if swf_version >= 6 {
        match r.read_u32() {
            Ok(v) => v,
            Err(_) => return false,
        }
    } else {
        match r.read_u16() {
            Ok(v) => v as u32,
            Err(_) => return false,
        }
    };
    loop {
        let ev_flags = if swf_version >= 6 {
            match r.read_u32() {
                Ok(v) => v,
                Err(_) => break,
            }
        } else {
            match r.read_u16() {
                Ok(v) => v as u32,
                Err(_) => break,
            }
        };
        if ev_flags == 0 {
            break;
        }
        let rec_size = match r.read_u32() {
            Ok(v) => v as usize,
            Err(_) => break,
        };
        if rec_size > r.remaining() {
            break;
        }
        let rec_bytes = match r.read_slice(rec_size) {
            Ok(s) => s,
            Err(_) => break,
        };
        // Bit 0 = ClipEventLoad (`onClipEvent(load)`)
        if (ev_flags & 0x0001) != 0 {
            let act_bytes = if swf_version >= 6 && (ev_flags & 0x0002_0000) != 0 && !rec_bytes.is_empty() {
                &rec_bytes[1..]
            } else {
                rec_bytes
            };
            if avm1_sets_self_invisible(act_bytes) {
                return true;
            }
        }
    }
    false
}

fn parse_place_object(
    bytes: &[u8],
    is_v3: bool,
    swf_version: u8,
) -> Result<PlaceObjectData, SwfImportError> {
    let mut r = SwfReader::new(bytes);
    let flags1 = r.read_u8()?;
    let flags2 = if is_v3 { r.read_u8()? } else { 0 };

    let has_clip_actions = (flags1 & 0x80) != 0;
    let has_clip_depth = (flags1 & 0x40) != 0;
    let has_name = (flags1 & 0x20) != 0;
    let has_ratio = (flags1 & 0x10) != 0;
    let has_cxform = (flags1 & 0x08) != 0;
    let has_matrix = (flags1 & 0x04) != 0;
    let has_char = (flags1 & 0x02) != 0;
    let move_flag = (flags1 & 0x01) != 0;

    let has_visible = (flags2 & 0x20) != 0;
    let has_image = (flags2 & 0x10) != 0;
    let has_class_name = (flags2 & 0x08) != 0;
    let has_cache_as_bitmap = (flags2 & 0x04) != 0;
    let has_blend_mode = (flags2 & 0x02) != 0;
    let has_filter_list = (flags2 & 0x01) != 0;

    let depth = r.read_u16()?;
    if is_v3 && (has_class_name || (has_image && has_char)) {
        let _ = r.read_cstr()?;
    }
    let character_id = if has_char { Some(r.read_u16()?) } else { None };
    let matrix = if has_matrix { Some(r.read_matrix()?) } else { None };
    let cxform = if has_cxform {
        Some(r.read_cxform()?)
    } else {
        None
    };
    let ratio = if has_ratio {
        Some((r.read_u16()? as f32 / 65535.0).clamp(0.0, 1.0))
    } else {
        None
    };
    let name = if has_name { Some(r.read_cstr()?) } else { None };
    let clip_depth = if has_clip_depth {
        Some(r.read_u16()?)
    } else {
        None
    };
    let filters = if is_v3 && has_filter_list {
        parse_filter_list(&mut r).unwrap_or_default()
    } else {
        Vec::new()
    };
    let blend_mode = if is_v3 && has_blend_mode && r.remaining() >= 1 {
        let bm = r.read_u8()?;
        Some(map_swf_blend_mode(bm))
    } else {
        None
    };
    if is_v3 && has_cache_as_bitmap && r.remaining() >= 1 {
        let _ = r.read_u8()?;
    }
    let mut initial_hidden = false;
    if is_v3 && has_visible && r.remaining() >= 1 {
        if r.read_u8()? == 0 {
            initial_hidden = true;
        }
        if r.remaining() >= 4 {
            let _ = r.read_rgba();
        }
    }
    if has_clip_actions && parse_clip_actions_hides_on_load(&mut r, swf_version) {
        initial_hidden = true;
    }

    Ok(PlaceObjectData {
        move_flag,
        depth,
        character_id,
        matrix,
        cxform,
        ratio,
        name,
        clip_depth,
        blend_mode,
        filters,
        initial_hidden,
    })
}

fn parse_filter_list(r: &mut SwfReader<'_>) -> Result<Vec<LayerFilter>, SwfImportError> {
    let count = r.read_u8()?;
    let mut filters = Vec::new();
    for _ in 0..count {
        let filter_id = r.read_u8()?;
        match filter_id {
            0 => {
                // DropShadowFilter: RGBA (4) + blurX (16.16) + blurY (16.16) + angle (16.16) + distance (16.16) + strength (8.8) + flags (1)
                let color = r.read_rgba()?;
                let blur_x = r.read_u32()? as i32 as f32 / 65536.0;
                let blur_y = r.read_u32()? as i32 as f32 / 65536.0;
                let angle = r.read_u32()? as i32 as f32 / 65536.0;
                let distance = r.read_u32()? as i32 as f32 / 65536.0;
                let _strength = r.read_u16()?;
                let _flags = r.read_u8()?;
                filters.push(LayerFilter::DropShadow {
                    offset: [distance * angle.cos(), distance * angle.sin()],
                    blur: ((blur_x + blur_y) * 0.5).max(0.0),
                    color: Animated::Static(color),
                });
            }
            1 => {
                // BlurFilter: blurX (16.16) + blurY (16.16) + flags (1)
                let blur_x = r.read_u32()? as i32 as f32 / 65536.0;
                let blur_y = r.read_u32()? as i32 as f32 / 65536.0;
                let _flags = r.read_u8()?;
                filters.push(LayerFilter::Blur {
                    radius: ((blur_x + blur_y) * 0.5).max(0.0),
                });
            }
            2 => {
                // GlowFilter: RGBA (4) + blurX (16.16) + blurY (16.16) + strength (8.8) + flags (1)
                let color = r.read_rgba()?;
                let blur_x = r.read_u32()? as i32 as f32 / 65536.0;
                let blur_y = r.read_u32()? as i32 as f32 / 65536.0;
                let strength = (r.read_u16()? as f32 / 256.0).clamp(0.1, 3.0);
                let _flags = r.read_u8()?;
                filters.push(LayerFilter::Glow {
                    blur: ((blur_x + blur_y) * 0.5).max(0.0),
                    color: Animated::Static(color),
                    strength,
                });
            }
            3 => {
                let _ = r.read_slice(27)?;
            }
            6 => {
                let _ = r.read_slice(80)?;
            }
            _ => return Err(SwfImportError::UnexpectedEof("unknown filter")),
        }
    }
    Ok(filters)
}

fn skip_filter_list(r: &mut SwfReader<'_>) -> Result<(), SwfImportError> {
    let _ = parse_filter_list(r)?;
    Ok(())
}

fn map_swf_blend_mode(code: u8) -> BlendMode {
    match code {
        3 => BlendMode::Multiply,
        4 => BlendMode::Screen,
        5 => BlendMode::Lighten,
        6 => BlendMode::Darken,
        8 => BlendMode::Add,
        13 => BlendMode::Overlay,
        _ => BlendMode::Normal,
    }
}

// ============================================================================
// DefineShape 1 / 2 / 3 / 4 -> Native VectorSymbol
// ============================================================================

#[derive(Debug, Clone)]
enum SwfEdge {
    Line([i32; 2], [i32; 2]),
    Quad([i32; 2], [i32; 2], [i32; 2]),
}

impl SwfEdge {
    fn start(&self) -> [i32; 2] {
        match *self {
            SwfEdge::Line(a, _) | SwfEdge::Quad(a, _, _) => a,
        }
    }

    fn end(&self) -> [i32; 2] {
        match *self {
            SwfEdge::Line(_, b) | SwfEdge::Quad(_, _, b) => b,
        }
    }

    fn reversed(&self) -> Self {
        match *self {
            SwfEdge::Line(a, b) => SwfEdge::Line(b, a),
            SwfEdge::Quad(a, c, b) => SwfEdge::Quad(b, c, a),
        }
    }
}

fn parse_define_shape(
    bytes: &[u8],
    version: u8,
    images: &BTreeMap<u16, SwfExtractedImage>,
) -> Result<(u16, VectorSymbol), SwfImportError> {
    let mut r = SwfReader::new(bytes);
    let shape_id = r.read_u16()?;
    let _bounds = r.read_rect()?;
    if version >= 4 {
        let _edge_bounds = r.read_rect()?;
        let _flags = r.read_u8()?;
    }

    let mut fill_styles = read_fill_style_array(&mut r, version, images)?;
    let mut line_styles = read_line_style_array(&mut r, version, images)?;

    r.align_byte();
    let mut num_fill_bits = r.read_ub(4)? as usize;
    let mut num_line_bits = r.read_ub(4)? as usize;

    let mut pen = [0i32; 2];
    let mut fill0: usize = 0;
    let mut fill1: usize = 0;
    let mut line: usize = 0;

    let mut fill_edges: BTreeMap<usize, Vec<SwfEdge>> = BTreeMap::new();
    let mut stroke_edges: BTreeMap<usize, Vec<SwfEdge>> = BTreeMap::new();
    let mut parts: Vec<SymbolPart> = Vec::new();
    let mut group_idx = 0usize;

    loop {
        let type_flag = r.read_ub(1)?;
        if type_flag == 0 {
            let state_new_styles = r.read_ub(1)? != 0;
            let state_line_style = r.read_ub(1)? != 0;
            let state_fill_style1 = r.read_ub(1)? != 0;
            let state_fill_style0 = r.read_ub(1)? != 0;
            let state_move_to = r.read_ub(1)? != 0;

            if !state_new_styles
                && !state_line_style
                && !state_fill_style1
                && !state_fill_style0
                && !state_move_to
            {
                // EndShapeRecord
                break;
            }

            if state_move_to {
                let move_bits = r.read_ub(5)? as usize;
                let dx = r.read_sb(move_bits)?;
                let dy = r.read_sb(move_bits)?;
                pen = [dx, dy];
            }
            if state_fill_style0 {
                fill0 = r.read_ub(num_fill_bits)? as usize;
            }
            if state_fill_style1 {
                fill1 = r.read_ub(num_fill_bits)? as usize;
            }
            if state_line_style {
                line = r.read_ub(num_line_bits)? as usize;
            }
            if state_new_styles {
                flush_shape_group(
                    &fill_styles,
                    &line_styles,
                    &mut fill_edges,
                    &mut stroke_edges,
                    &mut parts,
                    group_idx,
                );
                group_idx += 1;
                r.align_byte();
                fill_styles = read_fill_style_array(&mut r, version, images)?;
                line_styles = read_line_style_array(&mut r, version, images)?;
                r.align_byte();
                num_fill_bits = r.read_ub(4)? as usize;
                num_line_bits = r.read_ub(4)? as usize;
                fill0 = 0;
                fill1 = 0;
                line = 0;
            }
        } else {
            let straight_flag = r.read_ub(1)? != 0;
            let num_bits = (r.read_ub(4)? as usize) + 2;
            let edge = if straight_flag {
                let general_line = r.read_ub(1)? != 0;
                let (dx, dy) = if general_line {
                    (r.read_sb(num_bits)?, r.read_sb(num_bits)?)
                } else {
                    let vert_line = r.read_ub(1)? != 0;
                    if vert_line {
                        (0, r.read_sb(num_bits)?)
                    } else {
                        (r.read_sb(num_bits)?, 0)
                    }
                };
                let next = [pen[0] + dx, pen[1] + dy];
                let e = SwfEdge::Line(pen, next);
                pen = next;
                e
            } else {
                let cdx = r.read_sb(num_bits)?;
                let cdy = r.read_sb(num_bits)?;
                let adx = r.read_sb(num_bits)?;
                let ady = r.read_sb(num_bits)?;
                let ctrl = [pen[0] + cdx, pen[1] + cdy];
                let next = [ctrl[0] + adx, ctrl[1] + ady];
                let e = SwfEdge::Quad(pen, ctrl, next);
                pen = next;
                e
            };

            if fill1 > 0 {
                fill_edges.entry(fill1).or_default().push(edge.clone());
            }
            if fill0 > 0 {
                fill_edges.entry(fill0).or_default().push(edge.reversed());
            }
            if line > 0 {
                stroke_edges.entry(line).or_default().push(edge);
            }
        }
    }

    flush_shape_group(
        &fill_styles,
        &line_styles,
        &mut fill_edges,
        &mut stroke_edges,
        &mut parts,
        group_idx,
    );

    let sym = VectorSymbol {
        id: format!("swf_shape_{shape_id}"),
        duration: 0.0,
        parts,
        layers: Vec::new(),
        default_slots: HashMap::new(),
            glyph_runs: Vec::new(),
    };
    Ok((shape_id, sym))
}

fn flush_shape_group(
    fill_styles: &[VectorFill],
    line_styles: &[VectorStroke],
    fill_edges: &mut BTreeMap<usize, Vec<SwfEdge>>,
    stroke_edges: &mut BTreeMap<usize, Vec<SwfEdge>>,
    parts: &mut Vec<SymbolPart>,
    group_idx: usize,
) {
    // Emit filled contours first
    for (style_idx, edges) in std::mem::take(fill_edges) {
        if let Some(fill) = fill_styles.get(style_idx.saturating_sub(1)) {
            let d = stitch_edges_to_svg_d(edges, true);
            if !d.is_empty() {
                parts.push(SymbolPart {
                    id: format!("g{group_idx}_fill_{style_idx}"),
                    offset: [0.0, 0.0],
                    shape: VectorShape {
                        d: Some(d),
                        path_keyframes: Vec::new(),
                        loop_mode: LoopMode::None,
                        fill: Some(fill.clone()),
                        stroke: None,
                        deforms: Vec::new(),
                    },
                });
            }
        }
    }
    // Emit strokes on top (Flash painter's order)
    for (style_idx, edges) in std::mem::take(stroke_edges) {
        if let Some(stroke) = line_styles.get(style_idx.saturating_sub(1)) {
            let d = stitch_edges_to_svg_d(edges, false);
            if !d.is_empty() {
                parts.push(SymbolPart {
                    id: format!("g{group_idx}_stroke_{style_idx}"),
                    offset: [0.0, 0.0],
                    shape: VectorShape {
                        d: Some(d),
                        path_keyframes: Vec::new(),
                        loop_mode: LoopMode::None,
                        fill: None,
                        stroke: Some(stroke.clone()),
                        deforms: Vec::new(),
                    },
                });
            }
        }
    }
}

/// Stitches unordered directed SWF edges into ultra-compact relative SVG `d` (`M/m/h/v/l/q/z`).
/// Omits repeated command letters, strips redundant spaces before `-`, and quantizes to 0.5px.
fn stitch_edges_to_svg_d(mut edges: Vec<SwfEdge>, close_loops: bool) -> String {
    if edges.is_empty() {
        return String::new();
    }
    let mut used = vec![false; edges.len()];
    let mut by_start: HashMap<[i32; 2], Vec<usize>> = HashMap::new();
    for (i, e) in edges.iter().enumerate() {
        by_start.entry(e.start()).or_default().push(i);
    }

    // Quantize TWIPS to 0.5px increments (10 twips) -> 1..4 chars per number, visually lossless!
    let q_half = |tw: i32| -> i32 { ((tw as f32) / 10.0).round() as i32 };
    let push_num = |out: &mut String, half_px: i32, need_sep: bool| {
        if need_sep && half_px >= 0 {
            out.push(' ');
        }
        if half_px % 2 == 0 {
            out.push_str(&(half_px / 2).to_string());
        } else {
            let neg = half_px < 0;
            let abs = half_px.abs();
            if neg {
                out.push('-');
            }
            out.push_str(&(abs / 2).to_string());
            out.push_str(".5");
        }
    };

    let mut out = String::new();
    let mut pen_h = [0i32; 2];
    let mut has_pen = false;

    for i in 0..edges.len() {
        if used[i] {
            continue;
        }
        used[i] = true;
        let first = edges[i].clone();
        let loop_start = first.start();
        let mut cur_end = first.end();

        let start_h = [q_half(loop_start[0]), q_half(loop_start[1])];
        if !has_pen {
            out.push('M');
            push_num(&mut out, start_h[0], false);
            push_num(&mut out, start_h[1], true);
            has_pen = true;
        } else {
            let dx = start_h[0] - pen_h[0];
            let dy = start_h[1] - pen_h[1];
            out.push('m');
            push_num(&mut out, dx, false);
            push_num(&mut out, dy, true);
        }
        pen_h = start_h;

        let mut last_cmd = b'm';
        let emit_edge = |out: &mut String, edge: &SwfEdge, pen_h: &mut [i32; 2], last_cmd: &mut u8| {
            match *edge {
                SwfEdge::Line(_, b) => {
                    let bh = [q_half(b[0]), q_half(b[1])];
                    let dx = bh[0] - pen_h[0];
                    let dy = bh[1] - pen_h[1];
                    if dx == 0 && dy == 0 {
                        return;
                    }
                    if dy == 0 {
                        if *last_cmd != b'h' {
                            out.push('h');
                            *last_cmd = b'h';
                            push_num(out, dx, false);
                        } else {
                            push_num(out, dx, true);
                        }
                    } else if dx == 0 {
                        if *last_cmd != b'v' {
                            out.push('v');
                            *last_cmd = b'v';
                            push_num(out, dy, false);
                        } else {
                            push_num(out, dy, true);
                        }
                    } else {
                        if *last_cmd != b'l' {
                            out.push('l');
                            *last_cmd = b'l';
                            push_num(out, dx, false);
                        } else {
                            push_num(out, dx, true);
                        }
                        push_num(out, dy, true);
                    }
                    *pen_h = bh;
                }
                SwfEdge::Quad(_, c, b) => {
                    let ch = [q_half(c[0]), q_half(c[1])];
                    let bh = [q_half(b[0]), q_half(b[1])];
                    let cdx = ch[0] - pen_h[0];
                    let cdy = ch[1] - pen_h[1];
                    let bdx = bh[0] - pen_h[0];
                    let bdy = bh[1] - pen_h[1];
                    if bdx == 0 && bdy == 0 && cdx == 0 && cdy == 0 {
                        return;
                    }
                    if *last_cmd != b'q' {
                        out.push('q');
                        *last_cmd = b'q';
                        push_num(out, cdx, false);
                    } else {
                        push_num(out, cdx, true);
                    }
                    push_num(out, cdy, true);
                    push_num(out, bdx, true);
                    push_num(out, bdy, true);
                    *pen_h = bh;
                }
            }
        };

        emit_edge(&mut out, &first, &mut pen_h, &mut last_cmd);

        loop {
            if close_loops && cur_end == loop_start {
                out.push('z');
                pen_h = start_h;
                break;
            }
            let next_idx = by_start
                .get(&cur_end)
                .and_then(|cands| cands.iter().copied().find(|&idx| !used[idx]));
            match next_idx {
                Some(ni) => {
                    used[ni] = true;
                    let e = &edges[ni];
                    emit_edge(&mut out, e, &mut pen_h, &mut last_cmd);
                    cur_end = e.end();
                }
                None => {
                    if close_loops {
                        out.push('z');
                        pen_h = start_h;
                    }
                    break;
                }
            }
        }
    }
    edges.clear();
    out
}

fn read_fill_style_array(
    r: &mut SwfReader<'_>,
    version: u8,
    images: &BTreeMap<u16, SwfExtractedImage>,
) -> Result<Vec<VectorFill>, SwfImportError> {
    let mut count = r.read_u8()? as usize;
    if count == 0xFF && version >= 2 {
        count = r.read_u16()? as usize;
    }
    let mut styles = Vec::with_capacity(count);
    for _ in 0..count {
        styles.push(read_single_fill_style(r, version, images)?);
    }
    Ok(styles)
}

fn read_single_fill_style(
    r: &mut SwfReader<'_>,
    version: u8,
    images: &BTreeMap<u16, SwfExtractedImage>,
) -> Result<VectorFill, SwfImportError> {
    let fill_type = r.read_u8()?;
    match fill_type {
        0x00 => {
            let rgba = if version >= 3 { r.read_rgba()? } else { r.read_rgb()? };
            Ok(VectorFill::Solid {
                color: Animated::Static(rgba),
            })
        }
        0x10 | 0x12 | 0x13 => {
            let mat = r.read_matrix()?;
            let header = r.read_u8()?;
            let num_stops = (header & 0x0F) as usize;
            let mut stops = Vec::with_capacity(num_stops);
            for _ in 0..num_stops {
                let ratio = r.read_u8()? as f32 / 255.0;
                let color = if version >= 3 { r.read_rgba()? } else { r.read_rgb()? };
                stops.push(GradientStop {
                    offset: ratio,
                    color: Animated::Static(color),
                });
            }
            let focal_point = if fill_type == 0x13 {
                (r.read_u16()? as i16) as f32 / 256.0
            } else {
                0.0
            };
            let c0 = stops
                .first()
                .and_then(|s| s.color.sample(0.0))
                .unwrap_or([255, 255, 255, 255]);
            let c1 = stops
                .last()
                .and_then(|s| s.color.sample(0.0))
                .unwrap_or([0, 0, 0, 255]);

            // Flash gradient square is [-16384..16384] TWIPS transformed by `mat`
            let tx = mat.tx as f32 / TWIPS_PER_PX;
            let ty = mat.ty as f32 / TWIPS_PER_PX;
            let half = 16384.0 / TWIPS_PER_PX;
            if fill_type == 0x10 {
                let start = [tx - mat.a * half, ty - mat.b * half];
                let end = [tx + mat.a * half, ty + mat.b * half];
                Ok(VectorFill::LinearGradient {
                    start,
                    end,
                    color_start: Animated::Static(c0),
                    color_end: Animated::Static(c1),
                    stops,
                })
            } else {
                // Preserve exact 2x3 elliptical/rotated/focal gradient matrix!
                let is_uniform_circle = focal_point.abs() < 1e-3
                    && mat.b.abs() < 1e-3
                    && mat.c.abs() < 1e-3
                    && (mat.a - mat.d).abs() < 1e-3
                    && mat.a > 0.0;
                if is_uniform_circle {
                    let radius = (mat.a * half).max(1.0);
                    Ok(VectorFill::RadialGradient {
                        center: [tx, ty],
                        radius,
                        color_inner: Animated::Static(c0),
                        color_outer: Animated::Static(c1),
                        stops,
                    })
                } else {
                    Ok(VectorFill::MatrixRadialGradient {
                        matrix: [mat.a, mat.b, mat.c, mat.d, tx, ty],
                        focal_point,
                        color_inner: Animated::Static(c0),
                        color_outer: Animated::Static(c1),
                        stops,
                    })
                }
            }
        }
        0x40..=0x43 => {
            // Native SWF Bitmap Fill: map bitmap pixels -> local shape pixels via 2x3 matrix
            let bitmap_id = r.read_u16()?;
            let mat = r.read_matrix()?;
            let repeat = fill_type == 0x40 || fill_type == 0x42;
            let smoothed = fill_type == 0x40 || fill_type == 0x41;
            if bitmap_id != 0xFFFF {
                let source = if let Some(img) = images.get(&bitmap_id) {
                    format!("swf_images/{}", img.filename)
                } else {
                    format!("swf_bmp_ref:{bitmap_id}")
                };
                return Ok(VectorFill::Bitmap {
                    source,
                    matrix: [
                        mat.a / TWIPS_PER_PX,
                        mat.b / TWIPS_PER_PX,
                        mat.c / TWIPS_PER_PX,
                        mat.d / TWIPS_PER_PX,
                        mat.tx as f32 / TWIPS_PER_PX,
                        mat.ty as f32 / TWIPS_PER_PX,
                    ],
                    repeat,
                    smoothed,
                });
            }
            Ok(VectorFill::Solid {
                color: Animated::Static([180, 188, 200, 0]),
            })
        }
        _ => Ok(VectorFill::Solid {
            color: Animated::Static([200, 200, 200, 255]),
        }),
    }
}

fn read_line_style_array(
    r: &mut SwfReader<'_>,
    version: u8,
    images: &BTreeMap<u16, SwfExtractedImage>,
) -> Result<Vec<VectorStroke>, SwfImportError> {
    let mut count = r.read_u8()? as usize;
    if count == 0xFF && version >= 2 {
        count = r.read_u16()? as usize;
    }
    let mut styles = Vec::with_capacity(count);
    for _ in 0..count {
        let width_twips = r.read_u16()?;
        let width_px = (width_twips as f32 / TWIPS_PER_PX).max(0.5);
        let color = if version >= 4 {
            let flags1 = r.read_u8()?;
            let flags2 = r.read_u8()?;
            let join_style = (flags1 >> 4) & 0x03;
            let has_fill_flag = (flags1 & 0x08) != 0;
            let _ = flags2;
            if join_style == 2 {
                let _miter_limit = r.read_u16()?;
            }
            if has_fill_flag {
                match read_single_fill_style(r, version, images)? {
                    VectorFill::Solid { color } => color.sample(0.0).unwrap_or([0, 0, 0, 255]),
                    VectorFill::LinearGradient { color_start, .. } => {
                        color_start.sample(0.0).unwrap_or([0, 0, 0, 255])
                    }
                    VectorFill::RadialGradient { color_inner, .. }
                    | VectorFill::MatrixRadialGradient { color_inner, .. } => {
                        color_inner.sample(0.0).unwrap_or([0, 0, 0, 255])
                    }
                    VectorFill::Bitmap { .. } => [0, 0, 0, 255],
                }
            } else {
                r.read_rgba()?
            }
        } else if version >= 3 {
            r.read_rgba()?
        } else {
            r.read_rgb()?
        };

        styles.push(VectorStroke {
            color: Animated::Static(color),
            width: Animated::Static(width_px),
            trim_start: Animated::Static(0.0),
            trim_end: Animated::Static(1.0),
            trim_offset: Animated::Static(0.0),
            taper_start: 0.0,
            taper_end: 0.0,
        });
    }
    Ok(styles)
}

// ============================================================================
// DefineMorphShape (46) / DefineMorphShape2 (84) -> Native path_keyframes
// ============================================================================

fn parse_define_morph_shape(bytes: &[u8], is_v2: bool) -> Result<(u16, VectorSymbol), SwfImportError> {
    let mut r = SwfReader::new(bytes);
    let char_id = r.read_u16()?;
    let _start_bounds = r.read_rect()?;
    let _end_bounds = r.read_rect()?;
    if is_v2 {
        let _start_edge_bounds = r.read_rect()?;
        let _end_edge_bounds = r.read_rect()?;
        let _flags = r.read_u8()?;
    }
    let offset_to_end = r.read_u32()? as usize;
    let end_edges_pos = r.pos.saturating_add(offset_to_end);

    // MORPHFILLSTYLEARRAY
    let mut fill_count = r.read_u8()? as usize;
    if fill_count == 0xFF {
        fill_count = r.read_u16()? as usize;
    }
    let mut fill_styles = Vec::with_capacity(fill_count);
    for _ in 0..fill_count {
        let fill_type = r.read_u8()?;
        match fill_type {
            0x00 => {
                let c0 = r.read_rgba()?;
                let c1 = r.read_rgba()?;
                let color = if c0 == c1 {
                    Animated::Static(c0)
                } else {
                    Animated::Keyframes(Keyframes {
                        keyframes: vec![
                            Keyframe::with_easing(0.0, c0, Easing::Linear),
                            Keyframe::with_easing(1.0, c1, Easing::Linear),
                        ],
                    })
                };
                fill_styles.push(VectorFill::Solid { color });
            }
            0x10 | 0x12 => {
                let m0 = r.read_matrix()?;
                let _m1 = r.read_matrix()?;
                let num_stops = r.read_u8()? as usize;
                let mut stops = Vec::with_capacity(num_stops);
                for _ in 0..num_stops {
                    let r0 = r.read_u8()? as f32 / 255.0;
                    let c0 = r.read_rgba()?;
                    let _r1 = r.read_u8()?;
                    let c1 = r.read_rgba()?;
                    let col = if c0 == c1 {
                        Animated::Static(c0)
                    } else {
                        Animated::Keyframes(Keyframes {
                            keyframes: vec![
                                Keyframe::with_easing(0.0, c0, Easing::Linear),
                                Keyframe::with_easing(1.0, c1, Easing::Linear),
                            ],
                        })
                    };
                    stops.push(GradientStop { offset: r0, color: col });
                }
                let c0 = stops
                    .first()
                    .and_then(|s| s.color.sample(0.0))
                    .unwrap_or([255, 255, 255, 255]);
                let c1 = stops
                    .last()
                    .and_then(|s| s.color.sample(0.0))
                    .unwrap_or([0, 0, 0, 255]);
                let tx = m0.tx as f32 / TWIPS_PER_PX;
                let ty = m0.ty as f32 / TWIPS_PER_PX;
                let half = 16384.0 / TWIPS_PER_PX;
                if fill_type == 0x10 {
                    fill_styles.push(VectorFill::LinearGradient {
                        start: [tx - m0.a * half, ty - m0.b * half],
                        end: [tx + m0.a * half, ty + m0.b * half],
                        color_start: Animated::Static(c0),
                        color_end: Animated::Static(c1),
                        stops,
                    });
                } else {
                    fill_styles.push(VectorFill::RadialGradient {
                        center: [tx, ty],
                        radius: (m0.a.hypot(m0.b) * half).max(1.0),
                        color_inner: Animated::Static(c0),
                        color_outer: Animated::Static(c1),
                        stops,
                    });
                }
            }
            0x40..=0x43 => {
                let _bmp = r.read_u16()?;
                let _m0 = r.read_matrix()?;
                let _m1 = r.read_matrix()?;
                fill_styles.push(VectorFill::Solid {
                    color: Animated::Static([180, 188, 200, 255]),
                });
            }
            _ => {
                fill_styles.push(VectorFill::Solid {
                    color: Animated::Static([200, 200, 200, 255]),
                });
            }
        }
    }

    // MORPHLINESTYLEARRAY
    let mut line_count = r.read_u8()? as usize;
    if line_count == 0xFF {
        line_count = r.read_u16()? as usize;
    }
    let mut line_styles = Vec::with_capacity(line_count);
    for _ in 0..line_count {
        let w0 = (r.read_u16()? as f32 / TWIPS_PER_PX).max(0.5);
        let w1 = (r.read_u16()? as f32 / TWIPS_PER_PX).max(0.5);
        if is_v2 {
            let flags1 = r.read_u8()?;
            let _flags2 = r.read_u8()?;
            let join_style = (flags1 >> 4) & 0x03;
            let has_fill = (flags1 & 0x08) != 0;
            if join_style == 2 {
                let _miter = r.read_u16()?;
            }
            let color = if has_fill {
                let _ft = r.read_u8()?;
                let c0 = r.read_rgba()?;
                let _c1 = r.read_rgba()?;
                Animated::Static(c0)
            } else {
                let c0 = r.read_rgba()?;
                let c1 = r.read_rgba()?;
                Animated::Keyframes(Keyframes {
                    keyframes: vec![
                        Keyframe::with_easing(0.0, c0, Easing::Linear),
                        Keyframe::with_easing(1.0, c1, Easing::Linear),
                    ],
                })
            };
            line_styles.push(VectorStroke {
                color,
                width: Animated::Keyframes(Keyframes {
                    keyframes: vec![
                        Keyframe::with_easing(0.0, w0, Easing::Linear),
                        Keyframe::with_easing(1.0, w1, Easing::Linear),
                    ],
                }),
                trim_start: Animated::Static(0.0),
                trim_end: Animated::Static(1.0),
                trim_offset: Animated::Static(0.0),
                taper_start: 0.0,
                taper_end: 0.0,
            });
        } else {
            let c0 = r.read_rgba()?;
            let c1 = r.read_rgba()?;
            line_styles.push(VectorStroke {
                color: Animated::Keyframes(Keyframes {
                    keyframes: vec![
                        Keyframe::with_easing(0.0, c0, Easing::Linear),
                        Keyframe::with_easing(1.0, c1, Easing::Linear),
                    ],
                }),
                width: Animated::Keyframes(Keyframes {
                    keyframes: vec![
                        Keyframe::with_easing(0.0, w0, Easing::Linear),
                        Keyframe::with_easing(1.0, w1, Easing::Linear),
                    ],
                }),
                trim_start: Animated::Static(0.0),
                trim_end: Animated::Static(1.0),
                trim_offset: Animated::Static(0.0),
                taper_start: 0.0,
                taper_end: 0.0,
            });
        }
    }

    let (start_fills, start_strokes) = read_shape_records_only(&mut r)?;
    let (end_fills, end_strokes) = if end_edges_pos < bytes.len() {
        let mut er = SwfReader::new(&bytes[end_edges_pos..]);
        read_shape_records_only(&mut er).unwrap_or_default()
    } else {
        (BTreeMap::new(), BTreeMap::new())
    };

    let mut parts = Vec::new();
    for (style_idx, s_edges) in start_fills {
        if let Some(fill) = fill_styles.get(style_idx.saturating_sub(1)) {
            let d0 = stitch_edges_to_svg_d(s_edges, true);
            let d1 = end_fills
                .get(&style_idx)
                .or_else(|| end_fills.values().next())
                .cloned()
                .map(|e| stitch_edges_to_svg_d(e, true))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| d0.clone());
            if !d0.is_empty() {
                parts.push(SymbolPart {
                    id: format!("morph_fill_{style_idx}"),
                    offset: [0.0, 0.0],
                    shape: VectorShape {
                        d: None,
                        path_keyframes: vec![
                            VectorPathKeyframe {
                                time: 0.0,
                                d: Some(d0),
                                path: None,
                                easing: Easing::Linear,
                            },
                            VectorPathKeyframe {
                                time: 1.0,
                                d: Some(d1),
                                path: None,
                                easing: Easing::Linear,
                            },
                        ],
                        loop_mode: LoopMode::None,
                        fill: Some(fill.clone()),
                        stroke: None,
                        deforms: Vec::new(),
                    },
                });
            }
        }
    }
    for (style_idx, s_edges) in start_strokes {
        if let Some(stroke) = line_styles.get(style_idx.saturating_sub(1)) {
            let d0 = stitch_edges_to_svg_d(s_edges, false);
            let d1 = end_strokes
                .get(&style_idx)
                .or_else(|| end_strokes.values().next())
                .cloned()
                .map(|e| stitch_edges_to_svg_d(e, false))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| d0.clone());
            if !d0.is_empty() {
                parts.push(SymbolPart {
                    id: format!("morph_stroke_{style_idx}"),
                    offset: [0.0, 0.0],
                    shape: VectorShape {
                        d: None,
                        path_keyframes: vec![
                            VectorPathKeyframe {
                                time: 0.0,
                                d: Some(d0),
                                path: None,
                                easing: Easing::Linear,
                            },
                            VectorPathKeyframe {
                                time: 1.0,
                                d: Some(d1),
                                path: None,
                                easing: Easing::Linear,
                            },
                        ],
                        loop_mode: LoopMode::None,
                        fill: None,
                        stroke: Some(stroke.clone()),
                        deforms: Vec::new(),
                    },
                });
            }
        }
    }

    Ok((
        char_id,
        VectorSymbol {
            id: format!("swf_morph_{char_id}"),
            duration: 1.0,
            parts,
            layers: Vec::new(),
            default_slots: HashMap::new(),
            glyph_runs: Vec::new(),
        },
    ))
}

fn read_shape_records_only(
    r: &mut SwfReader<'_>,
) -> Result<(BTreeMap<usize, Vec<SwfEdge>>, BTreeMap<usize, Vec<SwfEdge>>), SwfImportError> {
    r.align_byte();
    let num_fill_bits = r.read_ub(4)? as usize;
    let num_line_bits = r.read_ub(4)? as usize;

    let mut pen = [0i32; 2];
    let mut fill0: usize = 0;
    let mut fill1: usize = 0;
    let mut line: usize = 0;
    let mut fill_edges: BTreeMap<usize, Vec<SwfEdge>> = BTreeMap::new();
    let mut stroke_edges: BTreeMap<usize, Vec<SwfEdge>> = BTreeMap::new();

    while r.remaining() > 0 || r.bit_rem > 0 {
        let type_flag = match r.read_ub(1) {
            Ok(v) => v,
            Err(_) => break,
        };
        if type_flag == 0 {
            let state_new_styles = r.read_ub(1)? != 0;
            let state_line_style = r.read_ub(1)? != 0;
            let state_fill_style1 = r.read_ub(1)? != 0;
            let state_fill_style0 = r.read_ub(1)? != 0;
            let state_move_to = r.read_ub(1)? != 0;
            if !state_new_styles
                && !state_line_style
                && !state_fill_style1
                && !state_fill_style0
                && !state_move_to
            {
                break;
            }
            if state_move_to {
                let move_bits = r.read_ub(5)? as usize;
                pen = [r.read_sb(move_bits)?, r.read_sb(move_bits)?];
            }
            if state_fill_style0 {
                fill0 = r.read_ub(num_fill_bits)? as usize;
            }
            if state_fill_style1 {
                fill1 = r.read_ub(num_fill_bits)? as usize;
            }
            if state_line_style {
                line = r.read_ub(num_line_bits)? as usize;
            }
        } else {
            let straight_flag = r.read_ub(1)? != 0;
            let num_bits = (r.read_ub(4)? as usize) + 2;
            let edge = if straight_flag {
                let general_line = r.read_ub(1)? != 0;
                let (dx, dy) = if general_line {
                    (r.read_sb(num_bits)?, r.read_sb(num_bits)?)
                } else if r.read_ub(1)? != 0 {
                    (0, r.read_sb(num_bits)?)
                } else {
                    (r.read_sb(num_bits)?, 0)
                };
                let next = [pen[0] + dx, pen[1] + dy];
                let e = SwfEdge::Line(pen, next);
                pen = next;
                e
            } else {
                let cdx = r.read_sb(num_bits)?;
                let cdy = r.read_sb(num_bits)?;
                let adx = r.read_sb(num_bits)?;
                let ady = r.read_sb(num_bits)?;
                let ctrl = [pen[0] + cdx, pen[1] + cdy];
                let next = [ctrl[0] + adx, ctrl[1] + ady];
                let e = SwfEdge::Quad(pen, ctrl, next);
                pen = next;
                e
            };
            if fill1 > 0 {
                fill_edges.entry(fill1).or_default().push(edge.clone());
            }
            if fill0 > 0 {
                fill_edges.entry(fill0).or_default().push(edge.reversed());
            }
            if line > 0 {
                stroke_edges.entry(line).or_default().push(edge);
            }
        }
    }
    Ok((fill_edges, stroke_edges))
}

// ============================================================================
// DefineButton2 (Tag 34) -> Native button_state Slots + LayerInteraction
// ============================================================================

fn parse_define_button2(
    bytes: &[u8],
    char_to_symbol: &HashMap<u16, String>,
    fps: f32,
) -> Result<(u16, VectorSymbol, LayerInteraction), SwfImportError> {
    let mut r = SwfReader::new(bytes);
    let button_id = r.read_u16()?;
    let _flags = r.read_u8()?;
    let action_offset = r.read_u16()? as usize;
    let action_start = if action_offset > 0 {
        // action_offset is measured from the start of the action_offset field (byte 3)
        3usize.saturating_add(action_offset)
    } else {
        bytes.len()
    };

    let mut layers = Vec::new();
    let mut rec_idx = 0usize;
    while r.remaining() >= 1 {
        let rec_flags = r.read_u8()?;
        if rec_flags == 0 {
            break;
        }
        let has_blend = (rec_flags & 0x20) != 0;
        let has_filters = (rec_flags & 0x10) != 0;
        let state_down = (rec_flags & 0x04) != 0;
        let state_over = (rec_flags & 0x02) != 0;
        let state_up = (rec_flags & 0x01) != 0;

        let char_id = r.read_u16()?;
        let _place_depth = r.read_u16()?;
        let mat = r.read_matrix()?;
        let alpha = r.read_cxform_alpha()?;
        if has_filters {
            let _ = skip_filter_list(&mut r);
        }
        let blend_mode = if has_blend && r.remaining() >= 1 {
            map_swf_blend_mode(r.read_u8()?)
        } else {
            BlendMode::Normal
        };

        let (pos, scale, rot) = decompose_matrix(mat, [0.0, 0.0]);
        if let Some(sym_id) = char_to_symbol.get(&char_id).cloned() {
            for (enabled, variant) in [(state_up, "up"), (state_over, "over"), (state_down, "down")]
            {
                if !enabled {
                    continue;
                }
                rec_idx += 1;
                layers.push(Layer {
                    id: format!("btn{button_id}_{variant}_{rec_idx}"),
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
                        symbol: sym_id.clone(),
                        color_overrides: HashMap::new(),
                        play_mode: SymbolPlayMode::Loop,
                        time_offset: 0.0,
                        speed: 1.0,
                        frame_time: None,
                        slots: HashMap::new(),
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
                        position: Animated::Static(pos),
                        scale: Animated::Static(scale),
                        rotation: Animated::Static(rot),
                        opacity: Animated::Static(alpha),
                        z: Animated::Static(0.0),
                        rotation_x: Animated::Static(0.0),
                        rotation_y: Animated::Static(0.0),
                    },
                    visibility: Visibility::full_shot(),
                    blend_mode,
                    lip_sync: None,
                    ground: false,
                    ground_offset: 0.0,
                    parallax: None,
                    slot: Some("button_state".to_string()),
                    slot_variant: Some(variant.to_string()),
                    interaction: None,
            video: None,
            image: None,
            color_transform: None,
            skew: None,
                });
            }
        }
    }

    // Parse ButtonCondAction list
    let mut interaction = LayerInteraction {
        cursor: Some("pointer".to_string()),
        hit_padding: 4.0,
        ..Default::default()
    };
    if action_start < bytes.len() {
        let mut ar = SwfReader::new(&bytes[action_start..]);
        while ar.remaining() >= 4 {
            let cond_size = ar.read_u16()? as usize;
            let cond_flags = ar.read_u16()?;
            let action_len = if cond_size == 0 {
                ar.remaining()
            } else {
                cond_size.saturating_sub(4).min(ar.remaining())
            };
            let act_bytes = ar.read_slice(action_len)?;
            let acts = parse_avm1_actions(act_bytes, fps, u32::MAX);

            // Flash ButtonCondAction flags (little-endian u16):
            // 0x0008 = OverDownToOverUp (Release / Click)
            // 0x0004 = OverUpToOverDown (Press)
            // 0x0001 = IdleToOverUp (RollOver)
            // 0x0002 = OverUpToIdle (RollOut)
            if (cond_flags & 0x0008) != 0 {
                interaction.on_click.extend(acts.clone());
            }
            if (cond_flags & 0x0004) != 0 {
                interaction.on_press.extend(acts.clone());
            }
            if (cond_flags & 0x0001) != 0 {
                interaction.on_hover_in.extend(acts.clone());
            }
            if (cond_flags & 0x0002) != 0 {
                interaction.on_hover_out.extend(acts);
            }
            if cond_size == 0 {
                break;
            }
        }
    }

    let mut default_slots = HashMap::new();
    default_slots.insert("button_state".to_string(), "up".to_string());

    Ok((
        button_id,
        VectorSymbol {
            id: format!("swf_button_{button_id}"),
            duration: 0.0,
            parts: Vec::new(),
            layers,
            glyph_runs: Vec::new(),
            default_slots,
        },
        interaction,
    ))
}

// ============================================================================
// DefineEditText (Tag 37) -> Native TextStyle Symbol
// ============================================================================

fn parse_define_edit_text(bytes: &[u8]) -> Result<(u16, VectorSymbol), SwfImportError> {
    let mut r = SwfReader::new(bytes);
    let char_id = r.read_u16()?;
    let bounds = r.read_rect()?;
    let flags1 = r.read_u8()?;
    let flags2 = r.read_u8()?;

    let has_text = (flags1 & 0x80) != 0;
    let has_text_color = (flags1 & 0x04) != 0;
    let has_max_length = (flags1 & 0x02) != 0;
    let has_font = (flags1 & 0x01) != 0;
    let has_font_class = (flags2 & 0x80) != 0;
    let has_layout = (flags2 & 0x20) != 0;

    let mut font_size = 24.0_f32;
    if has_font {
        let _font_id = r.read_u16()?;
    }
    if has_font_class {
        let _font_class = r.read_cstr()?;
    }
    if has_font {
        font_size = (r.read_u16()? as f32 / TWIPS_PER_PX).clamp(8.0, 200.0);
    }
    let color = if has_text_color {
        r.read_rgba()?
    } else {
        [255, 255, 255, 255]
    };
    if has_max_length {
        let _max_len = r.read_u16()?;
    }
    let align = if has_layout {
        let a = r.read_u8()?;
        let _left_margin = r.read_u16()?;
        let _right_margin = r.read_u16()?;
        let _indent = r.read_u16()?;
        let _leading = r.read_u16()?;
        match a {
            1 => TextAlign::Right,
            2 => TextAlign::Center,
            _ => TextAlign::Left,
        }
    } else {
        TextAlign::Left
    };
    let _var_name = r.read_cstr()?;
    let content = if has_text {
        r.read_cstr()?
    } else {
        String::new()
    };

    let max_width = ((bounds.x_max - bounds.x_min) as f32 / TWIPS_PER_PX).max(40.0);
    let layer = Layer {
        id: format!("txt_{char_id}"),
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
        text: Some(TextStyle {
            content,
            font_size,
            color,
            font_family: None,
            align,
            max_width: Some(max_width),
            stroke_color: None,
            stroke_width: 0.0,
            line_height: 1.25,
            ..Default::default()
        }),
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
            image: None,
            color_transform: None,
            skew: None,
    };

    Ok((
        char_id,
        VectorSymbol {
            id: format!("swf_text_{char_id}"),
            duration: 0.0,
            parts: Vec::new(),
            layers: vec![layer],
            default_slots: HashMap::new(),
            glyph_runs: Vec::new(),
        },
    ))
}

// ============================================================================
// DoAction / ButtonCondAction AVM1 Bytecode -> Native InteractiveAction
// ============================================================================

fn has_stop_without_play(acts: &[InteractiveAction]) -> bool {
    let mut stopped = false;
    for a in acts {
        match a {
            InteractiveAction::Stop | InteractiveAction::GotoAndStop { .. } => stopped = true,
            InteractiveAction::Play | InteractiveAction::GotoAndPlay { .. } => stopped = false,
            _ => {}
        }
    }
    stopped
}

fn parse_avm1_actions(bytes: &[u8], fps: f32, frame_idx: u32) -> Vec<InteractiveAction> {
    let mut r = SwfReader::new(bytes);
    let mut out = Vec::new();
    let mut is_preloader = false;
    while r.remaining() >= 1 {
        let code = match r.read_u8() {
            Ok(c) => c,
            Err(_) => break,
        };
        if code == 0x00 {
            break;
        }
        let payload: &[u8] = if code >= 0x80 {
            let len = match r.read_u16() {
                Ok(l) => l as usize,
                Err(_) => break,
            };
            match r.read_slice(len) {
                Ok(s) => s,
                Err(_) => break,
            }
        } else {
            &[]
        };

        match code {
            0x04 => out.push(InteractiveAction::NextFrame),
            0x05 => out.push(InteractiveAction::PrevFrame),
            0x06 => out.push(InteractiveAction::Play),
            0x07 => out.push(InteractiveAction::Stop),
            0x09 => out.push(InteractiveAction::StopSounds),
            0x8A | 0x8D => {
                // ActionWaitForFrame / ActionWaitForFrame2 (classic Flash Loading Preloader):
                // All frames are already loaded locally -> mark as preloader and continue!
                is_preloader = true;
            }
            0x88 | 0x96 => {
                // ActionConstantPool / ActionPush: detect `_framesloaded` / `getBytesLoaded` preloaders
                let s = String::from_utf8_lossy(payload).to_ascii_lowercase();
                if s.contains("_framesloaded") || s.contains("getbytesloaded") || s.contains("bytesloaded") {
                    is_preloader = true;
                }
            }
            0x81 => {
                // ActionGotoFrame (u16 zero-based frame index)
                if payload.len() >= 2 {
                    let frame = u16::from_le_bytes([payload[0], payload[1]]);
                    out.push(InteractiveAction::GotoAndStop {
                        label: None,
                        time: Some(frame as f32 / fps.max(1.0)),
                    });
                }
            }
            0x8C => {
                // ActionGotoLabel (NUL-terminated string)
                let mut pr = SwfReader::new(payload);
                if let Ok(label) = pr.read_cstr() {
                    if !label.is_empty() {
                        out.push(InteractiveAction::GotoAndPlay {
                            label: Some(label),
                            time: None,
                        });
                    }
                }
            }
            0x83 => {
                // ActionGetURL (url\0 target\0)
                let mut pr = SwfReader::new(payload);
                if let Ok(url) = pr.read_cstr() {
                    if !url.is_empty() {
                        out.push(InteractiveAction::OpenUrl { url });
                    }
                }
            }
            _ => {}
        }
    }
    // Classic Flash Empire preloader trap on frames 0..=2:
    // If a preloader checks `_framesloaded` / `WaitForFrame`, strip `Stop` and loop-back `GotoFrame(0/1)`
    // so playback enters the real movie immediately instead of freezing on "Loading...".
    if is_preloader && frame_idx <= 2 {
        out.retain(|a| match a {
            InteractiveAction::Stop => false,
            InteractiveAction::GotoAndStop { time: Some(t), .. }
                if (*t * fps.max(1.0)) <= (frame_idx as f32 + 0.5) =>
            {
                false
            }
            _ => true,
        });
    }
    out
}

// ============================================================================
// DefineSound (Tag 14) -> Playable MP3 / WAV Extraction
// ============================================================================

fn parse_define_sound(bytes: &[u8]) -> Result<(u16, SwfExtractedAudio), SwfImportError> {
    let mut r = SwfReader::new(bytes);
    let sound_id = r.read_u16()?;
    let flags = r.read_u8()?;
    let _sample_count = r.read_u32()?;
    let format = (flags >> 4) & 0x0F;
    let rate_code = (flags >> 2) & 0x03;
    let is_16bit = (flags & 0x02) != 0;
    let is_stereo = (flags & 0x01) != 0;

    let sample_rate: u32 = match rate_code {
        0 => 5512,
        1 => 11025,
        2 => 22050,
        _ => 44100,
    };
    let channels: u16 = if is_stereo { 2 } else { 1 };
    let bits_per_sample: u16 = if is_16bit { 16 } else { 8 };
    let raw = r.read_slice(r.remaining())?;

    let (ext, audio_bytes) = if format == 2 {
        // MP3: skip 2-byte SeekSamples prefix
        let mp3 = if raw.len() > 2 { &raw[2..] } else { raw };
        ("mp3", mp3.to_vec())
    } else if format == 1 {
        // SWF IMA ADPCM -> decode to 16-bit PCM -> standard playable WAV
        let pcm = decode_swf_adpcm(raw, channels as usize);
        ("wav", wrap_pcm_as_wav(&pcm, sample_rate, channels, 16))
    } else {
        // Uncompressed PCM (0 or 3) -> wrap with standard 44-byte RIFF/WAVE header
        ("wav", wrap_pcm_as_wav(raw, sample_rate, channels, bits_per_sample))
    };

    Ok((
        sound_id,
        SwfExtractedAudio {
            id: format!("swf_sound_{sound_id}"),
            filename: format!("swf_sound_{sound_id}.{ext}"),
            bytes: audio_bytes,
        },
    ))
}

fn wrap_pcm_as_wav(pcm: &[u8], sample_rate: u32, channels: u16, bits_per_sample: u16) -> Vec<u8> {
    let data_len = pcm.len() as u32;
    let byte_rate = sample_rate * channels as u32 * (bits_per_sample as u32 / 8);
    let block_align = channels * (bits_per_sample / 8);
    let mut out = Vec::with_capacity(44 + pcm.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&bits_per_sample.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(pcm);
    out
}

/// Pure-Rust SWF IMA ADPCM decoder (2/3/4/5-bit mono & stereo) -> 16-bit signed LE PCM bytes.
fn decode_swf_adpcm(data: &[u8], channels: usize) -> Vec<u8> {
    const STEP_TABLE: [i32; 89] = [
        7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60,
        66, 73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371,
        408, 449, 494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707,
        1878, 2066, 2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132,
        7845, 8630, 9493, 10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623,
        27086, 29794, 32767,
    ];
    const IDX_2: [i32; 2] = [-1, 2];
    const IDX_3: [i32; 4] = [-1, -1, 2, 4];
    const IDX_4: [i32; 8] = [-1, -1, -1, -1, 2, 4, 6, 8];
    const IDX_5: [i32; 16] = [-1, -1, -1, -1, -1, -1, -1, -1, 1, 2, 4, 6, 8, 10, 13, 16];

    let ch = channels.clamp(1, 2);
    let mut r = SwfReader::new(data);
    let code_size = match r.read_ub(2) {
        Ok(v) => (v as usize) + 2,
        Err(_) => return Vec::new(),
    };
    let sign_mask = 1u32 << (code_size - 1);
    let mag_mask = sign_mask - 1;
    let mut pcm_out: Vec<u8> = Vec::new();

    // SWF ADPCM packets contain up to 4096 samples per channel
    loop {
        let mut pred = [0i32; 2];
        let mut step_idx = [0i32; 2];
        let mut ok = true;
        for c in 0..ch {
            match (r.read_sb(16), r.read_ub(6)) {
                (Ok(p), Ok(idx)) => {
                    pred[c] = p.clamp(-32768, 32767);
                    step_idx[c] = (idx as i32).clamp(0, 88);
                }
                _ => {
                    ok = false;
                    break;
                }
            }
        }
        if !ok {
            break;
        }
        for c in 0..ch {
            pcm_out.extend_from_slice(&(pred[c] as i16).to_le_bytes());
        }

        for _ in 0..4095 {
            let mut got_sample = true;
            for c in 0..ch {
                let delta = match r.read_ub(code_size) {
                    Ok(d) => d,
                    Err(_) => {
                        got_sample = false;
                        break;
                    }
                };
                let step = STEP_TABLE[step_idx[c] as usize];
                let mag = delta & mag_mask;
                let mut diff = step >> (code_size - 1);
                for bit in 0..(code_size - 1) {
                    if (mag & (1u32 << bit)) != 0 {
                        diff += step >> (code_size - 2 - bit);
                    }
                }
                if (delta & sign_mask) != 0 {
                    pred[c] = (pred[c] - diff).clamp(-32768, 32767);
                } else {
                    pred[c] = (pred[c] + diff).clamp(-32768, 32767);
                }
                let adj = match code_size {
                    2 => IDX_2[mag as usize],
                    3 => IDX_3[mag as usize],
                    4 => IDX_4[mag as usize],
                    _ => IDX_5[mag as usize],
                };
                step_idx[c] = (step_idx[c] + adj).clamp(0, 88);
                pcm_out.extend_from_slice(&(pred[c] as i16).to_le_bytes());
            }
            if !got_sample {
                return pcm_out;
            }
        }
    }
    pcm_out
}

/// Packs raw SWF `DefineVideoStream` + `VideoFrame` packets into a standard FLV container
/// so local `ffmpeg` can transcode Sorenson H.263 / VP6 / VP6 Alpha / ScreenVideo cleanly to MP4/WebM.
fn pack_swf_video_as_flv(codec_id: u8, fps: f32, frames: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    // FLV Header: signature "FLV", version 1, flags 0x01 (video only), header length 9
    out.extend_from_slice(b"FLV\x01\x01\x00\x00\x00\x09");
    out.extend_from_slice(&0u32.to_be_bytes()); // PreviousTagSize0 = 0

    let frame_ms = 1000.0 / fps.max(1.0);
    for (idx, (frame_num, pkt)) in frames.iter().enumerate() {
        let ts = ((*frame_num as f32) * frame_ms).round() as u32;
        // Detect keyframe: frame 0 is always keyframe (1), subsequent frames interframe (2)
        let frame_type: u8 = if idx == 0 { 1 } else { 2 };
        let flv_video_byte = (frame_type << 4) | (codec_id & 0x0F);
        let data_size = (1 + pkt.len()) as u32;

        // FLV Tag Header (11 bytes)
        out.push(9); // TagType = 9 (Video)
        out.push(((data_size >> 16) & 0xFF) as u8);
        out.push(((data_size >> 8) & 0xFF) as u8);
        out.push((data_size & 0xFF) as u8);
        out.push(((ts >> 16) & 0xFF) as u8);
        out.push(((ts >> 8) & 0xFF) as u8);
        out.push((ts & 0xFF) as u8);
        out.push(((ts >> 24) & 0xFF) as u8); // TimestampExtended
        out.extend_from_slice(&[0, 0, 0]); // StreamID = 0

        // Tag Data
        out.push(flv_video_byte);
        out.extend_from_slice(pkt);

        let prev_tag_size = 11 + data_size;
        out.extend_from_slice(&prev_tag_size.to_be_bytes());
    }
    out
}

// ============================================================================
// ZWS (SWF 13+ LZMA) Decompression via Local Python stdlib `lzma`
// ============================================================================

fn decompress_zws_body(bytes: &[u8]) -> Result<Vec<u8>, SwfImportError> {
    if bytes.len() < 17 {
        return Err(SwfImportError::InvalidHeader);
    }
    let compressed_len = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
    let lzma_props = &bytes[12..17];
    let payload_end = (17 + compressed_len).min(bytes.len());
    let lzma_payload = &bytes[17..payload_end];

    // Standard 13-byte .lzma header: 5 bytes props + 8 bytes unknown size (u64::MAX)
    // Using u64::MAX avoids EOF errors when SWF ZWS header length differs from LZMA end-of-stream marker.
    let mut lzma_stream = Vec::with_capacity(13 + lzma_payload.len());
    lzma_stream.extend_from_slice(lzma_props);
    lzma_stream.extend_from_slice(&u64::MAX.to_le_bytes());
    lzma_stream.extend_from_slice(lzma_payload);

    let mut child = std::process::Command::new("python")
        .args([
            "-c",
            "import sys, lzma; d = lzma.LZMADecompressor(format=lzma.FORMAT_ALONE); sys.stdout.buffer.write(d.decompress(sys.stdin.buffer.read()))",
        ])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| SwfImportError::DecompressFailed(format!("ZWS LZMA spawn failed: {e}")))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(&lzma_stream)
            .map_err(|e| SwfImportError::DecompressFailed(e.to_string()))?;
    }
    let output = child
        .wait_with_output()
        .map_err(|e| SwfImportError::DecompressFailed(e.to_string()))?;
    if !output.status.success() {
        return Err(SwfImportError::DecompressFailed(
            String::from_utf8_lossy(&output.stderr).to_string(),
        ));
    }
    Ok(output.stdout)
}

// ============================================================================
// Embedded Bitmaps: DefineBitsLossless(2) (20/36) & DefineBitsJPEG2/3 (21/35)
// ============================================================================

fn build_bitmap_symbol(char_id: u16, filename: &str, width: u32, height: u32) -> VectorSymbol {
    let layer = Layer {
        id: format!("bmp_{char_id}"),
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
            source: format!("swf_images/{filename}"),
            width: if width > 0 { Some(width as f32) } else { None },
            height: if height > 0 { Some(height as f32) } else { None },
            anchor: Some([0.0, 0.0]),
        }),
        color_transform: None,
        skew: None,
    };
    VectorSymbol {
        id: format!("swf_bitmap_{char_id}"),
        duration: 0.0,
        parts: Vec::new(),
        layers: vec![layer],
        default_slots: HashMap::new(),
            glyph_runs: Vec::new(),
    }
}

fn parse_define_bits_lossless(
    bytes: &[u8],
    has_alpha: bool,
) -> Result<(SwfExtractedImage, VectorSymbol), SwfImportError> {
    let mut r = SwfReader::new(bytes);
    let char_id = r.read_u16()?;
    let format = r.read_u8()?;
    let width = r.read_u16()? as usize;
    let height = r.read_u16()? as usize;
    let color_table_size = if format == 3 {
        (r.read_u8()? as usize) + 1
    } else {
        0
    };
    let compressed = r.read_slice(r.remaining())?;
    let mut decoder = ZlibDecoder::new(compressed);
    let mut raw = Vec::new();
    decoder
        .read_to_end(&mut raw)
        .map_err(|e| SwfImportError::DecompressFailed(e.to_string()))?;

    let mut rgba = vec![0u8; width * height * 4];
    match format {
        3 => {
            // 8-bit colormapped
            let entry_bytes = if has_alpha { 4 } else { 3 };
            let pal_len = color_table_size * entry_bytes;
            let stride = (width + 3) & !3;
            for y in 0..height {
                for x in 0..width {
                    let idx_pos = pal_len + y * stride + x;
                    let ci = *raw.get(idx_pos).unwrap_or(&0) as usize;
                    let pe = ci * entry_bytes;
                    let dst = (y * width + x) * 4;
                    if pe + entry_bytes <= raw.len() {
                        rgba[dst] = raw[pe];
                        rgba[dst + 1] = raw[pe + 1];
                        rgba[dst + 2] = raw[pe + 2];
                        rgba[dst + 3] = if has_alpha { raw[pe + 3] } else { 255 };
                    }
                }
            }
        }
        4 => {
            // 15-bit RGB (padded to 32-bit rows)
            let stride = ((width * 2) + 3) & !3;
            for y in 0..height {
                for x in 0..width {
                    let pos = y * stride + x * 2;
                    if pos + 2 <= raw.len() {
                        let px = u16::from_be_bytes([raw[pos], raw[pos + 1]]);
                        let dst = (y * width + x) * 4;
                        rgba[dst] = (((px >> 10) & 0x1F) as u8) << 3;
                        rgba[dst + 1] = (((px >> 5) & 0x1F) as u8) << 3;
                        rgba[dst + 2] = ((px & 0x1F) as u8) << 3;
                        rgba[dst + 3] = 255;
                    }
                }
            }
        }
        5 => {
            // 24/32-bit XRGB or ARGB (big-endian channel order in SWF!)
            for y in 0..height {
                for x in 0..width {
                    let pos = (y * width + x) * 4;
                    if pos + 4 <= raw.len() {
                        let a = if has_alpha { raw[pos] } else { 255 };
                        let r_ch = raw[pos + 1];
                        let g_ch = raw[pos + 2];
                        let b_ch = raw[pos + 3];
                        // Un-premultiply if alpha in (0, 255)
                        let (ru, gu, bu) = if has_alpha && a > 0 && a < 255 {
                            let af = 255.0 / a as f32;
                            (
                                (r_ch as f32 * af).min(255.0) as u8,
                                (g_ch as f32 * af).min(255.0) as u8,
                                (b_ch as f32 * af).min(255.0) as u8,
                            )
                        } else {
                            (r_ch, g_ch, b_ch)
                        };
                        rgba[pos] = ru;
                        rgba[pos + 1] = gu;
                        rgba[pos + 2] = bu;
                        rgba[pos + 3] = a;
                    }
                }
            }
        }
        _ => return Err(SwfImportError::UnexpectedEof("unknown lossless bitmap format")),
    }

    let png_bytes = encode_rgba_png(width as u32, height as u32, &rgba);
    let filename = format!("swf_bmp_{char_id}.png");
    let sym = build_bitmap_symbol(char_id, &filename, width as u32, height as u32);
    Ok((
        SwfExtractedImage {
            char_id,
            filename,
            width: width as u32,
            height: height as u32,
            bytes: png_bytes,
        },
        sym,
    ))
}

/// Parses legacy Flash 4/5/6 `DefineBits` (Tag 6) by splicing global `JPEGTables` (Tag 8).
fn parse_define_bits_v1(
    bytes: &[u8],
    jpeg_tables: Option<&[u8]>,
) -> Result<(SwfExtractedImage, VectorSymbol), SwfImportError> {
    let mut r = SwfReader::new(bytes);
    let char_id = r.read_u16()?;
    let img_data = r.read_slice(r.remaining())?;
    let mut merged = Vec::new();
    if let Some(tbl) = jpeg_tables {
        merged.extend_from_slice(tbl);
        // Strip leading SOI (FF D8) from image payload if JPEGTables already started with SOI
        let scan = if img_data.len() >= 2 && img_data[0] == 0xFF && img_data[1] == 0xD8 {
            &img_data[2..]
        } else {
            img_data
        };
        merged.extend_from_slice(scan);
    } else {
        merged.extend_from_slice(img_data);
    }
    let filename = format!("swf_bmp_{char_id}.jpg");
    let sym = build_bitmap_symbol(char_id, &filename, 0, 0);
    Ok((
        SwfExtractedImage {
            char_id,
            filename,
            width: 0,
            height: 0,
            bytes: merged,
        },
        sym,
    ))
}

fn parse_define_bits_jpeg(
    bytes: &[u8],
    is_v3: bool,
) -> Result<(SwfExtractedImage, VectorSymbol), SwfImportError> {
    let mut r = SwfReader::new(bytes);
    let char_id = r.read_u16()?;
    let (img_data, alpha_zlib) = if is_v3 {
        let alpha_offset = r.read_u32()? as usize;
        let len = alpha_offset.min(r.remaining());
        let img = r.read_slice(len)?;
        let alpha = r.read_slice(r.remaining())?;
        (img, Some(alpha))
    } else {
        (r.read_slice(r.remaining())?, None)
    };

    // Strip legacy Flash 4-byte EOI/SOI prefix (`FF D9 FF D8`) if present
    let clean = if img_data.len() >= 4
        && img_data[0] == 0xFF
        && img_data[1] == 0xD9
        && img_data[2] == 0xFF
        && img_data[3] == 0xD8
    {
        &img_data[4..]
    } else {
        img_data
    };

    // DefineBitsJPEG3 (Tag 35): composite JPEG RGB + zlib-compressed Alpha channel into true transparent RGBA PNG!
    if is_v3 {
        if let Some(az) = alpha_zlib {
            if !az.is_empty() && !clean.starts_with(&[0x89, b'P', b'N', b'G']) {
                let mut alpha_raw = Vec::new();
                if ZlibDecoder::new(az).read_to_end(&mut alpha_raw).is_ok() {
                    let mut dec = zune_jpeg::JpegDecoder::new(clean);
                    if let Ok(pixels) = dec.decode() {
                        if let Some(info) = dec.info() {
                            let w = info.width as u32;
                            let h = info.height as u32;
                            let n = (w as usize) * (h as usize);
                            if alpha_raw.len() >= n && pixels.len() >= n * 3 {
                                let mut rgba = Vec::with_capacity(n * 4);
                                for i in 0..n {
                                    rgba.push(pixels[i * 3]);
                                    rgba.push(pixels[i * 3 + 1]);
                                    rgba.push(pixels[i * 3 + 2]);
                                    rgba.push(alpha_raw[i]);
                                }
                                let png = encode_rgba_png(w, h, &rgba);
                                let filename = format!("swf_bmp_{char_id}.png");
                                let sym = build_bitmap_symbol(char_id, &filename, w, h);
                                return Ok((
                                    SwfExtractedImage {
                                        char_id,
                                        filename,
                                        width: w,
                                        height: h,
                                        bytes: png,
                                    },
                                    sym,
                                ));
                            }
                        }
                    }
                }
            }
        }
    }

    let ext = if clean.starts_with(&[0x89, b'P', b'N', b'G']) {
        "png"
    } else if clean.starts_with(b"GIF8") {
        "gif"
    } else {
        "jpg"
    };
    let filename = format!("swf_bmp_{char_id}.{ext}");
    let sym = build_bitmap_symbol(char_id, &filename, 0, 0);
    Ok((
        SwfExtractedImage {
            char_id,
            filename,
            width: 0,
            height: 0,
            bytes: clean.to_vec(),
        },
        sym,
    ))
}

/// Pure-Rust minimal lossless RGBA PNG encoder (uses `flate2` zlib + IEEE CRC32, zero extra crates).
fn encode_rgba_png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    fn crc32_ieee(data: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &b in data {
            crc ^= b as u32;
            for _ in 0..8 {
                crc = if (crc & 1) != 0 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }
    fn write_chunk(out: &mut Vec<u8>, tag: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let start = out.len();
        out.extend_from_slice(tag);
        out.extend_from_slice(data);
        let crc = crc32_ieee(&out[start..]);
        out.extend_from_slice(&crc.to_be_bytes());
    }

    let mut png = Vec::new();
    png.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.push(8); // bit depth
    ihdr.push(6); // RGBA
    ihdr.push(0); // compression
    ihdr.push(0); // filter
    ihdr.push(0); // interlace
    write_chunk(&mut png, b"IHDR", &ihdr);

    let row_bytes = (width as usize) * 4;
    let mut scanlines = Vec::with_capacity((row_bytes + 1) * (height as usize));
    for y in 0..(height as usize) {
        scanlines.push(0); // filter type 0 (None)
        let row_start = y * row_bytes;
        let row_end = (row_start + row_bytes).min(rgba.len());
        scanlines.extend_from_slice(&rgba[row_start..row_end]);
    }
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
    let _ = enc.write_all(&scanlines);
    let idat = enc.finish().unwrap_or_default();
    write_chunk(&mut png, b"IDAT", &idat);
    write_chunk(&mut png, b"IEND", &[]);
    png
}

// ============================================================================
// Static Vector Fonts (DefineFont 1/2/3) & Static Text (DefineText 1/2)
// ============================================================================

fn parse_define_font(bytes: &[u8], version: u8) -> Result<(u16, SwfFontDef), SwfImportError> {
    let mut r = SwfReader::new(bytes);
    let font_id = r.read_u16()?;
    if version == 1 {
        let table_start = r.pos;
        if r.remaining() < 2 {
            return Ok((font_id, SwfFontDef { em_scale: 1024.0, glyphs: Vec::new() }));
        }
        let first_off = r.read_u16()? as usize;
        let num_glyphs = first_off / 2;
        let mut offsets = Vec::with_capacity(num_glyphs);
        offsets.push(first_off);
        for _ in 1..num_glyphs {
            offsets.push(r.read_u16()? as usize);
        }
        let mut glyphs = Vec::with_capacity(num_glyphs);
        for off in offsets {
            let abs = table_start + off;
            if abs < bytes.len() {
                let mut gr = SwfReader::new(&bytes[abs..]);
                let (fills, _) = read_shape_records_only(&mut gr).unwrap_or_default();
                let edges: Vec<SwfEdge> = fills.into_values().flatten().collect();
                glyphs.push(edges);
            } else {
                glyphs.push(Vec::new());
            }
        }
        return Ok((font_id, SwfFontDef { em_scale: 1024.0, glyphs }));
    }

    // DefineFont2 (48) / DefineFont3 (75)
    let flags = r.read_u8()?;
    let wide_offsets = (flags & 0x08) != 0;
    let _lang_code = r.read_u8()?;
    let name_len = r.read_u8()? as usize;
    let _font_name = r.read_slice(name_len)?;
    let num_glyphs = r.read_u16()? as usize;
    let table_start = r.pos;
    let mut offsets = Vec::with_capacity(num_glyphs);
    for _ in 0..num_glyphs {
        let off = if wide_offsets {
            r.read_u32()? as usize
        } else {
            r.read_u16()? as usize
        };
        offsets.push(off);
    }
    let mut glyphs = Vec::with_capacity(num_glyphs);
    for off in offsets {
        let abs = table_start + off;
        if abs < bytes.len() {
            let mut gr = SwfReader::new(&bytes[abs..]);
            let (fills, _) = read_shape_records_only(&mut gr).unwrap_or_default();
            let edges: Vec<SwfEdge> = fills.into_values().flatten().collect();
            glyphs.push(edges);
        } else {
            glyphs.push(Vec::new());
        }
    }
    let em_scale = if version >= 3 { 20480.0 } else { 1024.0 };
    Ok((font_id, SwfFontDef { em_scale, glyphs }))
}

fn parse_define_text(
    bytes: &[u8],
    is_v2: bool,
    fonts: &HashMap<u16, SwfFontDef>,
    glyph_fonts: &mut HashMap<String, HashMap<String, String>>,
) -> Result<(u16, VectorSymbol), SwfImportError> {
    let mut r = SwfReader::new(bytes);
    let char_id = r.read_u16()?;
    let _bounds = r.read_rect()?;
    let text_mat = r.read_matrix()?;
    let glyph_bits = r.read_u8()? as usize;
    let advance_bits = r.read_u8()? as usize;

    let mut cur_font_id = 0u16;
    let mut cur_color = [255u8, 255, 255, 255];
    let mut cur_x = 0i32;
    let mut cur_y = 0i32;
    let mut cur_height = 240u16; // twips
    let mut glyph_runs: Vec<GlyphRun> = Vec::new();

    let (t_pos, t_scale, _t_rot) = decompose_matrix(text_mat, [0.0, 0.0]);
    const GLYPH_NORM_TWIPS: f32 = 2000.0; // 100px normalized glyph EM size

    while r.remaining() >= 1 {
        let hdr = r.read_u8()?;
        if hdr == 0 {
            break;
        }
        let has_font = (hdr & 0x08) != 0;
        let has_color = (hdr & 0x04) != 0;
        let has_y = (hdr & 0x02) != 0;
        let has_x = (hdr & 0x01) != 0;
        if has_font {
            cur_font_id = r.read_u16()?;
        }
        if has_color {
            cur_color = if is_v2 { r.read_rgba()? } else { r.read_rgb()? };
        }
        if has_x {
            cur_x = r.read_u16()? as i16 as i32;
        }
        if has_y {
            cur_y = r.read_u16()? as i16 as i32;
        }
        if has_font {
            cur_height = r.read_u16()?;
        }
        let glyph_count = r.read_u8()? as usize;
        let font_opt = fonts.get(&cur_font_id);
        let glyph_scale = ((cur_height as f32) / GLYPH_NORM_TWIPS) * t_scale[0];

        let run_start_x = (text_mat.a * cur_x as f32 + text_mat.c * cur_y as f32) / TWIPS_PER_PX + t_pos[0];
        let run_start_y = (text_mat.b * cur_x as f32 + text_mat.d * cur_y as f32) / TWIPS_PER_PX + t_pos[1];
        let mut g_pairs: Vec<i32> = Vec::with_capacity(glyph_count * 2);

        for _ in 0..glyph_count {
            let g_idx = r.read_ub(glyph_bits)? as usize;
            let g_adv = r.read_sb(advance_bits)?;
            if let Some(font) = font_opt {
                if let Some(g_edges) = font.glyphs.get(g_idx) {
                    if !g_edges.is_empty() {
                        let fkey = cur_font_id.to_string();
                        let gkey = g_idx.to_string();
                        let ftable = glyph_fonts.entry(fkey).or_default();
                        if !ftable.contains_key(&gkey) {
                            let norm = GLYPH_NORM_TWIPS / font.em_scale.max(1.0);
                            let sc = |p: [i32; 2]| {
                                [(p[0] as f32 * norm).round() as i32, (p[1] as f32 * norm).round() as i32]
                            };
                            let norm_edges: Vec<SwfEdge> = g_edges
                                .iter()
                                .map(|e| match *e {
                                    SwfEdge::Line(a, b) => SwfEdge::Line(sc(a), sc(b)),
                                    SwfEdge::Quad(a, c, b) => SwfEdge::Quad(sc(a), sc(c), sc(b)),
                                })
                                .collect();
                            let d = stitch_edges_to_svg_d(norm_edges, true);
                            if !d.is_empty() {
                                ftable.insert(gkey, d);
                            }
                        }
                    }
                    let adv_px_x10 = ((g_adv as f32 * text_mat.a) / TWIPS_PER_PX * 10.0).round() as i32;
                    g_pairs.push(g_idx as i32);
                    g_pairs.push(adv_px_x10);
                }
            }
            cur_x += g_adv;
        }
        r.align_byte();

        if !g_pairs.is_empty() {
            glyph_runs.push(GlyphRun {
                font: cur_font_id,
                color: cur_color,
                x: round2(run_start_x),
                y: round2(run_start_y),
                scale: round3(glyph_scale),
                g: g_pairs,
            });
        }
    }

    Ok((
        char_id,
        VectorSymbol {
            id: format!("swf_stext_{char_id}"),
            duration: 0.0,
            parts: Vec::new(),
            layers: Vec::new(),
            glyph_runs,
            default_slots: HashMap::new(),
        },
    ))
}

#[derive(Debug, Clone, Copy)]
struct SwfColorTransform {
    mult: [f32; 4], // [r, g, b, a] normalized (1.0 = identity)
    add: [f32; 4],  // [r, g, b, a] in [-255..255]
}

impl SwfColorTransform {
    fn alpha(&self) -> f32 {
        (self.mult[3] + self.add[3] / 255.0).clamp(0.0, 1.0)
    }

    fn to_rgb_tint(&self) -> Option<[f32; 8]> {
        let is_identity_rgb = (self.mult[0] - 1.0).abs() < 1e-3
            && (self.mult[1] - 1.0).abs() < 1e-3
            && (self.mult[2] - 1.0).abs() < 1e-3
            && self.add[0].abs() < 0.5
            && self.add[1].abs() < 0.5
            && self.add[2].abs() < 0.5;
        if is_identity_rgb {
            None
        } else {
            Some([
                self.mult[0],
                self.mult[1],
                self.mult[2],
                self.mult[3],
                self.add[0],
                self.add[1],
                self.add[2],
                self.add[3],
            ])
        }
    }
}

// ============================================================================
// Low-level SWF Bit / Byte Reader
// ============================================================================

#[derive(Debug, Clone, Copy)]
struct SwfRect {
    x_min: i32,
    x_max: i32,
    y_min: i32,
    y_max: i32,
}

#[derive(Debug, Clone, Copy)]
struct SwfMatrix {
    a: f32, // scale_x
    b: f32, // rotate_skew0
    c: f32, // rotate_skew1
    d: f32, // scale_y
    tx: i32,
    ty: i32,
}

fn decompose_matrix(m: SwfMatrix, stage_offset: [f32; 2]) -> ([f32; 2], [f32; 2], f32) {
    let (pos, scale, rot, _) = decompose_matrix_with_skew(m, stage_offset);
    (pos, scale, rot)
}

fn decompose_matrix_with_skew(
    m: SwfMatrix,
    stage_offset: [f32; 2],
) -> ([f32; 2], [f32; 2], f32, Option<[f32; 2]>) {
    let pos = [
        m.tx as f32 / TWIPS_PER_PX + stage_offset[0],
        m.ty as f32 / TWIPS_PER_PX + stage_offset[1],
    ];
    // Exact QR decomposition matching Canvas order: T(pos) * R(rot) * S(sx, sy) * SkewX(atan(k))
    // Column 1: [sx*cos, sx*sin] = [a, b]
    // Column 2: R(rot) * [sx*k, sy] = [c, d]  =>  [u, sy] = R(-rot) * [c, d], k = u / sx
    let sx = m.a.hypot(m.b).max(1e-4);
    let rot_rad = m.b.atan2(m.a);
    let rot_deg = rot_rad.to_degrees();
    let (sin_r, cos_r) = rot_rad.sin_cos();
    let u = m.c * cos_r + m.d * sin_r;
    let sy_raw = -m.c * sin_r + m.d * cos_r;
    let sy = if sy_raw.abs() < 1e-4 {
        if sy_raw < 0.0 { -1e-4 } else { 1e-4 }
    } else {
        sy_raw
    };
    let k = u / sx;
    let skew_x_deg = k.atan().to_degrees();
    let skew = if skew_x_deg.abs() > 0.15 && skew_x_deg.abs() < 89.0 {
        Some([skew_x_deg, 0.0])
    } else {
        None
    };
    (pos, [sx, sy], rot_deg, skew)
}

struct SwfReader<'a> {
    data: &'a [u8],
    pos: usize,
    bit_buf: u8,
    bit_rem: u8,
}

impl<'a> SwfReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            bit_buf: 0,
            bit_rem: 0,
        }
    }

    fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    fn align_byte(&mut self) {
        self.bit_rem = 0;
        self.bit_buf = 0;
    }

    fn read_u8(&mut self) -> Result<u8, SwfImportError> {
        self.align_byte();
        if self.pos >= self.data.len() {
            return Err(SwfImportError::UnexpectedEof("u8"));
        }
        let b = self.data[self.pos];
        self.pos += 1;
        Ok(b)
    }

    fn read_u16(&mut self) -> Result<u16, SwfImportError> {
        self.align_byte();
        if self.pos + 2 > self.data.len() {
            return Err(SwfImportError::UnexpectedEof("u16"));
        }
        let v = u16::from_le_bytes([self.data[self.pos], self.data[self.pos + 1]]);
        self.pos += 2;
        Ok(v)
    }

    fn read_u32(&mut self) -> Result<u32, SwfImportError> {
        self.align_byte();
        if self.pos + 4 > self.data.len() {
            return Err(SwfImportError::UnexpectedEof("u32"));
        }
        let v = u32::from_le_bytes([
            self.data[self.pos],
            self.data[self.pos + 1],
            self.data[self.pos + 2],
            self.data[self.pos + 3],
        ]);
        self.pos += 4;
        Ok(v)
    }

    fn read_slice(&mut self, len: usize) -> Result<&'a [u8], SwfImportError> {
        self.align_byte();
        if self.pos + len > self.data.len() {
            return Err(SwfImportError::UnexpectedEof("slice"));
        }
        let s = &self.data[self.pos..self.pos + len];
        self.pos += len;
        Ok(s)
    }

    fn read_cstr(&mut self) -> Result<String, SwfImportError> {
        self.align_byte();
        let start = self.pos;
        while self.pos < self.data.len() && self.data[self.pos] != 0 {
            self.pos += 1;
        }
        let s = String::from_utf8_lossy(&self.data[start..self.pos]).to_string();
        if self.pos < self.data.len() {
            self.pos += 1; // consume NUL
        }
        Ok(s)
    }

    fn read_rgb(&mut self) -> Result<[u8; 4], SwfImportError> {
        let s = self.read_slice(3)?;
        Ok([s[0], s[1], s[2], 255])
    }

    fn read_rgba(&mut self) -> Result<[u8; 4], SwfImportError> {
        let s = self.read_slice(4)?;
        Ok([s[0], s[1], s[2], s[3]])
    }

    fn read_ub(&mut self, mut nbits: usize) -> Result<u32, SwfImportError> {
        let mut val: u32 = 0;
        while nbits > 0 {
            if self.bit_rem == 0 {
                if self.pos >= self.data.len() {
                    return Err(SwfImportError::UnexpectedEof("bits"));
                }
                self.bit_buf = self.data[self.pos];
                self.pos += 1;
                self.bit_rem = 8;
            }
            let take = nbits.min(self.bit_rem as usize);
            let shift = self.bit_rem as usize - take;
            let mask = ((1u16 << take) - 1) as u8;
            let bits = (self.bit_buf >> shift) & mask;
            val = (val << take) | (bits as u32);
            self.bit_rem -= take as u8;
            nbits -= take;
        }
        Ok(val)
    }

    fn read_sb(&mut self, nbits: usize) -> Result<i32, SwfImportError> {
        if nbits == 0 {
            return Ok(0);
        }
        let raw = self.read_ub(nbits)?;
        let sign_bit = 1u32 << (nbits - 1);
        if (raw & sign_bit) != 0 {
            let mask = if nbits >= 32 { 0 } else { !((1u32 << nbits) - 1) };
            Ok((raw | mask) as i32)
        } else {
            Ok(raw as i32)
        }
    }

    fn read_fb(&mut self, nbits: usize) -> Result<f32, SwfImportError> {
        Ok(self.read_sb(nbits)? as f32 / 65536.0)
    }

    fn read_rect(&mut self) -> Result<SwfRect, SwfImportError> {
        self.align_byte();
        let nbits = self.read_ub(5)? as usize;
        let x_min = self.read_sb(nbits)?;
        let x_max = self.read_sb(nbits)?;
        let y_min = self.read_sb(nbits)?;
        let y_max = self.read_sb(nbits)?;
        self.align_byte();
        Ok(SwfRect {
            x_min,
            x_max,
            y_min,
            y_max,
        })
    }

    fn read_matrix(&mut self) -> Result<SwfMatrix, SwfImportError> {
        self.align_byte();
        let mut a = 1.0_f32;
        let mut d = 1.0_f32;
        let mut b = 0.0_f32;
        let mut c = 0.0_f32;

        if self.read_ub(1)? != 0 {
            let nbits = self.read_ub(5)? as usize;
            a = self.read_fb(nbits)?;
            d = self.read_fb(nbits)?;
        }
        if self.read_ub(1)? != 0 {
            let nbits = self.read_ub(5)? as usize;
            b = self.read_fb(nbits)?;
            c = self.read_fb(nbits)?;
        }
        let tbits = self.read_ub(5)? as usize;
        let tx = self.read_sb(tbits)?;
        let ty = self.read_sb(tbits)?;
        self.align_byte();
        Ok(SwfMatrix { a, b, c, d, tx, ty })
    }

    fn read_cxform(&mut self) -> Result<SwfColorTransform, SwfImportError> {
        self.align_byte();
        let has_add = self.read_ub(1)? != 0;
        let has_mult = self.read_ub(1)? != 0;
        let nbits = self.read_ub(4)? as usize;
        let mut mult = [1.0_f32; 4];
        let mut add = [0.0_f32; 4];
        if has_mult {
            mult[0] = self.read_sb(nbits)? as f32 / 256.0;
            mult[1] = self.read_sb(nbits)? as f32 / 256.0;
            mult[2] = self.read_sb(nbits)? as f32 / 256.0;
            mult[3] = self.read_sb(nbits)? as f32 / 256.0;
        }
        if has_add {
            add[0] = self.read_sb(nbits)? as f32;
            add[1] = self.read_sb(nbits)? as f32;
            add[2] = self.read_sb(nbits)? as f32;
            add[3] = self.read_sb(nbits)? as f32;
        }
        self.align_byte();
        Ok(SwfColorTransform { mult, add })
    }

    fn read_cxform_alpha(&mut self) -> Result<f32, SwfImportError> {
        Ok(self.read_cxform()?.alpha())
    }
}

fn sanitize_id(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

// ============================================================================
// Unit Tests (Real Zlib-Compressed CWS SWF Binary Roundtrip)
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::ZlibEncoder;
    use flate2::Compression;
    use std::io::Write;

    struct BitWriter {
        bytes: Vec<u8>,
        cur: u8,
        used: u8,
    }

    impl BitWriter {
        fn new() -> Self {
            Self {
                bytes: Vec::new(),
                cur: 0,
                used: 0,
            }
        }

        fn write_ub(&mut self, val: u32, nbits: usize) {
            for i in (0..nbits).rev() {
                let bit = ((val >> i) & 1) as u8;
                self.cur = (self.cur << 1) | bit;
                self.used += 1;
                if self.used == 8 {
                    self.bytes.push(self.cur);
                    self.cur = 0;
                    self.used = 0;
                }
            }
        }

        fn write_sb(&mut self, val: i32, nbits: usize) {
            let mask = if nbits >= 32 { u32::MAX } else { (1u32 << nbits) - 1 };
            self.write_ub((val as u32) & mask, nbits);
        }

        fn align(&mut self) {
            if self.used > 0 {
                self.cur <<= 8 - self.used;
                self.bytes.push(self.cur);
                self.cur = 0;
                self.used = 0;
            }
        }

        fn push_u8(&mut self, v: u8) {
            self.align();
            self.bytes.push(v);
        }

        fn push_u16(&mut self, v: u16) {
            self.align();
            self.bytes.extend_from_slice(&v.to_le_bytes());
        }

        fn push_rect(&mut self, x_min: i32, x_max: i32, y_min: i32, y_max: i32) {
            self.align();
            let nbits = 16usize;
            self.write_ub(nbits as u32, 5);
            self.write_sb(x_min, nbits);
            self.write_sb(x_max, nbits);
            self.write_sb(y_min, nbits);
            self.write_sb(y_max, nbits);
            self.align();
        }

        fn push_matrix_translate(&mut self, tx_twips: i32, ty_twips: i32) {
            self.align();
            self.write_ub(0, 1); // no scale
            self.write_ub(0, 1); // no rotate
            let tbits = 16usize;
            self.write_ub(tbits as u32, 5);
            self.write_sb(tx_twips, tbits);
            self.write_sb(ty_twips, tbits);
            self.align();
        }
    }

    fn push_tag(out: &mut Vec<u8>, code: u16, payload: &[u8]) {
        if payload.len() < 63 {
            let hdr = (code << 6) | (payload.len() as u16);
            out.extend_from_slice(&hdr.to_le_bytes());
        } else {
            let hdr = (code << 6) | 0x3F;
            out.extend_from_slice(&hdr.to_le_bytes());
            out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        }
        out.extend_from_slice(payload);
    }

    fn build_sample_cws_swf() -> Vec<u8> {
        let mut body = BitWriter::new();
        // Stage 800x450 px = 16000x9000 twips
        body.push_rect(0, 16000, 0, 9000);
        // 24 fps (8.8 fixed = 24 * 256)
        body.push_u16(24 * 256);
        // 3 frames
        body.push_u16(3);

        let mut tags = body.bytes;

        // Tag 9: SetBackgroundColor (#101828)
        push_tag(&mut tags, 9, &[0x10, 0x18, 0x28]);

        // Tag 32: DefineShape3 (id = 1): red-orange curved shield with gold stroke
        let mut sh = BitWriter::new();
        sh.push_u16(1); // shape_id
        sh.push_rect(0, 2000, 0, 2000);
        // FillStyleArray: 1 solid RGBA fill
        sh.push_u8(1);
        sh.push_u8(0x00); // solid
        sh.push_u8(239);
        sh.push_u8(68);
        sh.push_u8(68);
        sh.push_u8(255);
        // LineStyleArray: 1 RGBA stroke (width = 60 twips = 3px)
        sh.push_u8(1);
        sh.push_u16(60);
        sh.push_u8(250);
        sh.push_u8(204);
        sh.push_u8(21);
        sh.push_u8(255);
        // NumFillBits = 1, NumLineBits = 1
        sh.write_ub(1, 4);
        sh.write_ub(1, 4);
        // StyleChangeRecord: move_to(0,0), fill1=1, line=1
        sh.write_ub(0, 1); // non-edge
        sh.write_ub(0, 1); // new_styles
        sh.write_ub(1, 1); // line_style
        sh.write_ub(1, 1); // fill1
        sh.write_ub(0, 1); // fill0
        sh.write_ub(1, 1); // move_to
        sh.write_ub(12, 5); // move_bits
        sh.write_sb(0, 12);
        sh.write_sb(0, 12);
        sh.write_ub(1, 1); // fill1 = 1
        sh.write_ub(1, 1); // line = 1
        // Straight edge right: dx = +2000 (100px)
        sh.write_ub(1, 1); // edge
        sh.write_ub(1, 1); // straight
        sh.write_ub(11, 4); // num_bits = 13
        sh.write_ub(0, 1); // not general
        sh.write_ub(0, 1); // horizontal
        sh.write_sb(2000, 13);
        // Curved edge down-left via quadratic control (0, +1000) -> (-2000, +1000)
        sh.write_ub(1, 1); // edge
        sh.write_ub(0, 1); // curved
        sh.write_ub(11, 4); // num_bits = 13
        sh.write_sb(0, 13);
        sh.write_sb(1000, 13);
        sh.write_sb(-2000, 13);
        sh.write_sb(1000, 13);
        // Straight edge up: dy = -2000 (closes loop back to 0,0)
        sh.write_ub(1, 1); // edge
        sh.write_ub(1, 1); // straight
        sh.write_ub(11, 4); // num_bits = 13
        sh.write_ub(0, 1);
        sh.write_ub(1, 1); // vertical
        sh.write_sb(-2000, 13);
        // EndShapeRecord (6 zero bits)
        sh.write_ub(0, 6);
        sh.align();
        push_tag(&mut tags, 32, &sh.bytes);

        // Tag 43: FrameLabel ("intro_scene")
        push_tag(&mut tags, 43, b"intro_scene\0");

        // Frame 0: PlaceObject2 shape 1 at depth 1, pos (100, 120) px = (2000, 2400) twips
        let mut p0 = BitWriter::new();
        p0.push_u8(0x20 | 0x04 | 0x02); // has_name | has_matrix | has_char
        p0.push_u16(1); // depth
        p0.push_u16(1); // char_id
        p0.push_matrix_translate(2000, 2400);
        p0.bytes.extend_from_slice(b"hero_badge\0");
        push_tag(&mut tags, 26, &p0.bytes);
        push_tag(&mut tags, 1, &[]); // ShowFrame 0

        // Frame 1: Move depth 1 to pos (300, 180) px = (6000, 3600) twips
        let mut p1 = BitWriter::new();
        p1.push_u8(0x04 | 0x01); // has_matrix | move
        p1.push_u16(1);
        p1.push_matrix_translate(6000, 3600);
        push_tag(&mut tags, 26, &p1.bytes);
        push_tag(&mut tags, 1, &[]); // ShowFrame 1

        // Frame 2: Move depth 1 to pos (500, 220) px = (10000, 4400) twips
        let mut p2 = BitWriter::new();
        p2.push_u8(0x04 | 0x01);
        p2.push_u16(1);
        p2.push_matrix_translate(10000, 4400);
        push_tag(&mut tags, 26, &p2.bytes);
        push_tag(&mut tags, 1, &[]); // ShowFrame 2

        // Tag 0: End
        push_tag(&mut tags, 0, &[]);

        // Compress with zlib -> CWS SWF
        let uncompressed_len = (8 + tags.len()) as u32;
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(&tags).unwrap();
        let compressed = encoder.finish().unwrap();

        let mut swf = Vec::with_capacity(8 + compressed.len());
        swf.extend_from_slice(b"CWS");
        swf.push(10); // SWF version 10
        swf.extend_from_slice(&uncompressed_len.to_le_bytes());
        swf.extend_from_slice(&compressed);
        swf
    }

    #[test]
    fn imports_compressed_cws_swf_losslessly_into_valid_project() {
        let swf = build_sample_cws_swf();
        let (project, summary) = import_swf_bytes(&swf, "test_badge").expect("swf import failed");

        assert!(summary.compressed);
        assert_eq!(summary.version, 10);
        assert_eq!(summary.width, 800);
        assert_eq!(summary.height, 450);
        assert!((summary.fps - 24.0).abs() < 1e-3);
        assert_eq!(summary.frame_count, 3);
        assert_eq!(summary.shape_count, 1);
        assert_eq!(summary.main_layer_count, 1);
        assert_eq!(summary.frame_labels, vec![(0, "intro_scene".to_string())]);

        assert_eq!(project.canvas.background, [0x10, 0x18, 0x28, 255]);
        assert_eq!(project.symbols.len(), 1);
        let sym = &project.symbols[0];
        assert_eq!(sym.id, "swf_shape_1");
        assert_eq!(sym.parts.len(), 2, "expected 1 fill part + 1 stroke part");
        let fill_d = sym.parts[0].shape.d.as_deref().unwrap();
        assert!(
            fill_d.contains('q') || fill_d.contains('Q'),
            "expected quadratic Bezier curve in SVG d: {fill_d}"
        );
        assert!(
            fill_d.ends_with('z') || fill_d.ends_with('Z'),
            "expected closed fill loop: {fill_d}"
        );

        let shot = &project.shots[0];
        assert_eq!(shot.id, "intro_scene");
        let layer = &shot.layers[0];
        assert!(layer.id.starts_with("hero_badge"));
        match &layer.transform.position {
            Animated::Keyframes(kf) => {
                assert_eq!(kf.keyframes.len(), 3);
                assert_eq!(kf.keyframes[0].value, [100.0, 120.0]);
                assert_eq!(kf.keyframes[1].value, [300.0, 180.0]);
                assert_eq!(kf.keyframes[2].value, [500.0, 220.0]);
            }
            other => panic!("expected animated position keyframes, got {other:?}"),
        }

        // Must pass full VectorFilm core validation!
        project
            .validate()
            .expect("imported SWF project should pass core validation");
    }

    #[test]
    fn imports_stream_sound_adpcm_and_video_stream() {
        let mut body = BitWriter::new();
        body.push_rect(0, 12800, 0, 7200); // 640x360
        body.push_u16(24 * 256);
        body.push_u16(2);
        let mut tags = body.bytes;

        // Tag 45: SoundStreamHead2 (MP3 format=2, 44.1kHz rate=3, 16-bit, stereo)
        push_tag(&mut tags, 45, &[0x0F, (2 << 4) | (3 << 2) | 0x03, 0x00, 0x04, 0x00, 0x00]);

        // Tag 14: DefineSound (id=10, ADPCM format=1, 22kHz rate=2, 16-bit, mono)
        let mut adpcm = BitWriter::new();
        adpcm.push_u16(10); // sound_id
        adpcm.push_u8((1 << 4) | (2 << 2) | 0x02); // ADPCM, 22kHz, 16-bit, mono
        adpcm.push_u16(4); // sample_count low
        adpcm.push_u16(0); // sample_count high
        // ADPCM payload: code_size=2 (4-bit), initial sample=100, step_idx=5, 3 deltas
        adpcm.write_ub(2, 2);
        adpcm.write_sb(100, 16);
        adpcm.write_ub(5, 6);
        adpcm.write_ub(1, 4);
        adpcm.write_ub(2, 4);
        adpcm.write_ub(9, 4);
        adpcm.align();
        push_tag(&mut tags, 14, &adpcm.bytes);

        // Tag 60: DefineVideoStream (id=20, 2 frames, 320x240, codec_id=2 Sorenson H.263)
        let mut vid = BitWriter::new();
        vid.push_u16(20);
        vid.push_u16(2);
        vid.push_u16(320);
        vid.push_u16(240);
        vid.push_u8(0);
        vid.push_u8(2); // Sorenson H.263
        push_tag(&mut tags, 60, &vid.bytes);

        // Frame 0: StartSound(10), SoundStreamBlock(MP3), VideoFrame(20, 0), PlaceObject2(20)
        push_tag(&mut tags, 15, &[10, 0, 0]);
        push_tag(&mut tags, 19, &[0x00, 0x04, 0x00, 0x00, 0xFF, 0xFB, 0x90, 0x00]);
        push_tag(&mut tags, 61, &[20, 0, 0, 0, 0xAA, 0xBB, 0xCC]);
        let mut pl = BitWriter::new();
        pl.push_u8(0x04 | 0x02);
        pl.push_u16(1);
        pl.push_u16(20);
        pl.push_matrix_translate(400, 400);
        push_tag(&mut tags, 26, &pl.bytes);
        push_tag(&mut tags, 1, &[]); // ShowFrame 0

        // Frame 1: SoundStreamBlock + VideoFrame(20, 1)
        push_tag(&mut tags, 19, &[0x00, 0x04, 0x00, 0x00, 0x11, 0x22]);
        push_tag(&mut tags, 61, &[20, 0, 1, 0, 0xDD, 0xEE]);
        push_tag(&mut tags, 1, &[]); // ShowFrame 1
        push_tag(&mut tags, 0, &[]); // End

        let total_len = (8 + tags.len()) as u32;
        let mut swf = Vec::with_capacity(8 + tags.len());
        swf.extend_from_slice(b"FWS");
        swf.push(9);
        swf.extend_from_slice(&total_len.to_le_bytes());
        swf.extend_from_slice(&tags);

        let (project, summary) = import_swf_bytes(&swf, "media_swf").expect("import media swf");
        assert_eq!(summary.sound_count, 2, "expected 1 ADPCM event sound + 1 MP3 stream sound");
        assert_eq!(summary.video_count, 1, "expected 1 extracted FLV video stream");
        assert_eq!(project.audio.len(), 2);

        // ADPCM decoded to valid RIFF/WAVE header
        let wav = summary.extracted_audio.iter().find(|a| a.filename.ends_with(".wav")).unwrap();
        assert_eq!(&wav.bytes[0..4], b"RIFF");
        assert_eq!(&wav.bytes[8..12], b"WAVE");

        // MP3 stream concatenated cleanly
        let mp3 = summary.extracted_audio.iter().find(|a| a.filename.ends_with(".mp3")).unwrap();
        assert_eq!(mp3.bytes, vec![0xFF, 0xFB, 0x90, 0x00, 0x11, 0x22]);

        // Video packed into valid FLV header + native VideoLayer symbol
        let flv = &summary.extracted_videos[0];
        assert_eq!(&flv.flv_bytes[0..3], b"FLV");
        assert_eq!(flv.filename, "swf_video_20.mp4");
        let vid_sym = project.symbols.iter().find(|s| s.id == "swf_video_20").unwrap();
        let vid_layer = vid_sym.layers[0].video.as_ref().unwrap();
        assert_eq!(vid_layer.width, 320);
        assert_eq!(vid_layer.height, 240);

        project.validate().expect("media swf project must pass validate");
    }

    #[test]
    fn imports_bitmaps_static_font_text_and_placeobject3_filters() {
        let mut body = BitWriter::new();
        body.push_rect(0, 12800, 0, 7200);
        body.push_u16(24 * 256);
        body.push_u16(1);
        let mut tags = body.bytes;

        // Tag 36: DefineBitsLossless2 (id=5, format=5 32-bit ARGB, 2x2 pixels)
        let raw_argb = vec![
            255, 255, 0, 0, 255, 0, 255, 0,
            255, 0, 0, 255, 128, 128, 128, 128,
        ];
        let mut zenc = ZlibEncoder::new(Vec::new(), Compression::default());
        zenc.write_all(&raw_argb).unwrap();
        let zdata = zenc.finish().unwrap();
        let mut bmp = BitWriter::new();
        bmp.push_u16(5); // char_id
        bmp.push_u8(5); // format 5 (32-bit ARGB)
        bmp.push_u16(2); // width
        bmp.push_u16(2); // height
        bmp.bytes.extend_from_slice(&zdata);
        push_tag(&mut tags, 36, &bmp.bytes);

        // Tag 10: DefineFont (id=6, 1 square glyph)
        let mut fnt = BitWriter::new();
        fnt.push_u16(6); // font_id
        fnt.push_u16(2); // offset table: 1 glyph at byte offset 2
        // Minimal glyph SHAPE: fill_bits=1, line_bits=0, move(0,0), fill1=1, 4 edges
        fnt.write_ub(1, 4);
        fnt.write_ub(0, 4);
        fnt.write_ub(0, 1); // non-edge
        fnt.write_ub(0, 1); // new_styles
        fnt.write_ub(0, 1); // line
        fnt.write_ub(1, 1); // fill1
        fnt.write_ub(0, 1); // fill0
        fnt.write_ub(1, 1); // move_to
        fnt.write_ub(10, 5);
        fnt.write_sb(0, 10);
        fnt.write_sb(0, 10);
        fnt.write_ub(1, 1); // fill1 = 1
        // right +400
        fnt.write_ub(1, 1); fnt.write_ub(1, 1); fnt.write_ub(9, 4); fnt.write_ub(0, 1); fnt.write_ub(0, 1); fnt.write_sb(400, 11);
        // down +400
        fnt.write_ub(1, 1); fnt.write_ub(1, 1); fnt.write_ub(9, 4); fnt.write_ub(0, 1); fnt.write_ub(1, 1); fnt.write_sb(400, 11);
        // left -400
        fnt.write_ub(1, 1); fnt.write_ub(1, 1); fnt.write_ub(9, 4); fnt.write_ub(0, 1); fnt.write_ub(0, 1); fnt.write_sb(-400, 11);
        // up -400
        fnt.write_ub(1, 1); fnt.write_ub(1, 1); fnt.write_ub(9, 4); fnt.write_ub(0, 1); fnt.write_ub(1, 1); fnt.write_sb(-400, 11);
        fnt.write_ub(0, 6);
        fnt.align();
        push_tag(&mut tags, 10, &fnt.bytes);

        // Tag 11: DefineText (id=7, uses font 6, glyph 0)
        let mut txt = BitWriter::new();
        txt.push_u16(7);
        txt.push_rect(0, 2000, 0, 1000);
        txt.push_matrix_translate(0, 0);
        txt.push_u8(4); // glyph_bits
        txt.push_u8(10); // advance_bits
        txt.push_u8(0x80 | 0x08 | 0x04); // style record: has_font | has_color
        txt.push_u16(6); // font_id
        txt.push_u8(255); txt.push_u8(220); txt.push_u8(80); // gold RGB
        txt.push_u16(512); // height twips
        txt.push_u8(1); // 1 glyph
        txt.write_ub(0, 4); // glyph_index = 0
        txt.write_sb(300, 10); // advance
        txt.align();
        txt.push_u8(0); // end text records
        push_tag(&mut tags, 11, &txt.bytes);

        // Tag 70: PlaceObject3 bitmap 5 with BlurFilter (id=1) + BlendMode Multiply (3)
        let mut p3 = BitWriter::new();
        p3.push_u8(0x04 | 0x02); // has_matrix | has_char
        p3.push_u8(0x02 | 0x01); // has_blend_mode | has_filter_list
        p3.push_u16(1); // depth
        p3.push_u16(5); // bitmap char_id
        p3.push_matrix_translate(200, 200);
        // FilterList: 1 BlurFilter (blurX=8.0, blurY=8.0)
        p3.push_u8(1);
        p3.push_u8(1); // BlurFilter
        p3.bytes.extend_from_slice(&(8u32 << 16).to_le_bytes());
        p3.bytes.extend_from_slice(&(8u32 << 16).to_le_bytes());
        p3.push_u8(1); // passes
        p3.push_u8(3); // BlendMode::Multiply
        push_tag(&mut tags, 70, &p3.bytes);

        // PlaceObject2 static text 7 at depth 2
        let mut pt = BitWriter::new();
        pt.push_u8(0x04 | 0x02);
        pt.push_u16(2);
        pt.push_u16(7);
        pt.push_matrix_translate(600, 600);
        push_tag(&mut tags, 26, &pt.bytes);

        push_tag(&mut tags, 1, &[]);
        push_tag(&mut tags, 0, &[]);

        let total_len = (8 + tags.len()) as u32;
        let mut swf = Vec::with_capacity(8 + tags.len());
        swf.extend_from_slice(b"FWS");
        swf.push(10);
        swf.extend_from_slice(&total_len.to_le_bytes());
        swf.extend_from_slice(&tags);

        let (project, summary) = import_swf_bytes(&swf, "full_swf").expect("import full_swf");
        assert_eq!(summary.bitmap_count, 1);
        assert_eq!(summary.font_count, 1);
        assert_eq!(summary.text_count, 1);
        assert_eq!(&summary.extracted_images[0].bytes[0..4], &[0x89, b'P', b'N', b'G']);

        // Static text compiled into compact GlyphRun + Project.glyph_fonts
        assert!(project.glyph_fonts.get("6").unwrap().get("0").unwrap().starts_with('M'));
        let stxt = project.symbols.iter().find(|s| s.id == "swf_stext_7").unwrap();
        assert_eq!(stxt.glyph_runs.len(), 1);
        assert_eq!(stxt.glyph_runs[0].font, 6);
        assert_eq!(stxt.glyph_runs[0].g.len(), 2);

        // PlaceObject3 BlurFilter & BlendMode mapped onto main stage layer
        let bmp_layer = &project.shots[0].layers[0];
        assert_eq!(bmp_layer.blend_mode, BlendMode::Multiply);
        assert_eq!(bmp_layer.filters.len(), 1);
        match bmp_layer.filters[0] {
            LayerFilter::Blur { radius } => assert!((radius - 8.0).abs() < 0.01),
            ref other => panic!("expected Blur filter, got {other:?}"),
        }

        project.validate().expect("full_swf must pass validate");
    }
}
