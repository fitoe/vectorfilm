use crate::screenplay::{
    ActorBeat, ActingPreset, DialogueCue, LocationKind, Mood, Screenplay, ShotType,
    StoryboardShot,
};
use std::collections::HashMap;
use vectorfilm_core::vector::{
    LoopMode, SymbolPart, VectorFill, VectorPathKeyframe, VectorShape, VectorStroke, VectorSymbol,
};
use vectorfilm_core::{Animated, Easing, Keyframe, Keyframes, Layer, Transform};

fn static_part(
    id: &str,
    d: &str,
    fill: VectorFill,
    stroke: Option<VectorStroke>,
    _z: f32,
) -> SymbolPart {
    SymbolPart {
        id: id.to_string(),
        offset: [0.0, 0.0],
        shape: VectorShape {
            d: Some(d.to_string()),
            path_keyframes: Vec::<VectorPathKeyframe>::new(),
            loop_mode: LoopMode::None,
            fill: Some(fill),
            stroke,
            deforms: Vec::new(),
        },
    }
}

fn solid(r: u8, g: u8, b: u8, a: u8) -> VectorFill {
    VectorFill::Solid {
        color: Animated::Static([r, g, b, a]),
    }
}

fn linear(x0: f32, y0: f32, x1: f32, y1: f32, stops: Vec<(f32, [u8; 4])>) -> VectorFill {
    let first = stops.first().map(|s| s.1).unwrap_or([255, 255, 255, 255]);
    let last = stops.last().map(|s| s.1).unwrap_or(first);
    VectorFill::LinearGradient {
        start: [x0, y0],
        end: [x1, y1],
        color_start: Animated::Static(first),
        color_end: Animated::Static(last),
        stops: stops
            .into_iter()
            .map(|(offset, color)| vectorfilm_core::vector::GradientStop {
                offset,
                color: Animated::Static(color),
            })
            .collect(),
    }
}

fn stroke(r: u8, g: u8, b: u8, a: u8, width: f32) -> Option<VectorStroke> {
    Some(VectorStroke {
        color: Animated::Static([r, g, b, a]),
        width: Animated::Static(width),
        trim_start: Animated::Static(0.0),
        trim_end: Animated::Static(1.0),
        trim_offset: Animated::Static(0.0),
        taper_start: 1.0,
        taper_end: 1.0,
    })
}

