use crate::svg_gen::{generate_svg_from_prompt, save_generated_svg};
use crate::{auto_repair_project, discover_svg_assets, AiError};
use serde::{Deserialize, Serialize};
use std::path::Path;
use vectorfilm_core::{
    Anchor, Animated, Asset, Behavior, BehaviorKind, BlendMode, Camera, Canvas, Easing, Keyframe,
    Keyframes, Layer, ParticleEmitter, Project, Shot, TextStyle, Transform, Transition,
    TransitionKind, Visibility,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DirectorReport {
    pub stages_completed: Vec<String>,
    pub generated_assets: Vec<String>,
    pub critic_adjustments: Vec<String>,
    pub project: Project,
}

#[derive(Debug, Clone)]
struct StoryBeat {
    id: String,
    duration: f32,
    background: [u8; 4],
    caption: String,
    camera_zoom: [f32; 2],
    use_particles: bool,
    walk_character: bool,
}

/// 4-Stage AI Director Pipeline:
/// 1. Storyboarder -> 2. Art Director -> 3. Animator (Anchors + Behaviors) -> 4. Critic & Repair.
pub fn direct_film(
    prompt: &str,
    assets_dir: &Path,
    asset_prefix: &str,
    total_duration: f32,
) -> Result<DirectorReport, AiError> {
    let duration = total_duration.max(6.0);
    let mut stages = Vec::new();
    let mut generated_assets = Vec::new();

    // Stage 1: Storyboarder
    let beats = plan_storyboard(prompt, duration);
    stages.push(format!("Storyboarder: planned {} shots ({duration}s)", beats.len()));

    // Stage 2: Art Director (discover + generate missing assets)
    let mut assets = discover_svg_assets(assets_dir, asset_prefix);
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
    stages.push(format!(
        "ArtDirector: {} assets ready ({} generated)",
        assets.len(),
        generated_assets.len()
    ));

    // Stage 3: Animator (ground anchor, procedural Walk/IdleBreathe/Float, camera presets)
    let mut shots = Vec::with_capacity(beats.len());
    let mut cursor = 0.0_f32;
    let char_id = pick_asset(&assets, &["snow_white", "fox", "cat", "robot"], "character");
    let bg_id = pick_asset_opt(&assets, &["forest", "city"], "background");
    let prop_id = pick_asset_opt(&assets, &["star", "moon", "apple"], "prop");

    for (idx, beat) in beats.iter().enumerate() {
        let mut layers = Vec::new();
        if let Some(bg) = &bg_id {
            layers.push(Layer {
                id: format!("{}-bg", beat.id),
                parent: None,
                bone: None,
                rigid_body: None,
                spring: None,
                look_at: None,
                skinned_ribbon: None,
                water: None,
                sph_fluid: None,
                god_rays: None,
                trail: None,
                light: None,
                weather: None,
                asset: bg.clone(),
                text: None,
                particles: None,
                clip_rect: None,
                anchor: Anchor::TopLeft,
                behaviors: Vec::new(),
                transform: Transform {
                    position: Animated::Static([0.0, 0.0]),
                    scale: Animated::Static([1.0, 1.0]),
                    rotation: Animated::Static(0.0),
                    opacity: Animated::Static(if beat.background[0] < 60 { 0.45 } else { 0.9 }),
                },
                visibility: Visibility {
                    from: 0.0,
                    to: beat.duration,
                },
                blend_mode: BlendMode::Normal,
                lip_sync: None,
            });
        }

        if beat.use_particles {
            if let Some(star) = &prop_id {
                layers.push(Layer {
                    id: format!("{}-particles", beat.id),
                    parent: None,
                    bone: None,
                    rigid_body: None,
                    spring: None,
                    look_at: None,
                    skinned_ribbon: None,
                    water: None,
                    sph_fluid: None,
                    god_rays: None,
                    trail: None,
                    light: None,
                    weather: None,
                    asset: star.clone(),
                    text: None,
                    particles: Some(ParticleEmitter {
                        seed: 100 + idx as u64,
                        rate: 16.0,
                        lifetime: 2.4,
                        spread: [1100.0, 100.0],
                        velocity: [0.0, 48.0],
                        velocity_jitter: [24.0, 16.0],
                        gravity: [0.0, 12.0],
                        scale_range: [0.18, 0.04],
                        rotation_speed: 65.0,
                        turbulence_strength: 35.0,
                        turbulence_scale: 0.008,
                    }),
                    clip_rect: None,
                    anchor: Anchor::Center,
                    behaviors: Vec::new(),
                    transform: Transform {
                        position: Animated::Static([640.0, 40.0]),
                        scale: Animated::Static([1.0, 1.0]),
                        rotation: Animated::Static(0.0),
                        opacity: Animated::Static(0.9),
                    },
                    visibility: Visibility {
                        from: 0.0,
                        to: beat.duration,
                    },
                    blend_mode: BlendMode::Normal,
                    lip_sync: None,
                });
            }
        }

        let ground_y = 585.0_f32;
        let char_pos = if beat.walk_character {
            Animated::Keyframes(Keyframes {
                keyframes: vec![
                    Keyframe::new(0.0, [260.0, ground_y]),
                    Keyframe::with_easing(beat.duration, [640.0, ground_y], Easing::EaseInOut),
                ],
            })
        } else {
            Animated::Static([640.0, ground_y])
        };
        let char_behaviors = if beat.walk_character {
            vec![Behavior {
                kind: BehaviorKind::Walk,
                speed: 1.6,
                amplitude: 0.9,
            }]
        } else {
            vec![Behavior {
                kind: BehaviorKind::IdleBreathe,
                speed: 0.8,
                amplitude: 1.0,
            }]
        };

        layers.push(Layer {
            id: format!("{}-hero", beat.id),
            parent: None,
            bone: None,
            rigid_body: None,
            spring: None,
            look_at: None,
            skinned_ribbon: None,
            water: None,
            sph_fluid: None,
            god_rays: None,
            trail: None,
            light: None,
            weather: None,
            asset: char_id.clone(),
            text: None,
            particles: None,
            clip_rect: None,
            anchor: Anchor::BottomCenter,
            behaviors: char_behaviors,
            transform: Transform {
                position: char_pos,
                scale: Animated::Static([1.0, 1.0]),
                rotation: Animated::Static(0.0),
                opacity: Animated::Static(1.0),
            },
            visibility: Visibility {
                from: 0.0,
                to: beat.duration,
            },
            blend_mode: BlendMode::Normal,
            lip_sync: None,
        });

        let text_color = if beat.background[0] < 80 {
            [248, 250, 252, 235]
        } else {
            [15, 23, 42, 235]
        };
        layers.push(Layer {
            id: format!("{}-caption", beat.id),
            parent: None,
            bone: None,
            rigid_body: None,
            spring: None,
            look_at: None,
            skinned_ribbon: None,
            water: None,
            sph_fluid: None,
            god_rays: None,
            trail: None,
            light: None,
            weather: None,
            asset: String::new(),
            text: Some(TextStyle {
                content: beat.caption.clone(),
                font_size: 30.0,
                color: text_color,
                font_family: None,
            }),
            particles: None,
            clip_rect: None,
            anchor: Anchor::TopLeft,
            behaviors: Vec::new(),
            transform: Transform {
                position: Animated::Static([60.0, 640.0]),
                scale: Animated::Static([1.0, 1.0]),
                rotation: Animated::Static(0.0),
                opacity: Animated::Keyframes(Keyframes {
                    keyframes: vec![
                        Keyframe::new(0.0, 0.0),
                        Keyframe::with_easing(0.4, 1.0, Easing::EaseOut),
                        Keyframe::new((beat.duration - 0.4).max(0.5), 1.0),
                        Keyframe::with_easing(beat.duration, 0.0, Easing::EaseIn),
                    ],
                }),
            },
            visibility: Visibility {
                from: 0.0,
                to: beat.duration,
            },
            blend_mode: BlendMode::Normal,
            lip_sync: None,
        });

        shots.push(Shot {
            id: beat.id.clone(),
            start: cursor,
            duration: beat.duration,
            background: Some(beat.background),
            skeletons: Vec::new(),
            physics_world: None,
            post_process: None,
            transition_in: if idx == 0 {
                Some(Transition {
                    kind: TransitionKind::Fade,
                    duration: 0.5,
                })
            } else {
                None
            },
            transition_out: if idx + 1 == beats.len() {
                Some(Transition {
                    kind: TransitionKind::Fade,
                    duration: 0.6,
                })
            } else {
                None
            },
            camera: Camera {
                position: Animated::Static([0.0, 0.0]),
                zoom: Animated::Keyframes(Keyframes {
                    keyframes: vec![
                        Keyframe::new(0.0, beat.camera_zoom[0]),
                        Keyframe::with_easing(
                            beat.duration,
                            beat.camera_zoom[1],
                            Easing::EaseInOut,
                        ),
                    ],
                }),
            },
            layers,
        });
        cursor += beat.duration;
    }
    stages.push("Animator: applied ground anchors, Walk/IdleBreathe behaviors & camera presets".to_string());

    let mut project = Project {
        schema: "vectorfilm.scene/v0".to_string(),
        project: "ai-directed-film".to_string(),
        duration: cursor,
        canvas: Canvas {
            width: 1280,
            height: 720,
            background: [248, 250, 252, 255],
        },
        assets,
        audio: Vec::new(),
        shots,
    };

    // Stage 4: Critic & Auto-Repair
    let mut adjustments = auto_repair_project(&mut project);
    for shot in &mut project.shots {
        for layer in &mut shot.layers {
            if layer.anchor == Anchor::BottomCenter {
                if let Animated::Static(pos) = &mut layer.transform.position {
                    if pos[1] > 660.0 || pos[1] < 200.0 {
                        pos[1] = 585.0;
                        adjustments.push(format!("snapped {} to ground plane", layer.id));
                    }
                }
            }
        }
    }
    if let Err(errs) = project.validate() {
        let diag: Vec<String> = errs.into_iter().map(|e| e.to_string()).collect();
        return Err(AiError::ValidationFailed {
            attempts: 1,
            diagnostics: diag,
        });
    }
    stages.push(format!("Critic: validated cleanly ({} adjustments)", adjustments.len()));

    Ok(DirectorReport {
        stages_completed: stages,
        generated_assets,
        critic_adjustments: adjustments,
        project,
    })
}

fn plan_storyboard(prompt: &str, total_duration: f32) -> Vec<StoryBeat> {
    let d1 = (total_duration * 0.35).max(2.0);
    let d2 = (total_duration * 0.35).max(2.0);
    let d3 = (total_duration - d1 - d2).max(2.0);

    vec![
        StoryBeat {
            id: "act-1-opening".to_string(),
            duration: d1,
            background: [219, 234, 254, 255],
            caption: format!("Act I: {}", truncate_caption(prompt, 42)),
            camera_zoom: [1.0, 1.12],
            use_particles: false,
            walk_character: true,
        },
        StoryBeat {
            id: "act-2-journey".to_string(),
            duration: d2,
            background: [254, 243, 199, 255],
            caption: "Act II: A new discovery awaits...".to_string(),
            camera_zoom: [1.08, 1.18],
            use_particles: false,
            walk_character: false,
        },
        StoryBeat {
            id: "act-3-finale".to_string(),
            duration: d3,
            background: [15, 23, 42, 255],
            caption: "Act III: Under the starlit sky.".to_string(),
            camera_zoom: [1.1, 1.0],
            use_particles: true,
            walk_character: false,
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

fn pick_asset(assets: &[Asset], preferred: &[&str], kind: &str) -> String {
    pick_asset_opt(assets, preferred, kind)
        .unwrap_or_else(|| assets.first().map(|a| a.id.clone()).unwrap_or_default())
}

fn pick_asset_opt(assets: &[Asset], preferred: &[&str], kind: &str) -> Option<String> {
    for p in preferred {
        if let Some(found) = assets.iter().find(|a| a.id == *p) {
            return Some(found.id.clone());
        }
    }
    assets
        .iter()
        .find(|a| a.kind == kind)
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
        let temp_assets = std::env::temp_dir().join("vectorfilm_director_test_assets");
        let _ = std::fs::remove_dir_all(&temp_assets);
        let report = direct_film("一只灰猫在月光下散步", &temp_assets, "assets", 9.0)
            .expect("director pipeline");
        assert_eq!(report.project.shots.len(), 3);
        assert_eq!(report.stages_completed.len(), 4);
        assert!(report.project.validate().is_ok());
        let _ = std::fs::remove_dir_all(&temp_assets);
    }
}
