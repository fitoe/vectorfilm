//! Unified FormatPlugin registry wiring all enabled optional plugins into CLI & MCP.

use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use vectorfilm_core::plugin::{FormatPlugin, FormatRegistry};

/// Builds the runtime `FormatRegistry` from all Cargo-enabled format plugins.
pub fn build_registry() -> FormatRegistry {
    let mut reg = FormatRegistry::new();
    #[cfg(feature = "plugin-swf")]
    reg.register(Box::new(vectorfilm_plugin_swf::SwfFormatPlugin));
    #[cfg(feature = "plugin-lottie")]
    reg.register(Box::new(vectorfilm_plugin_lottie::LottieFormatPlugin));
    #[cfg(feature = "plugin-spine")]
    reg.register(Box::new(vectorfilm_plugin_spine::SpineFormatPlugin));
    #[cfg(feature = "plugin-svga")]
    reg.register(Box::new(vectorfilm_plugin_svga::SvgaFormatPlugin));
    #[cfg(feature = "plugin-psd")]
    reg.register(Box::new(vectorfilm_plugin_psd::PsdFormatPlugin));
    #[cfg(feature = "plugin-subtitle")]
    reg.register(Box::new(vectorfilm_plugin_subtitle::SubtitleFormatPlugin));
    #[cfg(feature = "plugin-figma")]
    reg.register(Box::new(vectorfilm_plugin_figma::FigmaFormatPlugin));
    reg
}

/// Lists all enabled format plugins with metadata as JSON.
pub fn list_plugins_json() -> Value {
    let reg = build_registry();
    let items: Vec<Value> = reg
        .list_ids()
        .into_iter()
        .filter_map(|id| reg.find_by_id(id))
        .map(|p| {
            json!({
                "id": p.id(),
                "extensions": p.extensions(),
                "can_import": p.can_import(),
                "can_export": p.can_export(),
            })
        })
        .collect();
    json!({
        "count": items.len(),
        "plugins": items,
    })
}

/// Resolves a plugin by explicit format id or filename (supporting compound extensions like `.lottie.json`).
fn resolve_plugin<'a>(
    reg: &'a FormatRegistry,
    input: &Path,
    format_override: Option<&str>,
) -> Result<&'a dyn FormatPlugin, String> {
    if let Some(fmt) = format_override {
        return reg
            .find_by_id(fmt)
            .ok_or_else(|| format!("format plugin '{fmt}' is not registered (enabled: {:?})", reg.list_ids()));
    }
    let fname = input
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    // Try compound extensions first (e.g. ".figma.json", ".lottie.json", ".spine.json")
    for compound in ["figma.json", "fig.json", "lottie.json", "spine.json", "dbbin.json"] {
        if fname.ends_with(&format!(".{compound}")) {
            if let Some(p) = reg.find_by_extension(compound) {
                return Ok(p);
            }
        }
    }
    let ext = input
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    reg.find_by_extension(ext).ok_or_else(|| {
        format!(
            "no plugin registered for '{}' (enabled plugins: {:?}; pass --format <id> to select explicitly)",
            input.display(),
            reg.list_ids()
        )
    })
}

/// Imports any supported format file via the registered `FormatPlugin` and writes native scene JSON + media.
pub fn import_via_plugin(
    input: &Path,
    out: &Path,
    format_override: Option<&str>,
) -> Result<Value, String> {
    let reg = build_registry();
    let plugin = resolve_plugin(&reg, input, format_override)?;
    if !plugin.can_import() {
        return Err(format!("plugin '{}' does not support import", plugin.id()));
    }
    let bytes = fs::read(input).map_err(|e| format!("read {}: {e}", input.display()))?;
    let stem = input
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("imported_scene");
    let imported = plugin.import_bytes(&bytes, stem)?;

    let out_dir = out
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(out_dir).map_err(|e| format!("mkdir {}: {e}", out_dir.display()))?;

    for media in &imported.media {
        let dest = out_dir.join(&media.filename);
        if let Some(p) = dest.parent() {
            fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        fs::write(&dest, &media.bytes).map_err(|e| format!("write {}: {e}", dest.display()))?;
    }

    let json_text = serde_json::to_string_pretty(&imported.project).map_err(|e| e.to_string())?;
    fs::write(out, json_text).map_err(|e| format!("write {}: {e}", out.display()))?;

    Ok(json!({
        "plugin": plugin.id(),
        "input": input.display().to_string(),
        "out": out.display().to_string(),
        "media_files": imported.media.len(),
        "summary": imported.summary,
    }))
}
