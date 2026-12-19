//! Minimal, format-agnostic extension trait for external format plugins
//! (e.g., `vectorfilm-plugin-swf`, future `lottie`, `svga`, `spine` plugins).
//!
//! Keeps `vectorfilm-core` strictly minimal and dependency-free while allowing
//! any third-party format importer/exporter to plug into the CLI, Studio, MCP,
//! WASM, or FFI runtimes uniformly.

use crate::Project;

/// Raw media asset extracted during format import (audio, bitmap, video).
#[derive(Debug, Clone)]
pub struct ImportedMedia {
    /// Media category: `"audio" | "image" | "video"`.
    pub kind: String,
    pub filename: String,
    pub bytes: Vec<u8>,
}

/// Unified output returned by a `FormatPlugin::import_bytes` implementation.
#[derive(Debug, Clone)]
pub struct FormatImportOutput {
    pub project: Project,
    pub media: Vec<ImportedMedia>,
    pub summary: serde_json::Value,
}

/// Core extension interface implemented by all external VectorFilm format plugins.
pub trait FormatPlugin: Send + Sync {
    /// Short unique plugin identifier (e.g. `"swf"`, `"svga"`, `"lottie"`, `"spine"`).
    fn id(&self) -> &'static str;

    /// File extensions handled by this plugin (lowercase, without leading dot).
    fn extensions(&self) -> &'static [&'static str];

    /// Whether this plugin supports importing bytes into a VectorFilm `Project`.
    fn can_import(&self) -> bool {
        false
    }

    /// Whether this plugin supports exporting a VectorFilm `Project` into bytes.
    fn can_export(&self) -> bool {
        false
    }

    /// Import raw format bytes into a native VectorFilm `Project`.
    fn import_bytes(&self, _bytes: &[u8], _name: &str) -> Result<FormatImportOutput, String> {
        Err(format!("plugin '{}' does not support import", self.id()))
    }

    /// Export a native VectorFilm `Project` into raw format bytes.
    fn export_bytes(&self, _project: &Project, _fps: f32) -> Result<Vec<u8>, String> {
        Err(format!("plugin '{}' does not support export", self.id()))
    }
}

/// Runtime registry of enabled `FormatPlugin` extensions.
#[derive(Default)]
pub struct FormatRegistry {
    plugins: Vec<Box<dyn FormatPlugin>>,
}

impl FormatRegistry {
    pub fn new() -> Self {
        Self {
            plugins: Vec::new(),
        }
    }

    pub fn register(&mut self, plugin: Box<dyn FormatPlugin>) {
        self.plugins.push(plugin);
    }

    pub fn find_by_extension(&self, ext: &str) -> Option<&dyn FormatPlugin> {
        let lower = ext.trim_start_matches('.').to_ascii_lowercase();
        self.plugins
            .iter()
            .find(|p| p.extensions().iter().any(|e| *e == lower))
            .map(|p| p.as_ref())
    }

    pub fn find_by_id(&self, id: &str) -> Option<&dyn FormatPlugin> {
        self.plugins
            .iter()
            .find(|p| p.id() == id)
            .map(|p| p.as_ref())
    }

    pub fn list_ids(&self) -> Vec<&'static str> {
        self.plugins.iter().map(|p| p.id()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct DummyPlugin;
    impl FormatPlugin for DummyPlugin {
        fn id(&self) -> &'static str {
            "dummy"
        }
        fn extensions(&self) -> &'static [&'static str] {
            &["dmy"]
        }
    }

    #[test]
    fn registry_registers_and_resolves_plugins_by_extension() {
        let mut reg = FormatRegistry::new();
        reg.register(Box::new(DummyPlugin));
        assert_eq!(reg.list_ids(), vec!["dummy"]);
        assert!(reg.find_by_extension("DMY").is_some());
        assert!(reg.find_by_extension(".dmy").is_some());
        assert!(reg.find_by_extension("unknown").is_none());
    }
}
