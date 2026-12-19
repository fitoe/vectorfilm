use crate::audio_gen::attach_story_audio;
use crate::critic::critique_and_repair_project;
use crate::screenplay::{
    compile_screenplay_to_project, ActingPreset, ActorBeat, CustomSetLayer, DialogueCue,
    LocationKind, Mood, Screenplay, ShotType, StoryboardShot,
};
use crate::vfx_binder::bind_semantic_vfx;
use crate::{auto_repair_project, AiError};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use vectorfilm_core::acting::{build_acting_transform, ActionPreset};
use vectorfilm_core::vector::{
    GradientStop, LayerFilter, LoopMode, SymbolPart, VectorDeform, VectorFill, VectorShape,
    VectorStroke, VectorSymbol,
};
use vectorfilm_core::{Animated, Project};

/// Genre detected from a single-sentence user prompt.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DetectedGenre {
    Cyberpunk,
    InkWashMyth,
    SciFiSpace,
    FairyTale,
}

impl DetectedGenre {
    pub fn detect(prompt: &str) -> Self {
        let p = prompt.to_lowercase();
        if p.contains("赛博") || p.contains("霓虹") || p.contains("机甲") || p.contains("武士") || p.contains("cyber") || p.contains("neon") || p.contains("samurai") {
            Self::Cyberpunk
        } else if p.contains("水墨") || p.contains("国风") || p.contains("嫦娥") || p.contains("悟空") || p.contains("仙") || p.contains("江湖") || p.contains("wuxia") || p.contains("ink") {
            Self::InkWashMyth
        } else if p.contains("太空") || p.contains("宇航") || p.contains("火星") || p.contains("星际") || p.contains("宇宙") || p.contains("科幻") || p.contains("space") || p.contains("mars") || p.contains("sci-fi") {
            Self::SciFiSpace
        } else {
            Self::FairyTale
        }
    }
}

/// Configuration for the end-to-end one-sentence `create_film_from_prompt` pipeline.
#[derive(Debug, Clone)]
pub struct CreateFilmOptions {
    pub prompt: String,
    pub with_audio: bool,
    pub audio_dir: Option<PathBuf>,
    pub audio_prefix: String,
    /// Optional pre-traced or SVG-imported custom symbols to cast into the film.
    pub custom_symbols: Vec<VectorSymbol>,
    /// Optional multi-pose sequence for the lead actor (`pose_0` -> shot 1, `pose_1` -> shot 2, ...).
    pub lead_poses: Vec<VectorSymbol>,
    /// Optional full-bleed traced pure-vector illustrated background symbol (`--trace-bg`).
    pub custom_bg_symbol: Option<VectorSymbol>,
    /// When true, uses the dynamic rapid-edited articulated MovieClip cinema planner!
    pub cinema_montage: bool,
    /// Optional target duration in seconds (if omitted, automatically inferred from story complexity).
    pub duration_hint: Option<f32>,
}

impl CreateFilmOptions {
    pub fn new(prompt: impl Into<String>) -> Self {
        Self {
            prompt: prompt.into(),
            with_audio: false,
            audio_dir: None,
            audio_prefix: "assets/story_audio".to_string(),
            custom_symbols: Vec::new(),
            lead_poses: Vec::new(),
            custom_bg_symbol: None,
            cinema_montage: true,
            duration_hint: None,
        }
    }
}

/// Structured output from the 4-stage one-sentence film creation pipeline.
#[derive(Debug, Clone)]
pub struct CreateFilmResult {
    pub genre: DetectedGenre,
    pub screenplay: Screenplay,
    pub project: Project,
    pub vfx_bound: Vec<String>,
    pub generated_audio: Vec<String>,
    pub critic_score: u32,
    pub repair_notes: Vec<String>,
}

