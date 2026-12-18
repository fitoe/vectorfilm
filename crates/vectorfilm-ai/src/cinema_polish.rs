use vectorfilm_core::physics::PostProcess;
use vectorfilm_core::vector::{
    GradientStop, LoopMode, VectorFill, VectorPathKeyframe, VectorShape,
};
use vectorfilm_core::{
    Anchor, Animated, BlendMode, Keyframe, Keyframes, Layer, ParticleEmitter, Project, Transform,
    Visibility,
};

fn blank_fx_layer(id: String, dur: f32) -> Layer {
    Layer {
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
        transform: Transform::default(),
        visibility: Visibility { from: 0.0, to: dur },
        text: None,
        particles: None,
        clip_rect: None,
        anchor: Anchor::Center,
        behaviors: Vec::new(),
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
    }
}

fn shift_pos_y(pos: &Animated<[f32; 2]>, dy: f32) -> Animated<[f32; 2]> {
    match pos {
        Animated::Static(p) => Animated::Static([p[0], p[1] + dy]),
        Animated::Keyframes(kfs) => Animated::Keyframes(Keyframes {
            keyframes: kfs
                .keyframes
                .iter()
                .map(|k| Keyframe {
                    time: k.time,
                    value: [k.value[0], k.value[1] + dy],
                    easing: k.easing,
                })
                .collect(),
        }),
    }
}

