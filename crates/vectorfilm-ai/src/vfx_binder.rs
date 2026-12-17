use vectorfilm_core::physics::{
    CameraShake, GodRays, PostProcess, WaterRipple, WaterSurface, WeatherEffect, WeatherKind,
};
use vectorfilm_core::{Animated, BlendMode, Layer, Shot, Transform, Visibility};

/// Summary of semantic VFX automatically bound to a shot.
#[derive(Debug, Clone, Default)]
pub struct BoundVfxReport {
    pub tags: Vec<String>,
}

/// Analyzes natural-language context (prompt, mood, dialogue, action cues) for a `Shot`
/// and automatically binds matching GPU-accelerated physics & shader VFX layers:
/// - Rain / Storm / Lightning -> `WeatherEffect(Rain)` + `WeatherEffect(Lightning)` + `CameraShake`
/// - Snow / Winter / Cherry petals -> `WeatherEffect(Snow)`
/// - Fog / Mist / Ink-wash / Forest -> `WeatherEffect(Fog)`
/// - Water / Lake / Ocean / River -> `WaterSurface` with timed ripples
/// - Sun / Dawn / Magic / Epic / Portal -> Volumetric `GodRays` (`BlendMode::Add`)
/// - Duel / Slash / Impact / Explosion -> `CameraShake` + high-contrast bloom `PostProcess`
pub fn bind_semantic_vfx(shot: &mut Shot, context_text: &str, mood: &str) -> BoundVfxReport {
    let mut report = BoundVfxReport::default();
    let txt = format!("{} {}", context_text.to_lowercase(), mood.to_lowercase());
    let dur = shot.duration.max(0.5);

    let is_rain = contains_any(&txt, &["rain", "storm", "thunder", "cyber", "雨", "暴风", "雷", "赛博"]);
    let is_snow = contains_any(&txt, &["snow", "winter", "blossom", "petal", "雪", "冬", "樱花", "花瓣"]);
    let is_fog = contains_any(&txt, &["fog", "mist", "ink", "forest", "dark", "雾", "水墨", "森林", "幽暗", "月夜"]);
    let is_water = contains_any(&txt, &["water", "lake", "ocean", "sea", "river", "pond", "水", "湖", "海", "河", "池"]);
    let is_rays = contains_any(
        &txt,
        &[
            "sun", "dawn", "magic", "epic", "hero", "mirror", "portal", "golden", "holy", "moon",
            "光", "晨", "魔法", "史诗", "魔镜", "星门", "金", "月", "仙", "神",
        ],
    );
    let is_action = contains_any(
        &txt,
        &[
            "duel", "fight", "slash", "sword", "impact", "explode", "battle", "thunder", "决斗",
            "战", "剑", "斩", "爆", "撞", "击", "雷",
        ],
    );
    let is_cyber = contains_any(&txt, &["cyber", "neon", "sci-fi", "space", "赛博", "霓虹", "科幻", "星际"]);

    // Insert atmospheric layers right before any screen_space subtitle layers so subtitles stay crisp on top
    let insert_idx = shot
        .layers
        .iter()
        .position(|l| l.screen_space)
        .unwrap_or(shot.layers.len());
    let mut vfx_layers: Vec<Layer> = Vec::new();

    if is_water && !shot.layers.iter().any(|l| l.water.is_some()) {
        vfx_layers.push(make_vfx_layer(
            format!("{}_vfx_water", shot.id),
            dur,
            [0.0, 560.0],
            40.0,
            BlendMode::Normal,
            |l| {
                l.water = Some(WaterSurface {
                    width: 1280.0,
                    height: 160.0,
                    columns: 80,
                    wave_amplitude: if is_rain { 11.0 } else { 6.5 },
                    wave_speed: 2.6,
                    color_top: if is_cyber {
                        [139, 92, 246, 185]
                    } else {
                        [56, 189, 248, 195]
                    },
                    color_bottom: [8, 28, 58, 240],
                    foam_color: [224, 242, 254, 210],
                    ripples: vec![
                        WaterRipple {
                            x_ratio: 0.32,
                            time: 0.4,
                            strength: 18.0,
                        },
                        WaterRipple {
                            x_ratio: 0.68,
                            time: (dur * 0.5).min(dur - 0.2),
                            strength: 22.0,
                        },
                    ],
                });
            },
        ));
        report.tags.push("water_surface".to_string());
    }

    if is_rays && !shot.layers.iter().any(|l| l.god_rays.is_some()) {
        let ray_color = if is_cyber {
            [232, 121, 249, 130]
        } else if contains_any(&txt, &["moon", "night", "月", "夜"]) {
            [186, 230, 253, 125]
        } else {
            [254, 240, 138, 145]
        };
        vfx_layers.push(make_vfx_layer(
            format!("{}_vfx_godrays", shot.id),
            dur,
            [0.0, 0.0],
            60.0,
            BlendMode::Add,
            |l| {
                l.god_rays = Some(GodRays {
                    origin: [280.0, 40.0],
                    count: 8,
                    angle_range: [28.0, 82.0],
                    length: 920.0,
                    color: ray_color,
                    shimmer_speed: 1.8,
                });
            },
        ));
        report.tags.push("god_rays".to_string());
    }

    if is_fog && !shot.layers.iter().any(|l| matches!(l.weather.as_ref().map(|w| w.kind), Some(WeatherKind::Fog))) {
        vfx_layers.push(make_vfx_layer(
            format!("{}_vfx_fog", shot.id),
            dur,
            [0.0, 0.0],
            80.0,
            BlendMode::Screen,
            |l| {
                l.weather = Some(WeatherEffect {
                    kind: WeatherKind::Fog,
                    intensity: 0.45,
                    wind_x: 24.0,
                    color: if is_cyber {
                        [129, 140, 248, 85]
                    } else {
                        [226, 232, 240, 95]
                    },
                    splash_y: 660.0,
                    seed: 42,
                });
            },
        ));
        report.tags.push("fog".to_string());
    }

    if is_rain && !shot.layers.iter().any(|l| matches!(l.weather.as_ref().map(|w| w.kind), Some(WeatherKind::Rain))) {
        vfx_layers.push(make_vfx_layer(
            format!("{}_vfx_rain", shot.id),
            dur,
            [0.0, 0.0],
            110.0,
            BlendMode::Screen,
            |l| {
                l.weather = Some(WeatherEffect {
                    kind: WeatherKind::Rain,
                    intensity: 0.85,
                    wind_x: -135.0,
                    color: if is_cyber {
                        [125, 211, 252, 185]
                    } else {
                        [224, 242, 254, 170]
                    },
                    splash_y: 640.0,
                    seed: 108,
                });
            },
        ));
        report.tags.push("rain".to_string());
    } else if is_snow && !shot.layers.iter().any(|l| matches!(l.weather.as_ref().map(|w| w.kind), Some(WeatherKind::Snow))) {
        let is_petal = contains_any(&txt, &["blossom", "petal", "樱花", "花瓣"]);
        vfx_layers.push(make_vfx_layer(
            format!("{}_vfx_snow", shot.id),
            dur,
            [0.0, 0.0],
            110.0,
            BlendMode::Normal,
            |l| {
                l.weather = Some(WeatherEffect {
                    kind: WeatherKind::Snow,
                    intensity: 0.72,
                    wind_x: -42.0,
                    color: if is_petal {
                        [251, 207, 232, 225]
                    } else {
                        [248, 250, 252, 230]
                    },
                    splash_y: 660.0,
                    seed: 77,
                });
            },
        ));
        report.tags.push(if is_petal { "petals" } else { "snow" }.to_string());
    }

    if !vfx_layers.is_empty() {
        let mut idx = insert_idx;
        for vl in vfx_layers {
            shot.layers.insert(idx, vl);
            idx += 1;
        }
    }

    if is_action && shot.camera_shake.is_none() {
        shot.camera_shake = Some(CameraShake {
            intensity: 11.0,
            frequency: 24.0,
            start: (dur * 0.35).min(dur - 0.1),
            duration: 0.45_f32.min(dur * 0.4),
        });
        report.tags.push("camera_shake".to_string());
    }

    if shot.post_process.is_none() {
        let warmth = if is_cyber || is_rain || contains_any(&txt, &["night", "moon", "夜", "月"]) {
            -0.25
        } else if contains_any(&txt, &["dawn", "gold", "warm", "晨", "金", "暖"]) {
            0.30
        } else {
            0.05
        };
        shot.post_process = Some(PostProcess {
            bloom_threshold: 0.68,
            bloom_intensity: if is_cyber || is_rays { 0.42 } else { 0.24 },
            vignette: 0.32,
            warmth,
            letterbox: 0.0,
            dof_blur: 0.0,
        });
        report.tags.push("post_process".to_string());
    }

    report
}

fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|n| haystack.contains(n))
}

fn make_vfx_layer(
    id: String,
    duration: f32,
    pos: [f32; 2],
    z: f32,
    blend_mode: BlendMode,
    configure: impl FnOnce(&mut Layer),
) -> Layer {
    let mut layer = Layer {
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
        vector_shape: None,
        symbol_instance: None,
        follow_path: None,
        clip_mask_d: None,
        is_mask: false,
        masked_by: None,
        filters: Vec::new(),
        screen_space: false,
        asset: String::new(),
        transform: Transform {
            position: Animated::Static(pos),
            scale: Animated::Static([1.0, 1.0]),
            rotation: Animated::Static(0.0),
            opacity: Animated::Static(1.0),
            z: Animated::Static(z),
            rotation_x: Animated::Static(0.0),
            rotation_y: Animated::Static(0.0),
        },
        visibility: Visibility {
            from: 0.0,
            to: duration,
        },
        text: None,
        particles: None,
        clip_rect: None,
        anchor: Default::default(),
        behaviors: Vec::new(),
        blend_mode,
        lip_sync: None,
    };
    configure(&mut layer);
    layer
}

#[cfg(test)]
mod tests {
    use super::*;
    use vectorfilm_core::Camera;

    #[test]
    fn binds_rain_godrays_and_shake_from_cyberpunk_prompt() {
        let mut shot = Shot {
            id: "s1".to_string(),
            start: 0.0,
            duration: 4.0,
            background: None,
            transition_in: None,
            transition_out: None,
            camera: Camera::default(),
            skeletons: Vec::new(),
            physics_world: None,
            post_process: None,
            camera_shake: None,
            layers: Vec::new(),
        };
        let rep = bind_semantic_vfx(&mut shot, "赛博朋克猫武士在雨夜屋顶挥剑决斗，月光洒下", "dramatic");
        assert!(rep.tags.contains(&"rain".to_string()));
        assert!(rep.tags.contains(&"god_rays".to_string()));
        assert!(rep.tags.contains(&"camera_shake".to_string()));
        assert!(shot.camera_shake.is_some());
        assert!(shot.post_process.is_some());
    }
}