/// Full 4-stage autonomous pipeline:
/// 1. Prompt -> Genre-aware multi-act `Screenplay` with custom 2.5D sets & vector rigs
/// 2. Pure-vector 2.5D compilation + Disney-12-Principles procedural acting enhancement
/// 3. Semantic VFX auto-binding (Rain/Snow/Fog/Water/GodRays/CameraShake/PostProcess)
/// 4. Optional multi-voice TTS + BGM + Foley SFX + Audio-Driven Lip-Sync + Critic auto-repair
pub fn create_film_from_prompt(opts: &CreateFilmOptions) -> Result<CreateFilmResult, AiError> {
    let genre = DetectedGenre::detect(&opts.prompt);
    let use_14cut = opts.cinema_montage
        && genre == DetectedGenre::Cyberpunk
        && opts.custom_symbols.is_empty()
        && opts.lead_poses.is_empty();
    let mut screenplay = if use_14cut {
        crate::cinema_montage::plan_dynamic_cinema_screenplay(
            &opts.prompt,
            opts.duration_hint,
            build_cyber_rooftop_set(),
            build_keepsake_lantern_symbol(),
        )
    } else {
        expand_prompt_to_screenplay(&opts.prompt, genre, &opts.custom_symbols)
    };

    // Register any user-supplied traced/imported symbols, multi-pose sheets, and traced background
    for sym in &opts.custom_symbols {
        if !screenplay.custom_symbols.iter().any(|s| s.id == sym.id) {
            screenplay.custom_symbols.push(sym.clone());
        }
    }
    for pose in &opts.lead_poses {
        if !screenplay.custom_symbols.iter().any(|s| s.id == pose.id) {
            screenplay.custom_symbols.push(pose.clone());
        }
    }
    if let Some(bg_sym) = &opts.custom_bg_symbol {
        if !screenplay.custom_symbols.iter().any(|s| s.id == bg_sym.id) {
            screenplay.custom_symbols.push(bg_sym.clone());
        }
    }

    // If a 4-pose sheet was supplied, assign distinct poses to the lead actor across shots!
    if !opts.lead_poses.is_empty() {
        for (s_idx, sb) in screenplay.shots.iter_mut().enumerate() {
            if let Some(lead) = sb.actors.first_mut() {
                let pose_sym = &opts.lead_poses[s_idx % opts.lead_poses.len()];
                lead.role = pose_sym.id.clone();
            }
        }
    }

    let mut project = compile_screenplay_to_project(&screenplay);
    project.project = format!("create-{:?}", genre).to_lowercase();

    // If a full-bleed traced illustrated background was supplied, replace hand-coded background layers!
    if let Some(bg_sym) = &opts.custom_bg_symbol {
        for shot in &mut project.shots {
            // Remove hand-coded static vector set layers behind z=0, keeping actors, subtitles & VFX
            shot.layers.retain(|l| {
                l.symbol_instance.is_some()
                    || l.screen_space
                    || l.text.is_some()
                    || l.weather.is_some()
                    || l.god_rays.is_some()
                    || l.water.is_some()
            });
            let bg_layer = vectorfilm_core::Layer {
                id: format!("{}_traced_bg", shot.id),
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
                symbol_instance: Some(vectorfilm_core::vector::SymbolInstance {
                    symbol: bg_sym.id.clone(),
                    color_overrides: HashMap::new(),
                    time_offset: 0.0,
                    speed: 1.0,
                    play_mode: vectorfilm_core::vector::SymbolPlayMode::Loop,
                    frame_time: None,
                    slots: std::collections::HashMap::new(),
                }),
                follow_path: None,
                clip_mask_d: None,
                is_mask: false,
                masked_by: None,
                filters: vec![LayerFilter::Blur { radius: 2.2 }],
                screen_space: false,
                asset: String::new(),
                transform: vectorfilm_core::Transform {
                    position: Animated::Static([640.0, 360.0]),
                    scale: Animated::Static([1.0, 1.0]),
                    rotation: Animated::Static(0.0),
                    opacity: Animated::Static(1.0),
                    z: Animated::Static(-120.0),
                    rotation_x: Animated::Static(0.0),
                    rotation_y: Animated::Static(0.0),
                },
                visibility: vectorfilm_core::Visibility {
                    from: 0.0,
                    to: shot.duration,
                },
                text: None,
                particles: None,
                clip_rect: None,
                anchor: Default::default(),
                behaviors: Vec::new(),
                blend_mode: vectorfilm_core::BlendMode::Normal,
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
            };
            shot.layers.insert(0, bg_layer);
        }
    }

    // Stage 2b & 3: Upgrade character motion with Disney-12-Principles acting + bind semantic VFX
    let mut vfx_bound = Vec::new();
    for (s_idx, shot) in project.shots.iter_mut().enumerate() {
        if let Some(sb) = screenplay.shots.get(s_idx) {
            // Keep global atmosphere from genre, and drive combat VFX strictly from shot title + mood (never narrator intro text!)
            let atmos_hint = match genre {
                DetectedGenre::Cyberpunk => "cyber rain night",
                DetectedGenre::InkWashMyth => "ink mist moon",
                DetectedGenre::SciFiSpace => "space nebula",
                DetectedGenre::FairyTale => "magic forest",
            };
            let shot_context = format!("{} {} {:?}", atmos_hint, sb.title, sb.mood);
            let rep = bind_semantic_vfx(shot, &shot_context, &format!("{:?}", sb.mood));
            for tag in rep.tags {
                if !vfx_bound.contains(&tag) {
                    vfx_bound.push(tag);
                }
            }

            // Cinema Framing Choreography: distinct camera roll (Dutch angle), zoom, and focus per shot!
            match sb.shot_type {
                ShotType::ExtremeCloseUp | ShotType::CloseUp => {
                    // Tight ECU locked on lead character with dramatic Dutch roll!
                    let focus = sb.actors.first().map(|a| a.start_pos).unwrap_or([500.0, 440.0]);
                    let cam_dx = (focus[0] - 640.0) * 0.72;
                    let cam_dy = (focus[1] - 150.0 - 360.0) * 0.65;
                    shot.camera.position = Animated::Static([cam_dx, cam_dy]);
                    shot.camera.zoom = Animated::Keyframes(vectorfilm_core::Keyframes {
                        keyframes: vec![
                            vectorfilm_core::Keyframe::new(0.0, 1.75),
                            vectorfilm_core::Keyframe::with_easing(shot.duration, 2.08, vectorfilm_core::Easing::EaseInOut),
                        ],
                    });
                    shot.camera.roll = Animated::Keyframes(vectorfilm_core::Keyframes {
                        keyframes: vec![
                            vectorfilm_core::Keyframe::new(0.0, 4.5),
                            vectorfilm_core::Keyframe::with_easing(shot.duration, 7.5, vectorfilm_core::Easing::EaseInOut),
                        ],
                    });
                }
                ShotType::DollyThrough25D => {
                    // Dynamic counter-Dutch tilt for high-energy clash / lunge + 2-frame anime Impact Flash!
                    shot.camera.roll = Animated::Keyframes(vectorfilm_core::Keyframes {
                        keyframes: vec![
                            vectorfilm_core::Keyframe::new(0.0, -3.5),
                            vectorfilm_core::Keyframe::with_easing(shot.duration * 0.45, -7.0, vectorfilm_core::Easing::EaseOut),
                            vectorfilm_core::Keyframe::with_easing(shot.duration, -1.5, vectorfilm_core::Easing::EaseInOut),
                        ],
                    });
                }
                ShotType::WideEstablishing => {
                    shot.camera.zoom = Animated::Keyframes(vectorfilm_core::Keyframes {
                        keyframes: vec![
                            vectorfilm_core::Keyframe::new(0.0, 0.94),
                            vectorfilm_core::Keyframe::with_easing(shot.duration, 1.02, vectorfilm_core::Easing::EaseInOut),
                        ],
                    });
                }
                _ => {}
            }

            // Apply procedural Disney-12-Principles acting strictly per-actor & per-beat (never leaking global prompt!)
            for ab in &sb.actors {
                if let Some(layer) = shot.layers.iter_mut().find(|l| l.id == ab.id) {
                    let preset = if ab.id.contains("keepsake") || ab.role == "memory_lantern" {
                        ActionPreset::CastSpell
                    } else if ab.id.contains("recoil") || ab.id.contains("setback") {
                        ActionPreset::ShockRecoil
                    } else if ab.id.contains("slash") || ab.id.contains("climax") {
                        ActionPreset::SwordSlash
                    } else if ab.id.contains("walk") || ab.id.contains("march") {
                        ActionPreset::WalkCycle
                    } else if ab.id.contains("jump") {
                        ActionPreset::JumpLand
                    } else if sb.dialogue.is_empty() || ab.id.contains("silent") {
                        ActionPreset::IdleBreathe
                    } else {
                        ActionPreset::from_hint(&sb.title)
                    };
                    let z = ab.z;
                    layer.transform = build_acting_transform(
                        preset,
                        ab.start_pos,
                        ab.end_pos,
                        [ab.scale, ab.scale],
                        z,
                        shot.duration,
                    );
                }
            }
        }
    }

    // Stage 3b: Multi-voice TTS + BGM + Foley SFX + Audio-Driven Lip-Sync
    let mut generated_audio = Vec::new();
    if opts.with_audio {
        let audio_dir = opts
            .audio_dir
            .clone()
            .unwrap_or_else(|| PathBuf::from("assets/story_audio"));
        generated_audio = attach_story_audio(&screenplay, &mut project, &audio_dir, &opts.audio_prefix)?;
    }

    // Stage 4: Deterministic Critic & Auto-Repair Loop
    let repair_notes = auto_repair_project(&mut project);
    let audit = critique_and_repair_project(&mut project, true);
    let critic_score = (100i32 - (audit.issues.len() as i32 * 5)).clamp(60, 100) as u32;

    Ok(CreateFilmResult {
        genre,
        screenplay,
        project,
        vfx_bound,
        generated_audio,
        critic_score,
        repair_notes,
    })
}

/// Narrative motifs extracted from a user's single-sentence prompt for emotional storytelling.
#[derive(Debug, Clone)]
struct StorySeeds {
    keepsake: String,
    vow: String,
}

impl StorySeeds {
    fn extract(prompt: &str) -> Self {
        let keepsake = if prompt.contains("灯笼") || prompt.contains("灯") {
            "微光灯笼"
        } else if prompt.contains("芯片") || prompt.contains("记忆") {
            "记忆晶核"
        } else if prompt.contains("信") || prompt.contains("怀表") {
            "旧怀表"
        } else if prompt.contains("玉") || prompt.contains("花") {
            "灵光玉佩"
        } else {
            "微光信物"
        };
        let vow = if prompt.contains("妹妹") || prompt.contains("家人") || prompt.contains("守护") {
            "「答应过她的约定，我绝不会在这里倒下。」"
        } else if prompt.contains("重逢") || prompt.contains("寻找") {
            "「哪怕穿越整片暴雨，我也要把这束光带回去。」"
        } else {
            "「这盏灯熄灭之前，我一步也不会退。」"
        };
        Self {
            keepsake: keepsake.to_string(),
            vow: vow.to_string(),
        }
    }
}

