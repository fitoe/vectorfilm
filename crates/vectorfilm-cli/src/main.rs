use clap::{Parser, Subcommand, ValueEnum};
use std::{
    fs,
    path::{Path, PathBuf},
};

mod mcp;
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
use vectorfilm_export::{export_gif, export_lottie, export_video_ffmpeg, export_web_bundle};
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
    /// Slice a green-screen (#00FF00) sprite sheet PNG into tight-cropped transparent part PNGs.
    SliceSheet {
        sheet: PathBuf,
        /// Comma-separated output part names from left to right (e.g. "sw_head_hd,sw_torso_hd,apple_hd").
        #[arg(long)]
        parts: String,
        #[arg(long, default_value = "examples/assets")]
        out_dir: PathBuf,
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
            let project = read_project(&file)?;
            validate_project(&project)?;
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

            let frame_count = if ext == "gif" {
                export_gif(&project, renderer.as_mut(), fps, &out, override_size)
                    .map_err(|e| e.to_string())?
            } else if ext == "json" {
                export_lottie(&project, fps, &out).map_err(|e| e.to_string())?
            } else if ext == "html" {
                export_web_bundle(&project, project_base_dir(&file), fps, &out)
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
            let project = read_project(&file)?;
            validate_project(&project)?;
            let override_size = match (width, height) {
                (Some(w), Some(h)) => Some((w, h)),
                (Some(w), None) => Some((w, project.canvas.height)),
                (None, Some(h)) => Some((project.canvas.width, h)),
                (None, None) => None,
            };
            let base = project_base_dir(&file);
            let mut renderer = create_renderer(backend, base)?;
            serve_preview(
                &project,
                Some(&file),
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
            let col_w = (w / names.len()).max(1);
            let data = src.data();

            for (idx, name) in names.iter().enumerate() {
                let x0 = idx * col_w;
                let x1 = if idx + 1 == names.len() { w } else { (idx + 1) * col_w };
                let mut min_x = x1;
                let mut min_y = h;
                let mut max_x = x0;
                let mut max_y = 0usize;
                let cw = x1 - x0;
                let mut keyed = vec![0u8; cw * h * 4];

                for y in 0..h {
                    for x in x0..x1 {
                        let sidx = (y * w + x) * 4;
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
                        let didx = (y * cw + (x - x0)) * 4;
                        keyed[didx] = nr;
                        keyed[didx + 1] = ng;
                        keyed[didx + 2] = nb;
                        keyed[didx + 3] = na;
                        if na > 20 {
                            min_x = min_x.min(x);
                            min_y = min_y.min(y);
                            max_x = max_x.max(x);
                            max_y = max_y.max(y);
                        }
                    }
                }
                if min_x <= max_x && min_y <= max_y {
                    let tw = (max_x - min_x + 1) as u32;
                    let th = (max_y - min_y + 1) as u32;
                    if let Some(mut out_pm) =
                        vectorfilm_render::resvg::tiny_skia::Pixmap::new(tw, th)
                    {
                        let dst = out_pm.data_mut();
                        for yy in 0..th as usize {
                            for xx in 0..tw as usize {
                                let src_i = ((min_y + yy) * cw + (min_x - x0 + xx)) * 4;
                                let dst_i = (yy * tw as usize + xx) * 4;
                                dst[dst_i..dst_i + 4].copy_from_slice(&keyed[src_i..src_i + 4]);
                            }
                        }
                        let out_path = out_dir.join(format!("{name}.png"));
                        out_pm.save_png(&out_path).map_err(|e| e.to_string())?;
                        println!("sliced '{}' ({tw}x{th}) -> {}", name, out_path.display());
                    }
                }
            }
            Ok(())
        }
        Command::Mcp => mcp::serve_stdio(),
    }
}
