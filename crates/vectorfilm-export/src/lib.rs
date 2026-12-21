pub mod vf_container;
pub use vf_container::{
    decode_vf_bytes, encode_live_png, encode_live_webp, export_vf, export_vf_bytes,
    export_vf_bytes_with_cover, export_vf_bytes_with_media, export_vf_with_media,
    extract_vf_cover, extract_vf_from_live_image, inline_media_into_json, VfExportStats,
};

/// Renders a compact cover thumbnail (scaled to `max_dim` on longest edge) as lossy WebP
/// (via FFmpeg `libwebp` q=76, typically 4–10 KB), falling back to scaled PNG if FFmpeg is unavailable.
pub fn render_compact_cover<R: VectorRenderer + ?Sized>(
    project: &Project,
    renderer: &mut R,
    cover_time: f32,
    max_dim: u32,
) -> Result<(String, Vec<u8>), ExportError> {
    let t = cover_time.clamp(0.0, project.duration.max(0.0));
    let scene = project.evaluate_at(t);
    let (ow, oh) = (project.canvas.width.max(2), project.canvas.height.max(2));
    let longest = ow.max(oh);
    let (tw, th) = if longest > max_dim && max_dim >= 64 {
        let scale = max_dim as f32 / longest as f32;
        (((ow as f32 * scale).round() as u32).max(2) & !1, ((oh as f32 * scale).round() as u32).max(2) & !1)
    } else {
        (ow, oh)
    };
    let pixmap = renderer.render_scene(&scene, Some((tw, th)))?;

    // Fast path: encode lossy WebP via ffmpeg libwebp (~8-15x smaller than PNG!)
    let bin = discover_ffmpeg_binary();
    if let Ok(mut child) = Command::new(&bin)
        .args([
            "-v", "error",
            "-f", "rawvideo",
            "-pix_fmt", "rgba",
            "-s", &format!("{tw}x{th}"),
            "-i", "-",
            "-frames:v", "1",
            "-c:v", "libwebp",
            "-quality", "76",
            "-compression_level", "6",
            "-f", "webp",
            "pipe:1",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(pixmap.data());
        }
        if let Ok(output) = child.wait_with_output() {
            if output.status.success()
                && output.stdout.len() >= 12
                && &output.stdout[0..4] == b"RIFF"
                && &output.stdout[8..12] == b"WEBP"
            {
                return Ok(("image/webp".to_string(), output.stdout));
            }
        }
    }

    let png = pixmap
        .encode_png()
        .map_err(|e| ExportError::Io(std::io::Error::new(std::io::ErrorKind::Other, e.to_string())))?;
    Ok(("image/png".to_string(), png))
}

/// Renders a compact WebP cover frame at `cover_time` and writes a `VF02` `.vf`
/// file with the cover embedded right after the 20-byte header for O(1) thumbnail extraction.
pub fn export_vf_with_rendered_cover<R: VectorRenderer + ?Sized>(
    project: &Project,
    raw_project: &serde_json::Value,
    renderer: &mut R,
    asset_base_dir: &Path,
    fps: f32,
    cover_time: f32,
    output_path: &Path,
) -> Result<VfExportStats, ExportError> {
    let (cover_mime, cover_bytes) = render_compact_cover(project, renderer, cover_time, 640)?;
    let (bytes, stats) = export_vf_bytes_with_cover(
        raw_project,
        asset_base_dir,
        &std::collections::HashMap::new(),
        fps,
        Some((&cover_mime, &cover_bytes)),
    )?;
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(output_path, &bytes)?;
    Ok(stats)
}

/// Renders a compact WebP cover frame at `cover_time` and writes a `.vf.webp` Live Vector Image
/// (~6–15 KB total): displays as a normal WebP image everywhere, and plays as 60fps interactive
/// vector animation in VectorFilm / VectorReel.
pub fn export_live_webp_project<R: VectorRenderer + ?Sized>(
    project: &Project,
    raw_project: &serde_json::Value,
    renderer: &mut R,
    asset_base_dir: &Path,
    fps: f32,
    cover_time: f32,
    output_path: &Path,
) -> Result<VfExportStats, ExportError> {
    let (cover_mime, cover_bytes) = render_compact_cover(project, renderer, cover_time, 720)?;
    let (vf_bytes, mut stats) = export_vf_bytes_with_media(
        raw_project,
        asset_base_dir,
        &std::collections::HashMap::new(),
        fps,
    )?;
    let live_bytes = if cover_mime == "image/webp" {
        encode_live_webp(&cover_bytes, &vf_bytes)?
    } else {
        encode_live_png(&cover_bytes, &vf_bytes)?
    };
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(output_path, &live_bytes)?;
    stats.total_bytes = live_bytes.len();
    Ok(stats)
}

/// Renders a cover frame at `cover_time` and writes a `.vf.png` Live Vector Image polyglot.
pub fn export_live_png_project<R: VectorRenderer + ?Sized>(
    project: &Project,
    raw_project: &serde_json::Value,
    renderer: &mut R,
    asset_base_dir: &Path,
    fps: f32,
    cover_time: f32,
    output_path: &Path,
) -> Result<VfExportStats, ExportError> {
    let t = cover_time.clamp(0.0, project.duration.max(0.0));
    let scene = project.evaluate_at(t);
    let pixmap = renderer.render_scene(&scene, None)?;
    let cover_png = pixmap
        .encode_png()
        .map_err(|e| ExportError::Io(std::io::Error::new(std::io::ErrorKind::Other, e.to_string())))?;
    let (vf_bytes, mut stats) = export_vf_bytes_with_media(
        raw_project,
        asset_base_dir,
        &std::collections::HashMap::new(),
        fps,
    )?;
    let live_png = encode_live_png(&cover_png, &vf_bytes)?;
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(output_path, &live_png)?;
    stats.total_bytes = live_png.len();
    Ok(stats)
}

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