/// Pure-vector articulated Prince symbol (royal blue & gold tunic, crimson cape, crown).
pub fn build_prince_symbol() -> VectorSymbol {
    let cape_part = static_part(
        "prince_cape",
        "M -22 -118 L 22 -118 L 36 -18 L -36 -18 Z",
        linear(-20.0, -118.0, 20.0, -18.0, vec![(0.0, [175, 28, 46, 255]), (1.0, [105, 14, 28, 255])]),
        stroke(75, 10, 20, 255, 2.0),
        -1.0,
    );
    let mut cape_layer = Layer {
        id: "prince_cape".to_string(),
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
        vector_shape: Some(cape_part.shape.clone()),
        symbol_instance: None,
        follow_path: None,
        clip_mask_d: None,
        is_mask: false,
        masked_by: None,
        filters: Vec::new(),
        screen_space: false,
        asset: String::new(),
        transform: Transform {
            rotation: Animated::Keyframes(Keyframes {
                keyframes: vec![
                    Keyframe { time: 0.0, value: -3.0, easing: Easing::EaseInOut },
                    Keyframe { time: 0.8, value: 4.0, easing: Easing::EaseInOut },
                    Keyframe { time: 1.6, value: -3.0, easing: Easing::EaseInOut },
                ],
            }),
            ..Transform::default()
        },
        visibility: vectorfilm_core::Visibility { from: 0.0, to: 1.6 },
        text: None,
        particles: None,
        clip_rect: None,
        anchor: vectorfilm_core::Anchor::Center,
        behaviors: Vec::new(),
        blend_mode: vectorfilm_core::BlendMode::Normal,
        lip_sync: None,
    };
    cape_layer.transform.z = Animated::Static(-1.0);
    VectorSymbol {
        id: "prince".to_string(),
        duration: 1.6,
        layers: vec![cape_layer],
        parts: vec![
            static_part(
                "prince_legs",
                "M -14 -44 L -4 -44 L -6 0 L -16 0 Z M 4 -44 L 14 -44 L 16 0 L 6 0 Z",
                solid(38, 46, 74, 255),
                stroke(20, 24, 42, 255, 2.0),
                0.0,
            ),
            static_part(
                "prince_tunic",
                "M -22 -118 C -24 -86 -18 -58 -16 -44 L 16 -44 C 18 -58 24 -86 22 -118 Z",
                linear(-20.0, -118.0, 20.0, -44.0, vec![(0.0, [52, 104, 198, 255]), (1.0, [26, 54, 128, 255])]),
                stroke(220, 184, 78, 255, 2.5),
                1.0,
            ),
            static_part(
                "prince_sash",
                "M -18 -116 L 18 -56 L 12 -48 L -22 -108 Z",
                solid(235, 194, 74, 255),
                None,
                1.5,
            ),
            static_part(
                "prince_head",
                "M 0 -162 C 16 -162 22 -148 22 -134 C 22 -120 12 -114 0 -114 C -12 -114 -22 -120 -22 -134 C -22 -148 -16 -162 0 -162 Z",
                solid(250, 218, 194, 255),
                stroke(120, 82, 64, 255, 2.0),
                2.0,
            ),
            static_part(
                "prince_hair",
                "M -23 -138 C -24 -162 -10 -170 0 -170 C 12 -170 24 -160 23 -138 C 16 -148 6 -152 0 -150 C -8 -148 -16 -146 -23 -138 Z",
                solid(64, 42, 28, 255),
                None,
                2.5,
            ),
            static_part(
                "prince_crown",
                "M -16 -164 L -12 -180 L -4 -170 L 0 -184 L 4 -170 L 12 -180 L 16 -164 Z",
                linear(0.0, -184.0, 0.0, -164.0, vec![(0.0, [255, 232, 118, 255]), (1.0, [212, 152, 34, 255])]),
                stroke(148, 98, 16, 255, 1.8),
                3.0,
            ),
        ],
    }
}

/// Pure-vector Forest Huntsman symbol.
pub fn build_huntsman_symbol() -> VectorSymbol {
    VectorSymbol {
        id: "huntsman".to_string(),
        duration: 1.5,
        layers: Vec::new(),
        parts: vec![
            static_part(
                "huntsman_cloak",
                "M -24 -116 L 24 -116 L 34 -22 L -34 -22 Z",
                linear(0.0, -116.0, 0.0, -22.0, vec![(0.0, [44, 96, 56, 255]), (1.0, [24, 54, 34, 255])]),
                stroke(16, 36, 22, 255, 2.0),
                -1.0,
            ),
            static_part(
                "huntsman_boots",
                "M -15 -42 L -5 -42 L -6 0 L -16 0 Z M 5 -42 L 15 -42 L 16 0 L 6 0 Z",
                solid(68, 44, 28, 255),
                stroke(38, 22, 12, 255, 2.0),
                0.0,
            ),
            static_part(
                "huntsman_tunic",
                "M -20 -116 L 20 -116 L 18 -42 L -18 -42 Z",
                solid(76, 112, 68, 255),
                stroke(42, 68, 38, 255, 2.0),
                1.0,
            ),
            static_part(
                "huntsman_head",
                "M 0 -158 C 14 -158 20 -146 20 -132 C 20 -120 10 -114 0 -114 C -10 -114 -20 -120 -20 -132 C -20 -146 -14 -158 0 -158 Z",
                solid(236, 198, 168, 255),
                stroke(110, 76, 54, 255, 2.0),
                2.0,
            ),
            static_part(
                "huntsman_hat",
                "M -24 -148 L 24 -148 L 14 -172 L -16 -170 Z",
                solid(38, 82, 48, 255),
                stroke(20, 48, 26, 255, 2.0),
                3.0,
            ),
            static_part(
                "huntsman_feather",
                "M 12 -168 C 26 -184 34 -182 30 -168 C 24 -162 16 -162 12 -168 Z",
                solid(228, 72, 62, 255),
                None,
                3.5,
            ),
        ],
    }
}

