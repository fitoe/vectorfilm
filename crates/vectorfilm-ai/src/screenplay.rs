use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use vectorfilm_core::physics::PostProcess;
use vectorfilm_core::vector::{
    EvaluatedGradientStop, FollowPath, GradientStop, LayerFilter, LoopMode, SymbolInstance,
    SymbolPart, SymbolPlayMode, VectorDeform, VectorFill, VectorPathKeyframe, VectorShape,
    VectorStroke, VectorSymbol,
};
use vectorfilm_core::{
    Anchor, Animated, BlendMode, Camera, Canvas, Easing, Keyframe, Keyframes, Layer, Project, Shot,
    TextStyle, Transform, Transition, TransitionKind, Visibility,
};

/// Distinct visual locations/sets so a mature story moves across real environments instead of reusing one hill.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LocationKind {
    CastleMirrorHall,
    DarkForest,
    CottageMeadow,
    PoisonShadow,
    DawnGlade,
}

/// Emotional color-script moods that drive sky gradients, lighting, and post-process warmth/bloom.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Mood {
    RoyalTwilight,
    JealousCrimson,
    StormPanic,
    WarmHearth,
    PoisonEerie,
    MoonlitGrief,
    DawnAwakening,
    JoyfulFinale,
}

/// Professional cinematography framing & 2.5D camera choreography grammar.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ShotType {
    WideEstablishing,
    DollyThrough25D,
    MediumTwoShot,
    CloseUp,
    ExtremeCloseUp,
    PullBackFinale,
}

/// Character acting directives translated into MovieClip timelines, path motion, and expression frames.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ActingPreset {
    StandRegal,
    FleeRight,
    WalkParade,
    OfferApple,
    CollapseSleep,
    AwakenSmile,
    CelebrateWave,
    MournKneel,
}

/// A single actor placed in a storyboard shot with 2.5D blocking & acting preset.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActorBeat {
    pub id: String,
    /// Built-in pure-vector role: "queen", "snow_white", "dwarf", "apple", "magic_mirror"
    pub role: String,
    pub start_pos: [f32; 2],
    pub end_pos: [f32; 2],
    #[serde(default)]
    pub z: f32,
    #[serde(default = "default_one")]
    pub scale: f32,
    #[serde(default)]
    pub acting: Option<ActingPreset>,
    #[serde(default)]
    pub color_overrides: HashMap<String, [u8; 4]>,
    #[serde(default)]
    pub time_offset: f32,
}

fn default_one() -> f32 {
    1.0
}

/// A timed subtitle / dialogue cue (also drives lip-sync frame picking when speaker is on screen).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DialogueCue {
    pub speaker: String,
    pub text: String,
    pub from: f32,
    pub to: f32,
}

/// Custom pluggable 2.5D background layer for arbitrary user/AI-defined genres (sci-fi, fantasy, noir, etc.).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomSetLayer {
    pub id: String,
    pub d: String,
    #[serde(default)]
    pub fill: Option<VectorFill>,
    #[serde(default)]
    pub stroke: Option<VectorStroke>,
    #[serde(default)]
    pub z: f32,
    #[serde(default)]
    pub filters: Vec<LayerFilter>,
}

/// One storyboarded shot inside a dramatic act.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoryboardShot {
    pub id: String,
    pub act: u8,
    pub title: String,
    pub location: LocationKind,
    /// Optional key into `Screenplay.custom_sets` to override built-in `location` with a custom 2.5D set!
    #[serde(default)]
    pub custom_location: Option<String>,
    pub mood: Mood,
    pub shot_type: ShotType,
    pub duration: f32,
    #[serde(default)]
    pub actors: Vec<ActorBeat>,
    #[serde(default)]
    pub dialogue: Vec<DialogueCue>,
}

/// Full structured Screenplay & Storyboard ready to compile into a 100% pure-vector Flash 2.5D film!
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Screenplay {
    pub title: String,
    pub logline: String,
    /// Optional pluggable Flash MovieClip / Graphic Symbol definitions for ANY custom characters or props!
    #[serde(default)]
    pub custom_symbols: Vec<VectorSymbol>,
    /// Optional pluggable multiplane 2.5D background sets keyed by name (referenced via `shot.custom_location`).
    #[serde(default)]
    pub custom_sets: HashMap<String, Vec<CustomSetLayer>>,
    pub shots: Vec<StoryboardShot>,
}

/// Compiles a structured `Screenplay` into a complete, zero-PNG, pure-vector Flash 2.5D `Project`.
pub fn compile_screenplay_to_project(screenplay: &Screenplay) -> Project {
    let mut symbols = build_story_symbol_library();
    let mut custom_symbol_ids: Vec<String> = Vec::new();
    for sym in &screenplay.custom_symbols {
        custom_symbol_ids.push(sym.id.clone());
        if let Some(existing) = symbols.iter_mut().find(|s| s.id == sym.id) {
            *existing = sym.clone();
        } else {
            symbols.push(sym.clone());
        }
    }

    let mut shots = Vec::with_capacity(screenplay.shots.len());
    let mut cursor = 0.0_f32;

    for (idx, sb) in screenplay.shots.iter().enumerate() {
        let dur = sb.duration.max(0.35);
        let mut layers: Vec<Layer> = Vec::new();

        // 1. Environment set (custom pluggable 2.5D set OR built-in location + mood color script)
        if let Some(custom_set_layers) = sb
            .custom_location
            .as_deref()
            .and_then(|k| screenplay.custom_sets.get(k))
        {
            for cl in custom_set_layers {
                let mut l = blank_layer(&cl.id, dur);
                l.vector_shape = Some(VectorShape {
                    d: Some(cl.d.clone()),
                    path_keyframes: Vec::new(),
                    loop_mode: LoopMode::None,
                    fill: cl.fill.clone(),
                    stroke: cl.stroke.clone(),
                    deforms: Vec::new(),
                });
                l.filters = cl.filters.clone();
                l.transform.z = Animated::Static(cl.z);
                layers.push(l);
            }
        } else {
            append_location_layers(&mut layers, sb.location, sb.mood, dur);
        }

        // 2. Actors with automatic camera-zoom-aware subtitle safe-zone composition guard!
        let has_dialogue = !sb.dialogue.is_empty();
        for actor in &sb.actors {
            let safe_actor = enforce_subtitle_safe_zone(actor, has_dialogue, sb.shot_type);
            append_actor_layers(&mut layers, &safe_actor, dur, has_dialogue, &custom_symbol_ids);
        }

        // 3. Foreground 2.5D framing silhouettes for dramatic parallax depth
        if sb.custom_location.is_none() {
            append_foreground_layers(&mut layers, sb.location, dur);
        }

        // 4. Screen-space dialogue subtitles & act title card
        append_dialogue_and_titles(&mut layers, sb, idx == 0, idx + 1 == screenplay.shots.len());

        // Namespace all layer IDs, parent links, and mask references per shot so IDs are globally unique.
        let prefix = format!("{}_", sb.id);
        for l in &mut layers {
            if !l.id.starts_with(&prefix) {
                l.id = format!("{prefix}{}", l.id);
            }
            if let Some(p) = &mut l.parent {
                if !p.starts_with(&prefix) {
                    *p = format!("{prefix}{p}");
                }
            }
            if let Some(m) = &mut l.masked_by {
                if !m.starts_with(&prefix) {
                    *m = format!("{prefix}{m}");
                }
            }
        }

        let camera = build_cinematic_camera(sb.shot_type, dur);
        let post_process = build_mood_post_process(sb.mood);

        shots.push(Shot {
            id: sb.id.clone(),
            start: cursor,
            duration: dur,
            background: Some(mood_bg_color(sb.mood)),
            ground_y: None,
            transition_in: Some(Transition {
                kind: TransitionKind::Fade,
                duration: if idx == 0 { 0.6 } else { 0.35 },
            }),
            transition_out: Some(Transition {
                kind: TransitionKind::Fade,
                duration: if idx + 1 == screenplay.shots.len() {
                    0.8
                } else {
                    0.35
                },
            }),
            camera,
            on_enter: Vec::new(),
            on_exit: Vec::new(),
            on_key: Vec::new(),
            on_event: Vec::new(),
            on_tick: Vec::new(),
            skeletons: Vec::new(),
            physics_world: None,
            post_process: Some(post_process),
            camera_shake: None,
            layers,
        });
        cursor += dur;
    }

    Project {
        schema: "vectorfilm.scene/v0".to_string(),
        project: screenplay.title.clone(),
        duration: cursor.max(1.0),
        canvas: Canvas {
            width: 1280,
            height: 720,
            background: [12, 14, 30, 255],
        },
        assets: Vec::new(),
        audio: Vec::new(),
        symbols,
        glyph_fonts: std::collections::HashMap::new(),
        state_machines: Vec::new(),
        data_bindings: Vec::new(),
        tracks: Vec::new(),
        shots,
    }
}

