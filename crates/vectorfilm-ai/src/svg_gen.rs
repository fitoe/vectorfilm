use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use crate::AiError;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneratedSvgAsset {
    pub id: String,
    pub kind: String,
    pub svg: String,
}

/// Deterministic parametric SVG generator for common characters, props, and scenes.
pub fn generate_svg_from_prompt(prompt: &str, id: &str) -> GeneratedSvgAsset {
    let lower = prompt.to_lowercase();
    if prompt.contains("猫") || lower.contains("cat") {
        return GeneratedSvgAsset {
            id: id.to_string(),
            kind: "character".to_string(),
            svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 240 240" width="240" height="240">
  <path d="M58 175 C28 165, 24 120, 48 108" fill="none" stroke="#64748b" stroke-width="14" stroke-linecap="round"/>
  <ellipse cx="120" cy="164" rx="44" ry="34" fill="#94a3b8"/>
  <ellipse cx="120" cy="168" rx="24" ry="22" fill="#f1f5f9"/>
  <polygon points="78,76 86,34 112,68" fill="#64748b"/>
  <polygon points="128,68 154,34 162,76" fill="#64748b"/>
  <ellipse cx="120" cy="96" rx="42" ry="35" fill="#94a3b8"/>
  <circle cx="104" cy="92" r="5" fill="#0f172a"/>
  <circle cx="136" cy="92" r="5" fill="#0f172a"/>
  <polygon points="116,104 124,104 120,110" fill="#fb7185"/>
</svg>"##.to_string(),
        };
    }
    if prompt.contains("机器人") || lower.contains("robot") {
        return GeneratedSvgAsset {
            id: id.to_string(),
            kind: "character".to_string(),
            svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 240 240" width="240" height="240">
  <line x1="120" y1="26" x2="120" y2="52" stroke="#94a3b8" stroke-width="6"/>
  <circle cx="120" cy="22" r="8" fill="#38bdf8"/>
  <rect x="74" y="52" width="92" height="66" rx="14" fill="#475569"/>
  <rect x="88" y="72" width="20" height="14" rx="4" fill="#38bdf8"/>
  <rect x="132" y="72" width="20" height="14" rx="4" fill="#38bdf8"/>
  <rect x="98" y="98" width="44" height="8" rx="4" fill="#cbd5e1"/>
  <rect x="68" y="124" width="104" height="78" rx="16" fill="#334155"/>
  <circle cx="120" cy="162" r="16" fill="#0ea5e9"/>
</svg>"##.to_string(),
        };
    }
    if prompt.contains("云") || lower.contains("cloud") {
        return GeneratedSvgAsset {
            id: id.to_string(),
            kind: "prop".to_string(),
            svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 240 140" width="240" height="140">
  <circle cx="84" cy="76" r="34" fill="#f8fafc"/>
  <circle cx="124" cy="60" r="42" fill="#f8fafc"/>
  <circle cx="162" cy="80" r="30" fill="#f8fafc"/>
  <rect x="82" y="76" width="82" height="34" fill="#f8fafc"/>
</svg>"##.to_string(),
        };
    }
    if prompt.contains("月") || lower.contains("moon") {
        return GeneratedSvgAsset {
            id: id.to_string(),
            kind: "prop".to_string(),
            svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 180 180" width="180" height="180">
  <defs>
    <radialGradient id="mgrad" cx="40%" cy="40%" r="60%">
      <stop offset="0%" stop-color="#fef9c3"/>
      <stop offset="100%" stop-color="#facc15"/>
    </radialGradient>
  </defs>
  <circle cx="90" cy="90" r="64" fill="url(#mgrad)"/>
</svg>"##.to_string(),
        };
    }
    if prompt.contains("城") || lower.contains("city") {
        return GeneratedSvgAsset {
            id: id.to_string(),
            kind: "background".to_string(),
            svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720" width="1280" height="720">
  <defs>
    <linearGradient id="sky" x1="0%" y1="0%" x2="0%" y2="100%">
      <stop offset="0%" stop-color="#1e1b4b"/>
      <stop offset="100%" stop-color="#312e81"/>
    </linearGradient>
  </defs>
  <rect width="1280" height="720" fill="url(#sky)"/>
  <rect x="80" y="340" width="140" height="380" fill="#1e293b"/>
  <rect x="250" y="260" width="180" height="460" fill="#0f172a"/>
  <rect x="470" y="380" width="150" height="340" fill="#1e293b"/>
  <rect x="660" y="220" width="190" height="500" fill="#0f172a"/>
  <rect x="890" y="310" width="160" height="410" fill="#1e293b"/>
  <rect x="1080" y="370" width="130" height="350" fill="#0f172a"/>
</svg>"##.to_string(),
        };
    }

    // Default glowing emblem prop with linear gradient
    GeneratedSvgAsset {
        id: id.to_string(),
        kind: "prop".to_string(),
        svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 180 180" width="180" height="180">
  <defs>
    <linearGradient id="g" x1="0%" y1="0%" x2="100%" y2="100%">
      <stop offset="0%" stop-color="#38bdf8"/>
      <stop offset="100%" stop-color="#818cf8"/>
    </linearGradient>
  </defs>
  <circle cx="90" cy="90" r="65" fill="url(#g)"/>
</svg>"##.to_string(),
    }
}

pub fn save_generated_svg(asset: &GeneratedSvgAsset, out_path: &Path) -> Result<(), AiError> {
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(out_path, &asset.svg)?;
    Ok(())
}

