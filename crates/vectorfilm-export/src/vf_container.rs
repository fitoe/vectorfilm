//! VectorFilm `.vf` (`VF01`) compact binary container — the modern H5 native successor to `.swf`.
//!
//! Binary layout (all integers little-endian):
//! - Bytes `0..4`:   Magic `b"VF01"`
//! - Byte  `4`:      Flags (`0x01` = RFC 1950 zlib-compressed payload, natively decodable by
//!                   browser `new DecompressionStream('deflate')`)
//! - Byte  `5`:      Reserved (`0`)
//! - Bytes `6..8`:   Canvas width (`u16`)
//! - Bytes `8..10`:  Canvas height (`u16`)
//! - Bytes `10..12`: FPS * 100 (`u16`, e.g. `2400` = 24.00 fps)
//! - Bytes `12..16`: Duration in milliseconds (`u32`)
//! - Bytes `16..20`: Compressed payload byte length (`u32`)
//! - Bytes `20..`:   Zlib-compressed compact UTF-8 JSON bundle (with self-contained audio data URIs)

use crate::ExportError;
use base64::Engine;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::path::Path;

pub const VF_MAGIC: &[u8; 4] = b"VF01";
pub const VF_FLAG_ZLIB: u8 = 0x01;
pub const VF_HEADER_LEN: usize = 20;

#[derive(Debug, Clone)]
pub struct VfExportStats {
    pub frames: usize,
    pub raw_bytes: usize,
    pub compressed_bytes: usize,
    pub total_bytes: usize,
}

/// Inlines in-memory audio & video buffers (keyed by relative source path like `swf_audio/foo.mp3`
/// or `swf_video/swf_video_1.mp4`) directly as base64 data URIs into a scene JSON value.
/// Enables 1-step `.swf -> .vf` / `.html` export with zero temporary media folders!
pub fn inline_media_into_json(
    raw: &mut serde_json::Value,
    media_bytes: &HashMap<String, Vec<u8>>,
) {
    if media_bytes.is_empty() {
        return;
    }
    let encode_uri = |src: &str, bytes: &[u8]| -> String {
        let lower = src.to_ascii_lowercase();
        let mime = if lower.ends_with(".mp3") {
            "audio/mpeg"
        } else if lower.ends_with(".ogg") {
            "audio/ogg"
        } else if lower.ends_with(".wav") {
            "audio/wav"
        } else if lower.ends_with(".webm") {
            "video/webm"
        } else if lower.ends_with(".png") {
            "image/png"
        } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
            "image/jpeg"
        } else if lower.ends_with(".gif") {
            "image/gif"
        } else {
            "video/mp4"
        };
        let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
        format!("data:{mime};base64,{b64}")
    };

    if let Some(audio_arr) = raw.get_mut("audio").and_then(|v| v.as_array_mut()) {
        for track in audio_arr.iter_mut() {
            if let Some(src) = track.get("source").and_then(|s| s.as_str()).map(|s| s.to_string()) {
                if let Some(bytes) = media_bytes.get(&src) {
                    track["source"] = serde_json::Value::String(encode_uri(&src, bytes));
                }
            }
        }
    }

    let patch_layers = |layers: &mut Vec<serde_json::Value>| {
        for l in layers.iter_mut() {
            if let Some(src) = l
                .get("video")
                .and_then(|v| v.get("source"))
                .and_then(|s| s.as_str())
                .map(|s| s.to_string())
            {
                if let Some(bytes) = media_bytes.get(&src) {
                    if let Some(vobj) = l.get_mut("video").and_then(|v| v.as_object_mut()) {
                        vobj.insert(
                            "source".to_string(),
                            serde_json::Value::String(encode_uri(&src, bytes)),
                        );
                    }
                }
            }
            if let Some(src) = l
                .get("image")
                .and_then(|im| im.get("source"))
                .and_then(|s| s.as_str())
                .map(|s| s.to_string())
            {
                if let Some(bytes) = media_bytes.get(&src) {
                    if let Some(iobj) = l.get_mut("image").and_then(|v| v.as_object_mut()) {
                        iobj.insert(
                            "source".to_string(),
                            serde_json::Value::String(encode_uri(&src, bytes)),
                        );
                    }
                }
            }
        }
    };

    if let Some(syms) = raw.get_mut("symbols").and_then(|v| v.as_array_mut()) {
        for sym in syms.iter_mut() {
            if let Some(layers) = sym.get_mut("layers").and_then(|v| v.as_array_mut()) {
                patch_layers(layers);
            }
        }
    }
    if let Some(shots) = raw.get_mut("shots").and_then(|v| v.as_array_mut()) {
        for shot in shots.iter_mut() {
            if let Some(layers) = shot.get_mut("layers").and_then(|v| v.as_array_mut()) {
                patch_layers(layers);
            }
        }
    }
}

