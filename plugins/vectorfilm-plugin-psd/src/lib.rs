//! Pure-Rust Adobe Photoshop (`.psd`) binary layer importer plugin for VectorFilm.
//!
//! Parses the 8BPS File Header, Color Mode, Image Resources, and Layer & Mask Info
//! section (layer bounds, opacity, blend mode, visibility flag, and Pascal layer names)
//! into a structured multi-layer `vectorfilm_core::Project` ready for rigging & animation.

use std::collections::HashMap;
use thiserror::Error;
use vectorfilm_core::plugin::{FormatImportOutput, FormatPlugin};
use vectorfilm_core::vector::{LoopMode, VectorFill, VectorShape};
use vectorfilm_core::{
    Anchor, Animated, BlendMode, Camera, Canvas, Layer, Project, Shot, Transform, Visibility,
};

#[derive(Debug, Error)]
pub enum PsdImportError {
    #[error("not a valid PSD file (missing 8BPS signature)")]
    InvalidSignature,
    #[error("truncated PSD binary data")]
    UnexpectedEof,
}

pub struct PsdFormatPlugin;

impl FormatPlugin for PsdFormatPlugin {
    fn id(&self) -> &'static str {
        "psd"
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["psd"]
    }

    fn can_import(&self) -> bool {
        true
    }

    fn import_bytes(&self, bytes: &[u8], name: &str) -> Result<FormatImportOutput, String> {
        let project = import_psd_bytes(bytes, name).map_err(|e| e.to_string())?;
        let layers = project.shots.first().map(|s| s.layers.len()).unwrap_or(0);
        Ok(FormatImportOutput {
            project,
            media: Vec::new(),
            summary: serde_json::json!({ "format": "psd", "layers": layers }),
        })
    }
}

struct BeReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> BeReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }
    fn read_u8(&mut self) -> Result<u8, PsdImportError> {
        let b = *self.data.get(self.pos).ok_or(PsdImportError::UnexpectedEof)?;
        self.pos += 1;
        Ok(b)
    }
    fn read_u16(&mut self) -> Result<u16, PsdImportError> {
        let b = self.read_slice(2)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }
    fn read_i16(&mut self) -> Result<i16, PsdImportError> {
        Ok(self.read_u16()? as i16)
    }
    fn read_u32(&mut self) -> Result<u32, PsdImportError> {
        let b = self.read_slice(4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn read_i32(&mut self) -> Result<i32, PsdImportError> {
        Ok(self.read_u32()? as i32)
    }
    fn read_slice(&mut self, len: usize) -> Result<&'a [u8], PsdImportError> {
        if self.pos + len > self.data.len() {
            return Err(PsdImportError::UnexpectedEof);
        }
        let s = &self.data[self.pos..self.pos + len];
        self.pos += len;
        Ok(s)
    }
    fn skip(&mut self, len: usize) -> Result<(), PsdImportError> {
        self.read_slice(len)?;
        Ok(())
    }
}

fn map_psd_blend(key: &[u8]) -> BlendMode {
    match key {
        b"mul " => BlendMode::Multiply,
        b"scrn" => BlendMode::Screen,
        b"over" => BlendMode::Overlay,
        b"dark" => BlendMode::Darken,
        b"lite" => BlendMode::Lighten,
        b"lddg" => BlendMode::Add,
        _ => BlendMode::Normal,
    }
}