/// Pure-vector transparent Glass Coffin symbol with crystal sheen & golden trim.
pub fn build_glass_coffin_symbol() -> VectorSymbol {
    VectorSymbol {
        id: "glass_coffin".to_string(),
        duration: 2.0,
        layers: Vec::new(),
        parts: vec![
            static_part(
                "coffin_base",
                "M -150 -10 L 150 -10 L 136 16 L -136 16 Z",
                linear(0.0, -10.0, 0.0, 16.0, vec![(0.0, [186, 152, 74, 255]), (1.0, [118, 88, 36, 255])]),
                stroke(86, 62, 22, 255, 2.5),
                0.0,
            ),
            static_part(
                "coffin_glass_body",
                "M -142 -68 L 142 -68 L 150 -10 L -150 -10 Z",
                linear(-140.0, -68.0, 140.0, -10.0, vec![
                    (0.0, [210, 242, 255, 115]),
                    (0.5, [245, 252, 255, 70]),
                    (1.0, [175, 224, 255, 125]),
                ]),
                stroke(228, 248, 255, 220, 3.0),
                1.0,
            ),
            static_part(
                "coffin_glint",
                "M -110 -62 L -60 -62 L -85 -16 L -130 -16 Z M 20 -62 L 50 -62 L 26 -16 L -2 -16 Z",
                solid(255, 255, 255, 95),
                None,
                2.0,
            ),
        ],
    }
}

/// Pure-vector Winter Snowbank + 3 Crimson Blood Drops symbol.
pub fn build_blood_snow_drop_symbol() -> VectorSymbol {
    VectorSymbol {
        id: "blood_snow_drop".to_string(),
        duration: 2.0,
        layers: Vec::new(),
        parts: vec![
            static_part(
                "snow_mound",
                "M -130 16 C -90 -24 90 -24 130 16 Z",
                linear(0.0, -20.0, 0.0, 16.0, vec![(0.0, [252, 254, 255, 255]), (1.0, [206, 224, 244, 255])]),
                stroke(176, 202, 228, 255, 2.0),
                0.0,
            ),
            static_part(
                "blood_drop_1",
                "M -36 -8 C -30 -18 -24 -8 -24 -2 C -24 4 -30 8 -36 8 C -42 8 -48 4 -48 -2 C -48 -8 -42 -18 -36 -8 Z",
                solid(212, 22, 38, 255),
                stroke(130, 8, 18, 255, 1.5),
                1.0,
            ),
            static_part(
                "blood_drop_2",
                "M 0 -14 C 6 -24 12 -14 12 -8 C 12 -2 6 2 0 2 C -6 2 -12 -2 -12 -8 C -12 -14 -6 -24 0 -14 Z",
                solid(224, 26, 44, 255),
                stroke(130, 8, 18, 255, 1.5),
                1.0,
            ),
            static_part(
                "blood_drop_3",
                "M 38 -6 C 44 -16 50 -6 50 0 C 50 6 44 10 38 10 C 32 10 26 6 26 0 C 26 -6 32 -16 38 -6 Z",
                solid(205, 18, 34, 255),
                stroke(130, 8, 18, 255, 1.5),
                1.0,
            ),
        ],
    }
}

