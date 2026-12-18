use gif::{Encoder, Frame, Repeat};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use thiserror::Error;
use vectorfilm_core::Project;
use vectorfilm_render::{Pixmap, RenderError, VectorRenderer};

/// Single-source-of-truth 60fps VectorFilm Canvas2D engine runtime shared across
/// local Studio preview, standalone HTML5 export, and web platform.
pub const UNIFIED_PLAYER_RUNTIME_JS: &str = include_str!("../../../runtime/vectorfilm-player.js");

#[derive(Debug, Error)]
pub enum ExportError {
    #[error("render error: {0}")]
    Render(#[from] RenderError),
    #[error("gif encoding error: {0}")]
    Gif(#[from] gif::EncodingError),
    #[error("invalid fps: {0}")]
    InvalidFps(f32),
    #[error("dimensions must fit in u16 for GIF export ({width}x{height})")]
    DimensionsTooLarge { width: u32, height: u32 },
    #[error("ffmpeg binary not found ({bin}); install ffmpeg or export to .gif instead")]
    FfmpegNotFound { bin: String },
    #[error("ffmpeg failed with status {code:?}: {stderr}")]
    FfmpegFailed { code: Option<i32>, stderr: String },
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

pub fn export_gif<R: VectorRenderer + ?Sized>(
    project: &Project,
    renderer: &mut R,
    fps: f32,
    output_path: &Path,
    override_size: Option<(u32, u32)>,
) -> Result<usize, ExportError> {
    if !fps.is_finite() || fps <= 0.0 {
        return Err(ExportError::InvalidFps(fps));
    }
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let (width, height) = override_size.unwrap_or((project.canvas.width, project.canvas.height));
    let w_u16 = u16::try_from(width).map_err(|_| ExportError::DimensionsTooLarge { width, height })?;
    let h_u16 = u16::try_from(height).map_err(|_| ExportError::DimensionsTooLarge { width, height })?;

    let file = File::create(output_path)?;
    let mut encoder = Encoder::new(file, w_u16, h_u16, &[])?;
    encoder.set_repeat(Repeat::Infinite)?;

    let total_frames = ((project.duration * fps).round() as usize).max(1);
    // GIF frame delay is in units of 10ms (centiseconds).
    let delay_cs = ((100.0 / fps).round() as u16).max(2);

    for frame_idx in 0..total_frames {
        let time = (frame_idx as f32 / fps).min(project.duration);
        let scene = project.evaluate_at(time);
        let pixmap = renderer.render_scene(&scene, Some((width, height)))?;
        let mut rgba = pixmap_to_unpremul_rgba(&pixmap);
        let mut frame = Frame::from_rgba_speed(w_u16, h_u16, &mut rgba, 10);
        frame.delay = delay_cs;
        encoder.write_frame(&frame)?;
    }

    Ok(total_frames)
}


pub fn export_video_ffmpeg<R: VectorRenderer + ?Sized>(
    project: &Project,
    renderer: &mut R,
    fps: f32,
    output_path: &Path,
    override_size: Option<(u32, u32)>,
    ffmpeg_bin: Option<&Path>,
    asset_base_dir: Option<&Path>,
) -> Result<usize, ExportError> {
    export_video_ffmpeg_with_progress(
        project,
        renderer,
        fps,
        output_path,
        override_size,
        ffmpeg_bin,
        asset_base_dir,
        |_, _| true,
    )
}

/// Same as `export_video_ffmpeg`, invoking `on_progress(current_frame, total_frames) -> bool`
/// after each frame. Return `false` to cancel export cleanly.
pub fn export_video_ffmpeg_with_progress<R: VectorRenderer + ?Sized, F>(
    project: &Project,
    renderer: &mut R,
    fps: f32,
    output_path: &Path,
    override_size: Option<(u32, u32)>,
    ffmpeg_bin: Option<&Path>,
    asset_base_dir: Option<&Path>,
    mut on_progress: F,
) -> Result<usize, ExportError>
where
    F: FnMut(usize, usize) -> bool,
{
    if !fps.is_finite() || fps <= 0.0 {
        return Err(ExportError::InvalidFps(fps));
    }
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let (width, height) = override_size.unwrap_or((project.canvas.width, project.canvas.height));
    let bin = ffmpeg_bin
        .map(|p| p.to_path_buf())
        .unwrap_or_else(discover_ffmpeg_binary);

    let mut cmd = Command::new(&bin);
    cmd.args([
        "-y",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "rgba",
        "-s",
        &format!("{width}x{height}"),
        "-r",
        &format!("{fps}"),
        "-i",
        "-",
    ]);

    let base_dir = asset_base_dir.unwrap_or_else(|| Path::new("."));
    let mut audio_inputs = Vec::new();
    let master_track = project
        .audio
        .iter()
        .find(|t| t.kind == "master" && base_dir.join(&t.source).exists());
    if let Some(track) = master_track {
        cmd.arg("-i").arg(base_dir.join(&track.source));
        audio_inputs.push((track.start, track.volume));
    } else {
        for track in &project.audio {
            let p = base_dir.join(&track.source);
            if p.exists() {
                cmd.arg("-i").arg(&p);
                audio_inputs.push((track.start, track.volume));
            }
        }
    }

    if !audio_inputs.is_empty() {
        let mut filters = Vec::new();
        let mut labels = Vec::new();
        for (i, (start, vol)) in audio_inputs.iter().enumerate() {
            let input_idx = i + 1;
            let delay_ms = (start * 1000.0).round() as u64;
            let label = format!("a{i}");
            filters.push(format!(
                "[{input_idx}:a]adelay={delay_ms}|{delay_ms},volume={vol}[{label}]"
            ));
            labels.push(format!("[{label}]"));
        }
        let mix = format!(
            "{}amix=inputs={}:duration=longest[aout]",
            labels.join(""),
            audio_inputs.len()
        );
        filters.push(mix);
        cmd.args(["-filter_complex", &filters.join(";")]);
        cmd.args(["-map", "0:v", "-map", "[aout]", "-shortest"]);
    }

    let is_webm = output_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("webm"))
        .unwrap_or(false);

    if is_webm {
        cmd.args(["-c:v", "libvpx-vp9", "-pix_fmt", "yuva420p"]);
    } else {
        cmd.args(["-c:v", "libx264", "-pix_fmt", "yuv420p"]);
    }
    cmd.arg(output_path);
    cmd.stdin(Stdio::piped()).stderr(Stdio::piped());

    let mut child = cmd.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            ExportError::FfmpegNotFound {
                bin: bin.display().to_string(),
            }
        } else {
            ExportError::Io(e)
        }
    })?;

    let total_frames = ((project.duration * fps).round() as usize).max(1);
    let mut cancelled = false;
    {
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| std::io::Error::other("failed to open ffmpeg stdin"))?;

        for frame_idx in 0..total_frames {
            if !on_progress(frame_idx, total_frames) {
                cancelled = true;
                break;
            }
            let time = (frame_idx as f32 / fps).min(project.duration);
            let scene = project.evaluate_at(time);
            let pixmap = renderer.render_scene(&scene, Some((width, height)))?;
            let rgba = pixmap_to_unpremul_rgba(&pixmap);
            stdin.write_all(&rgba)?;
            let _ = on_progress(frame_idx + 1, total_frames);
        }
    }

    if cancelled {
        let _ = child.kill();
        let _ = child.wait();
        let _ = fs::remove_file(output_path);
        return Err(ExportError::Io(std::io::Error::other("export cancelled")));
    }

    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Err(ExportError::FfmpegFailed {
            code: output.status.code(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }

    Ok(total_frames)
}


fn pixmap_to_unpremul_rgba(pixmap: &Pixmap) -> Vec<u8> {
    let src = pixmap.data();
    let mut out = Vec::with_capacity(src.len());
    for px in src.chunks_exact(4) {
        let a = px[3];
        if a == 255 || a == 0 {
            out.extend_from_slice(px);
        } else {
            let alpha = a as f32 / 255.0;
            out.push(((px[0] as f32 / alpha).min(255.0)) as u8);
            out.push(((px[1] as f32 / alpha).min(255.0)) as u8);
            out.push(((px[2] as f32 / alpha).min(255.0)) as u8);
            out.push(a);
        }
    }
    out
}

/// Export a VectorFilm project into a Lottie v5.7.4 JSON animation file.
pub fn export_lottie(
    project: &Project,
    fps: f32,
    output_path: &Path,
) -> Result<usize, ExportError> {
    if !fps.is_finite() || fps <= 0.0 {
        return Err(ExportError::InvalidFps(fps));
    }
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let total_frames = ((project.duration * fps).round() as usize).max(1);
    let mut lottie_layers = Vec::new();
    let mut ind = 1_usize;

    for shot in &project.shots {
        let shot_in = (shot.start * fps).round();
        let shot_out = ((shot.start + shot.duration) * fps).round();
        for layer in &shot.layers {
            let mut pos_kfs = Vec::new();
            let mut scale_kfs = Vec::new();
            let mut rot_kfs = Vec::new();
            let mut op_kfs = Vec::new();

            let sample_count = ((shot.duration * fps).round() as usize).max(2);
            for f in 0..=sample_count {
                let local_t = (f as f32 / fps).min(shot.duration);
                let frame_num = shot_in + f as f32;
                if let Some(tr) = project.sample_layer(&shot.id, &layer.id, local_t) {
                    pos_kfs.push(serde_json::json!({ "t": frame_num, "s": [tr.position[0], tr.position[1], 0] }));
                    scale_kfs.push(serde_json::json!({ "t": frame_num, "s": [tr.scale[0] * 100.0, tr.scale[1] * 100.0, 100] }));
                    rot_kfs.push(serde_json::json!({ "t": frame_num, "s": [tr.rotation] }));
                    op_kfs.push(serde_json::json!({ "t": frame_num, "s": [tr.opacity * 100.0] }));
                }
            }

            if let Some(inst) = &layer.symbol_instance {
                lottie_layers.push(serde_json::json!({
                    "ddd": 0,
                    "ind": ind,
                    "ty": 0,
                    "nm": format!("{}/{}", shot.id, layer.id),
                    "refId": format!("comp_{}", inst.symbol),
                    "w": project.canvas.width,
                    "h": project.canvas.height,
                    "sr": inst.speed.max(0.01),
                    "ks": {
                        "o": { "a": 1, "k": op_kfs },
                        "r": { "a": 1, "k": rot_kfs },
                        "p": { "a": 1, "k": pos_kfs },
                        "a": { "a": 0, "k": [0, 0, 0] },
                        "s": { "a": 1, "k": scale_kfs }
                    },
                    "ao": 0,
                    "ip": shot_in,
                    "op": shot_out,
                    "st": shot_in - inst.time_offset * fps,
                    "bm": 0
                }));
                ind += 1;
                continue;
            }

            let shapes = if let Some(vs) = &layer.vector_shape {
                build_lottie_vector_shapes(vs, shot_in, shot.duration, fps)
            } else {
                Vec::new()
            };

            lottie_layers.push(serde_json::json!({
                "ddd": 0,
                "ind": ind,
                "ty": 4,
                "nm": format!("{}/{}", shot.id, layer.id),
                "sr": 1,
                "ks": {
                    "o": { "a": 1, "k": op_kfs },
                    "r": { "a": 1, "k": rot_kfs },
                    "p": { "a": 1, "k": pos_kfs },
                    "a": { "a": 0, "k": [0, 0, 0] },
                    "s": { "a": 1, "k": scale_kfs }
                },
                "ao": 0,
                "shapes": shapes,
                "ip": shot_in,
                "op": shot_out,
                "st": shot_in,
                "bm": 0
            }));
            ind += 1;
        }
    }

    // Export reusable Flash VectorSymbols as native Lottie Precomp assets (`id: "comp_<symbol>"`)
    let mut lottie_assets = Vec::new();
    for sym in &project.symbols {
        let sym_dur = if sym.duration > 0.05 { sym.duration } else { project.duration };
        let sym_op = (sym_dur * fps).round().max(1.0);
        let mut comp_layers = Vec::new();
        let mut c_ind = 1u32;
        for part in &sym.parts {
            let shapes = build_lottie_vector_shapes(&part.shape, 0.0, sym_dur, fps);
            comp_layers.push(serde_json::json!({
                "ddd": 0,
                "ind": c_ind,
                "ty": 4,
                "nm": part.id,
                "sr": 1,
                "ks": {
                    "o": { "a": 0, "k": 100 },
                    "r": { "a": 0, "k": 0 },
                    "p": { "a": 0, "k": [part.offset[0], part.offset[1], 0] },
                    "a": { "a": 0, "k": [0, 0, 0] },
                    "s": { "a": 0, "k": [100, 100, 100] }
                },
                "ao": 0,
                "shapes": shapes,
                "ip": 0,
                "op": sym_op,
                "st": 0,
                "bm": 0
            }));
            c_ind += 1;
        }
        for sub in &sym.layers {
            let shapes = sub
                .vector_shape
                .as_ref()
                .map(|vs| build_lottie_vector_shapes(vs, 0.0, sym_dur, fps))
                .unwrap_or_default();
            let p0 = sub.transform.position.sample(0.0).unwrap_or([0.0, 0.0]);
            let r0 = sub.transform.rotation.sample(0.0).unwrap_or(0.0);
            let s0 = sub.transform.scale.sample(0.0).unwrap_or([1.0, 1.0]);
            comp_layers.push(serde_json::json!({
                "ddd": 0,
                "ind": c_ind,
                "ty": 4,
                "nm": sub.id,
                "sr": 1,
                "ks": {
                    "o": { "a": 0, "k": 100 },
                    "r": { "a": 0, "k": r0 },
                    "p": { "a": 0, "k": [p0[0], p0[1], 0] },
                    "a": { "a": 0, "k": [0, 0, 0] },
                    "s": { "a": 0, "k": [s0[0] * 100.0, s0[1] * 100.0, 100] }
                },
                "ao": 0,
                "shapes": shapes,
                "ip": 0,
                "op": sym_op,
                "st": 0,
                "bm": 0
            }));
            c_ind += 1;
        }
        lottie_assets.push(serde_json::json!({
            "id": format!("comp_{}", sym.id),
            "nm": sym.id,
            "layers": comp_layers
        }));
    }

    let lottie = serde_json::json!({
        "v": "5.7.4",
        "fr": fps,
        "ip": 0,
        "op": total_frames,
        "w": project.canvas.width,
        "h": project.canvas.height,
        "nm": project.project,
        "ddd": 0,
        "assets": lottie_assets,
        "layers": lottie_layers
    });

    fs::write(
        output_path,
        serde_json::to_string_pretty(&lottie).map_err(std::io::Error::other)?,
    )?;
    Ok(total_frames)
}

fn bezier_path_to_lottie_ks_value(path: &vectorfilm_core::vector::BezierPath) -> serde_json::Value {
    let n = path.segments.len();
    let mut v: Vec<[f32; 2]> = Vec::with_capacity(n + 1);
    let mut i_tan: Vec<[f32; 2]> = Vec::with_capacity(n + 1);
    let mut o_tan: Vec<[f32; 2]> = Vec::with_capacity(n + 1);

    v.push(path.start);
    i_tan.push([0.0, 0.0]);
    o_tan.push(
        path.segments
            .first()
            .map(|s| [s.ctrl1[0] - path.start[0], s.ctrl1[1] - path.start[1]])
            .unwrap_or([0.0, 0.0]),
    );

    for (k, seg) in path.segments.iter().enumerate() {
        let is_closing_to_start = path.closed
            && k + 1 == n
            && (seg.to[0] - path.start[0]).hypot(seg.to[1] - path.start[1]) < 1e-2;
        if is_closing_to_start {
            i_tan[0] = [seg.ctrl2[0] - path.start[0], seg.ctrl2[1] - path.start[1]];
        } else {
            v.push(seg.to);
            i_tan.push([seg.ctrl2[0] - seg.to[0], seg.ctrl2[1] - seg.to[1]]);
            let next_o = path
                .segments
                .get(k + 1)
                .map(|ns| [ns.ctrl1[0] - seg.to[0], ns.ctrl1[1] - seg.to[1]])
                .unwrap_or([0.0, 0.0]);
            o_tan.push(next_o);
        }
    }

    serde_json::json!({
        "c": path.closed,
        "v": v,
        "i": i_tan,
        "o": o_tan
    })
}

fn build_lottie_vector_shapes(
    vs: &vectorfilm_core::vector::VectorShape,
    shot_in: f32,
    shot_duration: f32,
    fps: f32,
) -> Vec<serde_json::Value> {
    let Some(first_eval) = vectorfilm_core::vector::evaluate_vector_shape(vs, 0.0) else {
        return Vec::new();
    };
    let is_path_animated = vs.path_keyframes.len() > 1 || !vs.deforms.is_empty();
    let mut group_items = Vec::new();

    if is_path_animated {
        let shot_frames = ((shot_duration * fps).round() as usize).max(1);
        let mut sh_kfs = Vec::with_capacity(shot_frames);
        for f in 0..shot_frames {
            let local_t = (f as f32 / fps).min(shot_duration);
            if let Some(ev) = vectorfilm_core::vector::evaluate_vector_shape(vs, local_t) {
                sh_kfs.push(serde_json::json!({
                    "t": shot_in + f as f32,
                    "s": [bezier_path_to_lottie_ks_value(&ev.path)]
                }));
            }
        }
        group_items.push(serde_json::json!({
            "ty": "sh",
            "nm": "Path",
            "ks": { "a": 1, "k": sh_kfs }
        }));
    } else {
        group_items.push(serde_json::json!({
            "ty": "sh",
            "nm": "Path",
            "ks": { "a": 0, "k": bezier_path_to_lottie_ks_value(&first_eval.path) }
        }));
    }

    if let Some(fill) = &first_eval.fill {
        let color = match fill {
            vectorfilm_core::vector::EvaluatedVectorFill::Solid { color } => *color,
            vectorfilm_core::vector::EvaluatedVectorFill::LinearGradient { color_start, .. } => {
                *color_start
            }
            vectorfilm_core::vector::EvaluatedVectorFill::RadialGradient { color_inner, .. } => {
                *color_inner
            }
        };
        group_items.push(serde_json::json!({
            "ty": "fl",
            "nm": "Fill",
            "c": {
                "a": 0,
                "k": [color[0] as f32 / 255.0, color[1] as f32 / 255.0, color[2] as f32 / 255.0, 1.0]
            },
            "o": { "a": 0, "k": color[3] as f32 / 255.0 * 100.0 }
        }));
    }

    if let Some(stroke) = &first_eval.stroke {
        let c = stroke.color;
        group_items.push(serde_json::json!({
            "ty": "st",
            "nm": "Stroke",
            "c": {
                "a": 0,
                "k": [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, 1.0]
            },
            "o": { "a": 0, "k": c[3] as f32 / 255.0 * 100.0 },
            "w": { "a": 0, "k": stroke.width },
            "lc": 2,
            "lj": 2
        }));
    }

    if let Some(stroke) = &first_eval.stroke {
        if stroke.trim_start > 0.0001 || stroke.trim_end < 0.9999 {
            group_items.push(serde_json::json!({
                "ty": "tm",
                "nm": "Trim Paths",
                "s": { "a": 0, "k": stroke.trim_start * 100.0 },
                "e": { "a": 0, "k": stroke.trim_end * 100.0 },
                "o": { "a": 0, "k": stroke.trim_offset * 360.0 }
            }));
        }
    }

    vec![serde_json::json!({
        "ty": "gr",
        "nm": "VectorGroup",
        "it": group_items
    })]
}


/// Export a self-contained standalone HTML5 player embedding all evaluated frames and SVG assets.
pub fn export_web_bundle(
    project: &Project,
    base_dir: &Path,
    fps: f32,
    output_path: &Path,
) -> Result<usize, ExportError> {
    if !fps.is_finite() || fps <= 0.0 {
        return Err(ExportError::InvalidFps(fps));
    }
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let mut svg_map = std::collections::HashMap::new();
    for asset in &project.assets {
        if let Ok(svg) = fs::read_to_string(base_dir.join(&asset.source)) {
            svg_map.insert(asset.id.clone(), svg);
        }
    }

    let total_frames = ((project.duration * fps).round() as usize).max(1);
    let payload = serde_json::json!({
        "project": project,
        "fps": fps,
        "assets": svg_map
    });
    let raw_json = serde_json::to_vec(&payload).map_err(std::io::Error::other)?;
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    std::io::Write::write_all(&mut gz, &raw_json)?;
    let compressed = gz.finish()?;
    let b64_data = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &compressed);

    let html = format!(
        r#"<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8"/>
<title>{title} — VectorFilm 60fps SWF Vector Player</title>
<style>
  * {{ box-sizing:border-box; }}
  body {{ margin:0; background:#090b10; color:#f1f5f9; font-family:"Microsoft YaHei",system-ui,sans-serif; display:flex; flex-direction:column; align-items:center; justify-content:center; height:100vh; gap:14px; }}
  canvas {{ max-width:94vw; max-height:80vh; border-radius:10px; border:1px solid rgba(255,255,255,0.12); background:#000; box-shadow:0 20px 60px rgba(0,0,0,0.65); }}
  .bar {{ display:flex; align-items:center; gap:12px; background:#12151d; padding:8px 16px; border-radius:10px; border:1px solid rgba(255,255,255,0.08); }}
  button {{ background:#3b82f6; color:#fff; border:none; padding:6px 16px; border-radius:6px; cursor:pointer; font-weight:600; }}
  button:hover {{ filter:brightness(1.12); }}
  .meta {{ font-size:12px; color:#94a3b8; }}
</style>
</head>
<body>
<canvas id="stage" width="{w}" height="{h}"></canvas>
<div class="bar">
  <button id="play">播放</button>
  <input id="scrub" type="range" min="0" max="1000" value="0" style="width:360px;"/>
  <span id="lbl" style="font-variant-numeric:tabular-nums;min-width:110px;">0.00s / {dur:.1}s</span>
  <span class="meta">VectorFilm SWF 60fps Pure-Vector Runtime</span>
</div>
<script>
const DATA_GZ_B64 = "{b64_data}";
const canvas = document.getElementById('stage');
const ctx = canvas.getContext('2d');
const scrub = document.getElementById('scrub');
const lbl = document.getElementById('lbl');
const playBtn = document.getElementById('play');
let PROJ = null, SYM_MAP = new Map(), PATH_CACHE = new Map();
let curTime = 0, playing = false, lastTs = 0;

function getPath2D(d) {{
  let p = PATH_CACHE.get(d);
  if (!p) {{ p = new Path2D(d); PATH_CACHE.set(d, p); }}
  return p;
}}
function rgba(c, mul=1) {{
  if (!c) return 'rgba(0,0,0,0)';
  return `rgba(${{Math.round(c[0])}},${{Math.round(c[1])}},${{Math.round(c[2])}},${{(c[3]/255)*mul}})`;
}}
function applyEase(e, u) {{
  u = Math.max(0, Math.min(1, u));
  if (!e || e === 'linear') return u;
  if (e === 'step') return u < 1 ? 0 : 1;
  if (e === 'ease_in') return u * u * u;
  if (e === 'ease_out') return 1 - Math.pow(1 - u, 3);
  if (e === 'ease_in_out') return u < 0.5 ? 4*u*u*u : 1 - Math.pow(-2*u + 2, 3) / 2;
  return u;
}}
function lerpVal(a, b, u) {{
  if (Array.isArray(a)) return a.map((v, i) => v + (b[i] - v) * u);
  return a + (b - a) * u;
}}
function kfTime(k) {{ return Array.isArray(k) ? k[0] : k.time; }}
function kfVal(k) {{ return Array.isArray(k) ? k[1] : k.value; }}
function kfEase(k) {{ return Array.isArray(k) ? k[2] : k.easing; }}
function sampleAnim(anim, t, fallback) {{
  if (anim === undefined || anim === null) return fallback;
  if (typeof anim === 'number' || Array.isArray(anim)) return anim;
  const kfs = anim.keyframes;
  if (!Array.isArray(kfs) || kfs.length === 0) return fallback;
  if (t <= kfTime(kfs[0])) return kfVal(kfs[0]);
  const last = kfs[kfs.length - 1];
  if (t >= kfTime(last)) return kfVal(last);
  for (let i = 0; i < kfs.length - 1; i++) {{
    const k0 = kfs[i], k1 = kfs[i + 1];
    const t0 = kfTime(k0), t1 = kfTime(k1);
    if (t >= t0 && t <= t1) {{
      const span = Math.max(1e-6, t1 - t0);
      const u = applyEase(kfEase(k0), (t - t0) / span);
      return lerpVal(kfVal(k0), kfVal(k1), u);
    }}
  }}
  return kfVal(last);
}}
function sampleTransform(tf, t) {{
  const d = tf || {{}};
  return {{
    position: sampleAnim(d.position, t, [0, 0]),
    scale: sampleAnim(d.scale, t, [1, 1]),
    rotation: sampleAnim(d.rotation, t, 0),
    rotation_x: sampleAnim(d.rotation_x, t, 0),
    rotation_y: sampleAnim(d.rotation_y, t, 0),
    opacity: sampleAnim(d.opacity, t, 1),
    z: sampleAnim(d.z, t, 0),
  }};
}}
function mapBlend(m) {{
  if (m === 'add') return 'lighter';
  if (m === 'screen') return 'screen';
  if (m === 'multiply') return 'multiply';
  if (m === 'overlay') return 'overlay';
  return 'source-over';
}}
function applyTransform25D(ctx, tf, cam, screenSpace) {{
  const W = PROJ.canvas.width, H = PROJ.canvas.height;
  const cx = W * 0.5, cy = H * 0.5;
  if (!screenSpace && cam) {{
    const persp = cam.perspective > 10 ? cam.perspective : 0;
    const zRel = (tf.z || 0) - (cam.z || 0);
    const pScale = persp > 0 ? Math.max(0.12, persp / Math.max(80, persp - zRel)) : 1.0;
    ctx.translate(cx, cy);
    ctx.scale(cam.zoom * pScale, cam.zoom * pScale);
    if (cam.roll) ctx.rotate(-cam.roll * Math.PI / 180);
    ctx.translate(-cx - cam.position[0], -cy - cam.position[1]);
  }}
  ctx.translate(tf.position[0], tf.position[1]);
  if (tf.rotation) ctx.rotate(tf.rotation * Math.PI / 180);
  const rx = Math.cos((tf.rotation_x || 0) * Math.PI / 180);
  const ry = Math.cos((tf.rotation_y || 0) * Math.PI / 180);
  ctx.scale(tf.scale[0] * ry, tf.scale[1] * rx);
}}
function drawVectorShape(ctx, vs, t, overrideColor) {{
  let d = vs.d;
  if ((!d || !d.length) && Array.isArray(vs.path_keyframes) && vs.path_keyframes.length) {{
    let chosen = vs.path_keyframes[0].d;
    for (const pk of vs.path_keyframes) {{ if (t >= pk.time) chosen = pk.d; }}
    d = chosen;
  }}
  if (!d) return;
  const p2d = getPath2D(d);
  if (vs.fill || overrideColor) {{
    if (overrideColor) {{
      ctx.fillStyle = rgba(overrideColor, 1);
    }} else if (vs.fill.kind === 'solid') {{
      ctx.fillStyle = rgba(sampleAnim(vs.fill.color, t, [255,255,255,255]), 1);
    }} else if (vs.fill.kind === 'linear_gradient') {{
      const g = ctx.createLinearGradient(vs.fill.start[0], vs.fill.start[1], vs.fill.end[0], vs.fill.end[1]);
      if (vs.fill.stops && vs.fill.stops.length >= 2) {{
        for (const s of vs.fill.stops) g.addColorStop(s.offset, rgba(sampleAnim(s.color, t, [255,255,255,255]), 1));
      }} else {{
        g.addColorStop(0, rgba(sampleAnim(vs.fill.color_start, t, [255,255,255,255]), 1));
        g.addColorStop(1, rgba(sampleAnim(vs.fill.color_end, t, [0,0,0,255]), 1));
      }}
      ctx.fillStyle = g;
    }} else if (vs.fill.kind === 'radial_gradient') {{
      const g = ctx.createRadialGradient(vs.fill.center[0], vs.fill.center[1], 0, vs.fill.center[0], vs.fill.center[1], Math.max(1, vs.fill.radius));
      if (vs.fill.stops && vs.fill.stops.length >= 2) {{
        for (const s of vs.fill.stops) g.addColorStop(s.offset, rgba(sampleAnim(s.color, t, [255,255,255,255]), 1));
      }} else {{
        g.addColorStop(0, rgba(sampleAnim(vs.fill.color_inner, t, [255,255,255,255]), 1));
        g.addColorStop(1, rgba(sampleAnim(vs.fill.color_outer, t, [0,0,0,255]), 1));
      }}
      ctx.fillStyle = g;
    }}
    const fillRule = ((d.match(/[Mm]/g) || []).length > 1) ? 'evenodd' : 'nonzero';
    ctx.fill(p2d, fillRule);
  }}
  if (vs.stroke) {{
    const w = sampleAnim(vs.stroke.width, t, 1);
    if (w > 0.05) {{
      ctx.strokeStyle = rgba(sampleAnim(vs.stroke.color, t, [255,255,255,255]), 1);
      ctx.lineWidth = w;
      ctx.lineCap = 'round';
      ctx.lineJoin = 'round';
      ctx.stroke(p2d);
    }}
  }}
}}
function wrapLines(ctx, text, maxW) {{
  if (!maxW || maxW <= 0) return text.split('\n');
  const out = [];
  for (const para of text.split('\n')) {{
    let line = '';
    for (const ch of para) {{
      const test = line + ch;
      if (line.length > 0 && ctx.measureText(test).width > maxW) {{
        out.push(line);
        line = ch;
      }} else {{
        line = test;
      }}
    }}
    if (line.length > 0 || para.length === 0) out.push(line);
  }}
  return out;
}}
function applyFilters(ctx, filters, t) {{
  if (!filters || !filters.length) return;
  for (const fl of filters) {{
    if (fl.kind === 'drop_shadow') {{
      ctx.shadowOffsetX = fl.offset[0]; ctx.shadowOffsetY = fl.offset[1];
      ctx.shadowBlur = fl.blur; ctx.shadowColor = rgba(sampleAnim(fl.color, t, [0,0,0,180]), 1);
    }} else if (fl.kind === 'glow') {{
      ctx.shadowOffsetX = 0; ctx.shadowOffsetY = 0;
      ctx.shadowBlur = fl.blur * 1.25; ctx.shadowColor = rgba(sampleAnim(fl.color, t, [255,255,255,180]), Math.min(1, fl.strength || 1));
    }} else if (fl.kind === 'blur' && fl.radius > 0.5) {{
      ctx.filter = `blur(${{fl.radius.toFixed(1)}}px)`;
    }}
  }}
}}
const SVG_NS = 'http://www.w3.org/2000/svg';
const SVG_PATH_CACHE = new Map();
function evalFollowPath(fp, t) {{
  if (!fp || !fp.d) return null;
  let el = SVG_PATH_CACHE.get(fp.d);
  if (!el) {{
    el = document.createElementNS(SVG_NS, 'path');
    el.setAttribute('d', fp.d);
    SVG_PATH_CACHE.set(fp.d, el);
  }}
  const total = el.getTotalLength();
  if (!total || !isFinite(total)) return null;
  const prog = Math.max(0, Math.min(1, sampleAnim(fp.progress, t, 0)));
  const len = prog * total;
  const pt = el.getPointAtLength(len);
  let angle = 0;
  if (fp.orient_to_path) {{
    const p0 = el.getPointAtLength(Math.max(0, len - 1));
    const p1 = el.getPointAtLength(Math.min(total, len + 1));
    angle = Math.atan2(p1.y - p0.y, p1.x - p0.x) * 180 / Math.PI;
  }}
  return {{ x: pt.x, y: pt.y, angle }};
}}
function drawSymbol(ctx, inst, localT, depth) {{
  if (depth > 4) return;
  const sym = SYM_MAP.get(inst.symbol);
  if (!sym) return;
  const dur = Math.max(0.05, sym.duration || 1.0);
  let st = localT * (inst.speed ?? 1.0) + (inst.time_offset || 0);
  if (inst.play_mode === 'single_frame' && inst.frame_time != null) st = inst.frame_time;
  else if (inst.play_mode === 'play_once') st = Math.max(0, Math.min(dur, st));
  else st = ((st % dur) + dur) % dur;

  const ov = inst.color_overrides || {{}};
  const items = [];
  let seq = 0;
  if (Array.isArray(sym.parts)) {{
    for (const part of sym.parts) {{
      items.push({{ kind: 'part', part, z: 0, seq: seq++ }});
    }}
  }}
  if (Array.isArray(sym.layers) && sym.layers.length) {{
    const symById = new Map(sym.layers.map(l => [l.id, l]));
    const symTfCache = new Map();
    for (const l of sym.layers) {{
      if (l.is_mask) continue;
      if (l.visibility && (st < l.visibility.from || st > l.visibility.to)) continue;
      const tf = resolveWorldTransform(l, st, symById, symTfCache);
      if (tf.opacity <= 0.002) continue;
      items.push({{ kind: 'layer', l, tf, z: tf.z || 0, seq: seq++ }});
    }}
  }}
  items.sort((a, b) => (a.z - b.z) || (a.seq - b.seq));
  for (const it of items) {{
    if (it.kind === 'part') {{
      ctx.save();
      if (it.part.offset) ctx.translate(it.part.offset[0], it.part.offset[1]);
      drawVectorShape(ctx, it.part.shape, st, ov[it.part.id]);
      ctx.restore();
    }} else {{
      const l = it.l, tf = it.tf;
      ctx.save();
      ctx.globalAlpha *= Math.max(0, Math.min(1, tf.opacity));
      if (l.blend_mode && l.blend_mode !== 'normal') ctx.globalCompositeOperation = mapBlend(l.blend_mode);
      ctx.translate(tf.position[0], tf.position[1]);
      if (tf.rotation) ctx.rotate(tf.rotation * Math.PI / 180);
      ctx.scale(tf.scale[0], tf.scale[1]);
      applyFilters(ctx, l.filters, st);
      if (l.vector_shape) drawVectorShape(ctx, l.vector_shape, st, ov[l.id]);
      if (l.symbol_instance) drawSymbol(ctx, l.symbol_instance, st, depth + 1);
      ctx.restore();
    }}
  }}
}}
function resolveWorldTransform(layer, localT, byId, cache) {{
  if (cache.has(layer.id)) return cache.get(layer.id);
  const tf = sampleTransform(layer.transform, localT);
  if (layer.follow_path) {{
    const fp = evalFollowPath(layer.follow_path, localT);
    if (fp) {{
      tf.position = [fp.x, fp.y];
      if (layer.follow_path.orient_to_path) tf.rotation += fp.angle;
    }}
  }}
  if (layer.parent && byId.has(layer.parent)) {{
    const p = resolveWorldTransform(byId.get(layer.parent), localT, byId, cache);
    const rad = (p.rotation || 0) * Math.PI / 180;
    const c = Math.cos(rad), s = Math.sin(rad);
    const sx = tf.position[0] * p.scale[0], sy = tf.position[1] * p.scale[1];
    tf.position = [p.position[0] + sx * c - sy * s, p.position[1] + sx * s + sy * c];
    tf.scale = [tf.scale[0] * p.scale[0], tf.scale[1] * p.scale[1]];
    tf.rotation += p.rotation;
    tf.opacity *= p.opacity;
    tf.z += p.z;
  }}
  cache.set(layer.id, tf);
  return tf;
}}
function drawAt(t) {{
  if (!PROJ) return;
  const dur = Math.max(0.05, PROJ.duration || 1);
  curTime = Math.max(0, Math.min(dur, t));
  scrub.value = Math.round((curTime / dur) * 1000);
  lbl.textContent = `${{curTime.toFixed(2)}}s / ${{dur.toFixed(1)}}s`;
  const W = PROJ.canvas.width, H = PROJ.canvas.height;
  let shot = PROJ.shots[PROJ.shots.length - 1];
  for (const s of PROJ.shots) {{
    if (curTime >= s.start && curTime <= s.start + s.duration) {{ shot = s; break; }}
  }}
  if (!shot) return;
  const localT = Math.max(0, Math.min(shot.duration, curTime - shot.start));
  const bg = shot.background || PROJ.canvas.background || [12, 14, 24, 255];
  const camRaw = shot.camera || {{}};
  const cam = {{
    position: sampleAnim(camRaw.position, localT, [0, 0]),
    zoom: sampleAnim(camRaw.zoom, localT, 1),
    roll: sampleAnim(camRaw.roll, localT, 0),
    z: sampleAnim(camRaw.z, localT, 0),
    perspective: camRaw.perspective || 0,
  }};

  let shotFade = 1.0, activeTr = null;
  if (shot.transition_in && shot.transition_in.duration > 0 && localT < shot.transition_in.duration) {{
    const p = Math.max(0, Math.min(1, localT / shot.transition_in.duration));
    if (shot.transition_in.kind === 'fade') shotFade *= p;
    else activeTr = {{ kind: shot.transition_in.kind, progress: p }};
  }}
  if (shot.transition_out && shot.transition_out.duration > 0 && localT > shot.duration - shot.transition_out.duration) {{
    const p = Math.max(0, Math.min(1, (shot.duration - localT) / shot.transition_out.duration));
    if (shot.transition_out.kind === 'fade') shotFade *= p;
    else activeTr = {{ kind: shot.transition_out.kind, progress: p }};
  }}

  ctx.save();
  ctx.globalCompositeOperation = 'source-over';
  ctx.globalAlpha = 1;
  ctx.fillStyle = rgba(bg, 1);
  ctx.fillRect(0, 0, W, H);

  const byId = new Map(shot.layers.map(l => [l.id, l]));
  const tfCache = new Map();
  const visible = [];
  for (let idx = 0; idx < shot.layers.length; idx++) {{
    const l = shot.layers[idx];
    if (l.is_mask) continue;
    if (l.visibility && (localT < l.visibility.from || localT > l.visibility.to)) continue;
    const tf = resolveWorldTransform(l, localT, byId, tfCache);
    if (tf.opacity * shotFade <= 0.002) continue;
    visible.push({{ l, tf, idx }});
  }}
  visible.sort((a, b) => (a.l.screen_space === b.l.screen_space) ? ((a.tf.z - b.tf.z) || (a.idx - b.idx)) : (a.l.screen_space ? 1 : -1));

  for (const {{ l, tf }} of visible) {{
    ctx.save();
    ctx.globalAlpha = Math.max(0, Math.min(1, tf.opacity * shotFade));
    ctx.globalCompositeOperation = mapBlend(l.blend_mode);
    if (l.masked_by && byId.has(l.masked_by)) {{
      const ml = byId.get(l.masked_by);
      if (ml && ml.vector_shape && ml.vector_shape.d) {{
        const mtf = resolveWorldTransform(ml, localT, byId, tfCache);
        applyTransform25D(ctx, mtf, cam, ml.screen_space);
        ctx.clip(getPath2D(ml.vector_shape.d), 'evenodd');
        ctx.setTransform(1, 0, 0, 1, 0, 0);
      }}
    }}
    applyTransform25D(ctx, tf, cam, l.screen_space);
    if (l.clip_mask_d) {{
      ctx.clip(getPath2D(l.clip_mask_d), 'evenodd');
    }}

    applyFilters(ctx, l.filters, localT);

    if (l.vector_shape) {{
      drawVectorShape(ctx, l.vector_shape, localT, null);
    }} else if (l.symbol_instance) {{
      drawSymbol(ctx, l.symbol_instance, localT, 0);
    }} else if (l.mesh && l.mesh.vertices && l.mesh.indices) {{
      const vs = l.mesh.vertices, idxs = l.mesh.indices;
      for (let k = 0; k + 2 < idxs.length; k += 3) {{
        const a = vs[idxs[k]], b = vs[idxs[k + 1]], c = vs[idxs[k + 2]];
        if (!a || !b || !c) continue;
        ctx.fillStyle = `rgba(${{Math.round(((a.color[0]+b.color[0]+c.color[0])/3)*255)}},${{Math.round(((a.color[1]+b.color[1]+c.color[1])/3)*255)}},${{Math.round(((a.color[2]+b.color[2]+c.color[2])/3)*255)}},${{(a.color[3]+b.color[3]+c.color[3])/3}})`;
        ctx.beginPath(); ctx.moveTo(a.position[0], a.position[1]); ctx.lineTo(b.position[0], b.position[1]); ctx.lineTo(c.position[0], c.position[1]); ctx.closePath(); ctx.fill();
      }}
    }} else if (l.text) {{
      const tx = l.text;
      ctx.font = `${{tx.font_size}}px ${{tx.font_family || '"Microsoft YaHei", system-ui, sans-serif'}}`;
      ctx.textAlign = tx.align === 'center' ? 'center' : (tx.align === 'right' ? 'right' : 'left');
      ctx.textBaseline = l.anchor === 'center' ? 'middle' : 'top';
      const lines = wrapLines(ctx, tx.content || '', tx.max_width || 0);
      const lh = tx.font_size * (tx.line_height || 1.3);
      const startY = l.anchor === 'center' ? -((lines.length - 1) * lh) * 0.5 : 0;
      lines.forEach((line, li) => {{
        const y = startY + li * lh;
        if (tx.stroke_color && tx.stroke_width > 0.1) {{
          ctx.strokeStyle = rgba(tx.stroke_color, 1);
          ctx.lineWidth = tx.stroke_width;
          ctx.lineJoin = 'round';
          ctx.strokeText(line, 0, y);
        }}
        ctx.fillStyle = rgba(tx.color, 1);
        ctx.fillText(line, 0, y);
      }});
    }}
    ctx.restore();
  }}

  if (shot.post_process) {{
    const pp = shot.post_process;
    if (pp.vignette > 0.01) {{
      const vg = ctx.createRadialGradient(W*0.5, H*0.5, Math.min(W,H)*0.28, W*0.5, H*0.5, Math.hypot(W,H)*0.56);
      vg.addColorStop(0, 'rgba(0,0,0,0)');
      vg.addColorStop(1, `rgba(0,0,0,${{Math.min(0.85, pp.vignette * 1.15)}})`);
      ctx.fillStyle = vg; ctx.fillRect(0, 0, W, H);
    }}
    if (pp.letterbox > 0.005) {{
      const bh = H * Math.min(0.25, pp.letterbox);
      ctx.fillStyle = '#000'; ctx.fillRect(0, 0, W, bh); ctx.fillRect(0, H - bh, W, bh);
    }}
  }}
  if (activeTr && activeTr.progress < 0.999) {{
    const p = activeTr.progress;
    if (activeTr.kind === 'flash_cut') {{
      ctx.fillStyle = `rgba(255,255,255,${{1 - p}})`; ctx.fillRect(0, 0, W, H);
    }} else if (activeTr.kind === 'iris_circle') {{
      const maxR = Math.hypot(W*0.5, H*0.5) + 4;
      ctx.fillStyle = '#06080e'; ctx.beginPath(); ctx.rect(0, 0, W, H);
      ctx.arc(W*0.5, H*0.5, maxR * p, 0, Math.PI * 2, true); ctx.fill('evenodd');
    }} else if (activeTr.kind === 'wipe_left') {{
      ctx.fillStyle = '#06080e'; ctx.fillRect(W * p, 0, W * (1 - p), H);
    }} else if (activeTr.kind === 'wipe_right') {{
      ctx.fillStyle = '#06080e'; ctx.fillRect(0, 0, W * (1 - p), H);
    }}
  }}
  ctx.restore();
}}

function tick(ts) {{
  if (playing && PROJ) {{
    if (lastTs) curTime = (curTime + (ts - lastTs) / 1000) % Math.max(0.1, PROJ.duration);
    lastTs = ts;
    drawAt(curTime);
  }} else {{
    lastTs = 0;
  }}
  requestAnimationFrame(tick);
}}

playBtn.onclick = () => {{ playing = !playing; playBtn.textContent = playing ? '暂停' : '播放'; }};
scrub.oninput = (e) => {{
  if (!PROJ) return;
  playing = false; playBtn.textContent = '播放';
  drawAt((parseInt(e.target.value, 10) / 1000) * PROJ.duration);
}};
window.addEventListener('keydown', (e) => {{ if (e.code === 'Space') {{ e.preventDefault(); playBtn.click(); }} }});

(async function boot() {{
  try {{
    const bin = Uint8Array.from(atob(DATA_GZ_B64), c => c.charCodeAt(0));
    const ds = new DecompressionStream('gzip');
    const text = await new Response(new Blob([bin]).stream().pipeThrough(ds)).text();
    const payload = JSON.parse(text);
    PROJ = payload.project;
    SYM_MAP = new Map((PROJ.symbols || []).map(s => [s.id, s]));
    drawAt(Math.min(1.2, PROJ.duration * 0.5));
    requestAnimationFrame(tick);
  }} catch (err) {{
    ctx.fillStyle = '#090b10'; ctx.fillRect(0, 0, canvas.width, canvas.height);
    ctx.fillStyle = '#f87171'; ctx.font = '20px sans-serif';
    ctx.fillText('SWF Runtime Error: ' + (err && err.message ? err.message : String(err)), 32, 60);
    console.error(err);
  }}
}})();
</script>
</body>
</html>"#,
        title = project.project,
        w = project.canvas.width,
        h = project.canvas.height,
        dur = project.duration,
        b64_data = b64_data,
    );

    fs::write(output_path, html)?;
    Ok(total_frames)
}

/// Exports an HLS-style chunked streaming pure-vector HTML5 bundle (`index.html` + `stream_manifest.json` + `frames/chunk_NNN.json`).
/// Supports instant startup, sliding-window prefetching, automatic old-chunk eviction, and arbitrary timeline seeking for long-form stories!
pub fn export_streaming_web_bundle(
    project: &Project,
    out_dir: &Path,
    fps: f32,
    chunk_secs: f32,
) -> Result<usize, ExportError> {
    if !fps.is_finite() || fps <= 0.0 {
        return Err(ExportError::InvalidFps(fps));
    }
    let frames_dir = out_dir.join("frames");
    fs::create_dir_all(&frames_dir)?;

    // Also pack the reusable Rust DSL stream manifest (`manifest.vf.json` + `chunks/` + `symbols/`)
    let _ = vectorfilm_core::stream::pack_project_to_stream(project, out_dir, chunk_secs);

    let total_frames = ((project.duration * fps).round() as usize).max(1);
    let frames_per_chunk = ((chunk_secs.max(2.0) * fps).round() as usize).max(12);
    let mut chunk_entries = Vec::new();
    let mut c_idx = 0usize;
    let mut f_start = 0usize;

    while f_start < total_frames {
        let f_end = (f_start + frames_per_chunk).min(total_frames);
        let mut chunk_frames = Vec::with_capacity(f_end - f_start);
        for idx in f_start..f_end {
            let t = (idx as f32 / fps).min(project.duration);
            chunk_frames.push(project.evaluate_at(t));
        }
        let rel = format!("frames/chunk_{:03}.json", c_idx);
        let json = serde_json::to_string(&chunk_frames).map_err(std::io::Error::other)?;
        fs::write(out_dir.join(&rel), json)?;
        chunk_entries.push(serde_json::json!({
            "index": c_idx,
            "frame_start": f_start,
            "frame_count": f_end - f_start,
            "start": f_start as f32 / fps,
            "end": f_end as f32 / fps,
            "source": rel
        }));
        c_idx += 1;
        f_start = f_end;
    }

    let web_manifest = serde_json::json!({
        "schema": "vectorfilm.web-stream/v0",
        "project": project.project,
        "canvas": project.canvas,
        "duration": project.duration,
        "fps": fps,
        "total_frames": total_frames,
        "chunks": chunk_entries
    });
    fs::write(
        out_dir.join("stream_manifest.json"),
        serde_json::to_string_pretty(&web_manifest).map_err(std::io::Error::other)?,
    )?;

    let html = format!(
        r#"<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8"/>
<title>{title} — VectorFilm Streaming Player</title>
<style>
  * {{ box-sizing:border-box; }}
  body {{ margin:0; background:#090b10; color:#f1f5f9; font-family:"Microsoft YaHei",system-ui,sans-serif; display:flex; flex-direction:column; align-items:center; justify-content:center; height:100vh; gap:14px; }}
  canvas {{ max-width:94vw; max-height:80vh; border-radius:10px; border:1px solid rgba(255,255,255,0.12); background:#000; box-shadow:0 20px 60px rgba(0,0,0,0.65); }}
  .bar {{ display:flex; align-items:center; gap:12px; background:#12151d; padding:8px 16px; border-radius:10px; border:1px solid rgba(255,255,255,0.08); }}
  button {{ background:#3b82f6; color:#fff; border:none; padding:6px 16px; border-radius:6px; cursor:pointer; font-weight:600; }}
  .meta {{ font-size:12px; color:#94a3b8; }}
</style>
</head>
<body>
<canvas id="stage" width="{w}" height="{h}"></canvas>
<div class="bar">
  <button id="play">播放</button>
  <input id="scrub" type="range" min="0" max="{max_idx}" value="0" style="width:360px;"/>
  <span id="lbl" style="font-variant-numeric:tabular-nums;min-width:54px;">0.00s</span>
  <span class="meta" id="bufStat">Streaming · Loading...</span>
</div>
<script>
const canvas = document.getElementById('stage'), ctx = canvas.getContext('2d');
const scrub = document.getElementById('scrub'), lbl = document.getElementById('lbl'), playBtn = document.getElementById('play'), bufStat = document.getElementById('bufStat');
let MANIFEST = null, curTime = 0, playing = false, lastTs = 0;
const chunkCache = new Map(), inFlight = new Map();

function rgba(c, m=1) {{ return `rgba(${{c[0]}},${{c[1]}},${{c[2]}},${{(c[3]/255)*m}})`; }}
function traceBezier(ctx, bp) {{
  ctx.moveTo(bp.start[0], bp.start[1]);
  for (const s of bp.segments) ctx.bezierCurveTo(s.ctrl1[0], s.ctrl1[1], s.ctrl2[0], s.ctrl2[1], s.to[0], s.to[1]);
  if (bp.closed) ctx.closePath();
  if (bp.subpaths) for (const sub of bp.subpaths) traceBezier(ctx, sub);
}}
function mapBlend(m) {{ return m==='add'?'lighter':m==='screen'?'screen':m==='multiply'?'multiply':m==='overlay'?'overlay':'source-over'; }}
function applyTransform25D(ctx, tf, cam, ss) {{
  const W = MANIFEST.canvas.width, H = MANIFEST.canvas.height, cx = W*0.5, cy = H*0.5;
  if (!ss && cam) {{
    const p = cam.perspective > 10 ? cam.perspective : 0, zr = (tf.z||0) - (cam.z||0);
    const ps = p > 0 ? Math.max(0.12, p / Math.max(80, p - zr)) : 1.0;
    ctx.translate(cx, cy); ctx.scale(cam.zoom * ps, cam.zoom * ps);
    if (cam.roll) ctx.rotate(-cam.roll * Math.PI / 180);
    ctx.translate(-cx - cam.position[0], -cy - cam.position[1]);
  }}
  ctx.translate(tf.position[0], tf.position[1]);
  if (tf.rotation) ctx.rotate(tf.rotation * Math.PI / 180);
  ctx.scale(tf.scale[0] * Math.cos((tf.rotation_y||0)*Math.PI/180), tf.scale[1] * Math.cos((tf.rotation_x||0)*Math.PI/180));
}}

async function loadChunk(idx) {{
  if (!MANIFEST || idx < 0 || idx >= MANIFEST.chunks.length) return null;
  if (chunkCache.has(idx)) return chunkCache.get(idx);
  if (inFlight.has(idx)) return inFlight.get(idx);
  const p = fetch(MANIFEST.chunks[idx].source).then(r => r.json()).then(frames => {{
    chunkCache.set(idx, frames); inFlight.delete(idx); return frames;
  }});
  inFlight.set(idx, p);
  return p;
}}

function findChunkIndex(frameIdx) {{
  let lo = 0, hi = MANIFEST.chunks.length - 1;
  while (lo <= hi) {{
    const mid = (lo + hi) >> 1, c = MANIFEST.chunks[mid];
    if (frameIdx < c.frame_start) hi = mid - 1;
    else if (frameIdx >= c.frame_start + c.frame_count) lo = mid + 1;
    else return mid;
  }}
  return 0;
}}

function maintainSlidingWindow(activeChunk) {{
  loadChunk(activeChunk);
  loadChunk(activeChunk + 1);
  loadChunk(activeChunk + 2);
  for (const k of Array.from(chunkCache.keys())) {{
    if (k < activeChunk - 1 || k > activeChunk + 2) chunkCache.delete(k);
  }}
  bufStat.textContent = `Chunk ${{activeChunk + 1}}/${{MANIFEST.chunks.length}} · Cached: ${{chunkCache.size}}`;
}}

function renderEvaluatedFrame(f) {{
  const W = MANIFEST.canvas.width, H = MANIFEST.canvas.height;
  ctx.save(); ctx.globalCompositeOperation = 'source-over'; ctx.globalAlpha = 1;
  ctx.fillStyle = rgba(f.background || [12,14,24,255], 1); ctx.fillRect(0, 0, W, H);
  for (const l of f.layers) {{
    const tf = l.transform, alpha = Math.max(0, Math.min(1, tf.opacity * f.shot_fade));
    if (alpha <= 0.001) continue;
    ctx.save(); ctx.globalAlpha = alpha; ctx.globalCompositeOperation = mapBlend(l.blend_mode);
    applyTransform25D(ctx, tf, f.camera, l.screen_space);
    if (l.vector_shape) {{
      const vs = l.vector_shape; ctx.beginPath(); traceBezier(ctx, vs.path);
      if (vs.fill) {{
        if (vs.fill.kind === 'solid') ctx.fillStyle = rgba(vs.fill.color, 1);
        else if (vs.fill.kind === 'linear_gradient') {{
          const g = ctx.createLinearGradient(vs.fill.start[0], vs.fill.start[1], vs.fill.end[0], vs.fill.end[1]);
          for (const s of (vs.fill.stops || [])) g.addColorStop(s.offset, rgba(s.color, 1));
          ctx.fillStyle = g;
        }}
        ctx.fill(vs.path.fill_rule === 'even_odd' ? 'evenodd' : 'nonzero');
      }}
      if (vs.stroke) {{ ctx.strokeStyle = rgba(vs.stroke.color, 1); ctx.lineWidth = vs.stroke.width; ctx.stroke(); }}
    }} else if (l.mesh && l.mesh.vertices && l.mesh.indices) {{
      const vs = l.mesh.vertices, idxs = l.mesh.indices;
      for (let k = 0; k + 2 < idxs.length; k += 3) {{
        const a = vs[idxs[k]], b = vs[idxs[k+1]], c = vs[idxs[k+2]]; if (!a||!b||!c) continue;
        const al = (a.color[3]+b.color[3]+c.color[3])/3; if (al <= 0.004) continue;
        ctx.fillStyle = `rgba(${{Math.round((a.color[0]+b.color[0]+c.color[0])*85)}},${{Math.round((a.color[1]+b.color[1]+c.color[1])*85)}},${{Math.round((a.color[2]+b.color[2]+c.color[2])*85)}},${{al}})`;
        ctx.beginPath(); ctx.moveTo(a.position[0], a.position[1]); ctx.lineTo(b.position[0], b.position[1]); ctx.lineTo(c.position[0], c.position[1]); ctx.closePath(); ctx.fill();
      }}
    }} else if (l.text) {{
      const tx = l.text; ctx.font = `${{tx.font_size}}px "Microsoft YaHei",sans-serif`; ctx.textAlign = tx.align || 'left'; ctx.fillStyle = rgba(tx.color, 1); ctx.fillText(tx.content, 0, 0);
    }}
    ctx.restore();
  }}
  ctx.restore();
}}

async function drawAtFrame(frameIdx) {{
  if (!MANIFEST) return;
  const idx = Math.max(0, Math.min(MANIFEST.total_frames - 1, frameIdx));
  const ci = findChunkIndex(idx);
  maintainSlidingWindow(ci);
  const frames = chunkCache.get(ci) || await loadChunk(ci);
  if (!frames) return;
  const local = idx - MANIFEST.chunks[ci].frame_start;
  const f = frames[Math.max(0, Math.min(frames.length - 1, local))];
  scrub.value = idx; lbl.textContent = f.time.toFixed(2) + 's';
  renderEvaluatedFrame(f);
}}

function tick(ts) {{
  if (playing && MANIFEST) {{
    if (lastTs) curTime = (curTime + (ts - lastTs) / 1000) % Math.max(0.1, MANIFEST.duration);
    lastTs = ts; drawAtFrame(Math.floor(curTime * MANIFEST.fps));
  }} else lastTs = 0;
  requestAnimationFrame(tick);
}}

playBtn.onclick = () => {{ playing = !playing; playBtn.textContent = playing ? '暂停' : '播放'; }};
scrub.oninput = (e) => {{ playing = false; playBtn.textContent = '播放'; const i = parseInt(e.target.value, 10); curTime = i / MANIFEST.fps; drawAtFrame(i); }};
fetch('stream_manifest.json').then(r => r.json()).then(m => {{ MANIFEST = m; drawAtFrame(0); requestAnimationFrame(tick); }});
</script>
</body>
</html>"#,
        title = project.project,
        w = project.canvas.width,
        h = project.canvas.height,
        max_idx = total_frames.saturating_sub(1),
    );

    fs::write(out_dir.join("index.html"), html)?;
    Ok(chunk_entries.len())
}



fn discover_ffmpeg_binary() -> PathBuf {
    let candidates = [
        PathBuf::from("bin/ffmpeg.exe"),
        PathBuf::from("bin/ffmpeg"),
        PathBuf::from(r"C:\ffmpeg\bin\ffmpeg.exe"),
    ];
    for c in candidates {
        if c.exists() {
            return c;
        }
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let winget = PathBuf::from(local).join(r"Microsoft\WinGet\Links\ffmpeg.exe");
        if winget.exists() {
            return winget;
        }
    }
    PathBuf::from("ffmpeg")
}

#[cfg(test)]
mod tests {
    use super::*;
    use vectorfilm_core::{Animated, Asset, Camera, Canvas, Keyframe, Keyframes, Layer, Shot, Transform, Visibility};

    #[test]
    fn exports_valid_lottie_json() {
        let project = Project {
            schema: "vectorfilm.scene/v0".to_string(),
            project: "lottie-test".to_string(),
            duration: 2.0,
            canvas: Canvas {
                width: 640,
                height: 360,
                background: [255, 255, 255, 255],
            },
            assets: vec![Asset {
                id: "fox".to_string(),
                kind: "character".to_string(),
                source: "assets/fox.svg".to_string(),
            }],
            audio: Vec::new(),
            symbols: Vec::new(),
            shots: vec![Shot {
                id: "s1".to_string(),
                start: 0.0,
                duration: 2.0,
                background: None,
                transition_in: None,
                transition_out: None,
                camera: Camera {
                    position: Animated::Static([0.0, 0.0]),
                    zoom: Animated::Static(1.0),
                    ..Default::default()
                },
                skeletons: Vec::new(),
                physics_world: None,
                post_process: None,
                camera_shake: None,
                layers: vec![Layer {
                    id: "l1".to_string(),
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
                    vector_shape: Some(vectorfilm_core::vector::VectorShape {
                        d: Some("M 0,0 C 20,-30 60,30 80,0 Z".to_string()),
                        path_keyframes: Vec::new(),
                        loop_mode: Default::default(),
                        fill: Some(vectorfilm_core::vector::VectorFill::Solid {
                            color: Animated::Static([255, 120, 80, 255]),
                        }),
                        stroke: Some(vectorfilm_core::vector::VectorStroke {
                            color: Animated::Static([40, 20, 20, 255]),
                            width: Animated::Static(3.0),
                            trim_start: Animated::Static(0.0),
                            trim_end: Animated::Static(0.8),
                            trim_offset: Animated::Static(0.0),
                            taper_start: 0.0,
                            taper_end: 0.0,
                        }),
                        deforms: Vec::new(),
                    }),
                    symbol_instance: None,
                    follow_path: None,
                    clip_mask_d: None,
                    is_mask: false,
                    masked_by: None,
                    filters: Vec::new(),
                    screen_space: false,
                    asset: "fox".to_string(),
                    text: None,
                    particles: None,
                    clip_rect: None,
                    anchor: Default::default(),
                    behaviors: Vec::new(),
                    transform: Transform {
                        position: Animated::Keyframes(Keyframes {
                            keyframes: vec![
                                Keyframe::new(0.0, [0.0, 0.0]),
                                Keyframe::new(2.0, [100.0, 0.0]),
                            ],
                        }),
                        scale: Animated::Static([1.0, 1.0]),
                        rotation: Animated::Static(0.0),
                        opacity: Animated::Static(1.0),
                        z: Animated::Static(0.0),
                        rotation_x: Animated::Static(0.0),
                        rotation_y: Animated::Static(0.0),
                    },
                    visibility: Visibility { from: 0.0, to: 2.0 },
                    blend_mode: Default::default(),
                    lip_sync: None,
                }],
            }],
        };

        let temp = std::env::temp_dir().join("vectorfilm_lottie_test.json");
        let frames = export_lottie(&project, 12.0, &temp).expect("export lottie");
        assert_eq!(frames, 24);
        let text = fs::read_to_string(&temp).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(parsed["v"], "5.7.4");
        assert_eq!(parsed["layers"].as_array().unwrap().len(), 1);
        let shapes = parsed["layers"][0]["shapes"].as_array().unwrap();
        assert!(!shapes.is_empty());
        let items = shapes[0]["it"].as_array().unwrap();
        assert!(items.iter().any(|it| it["ty"] == "sh"));
        assert!(items.iter().any(|it| it["ty"] == "fl"));
        assert!(items.iter().any(|it| it["ty"] == "st"));
        assert!(items.iter().any(|it| it["ty"] == "tm"));
        let _ = fs::remove_file(temp);
    }

    #[test]
    fn exports_lottie_precomp_for_symbol_and_web_bundle_with_roll() {
        let mut project = Project {
            schema: "vectorfilm.scene/v0".to_string(),
            project: "precomp-test".to_string(),
            duration: 1.0,
            canvas: Canvas {
                width: 640,
                height: 360,
                background: [10, 12, 24, 255],
            },
            assets: Vec::new(),
            audio: Vec::new(),
            symbols: vec![vectorfilm_core::vector::VectorSymbol {
                id: "hero_clip".to_string(),
                duration: 1.0,
                parts: vec![vectorfilm_core::vector::SymbolPart {
                    id: "body".to_string(),
                    offset: [0.0, 0.0],
                    shape: vectorfilm_core::vector::VectorShape {
                        d: Some("M -20 -40 L 20 -40 L 20 0 L -20 0 Z".to_string()),
                        path_keyframes: Vec::new(),
                        loop_mode: Default::default(),
                        fill: Some(vectorfilm_core::vector::VectorFill::Solid {
                            color: Animated::Static([99, 102, 241, 255]),
                        }),
                        stroke: None,
                        deforms: Vec::new(),
                    },
                }],
                layers: Vec::new(),
            }],
            shots: vec![Shot {
                id: "s1".to_string(),
                start: 0.0,
                duration: 1.0,
                background: None,
                transition_in: None,
                transition_out: None,
                camera: Camera {
                    roll: Animated::Static(6.5),
                    ..Default::default()
                },
                skeletons: Vec::new(),
                physics_world: None,
                post_process: None,
                camera_shake: None,
                layers: vec![Layer {
                    id: "hero_inst".to_string(),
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
                    symbol_instance: Some(vectorfilm_core::vector::SymbolInstance {
                        symbol: "hero_clip".to_string(),
                        color_overrides: Default::default(),
                        time_offset: 0.0,
                        speed: 1.0,
                        play_mode: Default::default(),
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
                    anchor: Default::default(),
                    behaviors: Vec::new(),
                    transform: Transform::default(),
                    visibility: Visibility { from: 0.0, to: 1.0 },
                    blend_mode: Default::default(),
                    lip_sync: None,
                }],
            }],
        };

        let lottie_out = std::env::temp_dir().join("vectorfilm_precomp_lottie.json");
        export_lottie(&project, 12.0, &lottie_out).expect("export precomp lottie");
        let parsed: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&lottie_out).unwrap()).unwrap();
        assert_eq!(parsed["assets"].as_array().unwrap().len(), 1);
        assert_eq!(parsed["assets"][0]["id"], "comp_hero_clip");
        assert_eq!(parsed["layers"][0]["ty"], 0);
        assert_eq!(parsed["layers"][0]["refId"], "comp_hero_clip");

        let html_out = std::env::temp_dir().join("vectorfilm_roll_web.html");
        project.shots[0].camera.roll = Animated::Static(6.5);
        export_web_bundle(&project, Path::new("."), 12.0, &html_out).expect("export web bundle");
        let html = fs::read_to_string(&html_out).unwrap();
        assert!(html.contains("cam.roll"));
        assert!(html.contains("l.mesh"));

        let _ = fs::remove_file(lottie_out);
        let _ = fs::remove_file(html_out);
    }
}
