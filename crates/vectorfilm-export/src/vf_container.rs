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
/// Header-embedded cover thumbnail (`mime_len: u8` + `mime_utf8` + `data_len: u32` + raw WebP/PNG bytes)
/// stored immediately after the 20-byte header and BEFORE compressed scene JSON for O(1) zero-decompression extraction.
pub const VF_FLAG_HAS_COVER: u8 = 0x02;
/// Precompiled binary `Float32` Bezier path bytecode pool (`"vfp://0"`, `"vfp://1"`, ...) appended after
/// the media table — eliminates string SVG `d` JSON bloat and browser regex/string parsing!
pub const VF_FLAG_PATH_POOL: u8 = 0x04;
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
    export_vf_bytes_with_cover(raw_project, asset_base_dir, in_memory_media, fps, None)
}

/// Encodes a VectorFilm scene JSON + in-memory media + optional header-embedded cover image
/// (`(mime, raw_bytes)`, e.g. `("image/webp", bytes)` or `("image/png", bytes)`) into `VF02`.
pub fn export_vf_bytes_with_cover(
    raw_project: &serde_json::Value,
    asset_base_dir: &Path,
    in_memory_media: &HashMap<String, (String, Vec<u8>)>,
    fps: f32,
    cover: Option<(&str, &[u8])>,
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
    if let Some(assets_arr) = bundled.get_mut("assets").and_then(|v| v.as_array_mut()) {
        for asset in assets_arr.iter_mut() {
            if let Some(src) = asset.get("source").and_then(|s| s.as_str()).map(|s| s.to_string()) {
                if let Some(ptr) = pack_source(&src) {
                    asset["source"] = serde_json::Value::String(ptr);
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

    // Compile & deduplicate static SVG `d` paths into binary Float32 Bezier bytecode pool (`vfp://N`)!
    let enable_path_pool = std::env::var("VECTORFILM_VF_PATH_POOL")
        .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
        .unwrap_or(true);
    let mut path_pool: Vec<Vec<u8>> = Vec::new();
    if enable_path_pool {
        let mut path_dedup: HashMap<String, usize> = HashMap::new();
        compile_paths_in_scene(&mut bundled, &mut path_pool, &mut path_dedup);
    }
    let compressed_path_pool = if !path_pool.is_empty() {
        let mut raw_pool = Vec::with_capacity(4 + path_pool.len() * 64);
        raw_pool.extend_from_slice(&(path_pool.len() as u32).to_le_bytes());
        for bc in &path_pool {
            raw_pool.extend_from_slice(&(bc.len() as u32).to_le_bytes());
            raw_pool.extend_from_slice(bc);
        }
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::best());
        enc.write_all(&raw_pool)?;
        Some(enc.finish()?)
    } else {
        None
    };

    let raw_bytes = serde_json::to_vec(&bundled)
        .map_err(|e| ExportError::Io(std::io::Error::new(std::io::ErrorKind::InvalidData, e)))?;

    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
    encoder.write_all(&raw_bytes)?;
    let compressed = encoder.finish()?;

    let media_bytes_total: usize = media_chunks.iter().map(|(_, b)| b.len()).sum();
    let cover_extra = cover.map(|(m, b)| 1 + m.len().min(255) + 4 + b.len()).unwrap_or(0);
    let pool_extra = compressed_path_pool.as_ref().map(|p| 4 + p.len()).unwrap_or(0);
    let mut out = Vec::with_capacity(VF_HEADER_LEN + cover_extra + compressed.len() + media_bytes_total + pool_extra + 64);
    let flags = VF_FLAG_ZLIB
        | if cover.is_some() { VF_FLAG_HAS_COVER } else { 0 }
        | if compressed_path_pool.is_some() { VF_FLAG_PATH_POOL } else { 0 };
    out.extend_from_slice(VF_MAGIC_V2);
    out.push(flags);
    out.push(0); // reserved
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&height.to_le_bytes());
    out.extend_from_slice(&fps_x100.to_le_bytes());
    out.extend_from_slice(&duration_ms.to_le_bytes());
    out.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
    if let Some((cover_mime, cover_bytes)) = cover {
        let mb = cover_mime.as_bytes();
        let mlen = mb.len().min(255) as u8;
        out.push(mlen);
        out.extend_from_slice(&mb[..mlen as usize]);
        out.extend_from_slice(&(cover_bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(cover_bytes);
    }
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

    // Append Zlib-compressed Binary Float32 Path Bytecode Pool (when VF_FLAG_PATH_POOL is set)
    if let Some(pool_z) = &compressed_path_pool {
        out.extend_from_slice(&(pool_z.len() as u32).to_le_bytes());
        out.extend_from_slice(pool_z);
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

/// Extracts the header-embedded cover image `(mime, bytes)` from a `VF02` container
/// in O(1) without decompressing the scene JSON. Also accepts `.vf.png` / `.vf.webp` live images.
pub fn extract_vf_cover(bytes: &[u8]) -> Result<Option<(String, Vec<u8>)>, ExportError> {
    if bytes.len() >= 8 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" {
        return Ok(Some(("image/png".to_string(), bytes.to_vec())));
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Ok(Some(("image/webp".to_string(), bytes.to_vec())));
    }
    if bytes.len() < VF_HEADER_LEN || (&bytes[0..4] != VF_MAGIC_V1 && &bytes[0..4] != VF_MAGIC_V2) {
        return Err(ExportError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "invalid VF01/VF02 container header",
        )));
    }
    let flags = bytes[4];
    if (flags & VF_FLAG_HAS_COVER) == 0 {
        return Ok(None);
    }
    let mut off = VF_HEADER_LEN;
    if off >= bytes.len() {
        return Err(ExportError::Io(std::io::Error::new(
            std::io::ErrorKind::UnexpectedEof,
            "truncated VF cover mime length",
        )));
    }
    let mlen = bytes[off] as usize;
    off += 1;
    if off + mlen + 4 > bytes.len() {
        return Err(ExportError::Io(std::io::Error::new(
            std::io::ErrorKind::UnexpectedEof,
            "truncated VF cover header",
        )));
    }
    let mime = String::from_utf8_lossy(&bytes[off..off + mlen]).to_string();
    off += mlen;
    let dlen = u32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]]) as usize;
    off += 4;
    if off + dlen > bytes.len() {
        return Err(ExportError::Io(std::io::Error::new(
            std::io::ErrorKind::UnexpectedEof,
            "truncated VF cover data",
        )));
    }
    Ok(Some((mime, bytes[off..off + dlen].to_vec())))
}