/// Expands a single-sentence prompt into a structured 6-Beat Dramatic Arc `Screenplay`
/// (Hook -> Threat -> Setback -> Silent Turning Point -> Climax -> Emotional Payoff)
/// with variable cinematic pacing, pure-vector emotional props, and zero forced narration.
pub fn expand_prompt_to_screenplay(
    prompt: &str,
    genre: DetectedGenre,
    custom_symbols: &[VectorSymbol],
) -> Screenplay {
    let seeds = StorySeeds::extract(prompt);
    let lead_custom = custom_symbols
        .iter()
        .find(|s| s.id != "custom_rival")
        .map(|s| s.id.clone());
    let rival_custom = custom_symbols
        .iter()
        .find(|s| s.id == "custom_rival")
        .or_else(|| custom_symbols.get(1))
        .map(|s| s.id.clone());

    match genre {
        DetectedGenre::Cyberpunk => {
            let mut custom_sets = HashMap::new();
            custom_sets.insert("cyber_rooftop".to_string(), build_cyber_rooftop_set());
            let hero_id = lead_custom.unwrap_or_else(|| "cyber_samurai".to_string());
            let rival_id = rival_custom.unwrap_or_else(|| "shadow_ronin".to_string());
            let mut syms = vec![
                build_cyber_samurai_symbol(),
                build_shadow_ronin_symbol(),
                build_keepsake_lantern_symbol(),
            ];
            syms.extend(custom_symbols.iter().cloned());

            Screenplay {
                title: format!("雨夜守灯：{}", truncate_title(prompt)),
                logline: prompt.to_string(),
                custom_symbols: syms,
                custom_sets,
                shots: vec![
                    // Beat 1 (4.8s): Hook & Emotional Anchor — Hero guards the glowing keepsake in the rain
                    StoryboardShot {
                        id: "beat1_hook".to_string(),
                        act: 1,
                        title: format!("第一幕 · 雨夜中的{}", seeds.keepsake),
                        location: LocationKind::DarkForest,
                        custom_location: Some("cyber_rooftop".to_string()),
                        mood: Mood::RoyalTwilight,
                        shot_type: ShotType::WideEstablishing,
                        duration: 4.8,
                        actors: vec![
                            ActorBeat {
                                id: "hero_hook".to_string(),
                                role: hero_id.clone(),
                                start_pos: [340.0, 575.0],
                                end_pos: [410.0, 575.0],
                                z: 20.0,
                                scale: 1.0,
                                acting: Some(ActingPreset::StandRegal),
                                color_overrides: HashMap::new(),
                                time_offset: 0.0,
                            },
                            ActorBeat {
                                id: "keepsake_hook".to_string(),
                                role: "memory_lantern".to_string(),
                                start_pos: [525.0, 455.0],
                                end_pos: [575.0, 445.0],
                                z: 32.0,
                                scale: 0.92,
                                acting: None,
                                color_overrides: HashMap::new(),
                                time_offset: 0.0,
                            },
                        ],
                        dialogue: vec![DialogueCue {
                            speaker: "samurai".to_string(),
                            text: format!("「只要这盏{}还亮着，她就一定能找到回家的路……」", seeds.keepsake),
                            from: 0.6,
                            to: 4.2,
                        }],
                    },
                    // Beat 2 (3.4s): Inciting Threat — Rival emerges to seize the keepsake
                    StoryboardShot {
                        id: "beat2_threat".to_string(),
                        act: 1,
                        title: "阴影逼近 · 夺灯之约".to_string(),
                        location: LocationKind::DarkForest,
                        custom_location: Some("cyber_rooftop".to_string()),
                        mood: Mood::JealousCrimson,
                        shot_type: ShotType::MediumTwoShot,
                        duration: 3.4,
                        actors: vec![
                            ActorBeat {
                                id: "hero_alert".to_string(),
                                role: hero_id.clone(),
                                start_pos: [390.0, 575.0],
                                end_pos: [430.0, 575.0],
                                z: 24.0,
                                scale: 1.02,
                                acting: Some(ActingPreset::StandRegal),
                                color_overrides: HashMap::new(),
                                time_offset: 0.0,
                            },
                            ActorBeat {
                                id: "keepsake_threat".to_string(),
                                role: "memory_lantern".to_string(),
                                start_pos: [555.0, 448.0],
                                end_pos: [570.0, 442.0],
                                z: 30.0,
                                scale: 0.88,
                                acting: None,
                                color_overrides: HashMap::new(),
                                time_offset: 0.0,
                            },
                            ActorBeat {
                                id: "rival_enter".to_string(),
                                role: rival_id.clone(),
                                start_pos: [1040.0, 575.0],
                                end_pos: [855.0, 575.0],
                                z: 22.0,
                                scale: 1.06,
                                acting: Some(ActingPreset::StandRegal),
                                color_overrides: HashMap::new(),
                                time_offset: 0.2,
                            },
                        ],
                        dialogue: vec![DialogueCue {
                            speaker: "villain".to_string(),
                            text: format!("「交出{}。这座雨城，容不下旧时代的微光。」", seeds.keepsake),
                            from: 0.4,
                            to: 3.1,
                        }],
                    },
                    // Beat 3 (2.6s): Setback — Hero is knocked back in the first clash!
                    StoryboardShot {
                        id: "beat3_setback".to_string(),
                        act: 2,
                        title: "受挫击退 · 微光坠地".to_string(),
                        location: LocationKind::DarkForest,
                        custom_location: Some("cyber_rooftop".to_string()),
                        mood: Mood::StormPanic,
                        shot_type: ShotType::DollyThrough25D,
                        duration: 2.6,
                        actors: vec![
                            ActorBeat {
                                id: "hero_setback_recoil".to_string(),
                                role: hero_id.clone(),
                                start_pos: [490.0, 570.0],
                                end_pos: [275.0, 582.0],
                                z: 26.0,
                                scale: 1.04,
                                acting: Some(ActingPreset::StandRegal),
                                color_overrides: HashMap::new(),
                                time_offset: 0.0,
                            },
                            ActorBeat {
                                id: "keepsake_fallen".to_string(),
                                role: "memory_lantern".to_string(),
                                start_pos: [560.0, 470.0],
                                end_pos: [470.0, 558.0],
                                z: 36.0,
                                scale: 0.78,
                                acting: None,
                                color_overrides: HashMap::new(),
                                time_offset: 0.0,
                            },
                            ActorBeat {
                                id: "rival_press".to_string(),
                                role: rival_id.clone(),
                                start_pos: [840.0, 570.0],
                                end_pos: [670.0, 568.0],
                                z: 30.0,
                                scale: 1.1,
                                acting: Some(ActingPreset::StandRegal),
                                color_overrides: HashMap::new(),
                                time_offset: 0.1,
                            },
                        ],
                        dialogue: vec![DialogueCue {
                            speaker: "samurai".to_string(),
                            text: "「唔……好沉的刀锋！」".to_string(),
                            from: 0.3,
                            to: 2.2,
                        }],
                    },
                    // Beat 4 (3.2s): SILENT Turning Point — Pure Visual Storytelling (NO dialogue/subtitles!)
                    StoryboardShot {
                        id: "beat4_silent_resolve".to_string(),
                        act: 2,
                        title: "静默抉择 · 凝望微光".to_string(),
                        location: LocationKind::DarkForest,
                        custom_location: Some("cyber_rooftop".to_string()),
                        mood: Mood::MoonlitGrief,
                        shot_type: ShotType::ExtremeCloseUp,
                        duration: 3.2,
                        actors: vec![
                            ActorBeat {
                                id: "hero_silent".to_string(),
                                role: hero_id.clone(),
                                start_pos: [420.0, 575.0],
                                end_pos: [445.0, 570.0],
                                z: 38.0,
                                scale: 1.1,
                                acting: Some(ActingPreset::StandRegal),
                                color_overrides: HashMap::new(),
                                time_offset: 0.0,
                            },
                            ActorBeat {
                                id: "keepsake_silent".to_string(),
                                role: "memory_lantern".to_string(),
                                start_pos: [545.0, 455.0],
                                end_pos: [545.0, 435.0],
                                z: 44.0,
                                scale: 0.96,
                                acting: None,
                                color_overrides: HashMap::new(),
                                time_offset: 0.0,
                            },
                        ],
                        // Pure visual beat: silence + rain + glowing lantern carries the emotion!
                        dialogue: Vec::new(),
                    },
                    // Beat 5 (2.4s): Fast-Cut Climax & Turnaround — Explosive comeback slash!
                    StoryboardShot {
                        id: "beat5_climax_slash".to_string(),
                        act: 3,
                        title: "绝境逆转 · 雷鸣挥剑决斗".to_string(),
                        location: LocationKind::DarkForest,
                        custom_location: Some("cyber_rooftop".to_string()),
                        mood: Mood::StormPanic,
                        shot_type: ShotType::DollyThrough25D,
                        duration: 2.4,
                        actors: vec![
                            ActorBeat {
                                id: "hero_climax_slash".to_string(),
                                role: hero_id.clone(),
                                start_pos: [300.0, 565.0],
                                end_pos: [710.0, 545.0],
                                z: 52.0,
                                scale: 1.14,
                                acting: Some(ActingPreset::FleeRight),
                                color_overrides: HashMap::new(),
                                time_offset: 0.0,
                            },
                            ActorBeat {
                                id: "rival_recoil".to_string(),
                                role: rival_id,
                                start_pos: [810.0, 565.0],
                                end_pos: [1010.0, 578.0],
                                z: 12.0,
                                scale: 1.05,
                                acting: Some(ActingPreset::StandRegal),
                                color_overrides: HashMap::new(),
                                time_offset: 0.1,
                            },
                        ],
                        dialogue: vec![DialogueCue {
                            speaker: "samurai".to_string(),
                            text: seeds.vow.clone(),
                            from: 0.2,
                            to: 2.1,
                        }],
                    },
                    // Beat 6 (5.0s): Emotional Payoff — Storm clears, dawn light & brightly glowing keepsake
                    StoryboardShot {
                        id: "beat6_payoff_dawn".to_string(),
                        act: 3,
                        title: format!("尾声 · 破晓与不灭的{}", seeds.keepsake),
                        location: LocationKind::DawnGlade,
                        custom_location: Some("cyber_rooftop".to_string()),
                        mood: Mood::DawnAwakening,
                        shot_type: ShotType::PullBackFinale,
                        duration: 5.0,
                        actors: vec![
                            ActorBeat {
                                id: "hero_payoff".to_string(),
                                role: hero_id,
                                start_pos: [600.0, 575.0],
                                end_pos: [615.0, 572.0],
                                z: 32.0,
                                scale: 1.08,
                                acting: Some(ActingPreset::AwakenSmile),
                                color_overrides: HashMap::new(),
                                time_offset: 0.0,
                            },
                            ActorBeat {
                                id: "keepsake_payoff".to_string(),
                                role: "memory_lantern".to_string(),
                                start_pos: [730.0, 445.0],
                                end_pos: [735.0, 415.0],
                                z: 42.0,
                                scale: 1.12,
                                acting: None,
                                color_overrides: HashMap::new(),
                                time_offset: 0.0,
                            },
                        ],
                        dialogue: vec![DialogueCue {
                            speaker: "samurai".to_string(),
                            text: "「雨停了……灯还亮着。我们回家吧。」".to_string(),
                            from: 0.9,
                            to: 4.4,
                        }],
                    },
                ],
            }
        }
        DetectedGenre::InkWashMyth => {
            let mut custom_sets = HashMap::new();
            custom_sets.insert("ink_mountains".to_string(), build_ink_mountains_set());
            let hero_id = lead_custom.unwrap_or_else(|| "celestial_sage".to_string());
            let mut syms = vec![build_celestial_sage_symbol()];
            syms.extend(custom_symbols.iter().cloned());

            Screenplay {
                title: format!("水墨仙韵：{}", truncate_title(prompt)),
                logline: prompt.to_string(),
                custom_symbols: syms,
                custom_sets,
                shots: vec![
                    StoryboardShot {
                        id: "ink_act1_moon".to_string(),
                        act: 1,
                        title: "云雾水墨孤峰明月".to_string(),
                        location: LocationKind::DawnGlade,
                        custom_location: Some("ink_mountains".to_string()),
                        mood: Mood::MoonlitGrief,
                        shot_type: ShotType::WideEstablishing,
                        duration: 4.5,
                        actors: vec![ActorBeat {
                            id: "sage_intro".to_string(),
                            role: hero_id.clone(),
                            start_pos: [420.0, 555.0],
                            end_pos: [540.0, 535.0],
                            z: 20.0,
                            scale: 1.08,
                            acting: Some(ActingPreset::StandRegal),
                            color_overrides: HashMap::new(),
                            time_offset: 0.0,
                        }],
                        dialogue: vec![DialogueCue {
                            speaker: "narrator".to_string(),
                            text: format!("水墨云海间，{}", truncate_title(prompt)),
                            from: 0.4,
                            to: 4.0,
                        }],
                    },
                    StoryboardShot {
                        id: "ink_act2_ascend".to_string(),
                        act: 2,
                        title: "凌波施法御风飞升".to_string(),
                        location: LocationKind::DawnGlade,
                        custom_location: Some("ink_mountains".to_string()),
                        mood: Mood::DawnAwakening,
                        shot_type: ShotType::DollyThrough25D,
                        duration: 5.0,
                        actors: vec![ActorBeat {
                            id: "sage_cast".to_string(),
                            role: hero_id.clone(),
                            start_pos: [520.0, 535.0],
                            end_pos: [690.0, 420.0],
                            z: 45.0,
                            scale: 1.15,
                            acting: Some(ActingPreset::AwakenSmile),
                            color_overrides: HashMap::new(),
                            time_offset: 0.0,
                        }],
                        dialogue: vec![DialogueCue {
                            speaker: "嫦娥".to_string(),
                            text: "「清风托袖，明月引路，此去星河万里！」".to_string(),
                            from: 0.5,
                            to: 4.4,
                        }],
                    },
                    StoryboardShot {
                        id: "ink_act3_finale".to_string(),
                        act: 3,
                        title: "花瓣飘雪星河映月".to_string(),
                        location: LocationKind::DawnGlade,
                        custom_location: Some("ink_mountains".to_string()),
                        mood: Mood::JoyfulFinale,
                        shot_type: ShotType::PullBackFinale,
                        duration: 4.5,
                        actors: vec![ActorBeat {
                            id: "sage_finale".to_string(),
                            role: hero_id,
                            start_pos: [640.0, 460.0],
                            end_pos: [660.0, 420.0],
                            z: 30.0,
                            scale: 1.1,
                            acting: Some(ActingPreset::CelebrateWave),
                            color_overrides: HashMap::new(),
                            time_offset: 0.0,
                        }],
                        dialogue: vec![DialogueCue {
                            speaker: "narrator".to_string(),
                            text: "一缕仙光融于明月，千年传说就此定格。".to_string(),
                            from: 0.4,
                            to: 4.0,
                        }],
                    },
                ],
            }
        }
        DetectedGenre::SciFiSpace => {
            let mut custom_sets = HashMap::new();
            custom_sets.insert("space_ridge".to_string(), build_space_ridge_set());
            let hero_id = lead_custom.unwrap_or_else(|| "astro_explorer".to_string());
            let mut syms = vec![build_astro_explorer_symbol()];
            syms.extend(custom_symbols.iter().cloned());

            Screenplay {
                title: format!("星际探索：{}", truncate_title(prompt)),
                logline: prompt.to_string(),
                custom_symbols: syms,
                custom_sets,
                shots: vec![
                    StoryboardShot {
                        id: "space_act1_landing".to_string(),
                        act: 1,
                        title: "深空星云着陆巡航".to_string(),
                        location: LocationKind::DawnGlade,
                        custom_location: Some("space_ridge".to_string()),
                        mood: Mood::RoyalTwilight,
                        shot_type: ShotType::WideEstablishing,
                        duration: 4.5,
                        actors: vec![ActorBeat {
                            id: "astro_walk".to_string(),
                            role: hero_id.clone(),
                            start_pos: [300.0, 565.0],
                            end_pos: [520.0, 560.0],
                            z: 20.0,
                            scale: 1.08,
                            acting: Some(ActingPreset::WalkParade),
                            color_overrides: HashMap::new(),
                            time_offset: 0.0,
                        }],
                        dialogue: vec![DialogueCue {
                            speaker: "narrator".to_string(),
                            text: format!("星河远征启程：{}", truncate_title(prompt)),
                            from: 0.4,
                            to: 4.0,
                        }],
                    },
                    StoryboardShot {
                        id: "space_act2_discovery".to_string(),
                        act: 2,
                        title: "跃迁星门奇点光束".to_string(),
                        location: LocationKind::DawnGlade,
                        custom_location: Some("space_ridge".to_string()),
                        mood: Mood::DawnAwakening,
                        shot_type: ShotType::DollyThrough25D,
                        duration: 5.0,
                        actors: vec![ActorBeat {
                            id: "astro_jump".to_string(),
                            role: hero_id,
                            start_pos: [520.0, 555.0],
                            end_pos: [720.0, 520.0],
                            z: 45.0,
                            scale: 1.15,
                            acting: Some(ActingPreset::AwakenSmile),
                            color_overrides: HashMap::new(),
                            time_offset: 0.0,
                        }],
                        dialogue: vec![DialogueCue {
                            speaker: "hero".to_string(),
                            text: "「前方发现未知能量信号，全体进入低重力跃迁！」".to_string(),
                            from: 0.5,
                            to: 4.4,
                        }],
                    },
                ],
            }
        }
        DetectedGenre::FairyTale => {
            let hero_id = lead_custom.unwrap_or_else(|| "snow_white".to_string());
            Screenplay {
                title: format!("奇幻物语：{}", truncate_title(prompt)),
                logline: prompt.to_string(),
                custom_symbols: custom_symbols.to_vec(),
                custom_sets: HashMap::new(),
                shots: vec![
                    StoryboardShot {
                        id: "ft_act1_opening".to_string(),
                        act: 1,
                        title: "奇幻世界启幕".to_string(),
                        location: LocationKind::CastleMirrorHall,
                        custom_location: None,
                        mood: Mood::RoyalTwilight,
                        shot_type: ShotType::WideEstablishing,
                        duration: 4.5,
                        actors: vec![ActorBeat {
                            id: "ft_hero_1".to_string(),
                            role: hero_id.clone(),
                            start_pos: [440.0, 585.0],
                            end_pos: [560.0, 585.0],
                            z: 20.0,
                            scale: 1.0,
                            acting: Some(ActingPreset::StandRegal),
                            color_overrides: HashMap::new(),
                            time_offset: 0.0,
                        }],
                        dialogue: vec![DialogueCue {
                            speaker: "narrator".to_string(),
                            text: format!("很久以前，{}", truncate_title(prompt)),
                            from: 0.4,
                            to: 4.0,
                        }],
                    },
                    StoryboardShot {
                        id: "ft_act2_journey".to_string(),
                        act: 2,
                        title: "穿越迷雾森林与星光".to_string(),
                        location: LocationKind::DarkForest,
                        custom_location: None,
                        mood: Mood::StormPanic,
                        shot_type: ShotType::DollyThrough25D,
                        duration: 4.5,
                        actors: vec![ActorBeat {
                            id: "ft_hero_2".to_string(),
                            role: hero_id.clone(),
                            start_pos: [240.0, 595.0],
                            end_pos: [740.0, 585.0],
                            z: 35.0,
                            scale: 1.05,
                            acting: Some(ActingPreset::FleeRight),
                            color_overrides: HashMap::new(),
                            time_offset: 0.0,
                        }],
                        dialogue: vec![DialogueCue {
                            speaker: "princess".to_string(),
                            text: "「无论前方有多少迷雾，我都不会放弃寻找真相！」".to_string(),
                            from: 0.5,
                            to: 4.0,
                        }],
                    },
                    StoryboardShot {
                        id: "ft_act3_finale".to_string(),
                        act: 3,
                        title: "晨曦林间欢聚".to_string(),
                        location: LocationKind::DawnGlade,
                        custom_location: None,
                        mood: Mood::JoyfulFinale,
                        shot_type: ShotType::PullBackFinale,
                        duration: 4.5,
                        actors: vec![ActorBeat {
                            id: "ft_hero_3".to_string(),
                            role: hero_id,
                            start_pos: [580.0, 585.0],
                            end_pos: [640.0, 580.0],
                            z: 25.0,
                            scale: 1.08,
                            acting: Some(ActingPreset::CelebrateWave),
                            color_overrides: HashMap::new(),
                            time_offset: 0.0,
                        }],
                        dialogue: vec![DialogueCue {
                            speaker: "narrator".to_string(),
                            text: "晨光洒落大地，新的冒险篇章才刚刚开始。".to_string(),
                            from: 0.4,
                            to: 4.0,
                        }],
                    },
                ],
            }
        }
    }
}

