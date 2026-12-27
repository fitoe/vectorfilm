use clap::{Parser, Subcommand, ValueEnum};
use std::{
    fs,
    path::{Path, PathBuf},
};

mod mcp;
mod plugins;
use std::time::Instant;
use vectorfilm_ai::patch::{apply_patch_atomic, ScenePatch, VersionStore};
use vectorfilm_ai::{
    compile_with_repair,
    director::direct_film,
    discover_svg_assets, scene_dsl_contract,
    svg_gen::{generate_svg_from_prompt, save_generated_svg},
    IntentRequest, OpenAiCompatiblePlanner, RuleBasedPlanner,
};
use vectorfilm_core::Project;
use vectorfilm_export::{
    export_gif, export_live_png_project, export_live_webp_project, export_lottie,
    export_vf_bytes_with_cover, export_video_ffmpeg, render_compact_cover,
    export_web_bundle_json, inline_media_into_json,
};
use vectorfilm_render::gpu::WgpuRenderer;
use vectorfilm_render::{render_frames_parallel, ResvgRenderer, VectorRenderer};
use vectorfilm_viewer::serve_preview;

#[derive(Debug, Clone, Copy, ValueEnum, Default)]
enum RenderBackend {
    #[default]
    Cpu,
    Gpu,
}

#[derive(Debug, Parser)]
#[command(name = "vectorfilm", about = "AI-first vector film compiler prototype")]
struct Args {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Validate a VectorFilm scene JSON file and verify asset references.
    Validate {
        file: PathBuf,
        #[arg(long)]
        check_assets: bool,
    },
    /// Sample a layer's interpolated transform at a given local shot time.
    Sample {
        file: PathBuf,
        shot: String,
        layer: String,
        time: f32,
    },
    /// Evaluate the full scene at a global timestamp (in seconds).
    Evaluate { file: PathBuf, time: f32 },
    /// Render a single frame (--time) or PNG sequence (--fps) using resvg.
    Render {
        file: PathBuf,
        #[arg(long, default_value = "out_frames")]
        out: PathBuf,
        #[arg(long)]
        time: Option<f32>,
        #[arg(long, default_value_t = 12.0)]
        fps: f32,
        #[arg(long)]
        width: Option<u32>,
        #[arg(long)]
        height: Option<u32>,
        #[arg(long, value_enum, default_value_t = RenderBackend::Cpu)]
        backend: RenderBackend,
    },
    /// Export the full project to GIF (built-in) or MP4/WebM (via ffmpeg).
    Export {
        file: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value_t = 12.0)]
        fps: f32,
        #[arg(long)]
        width: Option<u32>,
        #[arg(long)]
        height: Option<u32>,
        #[arg(long)]
        ffmpeg: Option<PathBuf>,
        #[arg(long, value_enum, default_value_t = RenderBackend::Cpu)]
        backend: RenderBackend,
    },
    /// Run a deterministic evaluation + render benchmark on a project.
    Bench {
        file: PathBuf,
        #[arg(long, default_value_t = 24.0)]
        fps: f32,
        #[arg(long)]
        width: Option<u32>,
        #[arg(long)]
        height: Option<u32>,
        #[arg(long, default_value_t = 1)]
        threads: usize,
        #[arg(long, value_enum, default_value_t = RenderBackend::Cpu)]
        backend: RenderBackend,
    },
    /// Run a GPU instancing + viewport culling stress benchmark (up to 1M+ items).
    BenchInstancing {
        #[arg(long, default_value = "examples")]
        base_dir: PathBuf,
        #[arg(long, default_value = "assets/star.svg")]
        asset: String,
        #[arg(long, default_value_t = 1_000_000)]
        count: usize,
        #[arg(long, default_value_t = 1280)]
        width: u32,
        #[arg(long, default_value_t = 720)]
        height: u32,
    },
    /// Start a local read-only web preview server for the project.
    Preview {
        file: PathBuf,
        #[arg(long, default_value_t = 7878)]
        port: u16,
        #[arg(long)]
        width: Option<u32>,
        #[arg(long)]
        height: Option<u32>,
        #[arg(long, value_enum, default_value_t = RenderBackend::Cpu)]
        backend: RenderBackend,
    },
    /// Print the VectorFilm DSL contract and patch schema for AI agents.
    Schema,
    /// Generate a validated vectorfilm.scene/v0 JSON from a natural language prompt.
    Plan {
        prompt: String,
        #[arg(long, default_value = "examples/assets")]
        assets_dir: PathBuf,
        #[arg(long, default_value = "assets")]
        asset_prefix: String,
        #[arg(long, default_value_t = 8.0)]
        duration: f32,
        #[arg(long)]
        llm: bool,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Apply a structured ScenePatch JSON atomically and optionally record a version snapshot.
    Patch {
        file: PathBuf,
        #[arg(long)]
        patch: PathBuf,
        #[arg(long)]
        history: Option<PathBuf>,
    },
    /// Generate a parametric SVG asset from a natural language description.
    Asset {
        prompt: String,
        #[arg(long, default_value = "custom-asset")]
        id: String,
        #[arg(long)]
        out: PathBuf,
    },
    /// Adapt a full written story text file into a commercial-structured 2.5D pure-vector film (Story Bible + Opening/Closing Cards + .vfpack VFX + Auto-Ducking Audio + Visual QA).
    AdaptStory {
        /// Path to a UTF-8 story text file (multi-paragraph narrative).
        input: PathBuf,
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        out: PathBuf,
        /// Synthesize adaptive multi-mood BGM + voice + SFX + -8dB Auto-Ducking master_mix.wav.
        #[arg(long)]
        with_audio: bool,
        /// Optional output directory to also pack an HLS-style streaming HTML5 bundle.
        #[arg(long)]
        stream_dir: Option<PathBuf>,
    },
    /// Export the built-in pure-vector Cinema VFX & Title Card library as a reusable .vfpack.json file.
    ExportVfpack {
        #[arg(long)]
        out: PathBuf,
    },
    /// Pack a long-form project into an HLS-style streaming directory (manifest.vf.json + chunks/ + symbols/ + streaming HTML5 player).
    PackStream {
        input: PathBuf,
        #[arg(long)]
        out_dir: PathBuf,
        #[arg(long, default_value_t = 24.0)]
        fps: f32,
        #[arg(long, default_value_t = 10.0)]
        chunk_secs: f32,
    },
    /// Import an external SVG file (Figma/Illustrator/AI art) into a native deformable VectorSymbol JSON.
    ImportSvg {
        input: PathBuf,
        #[arg(long, default_value = "imported_symbol")]
        id: String,
        /// Use bottom-center pivot (ideal for standing characters) instead of center pivot.
        #[arg(long)]
        bottom_pivot: bool,
        #[arg(long)]
        out: PathBuf,
    },
    /// Losslessly import an Adobe Flash .swf binary (FWS/CWS) into a native VectorFilm scene JSON.
    ImportSwf {
        input: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
    /// Trace a raster PNG image into a 100% pure-vector deformable VectorSymbol JSON (K-means + EvenOdd + smooth cubics).
    TraceImage {
        input: PathBuf,
        #[arg(long, default_value = "traced_symbol")]
        id: String,
        #[arg(long, default_value_t = 18)]
        colors: usize,
        /// Strip uniform border / chroma-key background color (#00FF00 / #FF00FF / studio border).
        #[arg(long)]
        chroma_key: bool,
        #[arg(long, default_value_t = 38)]
        tolerance: u8,
        #[arg(long)]
        bottom_pivot: bool,
        #[arg(long, default_value_t = 380)]
        max_dim: u32,
        #[arg(long, default_value_t = 0.95)]
        simplify: f32,
        #[arg(long, default_value_t = 10)]
        min_area: usize,
        #[arg(long)]
        target_height: Option<f32>,
        /// Optional full-bleed canvas cover WxH (e.g. "1280x720") with +24% camera pan/roll overscan.
        #[arg(long)]
        canvas_cover: Option<String>,
        /// Use Hierarchical::Cutout (non-overlapping hollow rings for clean cartoon ink line-art).
        #[arg(long)]
        cutout: bool,
        #[arg(long)]
        out: PathBuf,
    },
    /// One-sentence autonomous 4-stage AI Director: Prompt -> 2.5D Sets + Acting + Semantic VFX + Audio/Lip-Sync + Contact Sheet.
    Create {
        /// Single-sentence film prompt (Chinese or English, e.g. "赛博朋克猫武士在雨夜屋顶挥剑决斗").
        prompt: String,
        #[arg(long)]
        out: PathBuf,
        /// Synthesize BGM + multi-voice TTS + procedural Foley SFX + Audio-Driven Lip-Sync.
        #[arg(long)]
        with_audio: bool,
        /// Optional PNG image to auto-trace into a pure-vector lead character symbol.
        #[arg(long)]
        trace_png: Option<PathBuf>,
        /// Optional 2x2 4-pose character sheet PNG to auto-split into 4 per-shot pure-vector poses!
        #[arg(long)]
        trace_pose_sheet: Option<PathBuf>,
        /// Optional second PNG image to auto-trace into a pure-vector rival/co-star symbol.
        #[arg(long)]
        trace_rival: Option<PathBuf>,
        /// Optional 16:9 background illustration PNG to auto-trace into a full-bleed pure-vector 2.5D background!
        #[arg(long)]
        trace_bg: Option<PathBuf>,
        /// Optional target duration in seconds (omit to auto-plan shot count & duration from story complexity).
        #[arg(long)]
        duration: Option<f32>,
        /// Optional output path to render a multi-shot keyframe Contact Sheet PNG (and run VLM critic if configured).
        #[arg(long)]
        contact_sheet: Option<PathBuf>,
        #[arg(long, default_value = "gpu")]
        backend: String,
    },
    /// Compile a structured multi-act Screenplay/Storyboard JSON (or built-in Snow White 3-act story) into a pure-vector Flash 2.5D film.
    Story {
        /// Optional Screenplay JSON file path (omit to compile the built-in 3-act 8-shot Snow White story).
        #[arg(long)]
        screenplay: Option<PathBuf>,
        #[arg(long)]
        out: PathBuf,
        /// Synthesize ambient fairy-tale BGM + Windows TTS spoken dialogue WAV tracks and attach them to the project.
        #[arg(long)]
        with_audio: bool,
    },
    /// Run the 4-stage AI Director Pipeline (Storyboard -> Art -> Animate -> Critic).
    Direct {
        prompt: String,
        #[arg(long, default_value = "examples/assets")]
        assets_dir: PathBuf,
        #[arg(long, default_value = "assets")]
        asset_prefix: String,
        #[arg(long, default_value_t = 9.0)]
        duration: f32,
        #[arg(long)]
        out: PathBuf,
    },
    /// Render a length-prefixed stream of pure-SVG frames from stdin across all CPU cores directly to raw RGBA stdout (for zero-browser NVENC MP4 piping).
    RenderSvgPipe {
        #[arg(long, default_value_t = 1280)]
        width: u32,
        #[arg(long, default_value_t = 720)]
        height: u32,
        #[arg(long, default_value_t = 0)]
        threads: usize,
        #[arg(long, default_value_t = 0)]
        total: usize,
    },
    /// Slice a green-screen (#00FF00) sprite sheet PNG into tight-cropped transparent part PNGs.
    SliceSheet {
        sheet: PathBuf,
        /// Comma-separated output part names from left to right (e.g. "sw_head_hd,sw_torso_hd,apple_hd").
        #[arg(long)]
        parts: String,
        /// When set, uses connected-component auto-detection instead of fixed horizontal columns.
        #[arg(long)]
        auto: bool,
        #[arg(long, default_value = "examples/assets")]
        out_dir: PathBuf,
    },
    /// Run automated Visual & Structural Critic on a project (renders shot midpoints + optional auto-fix).
    Critic {
        file: PathBuf,
        /// Automatically apply safe fixes (screen_space subtitles, letterbox safe zone, cloth folds).
        #[arg(long)]
        fix: bool,
        #[arg(long, value_enum, default_value_t = RenderBackend::Gpu)]
        backend: RenderBackend,
    },
    /// List all enabled format plugins registered in this build.
    Plugins,
    /// Import any supported external format (.swf, .lottie.json, .spine.json, .svga, .psd, .srt, .ass, .figma.json) via FormatPlugin.
    Import {
        input: PathBuf,
        #[arg(long)]
        out: PathBuf,
        /// Optional explicit plugin id (swf, lottie, spine, svga, psd, subtitle, figma).
        #[arg(long)]
        format: Option<String>,
    },
    /// Launch the optional CorelDRAW-style Vector Editor workbench in the browser (requires --features plugin-editor).
    Draw {
        #[arg(long, default_value_t = 7979)]
        port: u16,
    },
    /// Run a JSON-RPC 2.0 MCP server over stdio for AI agents.
    Mcp,
}

fn read_project(file: &Path) -> Result<Project, String> {
    let text = fs::read_to_string(file).map_err(|e| format!("read {}: {e}", file.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("parse {}: {e}", file.display()))
}

fn validate_project(project: &Project) -> Result<(), String> {
    project.validate().map_err(|errors| {
        errors
            .into_iter()
            .map(|e| e.to_string())
            .collect::<Vec<_>>()
            .join("\n")
    })
}

fn project_base_dir(file: &Path) -> &Path {
    file.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

fn create_renderer(backend: RenderBackend, base_dir: &Path) -> Result<Box<dyn VectorRenderer>, String> {
    match backend {
        RenderBackend::Cpu => Ok(Box::new(ResvgRenderer::new(base_dir))),
        RenderBackend::Gpu => Ok(Box::new(
            WgpuRenderer::new(base_dir).map_err(|e| e.to_string())?,
        )),
    }
}

fn main() {
    let args = Args::parse();
    if let Err(error) = run(args) {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

fn run(args: Args) -> Result<(), String> {
    match args.command {
        Command::Validate { file, check_assets } => {
            let project = read_project(&file)?;
            validate_project(&project)?;
            if check_assets {
                let missing = project.validate_assets_exist(project_base_dir(&file));
                if !missing.is_empty() {
                    let list = missing
                        .into_iter()
                        .map(|p| p.display().to_string())
                        .collect::<Vec<_>>()
                        .join(", ");
                    return Err(format!("missing asset files: {list}"));
                }
            }
            println!(
                "valid project: {} ({}x{}, {}s, {} shots)",
                project.project,
                project.canvas.width,
                project.canvas.height,
                project.duration,
                project.shots.len()
            );
            Ok(())
        }
        Command::Sample {
            file,
            shot,
            layer,
            time,
        } => {
            let project = read_project(&file)?;
            validate_project(&project)?;
            let transform = project
                .sample_layer(&shot, &layer, time)
                .ok_or_else(|| "layer sample not found".to_string())?;
            let payload = serde_json::json!({
                "shot": shot,
                "layer": layer,
                "time": time,
                "transform": transform
            });
            println!("{payload}");
            Ok(())
        }
        Command::Evaluate { file, time } => {
            let project = read_project(&file)?;
            validate_project(&project)?;
            let scene = project.evaluate_at(time);
            let json = serde_json::to_string_pretty(&scene).map_err(|e| e.to_string())?;
            println!("{json}");
            Ok(())
        }
        Command::Render {
            file,
            out,
            time,
            fps,
            width,
            height,
            backend,
        } => {
            let project = read_project(&file)?;
            validate_project(&project)?;
            let override_size = match (width, height) {
                (Some(w), Some(h)) => Some((w, h)),
                (Some(w), None) => Some((w, project.canvas.height)),
                (None, Some(h)) => Some((project.canvas.width, h)),
                (None, None) => None,
            };

            let mut renderer = create_renderer(backend, project_base_dir(&file))?;
            if let Some(t) = time {
                let target = if out.extension().and_then(|e| e.to_str()) == Some("png") {
                    out
                } else {
                    out.join("frame.png")
                };
                renderer
                    .render_frame_to_png(&project, t, &target, override_size)
                    .map_err(|e| e.to_string())?;
                println!(
                    "rendered frame ({}) at {t:.3}s -> {}",
                    renderer.backend_name(),
                    target.display()
                );
            } else {
                let frames = renderer
                    .render_sequence_to_png(&project, fps, &out, override_size)
                    .map_err(|e| e.to_string())?;
                println!(
                    "rendered {} frames ({}, {fps} fps) -> {}",
                    frames.len(),
                    renderer.backend_name(),
                    out.display()
                );
            }
            Ok(())
        }
        Command::Export {
            file,
            out,
            fps,
            width,
            height,
            ffmpeg,
            backend,
        } => {
            // Support direct 1-step `.swf` -> `.vf` / `.html` / `.mp4` / `.gif` / `.json` export!
            let is_swf_input = file
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| s.eq_ignore_ascii_case("swf"))
                .unwrap_or(false);
            let (project, raw_val_opt, in_mem_media) = if is_swf_input {
                #[cfg(feature = "plugin-swf")]
                {
                    let (proj, summary) = vectorfilm_plugin_swf::import_swf_file(&file)
                        .map_err(|e| e.to_string())?;
                    validate_project(&proj)?;
                    let val = serde_json::to_value(&proj).map_err(|e| e.to_string())?;
                    let media_map = transcode_swf_media_parallel(
                        &summary.extracted_audio,
                        &summary.extracted_images,
                        &summary.extracted_videos,
                        ffmpeg.as_deref(),
                    );
                    println!(
                        "decoded SWF v{} ({}) in-memory: {}x{} @ {:.1}fps, {} frames, {} shapes, {} bitmaps, {} fonts, {} sounds, {} videos",
                        summary.version,
                        if summary.compressed { "CWS/ZWS" } else { "FWS" },
                        summary.width,
                        summary.height,
                        summary.fps,
                        summary.frame_count,
                        summary.shape_count,
                        summary.bitmap_count,
                        summary.font_count,
                        summary.sound_count,
                        summary.video_count
                    );
                    (proj, Some(val), media_map)
                }
                #[cfg(not(feature = "plugin-swf"))]
                {
                    return Err("SWF plugin is not enabled (rebuild with --features plugin-swf)".to_string());
                }
            } else {
                let proj = read_project(&file)?;
                validate_project(&proj)?;
                (proj, None::<serde_json::Value>, std::collections::HashMap::new())
            };
            let override_size = match (width, height) {
                (Some(w), Some(h)) => Some((w, h)),
                (Some(w), None) => Some((w, project.canvas.height)),
                (None, Some(h)) => Some((project.canvas.width, h)),
                (None, None) => None,
            };

            let mut renderer = create_renderer(backend, project_base_dir(&file))?;
            let ext = out
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();

            let load_raw = || -> serde_json::Value {
                if let Some(ref v) = raw_val_opt {
                    v.clone()
                } else {
                    fs::read_to_string(&file)
                        .ok()
                        .and_then(|s| serde_json::from_str(&s).ok())
                        .unwrap_or_else(|| serde_json::to_value(&project).unwrap_or_default())
                }
            };

            let frame_count = if ext == "gif" {
                export_gif(&project, renderer.as_mut(), fps, &out, override_size)
                    .map_err(|e| e.to_string())?
            } else if ext == "swf" {
                #[cfg(feature = "plugin-swf")]
                {
                    let stats = vectorfilm_plugin_swf::export_swf(&project, fps, &out)
                        .map_err(|e| e.to_string())?;
                    println!(
                        "encoded CWS SWF v10: {} shapes, {} texts, {} bytes",
                        stats.shapes, stats.texts, stats.bytes
                    );
                    stats.frames
                }
                #[cfg(not(feature = "plugin-swf"))]
                {
                    return Err("SWF plugin is not enabled (rebuild with --features plugin-swf)".to_string());
                }
            } else if out.to_string_lossy().to_ascii_lowercase().ends_with(".vf.webp") {
                let raw_val = load_raw();
                let cover_t = (project.duration * 0.25).min(0.5);
                let stats = export_live_webp_project(
                    &project,
                    &raw_val,
                    renderer.as_mut(),
                    project_base_dir(&file),
                    fps,
                    cover_t,
                    &out,
                )
                .map_err(|e| e.to_string())?;
                println!(
                    "encoded Live Vector WebP (.vf.webp): compact WebP cover + {}B VF02 scene = {}B total",
                    stats.compressed_bytes,
                    stats.total_bytes
                );
                stats.frames
            } else if out.to_string_lossy().to_ascii_lowercase().ends_with(".vf.png") {
                let raw_val = load_raw();
                let cover_t = (project.duration * 0.25).min(0.5);
                let stats = export_live_png_project(
                    &project,
                    &raw_val,
                    renderer.as_mut(),
                    project_base_dir(&file),
                    fps,
                    cover_t,
                    &out,
                )
                .map_err(|e| e.to_string())?;
                println!(
                    "encoded Live Vector PNG (.vf.png): cover + {}B VF02 scene = {}B total",
                    stats.compressed_bytes,
                    stats.total_bytes
                );
                stats.frames
            } else if ext == "vf" {
                let raw_val = load_raw();
                let include_cover = std::env::var("VECTORFILM_VF_COVER")
                    .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
                    .unwrap_or(true);
                let cover_opt = if include_cover {
                    let cover_t = (project.duration * 0.25).min(0.5);
                    render_compact_cover(&project, renderer.as_mut(), cover_t, 640).ok()
                } else {
                    None
                };
                let (vf_bytes, stats) = export_vf_bytes_with_cover(
                    &raw_val,
                    project_base_dir(&file),
                    &in_mem_media,
                    fps,
                    cover_opt.as_ref().map(|(m, b)| (m.as_str(), b.as_slice())),
                )
                .map_err(|e| e.to_string())?;
                if let Some(parent) = out.parent() {
                    if !parent.as_os_str().is_empty() {
                        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                    }
                }
                std::fs::write(&out, &vf_bytes).map_err(|e| e.to_string())?;
                println!(
                    "encoded VF02 binary container: {}B scene + cover({}:{}B) + {} media chunks ({}B raw) = {}B total",
                    stats.compressed_bytes,
                    cover_opt.as_ref().map(|(m, _)| m.as_str()).unwrap_or("none"),
                    cover_opt.as_ref().map(|(_, b)| b.len()).unwrap_or(0),
                    stats.media_chunks,
                    stats.media_bytes,
                    stats.total_bytes
                );
                stats.frames
            } else if ext == "json" {
                export_lottie(&project, fps, &out).map_err(|e| e.to_string())?
            } else if ext == "html" {
                let mut raw_val = load_raw();
                inline_media_into_json(&mut raw_val, &in_mem_media);
                export_web_bundle_json(&raw_val, project_base_dir(&file), fps, &out)
                    .map_err(|e| e.to_string())?
            } else {
                export_video_ffmpeg(
                    &project,
                    renderer.as_mut(),
                    fps,
                    &out,
                    override_size,
                    ffmpeg.as_deref(),
                    Some(project_base_dir(&file)),
                )
                .map_err(|e| e.to_string())?
            };

            println!(
                "exported {frame_count} frames ({}, {fps} fps) -> {}",
                renderer.backend_name(),
                out.display()
            );
            Ok(())
        }
        Command::Bench {
            file,
            fps,
            width,
            height,
            threads,
            backend,
        } => {
            if !fps.is_finite() || fps <= 0.0 {
                return Err(format!("invalid fps: {fps}"));
            }
            let parse_start = Instant::now();
            let project = read_project(&file)?;
            validate_project(&project)?;
            let parse_ms = parse_start.elapsed().as_secs_f64() * 1000.0;

            let override_size = match (width, height) {
                (Some(w), Some(h)) => Some((w, h)),
                (Some(w), None) => Some((w, project.canvas.height)),
                (None, Some(h)) => Some((project.canvas.width, h)),
                (None, None) => None,
            };
            let (out_w, out_h) = override_size.unwrap_or((project.canvas.width, project.canvas.height));
            let total_frames = ((project.duration * fps).round() as usize).max(1);

            let report = if threads > 1 && matches!(backend, RenderBackend::Cpu) {
                let bench_start = Instant::now();
                let frames = render_frames_parallel(
                    &project,
                    project_base_dir(&file),
                    fps,
                    Some((out_w, out_h)),
                    threads,
                )
                .map_err(|e| e.to_string())?;
                let total_ms = bench_start.elapsed().as_secs_f64() * 1000.0;
                let effective_fps = if total_ms > 0.0 {
                    (frames.len() as f64) / (total_ms / 1000.0)
                } else {
                    0.0
                };
                serde_json::json!({
                    "project": project.project,
                    "backend": "cpu-resvg-parallel",
                    "threads": threads,
                    "resolution": [out_w, out_h],
                    "duration_sec": project.duration,
                    "fps": fps,
                    "total_frames": frames.len(),
                    "parse_validate_ms": (parse_ms * 100.0).round() / 100.0,
                    "total_offline_ms": (total_ms * 100.0).round() / 100.0,
                    "effective_fps": (effective_fps * 100.0).round() / 100.0
                })
            } else {
                let mut renderer = create_renderer(backend, project_base_dir(&file))?;
                let mut eval_ms = Vec::with_capacity(total_frames);
                let mut render_ms = Vec::with_capacity(total_frames);

                let bench_start = Instant::now();
                for idx in 0..total_frames {
                    let t = (idx as f32 / fps).min(project.duration);
                    let t_eval = Instant::now();
                    let scene = project.evaluate_at(t);
                    eval_ms.push(t_eval.elapsed().as_secs_f64() * 1000.0);

                    let t_ren = Instant::now();
                    let _pixmap = renderer
                        .render_scene(&scene, Some((out_w, out_h)))
                        .map_err(|e| e.to_string())?;
                    render_ms.push(t_ren.elapsed().as_secs_f64() * 1000.0);
                }
                let total_ms = bench_start.elapsed().as_secs_f64() * 1000.0;

                eval_ms.sort_by(|a, b| a.total_cmp(b));
                render_ms.sort_by(|a, b| a.total_cmp(b));
                let avg_eval = eval_ms.iter().sum::<f64>() / total_frames as f64;
                let avg_render = render_ms.iter().sum::<f64>() / total_frames as f64;
                let p95_render =
                    render_ms[((total_frames as f64 * 0.95) as usize).min(total_frames - 1)];
                let max_render = *render_ms.last().unwrap_or(&0.0);
                let effective_fps = if total_ms > 0.0 {
                    (total_frames as f64) / (total_ms / 1000.0)
                } else {
                    0.0
                };

                serde_json::json!({
                    "project": project.project,
                    "backend": renderer.backend_name(),
                    "threads": 1,
                    "resolution": [out_w, out_h],
                    "duration_sec": project.duration,
                    "fps": fps,
                    "total_frames": total_frames,
                    "parse_validate_ms": (parse_ms * 100.0).round() / 100.0,
                    "avg_eval_ms": (avg_eval * 1000.0).round() / 1000.0,
                    "avg_render_ms": (avg_render * 100.0).round() / 100.0,
                    "p95_render_ms": (p95_render * 100.0).round() / 100.0,
                    "max_render_ms": (max_render * 100.0).round() / 100.0,
                    "total_offline_ms": (total_ms * 100.0).round() / 100.0,
                    "effective_fps": (effective_fps * 100.0).round() / 100.0
                })
            };
            println!(
                "{}",
                serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        Command::BenchInstancing {
            base_dir,
            asset,
            count,
            width,
            height,
        } => {
            let mut gpu = WgpuRenderer::new(&base_dir).map_err(|e| e.to_string())?;
            let (total, visible, build_ms, ms) = gpu
                .benchmark_instancing(&asset, count, width, height)
                .map_err(|e| e.to_string())?;
            let fps = if ms > 0.0 { 1000.0 / ms } else { 0.0 };
            let report = serde_json::json!({
                "backend": "gpu-wgpu-instanced-spatial-grid",
                "asset": asset,
                "resolution": [width, height],
                "total_instances": total,
                "visible_after_culling": visible,
                "culled_instances": total - visible,
                "index_build_ms": (build_ms * 100.0).round() / 100.0,
                "frame_time_ms": (ms * 100.0).round() / 100.0,
                "effective_fps": (fps * 100.0).round() / 100.0
            });
            println!(
                "{}",
                serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        Command::Preview {
            file,
            port,
            width,
            height,
            backend,
        } => {
            let (project, effective_file) = if file
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| s.eq_ignore_ascii_case("swf"))
                .unwrap_or(false)
            {
                #[cfg(not(feature = "plugin-swf"))]
                {
                    return Err("SWF plugin is not enabled (rebuild with --features plugin-swf)".to_string());
                }
                #[cfg(feature = "plugin-swf")]
                {
                    let (proj, summary) = vectorfilm_plugin_swf::import_swf_file(&file)
                        .map_err(|e| e.to_string())?;
                    validate_project(&proj)?;
                    let out_json = file.with_extension("vectorfilm.json");
                    if !summary.extracted_audio.is_empty() {
                        let audio_dir = out_json.parent().unwrap_or(Path::new(".")).join("swf_audio");
                        fs::create_dir_all(&audio_dir).map_err(|e| e.to_string())?;
                        for a in &summary.extracted_audio {
                            fs::write(audio_dir.join(&a.filename), &a.bytes)
                                .map_err(|e| e.to_string())?;
                        }
                    }
                    if !summary.extracted_images.is_empty() {
                        let img_dir = out_json.parent().unwrap_or(Path::new(".")).join("swf_images");
                        fs::create_dir_all(&img_dir).map_err(|e| e.to_string())?;
                        for im in &summary.extracted_images {
                            fs::write(img_dir.join(&im.filename), &im.bytes)
                                .map_err(|e| e.to_string())?;
                        }
                    }
                    if !summary.extracted_videos.is_empty() {
                        let vid_dir = out_json.parent().unwrap_or(Path::new(".")).join("swf_video");
                        fs::create_dir_all(&vid_dir).map_err(|e| e.to_string())?;
                        for v in &summary.extracted_videos {
                            if let Some(bytes) = transcode_swf_flv_with_ffmpeg(&v.flv_bytes, v.has_alpha, None) {
                                fs::write(vid_dir.join(&v.filename), bytes).map_err(|e| e.to_string())?;
                            }
                        }
                    }
                    let json = serde_json::to_string_pretty(&proj).map_err(|e| e.to_string())?;
                    fs::write(&out_json, json).map_err(|e| e.to_string())?;
                    println!(
                        "auto-imported SWF v{} ({}) '{}': {}x{} @ {:.1}fps, {} frames, {} shapes, {} morphs, {} buttons, {} texts, {} sprites, {} sounds, {} actions -> {}",
                        summary.version,
                        if summary.compressed { "CWS" } else { "FWS" },
                        file.display(),
                        summary.width,
                        summary.height,
                        summary.fps,
                        summary.frame_count,
                        summary.shape_count,
                        summary.morph_count,
                        summary.button_count,
                        summary.text_count,
                        summary.sprite_count,
                        summary.sound_count,
                        summary.action_count,
                        out_json.display()
                    );
                    (proj, out_json)
                }
            } else {
                let proj = read_project(&file)?;
                validate_project(&proj)?;
                (proj, file)
            };
            let override_size = match (width, height) {
                (Some(w), Some(h)) => Some((w, h)),
                (Some(w), None) => Some((w, project.canvas.height)),
                (None, Some(h)) => Some((project.canvas.width, h)),
                (None, None) => None,
            };
            let base = project_base_dir(&effective_file);
            let mut renderer = create_renderer(backend, base)?;
            serve_preview(
                &project,
                Some(&effective_file),
                base,
                renderer.as_mut(),
                port,
                override_size,
            )
                .map_err(|e| e.to_string())?;
            Ok(())
        }
        Command::Schema => {
            let json = serde_json::to_string_pretty(&scene_dsl_contract())
                .map_err(|e| e.to_string())?;
            println!("{json}");
            Ok(())
        }
        Command::Plan {
            prompt,
            assets_dir,
            asset_prefix,
            duration,
            llm,
            out,
        } => {
            let assets = discover_svg_assets(&assets_dir, &asset_prefix);
            let request = IntentRequest {
                prompt,
                duration_hint: duration,
                available_assets: assets,
            };
            let project = if llm {
                let planner = OpenAiCompatiblePlanner::from_env().map_err(|e| e.to_string())?;
                compile_with_repair(&planner, &request, 2).map_err(|e| e.to_string())?
            } else {
                let planner = RuleBasedPlanner;
                compile_with_repair(&planner, &request, 2).map_err(|e| e.to_string())?
            };
            let json = serde_json::to_string_pretty(&project).map_err(|e| e.to_string())?;
            if let Some(out_path) = out {
                if let Some(parent) = out_path.parent() {
                    if !parent.as_os_str().is_empty() {
                        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                    }
                }
                fs::write(&out_path, &json).map_err(|e| e.to_string())?;
                println!(
                    "planned valid project ({} shots, {}s) -> {}",
                    project.shots.len(),
                    project.duration,
                    out_path.display()
                );
            } else {
                println!("{json}");
            }
            Ok(())
        }
        Command::Patch {
            file,
            patch,
            history,
        } => {
            let mut project = read_project(&file)?;
            validate_project(&project)?;
            let patch_text = fs::read_to_string(&patch)
                .map_err(|e| format!("read {}: {e}", patch.display()))?;
            let scene_patch: ScenePatch = serde_json::from_str(&patch_text)
                .map_err(|e| format!("parse {}: {e}", patch.display()))?;

            let summary =
                apply_patch_atomic(&mut project, &scene_patch).map_err(|e| e.to_string())?;
            let updated_json =
                serde_json::to_string_pretty(&project).map_err(|e| e.to_string())?;
            fs::write(&file, updated_json).map_err(|e| e.to_string())?;

            if let Some(hist_dir) = history {
                let store = VersionStore::new(hist_dir);
                let entry = store
                    .commit(&project, &scene_patch.description)
                    .map_err(|e| e.to_string())?;
                println!(
                    "applied patch ({}) -> committed v{:04}",
                    summary.join(", "),
                    entry.version
                );
            } else {
                println!("applied patch ({})", summary.join(", "));
            }
            Ok(())
        }
        Command::Asset { prompt, id, out } => {
            let asset = generate_svg_from_prompt(&prompt, &id);
            save_generated_svg(&asset, &out).map_err(|e| e.to_string())?;
            println!("generated {} SVG asset '{}' -> {}", asset.kind, asset.id, out.display());
            Ok(())
        }
        Command::AdaptStory {
            input,
            title,
            out,
            with_audio,
            stream_dir,
        } => {
            let story_text = fs::read_to_string(&input).map_err(|e| e.to_string())?;
            if let Some(parent) = out.parent() {
                if !parent.as_os_str().is_empty() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
            }
            let audio_dir = out.parent().map(|p| p.join("assets").join("story_audio"));
            let res = vectorfilm_ai::story_bible::adapt_written_story(
                &story_text,
                title.as_deref(),
                with_audio,
                audio_dir.as_deref(),
                "assets/story_audio",
            )
            .map_err(|e| e.to_string())?;
            let json = serde_json::to_string_pretty(&res.project).map_err(|e| e.to_string())?;
            fs::write(&out, json).map_err(|e| e.to_string())?;
            println!(
                "adapted story '{}' ({} chapters -> {} shots, {:.1}s, QA score: {}/100, auto-fixes: {}) -> {}",
                res.bible.title,
                res.bible.chapters.len(),
                res.project.shots.len(),
                res.project.duration,
                res.qa_report.final_score,
                res.qa_report.auto_fixes_applied,
                out.display()
            );
            if let Some(sdir) = stream_dir {
                let chunks = vectorfilm_export::export_streaming_web_bundle(
                    &res.project,
                    &sdir,
                    24.0,
                    10.0,
                )
                .map_err(|e| e.to_string())?;
                println!("packed streaming bundle ({chunks} chunks) -> {}", sdir.display());
            }
            Ok(())
        }
        Command::ExportVfpack { out } => {
            let pack = vectorfilm_core::vfpack::build_builtin_vfx_pack();
            pack.save_to_file(&out).map_err(|e| e.to_string())?;
            println!(
                "exported built-in .vfpack '{}' ({} symbols) -> {}",
                pack.id,
                pack.symbols.len(),
                out.display()
            );
            Ok(())
        }
        Command::PackStream {
            input,
            out_dir,
            fps,
            chunk_secs,
        } => {
            let raw = fs::read_to_string(&input).map_err(|e| e.to_string())?;
            let project: Project = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
            let chunks = vectorfilm_export::export_streaming_web_bundle(
                &project,
                &out_dir,
                fps,
                chunk_secs,
            )
            .map_err(|e| e.to_string())?;
            println!(
                "packed streaming vector bundle '{}' ({:.1}s -> {} chunks @ {}fps) -> {}",
                project.project,
                project.duration,
                chunks,
                fps,
                out_dir.display()
            );
            Ok(())
        }
        Command::ImportSvg {
            input,
            id,
            bottom_pivot,
            out,
        } => {
            let sym = vectorfilm_render::svg_import::import_svg_file_as_symbol(
                &input,
                &id,
                bottom_pivot,
            )
            .map_err(|e| e.to_string())?;
            if let Some(parent) = out.parent() {
                if !parent.as_os_str().is_empty() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
            }
            let json = serde_json::to_string_pretty(&sym).map_err(|e| e.to_string())?;
            fs::write(&out, json).map_err(|e| e.to_string())?;
            println!(
                "imported SVG '{}' -> native VectorSymbol '{}' ({} parts) -> {}",
                input.display(),
                sym.id,
                sym.parts.len(),
                out.display()
            );
            Ok(())
        }
        Command::RenderSvgPipe {
            width,
            height,
            threads,
            total,
        } => {
            let n_threads = if threads == 0 {
                std::thread::available_parallelism()
                    .map(|n| n.get())
                    .unwrap_or(8)
            } else {
                threads
            };
            vectorfilm_render::svg_pipe::run_svg_pipe_stdio(width, height, n_threads, total)?;
            Ok(())
        }
        Command::ImportSwf { input, out } => {
            #[cfg(not(feature = "plugin-swf"))]
            {
                let _ = (input, out);
                Err("SWF plugin is not enabled (rebuild with --features plugin-swf)".to_string())
            }
            #[cfg(feature = "plugin-swf")]
            {
                let (project, summary) = vectorfilm_plugin_swf::import_swf_file(&input)
                    .map_err(|e| e.to_string())?;
                validate_project(&project)?;
                if let Some(parent) = out.parent() {
                    if !parent.as_os_str().is_empty() {
                        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                    }
                }
                if !summary.extracted_audio.is_empty() {
                    let audio_dir = out.parent().unwrap_or(Path::new(".")).join("swf_audio");
                    fs::create_dir_all(&audio_dir).map_err(|e| e.to_string())?;
                    for a in &summary.extracted_audio {
                        fs::write(audio_dir.join(&a.filename), &a.bytes).map_err(|e| e.to_string())?;
                    }
                }
                if !summary.extracted_images.is_empty() {
                    let img_dir = out.parent().unwrap_or(Path::new(".")).join("swf_images");
                    fs::create_dir_all(&img_dir).map_err(|e| e.to_string())?;
                    for im in &summary.extracted_images {
                        fs::write(img_dir.join(&im.filename), &im.bytes).map_err(|e| e.to_string())?;
                    }
                }
                if !summary.extracted_videos.is_empty() {
                    let vid_dir = out.parent().unwrap_or(Path::new(".")).join("swf_video");
                    fs::create_dir_all(&vid_dir).map_err(|e| e.to_string())?;
                    for v in &summary.extracted_videos {
                        if let Some(bytes) = transcode_swf_flv_with_ffmpeg(&v.flv_bytes, v.has_alpha, None) {
                            fs::write(vid_dir.join(&v.filename), bytes).map_err(|e| e.to_string())?;
                        }
                    }
                }
                let json = serde_json::to_string_pretty(&project).map_err(|e| e.to_string())?;
                fs::write(&out, json).map_err(|e| e.to_string())?;
                println!(
                    "imported SWF v{} ({}) '{}' -> {}x{} @ {:.1}fps, {} frames, {} shapes, {} morphs, {} buttons, {} texts, {} sprites, {} sounds, {} actions, {} layers -> {}",
                    summary.version,
                    if summary.compressed { "CWS" } else { "FWS" },
                    input.display(),
                    summary.width,
                    summary.height,
                    summary.fps,
                    summary.frame_count,
                    summary.shape_count,
                    summary.morph_count,
                    summary.button_count,
                    summary.text_count,
                    summary.sprite_count,
                    summary.sound_count,
                    summary.action_count,
                    summary.main_layer_count,
                    out.display()
                );
                Ok(())
            }
        }
        Command::TraceImage {
            input,
            id,
            colors,
            chroma_key,
            tolerance,
            bottom_pivot,
            max_dim,
            simplify,
            min_area,
            target_height,
            canvas_cover,
            cutout,
            out,
        } => {
            let mut opts = vectorfilm_render::trace_image::TraceOptions::default();
            opts.max_colors = colors.clamp(2, 96);
            opts.chroma_key_bg = chroma_key;
            opts.chroma_tolerance = tolerance;
            opts.pivot_bottom_center = bottom_pivot;
            opts.max_dimension = max_dim.clamp(64, 1440);
            opts.simplify_epsilon = simplify.clamp(0.25, 4.0);
            opts.min_region_area = min_area.max(2);
            opts.target_height = target_height;
            opts.cutout = cutout;
            if let Some(ref raw_cov) = canvas_cover {
                let parts: Vec<&str> = raw_cov.split(|c| c == 'x' || c == 'X' || c == ',').collect();
                if parts.len() == 2 {
                    if let (Ok(cw), Ok(ch)) = (parts[0].trim().parse::<f32>(), parts[1].trim().parse::<f32>()) {
                        if cw > 16.0 && ch > 16.0 {
                            opts.target_canvas_cover = Some([cw, ch]);
                        }
                    }
                }
            }
            let sym = vectorfilm_render::trace_image::trace_png_file_as_symbol(&input, &id, &opts)
                .map_err(|e| e.to_string())?;
            if let Some(parent) = out.parent() {
                if !parent.as_os_str().is_empty() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
            }
            let json = serde_json::to_string_pretty(&sym).map_err(|e| e.to_string())?;
            fs::write(&out, json).map_err(|e| e.to_string())?;
            println!(
                "traced PNG '{}' -> pure-vector VectorSymbol '{}' ({} color regions) -> {}",
                input.display(),
                sym.id,
                sym.parts.len(),
                out.display()
            );
            Ok(())
        }
        Command::Create {
            prompt,
            out,
            with_audio,
            trace_png,
            trace_pose_sheet,
            trace_rival,
            trace_bg,
            duration,
            contact_sheet,
            backend,
        } => {
            let mut opts = vectorfilm_ai::create_pipeline::CreateFilmOptions::new(&prompt);
            opts.with_audio = with_audio;
            opts.duration_hint = duration;
            if let Some(parent) = out.parent() {
                if !parent.as_os_str().is_empty() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                opts.audio_dir = Some(parent.join("assets").join("story_audio"));
            }
            if let Some(sheet_png) = trace_pose_sheet {
                let mut t_opts = vectorfilm_render::trace_image::TraceOptions::default();
                t_opts.chroma_key_bg = true;
                t_opts.pivot_bottom_center = true;
                t_opts.max_colors = 16;
                t_opts.target_height = Some(285.0);
                opts.lead_poses = vectorfilm_render::trace_image::trace_pose_sheet_png(
                    &sheet_png, "hero_sheet", 2, 2, &t_opts,
                )
                .map_err(|e| e.to_string())?;
            }
            if let Some(bg_png) = trace_bg {
                let mut bg_opts = vectorfilm_render::trace_image::TraceOptions::default();
                bg_opts.chroma_key_bg = false;
                bg_opts.max_colors = 26;
                bg_opts.max_dimension = 340;
                bg_opts.min_region_area = 10;
                bg_opts.simplify_epsilon = 1.1;
                bg_opts.target_canvas_cover = Some([1280.0, 720.0]);
                let bg_sym = vectorfilm_render::trace_image::trace_png_file_as_symbol(
                    &bg_png, "traced_bg", &bg_opts,
                )
                .map_err(|e| e.to_string())?;
                opts.custom_bg_symbol = Some(bg_sym);
            }
            for (slot_id, maybe_png) in [("custom_lead", trace_png), ("custom_rival", trace_rival)] {
                if let Some(png_path) = maybe_png {
                    let mut t_opts = vectorfilm_render::trace_image::TraceOptions::default();
                    t_opts.chroma_key_bg = true;
                    t_opts.pivot_bottom_center = true;
                    t_opts.max_colors = 16;
                    t_opts.target_height = Some(285.0);
                    let sym = vectorfilm_render::trace_image::trace_png_file_as_symbol(
                        &png_path, slot_id, &t_opts,
                    )
                    .map_err(|e| e.to_string())?;
                    opts.custom_symbols.push(sym);
                }
            }

            let res = vectorfilm_ai::create_pipeline::create_film_from_prompt(&opts)
                .map_err(|e| e.to_string())?;
            let json = serde_json::to_string_pretty(&res.project).map_err(|e| e.to_string())?;
            fs::write(&out, json).map_err(|e| e.to_string())?;

            println!(
                "created {:?} 2.5D film '{}' -> {} ({} shots, {:.1}s, VFX: {:?}, audio: {} files, critic score: {}/100)",
                res.genre,
                res.screenplay.title,
                out.display(),
                res.project.shots.len(),
                res.project.duration,
                res.vfx_bound,
                res.generated_audio.len(),
                res.critic_score
            );

            if let Some(sheet_path) = contact_sheet {
                let base_dir = out.parent().unwrap_or_else(|| Path::new("."));
                let rb = if backend.eq_ignore_ascii_case("cpu") {
                    RenderBackend::Cpu
                } else {
                    RenderBackend::Gpu
                };
                let mut renderer = create_renderer(rb, base_dir)?;
                let times: Vec<f32> = res
                    .project
                    .shots
                    .iter()
                    .map(|s| s.start + s.duration * 0.5)
                    .collect();
                let cols = if times.len() >= 10 {
                    4
                } else if times.len() >= 5 {
                    3
                } else {
                    2
                };
                let cell = if cols == 4 { (340, 192) } else { (440, 248) };
                renderer
                    .render_contact_sheet_png(&res.project, &times, cols, cell, &sheet_path)
                    .map_err(|e| e.to_string())?;
                println!(
                    "rendered {}x keyframe contact sheet ({}) -> {}",
                    times.len(),
                    renderer.backend_name(),
                    sheet_path.display()
                );
                if let Ok(Some(vlm_feedback)) =
                    vectorfilm_ai::create_pipeline::critique_contact_sheet_with_vlm(
                        &sheet_path,
                        &prompt,
                    )
                {
                    println!("VLM Director Critique:\n{vlm_feedback}");
                }
            }
            Ok(())
        }
        Command::Story {
            screenplay,
            out,
            with_audio,
        } => {
            let sp = if let Some(sp_path) = screenplay {
                let raw = fs::read_to_string(&sp_path)
                    .map_err(|e| format!("read {}: {e}", sp_path.display()))?;
                serde_json::from_str::<vectorfilm_ai::screenplay::Screenplay>(&raw)
                    .map_err(|e| format!("parse {}: {e}", sp_path.display()))?
            } else {
                vectorfilm_ai::screenplay::build_snow_white_3act_screenplay()
            };
            let mut project = vectorfilm_ai::screenplay::compile_screenplay_to_project(&sp);
            if let Some(parent) = out.parent() {
                if !parent.as_os_str().is_empty() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
            }
            if with_audio {
                let base_dir = out.parent().unwrap_or_else(|| Path::new("."));
                let audio_sub = "assets/story_audio";
                let wavs = vectorfilm_ai::audio_gen::attach_story_audio(
                    &sp,
                    &mut project,
                    &base_dir.join(audio_sub),
                    audio_sub,
                )
                .map_err(|e| e.to_string())?;
                println!("  [audio] synthesized {} WAV track(s) (BGM + spoken TTS)", wavs.len());
            }
            validate_project(&project)?;
            let json = serde_json::to_string_pretty(&project).map_err(|e| e.to_string())?;
            fs::write(&out, json).map_err(|e| e.to_string())?;
            println!(
                "compiled pure-vector 2.5D story '{}' ({} shots, {:.1}s, {} audio tracks) -> {}",
                sp.title,
                project.shots.len(),
                project.duration,
                project.audio.len(),
                out.display()
            );
            Ok(())
        }
        Command::Direct {
            prompt,
            assets_dir,
            asset_prefix,
            duration,
            out,
        } => {
            let report = direct_film(&prompt, &assets_dir, &asset_prefix, duration)
                .map_err(|e| e.to_string())?;
            if let Some(parent) = out.parent() {
                if !parent.as_os_str().is_empty() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
            }
            let json = serde_json::to_string_pretty(&report.project)
                .map_err(|e| e.to_string())?;
            fs::write(&out, json).map_err(|e| e.to_string())?;
            for stage in &report.stages_completed {
                println!("  [director] {stage}");
            }
            println!("directed film -> {}", out.display());
            Ok(())
        }
        Command::SliceSheet {
            sheet,
            parts,
            auto,
            out_dir,
        } => {
            let names: Vec<&str> = parts
                .split(',')
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .collect();
            if names.is_empty() {
                return Err("provide at least one part name via --parts".to_string());
            }
            let src = vectorfilm_render::resvg::tiny_skia::Pixmap::load_png(&sheet)
                .map_err(|e| format!("load png {}: {e}", sheet.display()))?;
            fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
            let w = src.width() as usize;
            let h = src.height() as usize;
            let data = src.data();

            // Key entire sheet first
            let mut full_keyed = vec![0u8; w * h * 4];
            for i in 0..(w * h) {
                let sidx = i * 4;
                let r = data[sidx] as i32;
                let g = data[sidx + 1] as i32;
                let b = data[sidx + 2] as i32;
                let a = data[sidx + 3] as i32;
                let rb_max = r.max(b);
                let diff = g - rb_max;
                let (nr, ng, nb, na) = if a < 10 || (diff > 55 && g > 110) {
                    (0u8, 0u8, 0u8, 0u8)
                } else if diff > 20 && g > 90 {
                    let alpha = ((55 - diff) * 255 / 35).clamp(0, 255) as u8;
                    let ng = g.min(rb_max + 15).clamp(0, 255) as u8;
                    (r as u8, ng, b as u8, alpha)
                } else {
                    (r as u8, g as u8, b as u8, a as u8)
                };
                full_keyed[sidx] = nr;
                full_keyed[sidx + 1] = ng;
                full_keyed[sidx + 2] = nb;
                full_keyed[sidx + 3] = na;
            }

            let boxes: Vec<(usize, usize, usize, usize)> = if auto {
                // Connected-component bounding boxes sorted left-to-right
                let mut vis = vec![false; w * h];
                let mut comps: Vec<(usize, usize, usize, usize, usize)> = Vec::new();
                let mut stack = Vec::new();
                for y in 0..h {
                    for x in 0..w {
                        let idx = y * w + x;
                        if vis[idx] || full_keyed[idx * 4 + 3] <= 20 {
                            continue;
                        }
                        vis[idx] = true;
                        stack.push((x, y));
                        let (mut bx0, mut by0, mut bx1, mut by1, mut cnt) = (x, y, x, y, 0usize);
                        while let Some((cx, cy)) = stack.pop() {
                            cnt += 1;
                            bx0 = bx0.min(cx);
                            by0 = by0.min(cy);
                            bx1 = bx1.max(cx);
                            by1 = by1.max(cy);
                            for (dx, dy) in [(1isize, 0), (-1, 0), (0, 1), (0, -1)] {
                                let nx = cx as isize + dx;
                                let ny = cy as isize + dy;
                                if nx >= 0 && nx < w as isize && ny >= 0 && ny < h as isize {
                                    let ni = ny as usize * w + nx as usize;
                                    if !vis[ni] && full_keyed[ni * 4 + 3] > 20 {
                                        vis[ni] = true;
                                        stack.push((nx as usize, ny as usize));
                                    }
                                }
                            }
                        }
                        if cnt >= 120 {
                            comps.push((bx0, by0, bx1, by1, cnt));
                        }
                    }
                }
                comps.sort_by(|a, b| b.4.cmp(&a.4));
                comps.truncate(names.len());
                comps.sort_by_key(|c| c.0);
                comps.into_iter().map(|(x0, y0, x1, y1, _)| (x0, y0, x1, y1)).collect()
            } else {
                let col_w = (w / names.len()).max(1);
                (0..names.len())
                    .filter_map(|idx| {
                        let x0 = idx * col_w;
                        let x1 = if idx + 1 == names.len() { w } else { (idx + 1) * col_w };
                        let (mut bx0, mut by0, mut bx1, mut by1) = (x1, h, x0, 0usize);
                        for y in 0..h {
                            for x in x0..x1 {
                                if full_keyed[(y * w + x) * 4 + 3] > 20 {
                                    bx0 = bx0.min(x);
                                    by0 = by0.min(y);
                                    bx1 = bx1.max(x);
                                    by1 = by1.max(y);
                                }
                            }
                        }
                        if bx0 <= bx1 && by0 <= by1 { Some((bx0, by0, bx1, by1)) } else { None }
                    })
                    .collect()
            };

            for (name, (bx0, by0, bx1, by1)) in names.iter().zip(boxes.into_iter()) {
                let tw = (bx1 - bx0 + 1) as u32;
                let th = (by1 - by0 + 1) as u32;
                if let Some(mut out_pm) = vectorfilm_render::resvg::tiny_skia::Pixmap::new(tw, th) {
                    let dst = out_pm.data_mut();
                    for yy in 0..th as usize {
                        for xx in 0..tw as usize {
                            let src_i = ((by0 + yy) * w + (bx0 + xx)) * 4;
                            let dst_i = (yy * tw as usize + xx) * 4;
                            dst[dst_i..dst_i + 4].copy_from_slice(&full_keyed[src_i..src_i + 4]);
                        }
                    }
                    let out_path = out_dir.join(format!("{name}.png"));
                    out_pm.save_png(&out_path).map_err(|e| e.to_string())?;
                    println!("sliced '{}' ({tw}x{th}) -> {}", name, out_path.display());
                }
            }
            Ok(())
        }
        Command::Critic { file, fix, backend } => {
            let mut project = read_project(&file)?;
            validate_project(&project)?;
            let mut report = vectorfilm_ai::critic::critique_and_repair_project(&mut project, fix);
            if fix && report.auto_fixes_applied > 0 {
                let updated = serde_json::to_string_pretty(&project).map_err(|e| e.to_string())?;
                fs::write(&file, updated).map_err(|e| e.to_string())?;
            }
            let base_dir = project_base_dir(&file);
            let mut renderer = create_renderer(backend, base_dir)?;
            for shot in &project.shots {
                let mid = shot.start + shot.duration * 0.5;
                let scene = project.evaluate_at(mid);
                if let Ok(pm) = renderer.render_scene(&scene, Some((320, 180))) {
                    report
                        .issues
                        .extend(vectorfilm_ai::critic::critique_rendered_frame(&shot.id, pm.data()));
                }
            }
            println!(
                "visual critic score: {}/100 ({} issues, {} auto-fixed)",
                report.score,
                report.issues.len(),
                report.auto_fixes_applied
            );
            for issue in &report.issues {
                println!(
                    "  [{:?}] {} ({}): {}",
                    issue.severity,
                    issue.shot_id,
                    issue.layer_id.as_deref().unwrap_or("frame"),
                    issue.message
                );
            }
            Ok(())
        }
        Command::Plugins => {
            println!(
                "{}",
                serde_json::to_string_pretty(&plugins::list_plugins_json())
                    .map_err(|e| e.to_string())?
            );
            Ok(())
        }
        Command::Import { input, out, format } => {
            let report = plugins::import_via_plugin(&input, &out, format.as_deref())?;
            println!(
                "{}",
                serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        Command::Draw { port } => {
            #[cfg(feature = "plugin-editor")]
            {
                use std::io::{Read, Write};
                let addr = format!("127.0.0.1:{port}");
                let listener = std::net::TcpListener::bind(&addr)
                    .map_err(|e| format!("bind {addr}: {e}"))?;
                println!("VectorFilm Draw (CorelDRAW-style Editor) listening on http://{addr}");
                for stream in listener.incoming().flatten() {
                    let mut stream = stream;
                    let mut buf = [0u8; 2048];
                    let n = stream.read(&mut buf).unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let path = req.split_whitespace().nth(1).unwrap_or("/");
                    let (ct, body) = if path.ends_with("editor-app.js") {
                        ("application/javascript; charset=utf-8", vectorfilm_plugin_editor::EDITOR_WEB_JS)
                    } else {
                        ("text/html; charset=utf-8", vectorfilm_plugin_editor::EDITOR_WEB_HTML)
                    };
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(resp.as_bytes());
                    let _ = stream.write_all(body.as_bytes());
                }
                Ok(())
            }
            #[cfg(not(feature = "plugin-editor"))]
            {
                let _ = port;
                Err("editor plugin not enabled (rebuild with --features plugin-editor)".to_string())
            }
        }
        Command::Mcp => mcp::serve_stdio(),
    }
}

fn next_tmp_id() -> u64 {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    ts.wrapping_mul(100_000).wrapping_add(SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
}

/// Transcodes all extracted SWF audio (WAV->MP3), bitmaps (PNG/JPG->WebP), and video (FLV->MP4/WebM)
/// concurrently across CPU cores (up to 8 parallel workers) for 5x-10x faster batch conversion.
#[cfg(feature = "plugin-swf")]
pub(crate) fn transcode_swf_media_parallel(
    audios: &[vectorfilm_plugin_swf::SwfExtractedAudio],
    images: &[vectorfilm_plugin_swf::SwfExtractedImage],
    videos: &[vectorfilm_plugin_swf::SwfExtractedVideo],
    custom_ffmpeg: Option<&Path>,
) -> std::collections::HashMap<String, (String, Vec<u8>)> {
    enum Job<'a> {
        Audio(&'a vectorfilm_plugin_swf::SwfExtractedAudio),
        Image(&'a vectorfilm_plugin_swf::SwfExtractedImage),
        Video(&'a vectorfilm_plugin_swf::SwfExtractedVideo),
    }

    let mut jobs: Vec<Job<'_>> = Vec::with_capacity(audios.len() + images.len() + videos.len());
    for a in audios {
        jobs.push(Job::Audio(a));
    }
    for im in images {
        jobs.push(Job::Image(im));
    }
    for v in videos {
        jobs.push(Job::Video(v));
    }
    if jobs.is_empty() {
        return std::collections::HashMap::new();
    }

    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(1, 8)
        .min(jobs.len());
    let cursor = std::sync::atomic::AtomicUsize::new(0);
    let out_map = std::sync::Mutex::new(std::collections::HashMap::with_capacity(jobs.len()));

    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| loop {
                let idx = cursor.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if idx >= jobs.len() {
                    break;
                }
                let item = match jobs[idx] {
                    Job::Audio(a) => {
                        let key = format!("swf_audio/{}", a.filename);
                        let (mime, bytes) = if a.filename.ends_with(".wav") && a.bytes.len() > 2048 {
                            optimize_wav_to_mp3(&a.bytes, custom_ffmpeg)
                        } else if a.filename.ends_with(".wav") {
                            ("audio/wav".to_string(), a.bytes.clone())
                        } else {
                            ("audio/mpeg".to_string(), a.bytes.clone())
                        };
                        Some((key, (mime, bytes)))
                    }
                    Job::Image(im) => {
                        let key = format!("swf_images/{}", im.filename);
                        let ext_str = Path::new(&im.filename)
                            .extension()
                            .and_then(|e| e.to_str())
                            .unwrap_or("png");
                        // Skip ffmpeg spawn overhead on tiny < 1.5KB icons
                        let (mime, bytes) = if im.bytes.len() < 1536 {
                            let m = match ext_str.to_ascii_lowercase().as_str() {
                                "png" => "image/png",
                                "gif" => "image/gif",
                                "webp" => "image/webp",
                                _ => "image/jpeg",
                            };
                            (m.to_string(), im.bytes.clone())
                        } else {
                            optimize_image_to_webp(&im.bytes, ext_str, custom_ffmpeg)
                        };
                        Some((key, (mime, bytes)))
                    }
                    Job::Video(v) => transcode_swf_flv_with_ffmpeg(&v.flv_bytes, v.has_alpha, custom_ffmpeg)
                        .map(|bytes| {
                            let mime = if v.has_alpha { "video/webm" } else { "video/mp4" };
                            (format!("swf_video/{}", v.filename), (mime.to_string(), bytes))
                        }),
                };
                if let Some((k, val)) = item {
                    if let Ok(mut g) = out_map.lock() {
                        g.insert(k, val);
                    }
                }
            });
        }
    });

    out_map.into_inner().unwrap_or_default()
}

pub(crate) fn transcode_swf_flv_with_ffmpeg(
    flv_bytes: &[u8],
    has_alpha: bool,
    custom_ffmpeg: Option<&Path>,
) -> Option<Vec<u8>> {
    let stamp = next_tmp_id();
    let tmp_dir = std::env::temp_dir();
    let in_flv = tmp_dir.join(format!("vf_swf_vid_{stamp}.flv"));
    let out_ext = if has_alpha { "webm" } else { "mp4" };
    let out_path = tmp_dir.join(format!("vf_swf_vid_{stamp}.{out_ext}"));
    if fs::write(&in_flv, flv_bytes).is_err() {
        return None;
    }
    let bin = custom_ffmpeg
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("ffmpeg"));
    let mut cmd = std::process::Command::new(bin);
    cmd.arg("-y").arg("-v").arg("error").arg("-f").arg("flv").arg("-i").arg(&in_flv).arg("-an");
    if has_alpha {
        cmd.args(["-c:v", "libvpx-vp9", "-pix_fmt", "yuva420p", "-b:v", "1M"]);
    } else {
        cmd.args(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-movflags", "+faststart", "-crf", "23"]);
    }
    cmd.arg(&out_path);
    let ok = cmd.status().map(|s| s.success()).unwrap_or(false);
    let res = if ok { fs::read(&out_path).ok() } else { None };
    let _ = fs::remove_file(&in_flv);
    let _ = fs::remove_file(&out_path);
    res
}

fn optimize_image_to_webp(
    bytes: &[u8],
    orig_ext: &str,
    custom_ffmpeg: Option<&Path>,
) -> (String, Vec<u8>) {
    let orig_mime = match orig_ext.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => return ("image/webp".to_string(), bytes.to_vec()),
        _ => "image/jpeg",
    };
    let stamp = next_tmp_id();
    let tmp_dir = std::env::temp_dir();
    let in_path = tmp_dir.join(format!("vf_img_{stamp}.{orig_ext}"));
    let out_path = tmp_dir.join(format!("vf_img_{stamp}.webp"));
    if fs::write(&in_path, bytes).is_err() {
        return (orig_mime.to_string(), bytes.to_vec());
    }
    let bin = custom_ffmpeg
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("ffmpeg"));
    let ok = std::process::Command::new(bin)
        .args(["-y", "-v", "error", "-i"])
        .arg(&in_path)
        .args(["-c:v", "libwebp", "-quality", "82", "-compression_level", "5"])
        .arg(&out_path)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let result = if ok {
        match fs::read(&out_path) {
            Ok(webp) if !webp.is_empty() && webp.len() < bytes.len() => {
                ("image/webp".to_string(), webp)
            }
            _ => (orig_mime.to_string(), bytes.to_vec()),
        }
    } else {
        (orig_mime.to_string(), bytes.to_vec())
    };
    let _ = fs::remove_file(&in_path);
    let _ = fs::remove_file(&out_path);
    result
}

fn optimize_wav_to_mp3(bytes: &[u8], custom_ffmpeg: Option<&Path>) -> (String, Vec<u8>) {
    let stamp = next_tmp_id();
    let tmp_dir = std::env::temp_dir();
    let in_path = tmp_dir.join(format!("vf_aud_{stamp}.wav"));
    let out_path = tmp_dir.join(format!("vf_aud_{stamp}.mp3"));
    if fs::write(&in_path, bytes).is_err() {
        return ("audio/wav".to_string(), bytes.to_vec());
    }
    let bin = custom_ffmpeg
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("ffmpeg"));
    let ok = std::process::Command::new(bin)
        .args(["-y", "-v", "error", "-i"])
        .arg(&in_path)
        .args(["-c:a", "libmp3lame", "-q:a", "5"])
        .arg(&out_path)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let result = if ok {
        match fs::read(&out_path) {
            Ok(mp3) if !mp3.is_empty() && mp3.len() < bytes.len() => {
                ("audio/mpeg".to_string(), mp3)
            }
            _ => ("audio/wav".to_string(), bytes.to_vec()),
        }
    } else {
        ("audio/wav".to_string(), bytes.to_vec())
    };
    let _ = fs::remove_file(&in_path);
    let _ = fs::remove_file(&out_path);
    result
}