/// Parses a binary `.psd` buffer into a multi-layer VectorFilm `Project`.
pub fn import_psd_bytes(bytes: &[u8], name: &str) -> Result<Project, PsdImportError> {
    let mut r = BeReader::new(bytes);
    let sig = r.read_slice(4)?;
    if sig != b"8BPS" {
        return Err(PsdImportError::InvalidSignature);
    }
    let _version = r.read_u16()?; // 1 = PSD
    r.skip(6)?; // reserved
    let _channels = r.read_u16()?;
    let height = r.read_u32()?.max(16);
    let width = r.read_u32()?.max(16);
    let _depth = r.read_u16()?;
    let _color_mode = r.read_u16()?;

    // Section 2: Color Mode Data
    let color_len = r.read_u32()? as usize;
    r.skip(color_len)?;

    // Section 3: Image Resources
    let res_len = r.read_u32()? as usize;
    r.skip(res_len)?;

    // Section 4: Layer and Mask Information
    let mut layers = Vec::new();
    let layer_mask_len = r.read_u32()? as usize;
    if layer_mask_len > 0 {
        let _layer_info_len = r.read_u32()? as usize;
        let raw_count = r.read_i16()?;
        let layer_count = raw_count.unsigned_abs() as usize;
        for idx in 0..layer_count {
            let top = r.read_i32()?;
            let left = r.read_i32()?;
            let bottom = r.read_i32()?;
            let right = r.read_i32()?;
            let num_ch = r.read_u16()? as usize;
            r.skip(num_ch * 6)?; // channel id (2) + length (4)
            let _blend_sig = r.read_slice(4)?; // "8BIM"
            let blend_key = r.read_slice(4)?;
            let opacity = r.read_u8()? as f32 / 255.0;
            let _clipping = r.read_u8()?;
            let flags = r.read_u8()?;
            let _filler = r.read_u8()?;
            let extra_len = r.read_u32()? as usize;
            let extra_end = r.pos + extra_len;

            // Layer mask data + blending ranges + Pascal name
            let mask_len = r.read_u32()? as usize;
            r.skip(mask_len)?;
            let ranges_len = r.read_u32()? as usize;
            r.skip(ranges_len)?;
            let name_len = r.read_u8()? as usize;
            let raw_name = r.read_slice(name_len)?;
            let lname = String::from_utf8_lossy(raw_name).trim().to_string();
            let id = if lname.is_empty() {
                format!("psd_layer_{}", idx + 1)
            } else {
                format!(
                    "{}_{}",
                    lname
                        .chars()
                        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                        .collect::<String>(),
                    idx + 1
                )
            };
            if extra_end > r.pos && extra_end <= bytes.len() {
                r.pos = extra_end;
            }

            let visible = (flags & 0x02) == 0;
            let lw = (right - left).max(1) as f32;
            let lh = (bottom - top).max(1) as f32;
            if !visible {
                continue;
            }
            layers.push(Layer {
                id,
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
                vector_shape: Some(VectorShape {
                    d: Some(format!("M0 0H{lw:.1}V{lh:.1}H0Z")),
                    path_keyframes: Vec::new(),
                    fill: Some(VectorFill::Solid {
                        color: Animated::Static([99, 102, 241, 180]),
                    }),
                    stroke: None,
                    deforms: Vec::new(),
                    loop_mode: LoopMode::None,
                }),
                symbol_instance: None,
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
                anchor: Anchor::TopLeft,
                behaviors: Vec::new(),
                transform: Transform {
                    position: Animated::Static([left as f32, top as f32]),
                    opacity: Animated::Static(opacity),
                    ..Default::default()
                },
                visibility: Visibility { from: 0.0, to: 3.0 },
                blend_mode: map_psd_blend(blend_key),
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
            });
        }
    }

    Ok(Project {
        schema: "vectorfilm.scene/v1".to_string(),
        project: name.to_string(),
        duration: 3.0,
        canvas: Canvas {
            width,
            height,
            background: [15, 23, 42, 255],
        },
        assets: Vec::new(),
        audio: Vec::new(),
        symbols: Vec::new(),
        glyph_fonts: HashMap::new(),
        state_machines: Vec::new(),
        data_bindings: Vec::new(),
        shots: vec![Shot {
            id: "psd_stage".to_string(),
            start: 0.0,
            duration: 3.0,
            background: Some([15, 23, 42, 255]),
            ground_y: None,
            transition_in: None,
            transition_out: None,
            camera: Camera::default(),
            skeletons: Vec::new(),
            physics_world: None,
            post_process: None,
            camera_shake: None,
            on_enter: Vec::new(),
            on_exit: Vec::new(),
            on_key: Vec::new(),
            on_event: Vec::new(),
            on_tick: Vec::new(),
            layers,
        }],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_synthetic_psd_with_named_layers() {
        let mut psd = Vec::new();
        psd.extend_from_slice(b"8BPS");
        psd.extend_from_slice(&1u16.to_be_bytes()); // version
        psd.extend_from_slice(&[0u8; 6]); // reserved
        psd.extend_from_slice(&4u16.to_be_bytes()); // channels
        psd.extend_from_slice(&720u32.to_be_bytes()); // height
        psd.extend_from_slice(&1280u32.to_be_bytes()); // width
        psd.extend_from_slice(&8u16.to_be_bytes()); // depth
        psd.extend_from_slice(&3u16.to_be_bytes()); // RGB
        psd.extend_from_slice(&0u32.to_be_bytes()); // color mode len
        psd.extend_from_slice(&0u32.to_be_bytes()); // image resources len

        // Layer record: "Head" at (100, 50, 220, 170)
        let mut linfo = Vec::new();
        linfo.extend_from_slice(&1i16.to_be_bytes()); // 1 layer
        linfo.extend_from_slice(&50i32.to_be_bytes()); // top
        linfo.extend_from_slice(&100i32.to_be_bytes()); // left
        linfo.extend_from_slice(&170i32.to_be_bytes()); // bottom
        linfo.extend_from_slice(&220i32.to_be_bytes()); // right
        linfo.extend_from_slice(&0u16.to_be_bytes()); // 0 channels
        linfo.extend_from_slice(b"8BIM");
        linfo.extend_from_slice(b"mul ");
        linfo.push(255); // opacity
        linfo.push(0); // clipping
        linfo.push(0); // visible
        linfo.push(0); // filler
        let mut extra = Vec::new();
        extra.extend_from_slice(&0u32.to_be_bytes()); // mask len
        extra.extend_from_slice(&0u32.to_be_bytes()); // ranges len
        extra.push(4);
        extra.extend_from_slice(b"Head");
        extra.extend_from_slice(&[0u8; 3]); // pad to multiple of 4
        linfo.extend_from_slice(&(extra.len() as u32).to_be_bytes());
        linfo.extend_from_slice(&extra);

        let total_lm = 4 + linfo.len();
        psd.extend_from_slice(&(total_lm as u32).to_be_bytes());
        psd.extend_from_slice(&(linfo.len() as u32).to_be_bytes());
        psd.extend_from_slice(&linfo);

        let plugin = PsdFormatPlugin;
        let out = plugin.import_bytes(&psd, "char_psd").unwrap();
        out.project.validate().expect("psd project must validate");
        assert_eq!(out.project.shots[0].layers.len(), 1);
        assert_eq!(out.project.shots[0].layers[0].id, "Head_1");
        assert_eq!(out.project.shots[0].layers[0].blend_mode, BlendMode::Multiply);
    }
}