/// Pure-vector Poisoned Comb & Silk Ribbon & Glowing Iron Shoes props.
pub fn build_fairy_props_symbols() -> Vec<VectorSymbol> {
    let silk_ribbon = VectorSymbol {
        id: "silk_ribbon".to_string(),
        duration: 1.5,
        layers: Vec::new(),
        parts: vec![
            static_part(
                "ribbon_wave",
                "M -48 -8 C -24 -32 0 16 24 -12 C 38 -28 52 -16 56 0 C 42 18 22 4 0 20 C -22 32 -42 12 -48 -8 Z",
                linear(-48.0, -20.0, 56.0, 20.0, vec![
                    (0.0, [242, 72, 138, 255]),
                    (0.5, [252, 202, 74, 255]),
                    (1.0, [92, 198, 248, 255]),
                ]),
                stroke(148, 32, 82, 255, 2.0),
                1.0,
            ),
        ],
    };

    let poison_comb = VectorSymbol {
        id: "poison_comb".to_string(),
        duration: 1.5,
        layers: Vec::new(),
        parts: vec![
            static_part(
                "comb_spine",
                "M -36 -26 C -14 -40 14 -40 36 -26 L 34 -12 L -34 -12 Z",
                linear(0.0, -40.0, 0.0, -12.0, vec![(0.0, [132, 44, 178, 255]), (1.0, [68, 20, 102, 255])]),
                stroke(224, 168, 255, 255, 2.0),
                1.0,
            ),
            static_part(
                "comb_teeth",
                "M -30 -12 L -26 16 L -22 -12 M -16 -12 L -12 16 L -8 -12 M -2 -12 L 2 16 L 6 -12 M 12 -12 L 16 16 L 20 -12 M 26 -12 L 30 16 L 34 -12",
                solid(112, 36, 154, 255),
                stroke(178, 72, 212, 255, 3.5),
                0.5,
            ),
        ],
    };

    let iron_shoes = VectorSymbol {
        id: "iron_shoes".to_string(),
        duration: 1.0,
        layers: Vec::new(),
        parts: vec![
            static_part(
                "shoe_left",
                "M -46 -18 L -26 -18 L -22 -4 L -6 4 L -6 14 L -48 14 Z",
                linear(-48.0, -18.0, -6.0, 14.0, vec![(0.0, [255, 118, 32, 255]), (1.0, [188, 26, 18, 255])]),
                stroke(255, 224, 118, 255, 2.5),
                1.0,
            ),
            static_part(
                "shoe_right",
                "M 6 -18 L 26 -18 L 30 -4 L 48 4 L 48 14 L 6 14 Z",
                linear(6.0, -18.0, 48.0, 14.0, vec![(0.0, [255, 118, 32, 255]), (1.0, [188, 26, 18, 255])]),
                stroke(255, 224, 118, 255, 2.5),
                1.0,
            ),
        ],
    };

    vec![silk_ribbon, poison_comb, iron_shoes]
}