pub fn build_ffmpeg_audio_filter_complex(
    tracks: &[&vectorfilm_core::AudioTrack],
    project_duration: f32,
) -> String {
    let mut filters = Vec::new();
    let mut bgm_labels = Vec::new();
    let mut voice_labels = Vec::new();
    let mut other_labels = Vec::new();

    for (i, tr) in tracks.iter().enumerate() {
        let input_idx = i + 1;
        let label = format!("a{i}");
        let mut chain = vec![
            "aresample=48000".to_string(),
            "aformat=sample_fmts=fltp:channel_layouts=stereo".to_string(),
        ];
        if let Some(loops) = tr.loop_count {
            if loops > 1 {
                chain.push(format!("aloop=loop={}:size=2000000000", loops - 1));
            }
        }
        let clip_dur = tr
            .duration
            .filter(|&d| d > 0.02)
            .or_else(|| tr.stop_at.map(|e| (e - tr.start).max(0.05)));
        if let Some(d) = clip_dur {
            chain.push(format!("atrim=0:{d:.3}"));
            chain.push("asetpts=PTS-STARTPTS".to_string());
        } else if tr.kind == "bgm" && project_duration > tr.start + 0.05 {
            let max_d = (project_duration - tr.start).max(0.05);
            chain.push(format!("atrim=0:{max_d:.3}"));
            chain.push("asetpts=PTS-STARTPTS".to_string());
        }
        if let Some(fi) = tr.fade_in.filter(|&d| d > 0.005) {
            chain.push(format!("afade=t=in:st=0:d={fi:.3}"));
        }
        let eff_dur = clip_dur.unwrap_or_else(|| (project_duration - tr.start).max(0.0));
        let default_fo = if tr.kind == "bgm" && eff_dur > 1.2 { Some(0.45) } else { None };
        if let Some(fo) = tr.fade_out.or(default_fo).filter(|&d| d > 0.01 && eff_dur > d) {
            let st = (eff_dur - fo).max(0.0);
            chain.push(format!("afade=t=out:st={st:.3}:d={fo:.3}"));
        }
        chain.push(format!("volume={:.4}", tr.volume.max(0.0)));
        let delay_ms = (tr.start.max(0.0) * 1000.0).round() as u64;
        if delay_ms > 0 {
            chain.push(format!("adelay={delay_ms}|{delay_ms}"));
        }
        filters.push(format!("[{input_idx}:a]{}[{label}]", chain.join(",")));
        match tr.kind.as_str() {
            "bgm" => bgm_labels.push(format!("[{label}]")),
            "voice" => voice_labels.push(format!("[{label}]")),
            _ => other_labels.push(format!("[{label}]")),
        }
    }

    if tracks.len() == 1 {
        let only = bgm_labels
            .pop()
            .or_else(|| voice_labels.pop())
            .or_else(|| other_labels.pop())
            .unwrap();
        filters.push(format!("{only}alimiter=limit=0.96[aout]"));
        return filters.join(";");
    }

    // Broadcast Auto-Ducking: when both BGM and Voice tracks exist, sidechain-duck BGM under speech!
    if !bgm_labels.is_empty() && !voice_labels.is_empty() {
        let bgm_bus = if bgm_labels.len() == 1 {
            bgm_labels[0].clone()
        } else {
            filters.push(format!(
                "{}amix=inputs={}:duration=longest:dropout_transition=0:normalize=0[bgm_bus]",
                bgm_labels.join(""),
                bgm_labels.len()
            ));
            "[bgm_bus]".to_string()
        };
        let voice_bus = if voice_labels.len() == 1 {
            voice_labels[0].clone()
        } else {
            filters.push(format!(
                "{}amix=inputs={}:duration=longest:dropout_transition=0:normalize=0[voice_bus]",
                voice_labels.join(""),
                voice_labels.len()
            ));
            "[voice_bus]".to_string()
        };
        filters.push(format!("{voice_bus}asplit=2[voice_sc][voice_mix]"));
        filters.push(format!(
            "{bgm_bus}[voice_sc]sidechaincompress=threshold=0.025:ratio=5:attack=35:release=320[bgm_ducked]"
        ));
        let mut final_inputs = vec!["[bgm_ducked]".to_string(), "[voice_mix]".to_string()];
        final_inputs.extend(other_labels);
        filters.push(format!(
            "{}amix=inputs={}:duration=longest:dropout_transition=0:normalize=0,alimiter=limit=0.96[aout]",
            final_inputs.join(""),
            final_inputs.len()
        ));
    } else {
        let mut all = Vec::new();
        all.extend(bgm_labels);
        all.extend(voice_labels);
        all.extend(other_labels);
        filters.push(format!(
            "{}amix=inputs={}:duration=longest:dropout_transition=0:normalize=0,alimiter=limit=0.96[aout]",
            all.join(""),
            all.len()
        ));
    }
    filters.join(";")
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
    let mut audio_tracks: Vec<&vectorfilm_core::AudioTrack> = Vec::new();
    let master_track = project
        .audio
        .iter()
        .find(|t| t.kind == "master" && base_dir.join(&t.source).exists());
    if let Some(track) = master_track {
        cmd.arg("-i").arg(base_dir.join(&track.source));
        audio_tracks.push(track);
    } else {
        for track in &project.audio {
            let p = base_dir.join(&track.source);
            if p.exists() {
                cmd.arg("-i").arg(&p);
                audio_tracks.push(track);
            }
        }
    }

    if !audio_tracks.is_empty() {
        let fc = build_ffmpeg_audio_filter_complex(&audio_tracks, project.duration);
        cmd.args(["-filter_complex", &fc]);
        cmd.args(["-map", "0:v", "-map", "[aout]", "-shortest"]);
    }

    let is_webm = output_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("webm"))
        .unwrap_or(false);

    let gop = ((fps * 8.0).round() as u32).clamp(24, 300).to_string();
    // Default to CFR so static tails and audio sync never collapse duration;
    // opt-in VFR duplicate-frame decimation via VECTORFILM_MP4_VFR=1.
    let enable_vfr = std::env::var("VECTORFILM_MP4_VFR")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let audio_bitrate =
        std::env::var("VECTORFILM_MP4_AUDIO_BITRATE").unwrap_or_else(|_| "64k".to_string());

    if is_webm {
        let crf = std::env::var("VECTORFILM_WEBM_CRF").unwrap_or_else(|_| "33".to_string());
        let vf = if enable_vfr {
            "scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int,format=yuva420p,setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=tv,mpdecimate=hi=64*10:lo=64*4:frac=0.33"
        } else {
            "scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int,format=yuva420p,setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=tv"
        };
        cmd.args(["-vf", vf]);
        if enable_vfr {
            cmd.args(["-fps_mode", "vfr"]);
        }
        cmd.args([
            "-c:v", "libvpx-vp9",
            "-crf", &crf,
            "-b:v", "0",
            "-g", &gop,
            "-row-mt", "1",
            "-pix_fmt", "yuva420p",
            "-colorspace", "bt709",
            "-color_primaries", "bt709",
            "-color_trc", "bt709",
            "-color_range", "tv",
        ]);
        if !audio_tracks.is_empty() {
            cmd.args(["-c:a", "libopus", "-b:a", "64k"]);
        }
    } else {
        let codec = std::env::var("VECTORFILM_MP4_CODEC")
            .unwrap_or_default()
            .to_ascii_lowercase();
        let vf = if enable_vfr {
            "scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int,format=yuv420p,setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=tv,mpdecimate=hi=64*10:lo=64*4:frac=0.33"
        } else {
            "scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int,format=yuv420p,setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=tv"
        };
        cmd.args(["-vf", vf]);
        if enable_vfr {
            cmd.args(["-fps_mode", "vfr"]);
        }
        if codec == "av1" || codec == "svtav1" {
            let crf = std::env::var("VECTORFILM_MP4_CRF").unwrap_or_else(|_| "35".to_string());
            cmd.args([
                "-c:v", "libsvtav1",
                "-preset", "6",
                "-crf", &crf,
                "-g", &gop,
                "-svtav1-params", "tune=0:enable-overlays=1",
                "-pix_fmt", "yuv420p",
                "-colorspace", "bt709",
                "-color_primaries", "bt709",
                "-color_trc", "bt709",
                "-color_range", "tv",
                "-movflags", "+faststart",
            ]);
        } else if codec == "hevc" || codec == "h265" {
            let crf = std::env::var("VECTORFILM_MP4_CRF").unwrap_or_else(|_| "28".to_string());
            cmd.args([
                "-c:v", "libx265",
                "-preset", "slow",
                "-crf", &crf,
                "-g", &gop,
                "-tag:v", "hvc1",
                "-x265-params", "aq-mode=3:bframes=8:cbqpoffs=-2:crqpoffs=-2",
                "-pix_fmt", "yuv420p",
                "-colorspace", "bt709",
                "-color_primaries", "bt709",
                "-color_trc", "bt709",
                "-color_range", "tv",
                "-movflags", "+faststart",
            ]);
        } else {
            let crf = std::env::var("VECTORFILM_MP4_CRF").unwrap_or_else(|_| "26".to_string());
            cmd.args([
                "-c:v", "libx264",
                "-preset", "slower",
                "-tune", "animation",
                "-crf", &crf,
                "-g", &gop,
                "-bf", "8",
                "-x264-params", "ref=6:b-adapt=2:me=umh:subme=8:deblock=1,1:psy-rd=0.4,0:aq-mode=3:merange=24:chroma-qp-offset=-2",
                "-pix_fmt", "yuv420p",
                "-colorspace", "bt709",
                "-color_primaries", "bt709",
                "-color_trc", "bt709",
                "-color_range", "tv",
                "-movflags", "+faststart",
            ]);
        }
        if !audio_tracks.is_empty() {
            cmd.args(["-c:a", "aac", "-b:a", &audio_bitrate]);
        }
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
            vectorfilm_core::vector::EvaluatedVectorFill::RadialGradient { color_inner, .. }
            | vectorfilm_core::vector::EvaluatedVectorFill::MatrixRadialGradient {
                color_inner, ..
            } => *color_inner,
            vectorfilm_core::vector::EvaluatedVectorFill::Bitmap { .. } => [200, 200, 200, 255],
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
    let raw = serde_json::to_value(project).map_err(std::io::Error::other)?;
    export_web_bundle_json(&raw, base_dir, fps, output_path)
}

