use serde_json::{json, Value};
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use vectorfilm_ai::patch::{apply_patch_atomic, ScenePatch, VersionStore};
use vectorfilm_ai::{
    compile_with_repair,
    director::direct_film,
    discover_svg_assets, scene_dsl_contract,
    svg_gen::{generate_rigged_character, generate_svg_from_prompt, save_generated_svg},
    IntentRequest, RuleBasedPlanner,
};
use vectorfilm_core::Project;
use vectorfilm_export::{
    export_gif, export_lottie, export_vf_with_media, export_video_ffmpeg,
    export_web_bundle_json, inline_media_into_json,
};
use vectorfilm_render::gpu::WgpuRenderer;
use vectorfilm_render::{ResvgRenderer, VectorRenderer};

pub fn serve_stdio() -> Result<(), String> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();

    for line in stdin.lock().lines() {
        let line = line.map_err(|e| format!("mcp stdin read error: {e}"))?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                let err_resp = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": format!("Parse error: {e}") }
                });
                writeln!(out, "{err_resp}").map_err(|e| e.to_string())?;
                out.flush().map_err(|e| e.to_string())?;
                continue;
            }
        };

        if let Some(resp) = handle_request(&req) {
            writeln!(out, "{resp}").map_err(|e| e.to_string())?;
            out.flush().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub fn handle_request(req: &Value) -> Option<Value> {
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

    // JSON-RPC notifications have no id and expect no response.
    let id = id?;

    let response = match method {
        "initialize" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "protocolVersion": "2024-11-05",
                "capabilities": { "tools": {} },
                "serverInfo": {
                    "name": "vectorfilm-mcp",
                    "version": env!("CARGO_PKG_VERSION")
                }
            }
        }),
        "ping" => json!({ "jsonrpc": "2.0", "id": id, "result": {} }),
        "tools/list" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": { "tools": tool_definitions() }
        }),
        "tools/call" => {
            let name = params.get("name").and_then(|n| n.as_str()).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            match call_tool(name, &args) {
                Ok(text) => json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "content": [{ "type": "text", "text": text }],
                        "isError": false
                    }
                }),
                Err(err) => json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "content": [{ "type": "text", "text": err }],
                        "isError": true
                    }
                }),
            }
        }
        _ => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32601, "message": format!("Method not found: {method}") }
        }),
    };

    Some(response)
}