fn png_crc32(chunk_type: &[u8; 4], data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in chunk_type.iter().chain(data.iter()) {
        crc ^= b as u32;
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

/// Wraps a `VF02` binary inside a standard PNG image (`vf02` ancillary chunk before `IEND`).
/// Displays as a normal PNG cover image everywhere (OS, Web `<img>`, WeChat, iOS Photos),
/// and plays as 60fps interactive vector animation in VectorFilm / VectorReel.
pub fn encode_live_png(png_bytes: &[u8], vf_bytes: &[u8]) -> Result<Vec<u8>, ExportError> {
    if png_bytes.len() < 20 || &png_bytes[0..8] != b"\x89PNG\r\n\x1a\n" {
        return Err(ExportError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "invalid PNG header for live vector image",
        )));
    }
    let mut pos = 8usize;
    let mut iend_pos = None;
    while pos + 12 <= png_bytes.len() {
        let len = u32::from_be_bytes([
            png_bytes[pos],
            png_bytes[pos + 1],
            png_bytes[pos + 2],
            png_bytes[pos + 3],
        ]) as usize;
        let ctype = &png_bytes[pos + 4..pos + 8];
        if ctype == b"IEND" {
            iend_pos = Some(pos);
            break;
        }
        pos = pos.saturating_add(12 + len);
    }
    let insert_at = iend_pos.ok_or_else(|| {
        ExportError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "PNG missing IEND chunk",
        ))
    })?;

    let mut out = Vec::with_capacity(png_bytes.len() + vf_bytes.len() + 12);
    out.extend_from_slice(&png_bytes[..insert_at]);
    out.extend_from_slice(&(vf_bytes.len() as u32).to_be_bytes());
    out.extend_from_slice(b"vf02");
    out.extend_from_slice(vf_bytes);
    out.extend_from_slice(&png_crc32(b"vf02", vf_bytes).to_be_bytes());
    out.extend_from_slice(&png_bytes[insert_at..]);
    Ok(out)
}