/// Builds a complete, 15-shot pure-vector Screenplay faithfully adapting all 12 chapters of
/// the user's Grimms' Snow White story (from 3 drops of blood in winter snow to the red-hot iron shoes & wedding).
pub fn build_snow_white_complete_screenplay() -> Screenplay {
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
            scale: 0.84 + (idx % 3) as f32 * 0.04,
            acting: Some(acting),
            color_overrides: ov,
            time_offset: idx as f32 * 0.12,
        }
    };

    let actor = |id: &str, role: &str, sx: f32, sy: f32, ex: f32, ey: f32, z: f32, scale: f32, acting: Option<ActingPreset>| {
        ActorBeat {
            id: id.to_string(),
            role: role.to_string(),
            start_pos: [sx, sy],
            end_pos: [ex, ey],
            z,
            scale,
            acting,
            color_overrides: HashMap::new(),
            time_offset: 0.0,
        }
    };

    let mut custom_symbols = vec![
        build_prince_symbol(),
        build_huntsman_symbol(),
        build_glass_coffin_symbol(),
        build_blood_snow_drop_symbol(),
    ];
    custom_symbols.extend(build_fairy_props_symbols());

    // Shot 7: 7 dwarfs marching home & greeting Snow White
    let mut s7_actors = vec![actor("snow_white", "snow_white", 390.0, 615.0, 420.0, 615.0, 5.0, 1.0, Some(ActingPreset::CelebrateWave))];
    for i in 0..7 {
        let sx = 630.0 + i as f32 * 82.0;
        let ex = 550.0 + i as f32 * 82.0;
        let sy = 626.0 + (i % 2) as f32 * 12.0;
        s7_actors.push(make_dwarf(i, sx, sy, ex, sy, i as f32 * 2.0, ActingPreset::WalkParade));
    }

    // Shot 12: Glass coffin on the mountain with mourning dwarfs
    let mut s12_actors = vec![
        actor("snow_white", "snow_white", 640.0, 598.0, 640.0, 598.0, 6.0, 0.96, Some(ActingPreset::CollapseSleep)),
        actor("glass_coffin", "glass_coffin", 640.0, 622.0, 640.0, 622.0, 10.0, 1.15, None),
    ];
    for i in 0..5 {
        let x = if i < 2 { 250.0 + i as f32 * 120.0 } else { 860.0 + (i - 2) as f32 * 115.0 };
        s12_actors.push(make_dwarf(i, x, 634.0, x, 634.0, 12.0, ActingPreset::MournKneel));
    }

    // Shot 15: Grand Finale with Snow White, Prince & all 7 dwarfs
    let mut s15_actors = vec![
        actor("snow_white", "snow_white", 580.0, 620.0, 580.0, 620.0, 6.0, 1.04, Some(ActingPreset::CelebrateWave)),
        actor("prince", "prince", 705.0, 620.0, 705.0, 620.0, 7.0, 1.05, Some(ActingPreset::CelebrateWave)),
    ];
    for (i, &x) in [150.0, 245.0, 340.0, 435.0, 855.0, 950.0, 1045.0].iter().enumerate() {
        s15_actors.push(make_dwarf(i, x, 632.0, x, 632.0, 12.0 + i as f32, ActingPreset::CelebrateWave));
    }

    Screenplay {
        title: "白雪公主与七个小矮人".to_string(),
        logline: "冬天雪地三滴血的许愿、魔镜的嫉妒、七个小矮人的木屋与三次劫难，终迎玻璃棺苏醒与盛大婚礼。".to_string(),
        custom_symbols,
        custom_sets: HashMap::new(),
        shots: vec![
            StoryboardShot {
                id: "s01_winter_wish".to_string(),
                act: 1,
                title: "雪地三滴血的许愿".to_string(),
                location: LocationKind::CastleMirrorHall,
                custom_location: None,
                mood: Mood::DawnAwakening,
                shot_type: ShotType::WideEstablishing,
                duration: 4.4,
                actors: vec![
                    actor("mother_queen", "queen", 480.0, 615.0, 500.0, 615.0, 4.0, 1.0, Some(ActingPreset::StandRegal)),
                    actor("blood_snow", "blood_snow_drop", 770.0, 635.0, 770.0, 635.0, 8.0, 1.05, None),
                ],
                dialogue: vec![DialogueCue {
                    speaker: "narrator".to_string(),
                    text: "冬天缝衣时三滴血落雪地，王后许愿生下白雪公主，不久便离开了人世。".to_string(),
                    from: 0.3,
                    to: 4.1,
                }],
            },
            StoryboardShot {
                id: "s02_magic_mirror".to_string(),
                act: 1,
                title: "新王后与魔镜".to_string(),
                location: LocationKind::CastleMirrorHall,
                custom_location: None,
                mood: Mood::RoyalTwilight,
                shot_type: ShotType::MediumTwoShot,
                duration: 4.6,
                actors: vec![
                    actor("magic_mirror", "magic_mirror", 460.0, 595.0, 460.0, 595.0, 2.0, 1.08, None),
                    actor("queen", "queen", 780.0, 615.0, 740.0, 615.0, 6.0, 1.05, Some(ActingPreset::StandRegal)),
                ],
                dialogue: vec![
                    DialogueCue {
                        speaker: "queen".to_string(),
                        text: "魔镜魔镜，谁是世界上最美的女人？".to_string(),
                        from: 0.3,
                        to: 2.3,
                    },
                    DialogueCue {
                        speaker: "mirror".to_string(),
                        text: "王后，您是世界上最美的。".to_string(),
                        from: 2.4,
                        to: 4.3,
                    },
                ],
            },
            StoryboardShot {
                id: "s03_age_seven".to_string(),
                act: 1,
                title: "七岁惊艳与嫉妒".to_string(),
                location: LocationKind::CastleMirrorHall,
                custom_location: None,
                mood: Mood::JealousCrimson,
                shot_type: ShotType::CloseUp,
                duration: 4.6,
                actors: vec![
                    actor("snow_white", "snow_white", 380.0, 615.0, 410.0, 615.0, 4.0, 0.94, Some(ActingPreset::AwakenSmile)),
                    actor("magic_mirror", "magic_mirror", 640.0, 590.0, 640.0, 590.0, 2.0, 1.02, None),
                    actor("queen", "queen", 880.0, 615.0, 845.0, 615.0, 8.0, 1.05, Some(ActingPreset::StandRegal)),
                ],
                dialogue: vec![DialogueCue {
                    speaker: "mirror".to_string(),
                    text: "七岁的白雪公主，如今比您还要美上一千倍！".to_string(),
                    from: 0.4,
                    to: 4.2,
                }],
            },
            StoryboardShot {
                id: "s04_huntsman_mercy".to_string(),
                act: 2,
                title: "猎人不忍心放走公主".to_string(),
                location: LocationKind::DarkForest,
                custom_location: None,
                mood: Mood::StormPanic,
                shot_type: ShotType::MediumTwoShot,
                duration: 4.4,
                actors: vec![
                    actor("huntsman", "huntsman", 450.0, 618.0, 470.0, 618.0, 6.0, 1.04, Some(ActingPreset::StandRegal)),
                    actor("snow_white", "snow_white", 720.0, 618.0, 830.0, 618.0, 8.0, 1.0, Some(ActingPreset::FleeRight)),
                ],
                dialogue: vec![DialogueCue {
                    speaker: "narrator".to_string(),
                    text: "猎人不忍心伤害善良的公主，放走了她，杀了一头小野猪交差。".to_string(),
                    from: 0.3,
                    to: 4.1,
                }],
            },
            StoryboardShot {
                id: "s05_dark_forest_escape".to_string(),
                act: 2,
                title: "黑暗森林独自奔跑".to_string(),
                location: LocationKind::DarkForest,
                custom_location: None,
                mood: Mood::StormPanic,
                shot_type: ShotType::DollyThrough25D,
                duration: 4.0,
                actors: vec![actor("snow_white", "snow_white", 310.0, 618.0, 920.0, 615.0, 8.0, 1.0, Some(ActingPreset::FleeRight))],
                dialogue: vec![DialogueCue {
                    speaker: "snow_white".to_string(),
                    text: "森林好黑……又害怕又孤单，前面好像有灯光！".to_string(),
                    from: 0.3,
                    to: 3.7,
                }],
            },
            StoryboardShot {
                id: "s06_cottage_discovery".to_string(),
                act: 2,
                title: "七张小床的小木屋".to_string(),
                location: LocationKind::CottageMeadow,
                custom_location: None,
                mood: Mood::WarmHearth,
                shot_type: ShotType::WideEstablishing,
                duration: 4.2,
                actors: vec![actor("snow_white", "snow_white", 500.0, 616.0, 635.0, 622.0, 6.0, 0.98, Some(ActingPreset::CollapseSleep))],
                dialogue: vec![DialogueCue {
                    speaker: "narrator".to_string(),
                    text: "屋里摆着七张小床、七把小椅子和七个小碗，公主吃了一点饭菜便睡着了。".to_string(),
                    from: 0.3,
                    to: 3.9,
                }],
            },
            StoryboardShot {
                id: "s07_dwarfs_return".to_string(),
                act: 2,
                title: "七个小矮人收留公主".to_string(),
                location: LocationKind::CottageMeadow,
                custom_location: None,
                mood: Mood::WarmHearth,
                shot_type: ShotType::WideEstablishing,
                duration: 4.8,
                actors: s7_actors,
                dialogue: vec![DialogueCue {
                    speaker: "dwarf_1".to_string(),
                    text: "留下来吧！我们在山里挖矿时，千万别给陌生人开门！".to_string(),
                    from: 0.4,
                    to: 4.4,
                }],
            },
            StoryboardShot {
                id: "s08_mirror_betrays".to_string(),
                act: 2,
                title: "魔镜泄密王后亲征".to_string(),
                location: LocationKind::CastleMirrorHall,
                custom_location: None,
                mood: Mood::JealousCrimson,
                shot_type: ShotType::ExtremeCloseUp,
                duration: 4.0,
                actors: vec![
                    actor("magic_mirror", "magic_mirror", 490.0, 595.0, 490.0, 595.0, 2.0, 1.08, None),
                    actor("queen", "queen", 770.0, 615.0, 725.0, 615.0, 6.0, 1.06, Some(ActingPreset::StandRegal)),
                ],
                dialogue: vec![DialogueCue {
                    speaker: "queen".to_string(),
                    text: "她竟还活着！这次我要亲自伪装前去，彻底除掉她！".to_string(),
                    from: 0.3,
                    to: 3.7,
                }],
            },
            StoryboardShot {
                id: "s09_disguise_ribbon".to_string(),
                act: 3,
                title: "一骗：卖丝带勒住呼吸".to_string(),
                location: LocationKind::CottageMeadow,
                custom_location: None,
                mood: Mood::PoisonEerie,
                shot_type: ShotType::MediumTwoShot,
                duration: 4.4,
                actors: vec![
                    actor("queen_peddler", "queen", 440.0, 616.0, 505.0, 616.0, 5.0, 1.02, Some(ActingPreset::OfferApple)),
                    actor("silk_ribbon", "silk_ribbon", 620.0, 560.0, 670.0, 550.0, 12.0, 0.9, None),
                    actor("snow_white", "snow_white", 760.0, 616.0, 760.0, 624.0, 7.0, 1.0, Some(ActingPreset::CollapseSleep)),
                    make_dwarf(0, 230.0, 626.0, 320.0, 626.0, 10.0, ActingPreset::WalkParade),
                ],
                dialogue: vec![DialogueCue {
                    speaker: "narrator".to_string(),
                    text: "第一次扮作卖丝带的老婆婆勒昏公主，幸好小矮人赶回解开丝带救了她。".to_string(),
                    from: 0.3,
                    to: 4.1,
                }],
            },
            StoryboardShot {
                id: "s10_disguise_comb".to_string(),
                act: 3,
                title: "二骗：毒梳子晕倒".to_string(),
                location: LocationKind::CottageMeadow,
                custom_location: None,
                mood: Mood::PoisonEerie,
                shot_type: ShotType::MediumTwoShot,
                duration: 4.4,
                actors: vec![
                    actor("queen_comb", "queen", 450.0, 616.0, 515.0, 616.0, 5.0, 1.02, Some(ActingPreset::OfferApple)),
                    actor("poison_comb", "poison_comb", 625.0, 540.0, 680.0, 510.0, 12.0, 0.85, None),
                    actor("snow_white", "snow_white", 770.0, 616.0, 770.0, 624.0, 7.0, 1.0, Some(ActingPreset::CollapseSleep)),
                    make_dwarf(1, 980.0, 626.0, 890.0, 626.0, 10.0, ActingPreset::WalkParade),
                ],
                dialogue: vec![DialogueCue {
                    speaker: "narrator".to_string(),
                    text: "第二次假扮卖梳子妇人递上毒梳，公主一梳便晕倒，小矮人取下梳子又救醒她。".to_string(),
                    from: 0.3,
                    to: 4.1,
                }],
            },
            StoryboardShot {
                id: "s11_disguise_apple".to_string(),
                act: 3,
                title: "三骗：半红半白毒苹果".to_string(),
                location: LocationKind::PoisonShadow,
                custom_location: None,
                mood: Mood::PoisonEerie,
                shot_type: ShotType::ExtremeCloseUp,
                duration: 4.8,
                actors: vec![
                    actor("queen_farmer", "queen", 460.0, 615.0, 510.0, 615.0, 4.0, 1.04, Some(ActingPreset::OfferApple)),
                    actor("poison_apple", "apple", 635.0, 535.0, 705.0, 550.0, 16.0, 0.72, None),
                    actor("snow_white", "snow_white", 785.0, 615.0, 785.0, 628.0, 8.0, 1.0, Some(ActingPreset::CollapseSleep)),
                ],
                dialogue: vec![DialogueCue {
                    speaker: "narrator".to_string(),
                    text: "第三次农妇递上半红半白的毒苹果，公主咬下红的一边，立刻倒地失去呼吸。".to_string(),
                    from: 0.3,
                    to: 4.5,
                }],
            },
            StoryboardShot {
                id: "s12_glass_coffin".to_string(),
                act: 3,
                title: "山巅透明玻璃棺".to_string(),
                location: LocationKind::CottageMeadow,
                custom_location: None,
                mood: Mood::MoonlitGrief,
                shot_type: ShotType::WideEstablishing,
                duration: 4.4,
                actors: s12_actors,
                dialogue: vec![DialogueCue {
                    speaker: "narrator".to_string(),
                    text: "小矮人舍不得埋葬她，造了一口透明玻璃棺材抬到山上日夜守候。".to_string(),
                    from: 0.3,
                    to: 4.1,
                }],
            },
            StoryboardShot {
                id: "s13_prince_stumble_awakening".to_string(),
                act: 4,
                title: "王子路过与绊倒重生".to_string(),
                location: LocationKind::DawnGlade,
                custom_location: None,
                mood: Mood::DawnAwakening,
                shot_type: ShotType::MediumTwoShot,
                duration: 5.0,
                actors: vec![
                    actor("prince", "prince", 435.0, 618.0, 505.0, 618.0, 7.0, 1.04, Some(ActingPreset::StandRegal)),
                    actor("glass_coffin", "glass_coffin", 730.0, 622.0, 745.0, 622.0, 10.0, 1.05, None),
                    actor("snow_white", "snow_white", 735.0, 600.0, 735.0, 612.0, 8.0, 1.0, Some(ActingPreset::AwakenSmile)),
                    actor("dislodged_apple", "apple", 790.0, 565.0, 870.0, 632.0, 15.0, 0.4, None),
                ],
                dialogue: vec![DialogueCue {
                    speaker: "narrator".to_string(),
                    text: "王子爱上玻璃棺里的公主。仆人抬棺绊倒震出喉咙里的毒苹果，白雪公主活了过来！".to_string(),
                    from: 0.3,
                    to: 4.6,
                }],
            },
            StoryboardShot {
                id: "s14_wedding_iron_shoes".to_string(),
                act: 4,
                title: "婚礼与烧红铁舞鞋".to_string(),
                location: LocationKind::CastleMirrorHall,
                custom_location: None,
                mood: Mood::JealousCrimson,
                shot_type: ShotType::MediumTwoShot,
                duration: 4.8,
                actors: vec![
                    actor("magic_mirror", "magic_mirror", 320.0, 595.0, 320.0, 595.0, 2.0, 0.96, None),
                    actor("queen", "queen", 640.0, 615.0, 690.0, 630.0, 8.0, 1.04, Some(ActingPreset::CollapseSleep)),
                    actor("iron_shoes", "iron_shoes", 660.0, 636.0, 695.0, 636.0, 12.0, 1.0, None),
                ],
                dialogue: vec![DialogueCue {
                    speaker: "narrator".to_string(),
                    text: "盛大婚礼上魔镜说新娘最美，恶毒王后被迫穿上烧红的铁舞鞋一直跳到倒下。".to_string(),
                    from: 0.3,
                    to: 4.4,
                }],
            },
            StoryboardShot {
                id: "s15_happily_ever_after".to_string(),
                act: 4,
                title: "幸福地生活在一起".to_string(),
                location: LocationKind::DawnGlade,
                custom_location: None,
                mood: Mood::JoyfulFinale,
                shot_type: ShotType::PullBackFinale,
                duration: 5.0,
                actors: s15_actors,
                dialogue: vec![DialogueCue {
                    speaker: "snow_white".to_string(),
                    text: "谢谢七个小矮人，我们终于幸福地生活在一起啦！".to_string(),
                    from: 0.4,
                    to: 4.5,
                }],
            },
        ],
    }
}