fn tool_definitions() -> Value {
    json!([
        {
            "name": "vectorfilm_schema",
            "description": "Return the VectorFilm scene DSL v0 contract, validation rules, and patch operations.",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        },
        {
            "name": "vectorfilm_validate",
            "description": "Validate a VectorFilm scene JSON file and optionally verify asset file existence.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "file": { "type": "string" },
                    "check_assets": { "type": "boolean" }
                },
                "required": ["file"]
            }
        },
        {
            "name": "vectorfilm_plan",
            "description": "Plan a validated VectorFilm scene JSON from a natural language prompt and local SVG assets.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "prompt": { "type": "string" },
                    "assets_dir": { "type": "string" },
                    "asset_prefix": { "type": "string" },
                    "duration": { "type": "number" },
                    "out": { "type": "string" }
                },
                "required": ["prompt"]
            }
        },
        {
            "name": "vectorfilm_patch",
            "description": "Atomically apply a structured ScenePatch to a project JSON file and optionally commit a version snapshot.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "file": { "type": "string" },
                    "patch": { "type": "object" },
                    "history_dir": { "type": "string" }
                },
                "required": ["file", "patch"]
            }
        },
        {
            "name": "vectorfilm_render",
            "description": "Render a single PNG frame (when time is set) or export an animated GIF using CPU or GPU backend.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "file": { "type": "string" },
                    "out": { "type": "string" },
                    "time": { "type": "number" },
                    "fps": { "type": "number" },
                    "backend": { "type": "string", "enum": ["cpu", "gpu"] }
                },
                "required": ["file", "out"]
            }
        },
        {
            "name": "vectorfilm_generate_asset",
            "description": "Generate an SVG asset (or multi-part rigged character when rigged=true) from a prompt and save to disk.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "prompt": { "type": "string" },
                    "id": { "type": "string" },
                    "out_dir": { "type": "string" },
                    "rigged": { "type": "boolean" },
                    "duration": { "type": "number" }
                },
                "required": ["prompt", "id", "out_dir"]
            }
        },
        {
            "name": "vectorfilm_direct",
            "description": "Run the 4-stage AI Director Pipeline (Storyboard -> Art -> Animate with Anchors & Behaviors -> Critic) from a single sentence.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "prompt": { "type": "string" },
                    "assets_dir": { "type": "string" },
                    "asset_prefix": { "type": "string" },
                    "duration": { "type": "number" },
                    "out": { "type": "string" }
                },
                "required": ["prompt", "out"]
            }
        },
        {
            "name": "vectorfilm_story",
            "description": "Compile a structured multi-act Screenplay/Storyboard JSON (with locations, moods, 2.5D shot_type, actors, dialogue) into a 100% pure-vector Flash 2.5D film.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "screenplay": { "type": "object" },
                    "out": { "type": "string" },
                    "with_audio": { "type": "boolean" }
                },
                "required": ["out"]
            }
        },
        {
            "name": "vectorfilm_import_svg",
            "description": "Import an external high-precision SVG file (Figma/Illustrator/AI art) into a native deformable VectorSymbol JSON.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string" },
                    "id": { "type": "string" },
                    "bottom_pivot": { "type": "boolean" },
                    "out": { "type": "string" }
                },
                "required": ["input", "out"]
            }
        },
        {
            "name": "vectorfilm_trace_image",
            "description": "Trace a raster PNG image into a 100% pure-vector deformable VectorSymbol JSON (K-means color clustering, EvenOdd holes, RDP simplification, smooth cubic Bézier fitting, optional chroma-key background removal).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string" },
                    "id": { "type": "string" },
                    "colors": { "type": "integer" },
                    "chroma_key": { "type": "boolean" },
                    "bottom_pivot": { "type": "boolean" },
                    "out": { "type": "string" }
                },
                "required": ["input", "out"]
            }
        },
        {
            "name": "vectorfilm_create",
            "description": "End-to-end 4-stage one-sentence AI Director: turns a single sentence into a complete 2.5D pure-vector film with genre-matched multiplane sets, Disney-12-principles acting, semantic VFX (Rain/Snow/Water/GodRays/CameraShake), optional multi-voice TTS + Foley SFX + Audio-Driven Lip-Sync, and optional GPU Contact Sheet + VLM critic.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "prompt": { "type": "string" },
                    "out": { "type": "string" },
                    "with_audio": { "type": "boolean" },
                    "duration": { "type": "number" },
                    "trace_png": { "type": "string" },
                    "contact_sheet": { "type": "string" }
                },
                "required": ["prompt", "out"]
            }
        },
        {
            "name": "vectorfilm_adapt_story",
            "description": "Adapt a full multi-paragraph written story into a complete commercial-structured 2.5D pure-vector film with persistent Story Bible, Opening/Closing Title Cards, mounted .vfpack VFX, optional adaptive BGM + Auto-Ducking master mix, and automated Visual QA.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "story_text": { "type": "string" },
                    "title": { "type": "string" },
                    "out": { "type": "string" },
                    "with_audio": { "type": "boolean" }
                },
                "required": ["story_text", "out"]
            }
        },
        {
            "name": "vectorfilm_import_swf",
            "description": "Losslessly import an Adobe Flash .swf file (FWS/CWS/ZWS) into a VectorFilm scene JSON (with shapes, morphs, sprites, filters, masks, buttons, GlyphRun fonts, audio, bitmaps, and embedded FLV/VP6 video).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string", "description": "Path to source .swf file" },
                    "out": { "type": "string", "description": "Output .json scene path" }
                },
                "required": ["input", "out"]
            }
        },
        {
            "name": "vectorfilm_export",
            "description": "Export a VectorFilm scene .json (or directly convert a .swf in 1 step with multi-core parallel WebP/MP3/video transcoding) to VF02 binary (.vf), standalone 60fps HTML5 (.html), pure-Rust CWS SWF v10 (.swf), Lottie (.json), GIF (.gif), or MP4/WebM.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "file": { "type": "string", "description": "Input .json scene or .swf file" },
                    "out": { "type": "string", "description": "Output file (.vf, .html, .swf, .json, .gif, .mp4, .webm)" },
                    "fps": { "type": "number", "description": "Target frame rate (default 24)" },
                    "backend": { "type": "string", "enum": ["cpu", "gpu"] }
                },
                "required": ["file", "out"]
            }
        },
        {
            "name": "vectorfilm_plugins",
            "description": "List all enabled FormatPlugin extensions registered in this VectorFilm runtime (swf, lottie, spine, svga, psd, subtitle, figma).",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        },
        {
            "name": "vectorfilm_import",
            "description": "Import any supported format file (.swf, .lottie.json, .spine.json, .svga, .psd, .srt, .ass, .figma.json) into a native VectorFilm scene JSON via FormatRegistry.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "type": "string", "description": "Path to source file" },
                    "out": { "type": "string", "description": "Output .json scene path" },
                    "format": { "type": "string", "description": "Optional explicit plugin id (e.g. lottie, spine, svga, psd, subtitle, figma, swf)" }
                },
                "required": ["input", "out"]
            }
        }
    ])
}