/// Wraps a `VF02` binary inside a standard WebP image (`VF02` RIFF chunk appended at tail).
pub fn encode_live_webp(webp_bytes: &[u8], vf_bytes: &[u8]) -> Result<Vec<u8>, ExportError> {
    if webp_bytes.len() < 12 || &webp_bytes[0..4] != b"RIFF" || &webp_bytes[8..12] != b"WEBP" {
        return Err(ExportError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "invalid WebP RIFF header for live vector image",
        )));
    }
    let pad = vf_bytes.len() & 1;
    let mut out = Vec::with_capacity(webp_bytes.len() + 8 + vf_bytes.len() + pad);
    out.extend_from_slice(webp_bytes);
    // Ensure existing RIFF body is even-aligned before appending chunk
    if (out.len() & 1) == 1 {
        out.push(0);
    }
    out.extend_from_slice(b"VF02");
    out.extend_from_slice(&(vf_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(vf_bytes);
    if pad == 1 {
        out.push(0);
    }
    let riff_size = (out.len() - 8) as u32;
    out[4..8].copy_from_slice(&riff_size.to_le_bytes());
    Ok(out)
}

/// Extracts an embedded `VF02` binary from either a `.vf.png` (`vf02` chunk) or `.vf.webp` (`VF02` RIFF chunk).
pub fn extract_vf_from_live_image(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() >= 20 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" {
        let mut pos = 8usize;
        while pos + 12 <= bytes.len() {
            let len = u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]]) as usize;
            let ctype = &bytes[pos + 4..pos + 8];
            if pos + 12 + len > bytes.len() {
                break;
            }
            if ctype == b"vf02" {
                return Some(bytes[pos + 8..pos + 8 + len].to_vec());
            }
            if ctype == b"IEND" {
                break;
            }
            pos += 12 + len;
        }
        return None;
    }
    if bytes.len() >= 20 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        let mut pos = 12usize;
        while pos + 8 <= bytes.len() {
            let ctype = &bytes[pos..pos + 4];
            let len = u32::from_le_bytes([bytes[pos + 4], bytes[pos + 5], bytes[pos + 6], bytes[pos + 7]]) as usize;
            if pos + 8 + len > bytes.len() {
                break;
            }
            if ctype == b"VF02" {
                return Some(bytes[pos + 8..pos + 8 + len].to_vec());
            }
            pos += 8 + len + (len & 1);
        }
    }
    None
}