/// Lossless standalone 60fps pure-vector HTML5 exporter from raw JSON `serde_json::Value`.
/// Preserves 100% of v1/future runtime fields (stages, overrides, slots, rig_params, ik_skin,
/// chain_skin, gait, cel_shade, taper, scene_light, style_profile, sound_cues, pivot).
pub fn export_web_bundle_json(
    raw_project: &serde_json::Value,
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
    if let Some(assets) = raw_project.get("assets").and_then(|v| v.as_array()) {
        for asset in assets {
            if let (Some(id), Some(src)) = (
                asset.get("id").and_then(|v| v.as_str()),
                asset.get("source").and_then(|v| v.as_str()),
            ) {
                if let Ok(svg) = fs::read_to_string(base_dir.join(src)) {
                    svg_map.insert(id.to_string(), svg);
                }
            }
        }
    }

    let duration = raw_project.get("duration").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
    let width = raw_project
        .get("canvas")
        .and_then(|c| c.get("width"))
        .and_then(|v| v.as_u64())
        .unwrap_or(1280);
    let height = raw_project
        .get("canvas")
        .and_then(|c| c.get("height"))
        .and_then(|v| v.as_u64())
        .unwrap_or(720);
    let title = raw_project
        .get("title")
        .or_else(|| raw_project.get("project"))
        .and_then(|v| v.as_str())
        .unwrap_or("vectorfilm");

    let mut bundled_project = raw_project.clone();
    // Embed local Spine/Live2D image parts as base64 data URIs (deduplicated) for offline standalone H5
    {
        let mut img_cache: std::collections::HashMap<String, String> = std::collections::HashMap::new();
        let mut embed_layers = |layers: &mut Vec<serde_json::Value>| {
            for l in layers.iter_mut() {
                if let Some(src) = l.get("image").and_then(|im| im.get("source")).and_then(|v| v.as_str()).map(|s| s.to_string()) {
                    if src.starts_with("data:") || src.starts_with("http://") || src.starts_with("https://") {
                        continue;
                    }
                    let data_uri = if let Some(cached) = img_cache.get(&src) {
                        Some(cached.clone())
                    } else {
                        let candidate = base_dir.join(&src);
                        let p = if candidate.exists() { candidate } else { PathBuf::from(&src) };
                        fs::read(&p).ok().map(|bytes| {
                            let mime = match p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
                                "png" => "image/png",
                                "webp" => "image/webp",
                                "jpg" | "jpeg" => "image/jpeg",
                                "svg" => "image/svg+xml",
                                _ => "image/png",
                            };
                            let b64 = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &bytes);
                            let uri = format!("data:{mime};base64,{b64}");
                            img_cache.insert(src.clone(), uri.clone());
                            uri
                        })
                    };
                    if let Some(uri) = data_uri {
                        if let Some(im_obj) = l.get_mut("image").and_then(|v| v.as_object_mut()) {
                            im_obj.insert("source".to_string(), serde_json::Value::String(uri));
                        }
                    }
                }
            }
        };
        if let Some(syms) = bundled_project.get_mut("symbols").and_then(|v| v.as_array_mut()) {
            for s in syms.iter_mut() {
                if let Some(ls) = s.get_mut("layers").and_then(|v| v.as_array_mut()) { embed_layers(ls); }
            }
        }
        if let Some(shots) = bundled_project.get_mut("shots").and_then(|v| v.as_array_mut()) {
            for sh in shots.iter_mut() {
                if let Some(ls) = sh.get_mut("layers").and_then(|v| v.as_array_mut()) { embed_layers(ls); }
                if let Some(ls) = sh.get_mut("extra_layers").and_then(|v| v.as_array_mut()) { embed_layers(ls); }
            }
        }
    }
    if let Some(audio_arr) = bundled_project.get_mut("audio").and_then(|v| v.as_array_mut()) {
        for tr in audio_arr.iter_mut() {
            if let Some(src) = tr.get("source").and_then(|v| v.as_str()).map(|s| s.to_string()) {
                if src.starts_with("data:") || src.starts_with("http://") || src.starts_with("https://") {
                    continue;
                }
                let candidate = base_dir.join(&src);
                let path = if candidate.exists() { candidate } else { PathBuf::from(&src) };
                if let Ok(bytes) = fs::read(&path) {
                    let mime = match path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
                        "mp3" => "audio/mpeg",
                        "wav" => "audio/wav",
                        "ogg" | "opus" => "audio/ogg",
                        "m4a" | "aac" => "audio/mp4",
                        _ => "audio/mpeg",
                    };
                    let b64 = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &bytes);
                    tr["source"] = serde_json::Value::String(format!("data:{mime};base64,{b64}"));
                }
            }
        }
    }

    let total_frames = ((duration * fps).round() as usize).max(1);
    vf_container::strip_default_json_fields(&mut bundled_project);
    let payload = serde_json::json!({
        "project": bundled_project,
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
<meta name="viewport" content="width=device-width,initial-scale=1"/>
<title>{title} — VectorFilm</title>
<style>
  :root {{ --accent:#d95334; --ink:#f5f4f0; --muted:#a1a1aa; }}
  * {{ box-sizing:border-box; margin:0; padding:0; user-select:none; }}
  html, body {{ width:100%; height:100%; background:#09090b; color:var(--ink); font-family:"PingFang SC","Microsoft YaHei",-apple-system,sans-serif; display:grid; place-items:center; overflow:hidden; }}
  .vf-shell {{
    position:relative; width:min(1240px, 96vw); max-height:94vh; aspect-ratio:{w} / {h};
    background:#000; border-radius:12px; overflow:hidden;
    box-shadow:0 28px 80px rgba(0,0,0,0.75), 0 0 0 1px rgba(255,255,255,0.08);
  }}
  .vf-shell:fullscreen {{ width:100vw; height:100vh; max-height:100vh; border-radius:0; box-shadow:none; }}
  canvas {{ width:100%; height:100%; display:block; object-fit:contain; cursor:pointer; }}

  /* Top subtle title bar */
  .vf-top {{
    position:absolute; top:0; left:0; right:0; padding:16px 20px 28px;
    background:linear-gradient(180deg, rgba(0,0,0,0.68) 0%, rgba(0,0,0,0) 100%);
    display:flex; justify-content:space-between; align-items:center; gap:12px;
    transition:opacity 0.25s ease; pointer-events:none;
  }}
  .vf-title {{ font-size:14px; font-weight:600; letter-spacing:0.01em; color:#fafafa; text-shadow:0 1px 4px rgba(0,0,0,0.6); }}
  .vf-shot-pill {{ font-size:11px; color:#d4d4d8; background:rgba(24,24,27,0.68); backdrop-filter:blur(8px); padding:3px 9px; border-radius:99px; border:1px solid rgba(255,255,255,0.12); }}

  /* Center Play Overlay */
  .vf-center-play {{
    position:absolute; inset:0; display:grid; place-items:center; pointer-events:none;
    transition:opacity 0.22s ease, transform 0.22s ease;
  }}
  .vf-center-btn {{
    width:68px; height:68px; border-radius:50%; background:rgba(16,16,20,0.72);
    backdrop-filter:blur(10px); border:1px solid rgba(255,255,255,0.22);
    display:grid; place-items:center; color:#fff; box-shadow:0 12px 32px rgba(0,0,0,0.45);
  }}
  .vf-shell.playing .vf-center-play {{ opacity:0; transform:scale(1.08); }}

  /* Bottom Floating Cinema Controls */
  .vf-hud {{
    position:absolute; left:0; right:0; bottom:0; padding:28px 18px 14px;
    background:linear-gradient(0deg, rgba(8,8,10,0.88) 0%, rgba(8,8,10,0.45) 62%, rgba(8,8,10,0) 100%);
    display:flex; flex-direction:column; gap:10px;
    transition:opacity 0.25s ease, transform 0.25s ease;
  }}
  .vf-shell.idle.playing .vf-hud,
  .vf-shell.idle.playing .vf-top {{ opacity:0; pointer-events:none; }}
  .vf-shell.idle.playing canvas {{ cursor:none; }}

  /* Custom Scrubber with Shot Cut Markers & Hover Tooltip */
  .vf-scrub-wrap {{ position:relative; height:18px; display:flex; align-items:center; cursor:pointer; }}
  .vf-track {{ position:relative; width:100%; height:4px; background:rgba(255,255,255,0.22); border-radius:99px; transition:height 0.14s ease; }}
  .vf-scrub-wrap:hover .vf-track, .vf-scrub-wrap.dragging .vf-track {{ height:6px; }}
  .vf-fill {{ position:absolute; left:0; top:0; bottom:0; width:0%; background:var(--accent); border-radius:99px; pointer-events:none; }}
  .vf-thumb {{
    position:absolute; top:50%; left:0%; width:13px; height:13px; border-radius:50%;
    background:#fff; box-shadow:0 2px 6px rgba(0,0,0,0.5);
    transform:translate(-50%,-50%) scale(0); transition:transform 0.14s ease; pointer-events:none;
  }}
  .vf-scrub-wrap:hover .vf-thumb, .vf-scrub-wrap.dragging .vf-thumb {{ transform:translate(-50%,-50%) scale(1); }}
  .vf-ticks {{ position:absolute; inset:0; pointer-events:none; }}
  .vf-tick {{ position:absolute; top:0; bottom:0; width:1.5px; background:rgba(255,255,255,0.48); }}
  .vf-tip {{
    position:absolute; bottom:22px; transform:translateX(-50%); pointer-events:none; opacity:0;
    background:rgba(16,16,20,0.92); color:#fafafa; font-size:11px; padding:4px 8px; border-radius:6px;
    border:1px solid rgba(255,255,255,0.14); white-space:nowrap; transition:opacity 0.12s;
    font-variant-numeric:tabular-nums;
  }}
  .vf-scrub-wrap:hover .vf-tip, .vf-scrub-wrap.dragging .vf-tip {{ opacity:1; }}

  /* Control Row */
  .vf-row {{ display:flex; align-items:center; justify-content:space-between; gap:10px; }}
  .vf-group {{ display:flex; align-items:center; gap:6px; }}
  .vf-icon-btn {{
    height:32px; min-width:32px; padding:0 8px; border-radius:7px; border:1px solid transparent;
    background:transparent; color:#f4f4f5; cursor:pointer; display:inline-flex; align-items:center;
    justify-content:center; gap:5px; font-size:12px; font-weight:500; transition:background 0.14s, color 0.14s;
  }}
  .vf-icon-btn:hover {{ background:rgba(255,255,255,0.14); }}
  .vf-icon-btn.active {{ color:#fca5a5; background:rgba(217,83,52,0.22); border-color:rgba(217,83,52,0.4); }}
  .vf-icon-btn:disabled {{ opacity:0.5; cursor:not-allowed; }}
  .vf-icon-btn svg {{ width:17px; height:17px; fill:currentColor; flex-shrink:0; }}
  .vf-time {{ font-family:ui-monospace,Consolas,monospace; font-size:12px; color:#d4d4d8; margin-left:4px; font-variant-numeric:tabular-nums; }}
</style>
</head>
<body>
<div class="vf-shell" id="shell">
  <canvas id="stage" width="{w}" height="{h}"></canvas>
  <div class="vf-top">
    <div class="vf-title">{title}</div>
    <div class="vf-shot-pill" id="shotPill">60fps 纯矢量</div>
  </div>
  <div class="vf-center-play" id="centerPlay">
    <div class="vf-center-btn">
      <svg viewBox="0 0 24 24" style="width:28px;height:28px;margin-left:3px;fill:#fff;"><path d="M8 5v14l11-7z"/></svg>
    </div>
  </div>
  <div class="vf-hud">
    <div class="vf-scrub-wrap" id="scrubWrap">
      <div class="vf-tip" id="scrubTip">00:00.0</div>
      <div class="vf-track">
        <div class="vf-fill" id="scrubFill"></div>
        <div class="vf-ticks" id="scrubTicks"></div>
        <div class="vf-thumb" id="scrubThumb"></div>
      </div>
    </div>
    <div class="vf-row">
      <div class="vf-group">
        <button class="vf-icon-btn" id="playBtn" title="播放/暂停 (Space)">
          <svg id="playIco" viewBox="0 0 24 24"><path d="M8 5v14l11-7z"/></svg>
        </button>
        <button class="vf-icon-btn" id="prevBtn" title="上一镜头 ([)">
          <svg viewBox="0 0 24 24"><path d="M6 6h2v12H6zm3.5 6 8.5 6V6z"/></svg>
        </button>
        <button class="vf-icon-btn" id="nextBtn" title="下一镜头 (])">
          <svg viewBox="0 0 24 24"><path d="M6 18l8.5-6L6 6v12zM16 6v12h2V6h-2z"/></svg>
        </button>
        <button class="vf-icon-btn" id="muteBtn" title="静音/取消静音 (M)">
          <svg id="muteIco" viewBox="0 0 24 24"><path d="M3 9v6h4l5 5V4L7 9H3zm13.5 3c0-1.77-1.02-3.29-2.5-4.03v8.05c1.48-.73 2.5-2.25 2.5-4.02zM14 3.23v2.06c2.89.86 5 3.54 5 6.71s-2.11 5.85-5 6.71v2.06c4.01-.91 7-4.49 7-8.77s-2.99-7.86-7-8.77z"/></svg>
        </button>
        <span class="vf-time" id="lbl">00:00.0 / {dur:.1}s</span>
      </div>
      <div class="vf-group">
        <button class="vf-icon-btn" id="rateBtn" title="倍速切换">1x</button>
        <button class="vf-icon-btn active" id="loopBtn" title="循环播放">
          <svg viewBox="0 0 24 24"><path d="M7 7h10v3l4-4-4-4v3H5v6h2V7zm10 10H7v-3l-4 4 4 4v-3h12v-6h-2v4z"/></svg>
        </button>
        <button class="vf-icon-btn" id="recBtn" title="录制并下载带声视频">
          <svg viewBox="0 0 24 24"><path d="M19 9h-4V3H9v6H5l7 7 7-7zM5 18v2h14v-2H5z"/></svg>
          <span id="recTxt">导出视频</span>
        </button>
        <button class="vf-icon-btn" id="fsBtn" title="全屏 (F)">
          <svg viewBox="0 0 24 24"><path d="M7 14H5v5h5v-2H7v-3zm-2-4h2V7h3V5H5v5zm12 7h-3v2h5v-5h-2v3zM14 5v2h3v3h2V5h-5z"/></svg>
        </button>
      </div>
    </div>
  </div>
</div>
<script>{runtime_js}</script>
<script>
const DATA_GZ_B64 = "{b64_data}";
const shell = document.getElementById('shell');
const canvas = document.getElementById('stage');
const shotPill = document.getElementById('shotPill');
const scrubWrap = document.getElementById('scrubWrap');
const scrubFill = document.getElementById('scrubFill');
const scrubThumb = document.getElementById('scrubThumb');
const scrubTicks = document.getElementById('scrubTicks');
const scrubTip = document.getElementById('scrubTip');
const lbl = document.getElementById('lbl');
const playBtn = document.getElementById('playBtn');
const playIco = document.getElementById('playIco');
const prevBtn = document.getElementById('prevBtn');
const nextBtn = document.getElementById('nextBtn');
const muteBtn = document.getElementById('muteBtn');
const muteIco = document.getElementById('muteIco');
const rateBtn = document.getElementById('rateBtn');
const loopBtn = document.getElementById('loopBtn');
const recBtn = document.getElementById('recBtn');
const recTxt = document.getElementById('recTxt');
const fsBtn = document.getElementById('fsBtn');

const ICO_PLAY = '<path d="M8 5v14l11-7z"/>';
const ICO_PAUSE = '<path d="M6 19h4V5H6v14zm8-14v14h4V5h-4z"/>';
const ICO_VOL = '<path d="M3 9v6h4l5 5V4L7 9H3zm13.5 3c0-1.77-1.02-3.29-2.5-4.03v8.05c1.48-.73 2.5-2.25 2.5-4.02zM14 3.23v2.06c2.89.86 5 3.54 5 6.71s-2.11 5.85-5 6.71v2.06c4.01-.91 7-4.49 7-8.77s-2.99-7.86-7-8.77z"/>';
const ICO_MUTE = '<path d="M16.5 12c0-1.77-1.02-3.29-2.5-4.03v2.21l2.45 2.45c.03-.2.05-.41.05-.63zm2.5 0c0 .94-.2 1.82-.54 2.64l1.51 1.51C20.63 14.91 21 13.5 21 12c0-4.28-2.99-7.86-7-8.77v2.06c2.89.86 5 3.54 5 6.71zM4.27 3L3 4.27 7.73 9H3v6h4l5 5v-6.73l4.25 4.25c-.67.52-1.42.93-2.25 1.18v2.06c1.38-.31 2.63-.95 3.69-1.81L19.73 21 21 19.73l-9-9L4.27 3zM12 4L9.91 6.09 12 8.18V4z"/>';

function fmtTime(sec) {{
  const s = Math.max(0, sec || 0);
  const m = Math.floor(s / 60);
  const r = (s - m * 60).toFixed(1).padStart(4, '0');
  return String(m).padStart(2, '0') + ':' + r;
}}

let idleTimer = null;
function wakeHud() {{
  shell.classList.remove('idle');
  clearTimeout(idleTimer);
  idleTimer = setTimeout(() => shell.classList.add('idle'), 2400);
}}
shell.addEventListener('pointermove', wakeHud);
shell.addEventListener('pointerdown', wakeHud);

const player = new VectorFilmPlayer(canvas, (t, dur, shotId) => {{
  const pct = Math.max(0, Math.min(100, (t / Math.max(0.1, dur)) * 100));
  scrubFill.style.width = pct + '%';
  scrubThumb.style.left = pct + '%';
  lbl.textContent = fmtTime(t) + ' / ' + fmtTime(dur);
  if (shotId) shotPill.textContent = shotId;
  shell.classList.toggle('playing', !!player.playing);
  playIco.innerHTML = player.playing ? ICO_PAUSE : ICO_PLAY;
}});

function togglePlay() {{
  player.toggle();
  shell.classList.toggle('playing', !!player.playing);
  playIco.innerHTML = player.playing ? ICO_PAUSE : ICO_PLAY;
  wakeHud();
}}
playBtn.onclick = togglePlay;
canvas.onclick = togglePlay;
canvas.ondblclick = () => fsBtn.click();
prevBtn.onclick = () => player.stepShot(-1);
nextBtn.onclick = () => player.stepShot(1);
muteBtn.onclick = () => {{
  const m = player.setMuted(!player.muted);
  muteIco.innerHTML = m ? ICO_MUTE : ICO_VOL;
}};
const rates = [1, 1.25, 1.5, 2, 0.5];
let rateIdx = 0;
rateBtn.onclick = () => {{
  rateIdx = (rateIdx + 1) % rates.length;
  const r = player.setPlaybackRate(rates[rateIdx]);
  rateBtn.textContent = r + 'x';
}};
loopBtn.onclick = () => {{
  const on = player.setLoop(!player.loop);
  loopBtn.classList.toggle('active', on);
}};
fsBtn.onclick = () => {{
  if (!document.fullscreenElement) shell.requestFullscreen?.().catch(() => {{}});
  else document.exitFullscreen?.().catch(() => {{}});
}};

// Custom pointer-capture timeline scrubber with shot hover preview
let dragging = false;
function scrubAt(clientX, seekNow) {{
  if (!player.project) return;
  const rect = scrubWrap.getBoundingClientRect();
  const u = Math.max(0, Math.min(1, (clientX - rect.left) / Math.max(1, rect.width)));
  const t = u * (player.project.duration || 1);
  scrubTip.style.left = (u * 100) + '%';
  const shots = player.getShots();
  const s = shots.find(x => t >= x.start && t <= x.start + x.duration);
  scrubTip.textContent = fmtTime(t) + (s ? ' · ' + (s.label || s.id) : '');
  if (seekNow) player.seek(t);
}}
scrubWrap.addEventListener('pointerdown', (e) => {{
  dragging = true;
  scrubWrap.classList.add('dragging');
  scrubWrap.setPointerCapture(e.pointerId);
  player.pause();
  scrubAt(e.clientX, true);
}});
scrubWrap.addEventListener('pointermove', (e) => scrubAt(e.clientX, dragging));
scrubWrap.addEventListener('pointerup', (e) => {{
  dragging = false;
  scrubWrap.classList.remove('dragging');
  scrubWrap.releasePointerCapture(e.pointerId);
}});

recBtn.onclick = async () => {{
  recBtn.disabled = true;
  try {{
    const {{ blob, ext }} = await player.exportVideo({{ fps: 24, bitrate: 600_000, onProgress: (p) => {{ recTxt.textContent = Math.round(p * 100) + '%'; }} }});
    const a = document.createElement('a');
    a.href = URL.createObjectURL(blob);
    a.download = '{title}.' + ext;
    a.click();
    URL.revokeObjectURL(a.href);
  }} catch (err) {{
    alert('录制失败: ' + err.message);
  }} finally {{
    recBtn.disabled = false; recTxt.textContent = '导出视频';
  }}
}};

window.addEventListener('keydown', (e) => {{
  if (e.code === 'Space') {{ e.preventDefault(); togglePlay(); }}
  else if (e.code === 'ArrowLeft') {{ e.preventDefault(); player.seek(player.curTime - (e.shiftKey ? 1/24 : 1)); }}
  else if (e.code === 'ArrowRight') {{ e.preventDefault(); player.seek(player.curTime + (e.shiftKey ? 1/24 : 1)); }}
  else if (e.key === '[') player.stepShot(-1);
  else if (e.key === ']') player.stepShot(1);
  else if (e.key === 'm' || e.key === 'M') muteBtn.click();
  else if (e.key === 'f' || e.key === 'F') fsBtn.click();
}});

(async function boot() {{
  try {{
    const bin = Uint8Array.from(atob(DATA_GZ_B64), c => c.charCodeAt(0));
    const ds = new DecompressionStream('gzip');
    const text = await new Response(new Blob([bin]).stream().pipeThrough(ds)).text();
    const payload = JSON.parse(text);
    player.load(payload.project, 0);
    // Render shot cut ticks along scrubber track
    const dur = Math.max(0.1, payload.project.duration || 1);
    scrubTicks.innerHTML = (player.getShots() || []).slice(1).map(s =>
      '<span class="vf-tick" style="left:' + ((s.start / dur) * 100).toFixed(2) + '%"></span>'
    ).join('');
  }} catch (err) {{
    const ctx = canvas.getContext('2d');
    ctx.fillStyle = '#09090b'; ctx.fillRect(0, 0, canvas.width, canvas.height);
    ctx.fillStyle = '#f87171'; ctx.font = '20px sans-serif';
    ctx.fillText('VectorFilm Runtime Error: ' + (err && err.message ? err.message : String(err)), 32, 60);
    console.error(err);
  }}
}})();
</script>
</body>
</html>"#,
        title = title,
        w = width,
        h = height,
        dur = duration,
        b64_data = b64_data,
        runtime_js = UNIFIED_PLAYER_RUNTIME_JS,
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
            glyph_fonts: std::collections::HashMap::new(),
            state_machines: Vec::new(),
            data_bindings: Vec::new(),
            tracks: Vec::new(),
            shots: vec![Shot {
                id: "s1".to_string(),
                start: 0.0,
                duration: 2.0,
                background: None,
                ground_y: None,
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
                on_enter: Vec::new(),
                on_exit: Vec::new(),
            on_key: Vec::new(),
            on_event: Vec::new(),
            on_tick: Vec::new(),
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
                default_slots: Default::default(),
            glyph_runs: Vec::new(),
            }],
            glyph_fonts: Default::default(),
            state_machines: Default::default(),
            data_bindings: Default::default(),
            tracks: Default::default(),
            shots: vec![Shot {
                id: "s1".to_string(),
                start: 0.0,
                duration: 1.0,
                background: None,
                ground_y: None,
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
                on_enter: Vec::new(),
                on_exit: Vec::new(),
            on_key: Vec::new(),
            on_event: Vec::new(),
            on_tick: Vec::new(),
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
                        slots: Default::default(),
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
        assert!(html.contains("VectorFilmPlayer"));
        assert!(html.contains("exportVideo"));
        assert!(html.contains("chain_skin"));

        let _ = fs::remove_file(lottie_out);
        let _ = fs::remove_file(html_out);
    }

    #[test]
    fn builds_broadcast_autoducking_trim_and_fade_audio_filtergraph() {
        let bgm = vectorfilm_core::AudioTrack {
            id: "bgm".into(),
            source: "bgm.mp3".into(),
            start: 0.0,
            volume: 0.35,
            kind: "bgm".into(),
            fade_in: Some(0.5),
            ..Default::default()
        };
        let vo = vectorfilm_core::AudioTrack {
            id: "vo1".into(),
            source: "vo1.mp3".into(),
            start: 1.25,
            duration: Some(2.4),
            fade_out: Some(0.15),
            volume: 1.0,
            kind: "voice".into(),
            ..Default::default()
        };
        let sfx = vectorfilm_core::AudioTrack {
            id: "sfx1".into(),
            source: "hit.wav".into(),
            start: 2.0,
            volume: 0.8,
            kind: "sfx".into(),
            ..Default::default()
        };
        let fc = build_ffmpeg_audio_filter_complex(&[&bgm, &vo, &sfx], 6.0);
        assert!(fc.contains("sidechaincompress=threshold=0.025:ratio=5"));
        assert!(fc.contains("normalize=0"));
        assert!(fc.contains("atrim=0:2.400"));
        assert!(fc.contains("afade=t=in:st=0:d=0.500"));
        assert!(fc.contains("afade=t=out:st=2.250:d=0.150"));
        assert!(fc.contains("adelay=1250|1250"));
        assert!(fc.contains("alimiter=limit=0.96[aout]"));
    }
}