/// Generates a mature, 3-act, 8-shot Snow White & the Seven Dwarfs screenplay (36 seconds).
pub fn build_snow_white_3act_screenplay() -> Screenplay {
    let dwarf_palettes: [([u8; 4], [u8; 4]); 7] = [
        ([220, 62, 58, 255], [168, 92, 54, 255]),
        ([176, 44, 58, 255], [126, 46, 54, 255]),
        ([238, 178, 46, 255], [116, 144, 62, 255]),
        ([142, 114, 198, 255], [92, 104, 148, 255]),
        ([64, 172, 166, 255], [62, 126, 114, 255]),
        ([232, 128, 52, 255], [176, 86, 48, 255]),
        ([168, 86, 206, 255], [96, 168, 86, 255]),
    ];

    let make_dwarf = |idx: usize, sx: f32, sy: f32, ex: f32, ey: f32, z: f32, acting: ActingPreset| {
        let (hat, tunic) = dwarf_palettes[idx % 7];
        let mut ov = HashMap::new();
        ov.insert("hat".to_string(), hat);
        ov.insert("tunic".to_string(), tunic);
        ActorBeat {
            id: format!("dwarf_{}", idx + 1),
            role: "dwarf".to_string(),
            start_pos: [sx, sy],
            end_pos: [ex, ey],
            z,
            scale: 0.86 + (idx % 3) as f32 * 0.04,
            acting: Some(acting),
            color_overrides: ov,
            time_offset: idx as f32 * 0.14,
        }
    };

    // Shot 4: All 7 dwarfs marching joyfully to greet Snow White at the cottage
    let mut shot4_actors = vec![ActorBeat {
        id: "snow_white".to_string(),
        role: "snow_white".to_string(),
        start_pos: [430.0, 620.0],
        end_pos: [455.0, 620.0],
        z: 5.0,
        scale: 1.0,
        acting: Some(ActingPreset::CelebrateWave),
        color_overrides: HashMap::new(),
        time_offset: 0.0,
    }];
    for i in 0..7 {
        let sx = 640.0 + i as f32 * 82.0;
        let ex = 560.0 + i as f32 * 82.0;
        let sy = 626.0 + (i % 2) as f32 * 14.0;
        shot4_actors.push(make_dwarf(i, sx, sy, ex, sy, (i as f32) * 2.0, ActingPreset::WalkParade));
    }

    // Shot 6: Snow White asleep + dwarfs mourning
    let mut shot6_actors = vec![
        ActorBeat {
            id: "snow_white".to_string(),
            role: "snow_white".to_string(),
            start_pos: [640.0, 605.0],
            end_pos: [640.0, 625.0],
            z: 8.0,
            scale: 1.0,
            acting: Some(ActingPreset::CollapseSleep),
            color_overrides: HashMap::new(),
            time_offset: 0.0,
        },
        ActorBeat {
            id: "fallen_apple".to_string(),
            role: "apple".to_string(),
            start_pos: [690.0, 560.0],
            end_pos: [745.0, 628.0],
            z: 18.0,
            scale: 0.45,
            acting: None,
            color_overrides: HashMap::new(),
            time_offset: 0.0,
        },
    ];
    for i in 0..4 {
        let x = if i < 2 {
            280.0 + i as f32 * 115.0
        } else {
            860.0 + (i - 2) as f32 * 115.0
        };
        shot6_actors.push(make_dwarf(i, x, 634.0, x, 634.0, 12.0, ActingPreset::MournKneel));
    }

    // Shot 8: Finale with Snow White & all 7 dwarfs celebrating under dawn sky
    let mut shot8_actors = vec![ActorBeat {
        id: "snow_white".to_string(),
        role: "snow_white".to_string(),
        start_pos: [640.0, 625.0],
        end_pos: [640.0, 625.0],
        z: 6.0,
        scale: 1.04,
        acting: Some(ActingPreset::CelebrateWave),
        color_overrides: HashMap::new(),
        time_offset: 0.0,
    }];
    let finale_xs = [165.0, 265.0, 365.0, 465.0, 815.0, 915.0, 1015.0];
    for (i, &x) in finale_xs.iter().enumerate() {
        shot8_actors.push(make_dwarf(i, x, 636.0, x, 636.0, 10.0, ActingPreset::WalkParade));
    }

    Screenplay {
        title: "snow-white-complete-story".to_string(),
        logline: "三幕八镜纯矢量 2.5D 童话短片：从魔镜嫉妒、黑森林逃亡、七个小矮人相逢、毒苹果危机到晨曦苏醒。".to_string(),
        custom_symbols: Vec::new(),
        custom_sets: HashMap::new(),
        shots: vec![
            StoryboardShot {
                id: "s1_mirror_hall".to_string(),
                act: 1,
                title: "第一幕 · 魔镜殿堂".to_string(),
                location: LocationKind::CastleMirrorHall,
                custom_location: None,
                mood: Mood::RoyalTwilight,
                shot_type: ShotType::WideEstablishing,
                duration: 4.5,
                actors: vec![
                    ActorBeat {
                        id: "queen".to_string(),
                        role: "queen".to_string(),
                        start_pos: [430.0, 620.0],
                        end_pos: [470.0, 620.0],
                        z: 10.0,
                        scale: 1.08,
                        acting: Some(ActingPreset::StandRegal),
                        color_overrides: HashMap::new(),
                        time_offset: 0.0,
                    },
                    ActorBeat {
                        id: "magic_mirror".to_string(),
                        role: "magic_mirror".to_string(),
                        start_pos: [850.0, 355.0],
                        end_pos: [850.0, 355.0],
                        z: -20.0,
                        scale: 1.05,
                        acting: None,
                        color_overrides: HashMap::new(),
                        time_offset: 0.0,
                    },
                ],
                dialogue: vec![DialogueCue {
                    speaker: "皇后".to_string(),
                    text: "「魔镜啊魔镜，谁是世上最美丽的人？」".to_string(),
                    from: 0.6,
                    to: 4.2,
                }],
            },
            StoryboardShot {
                id: "s2_mirror_answer".to_string(),
                act: 1,
                title: "嫉妒的回响".to_string(),
                location: LocationKind::CastleMirrorHall,
                custom_location: None,
                mood: Mood::JealousCrimson,
                shot_type: ShotType::CloseUp,
                duration: 4.0,
                actors: vec![ActorBeat {
                    id: "magic_mirror".to_string(),
                    role: "magic_mirror".to_string(),
                    start_pos: [640.0, 350.0],
                    end_pos: [640.0, 350.0],
                    z: 20.0,
                    scale: 1.35,
                    acting: None,
                    color_overrides: HashMap::new(),
                    time_offset: 0.0,
                }],
                dialogue: vec![DialogueCue {
                    speaker: "魔镜".to_string(),
                    text: "「白雪公主比您美上一千倍……」".to_string(),
                    from: 0.4,
                    to: 3.7,
                }],
            },
            StoryboardShot {
                id: "s3_forest_escape".to_string(),
                act: 1,
                title: "黑森林逃亡".to_string(),
                location: LocationKind::DarkForest,
                custom_location: None,
                mood: Mood::StormPanic,
                shot_type: ShotType::DollyThrough25D,
                duration: 4.5,
                actors: vec![ActorBeat {
                    id: "snow_white".to_string(),
                    role: "snow_white".to_string(),
                    start_pos: [240.0, 620.0],
                    end_pos: [940.0, 610.0],
                    z: 0.0,
                    scale: 0.96,
                    acting: Some(ActingPreset::FleeRight),
                    color_overrides: HashMap::new(),
                    time_offset: 0.0,
                }],
                dialogue: vec![DialogueCue {
                    speaker: "旁白".to_string(),
                    text: "风声穿过幽暗密林，白雪公主奔向未知的远方。".to_string(),
                    from: 0.4,
                    to: 4.1,
                }],
            },
            StoryboardShot {
                id: "s4_cottage_dwarfs".to_string(),
                act: 2,
                title: "第二幕 · 七个小矮人的小屋".to_string(),
                location: LocationKind::CottageMeadow,
                custom_location: None,
                mood: Mood::WarmHearth,
                shot_type: ShotType::MediumTwoShot,
                duration: 5.0,
                actors: shot4_actors,
                dialogue: vec![DialogueCue {
                    speaker: "小矮人们".to_string(),
                    text: "「欢迎来到林间小屋！以后这里就是你的家！」".to_string(),
                    from: 0.5,
                    to: 4.6,
                }],
            },
            StoryboardShot {
                id: "s5_poison_apple".to_string(),
                act: 2,
                title: "猩红诱惑".to_string(),
                location: LocationKind::PoisonShadow,
                custom_location: None,
                mood: Mood::PoisonEerie,
                shot_type: ShotType::ExtremeCloseUp,
                duration: 4.0,
                actors: vec![ActorBeat {
                    id: "poison_apple".to_string(),
                    role: "apple".to_string(),
                    start_pos: [640.0, 390.0],
                    end_pos: [640.0, 360.0],
                    z: 60.0,
                    scale: 1.45,
                    acting: Some(ActingPreset::OfferApple),
                    color_overrides: HashMap::new(),
                    time_offset: 0.0,
                }],
                dialogue: vec![DialogueCue {
                    speaker: "伪装的皇后".to_string(),
                    text: "「尝一口这颗红苹果吧，它会实现你所有的愿望……」".to_string(),
                    from: 0.4,
                    to: 3.7,
                }],
            },
            StoryboardShot {
                id: "s6_deep_sleep".to_string(),
                act: 2,
                title: "沉睡的诅咒".to_string(),
                location: LocationKind::DarkForest,
                custom_location: None,
                mood: Mood::MoonlitGrief,
                shot_type: ShotType::MediumTwoShot,
                duration: 4.5,
                actors: shot6_actors,
                dialogue: vec![DialogueCue {
                    speaker: "旁白".to_string(),
                    text: "毒苹果滑落草地，白雪公主在月光下陷入沉睡……".to_string(),
                    from: 0.4,
                    to: 4.1,
                }],
            },
            StoryboardShot {
                id: "s7_dawn_awakening".to_string(),
                act: 3,
                title: "第三幕 · 破晓苏醒".to_string(),
                location: LocationKind::DawnGlade,
                custom_location: None,
                mood: Mood::DawnAwakening,
                shot_type: ShotType::CloseUp,
                duration: 4.5,
                actors: vec![ActorBeat {
                    id: "snow_white".to_string(),
                    role: "snow_white".to_string(),
                    start_pos: [640.0, 625.0],
                    end_pos: [640.0, 610.0],
                    z: 20.0,
                    scale: 1.15,
                    acting: Some(ActingPreset::AwakenSmile),
                    color_overrides: HashMap::new(),
                    time_offset: 0.0,
                }],
                dialogue: vec![DialogueCue {
                    speaker: "白雪公主".to_string(),
                    text: "「清晨的阳光……我终于醒来了！」".to_string(),
                    from: 1.2,
                    to: 4.2,
                }],
            },
            StoryboardShot {
                id: "s8_joyful_finale".to_string(),
                act: 3,
                title: "重逢与新章".to_string(),
                location: LocationKind::DawnGlade,
                custom_location: None,
                mood: Mood::JoyfulFinale,
                shot_type: ShotType::PullBackFinale,
                duration: 5.0,
                actors: shot8_actors,
                dialogue: vec![DialogueCue {
                    speaker: "尾声".to_string(),
                    text: "从此，森林恢复了歌声与欢笑。 — 剧终 —".to_string(),
                    from: 0.6,
                    to: 4.6,
                }],
            },
        ],
    }
}