/// Encodes a VectorFilm scene JSON (plus any referenced local audio/video files) into a single
/// self-contained `VF01` binary `.vf` file on disk.
pub fn export_vf(
    raw_project: &serde_json::Value,
    asset_base_dir: &Path,
    fps: f32,
    output_path: &Path,
) -> Result<VfExportStats, ExportError> {
    let (bytes, stats) = export_vf_bytes(raw_project, asset_base_dir, fps)?;
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(output_path, &bytes)?;
    Ok(stats)
}

/// Encodes a VectorFilm scene JSON (plus local audio files) into in-memory `VF01` `.vf` bytes.
pub fn export_vf_bytes(
    raw_project: &serde_json::Value,
    asset_base_dir: &Path,
    fps: f32,
) -> Result<(Vec<u8>, VfExportStats), ExportError> {
    if !fps.is_finite() || fps <= 0.0 {
        return Err(ExportError::InvalidFps(fps));
    }

    let mut bundled = raw_project.clone();

    // Inline any local audio files as base64 data URIs so `.vf` is 100% self-contained!
    if let Some(audio_arr) = bundled.get_mut("audio").and_then(|v| v.as_array_mut()) {
        for track in audio_arr.iter_mut() {
            if let Some(src) = track.get("source").and_then(|s| s.as_str()).map(|s| s.to_string()) {
                if src.starts_with("data:") || src.starts_with("http://") || src.starts_with("https://") {
                    continue;
                }
                let p = asset_base_dir.join(&src);
                if let Ok(audio_bytes) = fs::read(&p) {
                    let mime = if src.to_ascii_lowercase().ends_with(".mp3") {
                        "audio/mpeg"
                    } else if src.to_ascii_lowercase().ends_with(".ogg") {
                        "audio/ogg"
                    } else {
                        "audio/wav"
                    };
                    let b64 = base64::engine::general_purpose::STANDARD.encode(&audio_bytes);
                    track["source"] = serde_json::Value::String(format!("data:{mime};base64,{b64}"));
                }
            }
        }
    }

    // Inline any local video (`swf_video/*.mp4|webm`) & image (`swf_images/*.png|jpg`) layers!
    let inline_video_layers = |layers: &mut Vec<serde_json::Value>| {
        for l in layers.iter_mut() {
            if let Some(src) = l
                .get("video")
                .and_then(|v| v.get("source"))
                .and_then(|s| s.as_str())
                .map(|s| s.to_string())
            {
                if src.starts_with("data:") || src.starts_with("http://") || src.starts_with("https://") {
                    continue;
                }
                let p = asset_base_dir.join(&src);
                if let Ok(vbytes) = fs::read(&p) {
                    let mime = if src.to_ascii_lowercase().ends_with(".webm") {
                        "video/webm"
                    } else {
                        "video/mp4"
                    };
                    let b64 = base64::engine::general_purpose::STANDARD.encode(&vbytes);
                    if let Some(vobj) = l.get_mut("video").and_then(|v| v.as_object_mut()) {
                        vobj.insert(
                            "source".to_string(),
                            serde_json::Value::String(format!("data:{mime};base64,{b64}")),
                        );
                    }
                }
            }
            if let Some(src) = l
                .get("image")
                .and_then(|im| im.get("source"))
                .and_then(|s| s.as_str())
                .map(|s| s.to_string())
            {
                if src.starts_with("data:") || src.starts_with("http://") || src.starts_with("https://") {
                    continue;
                }
                let p = asset_base_dir.join(&src);
                if let Ok(ibytes) = fs::read(&p) {
                    let lower = src.to_ascii_lowercase();
                    let mime = if lower.ends_with(".png") {
                        "image/png"
                    } else if lower.ends_with(".gif") {
                        "image/gif"
                    } else {
                        "image/jpeg"
                    };
                    let b64 = base64::engine::general_purpose::STANDARD.encode(&ibytes);
                    if let Some(iobj) = l.get_mut("image").and_then(|v| v.as_object_mut()) {
                        iobj.insert(
                            "source".to_string(),
                            serde_json::Value::String(format!("data:{mime};base64,{b64}")),
                        );
                    }
                }
            }
        }
    };
    if let Some(syms) = bundled.get_mut("symbols").and_then(|v| v.as_array_mut()) {
        for sym in syms.iter_mut() {
            if let Some(layers) = sym.get_mut("layers").and_then(|v| v.as_array_mut()) {
                inline_video_layers(layers);
            }
        }
    }
    if let Some(shots) = bundled.get_mut("shots").and_then(|v| v.as_array_mut()) {
        for shot in shots.iter_mut() {
            if let Some(layers) = shot.get_mut("layers").and_then(|v| v.as_array_mut()) {
                inline_video_layers(layers);
            }
        }
    }

    let width = bundled
        .get("canvas")
        .and_then(|c| c.get("width"))
        .and_then(|v| v.as_u64())
        .unwrap_or(1280)
        .min(u16::MAX as u64) as u16;
    let height = bundled
        .get("canvas")
        .and_then(|c| c.get("height"))
        .and_then(|v| v.as_u64())
        .unwrap_or(720)
        .min(u16::MAX as u64) as u16;
    let duration_sec = bundled
        .get("duration")
        .and_then(|v| v.as_f64())
        .unwrap_or(1.0)
        .max(0.05) as f32;
    let duration_ms = (duration_sec * 1000.0).round() as u32;
    let fps_x100 = (fps.clamp(1.0, 240.0) * 100.0).round() as u16;
    let frames = ((duration_sec * fps).round() as usize).max(1);

    let raw_bytes = serde_json::to_vec(&bundled)
        .map_err(|e| ExportError::Io(std::io::Error::new(std::io::ErrorKind::InvalidData, e)))?;

    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
    encoder.write_all(&raw_bytes)?;
    let compressed = encoder.finish()?;

    let mut out = Vec::with_capacity(VF_HEADER_LEN + compressed.len());
    out.extend_from_slice(VF_MAGIC);
    out.push(VF_FLAG_ZLIB);
    out.push(0); // reserved
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&height.to_le_bytes());
    out.extend_from_slice(&fps_x100.to_le_bytes());
    out.extend_from_slice(&duration_ms.to_le_bytes());
    out.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
    out.extend_from_slice(&compressed);

    let stats = VfExportStats {
        frames,
        raw_bytes: raw_bytes.len(),
        compressed_bytes: compressed.len(),
        total_bytes: out.len(),
    };
    Ok((out, stats))
}

