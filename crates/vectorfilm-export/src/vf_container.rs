//! VectorFilm `.vf` (`VF02`) ultra-compact binary container — modern H5 native successor to `.swf`.
//!
//! Binary layout (`VF02`, all integers little-endian):
//! - Bytes `0..4`:   Magic `b"VF02"`
//! - Byte  `4`:      Flags (`0x01` = RFC 1950 zlib-compressed scene JSON, natively decodable by
//!                   browser `new DecompressionStream('deflate')`)
//! - Byte  `5`:      Reserved (`0`)
//! - Bytes `6..8`:   Canvas width (`u16`)
//! - Bytes `8..10`:  Canvas height (`u16`)
//! - Bytes `10..12`: FPS * 100 (`u16`, e.g. `2400` = 24.00 fps)
//! - Bytes `12..16`: Duration in milliseconds (`u32`)
//! - Bytes `16..20`: Compressed scene JSON byte length (`u32`)
//! - Bytes `20..20+scene_len`: Zlib-compressed stripped UTF-8 scene JSON (referencing media as `"vf://0"`, `"vf://1"`, ...)
//! - Followed by **Zero-Base64 Raw Binary Media Table**:
//!   - `media_count: u16`
//!   - For each entry: `mime_len: u8` + `mime_utf8` + `data_len: u32` + raw binary bytes (WebP / MP3 / MP4 / WebM)

use crate::ExportError;
use base64::Engine;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::path::Path;

pub const VF_MAGIC_V1: &[u8; 4] = b"VF01";
pub const VF_MAGIC_V2: &[u8; 4] = b"VF02";
pub const VF_FLAG_ZLIB: u8 = 0x01;
pub const VF_HEADER_LEN: usize = 20;

#[derive(Debug, Clone)]
pub struct VfExportStats {
    pub frames: usize,
    pub raw_bytes: usize,
    pub compressed_bytes: usize,
    pub media_chunks: usize,
    pub media_bytes: usize,
    pub total_bytes: usize,
}

fn guess_mime(src: &str) -> &'static str {
    let lower = src.to_ascii_lowercase();
    if lower.ends_with(".mp3") {
        "audio/mpeg"
    } else if lower.ends_with(".ogg") {
        "audio/ogg"
    } else if lower.ends_with(".wav") {
        "audio/wav"
    } else if lower.ends_with(".webp") {
        "image/webp"
    } else if lower.ends_with(".png") {
        "image/png"
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "image/jpeg"
    } else if lower.ends_with(".gif") {
        "image/gif"
    } else if lower.ends_with(".webm") {
        "video/webm"
    } else {
        "video/mp4"
    }
}