/// Optional Vision LLM Contact-Sheet Critic (uses `VECTORFILM_LLM_API_KEY` + `curl` when configured).
/// Returns structured visual critique text or `None` if no API key is configured.
pub fn critique_contact_sheet_with_vlm(
    contact_sheet_png: &Path,
    prompt: &str,
) -> Result<Option<String>, AiError> {
    let Ok(api_key) = std::env::var("VECTORFILM_LLM_API_KEY") else {
        return Ok(None);
    };
    let endpoint = std::env::var("VECTORFILM_LLM_URL")
        .unwrap_or_else(|_| "https://api.openai.com/v1/chat/completions".to_string());
    let model =
        std::env::var("VECTORFILM_VLM_MODEL").unwrap_or_else(|_| "gpt-4o-mini".to_string());
    let bytes = std::fs::read(contact_sheet_png)?;
    let b64 = base64_encode(&bytes);
    let body = serde_json::json!({
        "model": model,
        "temperature": 0.2,
        "messages": [{
            "role": "user",
            "content": [
                {
                    "type": "text",
                    "text": format!("You are a senior 2D animation art director. Review this multi-shot keyframe contact sheet for the prompt: '{}'. Score composition, lighting contrast, grounding, and readability (0-100) and list up to 3 concise improvement suggestions.", prompt)
                },
                {
                    "type": "image_url",
                    "image_url": { "url": format!("data:image/png;base64,{b64}") }
                }
            ]
        }]
    });
    let output = std::process::Command::new("curl")
        .args([
            "-sS",
            "-X",
            "POST",
            &endpoint,
            "-H",
            "Content-Type: application/json",
            "-H",
            &format!("Authorization: Bearer {api_key}"),
            "-d",
            &body.to_string(),
        ])
        .output()
        .map_err(|e| AiError::Planner(format!("failed to invoke curl for VLM: {e}")))?;
    if !output.status.success() {
        return Ok(None);
    }
    let resp: serde_json::Value = serde_json::from_slice(&output.stdout)?;
    Ok(resp["choices"][0]["message"]["content"]
        .as_str()
        .map(|s| s.to_string()))
}