/// Decodes a `VF01` `.vf` binary container back into its native scene JSON value.
pub fn decode_vf_bytes(bytes: &[u8]) -> Result<serde_json::Value, ExportError> {
    if bytes.len() < VF_HEADER_LEN || &bytes[0..4] != VF_MAGIC {
        return Err(ExportError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "invalid VF01 container header",
        )));
    }
    let flags = bytes[4];
    let payload_len = u32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]) as usize;
    if VF_HEADER_LEN + payload_len > bytes.len() {
        return Err(ExportError::Io(std::io::Error::new(
            std::io::ErrorKind::UnexpectedEof,
            "truncated VF01 payload",
        )));
    }
    let payload = &bytes[VF_HEADER_LEN..VF_HEADER_LEN + payload_len];
    let json_bytes = if (flags & VF_FLAG_ZLIB) != 0 {
        let mut decoder = ZlibDecoder::new(payload);
        let mut out = Vec::new();
        decoder.read_to_end(&mut out)?;
        out
    } else {
        payload.to_vec()
    };
    serde_json::from_slice(&json_bytes)
        .map_err(|e| ExportError::Io(std::io::Error::new(std::io::ErrorKind::InvalidData, e)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_and_decodes_vf01_binary_container() {
        let sample = serde_json::json!({
            "schema": "vectorfilm.scene/1.0",
            "project": "vf01_demo",
            "duration": 3.5,
            "canvas": { "width": 1280, "height": 720, "background": [15, 23, 42, 255] },
            "assets": [],
            "audio": [],
            "symbols": [],
            "shots": [{
                "id": "s1",
                "start": 0.0,
                "duration": 3.5,
                "camera": { "position": [0, 0], "zoom": 1.0 },
                "layers": []
            }]
        });

        let (bytes, stats) = export_vf_bytes(&sample, Path::new("."), 24.0).expect("export_vf");
        assert_eq!(&bytes[0..4], b"VF01");
        assert_eq!(bytes[4], VF_FLAG_ZLIB);
        assert_eq!(stats.frames, 84);
        assert!(stats.total_bytes < stats.raw_bytes + 32);

        let decoded = decode_vf_bytes(&bytes).expect("decode_vf");
        assert_eq!(decoded["project"], "vf01_demo");
        assert_eq!(decoded["canvas"]["width"], 1280);
    }
}
