//! Pure-Rust Adobe Photoshop (`.psd`) binary layer importer plugin for VectorFilm.
//!
//! Parses the 8BPS File Header, Color Mode, Image Resources, and Layer & Mask Info
//! section (layer bounds, opacity, blend mode, visibility flag, and Pascal layer names)
//! into a structured multi-layer `vectorfilm_core::Project` ready for rigging & animation.

use psd::Psd;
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
    #[error("failed to parse PSD via `psd` crate: {0}")]
    ParseError(String),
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

fn map_psd_blend_mode(mode_dbg: &str) -> BlendMode {
    match mode_dbg {
        "Multiply" => BlendMode::Multiply,
        "Screen" => BlendMode::Screen,
        "Overlay" => BlendMode::Overlay,
        "Darken" => BlendMode::Darken,
        "Lighten" => BlendMode::Lighten,
        "LinearDodge" => BlendMode::Add,
        _ => BlendMode::Normal,
    }
}

/// Parses a binary `.psd` buffer into a multi-layer VectorFilm `Project` using the mature `psd` crate.
pub fn import_psd_bytes(bytes: &[u8], name: &str) -> Result<Project, PsdImportError> {
    if bytes.len() < 4 || &bytes[0..4] != b"8BPS" {
        return Err(PsdImportError::InvalidSignature);
    }
    let psd = Psd::from_bytes(bytes).map_err(|e| PsdImportError::ParseError(e.to_string()))?;
    let width = psd.width().max(16);
    let height = psd.height().max(16);

    let mut layers = Vec::new();
    for (idx, layer) in psd.layers().iter().enumerate() {
        // Note: in `psd` 0.3.5, bit 1 of the Adobe PSD flags byte (which marks a layer *hidden* per Adobe spec)
        // is exposed as `layer.visible() == true`, so `layer.visible() == false` denotes a visible layer.
        if layer.visible() {
            continue;
        }
        let lname = layer.name().trim();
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
        let left = layer.layer_left() as f32;
        let top = layer.layer_top() as f32;
        let lw = (layer.layer_right() - layer.layer_left()).max(1) as f32;
        let lh = (layer.layer_bottom() - layer.layer_top()).max(1) as f32;
        let opacity = (layer.opacity() as f32 / 255.0).clamp(0.0, 1.0);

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
                position: Animated::Static([left, top]),
                opacity: Animated::Static(opacity),
                ..Default::default()
            },
            visibility: Visibility { from: 0.0, to: 3.0 },
            blend_mode: map_psd_blend_mode(&format!("{:?}", layer.blend_mode())),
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
        tracks: Vec::new(),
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
        psd.extend_from_slice(&3u16.to_be_bytes()); // channels (RGB)
        psd.extend_from_slice(&16u32.to_be_bytes()); // height
        psd.extend_from_slice(&16u32.to_be_bytes()); // width
        psd.extend_from_slice(&8u16.to_be_bytes()); // depth
        psd.extend_from_slice(&3u16.to_be_bytes()); // RGB
        psd.extend_from_slice(&0u32.to_be_bytes()); // color mode len
        psd.extend_from_slice(&0u32.to_be_bytes()); // image resources len

        // Layer record: "Head" at (2, 2, 10, 10) with 3 RGB channels (8x8 = 64 bytes each + 2-byte compression header)
        let mut linfo = Vec::new();
        linfo.extend_from_slice(&1i16.to_be_bytes()); // 1 layer
        linfo.extend_from_slice(&2i32.to_be_bytes()); // top
        linfo.extend_from_slice(&2i32.to_be_bytes()); // left
        linfo.extend_from_slice(&10i32.to_be_bytes()); // bottom
        linfo.extend_from_slice(&10i32.to_be_bytes()); // right
        linfo.extend_from_slice(&3u16.to_be_bytes()); // 3 channels (R, G, B)
        for ch_id in 0i16..3i16 {
            linfo.extend_from_slice(&ch_id.to_be_bytes());
            linfo.extend_from_slice(&(66u32).to_be_bytes()); // 2 (compression=0) + 64 pixels
        }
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
        // Channel image data for the 3 channels (compression=0 raw + 64 bytes each)
        for _ in 0..3 {
            linfo.extend_from_slice(&0u16.to_be_bytes());
            linfo.extend_from_slice(&vec![200u8; 64]);
        }

        let total_lm = 4 + linfo.len() + 4; // layer_info_len + linfo + global_layer_mask_len(0)
        psd.extend_from_slice(&(total_lm as u32).to_be_bytes());
        psd.extend_from_slice(&(linfo.len() as u32).to_be_bytes());
        psd.extend_from_slice(&linfo);
        psd.extend_from_slice(&0u32.to_be_bytes()); // global layer mask info len

        // Section 5: Image Data (compression=0 raw + 16*16*3 bytes)
        psd.extend_from_slice(&0u16.to_be_bytes());
        psd.extend_from_slice(&vec![128u8; 16 * 16 * 3]);

        let plugin = PsdFormatPlugin;
        let out = plugin.import_bytes(&psd, "char_psd").unwrap();
        out.project.validate().expect("psd project must validate");
        assert_eq!(out.project.shots[0].layers.len(), 1);
        assert_eq!(out.project.shots[0].layers[0].id, "Head_1");
        assert_eq!(out.project.shots[0].layers[0].blend_mode, BlendMode::Multiply);
    }
}