/// Decodes a `VF01`/`VF02` `.vf` binary container (or `.vf.png`/`.vf.webp` live image)
/// back into its native scene JSON value.
pub fn decode_vf_bytes(bytes: &[u8]) -> Result<serde_json::Value, ExportError> {
    let owned;
    let buf = if let Some(inner) = extract_vf_from_live_image(bytes) {
        owned = inner;
        owned.as_slice()
    } else {
        bytes
    };
    if buf.len() < VF_HEADER_LEN || (&buf[0..4] != VF_MAGIC_V1 && &buf[0..4] != VF_MAGIC_V2) {
        return Err(ExportError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "invalid VF01/VF02 container header",
        )));
    }
    let flags = buf[4];
    let payload_len = u32::from_le_bytes([buf[16], buf[17], buf[18], buf[19]]) as usize;
    let mut off = VF_HEADER_LEN;
    if (flags & VF_FLAG_HAS_COVER) != 0 {
        if off >= buf.len() {
            return Err(ExportError::Io(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "truncated VF cover",
            )));
        }
        let mlen = buf[off] as usize;
        off += 1;
        if off + mlen + 4 > buf.len() {
            return Err(ExportError::Io(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "truncated VF cover header",
            )));
        }
        off += mlen;
        let dlen = u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]]) as usize;
        off += 4 + dlen;
    }
    if off + payload_len > buf.len() {
        return Err(ExportError::Io(std::io::Error::new(
            std::io::ErrorKind::UnexpectedEof,
            "truncated VF payload",
        )));
    }
    let payload = &buf[off..off + payload_len];
    let json_bytes = if (flags & VF_FLAG_ZLIB) != 0 {
        let mut decoder = ZlibDecoder::new(payload);
        let mut out = Vec::new();
        decoder.read_to_end(&mut out)?;
        out
    } else {
        payload.to_vec()
    };
    let mut scene: serde_json::Value = serde_json::from_slice(&json_bytes)
        .map_err(|e| ExportError::Io(std::io::Error::new(std::io::ErrorKind::InvalidData, e)))?;

    // If VF_FLAG_PATH_POOL is present, skip media table and restore `"vfp://N"` back to SVG `d` strings
    if (flags & VF_FLAG_PATH_POOL) != 0 {
        let mut m_off = off + payload_len;
        if m_off + 2 <= buf.len() {
            let media_count = u16::from_le_bytes([buf[m_off], buf[m_off + 1]]) as usize;
            m_off += 2;
            for _ in 0..media_count {
                if m_off >= buf.len() {
                    break;
                }
                let mlen = buf[m_off] as usize;
                m_off += 1 + mlen;
                if m_off + 4 > buf.len() {
                    break;
                }
                let dlen = u32::from_le_bytes([buf[m_off], buf[m_off + 1], buf[m_off + 2], buf[m_off + 3]]) as usize;
                m_off += 4 + dlen;
            }
            if m_off + 4 <= buf.len() {
                let pool_z_len =
                    u32::from_le_bytes([buf[m_off], buf[m_off + 1], buf[m_off + 2], buf[m_off + 3]]) as usize;
                m_off += 4;
                if m_off + pool_z_len <= buf.len() {
                    let mut dec = ZlibDecoder::new(&buf[m_off..m_off + pool_z_len]);
                    let mut raw_pool = Vec::new();
                    dec.read_to_end(&mut raw_pool)?;
                    if raw_pool.len() >= 4 {
                        let pcount =
                            u32::from_le_bytes([raw_pool[0], raw_pool[1], raw_pool[2], raw_pool[3]]) as usize;
                        let mut p_off = 4usize;
                        let mut restored = Vec::with_capacity(pcount);
                        for _ in 0..pcount {
                            if p_off + 4 > raw_pool.len() {
                                break;
                            }
                            let blen = u32::from_le_bytes([
                                raw_pool[p_off],
                                raw_pool[p_off + 1],
                                raw_pool[p_off + 2],
                                raw_pool[p_off + 3],
                            ]) as usize;
                            p_off += 4;
                            if p_off + blen > raw_pool.len() {
                                break;
                            }
                            restored.push(decode_bezier_bytecode_to_svg_d(&raw_pool[p_off..p_off + blen]));
                            p_off += blen;
                        }
                        restore_vfp_refs(&mut scene, &restored);
                    }
                }
            }
        }
    }
    Ok(scene)
}

fn encode_bezier_bytecode(bp: &vectorfilm_core::vector::BezierPath) -> Vec<u8> {
    let mut out = Vec::with_capacity(1 + 8 + bp.segments.len() * 25 + 1);
    for sub in std::iter::once(bp).chain(bp.subpaths.iter()) {
        out.push(0x01); // MoveTo
        out.extend_from_slice(&sub.start[0].to_le_bytes());
        out.extend_from_slice(&sub.start[1].to_le_bytes());
        for seg in &sub.segments {
            out.push(0x02); // CubicTo
            out.extend_from_slice(&seg.ctrl1[0].to_le_bytes());
            out.extend_from_slice(&seg.ctrl1[1].to_le_bytes());
            out.extend_from_slice(&seg.ctrl2[0].to_le_bytes());
            out.extend_from_slice(&seg.ctrl2[1].to_le_bytes());
            out.extend_from_slice(&seg.to[0].to_le_bytes());
            out.extend_from_slice(&seg.to[1].to_le_bytes());
        }
        if sub.closed {
            out.push(0x03); // ClosePath
        }
    }
    out
}

fn decode_bezier_bytecode_to_svg_d(bc: &[u8]) -> String {
    let mut d = String::new();
    let mut i = 0usize;
    let rd = |b: &[u8], o: usize| f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    while i < bc.len() {
        match bc[i] {
            0x01 if i + 9 <= bc.len() => {
                if !d.is_empty() {
                    d.push(' ');
                }
                d.push_str(&format!("M {} {}", rd(bc, i + 1), rd(bc, i + 5)));
                i += 9;
            }
            0x02 if i + 25 <= bc.len() => {
                d.push_str(&format!(
                    " C {} {} {} {} {} {}",
                    rd(bc, i + 1),
                    rd(bc, i + 5),
                    rd(bc, i + 9),
                    rd(bc, i + 13),
                    rd(bc, i + 17),
                    rd(bc, i + 21)
                ));
                i += 25;
            }
            0x03 => {
                d.push_str(" Z");
                i += 1;
            }
            _ => break,
        }
    }
    d
}