fn truncate_title(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= 24 {
        s.to_string()
    } else {
        chars[..24].iter().collect::<String>() + "…"
    }
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((triple >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(triple & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

// =============================================================================
// BUILT-IN MULTI-GENRE 2.5D SETS & PURE-VECTOR CHARACTER SYMBOLS
// =============================================================================

fn cel_stroke(color: [u8; 4], width: f32) -> VectorStroke {
    VectorStroke {
        color: Animated::Static(color),
        width: Animated::Static(width),
        trim_start: Animated::Static(0.0),
        trim_end: Animated::Static(1.0),
        trim_offset: Animated::Static(0.0),
        taper_start: 0.0,
        taper_end: 0.0,
    }
}

fn cel_part(
    id: &str,
    d: &str,
    color_a: [u8; 4],
    color_b: [u8; 4],
    grad_start: [f32; 2],
    grad_end: [f32; 2],
    outline: Option<([u8; 4], f32)>,
    wave: Option<(f32, f32, f32)>,
) -> SymbolPart {
    let mut deforms = Vec::new();
    if let Some((amplitude, frequency, speed)) = wave {
        deforms.push(VectorDeform::Wave {
            amplitude,
            frequency,
            speed,
            vertical: false,
        });
    }
    SymbolPart {
        id: id.to_string(),
        offset: [0.0, 0.0],
        shape: VectorShape {
            d: Some(d.to_string()),
            path_keyframes: Vec::new(),
            loop_mode: LoopMode::None,
            fill: Some(VectorFill::LinearGradient {
                start: grad_start,
                end: grad_end,
                color_start: Animated::Static(color_a),
                color_end: Animated::Static(color_b),
                stops: vec![
                    GradientStop {
                        offset: 0.0,
                        color: Animated::Static(color_a),
                    },
                    GradientStop {
                        offset: 1.0,
                        color: Animated::Static(color_b),
                    },
                ],
            }),
            stroke: outline.map(|(c, w)| cel_stroke(c, w)),
            deforms,
        },
    }
}

fn solid_part(id: &str, d: &str, color: [u8; 4]) -> SymbolPart {
    SymbolPart {
        id: id.to_string(),
        offset: [0.0, 0.0],
        shape: VectorShape {
            d: Some(d.to_string()),
            path_keyframes: Vec::new(),
            loop_mode: LoopMode::None,
            fill: Some(VectorFill::Solid {
                color: Animated::Static(color),
            }),
            stroke: None,
            deforms: Vec::new(),
        },
    }
}

fn grad_layer(id: &str, d: &str, z: f32, stops: Vec<(f32, [u8; 4])>, start: [f32; 2], end: [f32; 2]) -> CustomSetLayer {
    let c0 = stops.first().map(|s| s.1).unwrap_or([0, 0, 0, 255]);
    let c1 = stops.last().map(|s| s.1).unwrap_or(c0);
    CustomSetLayer {
        id: id.to_string(),
        d: d.to_string(),
        fill: Some(VectorFill::LinearGradient {
            start,
            end,
            color_start: Animated::Static(c0),
            color_end: Animated::Static(c1),
            stops: stops
                .into_iter()
                .map(|(offset, color)| GradientStop {
                    offset,
                    color: Animated::Static(color),
                })
                .collect(),
        }),
        stroke: None,
        z,
        filters: Vec::new(),
    }
}

fn build_cyber_rooftop_set() -> Vec<CustomSetLayer> {
    // Dense glowing skyscraper window matrix
    let mut win_d = String::new();
    let towers = [(125, 255, 80, 180), (355, 200, 100, 240), (625, 245, 115, 200), (935, 220, 105, 210)];
    for (tx, ty, tw, th) in towers {
        let mut y = ty + 14;
        while y < ty + th {
            let mut x = tx + 10;
            while x < tx + tw - 14 {
                if ((x * 7 + y * 13) % 5) != 0 {
                    win_d.push_str(&format!("M {x} {y} L {} {y} L {} {} L {x} {} Z ", x + 10, x + 10, y + 6, y + 6));
                }
                x += 18;
            }
            y += 16;
        }
    }

    vec![
        // Layer 1 (Far z=-380): Deep cyberpunk twilight + neon horizon haze
        grad_layer(
            "cyber_sky",
            "M -120 -60 L 1400 -60 L 1400 780 L -120 780 Z",
            -380.0,
            vec![
                (0.0, [6, 8, 22, 255]),
                (0.45, [28, 14, 62, 255]),
                (0.78, [72, 22, 92, 255]),
                (1.0, [14, 24, 52, 255]),
            ],
            [0.0, 0.0],
            [0.0, 720.0],
        ),
        CustomSetLayer {
            id: "cyber_moon".to_string(),
            d: "M 920 135 A 82 82 0 1 0 920 136 Z".to_string(),
            fill: Some(VectorFill::Solid {
                color: Animated::Static([251, 207, 232, 235]),
            }),
            stroke: None,
            z: -320.0,
            filters: vec![LayerFilter::Glow {
                color: Animated::Static([236, 72, 153, 210]),
                blur: 34.0,
                strength: 1.0,
            }],
        },
        // Layer 2 (Mid-Far z=-240): Megacity skyline + spires + dense lit window matrix
        grad_layer(
            "cyber_skyline_far",
            "M -100 720 L -100 350 L 110 350 L 110 240 L 155 240 L 160 175 L 165 240 L 220 240 L 220 400 L 340 400 L 340 185 L 400 185 L 404 118 L 408 185 L 470 185 L 470 345 L 610 345 L 610 225 L 755 225 L 755 385 L 920 385 L 920 205 L 975 205 L 979 145 L 983 205 L 1060 205 L 1060 325 L 1380 325 L 1380 720 Z",
            -240.0,
            vec![(0.0, [20, 18, 52, 255]), (1.0, [9, 12, 30, 255])],
            [0.0, 120.0],
            [0.0, 720.0],
        ),
        CustomSetLayer {
            id: "cyber_window_grid".to_string(),
            d: win_d,
            fill: Some(VectorFill::Solid {
                color: Animated::Static([253, 224, 71, 150]),
            }),
            stroke: None,
            z: -220.0,
            filters: Vec::new(),
        },
        // Layer 3 (Mid-Near z=-160): Glowing holographic cyan & magenta vertical billboards
        CustomSetLayer {
            id: "cyber_neon_cyan".to_string(),
            d: "M 365 235 L 448 235 L 448 262 L 365 262 Z M 945 248 L 1035 248 L 1035 276 L 945 276 Z".to_string(),
            fill: Some(VectorFill::Solid {
                color: Animated::Static([56, 189, 248, 240]),
            }),
            stroke: None,
            z: -165.0,
            filters: vec![LayerFilter::Glow {
                color: Animated::Static([56, 189, 248, 220]),
                blur: 20.0,
                strength: 1.0,
            }],
        },
        CustomSetLayer {
            id: "cyber_neon_magenta".to_string(),
            d: "M 638 272 L 732 272 L 732 300 L 638 300 Z M 132 292 L 198 292 L 198 314 L 132 314 Z".to_string(),
            fill: Some(VectorFill::Solid {
                color: Animated::Static([244, 114, 182, 240]),
            }),
            stroke: None,
            z: -155.0,
            filters: vec![LayerFilter::Glow {
                color: Animated::Static([236, 72, 153, 210]),
                blur: 22.0,
                strength: 1.0,
            }],
        },
        // Layer 4 (Ground z=-10): Rain-slicked wet rooftop deck + blurred neon reflections
        grad_layer(
            "cyber_rooftop_floor",
            "M -140 562 L 1420 562 L 1420 760 L -140 760 Z",
            -12.0,
            vec![(0.0, [36, 46, 78, 255]), (0.25, [22, 30, 56, 255]), (1.0, [8, 11, 24, 255])],
            [0.0, 562.0],
            [0.0, 760.0],
        ),
        CustomSetLayer {
            id: "cyber_wet_reflections".to_string(),
            d: "M 320 578 L 490 578 L 460 660 L 350 660 Z M 610 582 L 765 582 L 740 658 L 630 658 Z M 910 578 L 1060 578 L 1030 655 L 930 655 Z".to_string(),
            fill: Some(VectorFill::LinearGradient {
                start: [0.0, 578.0],
                end: [0.0, 660.0],
                color_start: Animated::Static([56, 189, 248, 95]),
                color_end: Animated::Static([236, 72, 153, 18]),
                stops: vec![
                    GradientStop { offset: 0.0, color: Animated::Static([56, 189, 248, 95]) },
                    GradientStop { offset: 0.5, color: Animated::Static([244, 114, 182, 72]) },
                    GradientStop { offset: 1.0, color: Animated::Static([14, 24, 52, 0]) },
                ],
            }),
            stroke: None,
            z: -8.0,
            filters: vec![LayerFilter::Blur { radius: 10.0 }],
        },
        // Layer 5 (Foreground Parallax z=+115): Out-of-focus rooftop railing silhouette
        CustomSetLayer {
            id: "cyber_fg_railing".to_string(),
            d: "M -60 668 L 1340 668 L 1340 682 L -60 682 Z M 90 618 L 110 618 L 110 740 L 90 740 Z M 1170 618 L 1190 618 L 1190 740 L 1170 740 Z".to_string(),
            fill: Some(VectorFill::Solid {
                color: Animated::Static([8, 10, 22, 185]),
            }),
            stroke: None,
            z: 115.0,
            filters: vec![LayerFilter::Blur { radius: 4.5 }],
        },
    ]
}

fn build_cyber_samurai_symbol() -> VectorSymbol {
    let ink = Some(([10, 12, 28, 255], 2.4));
    VectorSymbol {
        id: "cyber_samurai".to_string(),
        duration: 0.0,
        default_slots: std::collections::HashMap::new(),
            glyph_runs: Vec::new(),
parts: vec![
            // Billowing crimson-magenta scarf with live wind Wave deformation
            cel_part(
                "scarf_back",
                "M -18 -148 Q -76 -158 -118 -122 Q -96 -94 -128 -74 Q -72 -88 -26 -112 Z",
                [244, 63, 94, 255],
                [136, 19, 55, 255],
                [-120.0, -150.0],
                [-18.0, -80.0],
                ink,
                Some((7.5, 0.032, 6.2)),
            ),
            // Dynamic combat-stance legs & cyber boots
            cel_part(
                "leg_back",
                "M -22 -64 L -48 -18 L -58 0 L -26 0 L -14 -48 Z",
                [51, 65, 85, 255],
                [15, 23, 42, 255],
                [-40.0, -64.0],
                [-40.0, 0.0],
                ink,
                None,
            ),
            cel_part(
                "leg_front",
                "M 10 -64 L 38 -20 L 52 0 L 18 0 L 2 -46 Z",
                [71, 85, 105, 255],
                [30, 41, 59, 255],
                [10.0, -64.0],
                [40.0, 0.0],
                ink,
                None,
            ),
            // Flowing cyber-haori jacket with cel-shaded gradient & wind flutter
            cel_part(
                "haori_coat",
                "M -34 -146 Q 0 -154 34 -146 L 54 -38 Q 22 -24 0 -42 Q -24 -24 -52 -38 Z",
                [79, 70, 229, 255],
                [30, 27, 75, 255],
                [-36.0, -150.0],
                [42.0, -35.0],
                ink,
                Some((3.2, 0.025, 4.5)),
            ),
            // Armored chestplate + glowing cyan energy core
            cel_part(
                "chest_armor",
                "M -24 -142 L 24 -142 L 20 -82 L -20 -82 Z",
                [226, 232, 240, 255],
                [100, 116, 139, 255],
                [-24.0, -142.0],
                [24.0, -82.0],
                ink,
                None,
            ),
            solid_part("chest_core", "M -6 -124 L 6 -124 L 0 -104 Z", [56, 189, 248, 255]),
            // Stylized feline anime head + cheek fur tufts
            cel_part(
                "head",
                "M -30 -198 Q 0 -226 30 -198 L 36 -170 Q 26 -150 0 -146 Q -26 -150 -36 -170 Z",
                [248, 250, 252, 255],
                [196, 210, 230, 255],
                [-28.0, -220.0],
                [28.0, -146.0],
                ink,
                None,
            ),
            // Sculpted cyber cat ears (outer + neon inner)
            cel_part(
                "cat_ears",
                "M -26 -196 L -40 -238 L -6 -210 Z M 26 -196 L 40 -238 L 6 -210 Z",
                [99, 102, 241, 255],
                [49, 46, 129, 255],
                [0.0, -238.0],
                [0.0, -196.0],
                ink,
                None,
            ),
            solid_part("ear_inner", "M -25 -202 L -33 -226 L -14 -210 Z M 25 -202 L 33 -226 L 14 -210 Z", [244, 114, 182, 235]),
            // Glowing cyan tactical visor + specular streak
            cel_part(
                "visor",
                "M -28 -184 Q 0 -190 28 -184 L 24 -168 Q 0 -164 -24 -168 Z",
                [125, 211, 252, 255],
                [2, 132, 199, 255],
                [-28.0, -186.0],
                [28.0, -166.0],
                ink,
                None,
            ),
            solid_part("visor_glint", "M -18 -181 L -4 -182 L -10 -172 L -20 -172 Z", [255, 255, 255, 235]),
            // Extended sword arm + plasma katana (hilt + glowing magenta blade + white-hot edge)
            cel_part(
                "sword_arm",
                "M 18 -134 L 58 -116 L 52 -102 L 14 -116 Z",
                [99, 102, 241, 255],
                [30, 27, 75, 255],
                [14.0, -134.0],
                [58.0, -102.0],
                ink,
                None,
            ),
            solid_part("katana_hilt", "M 42 -100 L 66 -116 L 72 -108 L 48 -92 Z", [30, 41, 59, 255]),
            cel_part(
                "katana_blade",
                "M 62 -114 L 182 -192 L 190 -184 L 70 -104 Z",
                [244, 114, 182, 255],
                [192, 38, 211, 255],
                [62.0, -110.0],
                [190.0, -190.0],
                Some(([255, 255, 255, 235], 1.6)),
                None,
            ),
        ],
        layers: Vec::new(),
    }
}

fn build_shadow_ronin_symbol() -> VectorSymbol {
    let ink = Some(([8, 8, 16, 255], 2.4));
    VectorSymbol {
        id: "shadow_ronin".to_string(),
        duration: 0.0,
        default_slots: std::collections::HashMap::new(),
            glyph_runs: Vec::new(),
parts: vec![
            // Tattered dark-crimson cape billowing behind
            cel_part(
                "ronin_cape",
                "M 16 -148 Q 78 -154 126 -110 Q 98 -82 122 -52 Q 66 -74 26 -96 Z",
                [127, 29, 29, 255],
                [38, 12, 24, 255],
                [16.0, -150.0],
                [126.0, -52.0],
                ink,
                Some((6.8, 0.03, 5.4)),
            ),
            // Wide hakama combat stance
            cel_part(
                "hakama",
                "M -36 -74 L 36 -74 L 56 0 L 14 0 L 0 -32 L -14 0 L -56 0 Z",
                [39, 39, 58, 255],
                [15, 15, 28, 255],
                [0.0, -74.0],
                [0.0, 0.0],
                ink,
                None,
            ),
            // Layered samurai torso armor
            cel_part(
                "ronin_armor",
                "M -34 -148 L 34 -148 L 30 -72 L -30 -72 Z",
                [63, 32, 54, 255],
                [24, 18, 36, 255],
                [-34.0, -148.0],
                [34.0, -72.0],
                ink,
                None,
            ),
            solid_part("armor_glow", "M -20 -126 L 20 -126 L 18 -118 L -18 -118 Z M -16 -102 L 16 -102 L 14 -96 L -14 -96 Z", [244, 63, 94, 225]),
            // Shadowed head + glowing twin crimson eyes
            solid_part("shadow_face", "M -24 -184 L 24 -184 L 20 -148 L -20 -148 Z", [15, 12, 24, 255]),
            solid_part("crimson_eyes", "M -16 -170 L -4 -167 L -14 -163 Z M 16 -170 L 4 -167 L 14 -163 Z", [251, 113, 133, 255]),
            // Iconic wide cyber-kasa conical hat with crimson rim-light
            cel_part(
                "kasa_hat",
                "M -82 -178 Q 0 -244 82 -178 Q 0 -164 -82 -178 Z",
                [159, 18, 57, 255],
                [30, 16, 36, 255],
                [0.0, -244.0],
                [0.0, -168.0],
                Some(([251, 113, 133, 220], 2.0)),
                None,
            ),
            // Swept ember-orange plasma odachi blade
            cel_part(
                "odachi_blade",
                "M -38 -108 L -178 -178 L -172 -188 L -32 -118 Z",
                [253, 186, 116, 255],
                [234, 88, 12, 255],
                [-38.0, -110.0],
                [-178.0, -184.0],
                Some(([255, 247, 237, 230], 1.5)),
                None,
            ),
        ],
        layers: Vec::new(),
    }
}

fn build_ink_mountains_set() -> Vec<CustomSetLayer> {
    vec![
        grad_layer(
            "ink_paper_sky",
            "M -120 -60 L 1400 -60 L 1400 780 L -120 780 Z",
            -380.0,
            vec![
                (0.0, [18, 26, 44, 255]),
                (0.50, [58, 70, 94, 255]),
                (1.0, [224, 230, 238, 255]),
            ],
            [0.0, 0.0],
            [0.0, 720.0],
        ),
        CustomSetLayer {
            id: "ink_full_moon".to_string(),
            d: "M 640 160 A 102 102 0 1 0 640 161 Z".to_string(),
            fill: Some(VectorFill::Solid {
                color: Animated::Static([255, 251, 235, 248]),
            }),
            stroke: None,
            z: -310.0,
            filters: vec![LayerFilter::Glow {
                color: Animated::Static([254, 240, 138, 210]),
                blur: 36.0,
                strength: 1.0,
            }],
        },
        grad_layer(
            "ink_peak_far",
            "M -100 720 L -100 420 Q 180 230 420 395 Q 670 190 930 380 Q 1140 240 1380 390 L 1380 720 Z",
            -230.0,
            vec![(0.0, [52, 66, 86, 225]), (1.0, [186, 198, 214, 150])],
            [0.0, 190.0],
            [0.0, 720.0],
        ),
        grad_layer(
            "ink_peak_mid",
            "M -100 720 L -100 490 Q 280 360 560 475 Q 880 330 1380 480 L 1380 720 Z",
            -120.0,
            vec![(0.0, [32, 42, 58, 245]), (1.0, [100, 116, 139, 175])],
            [0.0, 330.0],
            [0.0, 720.0],
        ),
        grad_layer(
            "ink_cliff_near",
            "M -80 720 L -80 555 Q 320 505 640 568 Q 980 515 1360 572 L 1360 720 Z",
            -15.0,
            vec![(0.0, [20, 28, 40, 255]), (1.0, [10, 14, 22, 255])],
            [0.0, 505.0],
            [0.0, 720.0],
        ),
        // Foreground pine bough silhouette with soft depth blur
        CustomSetLayer {
            id: "ink_fg_branch".to_string(),
            d: "M -40 80 Q 140 115 290 78 Q 210 135 80 140 L -40 120 Z".to_string(),
            fill: Some(VectorFill::Solid {
                color: Animated::Static([12, 18, 28, 200]),
            }),
            stroke: None,
            z: 110.0,
            filters: vec![LayerFilter::Blur { radius: 3.5 }],
        },
    ]
}

fn build_celestial_sage_symbol() -> VectorSymbol {
    let ink = Some(([20, 28, 44, 220], 2.0));
    VectorSymbol {
        id: "celestial_sage".to_string(),
        duration: 0.0,
        default_slots: std::collections::HashMap::new(),
            glyph_runs: Vec::new(),
parts: vec![
            cel_part(
                "celestial_ribbon",
                "M -88 -168 Q 0 -238 88 -158 Q 124 -84 62 -28 Q 10 -68 -60 -22 Q -120 -88 -88 -168 Z",
                [254, 215, 170, 220],
                [244, 114, 182, 185],
                [-100.0, -220.0],
                [100.0, -25.0],
                None,
                Some((8.5, 0.028, 4.2)),
            ),
            cel_part(
                "robe_outer",
                "M -36 -144 L 36 -144 L 62 0 L -62 0 Z",
                [248, 250, 252, 255],
                [186, 230, 253, 255],
                [0.0, -144.0],
                [0.0, 0.0],
                ink,
                Some((3.5, 0.022, 3.4)),
            ),
            cel_part(
                "jade_sash",
                "M -30 -112 L 30 -112 L 38 -84 L -38 -84 Z",
                [56, 189, 248, 255],
                [14, 116, 144, 255],
                [-30.0, -112.0],
                [30.0, -84.0],
                ink,
                None,
            ),
            cel_part(
                "head",
                "M -22 -186 A 22 22 0 1 0 22 -186 A 22 22 0 1 0 -22 -186 Z",
                [255, 242, 224, 255],
                [254, 215, 170, 255],
                [0.0, -208.0],
                [0.0, -164.0],
                ink,
                None,
            ),
            cel_part(
                "hair_crown",
                "M -28 -196 Q 0 -238 28 -196 Q 20 -180 -20 -180 Z",
                [30, 41, 59, 255],
                [15, 23, 42, 255],
                [0.0, -238.0],
                [0.0, -180.0],
                ink,
                None,
            ),
            solid_part("gold_hairpin", "M -34 -210 L 34 -218 L 34 -212 L -34 -204 Z", [250, 204, 21, 255]),
        ],
        layers: Vec::new(),
    }
}

fn build_space_ridge_set() -> Vec<CustomSetLayer> {
    vec![
        grad_layer(
            "space_nebula",
            "M -120 -60 L 1400 -60 L 1400 780 L -120 780 Z",
            -380.0,
            vec![
                (0.0, [5, 7, 20, 255]),
                (0.5, [28, 18, 68, 255]),
                (1.0, [14, 34, 68, 255]),
            ],
            [0.0, 0.0],
            [1280.0, 720.0],
        ),
        CustomSetLayer {
            id: "space_planet".to_string(),
            d: "M 940 175 A 114 114 0 1 0 940 176 Z".to_string(),
            fill: Some(VectorFill::LinearGradient {
                start: [840.0, 80.0],
                end: [1040.0, 270.0],
                color_start: Animated::Static([253, 186, 116, 250]),
                color_end: Animated::Static([154, 52, 18, 255]),
                stops: vec![
                    GradientStop { offset: 0.0, color: Animated::Static([253, 186, 116, 250]) },
                    GradientStop { offset: 1.0, color: Animated::Static([154, 52, 18, 255]) },
                ],
            }),
            stroke: None,
            z: -300.0,
            filters: vec![LayerFilter::Glow {
                color: Animated::Static([251, 146, 60, 195]),
                blur: 32.0,
                strength: 1.0,
            }],
        },
        grad_layer(
            "mars_ridge_far",
            "M -100 720 L -100 470 Q 260 390 620 465 Q 980 385 1380 460 L 1380 720 Z",
            -180.0,
            vec![(0.0, [124, 45, 18, 230]), (1.0, [58, 20, 14, 240])],
            [0.0, 385.0],
            [0.0, 720.0],
        ),
        grad_layer(
            "mars_ground",
            "M -100 560 Q 420 510 860 555 Q 1120 535 1380 565 L 1380 760 L -100 760 Z",
            -10.0,
            vec![(0.0, [180, 68, 26, 255]), (1.0, [67, 20, 7, 255])],
            [0.0, 510.0],
            [0.0, 760.0],
        ),
    ]
}

fn build_astro_explorer_symbol() -> VectorSymbol {
    let ink = Some(([15, 23, 42, 245], 2.2));
    VectorSymbol {
        id: "astro_explorer".to_string(),
        duration: 0.0,
        default_slots: std::collections::HashMap::new(),
            glyph_runs: Vec::new(),
parts: vec![
            cel_part(
                "backpack",
                "M -46 -152 L 46 -152 L 46 -64 L -46 -64 Z",
                [148, 163, 184, 255],
                [71, 85, 105, 255],
                [-46.0, -152.0],
                [46.0, -64.0],
                ink,
                None,
            ),
            cel_part(
                "suit",
                "M -36 -144 L 36 -144 L 44 0 L 12 0 L 0 -46 L -12 0 L -44 0 Z",
                [248, 250, 252, 255],
                [203, 213, 225, 255],
                [-36.0, -144.0],
                [36.0, 0.0],
                ink,
                None,
            ),
            solid_part("suit_stripe", "M -34 -96 L 34 -96 L 36 -84 L -36 -84 Z", [249, 115, 22, 255]),
            cel_part(
                "helmet",
                "M -32 -184 A 32 32 0 1 0 32 -184 A 32 32 0 1 0 -32 -184 Z",
                [255, 255, 255, 255],
                [203, 213, 225, 255],
                [-32.0, -216.0],
                [32.0, -152.0],
                ink,
                None,
            ),
            cel_part(
                "visor",
                "M -22 -194 Q 0 -206 22 -194 Q 24 -170 0 -166 Q -24 -170 -22 -194 Z",
                [56, 189, 248, 255],
                [30, 58, 138, 255],
                [-22.0, -204.0],
                [22.0, -166.0],
                ink,
                None,
            ),
            solid_part("visor_glint", "M -14 -192 L -2 -194 L -8 -182 L -16 -184 Z", [255, 255, 255, 225]),
        ],
        layers: Vec::new(),
    }
}

fn build_keepsake_lantern_symbol() -> VectorSymbol {
    let ink = Some(([28, 16, 12, 240], 1.8));
    VectorSymbol {
        id: "memory_lantern".to_string(),
        duration: 0.0,
        default_slots: std::collections::HashMap::new(),
            glyph_runs: Vec::new(),
parts: vec![
            // Soft outer warm halo aura
            solid_part(
                "lantern_aura",
                "M -46 -56 A 46 46 0 1 0 46 -56 A 46 46 0 1 0 -46 -56 Z",
                [254, 240, 138, 65],
            ),
            // Flowing crimson silk tassel with live wind Wave deformation
            cel_part(
                "lantern_tassel",
                "M -6 -18 L 6 -18 L 12 22 Q 0 30 -10 20 Z",
                [244, 63, 94, 255],
                [159, 18, 57, 255],
                [0.0, -18.0],
                [0.0, 26.0],
                ink,
                Some((5.0, 0.04, 5.2)),
            ),
            // Warm luminous lantern glass body
            cel_part(
                "lantern_body",
                "M -22 -84 Q 0 -94 22 -84 Q 32 -56 20 -24 Q 0 -16 -20 -24 Q -32 -56 -22 -84 Z",
                [255, 251, 235, 255],
                [245, 158, 11, 255],
                [0.0, -90.0],
                [0.0, -20.0],
                ink,
                None,
            ),
            // White-hot memory core diamond inside
            solid_part(
                "lantern_core",
                "M 0 -72 L 11 -56 L 0 -40 L -11 -56 Z",
                [255, 255, 255, 245],
            ),
            // Top & bottom ornate dark-bronze lantern caps + ring
            cel_part(
                "lantern_caps",
                "M -18 -90 L 18 -90 L 22 -82 L -22 -82 Z M -16 -26 L 16 -26 L 14 -18 L -14 -18 Z",
                [71, 85, 105, 255],
                [15, 23, 42, 255],
                [0.0, -90.0],
                [0.0, -18.0],
                ink,
                None,
            ),
            solid_part("lantern_ring", "M -7 -104 A 7 7 0 1 0 7 -104 A 7 7 0 1 0 -7 -104 Z", [250, 204, 21, 255]),
        ],
        layers: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_complete_cyberpunk_film_from_one_sentence() {
        let opts = CreateFilmOptions::new("雨夜霓虹天台，猫武士为守护妹妹留下的发光记忆灯笼，在受挫后绝境逆转");
        let res = create_film_from_prompt(&opts).expect("create film");
        assert_eq!(res.genre, DetectedGenre::Cyberpunk);
        assert!(res.project.shots.len() >= 6, "expected multi-cut dramatic arc");
        // Verify silent pure-visual storytelling beats exist (zero subtitles)
        assert!(
            res.screenplay.shots.iter().any(|s| s.dialogue.is_empty()),
            "expected at least one silent visual beat"
        );
        // Verify rapid cinema pacing (sub-second cuts alongside longer emotional beats)
        let min_d = res.project.shots.iter().map(|s| s.duration).fold(f32::MAX, f32::min);
        let max_d = res.project.shots.iter().map(|s| s.duration).fold(0.0_f32, f32::max);
        assert!(max_d > min_d + 0.5, "expected varied cinema pacing");
        assert!(res.vfx_bound.contains(&"rain".to_string()));
        assert!(res.vfx_bound.contains(&"camera_shake".to_string()));
        assert!(res.project.validate().is_ok());
    }

    #[test]
    fn creates_ink_wash_myth_film_from_one_sentence() {
        let opts = CreateFilmOptions::new("中国水墨风嫦娥奔月，花瓣与明月相伴");
        let res = create_film_from_prompt(&opts).expect("create ink film");
        assert_eq!(res.genre, DetectedGenre::InkWashMyth);
        assert!(res.project.validate().is_ok());
    }
}