/// Inlines in-memory audio, image & video buffers as base64 data URIs (used for standalone `.html`).
pub fn inline_media_into_json(
    raw: &mut serde_json::Value,
    media_bytes: &HashMap<String, (String, Vec<u8>)>,
) {
    if media_bytes.is_empty() {
        return;
    }
    let encode_uri = |mime: &str, bytes: &[u8]| -> String {
        let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
        format!("data:{mime};base64,{b64}")
    };

    if let Some(audio_arr) = raw.get_mut("audio").and_then(|v| v.as_array_mut()) {
        for track in audio_arr.iter_mut() {
            if let Some(src) = track.get("source").and_then(|s| s.as_str()).map(|s| s.to_string()) {
                if let Some((mime, bytes)) = media_bytes.get(&src) {
                    track["source"] = serde_json::Value::String(encode_uri(mime, bytes));
                }
            }
        }
    }

    let patch_layers = |layers: &mut Vec<serde_json::Value>| {
        for l in layers.iter_mut() {
            for field in ["video", "image"] {
                if let Some(src) = l
                    .get(field)
                    .and_then(|v| v.get("source"))
                    .and_then(|s| s.as_str())
                    .map(|s| s.to_string())
                {
                    if let Some((mime, bytes)) = media_bytes.get(&src) {
                        if let Some(obj) = l.get_mut(field).and_then(|v| v.as_object_mut()) {
                            obj.insert(
                                "source".to_string(),
                                serde_json::Value::String(encode_uri(mime, bytes)),
                            );
                        }
                    }
                }
            }
        }
    };

    let patch_parts = |parts: &mut Vec<serde_json::Value>| {
        for p in parts.iter_mut() {
            if let Some(fill) = p
                .get_mut("shape")
                .and_then(|s| s.get_mut("fill"))
                .and_then(|f| f.as_object_mut())
            {
                if fill.get("kind").and_then(|k| k.as_str()) == Some("bitmap") {
                    if let Some(src) = fill.get("source").and_then(|s| s.as_str()).map(|s| s.to_string()) {
                        if let Some((mime, bytes)) = media_bytes.get(&src) {
                            fill.insert(
                                "source".to_string(),
                                serde_json::Value::String(encode_uri(mime, bytes)),
                            );
                        }
                    }
                }
            }
        }
    };

    if let Some(syms) = raw.get_mut("symbols").and_then(|v| v.as_array_mut()) {
        for sym in syms.iter_mut() {
            if let Some(parts) = sym.get_mut("parts").and_then(|v| v.as_array_mut()) {
                patch_parts(parts);
            }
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

/// Encodes a VectorFilm scene JSON (reading local media from `asset_base_dir`) into a `VF02` `.vf` file.
pub fn export_vf(
    raw_project: &serde_json::Value,
    asset_base_dir: &Path,
    fps: f32,
    output_path: &Path,
) -> Result<VfExportStats, ExportError> {
    export_vf_with_media(raw_project, asset_base_dir, &HashMap::new(), fps, output_path)
}

/// Encodes a VectorFilm scene JSON + optional in-memory media map into a `VF02` `.vf` file on disk.
pub fn export_vf_with_media(
    raw_project: &serde_json::Value,
    asset_base_dir: &Path,
    in_memory_media: &HashMap<String, (String, Vec<u8>)>,
    fps: f32,
    output_path: &Path,
) -> Result<VfExportStats, ExportError> {
    let (bytes, stats) = export_vf_bytes_with_media(raw_project, asset_base_dir, in_memory_media, fps)?;
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(output_path, &bytes)?;
    Ok(stats)
}

/// Encodes a VectorFilm scene JSON into in-memory `VF02` `.vf` bytes.
pub fn export_vf_bytes(
    raw_project: &serde_json::Value,
    asset_base_dir: &Path,
    fps: f32,
) -> Result<(Vec<u8>, VfExportStats), ExportError> {
    export_vf_bytes_with_media(raw_project, asset_base_dir, &HashMap::new(), fps)
}

/// Encodes a VectorFilm scene JSON + in-memory media into `VF02` zero-Base64 binary bytes.
pub fn export_vf_bytes_with_media(
    raw_project: &serde_json::Value,
    asset_base_dir: &Path,
    in_memory_media: &HashMap<String, (String, Vec<u8>)>,
    fps: f32,
) -> Result<(Vec<u8>, VfExportStats), ExportError> {
    if !fps.is_finite() || fps <= 0.0 {
        return Err(ExportError::InvalidFps(fps));
    }

    let mut bundled = raw_project.clone();
    let mut media_chunks: Vec<(String, Vec<u8>)> = Vec::new();
    let mut media_index: HashMap<String, usize> = HashMap::new();

    let mut pack_source = |src: &str| -> Option<String> {
        if src.starts_with("vf://") || src.starts_with("http://") || src.starts_with("https://") {
            return None;
        }
        if let Some(&idx) = media_index.get(src) {
            return Some(format!("vf://{idx}"));
        }
        // Handle pre-existing data: URIs by decoding back to raw binary (eliminates Base64 bloat!)
        if let Some(rest) = src.strip_prefix("data:") {
            if let Some((meta, b64)) = rest.split_once(";base64,") {
                if let Ok(raw) = base64::engine::general_purpose::STANDARD.decode(b64) {
                    let idx = media_chunks.len();
                    media_chunks.push((meta.to_string(), raw));
                    media_index.insert(src.to_string(), idx);
                    return Some(format!("vf://{idx}"));
                }
            }
            return None;
        }
        // Check in-memory media map first, then disk
        if let Some((mime, raw)) = in_memory_media.get(src) {
            let idx = media_chunks.len();
            media_chunks.push((mime.clone(), raw.clone()));
            media_index.insert(src.to_string(), idx);
            return Some(format!("vf://{idx}"));
        }
        let p = asset_base_dir.join(src);
        if let Ok(raw) = fs::read(&p) {
            let idx = media_chunks.len();
            media_chunks.push((guess_mime(src).to_string(), raw));
            media_index.insert(src.to_string(), idx);
            return Some(format!("vf://{idx}"));
        }
        None
    };

    if let Some(audio_arr) = bundled.get_mut("audio").and_then(|v| v.as_array_mut()) {
        for track in audio_arr.iter_mut() {
            if let Some(src) = track.get("source").and_then(|s| s.as_str()).map(|s| s.to_string()) {
                if let Some(ptr) = pack_source(&src) {
                    track["source"] = serde_json::Value::String(ptr);
                }
            }
        }
    }

    let mut pack_layers = |layers: &mut Vec<serde_json::Value>| {
        for l in layers.iter_mut() {
            for field in ["video", "image"] {
                if let Some(src) = l
                    .get(field)
                    .and_then(|v| v.get("source"))
                    .and_then(|s| s.as_str())
                    .map(|s| s.to_string())
                {
                    if let Some(ptr) = pack_source(&src) {
                        if let Some(obj) = l.get_mut(field).and_then(|v| v.as_object_mut()) {
                            obj.insert("source".to_string(), serde_json::Value::String(ptr));
                        }
                    }
                }
            }
        }
    };
    if let Some(syms) = bundled.get_mut("symbols").and_then(|v| v.as_array_mut()) {
        for sym in syms.iter_mut() {
            if let Some(layers) = sym.get_mut("layers").and_then(|v| v.as_array_mut()) {
                pack_layers(layers);
            }
        }
    }
    if let Some(shots) = bundled.get_mut("shots").and_then(|v| v.as_array_mut()) {
        for shot in shots.iter_mut() {
            if let Some(layers) = shot.get_mut("layers").and_then(|v| v.as_array_mut()) {
                pack_layers(layers);
            }
        }
    }
    drop(pack_layers);
    if let Some(syms) = bundled.get_mut("symbols").and_then(|v| v.as_array_mut()) {
        for sym in syms.iter_mut() {
            if let Some(parts) = sym.get_mut("parts").and_then(|v| v.as_array_mut()) {
                for p in parts.iter_mut() {
                    if let Some(fill) = p
                        .get_mut("shape")
                        .and_then(|s| s.get_mut("fill"))
                        .and_then(|f| f.as_object_mut())
                    {
                        if fill.get("kind").and_then(|k| k.as_str()) == Some("bitmap") {
                            if let Some(src) = fill.get("source").and_then(|s| s.as_str()).map(|s| s.to_string()) {
                                if let Some(ptr) = pack_source(&src) {
                                    fill.insert("source".to_string(), serde_json::Value::String(ptr));
                                }
                            }
                        }
                    }
                }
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

    // Strip all null/empty/default JSON fields before zlib compression (~60-75% raw JSON reduction!)
    strip_default_json_fields(&mut bundled);

    let raw_bytes = serde_json::to_vec(&bundled)
        .map_err(|e| ExportError::Io(std::io::Error::new(std::io::ErrorKind::InvalidData, e)))?;

    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
    encoder.write_all(&raw_bytes)?;
    let compressed = encoder.finish()?;

    let media_bytes_total: usize = media_chunks.iter().map(|(_, b)| b.len()).sum();
    let mut out = Vec::with_capacity(VF_HEADER_LEN + compressed.len() + media_bytes_total + 64);
    out.extend_from_slice(VF_MAGIC_V2);
    out.push(VF_FLAG_ZLIB);
    out.push(0); // reserved
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&height.to_le_bytes());
    out.extend_from_slice(&fps_x100.to_le_bytes());
    out.extend_from_slice(&duration_ms.to_le_bytes());
    out.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
    out.extend_from_slice(&compressed);

    // Append Zero-Base64 Raw Binary Media Table
    let count_u16 = media_chunks.len().min(u16::MAX as usize) as u16;
    out.extend_from_slice(&count_u16.to_le_bytes());
    for (mime, raw) in media_chunks.iter().take(count_u16 as usize) {
        let mb = mime.as_bytes();
        let mlen = mb.len().min(255) as u8;
        out.push(mlen);
        out.extend_from_slice(&mb[..mlen as usize]);
        out.extend_from_slice(&(raw.len() as u32).to_le_bytes());
        out.extend_from_slice(raw);
    }

    let stats = VfExportStats {
        frames,
        raw_bytes: raw_bytes.len(),
        compressed_bytes: compressed.len(),
        media_chunks: count_u16 as usize,
        media_bytes: media_bytes_total,
        total_bytes: out.len(),
    };
    Ok((out, stats))
}

/// Recursively strips `null`, empty arrays/objects, and default runtime values from scene JSON.
pub fn strip_default_json_fields(v: &mut serde_json::Value) {
    match v {
        serde_json::Value::Array(arr) => {
            for item in arr.iter_mut() {
                strip_default_json_fields(item);
            }
        }
        serde_json::Value::Object(map) => {
            for val in map.values_mut() {
                strip_default_json_fields(val);
            }
            map.retain(|k, val| {
                // Always keep structural top-level / essential fields
                if matches!(k.as_str(), "shots" | "layers" | "parts" | "d" | "id" | "symbol" | "source") {
                    return !val.is_null();
                }
                match val {
                    serde_json::Value::Null => false,
                    serde_json::Value::Array(a) if a.is_empty() => false,
                    serde_json::Value::Object(o) if o.is_empty() => false,
                    serde_json::Value::String(s) => {
                        if s.is_empty() && k == "asset" {
                            return false;
                        }
                        if (k == "blend_mode" && s == "normal")
                            || (k == "anchor" && s == "top_left")
                            || (k == "play_mode" && s == "loop")
                            || (k == "loop_mode" && s == "none")
                        {
                            return false;
                        }
                        true
                    }
                    serde_json::Value::Bool(false)
                        if matches!(k.as_str(), "is_mask" | "screen_space" | "ground" | "loop_video") =>
                    {
                        false
                    }
                    serde_json::Value::Number(n) => {
                        if let Some(f) = n.as_f64() {
                            if f.abs() < 1e-6
                                && matches!(
                                    k.as_str(),
                                    "z" | "rotation"
                                        | "rotation_x"
                                        | "rotation_y"
                                        | "yaw"
                                        | "pitch"
                                        | "roll"
                                        | "perspective"
                                        | "time_offset"
                                        | "ground_offset"
                                        | "taper_start"
                                        | "taper_end"
                                        | "trim_start"
                                        | "trim_offset"
                                )
                            {
                                return false;
                            }
                            if (f - 1.0).abs() < 1e-6
                                && matches!(k.as_str(), "opacity" | "speed" | "trim_end")
                            {
                                return false;
                            }
                        }
                        true
                    }
                    serde_json::Value::Array(a) if a.len() == 2 => {
                        if k == "offset"
                            && a[0].as_f64().map(|x| x.abs() < 1e-6).unwrap_or(false)
                            && a[1].as_f64().map(|x| x.abs() < 1e-6).unwrap_or(false)
                        {
                            return false;
                        }
                        if k == "scale"
                            && a[0].as_f64().map(|x| (x - 1.0).abs() < 1e-6).unwrap_or(false)
                            && a[1].as_f64().map(|x| (x - 1.0).abs() < 1e-6).unwrap_or(false)
                        {
                            return false;
                        }
                        true
                    }
                    _ => true,
                }
            });
        }
        _ => {}
    }
}

/// Decodes a `VF01` or `VF02` `.vf` binary container back into its native scene JSON value
/// (plus raw binary media chunks for `VF02`).
pub fn decode_vf_bytes(bytes: &[u8]) -> Result<serde_json::Value, ExportError> {
    if bytes.len() < VF_HEADER_LEN || (&bytes[0..4] != VF_MAGIC_V1 && &bytes[0..4] != VF_MAGIC_V2) {
        return Err(ExportError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "invalid VF01/VF02 container header",
        )));
    }
    let flags = bytes[4];
    let payload_len = u32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]) as usize;
    if VF_HEADER_LEN + payload_len > bytes.len() {
        return Err(ExportError::Io(std::io::Error::new(
            std::io::ErrorKind::UnexpectedEof,
            "truncated VF payload",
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
    fn encodes_and_decodes_vf02_binary_container_with_raw_media() {
        let sample = serde_json::json!({
            "schema": "vectorfilm.scene/1.0",
            "project": "vf02_demo",
            "duration": 3.5,
            "canvas": { "width": 1280, "height": 720, "background": [15, 23, 42, 255] },
            "assets": [],
            "audio": [{ "id": "sfx1", "source": "swf_audio/test.mp3", "start": 0.0, "volume": 1.0, "kind": "sfx" }],
            "symbols": [],
            "shots": [{
                "id": "s1",
                "start": 0.0,
                "duration": 3.5,
                "camera": { "position": [0, 0], "zoom": 1.0 },
                "layers": []
            }]
        });

        let mut mem = HashMap::new();
        mem.insert(
            "swf_audio/test.mp3".to_string(),
            ("audio/mpeg".to_string(), vec![0xFF, 0xFB, 0x90, 0x00, 1, 2, 3, 4]),
        );

        let (bytes, stats) =
            export_vf_bytes_with_media(&sample, Path::new("."), &mem, 24.0).expect("export_vf");
        assert_eq!(&bytes[0..4], b"VF02");
        assert_eq!(bytes[4], VF_FLAG_ZLIB);
        assert_eq!(stats.frames, 84);
        assert_eq!(stats.media_chunks, 1);
        assert_eq!(stats.media_bytes, 8);

        let decoded = decode_vf_bytes(&bytes).expect("decode_vf");
        assert_eq!(decoded["project"], "vf02_demo");
        assert_eq!(decoded["audio"][0]["source"], "vf://0");
    }
}
