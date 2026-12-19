//! Official VectorFilm Format Plugin for Adobe Flash `.swf` (FWS / CWS / ZWS, AS1/2/3).
//!
//! Kept strictly outside `vectorfilm-core` and `vectorfilm-export` so the core engine
//! remains minimal and format-agnostic.

pub mod swf_abc;
pub mod swf_export;
pub mod swf_import;

pub use swf_export::{export_swf, export_swf_bytes, SwfExportStats};
pub use swf_import::{
    import_swf_bytes, import_swf_file, SwfExtractedAudio, SwfExtractedImage, SwfExtractedVideo,
    SwfImportError, SwfImportSummary,
};

use vectorfilm_core::plugin::{FormatImportOutput, FormatPlugin, ImportedMedia};
use vectorfilm_core::Project;

/// `FormatPlugin` implementation for bidirectional `.swf` import and export.
pub struct SwfFormatPlugin;

impl FormatPlugin for SwfFormatPlugin {
    fn id(&self) -> &'static str {
        "swf"
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["swf"]
    }

    fn can_import(&self) -> bool {
        true
    }

    fn can_export(&self) -> bool {
        true
    }

    fn import_bytes(&self, bytes: &[u8], name: &str) -> Result<FormatImportOutput, String> {
        let (project, summary) = import_swf_bytes(bytes, name).map_err(|e| e.to_string())?;
        let mut media = Vec::new();
        for a in &summary.extracted_audio {
            media.push(ImportedMedia {
                kind: "audio".to_string(),
                filename: a.filename.clone(),
                bytes: a.bytes.clone(),
            });
        }
        for im in &summary.extracted_images {
            media.push(ImportedMedia {
                kind: "image".to_string(),
                filename: im.filename.clone(),
                bytes: im.bytes.clone(),
            });
        }
        for v in &summary.extracted_videos {
            media.push(ImportedMedia {
                kind: "video".to_string(),
                filename: v.filename.clone(),
                bytes: v.flv_bytes.clone(),
            });
        }
        let summary_json = serde_json::json!({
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
            "main_layer_count": summary.main_layer_count,
        });
        Ok(FormatImportOutput {
            project,
            media,
            summary: summary_json,
        })
    }

    fn export_bytes(&self, project: &Project, fps: f32) -> Result<Vec<u8>, String> {
        let (bytes, _stats) = export_swf_bytes(project, fps).map_err(|e| e.to_string())?;
        Ok(bytes)
    }
}