fn compile_shape_d(
    vs: &mut serde_json::Value,
    pool: &mut Vec<Vec<u8>>,
    dedup: &mut HashMap<String, usize>,
) {
    // Keep original string `d` if stroke uses trim/taper (which may inspect raw subpaths)
    if let Some(st) = vs.get("stroke").and_then(|s| s.as_object()) {
        if st.contains_key("trim_start")
            || st.contains_key("trim_end")
            || st.contains_key("taper_start")
            || st.contains_key("taper_end")
        {
            return;
        }
    }
    let Some(d_str) = vs.get("d").and_then(|d| d.as_str()).map(|s| s.to_string()) else {
        return;
    };
    if d_str.starts_with("vfp://") || d_str.len() < 12 {
        return;
    }
    if let Some(&idx) = dedup.get(&d_str) {
        vs["d"] = serde_json::Value::String(format!("vfp://{idx}"));
        return;
    }
    if let Ok(bp) = vectorfilm_core::vector::BezierPath::from_svg_d(&d_str) {
        let idx = pool.len();
        pool.push(encode_bezier_bytecode(&bp));
        dedup.insert(d_str, idx);
        vs["d"] = serde_json::Value::String(format!("vfp://{idx}"));
    }
}

fn compile_paths_in_layers(
    layers: &mut [serde_json::Value],
    pool: &mut Vec<Vec<u8>>,
    dedup: &mut HashMap<String, usize>,
) {
    for l in layers.iter_mut() {
        if let Some(vs) = l.get_mut("vector_shape") {
            compile_shape_d(vs, pool, dedup);
        }
        if let Some(d_str) = l.get("clip_mask_d").and_then(|d| d.as_str()).map(|s| s.to_string()) {
            if !d_str.starts_with("vfp://") && d_str.len() >= 12 {
                if let Some(&idx) = dedup.get(&d_str) {
                    l["clip_mask_d"] = serde_json::Value::String(format!("vfp://{idx}"));
                } else if let Ok(bp) = vectorfilm_core::vector::BezierPath::from_svg_d(&d_str) {
                    let idx = pool.len();
                    pool.push(encode_bezier_bytecode(&bp));
                    dedup.insert(d_str, idx);
                    l["clip_mask_d"] = serde_json::Value::String(format!("vfp://{idx}"));
                }
            }
        }
    }
}

fn compile_paths_in_scene(
    scene: &mut serde_json::Value,
    pool: &mut Vec<Vec<u8>>,
    dedup: &mut HashMap<String, usize>,
) {
    if let Some(shots) = scene.get_mut("shots").and_then(|v| v.as_array_mut()) {
        for s in shots {
            if let Some(layers) = s.get_mut("layers").and_then(|v| v.as_array_mut()) {
                compile_paths_in_layers(layers, pool, dedup);
            }
        }
    }
    if let Some(syms) = scene.get_mut("symbols").and_then(|v| v.as_array_mut()) {
        for sym in syms {
            if let Some(layers) = sym.get_mut("layers").and_then(|v| v.as_array_mut()) {
                compile_paths_in_layers(layers, pool, dedup);
            }
            if let Some(parts) = sym.get_mut("parts").and_then(|v| v.as_array_mut()) {
                for p in parts {
                    if let Some(vs) = p.get_mut("shape") {
                        compile_shape_d(vs, pool, dedup);
                    }
                }
            }
        }
    }
}

