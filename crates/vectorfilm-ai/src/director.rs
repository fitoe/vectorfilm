use crate::svg_gen::{generate_svg_from_prompt, save_generated_svg};
use crate::{auto_repair_project, discover_svg_assets, AiError};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use vectorfilm_core::physics::{
    CameraShake, GodRays, LookAt, MotionTrail, PhysicsChain, PhysicsWorld, PointLight2D,
    PostProcess, RigidBodyShape, RigidBodySpec, WaterRipple, WaterSurface, WeatherEffect,
    WeatherKind,
};
use vectorfilm_core::rig::{ActionClip, ActionKind, Bone, IkConstraint, Skeleton, SkinnedRibbon};
use vectorfilm_core::{
    Anchor, Animated, Asset, Behavior, BehaviorKind, BlendMode, BoneBinding, Camera, Canvas,
    Easing, Keyframe, Keyframes, Layer, ParticleEmitter, Project, Shot, TextStyle, Transform,
    Transition, TransitionKind, Visibility,
};

/// Art-direction brief for a single required production asset (used by AI/MCP callers).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetBrief {
    pub id: String,
    pub role: String,
    pub art_prompt: String,
    pub ready: bool,
}

/// Consolidated sprite-sheet art brief (generates multiple parts on 1 sheet to minimize tokens & guarantee style unity).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpriteSheetBrief {
    pub sheet_id: String,
    pub kind: String,
    pub parts: Vec<String>,
    pub art_prompt: String,
    pub ready: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DirectorReport {
    pub stages_completed: Vec<String>,
    pub generated_assets: Vec<String>,
    pub asset_manifest: Vec<AssetBrief>,
    pub sprite_sheets: Vec<SpriteSheetBrief>,
    pub critic_adjustments: Vec<String>,
    pub project: Project,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShotFraming {
    Establishing,
    TrackingMedium,
    CottageReveal,
    PropReveal,
    CloseUp,
    Climax,
}

#[derive(Debug, Clone)]
struct StoryBeat {
    id: String,
    framing: ShotFraming,
    duration: f32,
    background: [u8; 4],
    caption: String,
    warmth: f32,
}

/// 5-Stage Commercial AI Director Middleware:
/// 1. Story & Color Script -> 2. Asset Manifest & Hybrid PNG/SVG Discovery
/// 3. 4-Shot Cinematic Storyboard (Establishing -> Tracking -> Close-Up -> Climax)
/// 4. Auto-Rigging (2D Skeleton FK/IK + Verlet Cloth + 2D Rigid-Body + Lighting/Weather/PostProcess)
/// 5. Critic & Auto-Repair.
pub fn direct_film(
    prompt: &str,
    assets_dir: &Path,
    asset_prefix: &str,
    total_duration: f32,
) -> Result<DirectorReport, AiError> {
    let duration = total_duration.max(10.0);
    let mut stages = Vec::new();
    let mut generated_assets = Vec::new();

    // Stage 1: Story & Color Script (dynamic N-shot storyboard driven by story beats)
    let beats = plan_dynamic_storyboard(prompt, duration);
    stages.push(format!(
        "Story & ColorScript: dynamically planned {} cinematic shots ({duration:.1}s, 2.39:1 scope)",
        beats.len()
    ));

    // Stage 2: Asset Manifest + Hybrid PNG/SVG Discovery
    let mut assets = discover_hybrid_assets(assets_dir, asset_prefix);
    let ensure_list = desired_assets_for_prompt(prompt);
    for (id, desc) in ensure_list {
        if !assets.iter().any(|a| a.id == id) {
            let generated = generate_svg_from_prompt(desc, id);
            let fname = format!("{id}.svg");
            save_generated_svg(&generated, &assets_dir.join(&fname))?;
            assets.push(Asset {
                id: generated.id,
                kind: generated.kind,
                source: format!("{asset_prefix}/{fname}"),
            });
            generated_assets.push(fname);
        }
    }

    let bg_id = pick_asset_opt(
        &assets,
        &["bg_enchanted_forest", "forest_cinema", "forest_far", "forest", "city"],
        "background",
    );
    let fg_id = pick_asset_opt(&assets, &["fg_foliage", "forest_fg"], "foreground");
    let cottage_id = pick_asset_opt(&assets, &["cottage_rich", "cottage"], "background");
    let head_id = pick_asset_opt(&assets, &["sw_head_hd", "sw_head_cinema", "sw_head"], "character_part");
    let torso_id = pick_asset_opt(&assets, &["sw_torso_hd", "sw_torso_cinema", "sw_torso"], "character_part");
    let hand_id = pick_asset_opt(&assets, &["sw_hand_cinema", "sw_hand"], "character_part");
    let fallback_char = pick_asset(&assets, &["snow_white", "fox", "cat", "robot"], "character");
    let prop_id = pick_asset_opt(&assets, &["apple_hd", "apple_cinema", "apple_glow", "apple", "moon", "star"], "prop");
    let star_id = pick_asset_opt(&assets, &["star"], "prop");

    let asset_manifest = vec![
        AssetBrief {
            id: bg_id.clone().unwrap_or_else(|| "bg_enchanted_forest".to_string()),
            role: "background".to_string(),
            art_prompt: format!("16:9 hand-painted Studio Ghibli / Disney 2D film background for: {prompt}"),
            ready: bg_id.is_some(),
        },
        AssetBrief {
            id: head_id.clone().unwrap_or_else(|| "sw_head_cinema".to_string()),
            role: "character_head".to_string(),
            art_prompt: "Isolated cel-shaded 2D animation character head with expressive eyes on transparent background".to_string(),
            ready: head_id.is_some(),
        },
        AssetBrief {
            id: torso_id.clone().unwrap_or_else(|| "sw_torso_cinema".to_string()),
            role: "character_torso".to_string(),
            art_prompt: "Isolated cel-shaded 2D animation character upper bodice on transparent background".to_string(),
            ready: torso_id.is_some(),
        },
        AssetBrief {
            id: prop_id.clone().unwrap_or_else(|| "apple_cinema".to_string()),
            role: "hero_prop".to_string(),
            art_prompt: "Isolated glossy enchanted fairytale prop on transparent background".to_string(),
            ready: prop_id.is_some(),
        },
    ];
    let sprite_sheets = vec![
        SpriteSheetBrief {
            sheet_id: "hero_parts_sheet".to_string(),
            kind: "chroma_key_sheet".to_string(),
            parts: vec![
                head_id.clone().unwrap_or_else(|| "sw_head_hd".to_string()),
                torso_id.clone().unwrap_or_else(|| "sw_torso_hd".to_string()),
                prop_id.clone().unwrap_or_else(|| "apple_hd".to_string()),
            ],
            art_prompt: format!(
                "Single horizontal 3-part character & prop sprite sheet on flat #00FF00 green chroma-key background (Left: head+neck, Center: torso bodice, Right: hero prop) in unified Disney/Ghibli cel-shaded style for: {prompt}"
            ),
            ready: head_id.is_some() && torso_id.is_some() && prop_id.is_some(),
        },
        SpriteSheetBrief {
            sheet_id: "environment_bg".to_string(),
            kind: "background_16x9".to_string(),
            parts: vec![bg_id.clone().unwrap_or_else(|| "bg_enchanted_forest".to_string())],
            art_prompt: format!(
                "16:9 hand-painted watercolor & gouache animated feature film environment background (no characters, no text) for: {prompt}"
            ),
            ready: bg_id.is_some(),
        },
    ];
    stages.push(format!(
        "ArtDirector: {} assets ready via {} consolidated sheets (rigged_parts={}, fg_parallax={})",
        assets.len(),
        sprite_sheets.len(),
        head_id.is_some() && torso_id.is_some(),
        fg_id.is_some(),
    ));

    // Stage 3 & 4: Cinematic Storyboard + Auto-Rigging + Physics + Lighting + PostProcess
    let mut shots = Vec::with_capacity(beats.len());
    let mut cursor = 0.0_f32;
    let has_rig_parts = head_id.is_some() && torso_id.is_some();

    for (idx, beat) in beats.iter().enumerate() {
        let dur = beat.duration;
        let mut layers = Vec::new();
        let mut skeletons = Vec::new();
        let mut physics_world = None;
        let mut camera_shake = None;

        // Background layer with subtle framing parallax
        if let Some(bg) = &bg_id {
            let bg_scale = if bg.contains("enchanted") || bg.contains("cinema") {
                [1.06, 1.06]
            } else {
                [1.08, 1.08]
            };
            let bg_pan_x = match beat.framing {
                ShotFraming::Establishing => -28.0,
                ShotFraming::TrackingMedium => -52.0,
                ShotFraming::CottageReveal => -40.0,
                ShotFraming::PropReveal => -20.0,
                ShotFraming::CloseUp => -16.0,
                ShotFraming::Climax => -24.0,
            };
            layers.push(base_layer(
                format!("{}-bg", beat.id),
                bg.clone(),
                Transform {
                    position: Animated::Keyframes(Keyframes {
                        keyframes: vec![
                            Keyframe::new(0.0, [-12.0, -10.0]),
                            Keyframe::with_easing(dur, [bg_pan_x, -10.0], Easing::EaseInOut),
                        ],
                    }),
                    scale: Animated::Static(bg_scale),
                    rotation: Animated::Static(0.0),
                    opacity: Animated::Static(1.0),
                 ..Default::default() },
                dur,
            ));
        }

        // Optional midground cottage if using modular SVG background
        if let Some(cot) = &cottage_id {
            if !bg_id.as_deref().unwrap_or("").contains("enchanted")
                && matches!(beat.framing, ShotFraming::Establishing | ShotFraming::Climax)
            {
                let mut l = base_layer(
                    format!("{}-cottage", beat.id),
                    cot.clone(),
                    Transform {
                        position: Animated::Static([995.0, 560.0]),
                        scale: Animated::Static([0.78, 0.78]),
                        rotation: Animated::Static(0.0),
                        opacity: Animated::Static(0.95),
                     ..Default::default() },
                    dur,
                );
                l.anchor = Anchor::BottomCenter;
                layers.push(l);
            }
        }

        // Atmospheric fog + volumetric God Rays
        let mut fog = procedural_layer(format!("{}-fog", beat.id), dur);
        fog.weather = Some(WeatherEffect {
            kind: WeatherKind::Fog,
            intensity: if beat.framing == ShotFraming::Establishing { 0.85 } else { 0.55 },
            wind_x: -32.0,
            color: [199, 210, 254, 130],
            splash_y: 580.0,
            seed: 10 + idx as u32,
        });
        layers.push(fog);

        if matches!(
            beat.framing,
            ShotFraming::Establishing
                | ShotFraming::TrackingMedium
                | ShotFraming::CottageReveal
                | ShotFraming::PropReveal
                | ShotFraming::CloseUp
        ) {
            let mut rays = procedural_layer(format!("{}-godrays", beat.id), dur);
            rays.god_rays = Some(GodRays {
                origin: [1040.0, 75.0],
                count: 6,
                angle_range: [112.0, 152.0],
                length: 840.0,
                color: [254, 243, 199, 72],
                shimmer_speed: 1.1,
            });
            layers.push(rays);
        }

        // Warm cottage/magic point light
        let mut light_layer = procedural_layer(format!("{}-light", beat.id), dur);
        light_layer.transform.position = match beat.framing {
            ShotFraming::CloseUp => Animated::Static([720.0, 355.0]),
            _ => Animated::Static([960.0, 440.0]),
        };
        light_layer.light = Some(PointLight2D {
            radius: if beat.framing == ShotFraming::CloseUp { 220.0 } else { 260.0 },
            color: if beat.framing == ShotFraming::CloseUp {
                [248, 113, 113, 145]
            } else {
                [253, 224, 71, 150]
            },
            intensity: 0.85,
            flicker_speed: 2.2,
            flicker_amount: 0.06,
        });
        layers.push(light_layer);

        // Character & Prop Choreography per ShotFraming
        match beat.framing {
            ShotFraming::Establishing | ShotFraming::CottageReveal => {
                // Wide/establishing or warm cottage reveal with distant hero
                if has_rig_parts {
                    let rig = build_hero_skeleton(
                        "hero_rig",
                        vec![
                            Keyframe::new(0.0, [340.0, 465.0]),
                            Keyframe::with_easing(dur, [450.0, 460.0], Easing::EaseInOut),
                        ],
                        [520.0, 430.0],
                        [540.0, 420.0],
                        dur,
                        -220.0,
                    );
                    skeletons.push(rig);
                    append_rigged_hero_layers(
                        &mut layers,
                        &beat.id,
                        "hero_rig",
                        head_id.as_deref().unwrap(),
                        torso_id.as_deref().unwrap(),
                        hand_id.as_deref(),
                        None,
                        0.72,
                        dur,
                    );
                }
            }
            ShotFraming::PropReveal => {
                // Mysterious prop reveal with glowing light & swirling curl stardust
                if let Some(prop) = &prop_id {
                    let mut pl = base_layer(
                        format!("{}-prop", beat.id),
                        prop.clone(),
                        Transform {
                            position: Animated::Static([655.0, 355.0]),
                            scale: Animated::Static([0.92, 0.92]),
                            rotation: Animated::Static(0.0),
                            opacity: Animated::Static(1.0),
                         ..Default::default() },
                        dur,
                    );
                    pl.anchor = Anchor::Center;
                    pl.behaviors = vec![
                        Behavior { kind: BehaviorKind::Float, speed: 1.4, amplitude: 0.9 },
                        Behavior { kind: BehaviorKind::Pulse, speed: 1.2, amplitude: 0.7 },
                    ];
                    layers.push(pl);
                }
                if let Some(star) = &star_id {
                    let mut p = base_layer(
                        format!("{}-curl-dust", beat.id),
                        star.clone(),
                        Transform {
                            position: Animated::Static([655.0, 355.0]),
                            scale: Animated::Static([1.0, 1.0]),
                            rotation: Animated::Static(0.0),
                            opacity: Animated::Static(0.95),
                         ..Default::default() },
                        dur,
                    );
                    p.anchor = Anchor::Center;
                    p.particles = Some(ParticleEmitter {
                        seed: 77 + idx as u64,
                        rate: 18.0,
                        lifetime: 2.3,
                        spread: [260.0, 200.0],
                        velocity: [-10.0, -26.0],
                        velocity_jitter: [20.0, 16.0],
                        gravity: [0.0, -8.0],
                        scale_range: [0.16, 0.03],
                        rotation_speed: 70.0,
                        turbulence_strength: 78.0,
                        turbulence_scale: 0.008,
                    });
                    layers.push(p);
                }
            }
            ShotFraming::TrackingMedium => {
                // Hero walking gracefully through woods with Verlet wind-blown cape & skirt
                if has_rig_parts {
                    let rig = build_hero_skeleton(
                        "hero_rig",
                        vec![
                            Keyframe::new(0.0, [310.0, 435.0]),
                            Keyframe::with_easing(dur * 0.33, [430.0, 427.0], Easing::EaseInOut),
                            Keyframe::with_easing(dur * 0.66, [550.0, 435.0], Easing::EaseInOut),
                            Keyframe::with_easing(dur, [640.0, 429.0], Easing::EaseInOut),
                        ],
                        [410.0, 410.0],
                        [730.0, 385.0],
                        dur,
                        -310.0,
                    );
                    skeletons.push(rig);
                    append_rigged_hero_layers(
                        &mut layers,
                        &beat.id,
                        "hero_rig",
                        head_id.as_deref().unwrap(),
                        torso_id.as_deref().unwrap(),
                        hand_id.as_deref(),
                        None,
                        1.0,
                        dur,
                    );
                } else {
                    let mut hero = base_layer(
                        format!("{}-hero", beat.id),
                        fallback_char.clone(),
                        Transform {
                            position: Animated::Keyframes(Keyframes {
                                keyframes: vec![
                                    Keyframe::new(0.0, [300.0, 560.0]),
                                    Keyframe::with_easing(dur, [640.0, 560.0], Easing::EaseInOut),
                                ],
                            }),
                            scale: Animated::Static([1.0, 1.0]),
                            rotation: Animated::Static(0.0),
                            opacity: Animated::Static(1.0),
                         ..Default::default() },
                        dur,
                    );
                    hero.anchor = Anchor::BottomCenter;
                    hero.behaviors = vec![Behavior {
                        kind: BehaviorKind::Walk,
                        speed: 1.6,
                        amplitude: 0.85,
                    }];
                    layers.push(hero);
                }
            }
            ShotFraming::CloseUp => {
                // Intimate Close-Up: Hero reaches via 2-Bone IK toward the glowing prop + gaze LookAt
                let prop_layer_id = format!("{}-prop", beat.id);
                if has_rig_parts {
                    let rig = build_hero_skeleton(
                        "hero_rig",
                        vec![
                            Keyframe::new(0.0, [545.0, 435.0]),
                            Keyframe::with_easing(dur, [560.0, 432.0], Easing::EaseInOut),
                        ],
                        [635.0, 405.0],
                        [706.0, 356.0],
                        dur,
                        -210.0,
                    );
                    skeletons.push(rig);
                    append_rigged_hero_layers(
                        &mut layers,
                        &beat.id,
                        "hero_rig",
                        head_id.as_deref().unwrap(),
                        torso_id.as_deref().unwrap(),
                        hand_id.as_deref(),
                        Some(&prop_layer_id),
                        1.02,
                        dur,
                    );
                }
                if let Some(prop) = &prop_id {
                    let mut pl = base_layer(
                        prop_layer_id,
                        prop.clone(),
                        Transform {
                            position: Animated::Static([732.0, 352.0]),
                            scale: Animated::Static([0.78, 0.78]),
                            rotation: Animated::Static(0.0),
                            opacity: Animated::Static(1.0),
                         ..Default::default() },
                        dur,
                    );
                    pl.anchor = Anchor::Center;
                    pl.behaviors = vec![
                        Behavior { kind: BehaviorKind::Float, speed: 1.3, amplitude: 0.7 },
                        Behavior { kind: BehaviorKind::Pulse, speed: 1.1, amplitude: 0.6 },
                    ];
                    layers.push(pl);
                }
                if let Some(star) = &star_id {
                    let mut p = base_layer(
                        format!("{}-curl-dust", beat.id),
                        star.clone(),
                        Transform {
                            position: Animated::Static([720.0, 355.0]),
                            scale: Animated::Static([1.0, 1.0]),
                            rotation: Animated::Static(0.0),
                            opacity: Animated::Static(0.92),
                         ..Default::default() },
                        dur,
                    );
                    p.anchor = Anchor::Center;
                    p.particles = Some(ParticleEmitter {
                        seed: 88,
                        rate: 16.0,
                        lifetime: 2.2,
                        spread: [240.0, 180.0],
                        velocity: [-12.0, -24.0],
                        velocity_jitter: [18.0, 14.0],
                        gravity: [0.0, -8.0],
                        scale_range: [0.16, 0.03],
                        rotation_speed: 65.0,
                        turbulence_strength: 72.0,
                        turbulence_scale: 0.008,
                    });
                    layers.push(p);
                }
            }
            ShotFraming::Climax => {
                // Climax: Rigid-body prop drops & bounces with glowing MotionTrail + CameraShake + Water ripples!
                physics_world = Some(PhysicsWorld {
                    gravity: [0.0, 820.0],
                    bounds: Some([80.0, 0.0, 1200.0, 560.0]),
                    bodies: vec![RigidBodySpec {
                        id: "hero_prop_body".to_string(),
                        shape: RigidBodyShape::Circle { radius: 30.0 },
                        position: [690.0, 210.0],
                        velocity: [115.0, -45.0],
                        rotation: 0.0,
                        angular_velocity: 45.0,
                        mass: 1.0,
                        restitution: 0.66,
                        friction: 0.93,
                        is_static: false,
                    }],
                });
                camera_shake = Some(CameraShake {
                    intensity: 11.0,
                    frequency: 24.0,
                    start: 0.85,
                    duration: 0.55,
                });

                if has_rig_parts {
                    let rig = build_hero_skeleton(
                        "hero_rig",
                        vec![
                            Keyframe::new(0.0, [520.0, 430.0]),
                            Keyframe::with_easing(dur, [505.0, 432.0], Easing::EaseOut),
                        ],
                        [620.0, 360.0],
                        [640.0, 395.0],
                        dur,
                        -340.0,
                    );
                    skeletons.push(rig);
                    append_rigged_hero_layers(
                        &mut layers,
                        &beat.id,
                        "hero_rig",
                        head_id.as_deref().unwrap(),
                        torso_id.as_deref().unwrap(),
                        hand_id.as_deref(),
                        Some("climax-prop"),
                        0.96,
                        dur,
                    );
                }

                let mut trail = procedural_layer(format!("{}-trail", beat.id), dur);
                trail.trail = Some(MotionTrail {
                    target: "climax-prop".to_string(),
                    duration: 0.48,
                    samples: 20,
                    width: 28.0,
                    color_head: [254, 240, 138, 225],
                    color_tail: [239, 68, 68, 0],
                });
                layers.push(trail);

                if let Some(prop) = &prop_id {
                    let mut pl = base_layer(
                        "climax-prop".to_string(),
                        prop.clone(),
                        Transform {
                            position: Animated::Static([0.0, 0.0]),
                            scale: Animated::Static([0.7, 0.7]),
                            rotation: Animated::Static(0.0),
                            opacity: Animated::Static(1.0),
                         ..Default::default() },
                        dur,
                    );
                    pl.anchor = Anchor::Center;
                    pl.rigid_body = Some("hero_prop_body".to_string());
                    layers.push(pl);
                }

                let mut water = procedural_layer(format!("{}-water", beat.id), dur);
                water.transform.position = Animated::Static([-30.0, 562.0]);
                water.water = Some(WaterSurface {
                    width: 1340.0,
                    height: 170.0,
                    columns: 80,
                    wave_amplitude: 6.5,
                    wave_speed: 2.4,
                    color_top: [56, 189, 248, 190],
                    color_bottom: [12, 74, 110, 240],
                    foam_color: [240, 249, 255, 220],
                    ripples: vec![
                        WaterRipple { time: 0.9, x_ratio: 0.62, strength: 18.0 },
                        WaterRipple { time: 2.0, x_ratio: 0.72, strength: 14.0 },
                    ],
                });
                layers.push(water);
            }
        }

        // Foreground silhouette parallax for real cinematic depth
        if let Some(fg) = &fg_id {
            if matches!(beat.framing, ShotFraming::Establishing | ShotFraming::TrackingMedium) {
                let mut fgl = base_layer(
                    format!("{}-fg-silhouette", beat.id),
                    fg.clone(),
                    Transform {
                        position: Animated::Keyframes(Keyframes {
                            keyframes: vec![
                                Keyframe::new(0.0, [0.0, 0.0]),
                                Keyframe::with_easing(dur, [-140.0, 0.0], Easing::Linear),
                            ],
                        }),
                        scale: Animated::Static([1.15, 1.15]),
                        rotation: Animated::Static(0.0),
                        opacity: Animated::Static(0.92),
                     ..Default::default() },
                    dur,
                );
                fgl.behaviors = vec![Behavior {
                    kind: BehaviorKind::WindSway,
                    speed: 0.6,
                    amplitude: 0.45,
                }];
                layers.push(fgl);
            }
        }

        // Gentle atmospheric snowfall across Tracking & Climax
        if matches!(beat.framing, ShotFraming::TrackingMedium | ShotFraming::Climax) {
            let mut snow = procedural_layer(format!("{}-snow", beat.id), dur);
            snow.weather = Some(WeatherEffect {
                kind: WeatherKind::Snow,
                intensity: 0.55,
                wind_x: -60.0,
                color: [248, 250, 252, 185],
                splash_y: 580.0,
                seed: 200 + idx as u32,
            });
            layers.push(snow);
        }

        // Screen-space cinema subtitle locked cleanly above bottom letterbox bar (never clipped by zoom/shake!)
        let mut cap = procedural_layer(format!("{}-caption", beat.id), dur);
        cap.screen_space = true;
        cap.text = Some(TextStyle {
            content: beat.caption.clone(),
            font_size: 23.0,
            color: [248, 250, 252, 240],
            font_family: None,
            ..Default::default()
        });
        cap.transform = Transform {
            position: Animated::Static([72.0, 594.0]),
            scale: Animated::Static([1.0, 1.0]),
            rotation: Animated::Static(0.0),
            opacity: Animated::Keyframes(Keyframes {
                keyframes: vec![
                    Keyframe::new(0.0, 0.0),
                    Keyframe::with_easing(0.35, 1.0, Easing::EaseOut),
                    Keyframe::new((dur - 0.35).max(0.4), 1.0),
                    Keyframe::with_easing(dur, 0.0, Easing::EaseIn),
                ],
            }),
         ..Default::default() };
        layers.push(cap);

        // Camera choreography per ShotFraming
        let camera = match beat.framing {
            ShotFraming::Establishing => Camera {
                position: Animated::Keyframes(Keyframes {
                    keyframes: vec![
                        Keyframe::new(0.0, [-30.0, -10.0]),
                        Keyframe::with_easing(dur, [20.0, 5.0], Easing::EaseInOut),
                    ],
                }),
                zoom: Animated::Keyframes(Keyframes {
                    keyframes: vec![
                        Keyframe::new(0.0, 1.0),
                        Keyframe::with_easing(dur, 1.14, Easing::EaseInOut),
                    ],
                }),
             ..Default::default() },
            ShotFraming::TrackingMedium => Camera {
                position: Animated::Keyframes(Keyframes {
                    keyframes: vec![
                        Keyframe::new(0.0, [-90.0, 15.0]),
                        Keyframe::with_easing(dur, [40.0, 10.0], Easing::EaseInOut),
                    ],
                }),
                zoom: Animated::Keyframes(Keyframes {
                    keyframes: vec![
                        Keyframe::new(0.0, 1.16),
                        Keyframe::with_easing(dur, 1.24, Easing::EaseInOut),
                    ],
                }),
             ..Default::default() },
            ShotFraming::CottageReveal => Camera {
                position: Animated::Keyframes(Keyframes {
                    keyframes: vec![
                        Keyframe::new(0.0, [45.0, -5.0]),
                        Keyframe::with_easing(dur, [115.0, -10.0], Easing::EaseInOut),
                    ],
                }),
                zoom: Animated::Keyframes(Keyframes {
                    keyframes: vec![
                        Keyframe::new(0.0, 1.15),
                        Keyframe::with_easing(dur, 1.32, Easing::EaseInOut),
                    ],
                }),
             ..Default::default() },
            ShotFraming::PropReveal => Camera {
                position: Animated::Keyframes(Keyframes {
                    keyframes: vec![
                        Keyframe::new(0.0, [10.0, -10.0]),
                        Keyframe::with_easing(dur, [25.0, -18.0], Easing::EaseInOut),
                    ],
                }),
                zoom: Animated::Keyframes(Keyframes {
                    keyframes: vec![
                        Keyframe::new(0.0, 1.35),
                        Keyframe::with_easing(dur, 1.58, Easing::EaseInOut),
                    ],
                }),
             ..Default::default() },
            ShotFraming::CloseUp => Camera {
                position: Animated::Keyframes(Keyframes {
                    keyframes: vec![
                        Keyframe::new(0.0, [20.0, -18.0]),
                        Keyframe::with_easing(dur, [48.0, -24.0], Easing::EaseInOut),
                    ],
                }),
                zoom: Animated::Keyframes(Keyframes {
                    keyframes: vec![
                        Keyframe::new(0.0, 1.48),
                        Keyframe::with_easing(dur, 1.66, Easing::EaseInOut),
                    ],
                }),
             ..Default::default() },
            ShotFraming::Climax => Camera {
                position: Animated::Keyframes(Keyframes {
                    keyframes: vec![
                        Keyframe::new(0.0, [20.0, 0.0]),
                        Keyframe::with_easing(dur, [55.0, 20.0], Easing::EaseOut),
                    ],
                }),
                zoom: Animated::Keyframes(Keyframes {
                    keyframes: vec![
                        Keyframe::new(0.0, 1.18),
                        Keyframe::with_easing(dur, 1.06, Easing::EaseOut),
                    ],
                }),
             ..Default::default() },
        };

        shots.push(Shot {
            id: beat.id.clone(),
            start: cursor,
            duration: dur,
            background: Some(beat.background),
            skeletons,
            physics_world,
            post_process: Some(PostProcess {
                bloom_threshold: 0.68,
                bloom_intensity: 0.46,
                vignette: 0.36,
                warmth: beat.warmth,
                letterbox: 0.105,
                dof_blur: if beat.framing == ShotFraming::CloseUp { 0.42 } else { 0.18 },
                ..Default::default()
            }),
            camera_shake,
            on_enter: Vec::new(),
            on_exit: Vec::new(),
            on_key: Vec::new(),
            on_event: Vec::new(),
            on_tick: Vec::new(),
            ground_y: None,
            transition_in: if idx == 0 {
                Some(Transition { kind: TransitionKind::Fade, duration: 0.45 })
            } else {
                Some(Transition { kind: TransitionKind::Fade, duration: 0.22 })
            },
            transition_out: if idx + 1 == beats.len() {
                Some(Transition { kind: TransitionKind::Fade, duration: 0.55 })
            } else {
                None
            },
            camera,
            layers,
        });
        cursor += dur;
    }
    stages.push("AutoRig & Cinema: assembled 4-shot framing, Verlet cloth, 2-Bone IK, 2D rigid-body, fog/snow, Bloom & 2.39:1 letterbox".to_string());

    let mut project = Project {
        schema: "vectorfilm.scene/v0".to_string(),
        project: "cinema-directed-film".to_string(),
        duration: cursor,
        canvas: Canvas {
            width: 1280,
            height: 720,
            background: [15, 23, 42, 255],
        },
        assets,
        audio: Vec::new(),
        symbols: Vec::new(),
        glyph_fonts: std::collections::HashMap::new(),
        state_machines: Vec::new(),
        data_bindings: Vec::new(),
        tracks: Vec::new(),
        shots,
    };

    // Stage 5: Visual & Structural Critic + Auto-Repair
    let mut adjustments = auto_repair_project(&mut project);
    let visual_report = crate::critic::critique_and_repair_project(&mut project, true);
    for issue in &visual_report.issues {
        adjustments.push(format!("[visual-critic] {}: {}", issue.shot_id, issue.message));
    }
    if let Err(errs) = project.validate() {
        let diag: Vec<String> = errs.into_iter().map(|e| e.to_string()).collect();
        return Err(AiError::ValidationFailed {
            attempts: 1,
            diagnostics: diag,
        });
    }
    stages.push(format!(
        "Critic: validated cleanly (score={}/100, {} adjustments)",
        visual_report.score,
        adjustments.len()
    ));

    Ok(DirectorReport {
        stages_completed: stages,
        generated_assets,
        asset_manifest,
        sprite_sheets,
        critic_adjustments: adjustments,
        project,
    })
}

fn discover_hybrid_assets(assets_dir: &Path, asset_prefix: &str) -> Vec<Asset> {
    let mut assets = Vec::new();
    if let Ok(entries) = fs::read_dir(assets_dir) {
        let mut files: Vec<_> = entries.filter_map(|e| e.ok()).collect();
        files.sort_by_key(|e| e.file_name());
        for entry in files {
            let path = entry.path();
            let ext = path
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            if ext != "png" && ext != "svg" {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if stem.ends_with("_raw") {
                continue;
            }
            if assets.iter().any(|a: &Asset| a.id == stem) {
                continue;
            }
            let fname = entry.file_name().to_string_lossy().to_string();
            let kind = if stem.contains("fg_") || stem.contains("_fg") {
                "foreground"
            } else if stem.contains("bg_") || stem.contains("forest") || stem.contains("city") || stem.contains("cottage") {
                "background"
            } else if stem.contains("_head") || stem.contains("_torso") || stem.contains("_hand") || stem.contains("_arm") {
                "character_part"
            } else if stem.contains("apple") || stem.contains("star") || stem.contains("moon") {
                "prop"
            } else {
                "character"
            };
            assets.push(Asset {
                id: stem.to_string(),
                kind: kind.to_string(),
                source: format!("{asset_prefix}/{fname}"),
            });
        }
    }
    if assets.is_empty() {
        assets = discover_svg_assets(assets_dir, asset_prefix);
    }
    assets
}

fn build_hero_skeleton(
    id: &str,
    origin_kfs: Vec<Keyframe<[f32; 2]>>,
    ik_start: [f32; 2],
    ik_end: [f32; 2],
    dur: f32,
    wind_x: f32,
) -> Skeleton {
    Skeleton {
        id: id.to_string(),
        origin: Animated::Keyframes(Keyframes { keyframes: origin_kfs }),
        bones: vec![
            Bone {
                id: "spine".to_string(),
                parent: None,
                rest_pos: [0.0, 0.0],
                length: 78.0,
                rest_angle: -90.0,
                pose_angle: Animated::Keyframes(Keyframes {
                    keyframes: vec![
                        Keyframe::new(0.0, 2.0),
                        Keyframe::with_easing(dur * 0.5, -2.5, Easing::EaseInOut),
                        Keyframe::with_easing(dur, 3.0, Easing::EaseInOut),
                    ],
                }),
            },
            Bone {
                id: "neck".to_string(),
                parent: Some("spine".to_string()),
                rest_pos: [0.0, 0.0],
                length: 8.0,
                rest_angle: 0.0,
                pose_angle: Animated::Static(0.0),
            },
            Bone {
                id: "cape_1".to_string(),
                parent: Some("spine".to_string()),
                rest_pos: [-10.0, -8.0],
                length: 70.0,
                rest_angle: 205.0,
                pose_angle: Animated::Static(0.0),
            },
            Bone {
                id: "cape_2".to_string(),
                parent: Some("cape_1".to_string()),
                rest_pos: [0.0, 0.0],
                length: 72.0,
                rest_angle: 8.0,
                pose_angle: Animated::Static(0.0),
            },
            Bone {
                id: "cape_3".to_string(),
                parent: Some("cape_2".to_string()),
                rest_pos: [0.0, 0.0],
                length: 68.0,
                rest_angle: 8.0,
                pose_angle: Animated::Static(0.0),
            },
            Bone {
                id: "skirt_1".to_string(),
                parent: None,
                rest_pos: [0.0, -4.0],
                length: 68.0,
                rest_angle: 90.0,
                pose_angle: Animated::Static(0.0),
            },
            Bone {
                id: "skirt_2".to_string(),
                parent: Some("skirt_1".to_string()),
                rest_pos: [0.0, 0.0],
                length: 72.0,
                rest_angle: 0.0,
                pose_angle: Animated::Static(0.0),
            },
            Bone {
                id: "arm_l_upper".to_string(),
                parent: Some("spine".to_string()),
                rest_pos: [-12.0, -24.0],
                length: 52.0,
                rest_angle: 195.0,
                pose_angle: Animated::Keyframes(Keyframes {
                    keyframes: vec![
                        Keyframe::new(0.0, 10.0),
                        Keyframe::with_easing(dur * 0.5, -14.0, Easing::EaseInOut),
                        Keyframe::with_easing(dur, 8.0, Easing::EaseInOut),
                    ],
                }),
            },
            Bone {
                id: "arm_l_lower".to_string(),
                parent: Some("arm_l_upper".to_string()),
                rest_pos: [0.0, 0.0],
                length: 46.0,
                rest_angle: -22.0,
                pose_angle: Animated::Static(-12.0),
            },
            Bone {
                id: "arm_r_upper".to_string(),
                parent: Some("spine".to_string()),
                rest_pos: [-12.0, 24.0],
                length: 56.0,
                rest_angle: 150.0,
                pose_angle: Animated::Static(0.0),
            },
            Bone {
                id: "arm_r_lower".to_string(),
                parent: Some("arm_r_upper".to_string()),
                rest_pos: [0.0, 0.0],
                length: 52.0,
                rest_angle: -25.0,
                pose_angle: Animated::Static(0.0),
            },
        ],
        ik_constraints: vec![IkConstraint {
            upper_bone: "arm_r_upper".to_string(),
            lower_bone: "arm_r_lower".to_string(),
            bend_sign: 1.0,
            target: Animated::Keyframes(Keyframes {
                keyframes: vec![
                    Keyframe::new(0.0, ik_start),
                    Keyframe::with_easing(dur, ik_end, Easing::EaseInOut),
                ],
            }),
        }],
        physics_chains: vec![
            PhysicsChain {
                bones: vec!["cape_1".to_string(), "cape_2".to_string(), "cape_3".to_string()],
                gravity: 460.0,
                wind: [wind_x, -38.0],
                turbulence: 0.8,
                stiffness: 0.14,
                damping: 0.94,
                seed: 42,
            },
            PhysicsChain {
                bones: vec!["skirt_1".to_string(), "skirt_2".to_string()],
                gravity: 620.0,
                wind: [wind_x * 0.25, 0.0],
                turbulence: 0.3,
                stiffness: 0.45,
                damping: 0.93,
                seed: 99,
            },
        ],
        actions: vec![
            ActionClip {
                kind: ActionKind::IdleCurious,
                start: 0.0,
                end: dur * 0.45,
                intensity: 0.9,
            },
            ActionClip {
                kind: ActionKind::ReachGentle,
                start: dur * 0.4,
                end: dur,
                intensity: 1.0,
            },
        ],
        weighted_meshes: Vec::new(),
    }
}

#[allow(clippy::too_many_arguments)]
fn append_rigged_hero_layers(
    layers: &mut Vec<Layer>,
    prefix: &str,
    skel_id: &str,
    head_id: &str,
    torso_id: &str,
    hand_id: Option<&str>,
    look_target: Option<&str>,
    part_scale: f32,
    dur: f32,
) {
    let mut cape = procedural_layer(format!("{prefix}-cape"), dur);
    cape.skinned_ribbon = Some(SkinnedRibbon {
        skeleton: skel_id.to_string(),
        bones: vec!["cape_1".to_string(), "cape_2".to_string(), "cape_3".to_string()],
        width_top: 56.0 * part_scale,
        width_bottom: 152.0 * part_scale,
        segments: 24,
        color_top: [185, 28, 28, 252],
        color_bottom: [88, 18, 24, 255],
        fold_intensity: 0.24,
        outline_color: Some([48, 14, 16, 230]),
        outline_width: 2.2,
        hem_wave: 10.0,
        flare_curve: 0.82,
        pleat_count: 5,
        texture_asset: None,
    });
    layers.push(cape);

    for (arm_name, u, l) in [
        ("arm-l", "arm_l_upper", "arm_l_lower"),
        ("arm-r", "arm_r_upper", "arm_r_lower"),
    ] {
        let mut arm = procedural_layer(format!("{prefix}-{arm_name}"), dur);
        arm.skinned_ribbon = Some(SkinnedRibbon {
            skeleton: skel_id.to_string(),
            bones: vec![u.to_string(), l.to_string()],
            width_top: 17.0 * part_scale,
            width_bottom: 11.5 * part_scale,
            segments: 14,
            color_top: [254, 236, 208, 255],
            color_bottom: [243, 198, 152, 255],
            fold_intensity: 0.12,
            outline_color: Some([62, 38, 26, 225]),
            outline_width: 1.8,
            hem_wave: 0.0,
            flare_curve: 1.0,
            pleat_count: 3,
            texture_asset: None,
        });
        layers.push(arm);
        if let Some(hid) = hand_id {
            let mut h = base_layer(
                format!("{prefix}-{arm_name}-hand"),
                hid.to_string(),
                Transform {
                    position: Animated::Static([0.0, 0.0]),
                    scale: Animated::Static([0.82 * part_scale, 0.82 * part_scale]),
                    rotation: Animated::Static(0.0),
                    opacity: Animated::Static(1.0),
                 ..Default::default() },
                dur,
            );
            h.anchor = Anchor::Center;
            h.bone = Some(BoneBinding {
                skeleton: skel_id.to_string(),
                bone: l.to_string(),
                attach_to_end: true,
            });
            layers.push(h);
        }
    }

    let mut skirt = procedural_layer(format!("{prefix}-skirt"), dur);
    skirt.skinned_ribbon = Some(SkinnedRibbon {
        skeleton: skel_id.to_string(),
        bones: vec!["skirt_1".to_string(), "skirt_2".to_string()],
        width_top: 62.0 * part_scale,
        width_bottom: 154.0 * part_scale,
        segments: 20,
        color_top: [250, 204, 21, 255],
        color_bottom: [161, 98, 7, 255],
        fold_intensity: 0.26,
        outline_color: Some([78, 48, 16, 225]),
        outline_width: 2.2,
        hem_wave: 12.0,
        flare_curve: 0.62,
        pleat_count: 7,
        texture_asset: None,
    });
    layers.push(skirt);

    let mut torso = base_layer(
        format!("{prefix}-torso"),
        torso_id.to_string(),
        Transform {
            position: Animated::Static([-12.0 * part_scale, 0.0]),
            scale: Animated::Static([part_scale, part_scale]),
            rotation: Animated::Static(90.0),
            opacity: Animated::Static(1.0),
         ..Default::default() },
        dur,
    );
    torso.anchor = Anchor::BottomCenter;
    torso.bone = Some(BoneBinding {
        skeleton: skel_id.to_string(),
        bone: "spine".to_string(),
        attach_to_end: false,
    });
    layers.push(torso);

    let mut head = base_layer(
        format!("{prefix}-head"),
        head_id.to_string(),
        Transform {
            position: Animated::Static([-34.0 * part_scale, 0.0]),
            scale: Animated::Static([0.96 * part_scale, 0.96 * part_scale]),
            rotation: Animated::Static(90.0),
            opacity: Animated::Static(1.0),
         ..Default::default() },
        dur,
    );
    head.anchor = Anchor::BottomCenter;
    head.bone = Some(BoneBinding {
        skeleton: skel_id.to_string(),
        bone: "neck".to_string(),
        attach_to_end: true,
    });
    if let Some(target) = look_target {
        head.look_at = Some(LookAt {
            target_layer: Some(target.to_string()),
            point: None,
            max_angle_deg: 18.0,
            max_shift: 0.0,
        });
    }
    layers.push(head);
}

fn procedural_layer(id: String, dur: f32) -> Layer {
    base_layer(
        id,
        String::new(),
        Transform {
            position: Animated::Static([0.0, 0.0]),
            scale: Animated::Static([1.0, 1.0]),
            rotation: Animated::Static(0.0),
            opacity: Animated::Static(1.0),
         ..Default::default() },
        dur,
    )
}

fn base_layer(id: String, asset: String, transform: Transform, dur: f32) -> Layer {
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
        asset,
        text: None,
        particles: None,
        clip_rect: None,
        anchor: Anchor::TopLeft,
        behaviors: Vec::new(),
        transform,
        visibility: Visibility { from: 0.0, to: dur },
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

fn plan_dynamic_storyboard(prompt: &str, total_duration: f32) -> Vec<StoryBeat> {
    // Split user story into natural clauses/beats (supports 3..8+ dynamic shots!)
    let raw_clauses: Vec<String> = prompt
        .split(['，', '。', '；', '！', ',', '.', ';', '!', '\n'])
        .map(|s| s.trim())
        .filter(|s| s.chars().count() >= 2)
        .map(|s| s.to_string())
        .collect();

    if raw_clauses.len() >= 3 {
        let count = raw_clauses.len().min(8);
        let per_shot = (total_duration / count as f32).max(2.2);
        return raw_clauses
            .into_iter()
            .take(count)
            .enumerate()
            .map(|(i, clause)| {
                let lower = clause.to_lowercase();
                let framing = if i == 0 {
                    ShotFraming::Establishing
                } else if i + 1 == count
                    || clause.contains("坠")
                    || clause.contains("落")
                    || clause.contains("涟漪")
                    || clause.contains("碰撞")
                    || lower.contains("drop")
                    || lower.contains("climax")
                {
                    ShotFraming::Climax
                } else if clause.contains("伸手")
                    || clause.contains("触碰")
                    || clause.contains("靠近")
                    || clause.contains("特写")
                    || lower.contains("close")
                    || lower.contains("reach")
                {
                    ShotFraming::CloseUp
                } else if clause.contains("苹果")
                    || clause.contains("宝物")
                    || clause.contains("浮现")
                    || lower.contains("apple")
                {
                    ShotFraming::PropReveal
                } else if clause.contains("小屋")
                    || clause.contains("灯")
                    || clause.contains("窗")
                    || lower.contains("cottage")
                {
                    ShotFraming::CottageReveal
                } else {
                    ShotFraming::TrackingMedium
                };
                let warmth = match framing {
                    ShotFraming::Establishing => -0.06,
                    ShotFraming::CottageReveal => 0.16,
                    ShotFraming::PropReveal => 0.10,
                    ShotFraming::CloseUp => 0.14,
                    ShotFraming::Climax => 0.08,
                    ShotFraming::TrackingMedium => 0.04,
                };
                StoryBeat {
                    id: format!("shot-{:02}", i + 1),
                    framing,
                    duration: per_shot,
                    background: [15, 23, 42, 255],
                    caption: format!("第 {} 镜 · {}", i + 1, truncate_caption(&clause, 36)),
                    warmth,
                }
            })
            .collect();
    }

    // Fallback: expand a single short phrase into a classic 4-shot arc
    let d1 = (total_duration * 0.23).max(2.5);
    let d2 = (total_duration * 0.27).max(2.5);
    let d3 = (total_duration * 0.23).max(2.5);
    let d4 = (total_duration - d1 - d2 - d3).max(2.5);

    vec![
        StoryBeat {
            id: "shot-01-establishing".to_string(),
            framing: ShotFraming::Establishing,
            duration: d1,
            background: [15, 23, 42, 255],
            caption: format!("第一幕 · {}", truncate_caption(prompt, 36)),
            warmth: -0.06,
        },
        StoryBeat {
            id: "shot-02-tracking".to_string(),
            framing: ShotFraming::TrackingMedium,
            duration: d2,
            background: [18, 28, 48, 255],
            caption: "第二幕 · 穿越暮色森林，红披风在风中猎猎作响".to_string(),
            warmth: 0.06,
        },
        StoryBeat {
            id: "shot-03-closeup".to_string(),
            framing: ShotFraming::CloseUp,
            duration: d3,
            background: [24, 24, 44, 255],
            caption: "第三幕 · 奇异的光芒在眼前浮现".to_string(),
            warmth: 0.14,
        },
        StoryBeat {
            id: "shot-04-climax".to_string(),
            framing: ShotFraming::Climax,
            duration: d4,
            background: [14, 22, 38, 255],
            caption: "第四幕 · 命运骤然坠落，林间湖面泛起涟漪".to_string(),
            warmth: 0.12,
        },
    ]
}

fn desired_assets_for_prompt(prompt: &str) -> Vec<(&'static str, &'static str)> {
    let lower = prompt.to_lowercase();
    let mut out = vec![("star", "star")];
    if prompt.contains("猫") || lower.contains("cat") {
        out.push(("cat", "cat"));
    } else if prompt.contains("机器人") || lower.contains("robot") {
        out.push(("robot", "robot"));
    }
    if prompt.contains("月") || lower.contains("moon") {
        out.push(("moon", "moon"));
    }
    if prompt.contains("城") || lower.contains("city") {
        out.push(("city", "city"));
    }
    out
}

fn pick_asset(assets: &[Asset], preferred: &[&str], fallback_kind: &str) -> String {
    pick_asset_opt(assets, preferred, fallback_kind)
        .or_else(|| assets.first().map(|a| a.id.clone()))
        .unwrap_or_else(|| "fox".to_string())
}

fn pick_asset_opt(assets: &[Asset], preferred: &[&str], fallback_kind: &str) -> Option<String> {
    for pref in preferred {
        if let Some(a) = assets.iter().find(|a| a.id == *pref) {
            return Some(a.id.clone());
        }
    }
    for pref in preferred {
        if let Some(a) = assets.iter().find(|a| a.id.contains(pref)) {
            return Some(a.id.clone());
        }
    }
    assets
        .iter()
        .find(|a| a.kind == fallback_kind)
        .map(|a| a.id.clone())
}

fn truncate_caption(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = chars[..max_chars].iter().collect();
        out.push_str("...");
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn director_pipeline_produces_valid_multi_act_film() {
        let dir = std::env::temp_dir().join("vectorfilm_director_test");
        let _ = std::fs::create_dir_all(&dir);
        let report = direct_film("白雪公主在暮色森林遇见发光苹果", &dir, "assets", 14.0)
            .expect("director pipeline");
        assert!(report.project.validate().is_ok());
        assert_eq!(report.project.shots.len(), 4);
        assert!(!report.asset_manifest.is_empty());
        assert!(report.stages_completed.len() >= 4);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