fn blank_layer(id: impl Into<String>, dur: f32) -> Layer {
    Layer {
        id: id.into(),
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
        text: None,
        particles: None,
        clip_rect: None,
        anchor: Anchor::TopLeft,
        behaviors: Vec::new(),
        transform: Transform::default(),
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

fn shape_solid(d: &str, color: [u8; 4]) -> VectorShape {
    VectorShape {
        d: Some(d.to_string()),
        path_keyframes: Vec::new(),
        loop_mode: LoopMode::None,
        fill: Some(VectorFill::Solid {
            color: Animated::Static(color),
        }),
        stroke: None,
        deforms: Vec::new(),
    }
}

fn shape_grad(d: &str, start: [f32; 2], end: [f32; 2], stops: Vec<(f32, [u8; 4])>) -> VectorShape {
    let gs: Vec<GradientStop> = stops
        .into_iter()
        .map(|(offset, c)| GradientStop {
            offset,
            color: Animated::Static(c),
        })
        .collect();
    let cs = gs.first().map(|s| s.color.clone()).unwrap_or(Animated::Static([255, 255, 255, 255]));
    let ce = gs.last().map(|s| s.color.clone()).unwrap_or(Animated::Static([255, 255, 255, 255]));
    VectorShape {
        d: Some(d.to_string()),
        path_keyframes: Vec::new(),
        loop_mode: LoopMode::None,
        fill: Some(VectorFill::LinearGradient {
            start,
            end,
            color_start: cs,
            color_end: ce,
            stops: gs,
        }),
        stroke: None,
        deforms: Vec::new(),
    }
}

fn build_story_symbol_library() -> Vec<VectorSymbol> {
    // 1. Reusable Pine Tree Symbol
    let pine_tree = VectorSymbol {
        id: "pine_tree".to_string(),
        duration: 0.0,
        default_slots: std::collections::HashMap::new(),
            glyph_runs: Vec::new(),
parts: vec![
            SymbolPart {
                id: "trunk".to_string(),
                offset: [0.0, 0.0],
                shape: shape_solid("M -14,0 L 14,0 L 9,-85 L -9,-85 Z", [64, 42, 32, 255]),
            },
            SymbolPart {
                id: "canopy".to_string(),
                offset: [0.0, -65.0],
                shape: VectorShape {
                    deforms: vec![VectorDeform::WindFlow {
                        strength: 10.0,
                        speed: 1.4,
                        anchor_y: 0.0,
                        span: 165.0,
                    }],
                    ..shape_grad(
                        "M -84,0 C -48,-46 -26,-92 0,-164 C 26,-92 48,-46 84,0 C 40,14 -40,14 -84,0 Z",
                        [0.0, -165.0],
                        [0.0, 14.0],
                        vec![(0.0, [48, 128, 92, 255]), (1.0, [18, 56, 52, 255])],
                    )
                },
            },
        ],
        layers: Vec::new(),
    };

    // 2. Flash MovieClip: Walking Dwarf (0.9s independent nested walking loop!)
    let mut boot_l = blank_layer("boot_l", 0.9);
    boot_l.vector_shape = Some(shape_solid(
        "M -12,0 C -14,-10 10,-10 12,0 C 6,4 -6,4 -12,0 Z",
        [52, 32, 20, 255],
    ));
    boot_l.transform.position = Animated::Keyframes(Keyframes {
        keyframes: vec![
            Keyframe::with_easing(0.0, [-12.0, 0.0], Easing::EaseInOut),
            Keyframe::with_easing(0.45, [10.0, -8.0], Easing::EaseInOut),
            Keyframe::with_easing(0.9, [-12.0, 0.0], Easing::EaseInOut),
        ],
    });

    let mut boot_r = blank_layer("boot_r", 0.9);
    boot_r.vector_shape = Some(shape_solid(
        "M -12,0 C -14,-10 10,-10 12,0 C 6,4 -6,4 -12,0 Z",
        [38, 22, 14, 255],
    ));
    boot_r.transform.position = Animated::Keyframes(Keyframes {
        keyframes: vec![
            Keyframe::with_easing(0.0, [10.0, -8.0], Easing::EaseInOut),
            Keyframe::with_easing(0.45, [-12.0, 0.0], Easing::EaseInOut),
            Keyframe::with_easing(0.9, [10.0, -8.0], Easing::EaseInOut),
        ],
    });

    let mut body_bob = blank_layer("body_bob", 0.9);
    body_bob.transform.position = Animated::Keyframes(Keyframes {
        keyframes: vec![
            Keyframe::with_easing(0.0, [0.0, 0.0], Easing::EaseInOut),
            Keyframe::with_easing(0.225, [0.0, -7.0], Easing::EaseInOut),
            Keyframe::with_easing(0.45, [0.0, 0.0], Easing::EaseInOut),
            Keyframe::with_easing(0.675, [0.0, -7.0], Easing::EaseInOut),
            Keyframe::with_easing(0.9, [0.0, 0.0], Easing::EaseInOut),
        ],
    });
    body_bob.transform.rotation = Animated::Keyframes(Keyframes {
        keyframes: vec![
            Keyframe::with_easing(0.0, -4.0, Easing::EaseInOut),
            Keyframe::with_easing(0.45, 4.0, Easing::EaseInOut),
            Keyframe::with_easing(0.9, -4.0, Easing::EaseInOut),
        ],
    });

    let mut tunic = blank_layer("tunic", 0.9);
    tunic.parent = Some("body_bob".to_string());
    tunic.vector_shape = Some(shape_grad(
        "M -26,-8 C -32,-34 -24,-62 -14,-72 L 14,-72 C 24,-62 32,-34 26,-8 C 12,-2 -12,-2 -26,-8 Z",
        [0.0, -72.0],
        [0.0, -4.0],
        vec![(0.0, [182, 88, 54, 255]), (1.0, [112, 46, 28, 255])],
    ));

    let mut belt = blank_layer("belt", 0.9);
    belt.parent = Some("body_bob".to_string());
    belt.vector_shape = Some(shape_solid("M -27,-36 L 27,-36 L 26,-28 L -26,-28 Z", [42, 28, 20, 255]));

    let mut buckle = blank_layer("buckle", 0.9);
    buckle.parent = Some("body_bob".to_string());
    buckle.vector_shape = Some(shape_solid("M -6,-37 L 6,-37 L 6,-27 L -6,-27 Z", [248, 204, 76, 255]));

    let mut face = blank_layer("face", 0.9);
    face.parent = Some("body_bob".to_string());
    face.vector_shape = Some(shape_solid(
        "M -18,-84 C -18,-102 18,-102 18,-84 C 18,-68 -18,-68 -18,-84 Z",
        [252, 212, 184, 255],
    ));

    let mut d_eyes = blank_layer("eyes", 0.9);
    d_eyes.parent = Some("body_bob".to_string());
    d_eyes.vector_shape = Some(shape_solid(
        "M -9,-88 C -9,-91 -4,-91 -4,-88 C -4,-85 -9,-85 -9,-88 Z M 4,-88 C 4,-91 9,-91 9,-88 C 9,-85 4,-85 4,-88 Z",
        [34, 26, 36, 255],
    ));

    let mut d_nose = blank_layer("nose", 0.9);
    d_nose.parent = Some("body_bob".to_string());
    d_nose.vector_shape = Some(shape_solid(
        "M -6,-82 C -6,-87 6,-87 6,-82 C 6,-77 -6,-77 -6,-82 Z",
        [238, 144, 126, 255],
    ));

    let mut beard = blank_layer("beard", 0.9);
    beard.parent = Some("body_bob".to_string());
    beard.vector_shape = Some(shape_grad(
        "M -20,-80 C -24,-62 -16,-44 0,-38 C 16,-44 24,-62 20,-80 C 10,-72 -10,-72 -20,-80 Z",
        [0.0, -80.0],
        [0.0, -38.0],
        vec![(0.0, [252, 248, 240, 255]), (1.0, [210, 204, 198, 255])],
    ));

    let mut hat = blank_layer("hat", 0.9);
    hat.parent = Some("body_bob".to_string());
    hat.vector_shape = Some(shape_grad(
        "M -22,-92 C -24,-110 -12,-138 12,-150 C 18,-128 26,-108 22,-92 C 8,-87 -8,-87 -22,-92 Z",
        [8.0, -150.0],
        [0.0, -88.0],
        vec![(0.0, [218, 66, 62, 255]), (1.0, [134, 28, 32, 255])],
    ));
    hat.transform.rotation = Animated::Keyframes(Keyframes {
        keyframes: vec![
            Keyframe::with_easing(0.0, -5.0, Easing::EaseInOut),
            Keyframe::with_easing(0.45, 7.0, Easing::EaseInOut),
            Keyframe::with_easing(0.9, -5.0, Easing::EaseInOut),
        ],
    });

    let walking_dwarf = VectorSymbol {
        id: "walking_dwarf".to_string(),
        duration: 0.9,
        default_slots: std::collections::HashMap::new(),
            glyph_runs: Vec::new(),
parts: Vec::new(),
        layers: vec![boot_l, boot_r, body_bob, tunic, belt, buckle, face, d_eyes, d_nose, beard, hat],
    };

    // 3. Graphic Symbol: Expression Mouth Frame Picker
    let mut mouth = blank_layer("mouth_shape", 1.0);
    mouth.vector_shape = Some(VectorShape {
        d: None,
        path_keyframes: vec![
            VectorPathKeyframe {
                time: 0.0,
                d: Some("M -8,0 C -3,6 3,6 8,0 C 3,2 -3,2 -8,0 Z".to_string()),
                path: None,
                easing: Easing::Step,
            },
            VectorPathKeyframe {
                time: 0.5,
                d: Some("M -6,-2 C -6,-7 6,-7 6,-2 C 6,6 -6,6 -6,-2 Z".to_string()),
                path: None,
                easing: Easing::Step,
            },
            VectorPathKeyframe {
                time: 1.0,
                d: Some("M -10,-1 C -4,9 4,9 10,-1 C 4,1 -4,1 -10,-1 Z".to_string()),
                path: None,
                easing: Easing::Step,
            },
        ],
        loop_mode: LoopMode::None,
        fill: Some(VectorFill::Solid {
            color: Animated::Static([214, 54, 72, 255]),
        }),
        stroke: None,
        deforms: Vec::new(),
    });
    let sw_mouth_frames = VectorSymbol {
        id: "sw_mouth_frames".to_string(),
        duration: 1.0,
        default_slots: std::collections::HashMap::new(),
            glyph_runs: Vec::new(),
parts: Vec::new(),
        layers: vec![mouth],
    };

    let _ = EvaluatedGradientStop { offset: 0.0, color: [0; 4] };
    vec![pine_tree, walking_dwarf, sw_mouth_frames]
}

fn mood_bg_color(mood: Mood) -> [u8; 4] {
    match mood {
        Mood::RoyalTwilight => [20, 14, 44, 255],
        Mood::JealousCrimson => [42, 10, 24, 255],
        Mood::StormPanic => [10, 16, 36, 255],
        Mood::WarmHearth => [32, 34, 68, 255],
        Mood::PoisonEerie => [18, 8, 22, 255],
        Mood::MoonlitGrief => [12, 18, 44, 255],
        Mood::DawnAwakening => [36, 32, 74, 255],
        Mood::JoyfulFinale => [42, 76, 138, 255],
    }
}

fn mood_sky_stops(mood: Mood) -> Vec<(f32, [u8; 4])> {
    match mood {
        Mood::RoyalTwilight => vec![
            (0.0, [14, 10, 38, 255]),
            (0.5, [48, 24, 86, 255]),
            (1.0, [96, 46, 118, 255]),
        ],
        Mood::JealousCrimson => vec![
            (0.0, [22, 6, 18, 255]),
            (0.55, [96, 18, 38, 255]),
            (1.0, [168, 34, 48, 255]),
        ],
        Mood::StormPanic => vec![
            (0.0, [8, 12, 28, 255]),
            (0.5, [18, 34, 64, 255]),
            (1.0, [42, 68, 98, 255]),
        ],
        Mood::WarmHearth => vec![
            (0.0, [26, 28, 66, 255]),
            (0.55, [86, 62, 118, 255]),
            (1.0, [238, 162, 116, 255]),
        ],
        Mood::PoisonEerie => vec![
            (0.0, [12, 6, 18, 255]),
            (0.5, [54, 14, 34, 255]),
            (1.0, [18, 36, 28, 255]),
        ],
        Mood::MoonlitGrief => vec![
            (0.0, [10, 14, 38, 255]),
            (0.55, [28, 42, 88, 255]),
            (1.0, [68, 86, 132, 255]),
        ],
        Mood::DawnAwakening => vec![
            (0.0, [34, 36, 92, 255]),
            (0.48, [132, 76, 142, 255]),
            (0.82, [242, 148, 126, 255]),
            (1.0, [255, 224, 152, 255]),
        ],
        Mood::JoyfulFinale => vec![
            (0.0, [36, 92, 174, 255]),
            (0.52, [108, 178, 224, 255]),
            (1.0, [255, 234, 168, 255]),
        ],
    }
}

fn append_location_layers(layers: &mut Vec<Layer>, loc: LocationKind, mood: Mood, dur: f32) {
    // 1. Far Sky Plane (z = -500)
    let mut sky = blank_layer("set_sky", dur);
    sky.vector_shape = Some(shape_grad(
        "M -800,-500 L 2080,-500 L 2080,1000 L -800,1000 Z",
        [640.0, -150.0],
        [640.0, 620.0],
        mood_sky_stops(mood),
    ));
    sky.transform.z = Animated::Static(-500.0);
    layers.push(sky);

    match loc {
        LocationKind::CastleMirrorHall => {
            // Gothic Castle Arched Pillars (compound paths with hollow windows!)
            let mut pillars = blank_layer("castle_arches", dur);
            pillars.vector_shape = Some(shape_grad(
                "M -400,-200 L 1680,-200 L 1680,760 L -400,760 Z M 80,60 C 80,-40 240,-40 240,60 L 240,420 L 80,420 Z M 1040,60 C 1040,-40 1200,-40 1200,60 L 1200,420 L 1040,420 Z",
                [640.0, -100.0],
                [640.0, 720.0],
                vec![(0.0, [34, 24, 58, 255]), (1.0, [18, 12, 34, 255])],
            ));
            pillars.transform.z = Animated::Static(-220.0);
            layers.push(pillars);

            let mut floor = blank_layer("castle_floor", dur);
            floor.vector_shape = Some(shape_grad(
                "M -600,560 L 1880,560 L 1880,920 L -600,920 Z",
                [640.0, 560.0],
                [640.0, 820.0],
                vec![(0.0, [58, 36, 78, 255]), (1.0, [22, 14, 38, 255])],
            ));
            floor.transform.z = Animated::Static(-60.0);
            layers.push(floor);
        }
        LocationKind::DarkForest => {
            // Eerie moon + jagged mountain silhouette + dense dark pine forest
            let mut moon = blank_layer("forest_moon", dur);
            moon.vector_shape = Some(shape_solid(
                "M -54,0 C -54,-30 -30,-54 0,-54 C 30,-54 54,-30 54,0 C 54,30 30,54 0,54 C -30,54 -54,30 -54,0 Z",
                [238, 244, 255, 255],
            ));
            moon.filters.push(LayerFilter::Glow {
                blur: 28.0,
                color: Animated::Static([168, 206, 255, 165]),
                strength: 1.2,
            });
            moon.transform.position = Animated::Static([960.0, 145.0]);
            moon.transform.z = Animated::Static(-440.0);
            layers.push(moon);

            let mut mt = blank_layer("dark_mountains", dur);
            mt.vector_shape = Some(shape_solid(
                "M -700,540 L -250,240 L 120,380 L 480,180 L 820,340 L 1220,160 L 1750,420 L 1750,900 L -700,900 Z",
                [22, 30, 58, 255],
            ));
            mt.transform.z = Animated::Static(-320.0);
            layers.push(mt);

            for (i, &(x, sc, z)) in [
                (80.0, 1.2, -210.0),
                (290.0, 1.0, -240.0),
                (540.0, 1.15, -190.0),
                (820.0, 0.95, -230.0),
                (1080.0, 1.25, -180.0),
                (1280.0, 1.1, -200.0),
            ]
            .iter()
            .enumerate()
            {
                let mut tr = blank_layer(format!("dark_tree_{i}"), dur);
                let mut ov = HashMap::new();
                ov.insert("canopy".to_string(), [20, 44, 54, 255]);
                tr.symbol_instance = Some(SymbolInstance {
                    symbol: "pine_tree".to_string(),
                    color_overrides: ov,
                    play_mode: SymbolPlayMode::Loop,
                    time_offset: i as f32 * 0.2,
                    speed: 1.0,
                    frame_time: None,
                    slots: std::collections::HashMap::new(),
                });
                tr.transform.position = Animated::Static([x, 575.0]);
                tr.transform.scale = Animated::Static([sc, sc]);
                tr.transform.z = Animated::Static(z);
                layers.push(tr);
            }

            let mut ground = blank_layer("dark_ground", dur);
            ground.vector_shape = Some(shape_grad(
                "M -600,550 C 120,510 560,555 1040,520 C 1380,495 1620,530 1900,550 L 1900,920 L -600,920 Z",
                [640.0, 510.0],
                [640.0, 780.0],
                vec![(0.0, [26, 62, 56, 255]), (1.0, [10, 28, 30, 255])],
            ));
            ground.transform.z = Animated::Static(-60.0);
            layers.push(ground);
        }
        LocationKind::CottageMeadow | LocationKind::DawnGlade => {
            // Sun/Moon + Rolling Hills + Cozy Cottage (with chimney smoke!) + Trees
            let mut sun = blank_layer("celestial_orb", dur);
            let is_dawn = loc == LocationKind::DawnGlade;
            sun.vector_shape = Some(shape_solid(
                "M -58,0 C -58,-32 -32,-58 0,-58 C 32,-58 58,-32 58,0 C 58,32 32,58 0,58 C -32,58 -58,32 -58,0 Z",
                if is_dawn { [255, 246, 192, 255] } else { [255, 250, 224, 255] },
            ));
            sun.filters.push(LayerFilter::Glow {
                blur: 32.0,
                color: Animated::Static(if is_dawn {
                    [255, 214, 128, 185]
                } else {
                    [255, 236, 168, 165]
                }),
                strength: 1.3,
            });
            sun.transform.position = Animated::Static([if is_dawn { 640.0 } else { 980.0 }, 155.0]);
            sun.transform.z = Animated::Static(-450.0);
            layers.push(sun);

            let mut hills = blank_layer("far_hills", dur);
            hills.vector_shape = Some(shape_grad(
                "M -700,500 C -180,320 260,390 640,290 C 980,205 1380,350 1980,280 L 1980,900 L -700,900 Z",
                [640.0, 220.0],
                [640.0, 560.0],
                if is_dawn {
                    vec![(0.0, [94, 118, 156, 255]), (1.0, [54, 88, 112, 255])]
                } else {
                    vec![(0.0, [68, 72, 126, 255]), (1.0, [36, 46, 86, 255])]
                },
            ));
            hills.transform.z = Animated::Static(-320.0);
            layers.push(hills);

            for (i, &(x, sc, z)) in [(65.0, 1.05, -200.0), (410.0, 0.85, -220.0), (1120.0, 1.1, -195.0)]
                .iter()
                .enumerate()
            {
                let mut tr = blank_layer(format!("meadow_tree_{i}"), dur);
                tr.symbol_instance = Some(SymbolInstance {
                    symbol: "pine_tree".to_string(),
                    color_overrides: HashMap::new(),
                    play_mode: SymbolPlayMode::Loop,
                    time_offset: 0.0,
                    speed: 1.0,
                    frame_time: None,
                    slots: std::collections::HashMap::new(),
                });
                tr.transform.position = Animated::Static([x, 540.0]);
                tr.transform.scale = Animated::Static([sc, sc]);
                tr.transform.z = Animated::Static(z);
                layers.push(tr);
            }

            if loc == LocationKind::CottageMeadow {
                // Storybook Cottage with tapered chimney smoke & warm glowing window
                let mut smoke = blank_layer("cottage_smoke", dur);
                smoke.vector_shape = Some(VectorShape {
                    d: Some("M 0,0 C -18,-36 22,-74 -10,-118 C -30,-152 14,-186 -4,-220".to_string()),
                    path_keyframes: Vec::new(),
                    loop_mode: LoopMode::None,
                    fill: None,
                    stroke: Some(VectorStroke {
                        color: Animated::Static([246, 242, 255, 165]),
                        width: Animated::Static(16.0),
                        trim_start: Animated::Static(0.0),
                        trim_end: Animated::Static(1.0),
                        trim_offset: Animated::Static(0.0),
                        taper_start: 0.35,
                        taper_end: 0.45,
                    }),
                    deforms: vec![VectorDeform::WindFlow {
                        strength: 22.0,
                        speed: 1.4,
                        anchor_y: 0.0,
                        span: 220.0,
                    }],
                });
                smoke.transform.position = Animated::Static([288.0, 325.0]);
                smoke.transform.z = Animated::Static(-135.0);
                layers.push(smoke);

                let mut wall = blank_layer("cottage_wall", dur);
                wall.vector_shape = Some(shape_grad(
                    "M -112,0 L 112,0 L 104,-108 L -104,-108 Z",
                    [0.0, -108.0],
                    [0.0, 0.0],
                    vec![(0.0, [246, 224, 186, 255]), (1.0, [202, 168, 128, 255])],
                ));
                wall.transform.position = Animated::Static([220.0, 526.0]);
                wall.transform.z = Animated::Static(-130.0);
                layers.push(wall);

                let mut roof = blank_layer("cottage_roof", dur);
                roof.vector_shape = Some(shape_grad(
                    "M -138,-96 C -76,-150 -32,-186 0,-200 C 32,-186 76,-150 138,-96 C 68,-110 -68,-110 -138,-96 Z",
                    [0.0, -200.0],
                    [0.0, -90.0],
                    vec![(0.0, [192, 96, 58, 255]), (1.0, [114, 48, 34, 255])],
                ));
                roof.transform.position = Animated::Static([220.0, 526.0]);
                roof.transform.z = Animated::Static(-128.0);
                layers.push(roof);

                let mut win = blank_layer("cottage_window", dur);
                win.vector_shape = Some(shape_solid(
                    "M -22,0 C -22,-28 22,-28 22,0 L 22,22 L -22,22 Z",
                    [255, 232, 134, 255],
                ));
                win.filters.push(LayerFilter::Glow {
                    blur: 14.0,
                    color: Animated::Static([255, 212, 98, 175]),
                    strength: 1.2,
                });
                win.transform.position = Animated::Static([260.0, 465.0]);
                win.transform.z = Animated::Static(-126.0);
                layers.push(win);
            }

            // Meadow floor
            let mut meadow = blank_layer("meadow_ground", dur);
            meadow.vector_shape = Some(shape_grad(
                "M -600,535 C 120,480 540,530 960,490 C 1260,468 1560,505 1900,535 L 1900,920 L -600,920 Z",
                [640.0, 475.0],
                [640.0, 760.0],
                if is_dawn {
                    vec![
                        (0.0, [94, 178, 102, 255]),
                        (0.55, [52, 126, 76, 255]),
                        (1.0, [24, 68, 48, 255]),
                    ]
                } else {
                    vec![
                        (0.0, [74, 152, 92, 255]),
                        (0.55, [40, 102, 68, 255]),
                        (1.0, [18, 52, 42, 255]),
                    ]
                },
            ));
            meadow.transform.z = Animated::Static(-60.0);
            layers.push(meadow);

            if is_dawn {
                // Magic sparkles weaving along Bézier follow_path curves!
                for (i, d_path) in [
                    "M 180,440 C 420,260 660,420 960,260 C 1080,200 1160,320 1200,240",
                    "M 1100,460 C 860,290 620,440 340,280 C 220,220 140,340 100,260",
                ]
                .iter()
                .enumerate()
                {
                    let mut sp = blank_layer(format!("dawn_sparkle_{i}"), dur);
                    sp.follow_path = Some(FollowPath {
                        d: Some((*d_path).to_string()),
                        path: None,
                        progress: Animated::Keyframes(Keyframes {
                            keyframes: vec![
                                Keyframe::with_easing(0.0, 0.0, Easing::EaseInOut),
                                Keyframe::with_easing(dur, 1.0, Easing::EaseInOut),
                            ],
                        }),
                        orient_to_path: true,
                    });
                    sp.vector_shape = Some(shape_solid(
                        "M -14,0 C -4,-3 -3,-4 0,-14 C 3,-4 4,-3 14,0 C 4,3 3,4 0,14 C -3,4 -4,3 -14,0 Z",
                        [255, 248, 168, 255],
                    ));
                    sp.filters.push(LayerFilter::Glow {
                        blur: 10.0,
                        color: Animated::Static([255, 236, 134, 180]),
                        strength: 1.1,
                    });
                    sp.blend_mode = BlendMode::Add;
                    sp.transform.z = Animated::Static(35.0);
                    layers.push(sp);
                }
            }
        }
        LocationKind::PoisonShadow => {
            // Dramatic radial spotlight behind the poison apple
            let mut halo = blank_layer("poison_halo", dur);
            halo.vector_shape = Some(VectorShape {
                d: Some("M -260,0 C -260,-144 -144,-260 0,-260 C 144,-260 260,-144 260,0 C 260,144 144,260 0,260 C -144,260 -260,144 -260,0 Z".to_string()),
                path_keyframes: Vec::new(),
                loop_mode: LoopMode::None,
                fill: Some(VectorFill::RadialGradient {
                    center: [0.0, 0.0],
                    radius: 260.0,
                    color_inner: Animated::Static([192, 24, 52, 165]),
                    color_outer: Animated::Static([18, 6, 22, 0]),
                    stops: Vec::new(),
                }),
                stroke: None,
                deforms: Vec::new(),
            });
            halo.transform.position = Animated::Static([640.0, 360.0]);
            halo.transform.z = Animated::Static(-120.0);
            layers.push(halo);
        }
    }
}

/// Composition Safe-Zone Critic: keeps characters cleanly above the bottom subtitle band (`y = 636..694`),
/// accounting for camera `CloseUp` / `ExtremeCloseUp` zoom!
fn enforce_subtitle_safe_zone(actor: &ActorBeat, has_dialogue: bool, shot_type: ShotType) -> ActorBeat {
    let mut out = actor.clone();
    if !has_dialogue {
        return out;
    }
    let mut max_y: f32 = if actor.acting == Some(ActingPreset::CollapseSleep) {
        540.0
    } else if actor.role == "glass_coffin" || actor.role == "snow_white_sleeping" {
        588.0
    } else if actor.role == "apple" || actor.role == "iron_shoes" {
        572.0
    } else {
        578.0
    };
    if matches!(shot_type, ShotType::CloseUp | ShotType::ExtremeCloseUp) {
        max_y = max_y.min(548.0);
    }
    if out.start_pos[1] > max_y {
        out.start_pos[1] = max_y;
    }
    if out.end_pos[1] > max_y {
        out.end_pos[1] = max_y;
    }
    out
}

fn append_actor_layers(
    layers: &mut Vec<Layer>,
    actor: &ActorBeat,
    dur: f32,
    has_dialogue: bool,
    custom_symbol_ids: &[String],
) {
    let pos_anim = if actor.start_pos == actor.end_pos {
        Animated::Static(actor.start_pos)
    } else {
        Animated::Keyframes(Keyframes {
            keyframes: vec![
                Keyframe::with_easing(0.0, actor.start_pos, Easing::EaseInOut),
                Keyframe::with_easing(dur, actor.end_pos, Easing::EaseInOut),
            ],
        })
    };

    // P1: Pluggable custom MovieClip/Graphic Symbol takes priority over built-in roles!
    if custom_symbol_ids.iter().any(|id| id == &actor.role) {
        let mut l = blank_layer(&actor.id, dur);
        l.symbol_instance = Some(SymbolInstance {
            symbol: actor.role.clone(),
            color_overrides: actor.color_overrides.clone(),
            play_mode: SymbolPlayMode::Loop,
            time_offset: actor.time_offset,
            speed: 1.0,
            frame_time: None,
            slots: std::collections::HashMap::new(),
        });
        l.filters.push(LayerFilter::DropShadow {
            offset: [6.0, 8.0],
            blur: 8.0,
            color: Animated::Static([10, 14, 24, 115]),
        });
        l.transform.position = pos_anim;
        l.transform.scale = Animated::Static([actor.scale, actor.scale]);
        l.transform.z = Animated::Static(actor.z);
        layers.push(l);
        return;
    }

    match actor.role.as_str() {
        "dwarf" => {
            let mut l = blank_layer(&actor.id, dur);
            let is_walking = actor.acting == Some(ActingPreset::WalkParade);
            l.symbol_instance = Some(SymbolInstance {
                symbol: "walking_dwarf".to_string(),
                color_overrides: actor.color_overrides.clone(),
                play_mode: if is_walking {
                    SymbolPlayMode::Loop
                } else {
                    SymbolPlayMode::SingleFrame
                },
                time_offset: actor.time_offset,
                speed: 1.0,
                slots: HashMap::new(),
                frame_time: if is_walking {
                    None
                } else {
                    Some(Animated::Static(0.0))
                },
            });
            l.filters.push(LayerFilter::DropShadow {
                offset: [6.0, 8.0],
                blur: 6.0,
                color: Animated::Static([10, 18, 16, 115]),
            });
            l.transform.position = pos_anim;
            l.transform.scale = Animated::Static([actor.scale, actor.scale]);
            l.transform.z = Animated::Static(actor.z);
            layers.push(l);
        }
        "magic_mirror" => {
            let rot_y = Animated::Keyframes(Keyframes {
                keyframes: vec![
                    Keyframe::with_easing(0.0, -24.0, Easing::EaseInOut),
                    Keyframe::with_easing(dur * 0.5, 22.0, Easing::EaseInOut),
                    Keyframe::with_easing(dur, -18.0, Easing::EaseInOut),
                ],
            });
            let mask_id = format!("{}_mask", actor.id);
            let mut mask = blank_layer(&mask_id, dur);
            mask.is_mask = true;
            mask.vector_shape = Some(VectorShape {
                d: Some("M -84,0 C -84,-108 84,-108 84,0 C 84,108 -84,108 -84,0 Z".to_string()),
                path_keyframes: Vec::new(),
                loop_mode: LoopMode::None,
                fill: None,
                stroke: None,
                deforms: Vec::new(),
            });
            mask.transform.position = pos_anim.clone();
            mask.transform.scale = Animated::Static([actor.scale, actor.scale]);
            mask.transform.z = Animated::Static(actor.z);
            mask.transform.rotation_y = rot_y.clone();
            layers.push(mask);

            let mut bg = blank_layer(format!("{}_bg", actor.id), dur);
            bg.masked_by = Some(mask_id.clone());
            bg.vector_shape = Some(shape_grad(
                "M -110,-130 L 110,-130 L 110,130 L -110,130 Z",
                [0.0, -110.0],
                [0.0, 110.0],
                vec![
                    (0.0, [24, 16, 78, 255]),
                    (0.5, [92, 46, 168, 255]),
                    (1.0, [32, 148, 186, 255]),
                ],
            ));
            bg.transform.position = pos_anim.clone();
            bg.transform.scale = Animated::Static([actor.scale, actor.scale]);
            bg.transform.z = Animated::Static(actor.z);
            bg.transform.rotation_y = rot_y.clone();
            layers.push(bg);

            let mut spirit = blank_layer(format!("{}_spirit", actor.id), dur);
            spirit.masked_by = Some(mask_id);
            spirit.vector_shape = Some(shape_solid(
                "M -38,0 C -10,-8 -8,-10 0,-38 C 8,-10 10,-8 38,0 C 10,8 8,10 0,38 C -8,10 -10,8 -38,0 Z",
                [255, 246, 168, 235],
            ));
            spirit.transform.position = pos_anim.clone();
            spirit.transform.scale = Animated::Static([actor.scale, actor.scale]);
            spirit.transform.z = Animated::Static(actor.z);
            spirit.transform.rotation = Animated::Keyframes(Keyframes {
                keyframes: vec![Keyframe::new(0.0, 0.0), Keyframe::new(dur, 180.0)],
            });
            spirit.transform.rotation_y = rot_y.clone();
            layers.push(spirit);

            let mut frame = blank_layer(format!("{}_frame", actor.id), dur);
            frame.vector_shape = Some(shape_grad(
                "M -104,0 C -104,-132 104,-132 104,0 C 104,132 -104,132 -104,0 Z M -82,0 C -82,-104 82,-104 82,0 C 82,104 -82,104 -82,0 Z",
                [-90.0, -110.0],
                [90.0, 110.0],
                vec![
                    (0.0, [255, 238, 148, 255]),
                    (0.5, [216, 162, 48, 255]),
                    (1.0, [126, 80, 20, 255]),
                ],
            ));
            frame.filters.push(LayerFilter::Glow {
                blur: 14.0,
                color: Animated::Static([255, 224, 112, 165]),
                strength: 1.15,
            });
            frame.transform.position = pos_anim;
            frame.transform.scale = Animated::Static([actor.scale, actor.scale]);
            frame.transform.z = Animated::Static(actor.z);
            frame.transform.rotation_y = rot_y;
            layers.push(frame);
        }
        "queen" => {
            let root_id = format!("{}_root", actor.id);
            let mut root = blank_layer(&root_id, dur);
            root.transform.position = pos_anim;
            root.transform.scale = Animated::Static([actor.scale, actor.scale]);
            root.transform.z = Animated::Static(actor.z);
            layers.push(root);

            let mut cloak = blank_layer(format!("{}_cloak", actor.id), dur);
            cloak.parent = Some(root_id.clone());
            cloak.vector_shape = Some(VectorShape {
                deforms: vec![VectorDeform::WindFlow {
                    strength: 14.0,
                    speed: 1.6,
                    anchor_y: -210.0,
                    span: 220.0,
                }],
                ..shape_grad(
                    "M -28,-210 C -62,-130 -86,-52 -96,12 C -30,24 30,24 96,12 C 86,-52 62,-130 28,-210 Z",
                    [0.0, -210.0],
                    [0.0, 20.0],
                    vec![(0.0, [76, 22, 112, 255]), (1.0, [24, 10, 42, 255])],
                )
            });
            layers.push(cloak);

            let mut collar = blank_layer(format!("{}_collar", actor.id), dur);
            collar.parent = Some(root_id.clone());
            collar.vector_shape = Some(shape_solid(
                "M -22,-206 L -54,-268 L -18,-238 L 18,-238 L 54,-268 L 22,-206 Z",
                [238, 232, 248, 255],
            ));
            layers.push(collar);

            let mut cowl = blank_layer(format!("{}_cowl", actor.id), dur);
            cowl.parent = Some(root_id.clone());
            cowl.vector_shape = Some(shape_solid(
                "M -28,-228 C -30,-264 30,-264 28,-228 C 28,-198 -28,-198 -28,-228 Z",
                [18, 14, 28, 255],
            ));
            layers.push(cowl);

            let mut face = blank_layer(format!("{}_face", actor.id), dur);
            face.parent = Some(root_id.clone());
            face.vector_shape = Some(shape_solid(
                "M -20,-234 C -20,-256 20,-256 20,-234 C 20,-206 -20,-206 -20,-234 Z",
                [248, 230, 224, 255],
            ));
            layers.push(face);

            // Queen's piercing emerald eyes, arched villain eyebrows & crimson lips
            let mut q_eyes = blank_layer(format!("{}_eyes", actor.id), dur);
            q_eyes.parent = Some(root_id.clone());
            q_eyes.vector_shape = Some(shape_solid(
                "M -13,-236 C -10,-240 -5,-240 -3,-236 C -5,-233 -10,-233 -13,-236 Z M 3,-236 C 5,-240 10,-240 13,-236 C 10,-233 5,-233 3,-236 Z",
                [46, 168, 112, 255],
            ));
            layers.push(q_eyes);

            let mut q_brows = blank_layer(format!("{}_brows", actor.id), dur);
            q_brows.parent = Some(root_id.clone());
            q_brows.vector_shape = Some(VectorShape {
                d: Some("M -15,-244 L -3,-240 M 3,-240 L 15,-244".to_string()),
                path_keyframes: Vec::new(),
                loop_mode: LoopMode::None,
                fill: None,
                stroke: Some(VectorStroke {
                    color: Animated::Static([32, 18, 38, 255]),
                    width: Animated::Static(2.6),
                    trim_start: Animated::Static(0.0),
                    trim_end: Animated::Static(1.0),
                    trim_offset: Animated::Static(0.0),
                    taper_start: 0.25,
                    taper_end: 0.25,
                }),
                deforms: Vec::new(),
            });
            layers.push(q_brows);

            let mut q_lips = blank_layer(format!("{}_lips", actor.id), dur);
            q_lips.parent = Some(root_id.clone());
            q_lips.vector_shape = Some(shape_solid(
                "M -7,-218 C -3,-221 3,-221 7,-218 C 3,-214 -3,-214 -7,-218 Z",
                [186, 24, 52, 255],
            ));
            layers.push(q_lips);

            let mut crown = blank_layer(format!("{}_crown", actor.id), dur);
            crown.parent = Some(root_id.clone());
            crown.vector_shape = Some(shape_grad(
                "M -24,-256 L -28,-292 L -10,-272 L 0,-302 L 10,-272 L 28,-292 L 24,-256 Z",
                [0.0, -302.0],
                [0.0, -256.0],
                vec![(0.0, [255, 236, 134, 255]), (1.0, [196, 138, 32, 255])],
            ));
            crown.filters.push(LayerFilter::Glow {
                blur: 10.0,
                color: Animated::Static([255, 224, 112, 155]),
                strength: 1.0,
            });
            layers.push(crown);

            let mut ruby = blank_layer(format!("{}_ruby", actor.id), dur);
            ruby.parent = Some(root_id);
            ruby.vector_shape = Some(shape_solid(
                "M 0,-278 L -5,-270 L 0,-262 L 5,-270 Z",
                [238, 32, 68, 255],
            ));
            layers.push(ruby);
        }
        "apple" => {
            let root_id = format!("{}_root", actor.id);
            let mut root = blank_layer(&root_id, dur);
            root.transform.position = pos_anim;
            root.transform.scale = Animated::Static([actor.scale, actor.scale]);
            root.transform.z = Animated::Static(actor.z);
            if actor.acting == Some(ActingPreset::OfferApple) {
                root.transform.rotation_y = Animated::Keyframes(Keyframes {
                    keyframes: vec![
                        Keyframe::with_easing(0.0, -22.0, Easing::EaseInOut),
                        Keyframe::with_easing(dur, 22.0, Easing::EaseInOut),
                    ],
                });
            }
            layers.push(root);

            if actor.acting == Some(ActingPreset::OfferApple) {
                // Eerie green-purple poison vapor curling up from the apple!
                let mut wisp = blank_layer(format!("{}_wisp", actor.id), dur);
                wisp.parent = Some(root_id.clone());
                wisp.vector_shape = Some(VectorShape {
                    d: Some("M 0,-42 C -26,-78 28,-112 -12,-156 C -34,-184 18,-210 0,-236".to_string()),
                    path_keyframes: Vec::new(),
                    loop_mode: LoopMode::None,
                    fill: None,
                    stroke: Some(VectorStroke {
                        color: Animated::Static([134, 246, 148, 175]),
                        width: Animated::Static(14.0),
                        trim_start: Animated::Static(0.0),
                        trim_end: Animated::Static(1.0),
                        trim_offset: Animated::Static(0.0),
                        taper_start: 0.35,
                        taper_end: 0.45,
                    }),
                    deforms: vec![VectorDeform::WindFlow {
                        strength: 22.0,
                        speed: 1.8,
                        anchor_y: -42.0,
                        span: 195.0,
                    }],
                });
                wisp.filters.push(LayerFilter::Glow {
                    blur: 14.0,
                    color: Animated::Static([96, 232, 128, 165]),
                    strength: 1.1,
                });
                layers.push(wisp);
            }

            let mut apple = blank_layer(format!("{}_body", actor.id), dur);
            apple.parent = Some(root_id.clone());
            apple.vector_shape = Some(shape_grad(
                "M 0,-46 C -34,-54 -56,-22 -48,18 C -42,46 -18,62 0,54 C 18,62 42,46 48,18 C 56,-22 34,-54 0,-46 Z",
                [-20.0, -48.0],
                [24.0, 56.0],
                vec![
                    (0.0, [255, 118, 128, 255]),
                    (0.45, [218, 24, 42, 255]),
                    (1.0, [98, 8, 20, 255]),
                ],
            ));
            apple.filters.push(LayerFilter::Glow {
                blur: 24.0,
                color: Animated::Static([255, 42, 68, 195]),
                strength: 1.35,
            });
            layers.push(apple);

            // Glossy crescent specular highlight
            let mut sheen = blank_layer(format!("{}_sheen", actor.id), dur);
            sheen.parent = Some(root_id.clone());
            sheen.vector_shape = Some(shape_solid(
                "M -28,-24 C -36,-6 -34,12 -22,22 C -26,8 -26,-8 -18,-22 C -21,-26 -25,-26 -28,-24 Z",
                [255, 232, 236, 175],
            ));
            layers.push(sheen);

            // Curved woody stem
            let mut stem = blank_layer(format!("{}_stem", actor.id), dur);
            stem.parent = Some(root_id.clone());
            stem.vector_shape = Some(VectorShape {
                d: Some("M 0,-44 C 2,-58 8,-68 16,-74".to_string()),
                path_keyframes: Vec::new(),
                loop_mode: LoopMode::None,
                fill: None,
                stroke: Some(VectorStroke {
                    color: Animated::Static([98, 62, 34, 255]),
                    width: Animated::Static(6.0),
                    trim_start: Animated::Static(0.0),
                    trim_end: Animated::Static(1.0),
                    trim_offset: Animated::Static(0.0),
                    taper_start: 0.1,
                    taper_end: 0.3,
                }),
                deforms: Vec::new(),
            });
            layers.push(stem);

            // Emerald leaf
            let mut leaf = blank_layer(format!("{}_leaf", actor.id), dur);
            leaf.parent = Some(root_id);
            leaf.vector_shape = Some(shape_grad(
                "M 6,-62 C 22,-76 42,-70 46,-54 C 30,-48 16,-50 6,-62 Z",
                [6.0, -72.0],
                [46.0, -52.0],
                vec![(0.0, [94, 198, 92, 255]), (1.0, [36, 114, 52, 255])],
            ));
            layers.push(leaf);
        }
        _ => {
            // Heroine: Snow White (pure vector rig + wind-deforming skirt/cape + Graphic mouth frame picker!)
            let root_id = format!("{}_root", actor.id);
            let mut root = blank_layer(&root_id, dur);
            root.transform.position = pos_anim;
            root.transform.scale = Animated::Static([actor.scale, actor.scale]);
            root.transform.z = Animated::Static(actor.z);
            if actor.acting == Some(ActingPreset::CollapseSleep) {
                root.transform.rotation = Animated::Keyframes(Keyframes {
                    keyframes: vec![
                        Keyframe::with_easing(0.0, 0.0, Easing::EaseIn),
                        Keyframe::with_easing(dur * 0.45, -48.0, Easing::EaseOut),
                        Keyframe::new(dur, -48.0),
                    ],
                });
            } else if actor.acting == Some(ActingPreset::FleeRight) {
                root.transform.rotation = Animated::Keyframes(Keyframes {
                    keyframes: vec![
                        Keyframe::with_easing(0.0, 9.0, Easing::EaseInOut),
                        Keyframe::with_easing(dur * 0.5, 14.0, Easing::EaseInOut),
                        Keyframe::with_easing(dur, 9.0, Easing::EaseInOut),
                    ],
                });
            }
            layers.push(root);

            let wind_str = if actor.acting == Some(ActingPreset::FleeRight) {
                28.0
            } else {
                14.0
            };

            let mut cape = blank_layer(format!("{}_cape", actor.id), dur);
            cape.parent = Some(root_id.clone());
            cape.vector_shape = Some(VectorShape {
                deforms: vec![VectorDeform::WindFlow {
                    strength: wind_str * 1.2,
                    speed: 2.2,
                    anchor_y: -186.0,
                    span: 195.0,
                }],
                ..shape_grad(
                    "M -24,-186 C -54,-128 -78,-62 -92,-6 C -26,12 32,8 84,-10 C 66,-68 46,-130 24,-186 Z",
                    [0.0, -186.0],
                    [0.0, 8.0],
                    vec![(0.0, [196, 38, 52, 255]), (1.0, [116, 18, 30, 255])],
                )
            });
            layers.push(cape);

            let mut skirt = blank_layer(format!("{}_skirt", actor.id), dur);
            skirt.parent = Some(root_id.clone());
            skirt.vector_shape = Some(VectorShape {
                deforms: vec![VectorDeform::WindFlow {
                    strength: wind_str,
                    speed: 2.0,
                    anchor_y: -132.0,
                    span: 148.0,
                }],
                ..shape_grad(
                    "M -28,-132 C -54,-82 -82,-30 -92,8 C -30,24 30,24 92,8 C 82,-30 54,-82 28,-132 Z",
                    [0.0, -132.0],
                    [0.0, 22.0],
                    vec![
                        (0.0, [255, 238, 128, 255]),
                        (0.5, [250, 202, 68, 255]),
                        (1.0, [206, 138, 28, 255]),
                    ],
                )
            });
            skirt.filters.push(LayerFilter::DropShadow {
                offset: [8.0, 10.0],
                blur: 8.0,
                color: Animated::Static([12, 20, 18, 115]),
            });
            layers.push(skirt);

            let mut bodice = blank_layer(format!("{}_bodice", actor.id), dur);
            bodice.parent = Some(root_id.clone());
            bodice.vector_shape = Some(shape_grad(
                "M -26,-132 C -28,-162 -24,-186 -16,-196 L 16,-196 C 24,-186 28,-162 26,-132 C 8,-124 -8,-124 -26,-132 Z",
                [0.0, -196.0],
                [0.0, -126.0],
                vec![(0.0, [46, 82, 184, 255]), (1.0, [22, 42, 112, 255])],
            ));
            layers.push(bodice);

            // Royal puffed sleeves & high white collar
            let mut sleeves = blank_layer(format!("{}_sleeves", actor.id), dur);
            sleeves.parent = Some(root_id.clone());
            sleeves.vector_shape = Some(shape_solid(
                "M -22,-194 C -38,-194 -42,-168 -24,-166 Z M 22,-194 C 38,-194 42,-168 24,-166 Z",
                [64, 112, 212, 255],
            ));
            layers.push(sleeves);

            let mut sw_collar = blank_layer(format!("{}_collar", actor.id), dur);
            sw_collar.parent = Some(root_id.clone());
            sw_collar.vector_shape = Some(shape_solid(
                "M -20,-196 C -34,-216 -22,-228 -8,-208 L 8,-208 C 22,-228 34,-216 20,-196 Z",
                [252, 248, 242, 255],
            ));
            layers.push(sw_collar);

            if actor.acting == Some(ActingPreset::CelebrateWave) {
                let mut arm = blank_layer(format!("{}_arm", actor.id), dur);
                arm.parent = Some(root_id.clone());
                arm.vector_shape = Some(VectorShape {
                    d: None,
                    path_keyframes: vec![
                        VectorPathKeyframe {
                            time: 0.0,
                            d: Some("M 22,-182 C 48,-172 68,-188 86,-214".to_string()),
                            path: None,
                            easing: Easing::EaseInOut,
                        },
                        VectorPathKeyframe {
                            time: 0.8,
                            d: Some("M 22,-182 C 52,-186 76,-212 96,-242".to_string()),
                            path: None,
                            easing: Easing::EaseInOut,
                        },
                    ],
                    loop_mode: LoopMode::PingPong,
                    fill: None,
                    stroke: Some(VectorStroke {
                        color: Animated::Static([254, 222, 198, 255]),
                        width: Animated::Static(11.0),
                        trim_start: Animated::Static(0.0),
                        trim_end: Animated::Static(1.0),
                        trim_offset: Animated::Static(0.0),
                        taper_start: 0.1,
                        taper_end: 0.35,
                    }),
                    deforms: Vec::new(),
                });
                layers.push(arm);
            }

            let mut hair = blank_layer(format!("{}_hair", actor.id), dur);
            hair.parent = Some(root_id.clone());
            hair.vector_shape = Some(shape_solid(
                "M -34,-214 C -40,-244 -24,-266 0,-266 C 24,-266 40,-244 34,-214 C 38,-196 22,-188 0,-192 C -22,-188 -38,-196 -34,-214 Z",
                [26, 24, 34, 255],
            ));
            layers.push(hair);

            let mut face = blank_layer(format!("{}_face", actor.id), dur);
            face.parent = Some(root_id.clone());
            face.vector_shape = Some(shape_solid(
                "M -24,-226 C -24,-252 24,-252 24,-226 C 24,-196 -24,-196 -24,-226 Z",
                [255, 226, 206, 255],
            ));
            layers.push(face);

            // Rosy cheek blushes
            let mut blush = blank_layer(format!("{}_blush", actor.id), dur);
            blush.parent = Some(root_id.clone());
            blush.vector_shape = Some(shape_solid(
                "M -18,-219 C -18,-223 -10,-223 -10,-219 C -10,-215 -18,-215 -18,-219 Z M 10,-219 C 10,-223 18,-223 18,-219 C 18,-215 10,-215 10,-219 Z",
                [248, 152, 162, 125],
            ));
            layers.push(blush);

            // Expressive Eyes (peaceful closed lashes when sleeping; sparkling blinking eyes otherwise!)
            if actor.acting == Some(ActingPreset::CollapseSleep) {
                let mut closed_eyes = blank_layer(format!("{}_eyes_sleep", actor.id), dur);
                closed_eyes.parent = Some(root_id.clone());
                closed_eyes.vector_shape = Some(VectorShape {
                    d: Some("M -14,-228 C -11,-224 -7,-224 -4,-228 M 4,-228 C 7,-224 11,-224 14,-228".to_string()),
                    path_keyframes: Vec::new(),
                    loop_mode: LoopMode::None,
                    fill: None,
                    stroke: Some(VectorStroke {
                        color: Animated::Static([38, 28, 42, 255]),
                        width: Animated::Static(2.8),
                        trim_start: Animated::Static(0.0),
                        trim_end: Animated::Static(1.0),
                        trim_offset: Animated::Static(0.0),
                        taper_start: 0.25,
                        taper_end: 0.25,
                    }),
                    deforms: Vec::new(),
                });
                layers.push(closed_eyes);
            } else {
                let mut sclera = blank_layer(format!("{}_sclera", actor.id), dur);
                sclera.parent = Some(root_id.clone());
                sclera.vector_shape = Some(shape_solid(
                    "M -14,-228 C -14,-234 -4,-234 -4,-228 C -4,-223 -14,-223 -14,-228 Z M 4,-228 C 4,-234 14,-234 14,-228 C 14,-223 4,-223 4,-228 Z",
                    [255, 255, 255, 255],
                ));
                layers.push(sclera);

                let mut irises = blank_layer(format!("{}_irises", actor.id), dur);
                irises.parent = Some(root_id.clone());
                irises.vector_shape = Some(shape_solid(
                    "M -11,-228 C -11,-232 -6,-232 -6,-228 C -6,-224 -11,-224 -11,-228 Z M 6,-228 C 6,-232 11,-232 11,-228 C 11,-224 6,-224 6,-228 Z",
                    [44, 30, 52, 255],
                ));
                layers.push(irises);

                let mut catchlights = blank_layer(format!("{}_catchlights", actor.id), dur);
                catchlights.parent = Some(root_id.clone());
                catchlights.vector_shape = Some(shape_solid(
                    "M -10,-230 C -10,-231.5 -8,-231.5 -8,-230 C -8,-228.5 -10,-228.5 -10,-230 Z M 7,-230 C 7,-231.5 9,-231.5 9,-230 C 9,-228.5 7,-228.5 7,-230 Z",
                    [255, 255, 255, 255],
                ));
                layers.push(catchlights);

                let mut brows = blank_layer(format!("{}_brows", actor.id), dur);
                brows.parent = Some(root_id.clone());
                let brow_d = if actor.acting == Some(ActingPreset::FleeRight) {
                    "M -14,-236 C -10,-239 -6,-239 -4,-238 M 4,-238 C 6,-239 10,-239 14,-236"
                } else {
                    "M -14,-237 C -10,-240 -6,-240 -4,-237 M 4,-237 C 6,-240 10,-240 14,-237"
                };
                brows.vector_shape = Some(VectorShape {
                    d: Some(brow_d.to_string()),
                    path_keyframes: Vec::new(),
                    loop_mode: LoopMode::None,
                    fill: None,
                    stroke: Some(VectorStroke {
                        color: Animated::Static([38, 26, 36, 255]),
                        width: Animated::Static(2.2),
                        trim_start: Animated::Static(0.0),
                        trim_end: Animated::Static(1.0),
                        trim_offset: Animated::Static(0.0),
                        taper_start: 0.2,
                        taper_end: 0.2,
                    }),
                    deforms: Vec::new(),
                });
                layers.push(brows);
            }

            // Glossy hair highlight arc
            let mut hair_sheen = blank_layer(format!("{}_hair_sheen", actor.id), dur);
            hair_sheen.parent = Some(root_id.clone());
            hair_sheen.vector_shape = Some(VectorShape {
                d: Some("M -22,-252 C -10,-260 10,-260 22,-252".to_string()),
                path_keyframes: Vec::new(),
                loop_mode: LoopMode::None,
                fill: None,
                stroke: Some(VectorStroke {
                    color: Animated::Static([112, 118, 158, 120]),
                    width: Animated::Static(4.0),
                    trim_start: Animated::Static(0.0),
                    trim_end: Animated::Static(1.0),
                    trim_offset: Animated::Static(0.0),
                    taper_start: 0.35,
                    taper_end: 0.35,
                }),
                deforms: Vec::new(),
            });
            layers.push(hair_sheen);

            let mut bow = blank_layer(format!("{}_bow", actor.id), dur);
            bow.parent = Some(root_id.clone());
            bow.vector_shape = Some(shape_solid(
                "M 0,-260 C -14,-274 -26,-266 -18,-254 C -10,-252 -4,-256 0,-258 C 4,-256 10,-252 18,-254 C 26,-266 14,-274 0,-260 Z",
                [228, 38, 56, 255],
            ));
            layers.push(bow);

            let mut mouth = blank_layer(format!("{}_mouth", actor.id), dur);
            mouth.parent = Some(root_id);
            mouth.symbol_instance = Some(SymbolInstance {
                symbol: "sw_mouth_frames".to_string(),
                color_overrides: HashMap::new(),
                play_mode: SymbolPlayMode::SingleFrame,
                time_offset: 0.0,
                speed: 1.0,
                slots: HashMap::new(),
                frame_time: Some(if has_dialogue && actor.acting == Some(ActingPreset::AwakenSmile) {
                    Animated::Keyframes(Keyframes {
                        keyframes: vec![
                            Keyframe::with_easing(0.0, 0.0, Easing::Step),
                            Keyframe::with_easing(dur * 0.35, 0.5, Easing::Step),
                            Keyframe::with_easing(dur * 0.65, 1.0, Easing::Step),
                        ],
                    })
                } else {
                    Animated::Static(0.0)
                }),
            });
            mouth.transform.position = Animated::Static([0.0, -210.0]);
            layers.push(mouth);
        }
    }
}

fn append_foreground_layers(layers: &mut Vec<Layer>, loc: LocationKind, dur: f32) {
    if matches!(
        loc,
        LocationKind::DarkForest | LocationKind::CottageMeadow | LocationKind::DawnGlade
    ) {
        let col = if loc == LocationKind::DarkForest {
            [8, 22, 26, 235]
        } else {
            [14, 42, 32, 225]
        };
        for (id, d) in [
            ("fg_leaf_l", "M -140,740 C -50,555 85,575 145,740 Z"),
            ("fg_leaf_r", "M 1135,740 C 1195,565 1320,555 1420,740 Z"),
        ] {
            let mut fg = blank_layer(id, dur);
            fg.vector_shape = Some(shape_solid(d, col));
            fg.filters.push(LayerFilter::Blur { radius: 11.0 });
            fg.transform.z = Animated::Static(160.0);
            layers.push(fg);
        }
    }
}

fn append_dialogue_and_titles(
    layers: &mut Vec<Layer>,
    sb: &StoryboardShot,
    is_first: bool,
    is_last: bool,
) {
    // Subtle top-left act/scene title badge in screen_space
    let mut title = blank_layer(format!("{}_title", sb.id), sb.duration);
    title.screen_space = true;
    title.text = Some(TextStyle {
        content: if is_first && sb.title.contains("魔镜") {
            format!("{} · {}", sb.title, "白雪公主与七个小矮人")
        } else {
            sb.title.clone()
        },
        font_size: 22.0,
        color: [248, 244, 232, 225],
        stroke_color: Some([8, 12, 24, 200]),
        stroke_width: 2.5,
        ..Default::default()
    });
    title.transform.position = Animated::Static([38.0, 28.0]);
    title.transform.opacity = Animated::Keyframes(Keyframes {
        keyframes: vec![
            Keyframe::new(0.0, 0.0),
            Keyframe::new(0.45, 0.9),
            Keyframe::new((sb.duration - 0.5).max(0.5), 0.9),
            Keyframe::new(sb.duration, 0.0),
        ],
    });
    layers.push(title);

    // Timed dialogue / narration subtitles at bottom-center in screen_space
    for (i, cue) in sb.dialogue.iter().enumerate() {
        let mut sub_bg = blank_layer(format!("{}_sub_bg_{i}", sb.id), sb.duration);
        sub_bg.screen_space = true;
        sub_bg.vector_shape = Some(shape_solid(
            "M 170,630 L 1110,630 L 1110,702 L 170,702 Z",
            [10, 14, 28, 185],
        ));
        sub_bg.visibility = Visibility {
            from: cue.from.max(0.0),
            to: cue.to.min(sb.duration),
        };
        layers.push(sub_bg);

        let speaker_display: Option<String> = match cue.speaker.trim().to_ascii_lowercase().as_str() {
            "" | "narrator" | "旁白" | "尾声" => None,
            "queen" | "evil_queen" => Some("王后".to_string()),
            "mirror" | "magic_mirror" => Some("魔镜".to_string()),
            "snow_white" => Some("白雪公主".to_string()),
            "prince" => Some("王子".to_string()),
            "huntsman" => Some("猎人".to_string()),
            s if s.starts_with("dwarf") => Some("小矮人".to_string()),
            _ => Some(cue.speaker.clone()),
        };

        let mut sub = blank_layer(format!("{}_sub_{i}", sb.id), sb.duration);
        sub.screen_space = true;
        sub.text = Some(TextStyle {
            content: match speaker_display {
                None => cue.text.clone(),
                Some(_) if is_last => cue.text.clone(),
                Some(name) => format!("{name}：{}", cue.text),
            },
            font_size: 24.0,
            color: [255, 250, 236, 255],
            align: vectorfilm_core::TextAlign::Center,
            max_width: Some(890.0),
            stroke_color: Some([8, 12, 26, 225]),
            stroke_width: 3.0,
            ..Default::default()
        });
        sub.anchor = Anchor::Center;
        sub.transform.position = Animated::Static([640.0, 666.0]);
        sub.visibility = Visibility {
            from: cue.from.max(0.0),
            to: cue.to.min(sb.duration),
        };
        layers.push(sub);
    }
}

fn build_cinematic_camera(shot_type: ShotType, dur: f32) -> Camera {
    match shot_type {
        ShotType::WideEstablishing => Camera {
            position: Animated::Keyframes(Keyframes {
                keyframes: vec![
                    Keyframe::with_easing(0.0, [-30.0, 0.0], Easing::EaseInOut),
                    Keyframe::with_easing(dur, [25.0, -5.0], Easing::EaseInOut),
                ],
            }),
            zoom: Animated::Static(1.0),
            z: Animated::Keyframes(Keyframes {
                keyframes: vec![
                    Keyframe::with_easing(0.0, 90.0, Easing::EaseInOut),
                    Keyframe::with_easing(dur, -20.0, Easing::EaseInOut),
                ],
            }),
            perspective: 920.0,
            yaw: Animated::Keyframes(Keyframes {
                keyframes: vec![
                    Keyframe::with_easing(0.0, -4.0, Easing::EaseInOut),
                    Keyframe::with_easing(dur, 4.0, Easing::EaseInOut),
                ],
            }),
            pitch: Animated::Static(0.0),
            roll: Animated::Static(0.0),
        },
        ShotType::DollyThrough25D => Camera {
            position: Animated::Keyframes(Keyframes {
                keyframes: vec![
                    Keyframe::with_easing(0.0, [-140.0, 0.0], Easing::EaseInOut),
                    Keyframe::with_easing(dur, [140.0, -8.0], Easing::EaseInOut),
                ],
            }),
            zoom: Animated::Static(1.0),
            z: Animated::Keyframes(Keyframes {
                keyframes: vec![
                    Keyframe::with_easing(0.0, 120.0, Easing::EaseInOut),
                    Keyframe::with_easing(dur, -45.0, Easing::EaseInOut),
                ],
            }),
            perspective: 860.0,
            yaw: Animated::Keyframes(Keyframes {
                keyframes: vec![
                    Keyframe::with_easing(0.0, -9.0, Easing::EaseInOut),
                    Keyframe::with_easing(dur, 9.0, Easing::EaseInOut),
                ],
            }),
            pitch: Animated::Static(1.5),
            roll: Animated::Static(0.0),
        },
        ShotType::MediumTwoShot => Camera {
            position: Animated::Keyframes(Keyframes {
                keyframes: vec![
                    Keyframe::with_easing(0.0, [-20.0, 5.0], Easing::EaseInOut),
                    Keyframe::with_easing(dur, [20.0, 0.0], Easing::EaseInOut),
                ],
            }),
            zoom: Animated::Static(1.02),
            z: Animated::Keyframes(Keyframes {
                keyframes: vec![
                    Keyframe::with_easing(0.0, 40.0, Easing::EaseInOut),
                    Keyframe::with_easing(dur, -10.0, Easing::EaseInOut),
                ],
            }),
            perspective: 950.0,
            yaw: Animated::Static(0.0),
            pitch: Animated::Static(0.0),
            roll: Animated::Static(0.0),
        },
        ShotType::CloseUp => Camera {
            position: Animated::Static([0.0, -15.0]),
            zoom: Animated::Keyframes(Keyframes {
                keyframes: vec![
                    Keyframe::with_easing(0.0, 1.05, Easing::EaseInOut),
                    Keyframe::with_easing(dur, 1.18, Easing::EaseInOut),
                ],
            }),
            z: Animated::Keyframes(Keyframes {
                keyframes: vec![
                    Keyframe::with_easing(0.0, 20.0, Easing::EaseInOut),
                    Keyframe::with_easing(dur, -60.0, Easing::EaseInOut),
                ],
            }),
            perspective: 900.0,
            yaw: Animated::Static(0.0),
            pitch: Animated::Static(0.0),
            roll: Animated::Static(0.0),
        },
        ShotType::ExtremeCloseUp => Camera {
            position: Animated::Static([0.0, 0.0]),
            zoom: Animated::Keyframes(Keyframes {
                keyframes: vec![
                    Keyframe::with_easing(0.0, 1.12, Easing::EaseInOut),
                    Keyframe::with_easing(dur, 1.28, Easing::EaseInOut),
                ],
            }),
            z: Animated::Keyframes(Keyframes {
                keyframes: vec![
                    Keyframe::with_easing(0.0, 0.0, Easing::EaseInOut),
                    Keyframe::with_easing(dur, -90.0, Easing::EaseInOut),
                ],
            }),
            perspective: 820.0,
            yaw: Animated::Static(0.0),
            pitch: Animated::Static(0.0),
            roll: Animated::Static(0.0),
        },
        ShotType::PullBackFinale => Camera {
            position: Animated::Static([0.0, -10.0]),
            zoom: Animated::Static(1.0),
            z: Animated::Keyframes(Keyframes {
                keyframes: vec![
                    Keyframe::with_easing(0.0, -40.0, Easing::EaseInOut),
                    Keyframe::with_easing(dur, 130.0, Easing::EaseInOut),
                ],
            }),
            perspective: 920.0,
            yaw: Animated::Static(0.0),
            pitch: Animated::Keyframes(Keyframes {
                keyframes: vec![
                    Keyframe::with_easing(0.0, 0.0, Easing::EaseInOut),
                    Keyframe::with_easing(dur, -3.5, Easing::EaseInOut),
                ],
            }),
            roll: Animated::Static(0.0),
        },
    }
}

fn build_mood_post_process(mood: Mood) -> PostProcess {
    match mood {
        Mood::RoyalTwilight => PostProcess {
            bloom_intensity: 0.38,
            bloom_threshold: 0.72,
            vignette: 0.34,
            warmth: -0.05,
            dof_blur: 0.0,
            letterbox: 0.0,
            ..Default::default()
        },
        Mood::JealousCrimson | Mood::PoisonEerie => PostProcess {
            bloom_intensity: 0.45,
            bloom_threshold: 0.68,
            vignette: 0.42,
            warmth: 0.12,
            dof_blur: 0.0,
            letterbox: 0.0,
            ..Default::default()
        },
        Mood::StormPanic | Mood::MoonlitGrief => PostProcess {
            bloom_intensity: 0.30,
            bloom_threshold: 0.75,
            vignette: 0.38,
            warmth: -0.14,
            dof_blur: 0.0,
            letterbox: 0.0,
            ..Default::default()
        },
        Mood::WarmHearth | Mood::DawnAwakening | Mood::JoyfulFinale => PostProcess {
            bloom_intensity: 0.42,
            bloom_threshold: 0.72,
            vignette: 0.22,
            warmth: 0.16,
            dof_blur: 0.0,
            letterbox: 0.0,
            ..Default::default()
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiles_3act_8shot_snow_white_screenplay_to_valid_pure_vector_project() {
        let sp = build_snow_white_3act_screenplay();
        assert_eq!(sp.shots.len(), 8);
        let project = compile_screenplay_to_project(&sp);
        assert!(project.assets.is_empty());
        assert_eq!(project.shots.len(), 8);
        assert!(project.validate().is_ok(), "validation errors: {:?}", project.validate().err());
        let eval = project.evaluate_at(16.0);
        assert!(!eval.layers.is_empty());
    }

    #[test]
    fn compiles_custom_scifi_screenplay_with_pluggable_symbols_and_sets() {
        let drone_sym = VectorSymbol {
            id: "cyber_drone".to_string(),
            duration: 1.0,
            default_slots: std::collections::HashMap::new(),
            glyph_runs: Vec::new(),
parts: vec![SymbolPart {
                id: "hull".to_string(),
                offset: [0.0, 0.0],
                shape: shape_solid("M -30,0 L 0,-20 L 30,0 L 0,20 Z", [56, 228, 255, 255]),
            }],
            layers: Vec::new(),
        };
        let mut custom_sets = HashMap::new();
        custom_sets.insert(
            "neon_city".to_string(),
            vec![CustomSetLayer {
                id: "neon_sky".to_string(),
                d: "M 0,0 L 1280,0 L 1280,720 L 0,720 Z".to_string(),
                fill: Some(VectorFill::Solid {
                    color: Animated::Static([12, 10, 28, 255]),
                }),
                stroke: None,
                z: -300.0,
                filters: Vec::new(),
            }],
        );
        let sp = Screenplay {
            title: "cyber-noir-test".to_string(),
            logline: "Custom genre test".to_string(),
            custom_symbols: vec![drone_sym],
            custom_sets,
            shots: vec![StoryboardShot {
                id: "neon_s1".to_string(),
                act: 1,
                title: "Neon Alley".to_string(),
                location: LocationKind::DarkForest,
                custom_location: Some("neon_city".to_string()),
                mood: Mood::RoyalTwilight,
                shot_type: ShotType::DollyThrough25D,
                duration: 3.0,
                actors: vec![ActorBeat {
                    id: "drone_1".to_string(),
                    role: "cyber_drone".to_string(),
                    start_pos: [200.0, 320.0],
                    end_pos: [1000.0, 280.0],
                    z: 0.0,
                    scale: 1.0,
                    acting: None,
                    color_overrides: HashMap::new(),
                    time_offset: 0.0,
                }],
                dialogue: vec![DialogueCue {
                    speaker: "Detective".to_string(),
                    text: "Target spotted.".to_string(),
                    from: 0.3,
                    to: 2.5,
                }],
            }],
        };
        let project = compile_screenplay_to_project(&sp);
        assert!(project.validate().is_ok());
        assert!(project.symbols.iter().any(|s| s.id == "cyber_drone"));
        assert!(project.shots[0].layers.iter().any(|l| l.id.contains("neon_sky")));
    }
}