fn call_tool(name: &str, args: &Value) -> Result<String, String> {
    match name {
        "vectorfilm_schema" => serde_json::to_string_pretty(&scene_dsl_contract())
            .map_err(|e| e.to_string()),
        "vectorfilm_validate" => {
            let file = args
                .get("file")
                .and_then(|v| v.as_str())
                .ok_or("missing required argument: file")?;
            let path = Path::new(file);
            let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
            let project: Project = serde_json::from_str(&text).map_err(|e| e.to_string())?;
            project.validate().map_err(|errs| {
                errs.into_iter()
                    .map(|e| e.to_string())
                    .collect::<Vec<_>>()
                    .join("\n")
            })?;
            let check_assets = args
                .get("check_assets")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if check_assets {
                let base = path.parent().unwrap_or_else(|| Path::new("."));
                let missing = project.validate_assets_exist(base);
                if !missing.is_empty() {
                    return Err(format!("missing assets: {missing:?}"));
                }
            }
            Ok(format!(
                "valid project: {} ({}x{}, {}s, {} shots)",
                project.project,
                project.canvas.width,
                project.canvas.height,
                project.duration,
                project.shots.len()
            ))
        }
        "vectorfilm_plan" => {
            let prompt = args
                .get("prompt")
                .and_then(|v| v.as_str())
                .ok_or("missing required argument: prompt")?
                .to_string();
            let assets_dir = args
                .get("assets_dir")
                .and_then(|v| v.as_str())
                .unwrap_or("examples/assets");
            let asset_prefix = args
                .get("asset_prefix")
                .and_then(|v| v.as_str())
                .unwrap_or("assets");
            let duration = args
                .get("duration")
                .and_then(|v| v.as_f64())
                .unwrap_or(8.0) as f32;

            let assets = discover_svg_assets(Path::new(assets_dir), asset_prefix);
            let req = IntentRequest {
                prompt,
                duration_hint: duration,
                available_assets: assets,
            };
            let project =
                compile_with_repair(&RuleBasedPlanner, &req, 2).map_err(|e| e.to_string())?;
            let json_str = serde_json::to_string_pretty(&project).map_err(|e| e.to_string())?;
            if let Some(out) = args.get("out").and_then(|v| v.as_str()) {
                let out_path = PathBuf::from(out);
                if let Some(p) = out_path.parent() {
                    if !p.as_os_str().is_empty() {
                        fs::create_dir_all(p).map_err(|e| e.to_string())?;
                    }
                }
                fs::write(&out_path, &json_str).map_err(|e| e.to_string())?;
            }
            Ok(json_str)
        }
        "vectorfilm_patch" => {
            let file = args
                .get("file")
                .and_then(|v| v.as_str())
                .ok_or("missing required argument: file")?;
            let patch_val = args
                .get("patch")
                .ok_or("missing required argument: patch")?;
            let patch: ScenePatch =
                serde_json::from_value(patch_val.clone()).map_err(|e| e.to_string())?;
            let text = fs::read_to_string(file).map_err(|e| e.to_string())?;
            let mut project: Project = serde_json::from_str(&text).map_err(|e| e.to_string())?;
            let summary = apply_patch_atomic(&mut project, &patch).map_err(|e| e.to_string())?;
            fs::write(
                file,
                serde_json::to_string_pretty(&project).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
            if let Some(hist) = args.get("history_dir").and_then(|v| v.as_str()) {
                let entry = VersionStore::new(hist)
                    .commit(&project, &patch.description)
                    .map_err(|e| e.to_string())?;
                return Ok(format!(
                    "applied ({}) -> committed v{:04}",
                    summary.join(", "),
                    entry.version
                ));
            }
            Ok(format!("applied ({})", summary.join(", ")))
        }
        "vectorfilm_render" => {
            let file = args
                .get("file")
                .and_then(|v| v.as_str())
                .ok_or("missing required argument: file")?;
            let out = args
                .get("out")
                .and_then(|v| v.as_str())
                .ok_or("missing required argument: out")?;
            let backend = args
                .get("backend")
                .and_then(|v| v.as_str())
                .unwrap_or("cpu");
            let path = Path::new(file);
            let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
            let project: Project = serde_json::from_str(&text).map_err(|e| e.to_string())?;
            project.validate().map_err(|errs| {
                errs.into_iter()
                    .map(|e| e.to_string())
                    .collect::<Vec<_>>()
                    .join("\n")
            })?;
            let base = path.parent().unwrap_or_else(|| Path::new("."));
            let mut renderer: Box<dyn VectorRenderer> = match backend {
                "gpu" => Box::new(WgpuRenderer::new(base).map_err(|e| e.to_string())?),
                _ => Box::new(ResvgRenderer::new(base)),
            };
            if let Some(t) = args.get("time").and_then(|v| v.as_f64()) {
                renderer
                    .render_frame_to_png(&project, t as f32, Path::new(out), None)
                    .map_err(|e| e.to_string())?;
                Ok(format!("rendered frame ({}) -> {out}", renderer.backend_name()))
            } else {
                let fps = args.get("fps").and_then(|v| v.as_f64()).unwrap_or(12.0) as f32;
                let count = export_gif(&project, renderer.as_mut(), fps, Path::new(out), None)
                    .map_err(|e| e.to_string())?;
                Ok(format!(
                    "exported {count} frames ({}, {fps} fps) -> {out}",
                    renderer.backend_name()
                ))
            }
        }
        "vectorfilm_generate_asset" => {
            let prompt = args
                .get("prompt")
                .and_then(|v| v.as_str())
                .ok_or("missing required argument: prompt")?;
            let id = args
                .get("id")
                .and_then(|v| v.as_str())
                .ok_or("missing required argument: id")?;
            let out_dir = Path::new(
                args.get("out_dir")
                    .and_then(|v| v.as_str())
                    .ok_or("missing required argument: out_dir")?,
            );
            let rigged = args.get("rigged").and_then(|v| v.as_bool()).unwrap_or(false);
            if rigged {
                let duration = args
                    .get("duration")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(4.0) as f32;
                let (assets, layers) = generate_rigged_character(id, duration);
                for a in &assets {
                    save_generated_svg(a, &out_dir.join(format!("{}.svg", a.id)))
                        .map_err(|e| e.to_string())?;
                }
                serde_json::to_string_pretty(&json!({
                    "assets": assets.iter().map(|a| json!({ "id": a.id, "kind": a.kind, "file": format!("{}.svg", a.id) })).collect::<Vec<_>>(),
                    "layers": layers
                }))
                .map_err(|e| e.to_string())
            } else {
                let asset = generate_svg_from_prompt(prompt, id);
                let out_path = out_dir.join(format!("{id}.svg"));
                save_generated_svg(&asset, &out_path).map_err(|e| e.to_string())?;
                serde_json::to_string_pretty(&json!({
                    "id": asset.id,
                    "kind": asset.kind,
                    "path": out_path.display().to_string()
                }))
                .map_err(|e| e.to_string())
            }
        }
        "vectorfilm_import_svg" => {
            let input = Path::new(
                args.get("input")
                    .and_then(|v| v.as_str())
                    .ok_or("missing required argument: input")?,
            );
            let out = Path::new(
                args.get("out")
                    .and_then(|v| v.as_str())
                    .ok_or("missing required argument: out")?,
            );
            let id = args
                .get("id")
                .and_then(|v| v.as_str())
                .unwrap_or("imported_symbol");
            let bottom_pivot = args
                .get("bottom_pivot")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let sym = vectorfilm_render::svg_import::import_svg_file_as_symbol(
                input,
                id,
                bottom_pivot,
            )
            .map_err(|e| e.to_string())?;
            if let Some(parent) = out.parent() {
                if !parent.as_os_str().is_empty() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
            }
            let json_str = serde_json::to_string_pretty(&sym).map_err(|e| e.to_string())?;
            fs::write(out, json_str).map_err(|e| e.to_string())?;
            serde_json::to_string_pretty(&json!({
                "id": sym.id,
                "parts": sym.parts.len(),
                "out": out.display().to_string()
            }))
            .map_err(|e| e.to_string())
        }
        "vectorfilm_trace_image" => {
            let input = Path::new(
                args.get("input")
                    .and_then(|v| v.as_str())
                    .ok_or("missing required argument: input")?,
            );
            let out = Path::new(
                args.get("out")
                    .and_then(|v| v.as_str())
                    .ok_or("missing required argument: out")?,
            );
            let id = args
                .get("id")
                .and_then(|v| v.as_str())
                .unwrap_or("traced_symbol");
            let mut opts = vectorfilm_render::trace_image::TraceOptions::default();
            if let Some(c) = args.get("colors").and_then(|v| v.as_u64()) {
                opts.max_colors = (c as usize).clamp(2, 32);
            }
            opts.chroma_key_bg = args
                .get("chroma_key")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            opts.pivot_bottom_center = args
                .get("bottom_pivot")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let sym = vectorfilm_render::trace_image::trace_png_file_as_symbol(input, id, &opts)
                .map_err(|e| e.to_string())?;
            if let Some(parent) = out.parent() {
                if !parent.as_os_str().is_empty() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
            }
            let json_str = serde_json::to_string_pretty(&sym).map_err(|e| e.to_string())?;
            fs::write(out, json_str).map_err(|e| e.to_string())?;
            serde_json::to_string_pretty(&json!({
                "id": sym.id,
                "parts": sym.parts.len(),
                "out": out.display().to_string()
            }))
            .map_err(|e| e.to_string())
        }
        "vectorfilm_create" => {
            let prompt = args
                .get("prompt")
                .and_then(|v| v.as_str())
                .ok_or("missing required argument: prompt")?;
            let out = Path::new(
                args.get("out")
                    .and_then(|v| v.as_str())
                    .ok_or("missing required argument: out")?,
            );
            let mut opts = vectorfilm_ai::create_pipeline::CreateFilmOptions::new(prompt);
            opts.with_audio = args
                .get("with_audio")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            opts.duration_hint = args
                .get("duration")
                .and_then(|v| v.as_f64())
                .map(|v| v as f32);
            if let Some(parent) = out.parent() {
                if !parent.as_os_str().is_empty() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                opts.audio_dir = Some(parent.join("assets").join("story_audio"));
            }
            if let Some(png_str) = args.get("trace_png").and_then(|v| v.as_str()) {
                let mut t_opts = vectorfilm_render::trace_image::TraceOptions::default();
                t_opts.chroma_key_bg = true;
                t_opts.pivot_bottom_center = true;
                let sym = vectorfilm_render::trace_image::trace_png_file_as_symbol(
                    Path::new(png_str),
                    "custom_lead",
                    &t_opts,
                )
                .map_err(|e| e.to_string())?;
                opts.custom_symbols.push(sym);
            }
            let res = vectorfilm_ai::create_pipeline::create_film_from_prompt(&opts)
                .map_err(|e| e.to_string())?;
            let json_str = serde_json::to_string_pretty(&res.project).map_err(|e| e.to_string())?;
            fs::write(out, json_str).map_err(|e| e.to_string())?;

            let mut vlm_critique: Option<String> = None;
            let mut sheet_out: Option<String> = None;
            if let Some(sheet_str) = args.get("contact_sheet").and_then(|v| v.as_str()) {
                let sheet_path = Path::new(sheet_str);
                let base_dir = out.parent().unwrap_or_else(|| Path::new("."));
                let mut renderer = ResvgRenderer::new(base_dir);
                let times: Vec<f32> = res
                    .project
                    .shots
                    .iter()
                    .map(|s| s.start + s.duration * 0.5)
                    .collect();
                renderer
                    .render_contact_sheet_png(&res.project, &times, 2, (480, 270), sheet_path)
                    .map_err(|e| e.to_string())?;
                sheet_out = Some(sheet_str.to_string());
                vlm_critique = vectorfilm_ai::create_pipeline::critique_contact_sheet_with_vlm(
                    sheet_path, prompt,
                )
                .ok()
                .flatten();
            }

            serde_json::to_string_pretty(&json!({
                "genre": res.genre,
                "title": res.screenplay.title,
                "shots": res.project.shots.len(),
                "duration": res.project.duration,
                "vfx_bound": res.vfx_bound,
                "audio_files": res.generated_audio,
                "critic_score": res.critic_score,
                "contact_sheet": sheet_out,
                "vlm_critique": vlm_critique,
                "out": out.display().to_string()
            }))
            .map_err(|e| e.to_string())
        }
        "vectorfilm_adapt_story" => {
            let story_text = args
                .get("story_text")
                .and_then(|v| v.as_str())
                .ok_or("missing required argument: story_text")?;
            let out = Path::new(
                args.get("out")
                    .and_then(|v| v.as_str())
                    .ok_or("missing required argument: out")?,
            );
            let title = args.get("title").and_then(|v| v.as_str());
            let with_audio = args
                .get("with_audio")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if let Some(parent) = out.parent() {
                if !parent.as_os_str().is_empty() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
            }
            let audio_dir = out.parent().map(|p| p.join("assets").join("story_audio"));
            let res = vectorfilm_ai::story_bible::adapt_written_story(
                story_text,
                title,
                with_audio,
                audio_dir.as_deref(),
                "assets/story_audio",
            )
            .map_err(|e| e.to_string())?;
            let json_str = serde_json::to_string_pretty(&res.project).map_err(|e| e.to_string())?;
            fs::write(out, json_str).map_err(|e| e.to_string())?;
            serde_json::to_string_pretty(&json!({
                "title": res.bible.title,
                "chapters": res.bible.chapters.len(),
                "shots": res.project.shots.len(),
                "duration": res.project.duration,
                "qa_score": res.qa_report.final_score,
                "auto_fixes": res.qa_report.auto_fixes_applied,
                "master_audio": res.master_audio_path,
                "out": out.display().to_string()
            }))
            .map_err(|e| e.to_string())
        }
        "vectorfilm_story" => {
            let out = Path::new(
                args.get("out")
                    .and_then(|v| v.as_str())
                    .ok_or("missing required argument: out")?,
            );
            let sp = if let Some(sp_val) = args.get("screenplay") {
                serde_json::from_value::<vectorfilm_ai::screenplay::Screenplay>(sp_val.clone())
                    .map_err(|e| format!("invalid screenplay: {e}"))?
            } else {
                vectorfilm_ai::screenplay::build_snow_white_3act_screenplay()
            };
            let mut project = vectorfilm_ai::screenplay::compile_screenplay_to_project(&sp);
            if let Some(parent) = out.parent() {
                if !parent.as_os_str().is_empty() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
            }
            if args.get("with_audio").and_then(|v| v.as_bool()).unwrap_or(false) {
                let base_dir = out.parent().unwrap_or_else(|| Path::new("."));
                let _ = vectorfilm_ai::audio_gen::attach_story_audio(
                    &sp,
                    &mut project,
                    &base_dir.join("assets/story_audio"),
                    "assets/story_audio",
                );
            }
            project.validate().map_err(|errs| format!("{errs:?}"))?;
            let json_str = serde_json::to_string_pretty(&project).map_err(|e| e.to_string())?;
            fs::write(out, json_str).map_err(|e| e.to_string())?;
            serde_json::to_string_pretty(&json!({
                "title": sp.title,
                "shots": project.shots.len(),
                "duration": project.duration,
                "audio_tracks": project.audio.len(),
                "out": out.display().to_string()
            }))
            .map_err(|e| e.to_string())
        }
        "vectorfilm_direct" => {
            let prompt = args
                .get("prompt")
                .and_then(|v| v.as_str())
                .ok_or("missing required argument: prompt")?;
            let out = Path::new(
                args.get("out")
                    .and_then(|v| v.as_str())
                    .ok_or("missing required argument: out")?,
            );
            let assets_dir = Path::new(
                args.get("assets_dir")
                    .and_then(|v| v.as_str())
                    .unwrap_or("examples/assets"),
            );
            let asset_prefix = args
                .get("asset_prefix")
                .and_then(|v| v.as_str())
                .unwrap_or("assets");
            let duration = args
                .get("duration")
                .and_then(|v| v.as_f64())
                .unwrap_or(9.0) as f32;

            let report = direct_film(prompt, assets_dir, asset_prefix, duration)
                .map_err(|e| e.to_string())?;
            if let Some(p) = out.parent() {
                if !p.as_os_str().is_empty() {
                    fs::create_dir_all(p).map_err(|e| e.to_string())?;
                }
            }
            fs::write(
                out,
                serde_json::to_string_pretty(&report.project).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
            serde_json::to_string_pretty(&json!({
                "out": out.display().to_string(),
                "stages": report.stages_completed,
                "generated_assets": report.generated_assets,
                "critic_adjustments": report.critic_adjustments
            }))
            .map_err(|e| e.to_string())
        }
        "vectorfilm_import_swf" => {
            #[cfg(not(feature = "plugin-swf"))]
            {
                let _ = args;
                Err("SWF plugin is not enabled (rebuild with --features plugin-swf)".to_string())
            }
            #[cfg(feature = "plugin-swf")]
            {
                let input = args
                    .get("input")
                    .and_then(|v| v.as_str())
                    .ok_or("missing required argument: input")?;
                let out = args
                    .get("out")
                    .and_then(|v| v.as_str())
                    .ok_or("missing required argument: out")?;
                let input_path = Path::new(input);
                let out_path = Path::new(out);

                let (project, summary) = vectorfilm_plugin_swf::import_swf_file(input_path)
                    .map_err(|e| e.to_string())?;
                project.validate().map_err(|errs| {
                    errs.into_iter()
                        .map(|e| e.to_string())
                        .collect::<Vec<_>>()
                        .join("\n")
                })?;
                if let Some(parent) = out_path.parent() {
                    if !parent.as_os_str().is_empty() {
                        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                    }
                }
                let out_dir = out_path.parent().unwrap_or_else(|| Path::new("."));
                if !summary.extracted_audio.is_empty() {
                    let audio_dir = out_dir.join("swf_audio");
                    fs::create_dir_all(&audio_dir).map_err(|e| e.to_string())?;
                    for a in &summary.extracted_audio {
                        fs::write(audio_dir.join(&a.filename), &a.bytes).map_err(|e| e.to_string())?;
                    }
                }
                if !summary.extracted_images.is_empty() {
                    let img_dir = out_dir.join("swf_images");
                    fs::create_dir_all(&img_dir).map_err(|e| e.to_string())?;
                    for im in &summary.extracted_images {
                        fs::write(img_dir.join(&im.filename), &im.bytes).map_err(|e| e.to_string())?;
                    }
                }
                if !summary.extracted_videos.is_empty() {
                    let vid_dir = out_dir.join("swf_video");
                    fs::create_dir_all(&vid_dir).map_err(|e| e.to_string())?;
                    for v in &summary.extracted_videos {
                        if let Some(bytes) =
                            crate::transcode_swf_flv_with_ffmpeg(&v.flv_bytes, v.has_alpha, None)
                        {
                            fs::write(vid_dir.join(&v.filename), bytes).map_err(|e| e.to_string())?;
                        }
                    }
                }
                fs::write(
                    out_path,
                    serde_json::to_string_pretty(&project).map_err(|e| e.to_string())?,
                )
                .map_err(|e| e.to_string())?;

                serde_json::to_string_pretty(&json!({
                    "out": out_path.display().to_string(),
                    "version": summary.version,
                    "compressed": summary.compressed,
                    "width": summary.width,
                    "height": summary.height,
                    "fps": summary.fps,
                    "frame_count": summary.frame_count,
                    "shape_count": summary.shape_count,
                    "morph_count": summary.morph_count,
                    "button_count": summary.button_count,
                    "text_count": summary.text_count,
                    "font_count": summary.font_count,
                    "sprite_count": summary.sprite_count,
                    "bitmap_count": summary.bitmap_count,
                    "sound_count": summary.sound_count,
                    "video_count": summary.video_count,
                    "action_count": summary.action_count,
                    "main_layer_count": summary.main_layer_count
                }))
                .map_err(|e| e.to_string())
            }
        }
        "vectorfilm_export" => {
            let file = args
                .get("file")
                .and_then(|v| v.as_str())
                .ok_or("missing required argument: file")?;
            let out = args
                .get("out")
                .and_then(|v| v.as_str())
                .ok_or("missing required argument: out")?;
            let fps = args.get("fps").and_then(|v| v.as_f64()).unwrap_or(24.0) as f32;
            let backend = args
                .get("backend")
                .and_then(|v| v.as_str())
                .unwrap_or("cpu");
            if !fps.is_finite() || fps <= 0.0 {
                return Err(format!("invalid fps: {fps}"));
            }

            let file_path = Path::new(file);
            let out_path = Path::new(out);
            if let Some(parent) = out_path.parent() {
                if !parent.as_os_str().is_empty() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
            }
            let base_dir = file_path.parent().unwrap_or_else(|| Path::new("."));
            let is_swf_input = file_path
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| s.eq_ignore_ascii_case("swf"))
                .unwrap_or(false);

            let (project, raw_val_opt, in_mem_media) = if is_swf_input {
                #[cfg(feature = "plugin-swf")]
                {
                    let (proj, summary) = vectorfilm_plugin_swf::import_swf_file(file_path)
                        .map_err(|e| e.to_string())?;
                    proj.validate().map_err(|errs| {
                        errs.into_iter()
                            .map(|e| e.to_string())
                            .collect::<Vec<_>>()
                            .join("\n")
                    })?;
                    let val = serde_json::to_value(&proj).map_err(|e| e.to_string())?;
                    let media_map = crate::transcode_swf_media_parallel(
                        &summary.extracted_audio,
                        &summary.extracted_images,
                        &summary.extracted_videos,
                        None,
                    );
                    (proj, Some(val), media_map)
                }
                #[cfg(not(feature = "plugin-swf"))]
                {
                    return Err("SWF plugin is not enabled (rebuild with --features plugin-swf)".to_string());
                }
            } else {
                let text = fs::read_to_string(file_path).map_err(|e| e.to_string())?;
                let proj: Project = serde_json::from_str(&text).map_err(|e| e.to_string())?;
                proj.validate().map_err(|errs| {
                    errs.into_iter()
                        .map(|e| e.to_string())
                        .collect::<Vec<_>>()
                        .join("\n")
                })?;
                (proj, None::<Value>, std::collections::HashMap::new())
            };

            let load_raw = || -> Value {
                if let Some(ref v) = raw_val_opt {
                    v.clone()
                } else {
                    fs::read_to_string(file_path)
                        .ok()
                        .and_then(|s| serde_json::from_str(&s).ok())
                        .unwrap_or_else(|| serde_json::to_value(&project).unwrap_or_default())
                }
            };

            let ext = out_path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();

            let report = if ext == "vf" {
                let raw_val = load_raw();
                let stats =
                    export_vf_with_media(&raw_val, base_dir, &in_mem_media, fps, out_path)
                        .map_err(|e| e.to_string())?;
                json!({
                    "format": "vf02",
                    "out": out_path.display().to_string(),
                    "frames": stats.frames,
                    "scene_compressed_bytes": stats.compressed_bytes,
                    "media_chunks": stats.media_chunks,
                    "media_bytes": stats.media_bytes,
                    "total_bytes": stats.total_bytes
                })
            } else if ext == "html" {
                let mut raw_val = load_raw();
                inline_media_into_json(&mut raw_val, &in_mem_media);
                let frames = export_web_bundle_json(&raw_val, base_dir, fps, out_path)
                    .map_err(|e| e.to_string())?;
                let bytes = fs::metadata(out_path).map(|m| m.len()).unwrap_or(0);
                json!({
                    "format": "html5",
                    "out": out_path.display().to_string(),
                    "frames": frames,
                    "bytes": bytes
                })
            } else if ext == "swf" {
                #[cfg(feature = "plugin-swf")]
                {
                    let stats = vectorfilm_plugin_swf::export_swf(&project, fps, out_path)
                        .map_err(|e| e.to_string())?;
                    json!({
                        "format": "swf",
                        "out": out_path.display().to_string(),
                        "frames": stats.frames,
                        "shapes": stats.shapes,
                        "texts": stats.texts,
                        "bytes": stats.bytes
                    })
                }
                #[cfg(not(feature = "plugin-swf"))]
                {
                    return Err("SWF plugin is not enabled (rebuild with --features plugin-swf)".to_string());
                }
            } else if ext == "json" {
                let frames = export_lottie(&project, fps, out_path).map_err(|e| e.to_string())?;
                let bytes = fs::metadata(out_path).map(|m| m.len()).unwrap_or(0);
                json!({
                    "format": "lottie",
                    "out": out_path.display().to_string(),
                    "frames": frames,
                    "bytes": bytes
                })
            } else if ext == "gif" {
                let mut renderer: Box<dyn VectorRenderer> = if backend == "gpu" {
                    Box::new(WgpuRenderer::new(base_dir).map_err(|e| e.to_string())?)
                } else {
                    Box::new(ResvgRenderer::new(base_dir))
                };
                let frames = export_gif(&project, renderer.as_mut(), fps, out_path, None)
                    .map_err(|e| e.to_string())?;
                let bytes = fs::metadata(out_path).map(|m| m.len()).unwrap_or(0);
                json!({
                    "format": "gif",
                    "out": out_path.display().to_string(),
                    "frames": frames,
                    "bytes": bytes
                })
            } else {
                let mut renderer: Box<dyn VectorRenderer> = if backend == "gpu" {
                    Box::new(WgpuRenderer::new(base_dir).map_err(|e| e.to_string())?)
                } else {
                    Box::new(ResvgRenderer::new(base_dir))
                };
                let frames = export_video_ffmpeg(
                    &project,
                    renderer.as_mut(),
                    fps,
                    out_path,
                    None,
                    None,
                    Some(base_dir),
                )
                .map_err(|e| e.to_string())?;
                let bytes = fs::metadata(out_path).map(|m| m.len()).unwrap_or(0);
                json!({
                    "format": ext,
                    "out": out_path.display().to_string(),
                    "frames": frames,
                    "bytes": bytes
                })
            };

            serde_json::to_string_pretty(&report).map_err(|e| e.to_string())
        }
        "vectorfilm_plugins" => serde_json::to_string_pretty(&crate::plugins::list_plugins_json())
            .map_err(|e| e.to_string()),
        "vectorfilm_import" => {
            let input = args
                .get("input")
                .and_then(|v| v.as_str())
                .ok_or("missing required argument: input")?;
            let out = args
                .get("out")
                .and_then(|v| v.as_str())
                .ok_or("missing required argument: out")?;
            let fmt = args.get("format").and_then(|v| v.as_str());
            let report = crate::plugins::import_via_plugin(Path::new(input), Path::new(out), fmt)?;
            serde_json::to_string_pretty(&report).map_err(|e| e.to_string())
        }
        _ => Err(format!("unknown tool: {name}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_initialize_list_and_schema_call_work() {
        let init = handle_request(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {}
        }))
        .unwrap();
        assert_eq!(init["result"]["serverInfo"]["name"], "vectorfilm-mcp");

        let list = handle_request(&json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/list"
        }))
        .unwrap();
        let tools = list["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 16);
        assert!(tools.iter().any(|t| t["name"] == "vectorfilm_import_swf"));
        assert!(tools.iter().any(|t| t["name"] == "vectorfilm_export"));
        assert!(tools.iter().any(|t| t["name"] == "vectorfilm_plugins"));
        assert!(tools.iter().any(|t| t["name"] == "vectorfilm_import"));

        let plugs = handle_request(&json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": { "name": "vectorfilm_plugins", "arguments": {} }
        }))
        .unwrap();
        assert_eq!(plugs["result"]["isError"], false);
        let plug_text = plugs["result"]["content"][0]["text"].as_str().unwrap();
        assert!(plug_text.contains("\"plugins\""));

        let schema = handle_request(&json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": { "name": "vectorfilm_schema", "arguments": {} }
        }))
        .unwrap();
        assert_eq!(schema["result"]["isError"], false);
        let text = schema["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("vectorfilm.scene/v0"));
        assert!(text.contains("vf_action_interactive"));
    }
}