/// Generates a multi-part rigged character (body, head, waving arm) with `Layer.parent` hierarchy.
pub fn generate_rigged_character(
    char_id: &str,
    duration: f32,
) -> (Vec<GeneratedSvgAsset>, Vec<vectorfilm_core::Layer>) {
    use vectorfilm_core::{
        Animated, BlendMode, Easing, Keyframe, Keyframes, Layer, Transform, Visibility,
    };

    let body_id = format!("{char_id}-body");
    let head_id = format!("{char_id}-head");
    let arm_id = format!("{char_id}-arm");

    let assets = vec![
        GeneratedSvgAsset {
            id: body_id.clone(),
            kind: "character_part".to_string(),
            svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 140" width="120" height="140">
  <rect x="25" y="10" width="70" height="110" rx="28" fill="#f97316"/>
  <ellipse cx="60" cy="70" rx="22" ry="34" fill="#ffedd5"/>
</svg>"##.to_string(),
        },
        GeneratedSvgAsset {
            id: head_id.clone(),
            kind: "character_part".to_string(),
            svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 110" width="120" height="110">
  <polygon points="22,38 34,6 50,32" fill="#ea580c"/>
  <polygon points="70,32 86,6 98,38" fill="#ea580c"/>
  <ellipse cx="60" cy="60" rx="40" ry="34" fill="#f97316"/>
  <circle cx="46" cy="56" r="4.5" fill="#0f172a"/>
  <circle cx="74" cy="56" r="4.5" fill="#0f172a"/>
  <ellipse cx="60" cy="70" rx="5.5" ry="4" fill="#0f172a"/>
</svg>"##.to_string(),
        },
        GeneratedSvgAsset {
            id: arm_id.clone(),
            kind: "character_part".to_string(),
            svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 90" width="40" height="90">
  <rect x="10" y="6" width="20" height="78" rx="10" fill="#ea580c"/>
</svg>"##.to_string(),
        },
    ];

    let body_layer = format!("{char_id}-body-layer");
    let layers = vec![
        Layer {
            id: body_layer.clone(),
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
            vector_shape: None,
            symbol_instance: None,
            follow_path: None,
            clip_mask_d: None,
            is_mask: false,
            masked_by: None,
            filters: Vec::new(),
            screen_space: false,
            asset: body_id,
            text: None,
            particles: None,
            clip_rect: None,
            anchor: Default::default(),
            behaviors: Vec::new(),
            transform: Transform {
                position: Animated::Keyframes(Keyframes {
                    keyframes: vec![
                        Keyframe::new(0.0, [200.0, 360.0]),
                        Keyframe::with_easing(duration, [560.0, 360.0], Easing::EaseInOut),
                    ],
                }),
                scale: Animated::Static([1.0, 1.0]),
                rotation: Animated::Static(0.0),
                opacity: Animated::Static(1.0),
             ..Default::default() },
            visibility: Visibility { from: 0.0, to: duration },
            blend_mode: BlendMode::Normal,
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
        },
        Layer {
            id: format!("{char_id}-head-layer"),
            parent: Some(body_layer.clone()),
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
            vector_shape: None,
            symbol_instance: None,
            follow_path: None,
            clip_mask_d: None,
            is_mask: false,
            masked_by: None,
            filters: Vec::new(),
            screen_space: false,
            asset: head_id,
            text: None,
            particles: None,
            clip_rect: None,
            anchor: Default::default(),
            behaviors: Vec::new(),
            transform: Transform {
                position: Animated::Static([0.0, -78.0]),
                scale: Animated::Static([1.0, 1.0]),
                rotation: Animated::Keyframes(Keyframes {
                    keyframes: vec![
                        Keyframe::new(0.0, -6.0),
                        Keyframe::with_easing(duration * 0.5, 6.0, Easing::EaseInOut),
                        Keyframe::with_easing(duration, -4.0, Easing::EaseInOut),
                    ],
                }),
                opacity: Animated::Static(1.0),
             ..Default::default() },
            visibility: Visibility { from: 0.0, to: duration },
            blend_mode: BlendMode::Normal,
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
        },
        Layer {
            id: format!("{char_id}-arm-layer"),
            parent: Some(body_layer),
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
            vector_shape: None,
            symbol_instance: None,
            follow_path: None,
            clip_mask_d: None,
            is_mask: false,
            masked_by: None,
            filters: Vec::new(),
            screen_space: false,
            asset: arm_id,
            text: None,
            particles: None,
            clip_rect: None,
            anchor: Default::default(),
            behaviors: Vec::new(),
            transform: Transform {
                position: Animated::Static([46.0, -10.0]),
                scale: Animated::Static([1.0, 1.0]),
                rotation: Animated::Keyframes(Keyframes {
                    keyframes: vec![
                        Keyframe::new(0.0, -25.0),
                        Keyframe::with_easing(duration * 0.5, 35.0, Easing::EaseInOut),
                        Keyframe::with_easing(duration, -25.0, Easing::EaseInOut),
                    ],
                }),
                opacity: Animated::Static(1.0),
             ..Default::default() },
            visibility: Visibility { from: 0.0, to: duration },
            blend_mode: BlendMode::Normal,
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
        },
    ];

    (assets, layers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_rigged_character_hierarchy() {
        let (assets, layers) = generate_rigged_character("hero", 4.0);
        assert_eq!(assets.len(), 3);
        assert_eq!(layers.len(), 3);
        assert_eq!(layers[0].parent, None);
        assert_eq!(layers[1].parent.as_deref(), Some("hero-body-layer"));
        assert_eq!(layers[2].parent.as_deref(), Some("hero-body-layer"));
    }
}