/// Reusable, genre-agnostic Cinema Look-Dev & Lighting Pass.
/// Automatically injects:
/// 1. Grounded contact shadows under every foreground character (eliminating floating cutout look)
/// 2. Volumetric directional light shafts (God Rays / cathedral beams / moonbeams)
/// 3. Blurred 2.5D foreground framing silhouettes (pine branches / castle arches / foliage bokeh)
/// 4. Mood-matched environmental particles (winter snow, embers, fireflies, eerie poison motes)
/// 5. Directional rim-lighting & subtle cinematic vignette in `PostProcess`
pub fn apply_cinema_lookdev(project: &mut Project) -> usize {
    let mut additions = 0usize;

    for shot in &mut project.shots {
        if shot.id.contains("title_card") || shot.id.contains("credits_card") {
            continue;
        }
        let dur = shot.duration;
        let sid = shot.id.to_ascii_lowercase();
        let mut extra_layers: Vec<Layer> = Vec::new();

        // 1. Grounded Contact Shadows under foreground characters
        for l in &shot.layers {
            if l.screen_space || l.is_mask {
                continue;
            }
            let is_actor = l.symbol_instance.as_ref().map(|si| {
                si.symbol.starts_with("rig_")
                    || si.symbol.contains("snow_white")
                    || si.symbol.contains("queen")
                    || si.symbol.contains("prince")
                    || si.symbol.contains("huntsman")
                    || si.symbol.contains("dwarf")
            }).unwrap_or(false) && !l.id.contains("sleeping");

            if is_actor {
                let mut shadow = blank_fx_layer(format!("{}_contact_shadow", l.id), dur);
                let is_dwarf = l.id.contains("dwarf")
                    || l.symbol_instance
                        .as_ref()
                        .map(|s| s.symbol.contains("dwarf"))
                        .unwrap_or(false);
                let rx = if is_dwarf { 34.0 } else { 54.0 };
                let ry = if is_dwarf { 10.0 } else { 14.0 };
                shadow.vector_shape = Some(VectorShape {
                    d: Some(format!(
                        "M -{rx},0 A {rx},{ry} 0 1,0 {rx},0 A {rx},{ry} 0 1,0 -{rx},0 Z"
                    )),
                    path_keyframes: Vec::<VectorPathKeyframe>::new(),
                    loop_mode: LoopMode::None,
                    fill: Some(VectorFill::RadialGradient {
                        center: [0.0, 0.0],
                        radius: rx,
                        color_inner: Animated::Static([6, 8, 16, 135]),
                        color_outer: Animated::Static([6, 8, 16, 0]),
                        stops: vec![
                            GradientStop { offset: 0.0, color: Animated::Static([6, 8, 16, 135]) },
                            GradientStop { offset: 0.65, color: Animated::Static([6, 8, 16, 75]) },
                            GradientStop { offset: 1.0, color: Animated::Static([6, 8, 16, 0]) },
                        ],
                    }),
                    stroke: None,
                    deforms: Vec::new(),
                });
                shadow.transform.position = shift_pos_y(&l.transform.position, 4.0);
                let base_z = l.transform.z.sample(0.0).unwrap_or(4.0);
                shadow.transform.z = Animated::Static(base_z - 0.6);
                extra_layers.push(shadow);
                additions += 1;
            }
        }

        // 2. Volumetric Atmospheric Light Shafts (God Rays)
        let (ray_c0, ray_c1, rim_color, rim_angle) = if sid.contains("winter") || sid.contains("happily") || sid.contains("prince") {
            ([255, 242, 198, 56], [255, 224, 150, 0], [255, 232, 168, 255], -35.0)
        } else if sid.contains("iron_shoes") || sid.contains("age_seven") || sid.contains("betrays") {
            ([255, 108, 72, 48], [198, 32, 48, 0], [255, 112, 82, 255], -45.0)
        } else if sid.contains("disguise") || sid.contains("poison") {
            ([138, 232, 118, 44], [64, 148, 86, 0], [156, 244, 134, 255], -50.0)
        } else if sid.contains("cottage") || sid.contains("dwarfs") {
            ([255, 206, 132, 48], [242, 156, 68, 0], [255, 204, 132, 255], -30.0)
        } else {
            ([176, 212, 255, 44], [92, 138, 224, 0], [174, 210, 255, 255], -40.0)
        };

        let mut rays = blank_fx_layer(format!("{}_cinema_light_shafts", shot.id), dur);
        rays.blend_mode = BlendMode::Add;
        rays.vector_shape = Some(VectorShape {
            d: Some(
                "M 140,-60 L 340,-60 L 620,760 L 360,760 Z M 520,-60 L 680,-60 L 980,760 L 760,760 Z"
                    .to_string(),
            ),
            path_keyframes: Vec::new(),
            loop_mode: LoopMode::None,
            fill: Some(VectorFill::LinearGradient {
                start: [380.0, -40.0],
                end: [740.0, 680.0],
                color_start: Animated::Static(ray_c0),
                color_end: Animated::Static(ray_c1),
                stops: vec![
                    GradientStop { offset: 0.0, color: Animated::Static(ray_c0) },
                    GradientStop { offset: 1.0, color: Animated::Static(ray_c1) },
                ],
            }),
            stroke: None,
            deforms: Vec::new(),
        });
        rays.transform.z = Animated::Static(24.0);
        extra_layers.push(rays);
        additions += 1;

        // 3. Foreground 2.5D Depth-of-Field Framing Silhouettes (zero-cost feathered gradient)
        let is_castle = sid.contains("mirror") || sid.contains("winter") || sid.contains("age_seven") || sid.contains("iron_shoes");
        let fg_d = if is_castle {
            "M -40,-40 L 145,-40 C 85,120 70,320 110,740 L -40,740 Z M 1320,-40 L 1135,-40 C 1195,120 1210,320 1170,740 L 1320,740 Z"
        } else {
            "M -40,-30 C 90,20 180,68 250,130 C 140,122 50,132 -40,185 Z M 1320,-30 C 1190,20 1100,68 1030,130 C 1140,122 1230,132 1320,185 Z"
        };
        let mut fg = blank_fx_layer(format!("{}_fg_bokeh_frame", shot.id), dur);
        fg.vector_shape = Some(VectorShape {
            d: Some(fg_d.to_string()),
            path_keyframes: Vec::new(),
            loop_mode: LoopMode::None,
            fill: Some(VectorFill::LinearGradient {
                start: [0.0, 0.0],
                end: [0.0, 220.0],
                color_start: Animated::Static([8, 10, 18, 155]),
                color_end: Animated::Static([8, 10, 18, 45]),
                stops: vec![
                    GradientStop { offset: 0.0, color: Animated::Static([8, 10, 18, 155]) },
                    GradientStop { offset: 1.0, color: Animated::Static([8, 10, 18, 45]) },
                ],
            }),
            stroke: None,
            deforms: Vec::new(),
        });
        fg.transform.z = Animated::Static(42.0);
        extra_layers.push(fg);
        additions += 1;

        // 4. Mood-Matched Environmental Particles (snow, embers, fireflies, mist motes)
        let emitter_opt: Option<([f32; 2], [u8; 4], ParticleEmitter)> = if sid.contains("winter") {
            Some((
                [640.0, -20.0],
                [245, 250, 255, 220],
                ParticleEmitter {
                    seed: 101,
                    rate: 16.0,
                    lifetime: 6.5,
                    spread: [1280.0, 40.0],
                    velocity: [-28.0, 95.0],
                    velocity_jitter: [24.0, 35.0],
                    gravity: [4.0, 12.0],
                    scale_range: [0.45, 1.15],
                    rotation_speed: 24.0,
                    turbulence_strength: 18.0,
                    turbulence_scale: 0.02,
                },
            ))
        } else if sid.contains("iron_shoes") {
            Some((
                [655.0, 565.0],
                [255, 168, 56, 235],
                ParticleEmitter {
                    seed: 204,
                    rate: 18.0,
                    lifetime: 2.6,
                    spread: [180.0, 30.0],
                    velocity: [0.0, -110.0],
                    velocity_jitter: [55.0, 45.0],
                    gravity: [0.0, -20.0],
                    scale_range: [0.35, 0.95],
                    rotation_speed: 40.0,
                    turbulence_strength: 24.0,
                    turbulence_scale: 0.03,
                },
            ))
        } else if sid.contains("disguise") || sid.contains("poison") {
            Some((
                [640.0, 520.0],
                [164, 246, 128, 175],
                ParticleEmitter {
                    seed: 309,
                    rate: 9.0,
                    lifetime: 4.5,
                    spread: [780.0, 160.0],
                    velocity: [0.0, -26.0],
                    velocity_jitter: [18.0, 14.0],
                    gravity: [0.0, -4.0],
                    scale_range: [0.4, 1.0],
                    rotation_speed: 12.0,
                    turbulence_strength: 14.0,
                    turbulence_scale: 0.02,
                },
            ))
        } else if sid.contains("happily") || sid.contains("dwarfs") || sid.contains("prince") {
            Some((
                [640.0, 460.0],
                [255, 238, 152, 210],
                ParticleEmitter {
                    seed: 415,
                    rate: 11.0,
                    lifetime: 5.0,
                    spread: [1120.0, 320.0],
                    velocity: [10.0, -22.0],
                    velocity_jitter: [22.0, 16.0],
                    gravity: [0.0, -2.0],
                    scale_range: [0.35, 0.9],
                    rotation_speed: 18.0,
                    turbulence_strength: 16.0,
                    turbulence_scale: 0.02,
                },
            ))
        } else if sid.contains("forest") || sid.contains("huntsman") || sid.contains("coffin") {
            Some((
                [640.0, 260.0],
                [212, 232, 255, 165],
                ParticleEmitter {
                    seed: 512,
                    rate: 9.0,
                    lifetime: 5.5,
                    spread: [1200.0, 420.0],
                    velocity: [-22.0, 14.0],
                    velocity_jitter: [18.0, 12.0],
                    gravity: [0.0, 2.0],
                    scale_range: [0.35, 0.85],
                    rotation_speed: 10.0,
                    turbulence_strength: 14.0,
                    turbulence_scale: 0.02,
                },
            ))
        } else {
            None
        };

        if let Some((origin, p_color, em)) = emitter_opt {
            let mut p_layer = blank_fx_layer(format!("{}_ambient_particles", shot.id), dur);
            p_layer.blend_mode = BlendMode::Add;
            p_layer.transform.position = Animated::Static(origin);
            p_layer.vector_shape = Some(VectorShape {
                d: Some("M -5,0 A 5,5 0 1,0 5,0 A 5,5 0 1,0 -5,0 Z".to_string()),
                path_keyframes: Vec::new(),
                loop_mode: LoopMode::None,
                fill: Some(VectorFill::Solid {
                    color: Animated::Static(p_color),
                }),
                stroke: None,
                deforms: Vec::new(),
            });
            p_layer.particles = Some(em);
            p_layer.transform.z = Animated::Static(34.0);
            extra_layers.push(p_layer);
            additions += 1;
        }

        // 5. PostProcess Directional Rim Lighting + Subtle Cinema Vignette
        let pp = shot.post_process.get_or_insert_with(PostProcess::default);
        pp.vignette = pp.vignette.max(0.24);
        pp.rim_color = rim_color;
        pp.rim_intensity = pp.rim_intensity.max(0.22);
        pp.rim_angle_deg = rim_angle;

        shot.layers.extend(extra_layers);
    }

    additions
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snow_white_story::build_snow_white_complete_screenplay;
    use crate::screenplay::compile_screenplay_to_project;

    #[test]
    fn cinema_lookdev_adds_shadows_godrays_bokeh_and_particles() {
        let sp = build_snow_white_complete_screenplay();
        let mut proj = compile_screenplay_to_project(&sp);
        let added = apply_cinema_lookdev(&mut proj);
        assert!(added >= 30, "expected look-dev additions across all shots, got {added}");
        assert!(proj.shots.iter().any(|s| s.layers.iter().any(|l| l.id.contains("cinema_light_shafts"))));
        assert!(proj.shots.iter().any(|s| s.layers.iter().any(|l| l.particles.is_some())));
    }
}