fn restore_vfp_refs(node: &mut serde_json::Value, restored: &[String]) {
    match node {
        serde_json::Value::Array(arr) => {
            for item in arr {
                restore_vfp_refs(item, restored);
            }
        }
        serde_json::Value::Object(map) => {
            for (k, val) in map.iter_mut() {
                if k == "d" || k == "clip_mask_d" {
                    if let Some(s) = val.as_str() {
                        if let Some(num) = s.strip_prefix("vfp://") {
                            if let Ok(idx) = num.parse::<usize>() {
                                if let Some(orig) = restored.get(idx) {
                                    *val = serde_json::Value::String(orig.clone());
                                    continue;
                                }
                            }
                        }
                    }
                }
                restore_vfp_refs(val, restored);
            }
        }
        _ => {}
    }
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
        assert!(extract_vf_cover(&bytes).unwrap().is_none());
    }

    #[test]
    fn encodes_vf02_with_cover_and_live_png_webp_polyglots() {
        let sample = serde_json::json!({
            "schema": "vectorfilm.scene/1.0",
            "project": "cover_live_demo",
            "duration": 2.0,
            "canvas": { "width": 720, "height": 1280, "background": [0, 0, 0, 255] },
            "shots": [{ "id": "s1", "start": 0.0, "duration": 2.0, "layers": [] }]
        });
        let fake_webp = b"RIFF\x10\x00\x00\x00WEBPVP8 \x04\x00\x00\x00ABCD";
        let (vf_with_cover, _) = export_vf_bytes_with_cover(
            &sample,
            Path::new("."),
            &HashMap::new(),
            24.0,
            Some(("image/webp", fake_webp)),
        )
        .expect("export with cover");
        assert_eq!(vf_with_cover[4], VF_FLAG_ZLIB | VF_FLAG_HAS_COVER);

        // Zero-decompression cover extraction
        let (mime, cov) = extract_vf_cover(&vf_with_cover).unwrap().expect("cover");
        assert_eq!(mime, "image/webp");
        assert_eq!(cov, fake_webp);

        // Decode scene transparently skipping cover
        let decoded = decode_vf_bytes(&vf_with_cover).expect("decode with cover");
        assert_eq!(decoded["project"], "cover_live_demo");

        // Live WebP polyglot roundtrip
        let live_webp = encode_live_webp(fake_webp, &vf_with_cover).expect("live webp");
        assert_eq!(&live_webp[0..4], b"RIFF");
        assert_eq!(&live_webp[8..12], b"WEBP");
        let dec_webp = decode_vf_bytes(&live_webp).expect("decode live webp");
        assert_eq!(dec_webp["project"], "cover_live_demo");

        // Live PNG polyglot roundtrip (minimal valid 1x1 PNG header + IEND)
        let mut min_png = Vec::new();
        min_png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        min_png.extend_from_slice(&0u32.to_be_bytes());
        min_png.extend_from_slice(b"IEND");
        min_png.extend_from_slice(&png_crc32(b"IEND", &[]).to_be_bytes());
        let live_png = encode_live_png(&min_png, &vf_with_cover).expect("live png");
        assert_eq!(&live_png[0..8], b"\x89PNG\r\n\x1a\n");
        let dec_png = decode_vf_bytes(&live_png).expect("decode live png");
        assert_eq!(dec_png["project"], "cover_live_demo");
    }

    #[test]
    fn compiles_and_roundtrips_binary_float32_path_bytecode_pool() {
        let sample = serde_json::json!({
            "schema": "vectorfilm.scene/1.0",
            "project": "bytecode_demo",
            "duration": 2.0,
            "canvas": { "width": 720, "height": 1280, "background": [0, 0, 0, 255] },
            "shots": [{
                "id": "s1",
                "start": 0.0,
                "duration": 2.0,
                "layers": [
                    { "id": "l1", "vector_shape": { "d": "M 0 -50 L 50 50 L -50 50 Z", "fill": { "kind": "solid", "color": [255, 0, 0, 255] } } },
                    { "id": "l2_dup", "vector_shape": { "d": "M 0 -50 L 50 50 L -50 50 Z", "fill": { "kind": "solid", "color": [0, 255, 0, 255] } } }
                ]
            }]
        });
        let (vf_bytes, _) = export_vf_bytes_with_media(&sample, Path::new("."), &HashMap::new(), 24.0).expect("export");
        assert_ne!(vf_bytes[4] & VF_FLAG_PATH_POOL, 0, "expected VF_FLAG_PATH_POOL (0x04)");
        let decoded = decode_vf_bytes(&vf_bytes).expect("decode");
        let d1 = decoded["shots"][0]["layers"][0]["vector_shape"]["d"].as_str().unwrap();
        let d2 = decoded["shots"][0]["layers"][1]["vector_shape"]["d"].as_str().unwrap();
        assert!(d1.starts_with("M 0 -50"), "got: {d1}");
        assert_eq!(d1, d2);
    }
}
