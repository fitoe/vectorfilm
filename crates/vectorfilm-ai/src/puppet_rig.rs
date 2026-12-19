use vectorfilm_core::vector::{
    GradientStop, LayerFilter, LoopMode, VectorDeform, VectorFill, VectorShape, VectorStroke,
    VectorSymbol,
};
use vectorfilm_core::{
    Animated, BlendMode, Easing, Keyframe, Keyframes, Layer, Transform, Visibility,
};

/// Articulated skeletal performance modes for multi-layer Flash MovieClip puppets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PuppetAction {
    StandBreathe,
    WalkStride,
    RunDash,
    SlashStrike,
    KneelSetback,
    VictoryRaise,
}

fn ink_stroke(color: [u8; 4], width: f32) -> VectorStroke {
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

fn grad_fill(
    c0: [u8; 4],
    c1: [u8; 4],
    start: [f32; 2],
    end: [f32; 2],
) -> VectorFill {
    VectorFill::LinearGradient {
        start,
        end,
        color_start: Animated::Static(c0),
        color_end: Animated::Static(c1),
        stops: vec![
            GradientStop {
                offset: 0.0,
                color: Animated::Static(c0),
            },
            GradientStop {
                offset: 1.0,
                color: Animated::Static(c1),
            },
        ],
    }
}

fn kf<T>(time: f32, value: T, easing: Easing) -> Keyframe<T> {
    Keyframe {
        time,
        value,
        easing,
    }
}

fn anim_f32(kfs: Vec<Keyframe<f32>>) -> Animated<f32> {
    Animated::Keyframes(Keyframes { keyframes: kfs })
}

fn anim_vec2(kfs: Vec<Keyframe<[f32; 2]>>) -> Animated<[f32; 2]> {
    Animated::Keyframes(Keyframes { keyframes: kfs })
}

fn mk_part_layer(
    id: &str,
    parent: Option<&str>,
    dur: f32,
    d: &str,
    fill: Option<VectorFill>,
    stroke: Option<VectorStroke>,
    pos: Animated<[f32; 2]>,
    rot: Animated<f32>,
    scale: Animated<[f32; 2]>,
    deforms: Vec<VectorDeform>,
    filters: Vec<LayerFilter>,
    blend_mode: BlendMode,
) -> Layer {
    Layer {
        id: id.to_string(),
        parent: parent.map(|s| s.to_string()),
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
            d: Some(d.to_string()),
            path_keyframes: Vec::new(),
            loop_mode: LoopMode::None,
            fill,
            stroke,
            deforms,
        }),
        symbol_instance: None,
        follow_path: None,
        clip_mask_d: None,
        is_mask: false,
        masked_by: None,
        filters,
        screen_space: false,
        asset: String::new(),
        transform: Transform {
            position: pos,
            scale,
            rotation: rot,
            opacity: Animated::Static(1.0),
            z: Animated::Static(0.0),
            rotation_x: Animated::Static(0.0),
            rotation_y: Animated::Static(0.0),
        },
        visibility: Visibility { from: 0.0, to: dur },
        text: None,
        particles: None,
        clip_rect: None,
        anchor: Default::default(),
        behaviors: Vec::new(),
        blend_mode,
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

/// Builds a TRUE 11-layer hierarchical Flash MovieClip articulated Cat-Samurai puppet!
/// Joints genuinely rotate & animate (contact shadow, billowing scarf, striding legs,
/// breathing torso, turning head, blinking eyes, lip-moving mouth, swinging sword arm + glowing katana).
pub fn build_articulated_samurai_clip(
    id: &str,
    action: PuppetAction,
    is_rival: bool,
    talking: bool,
) -> VectorSymbol {
    let dur = 1.6_f32;
    let ink = Some(ink_stroke([8, 10, 22, 255], 2.2));
    let face_dir = if is_rival { -1.0_f32 } else { 1.0_f32 };

    // Action-driven skeletal joint keyframes
    let (torso_y, torso_rot, leg_f_rot, leg_b_rot, arm_s_rot, head_rot) = match action {
        PuppetAction::StandBreathe => (
            anim_vec2(vec![
                kf(0.0, [0.0, -96.0], Easing::EaseInOut),
                kf(0.8, [0.0, -101.0], Easing::EaseInOut),
                kf(dur, [0.0, -96.0], Easing::EaseInOut),
            ]),
            anim_f32(vec![
                kf(0.0, face_dir * 2.0, Easing::EaseInOut),
                kf(0.8, face_dir * 4.5, Easing::EaseInOut),
                kf(dur, face_dir * 2.0, Easing::EaseInOut),
            ]),
            Animated::Static(face_dir * 8.0),
            Animated::Static(-face_dir * 10.0),
            anim_f32(vec![
                kf(0.0, face_dir * 12.0, Easing::EaseInOut),
                kf(0.8, face_dir * 18.0, Easing::EaseInOut),
                kf(dur, face_dir * 12.0, Easing::EaseInOut),
            ]),
            anim_f32(vec![
                kf(0.0, -face_dir * 2.0, Easing::EaseInOut),
                kf(0.8, face_dir * 3.0, Easing::EaseInOut),
                kf(dur, -face_dir * 2.0, Easing::EaseInOut),
            ]),
        ),
        PuppetAction::WalkStride => (
            anim_vec2(vec![
                kf(0.0, [0.0, -95.0], Easing::EaseInOut),
                kf(0.4, [0.0, -104.0], Easing::EaseInOut),
                kf(0.8, [0.0, -95.0], Easing::EaseInOut),
                kf(1.2, [0.0, -104.0], Easing::EaseInOut),
                kf(dur, [0.0, -95.0], Easing::EaseInOut),
            ]),
            anim_f32(vec![
                kf(0.0, face_dir * 7.0, Easing::EaseInOut),
                kf(0.8, face_dir * 10.0, Easing::EaseInOut),
                kf(dur, face_dir * 7.0, Easing::EaseInOut),
            ]),
            anim_f32(vec![
                kf(0.0, face_dir * 28.0, Easing::EaseInOut),
                kf(0.8, -face_dir * 26.0, Easing::EaseInOut),
                kf(dur, face_dir * 28.0, Easing::EaseInOut),
            ]),
            anim_f32(vec![
                kf(0.0, -face_dir * 26.0, Easing::EaseInOut),
                kf(0.8, face_dir * 28.0, Easing::EaseInOut),
                kf(dur, -face_dir * 26.0, Easing::EaseInOut),
            ]),
            anim_f32(vec![
                kf(0.0, -face_dir * 15.0, Easing::EaseInOut),
                kf(0.8, face_dir * 18.0, Easing::EaseInOut),
                kf(dur, -face_dir * 15.0, Easing::EaseInOut),
            ]),
            Animated::Static(face_dir * 3.0),
        ),
        PuppetAction::RunDash => (
            anim_vec2(vec![
                kf(0.0, [0.0, -90.0], Easing::EaseOut),
                kf(0.4, [0.0, -106.0], Easing::EaseInOut),
                kf(0.8, [0.0, -90.0], Easing::EaseOut),
                kf(1.2, [0.0, -106.0], Easing::EaseInOut),
                kf(dur, [0.0, -90.0], Easing::EaseOut),
            ]),
            Animated::Static(face_dir * 22.0),
            anim_f32(vec![
                kf(0.0, face_dir * 44.0, Easing::EaseInOut),
                kf(0.4, -face_dir * 40.0, Easing::EaseInOut),
                kf(0.8, face_dir * 44.0, Easing::EaseInOut),
                kf(1.2, -face_dir * 40.0, Easing::EaseInOut),
                kf(dur, face_dir * 44.0, Easing::EaseInOut),
            ]),
            anim_f32(vec![
                kf(0.0, -face_dir * 40.0, Easing::EaseInOut),
                kf(0.4, face_dir * 44.0, Easing::EaseInOut),
                kf(0.8, -face_dir * 40.0, Easing::EaseInOut),
                kf(1.2, face_dir * 44.0, Easing::EaseInOut),
                kf(dur, -face_dir * 40.0, Easing::EaseInOut),
            ]),
            anim_f32(vec![
                kf(0.0, -face_dir * 38.0, Easing::EaseOut),
                kf(0.8, -face_dir * 20.0, Easing::EaseInOut),
                kf(dur, -face_dir * 38.0, Easing::EaseOut),
            ]),
            Animated::Static(-face_dir * 8.0),
        ),
        PuppetAction::SlashStrike => (
            anim_vec2(vec![
                kf(0.0, [-face_dir * 12.0, -96.0], Easing::EaseIn),
                kf(0.35, [face_dir * 22.0, -108.0], Easing::EaseOut),
                kf(0.95, [face_dir * 16.0, -94.0], Easing::EaseInOut),
                kf(dur, [0.0, -96.0], Easing::EaseOut),
            ]),
            anim_f32(vec![
                kf(0.0, -face_dir * 18.0, Easing::EaseIn),
                kf(0.35, face_dir * 28.0, Easing::EaseOut),
                kf(1.0, face_dir * 14.0, Easing::EaseInOut),
                kf(dur, face_dir * 4.0, Easing::EaseOut),
            ]),
            Animated::Static(face_dir * 32.0),
            Animated::Static(-face_dir * 36.0),
            // Real articulated sword-arm wind-up (-82°) -> explosive strike (+68°)!
            anim_f32(vec![
                kf(0.0, -face_dir * 82.0, Easing::EaseIn),
                kf(0.32, face_dir * 68.0, Easing::EaseOut),
                kf(0.95, face_dir * 46.0, Easing::EaseInOut),
                kf(dur, face_dir * 15.0, Easing::EaseOut),
            ]),
            anim_f32(vec![
                kf(0.0, face_dir * 12.0, Easing::EaseIn),
                kf(0.35, -face_dir * 14.0, Easing::EaseOut),
                kf(dur, 0.0, Easing::EaseOut),
            ]),
        ),
        PuppetAction::KneelSetback => (
            anim_vec2(vec![
                kf(0.0, [0.0, -92.0], Easing::EaseOut),
                kf(0.45, [-face_dir * 18.0, -68.0], Easing::EaseOut),
                kf(dur, [-face_dir * 14.0, -72.0], Easing::EaseInOut),
            ]),
            anim_f32(vec![
                kf(0.0, -face_dir * 12.0, Easing::EaseOut),
                kf(0.45, face_dir * 24.0, Easing::EaseOut),
                kf(dur, face_dir * 18.0, Easing::EaseInOut),
            ]),
            Animated::Static(face_dir * 48.0),
            Animated::Static(-face_dir * 52.0),
            Animated::Static(face_dir * 42.0),
            Animated::Static(face_dir * 16.0),
        ),
        PuppetAction::VictoryRaise => (
            anim_vec2(vec![
                kf(0.0, [0.0, -96.0], Easing::EaseInOut),
                kf(0.8, [0.0, -102.0], Easing::EaseInOut),
                kf(dur, [0.0, -96.0], Easing::EaseInOut),
            ]),
            Animated::Static(-face_dir * 4.0),
            Animated::Static(face_dir * 6.0),
            Animated::Static(-face_dir * 8.0),
            anim_f32(vec![
                kf(0.0, -face_dir * 38.0, Easing::EaseInOut),
                kf(0.8, -face_dir * 52.0, Easing::EaseInOut),
                kf(dur, -face_dir * 38.0, Easing::EaseInOut),
            ]),
            anim_f32(vec![
                kf(0.0, -face_dir * 5.0, Easing::EaseInOut),
                kf(0.8, -face_dir * 9.0, Easing::EaseInOut),
                kf(dur, -face_dir * 5.0, Easing::EaseInOut),
            ]),
        ),
    };

    // Eye blink animation (squash Y to 0.08 briefly at t=0.65s)
    let eye_scale = anim_vec2(vec![
        kf(0.0, [1.0, 1.0], Easing::Step),
        kf(0.60, [1.0, 1.0], Easing::EaseIn),
        kf(0.67, [1.0, 0.08], Easing::EaseOut),
        kf(0.76, [1.0, 1.0], Easing::Step),
        kf(dur, [1.0, 1.0], Easing::Linear),
    ]);

    // Mouth lip-sync motion when speaking
    let mouth_scale = if talking {
        anim_vec2(vec![
            kf(0.0, [1.0, 0.3], Easing::EaseInOut),
            kf(0.22, [1.1, 1.4], Easing::EaseInOut),
            kf(0.45, [0.9, 0.4], Easing::EaseInOut),
            kf(0.72, [1.2, 1.6], Easing::EaseInOut),
            kf(1.05, [0.95, 0.35], Easing::EaseInOut),
            kf(1.32, [1.15, 1.3], Easing::EaseInOut),
            kf(dur, [1.0, 0.3], Easing::EaseInOut),
        ])
    } else {
        Animated::Static([1.0, 0.25])
    };

    let (coat_a, coat_b, scarf_a, scarf_b, blade_a, blade_b, visor_col) = if is_rival {
        (
            [48, 22, 42, 255],
            [18, 12, 28, 255],
            [153, 27, 27, 255],
            [48, 12, 24, 255],
            [253, 186, 116, 255],
            [234, 88, 12, 255],
            [251, 113, 133, 255],
        )
    } else {
        (
            [79, 70, 229, 255],
            [24, 22, 66, 255],
            [244, 63, 94, 255],
            [136, 19, 55, 255],
            [244, 114, 182, 255],
            [192, 38, 211, 255],
            [56, 189, 248, 255],
        )
    };

    let mut layers = Vec::new();

    // 1. Grounded elliptical contact shadow (grounds character firmly on rooftop!)
    layers.push(mk_part_layer(
        "contact_shadow",
        None,
        dur,
        "M -58 0 A 58 14 0 1 0 58 0 A 58 14 0 1 0 -58 0 Z",
        Some(VectorFill::Solid {
            color: Animated::Static([4, 6, 14, 175]),
        }),
        None,
        Animated::Static([0.0, 2.0]),
        Animated::Static(0.0),
        Animated::Static([1.0, 1.0]),
        Vec::new(),
        vec![LayerFilter::Blur { radius: 6.0 }],
        BlendMode::Normal,
    ));

    // 2. Back leg (pivoted at hip [0, -92])
    layers.push(mk_part_layer(
        "leg_back",
        None,
        dur,
        "M -14 0 L 10 0 L 14 52 L 22 92 L -14 92 L -18 48 Z",
        Some(grad_fill([45, 55, 78, 255], [15, 20, 36, 255], [0.0, 0.0], [0.0, 92.0])),
        ink.clone(),
        Animated::Static([-face_dir * 12.0, -92.0]),
        leg_b_rot,
        Animated::Static([1.0, 1.0]),
        Vec::new(),
        Vec::new(),
        BlendMode::Normal,
    ));

    // 3. Billowing cape/scarf parented to torso with live Wave physics!
    let cape_d = if is_rival {
        "M 10 -48 Q 78 -56 132 -12 Q 102 18 128 52 Q 62 32 16 14 Z"
    } else {
        "M -10 -48 Q -78 -58 -134 -18 Q -104 14 -136 42 Q -68 24 -18 4 Z"
    };
    layers.push(mk_part_layer(
        "cape",
        Some("torso"),
        dur,
        cape_d,
        Some(grad_fill(scarf_a, scarf_b, [-120.0, -50.0], [120.0, 50.0])),
        ink.clone(),
        Animated::Static([0.0, 0.0]),
        Animated::Static(0.0),
        Animated::Static([1.0, 1.0]),
        vec![VectorDeform::Wave {
            amplitude: 8.5,
            frequency: 0.032,
            speed: 6.5,
            vertical: false,
        }],
        Vec::new(),
        BlendMode::Normal,
    ));

    // 4. Front leg (pivoted at hip [0, -92])
    layers.push(mk_part_layer(
        "leg_front",
        None,
        dur,
        "M -12 0 L 14 0 L 18 50 L 26 92 L -10 92 L -14 50 Z",
        Some(grad_fill([71, 85, 105, 255], [24, 32, 52, 255], [0.0, 0.0], [0.0, 92.0])),
        ink.clone(),
        Animated::Static([face_dir * 10.0, -92.0]),
        leg_f_rot,
        Animated::Static([1.0, 1.0]),
        Vec::new(),
        Vec::new(),
        BlendMode::Normal,
    ));

    // 5. Torso (center root for upper body hierarchy!)
    layers.push(mk_part_layer(
        "torso",
        None,
        dur,
        "M -30 -56 Q 0 -64 30 -56 L 44 36 Q 16 48 0 34 Q -18 48 -44 36 Z",
        Some(grad_fill(coat_a, coat_b, [-30.0, -60.0], [34.0, 44.0])),
        ink.clone(),
        torso_y,
        torso_rot,
        Animated::Static([1.0, 1.0]),
        Vec::new(),
        Vec::new(),
        BlendMode::Normal,
    ));

    // 6. Chest armor plate (parented to torso)
    layers.push(mk_part_layer(
        "chest_plate",
        Some("torso"),
        dur,
        "M -20 -52 L 20 -52 L 16 4 L -16 4 Z",
        Some(grad_fill(
            if is_rival { [78, 32, 52, 255] } else { [226, 232, 240, 255] },
            if is_rival { [28, 16, 32, 255] } else { [100, 116, 139, 255] },
            [-20.0, -52.0],
            [20.0, 4.0],
        )),
        ink.clone(),
        Animated::Static([0.0, 0.0]),
        Animated::Static(0.0),
        Animated::Static([1.0, 1.0]),
        Vec::new(),
        Vec::new(),
        BlendMode::Normal,
    ));

    // 7. Head (parented to torso at neck [0, -62])
    let head_d = if is_rival {
        // Iconic wide ronin kasa hat + shadowed face silhouette
        "M -78 -24 Q 0 -86 78 -24 Q 24 -12 20 8 Q 0 18 -20 8 Q -24 -12 -78 -24 Z"
    } else {
        // Stylized anime feline warrior head with sculpted cat ears
        "M -26 -38 L -38 -76 L -8 -48 Q 0 -54 8 -48 L 38 -76 L 26 -38 L 32 -12 Q 20 8 0 10 Q -20 8 -32 -12 Z"
    };
    layers.push(mk_part_layer(
        "head",
        Some("torso"),
        dur,
        head_d,
        Some(grad_fill(
            if is_rival { [136, 19, 55, 255] } else { [248, 250, 252, 255] },
            if is_rival { [24, 14, 30, 255] } else { [186, 200, 224, 255] },
            [0.0, -76.0],
            [0.0, 10.0],
        )),
        ink.clone(),
        Animated::Static([0.0, -62.0]),
        head_rot,
        Animated::Static([1.0, 1.0]),
        Vec::new(),
        Vec::new(),
        BlendMode::Normal,
    ));

    // 8. Animated blinking eyes / visor (parented to head!)
    let eye_d = if is_rival {
        "M -14 -5 L -3 -2 L -12 2 Z M 14 -5 L 3 -2 L 12 2 Z"
    } else {
        "M -22 -24 Q 0 -28 22 -24 L 19 -12 Q 0 -9 -19 -12 Z"
    };
    layers.push(mk_part_layer(
        "eyes_blink",
        Some("head"),
        dur,
        eye_d,
        Some(VectorFill::Solid {
            color: Animated::Static(visor_col),
        }),
        None,
        Animated::Static([face_dir * 4.0, 0.0]),
        Animated::Static(0.0),
        eye_scale,
        Vec::new(),
        vec![LayerFilter::Glow {
            color: Animated::Static(visor_col),
            blur: 8.0,
            strength: 1.0,
        }],
        BlendMode::Normal,
    ));

    // 9. Animated lip-sync mouth (parented to head!)
    layers.push(mk_part_layer(
        "mouth_viseme",
        Some("head"),
        dur,
        "M -8 -2 Q 0 6 8 -2 Q 0 1 -8 -2 Z",
        Some(VectorFill::Solid {
            color: Animated::Static(if is_rival { [244, 63, 94, 220] } else { [30, 41, 59, 240] }),
        }),
        None,
        Animated::Static([face_dir * 4.0, -1.0]),
        Animated::Static(0.0),
        mouth_scale,
        Vec::new(),
        Vec::new(),
        BlendMode::Normal,
    ));

    // 10. Articulated Sword Arm (pivoted at shoulder [face_dir * 22, -46])
    let arm_d = if is_rival {
        "M 0 -8 L -48 8 L -52 22 L -4 10 Z"
    } else {
        "M 0 -8 L 48 8 L 52 22 L 4 10 Z"
    };
    layers.push(mk_part_layer(
        "arm_sword",
        Some("torso"),
        dur,
        arm_d,
        Some(grad_fill(coat_a, coat_b, [0.0, -8.0], [face_dir * 52.0, 22.0])),
        ink.clone(),
        Animated::Static([face_dir * 20.0, -44.0]),
        arm_s_rot,
        Animated::Static([1.0, 1.0]),
        Vec::new(),
        Vec::new(),
        BlendMode::Normal,
    ));

    // 11. Glowing Plasma Katana (parented to arm_sword hand tip so it physically swings!)
    let blade_d = if is_rival {
        "M 0 0 L -142 -68 L -136 -78 L 8 -10 Z"
    } else {
        "M 0 0 L 142 -68 L 136 -78 L -8 -10 Z"
    };
    layers.push(mk_part_layer(
        "katana_blade",
        Some("arm_sword"),
        dur,
        blade_d,
        Some(grad_fill(blade_a, blade_b, [0.0, 0.0], [face_dir * 142.0, -78.0])),
        Some(ink_stroke([255, 255, 255, 235], 1.6)),
        Animated::Static([face_dir * 46.0, 14.0]),
        Animated::Static(0.0),
        Animated::Static([1.0, 1.0]),
        Vec::new(),
        vec![LayerFilter::Glow {
            color: Animated::Static(blade_a),
            blur: 14.0,
            strength: 1.0,
        }],
        BlendMode::Normal,
    ));

    VectorSymbol {
        id: id.to_string(),
        duration: dur,
        default_slots: std::collections::HashMap::new(),
            glyph_runs: Vec::new(),
parts: Vec::new(),
        layers,
    }
}

/// Macro Insert 1: Tight close-up of the glowing Memory Lantern swaying in the rain.
pub fn build_macro_lantern_clip() -> VectorSymbol {
    let dur = 1.4_f32;
    let ink = Some(ink_stroke([16, 12, 18, 255], 3.5));
    let sway = anim_f32(vec![
        kf(0.0, -6.0, Easing::EaseInOut),
        kf(0.7, 7.0, Easing::EaseInOut),
        kf(dur, -6.0, Easing::EaseInOut),
    ]);
    let pulse = anim_vec2(vec![
        kf(0.0, [0.95, 0.95], Easing::EaseInOut),
        kf(0.7, [1.14, 1.14], Easing::EaseInOut),
        kf(dur, [0.95, 0.95], Easing::EaseInOut),
    ]);
    VectorSymbol {
        id: "macro_lantern".to_string(),
        duration: dur,
        default_slots: std::collections::HashMap::new(),
            glyph_runs: Vec::new(),
parts: Vec::new(),
        layers: vec![
            mk_part_layer(
                "lantern_pivot",
                None,
                dur,
                "M -14 -240 L 14 -240 L 10 -180 L -10 -180 Z",
                Some(VectorFill::Solid { color: Animated::Static([30, 41, 59, 255]) }),
                ink.clone(),
                Animated::Static([0.0, 0.0]),
                sway,
                Animated::Static([1.0, 1.0]),
                Vec::new(),
                Vec::new(),
                BlendMode::Normal,
            ),
            mk_part_layer(
                "lantern_halo",
                Some("lantern_pivot"),
                dur,
                "M -190 -40 A 190 190 0 1 0 190 -40 A 190 190 0 1 0 -190 -40 Z",
                Some(VectorFill::Solid { color: Animated::Static([254, 240, 138, 72]) }),
                None,
                Animated::Static([0.0, 0.0]),
                Animated::Static(0.0),
                pulse,
                Vec::new(),
                vec![LayerFilter::Blur { radius: 24.0 }],
                BlendMode::Add,
            ),
            mk_part_layer(
                "lantern_tassel",
                Some("lantern_pivot"),
                dur,
                "M -22 108 L 22 108 L 38 255 Q 0 280 -34 250 Z",
                Some(grad_fill([244, 63, 94, 255], [136, 19, 55, 255], [0.0, 108.0], [0.0, 270.0])),
                ink.clone(),
                Animated::Static([0.0, 0.0]),
                Animated::Static(0.0),
                Animated::Static([1.0, 1.0]),
                vec![VectorDeform::Wave { amplitude: 12.0, frequency: 0.025, speed: 5.5, vertical: false }],
                Vec::new(),
                BlendMode::Normal,
            ),
            mk_part_layer(
                "lantern_glass",
                Some("lantern_pivot"),
                dur,
                "M -88 -172 Q 0 -206 88 -172 Q 134 -42 82 96 Q 0 128 -82 96 Q -134 -42 -88 -172 Z",
                Some(grad_fill([255, 251, 235, 255], [245, 158, 11, 255], [0.0, -190.0], [0.0, 115.0])),
                ink.clone(),
                Animated::Static([0.0, 0.0]),
                Animated::Static(0.0),
                Animated::Static([1.0, 1.0]),
                Vec::new(),
                vec![LayerFilter::Glow { color: Animated::Static([251, 191, 36, 195]), blur: 20.0, strength: 1.0 }],
                BlendMode::Normal,
            ),
            mk_part_layer(
                "lantern_core",
                Some("lantern_pivot"),
                dur,
                "M 0 -105 L 44 -42 L 0 22 L -44 -42 Z",
                Some(VectorFill::Solid { color: Animated::Static([255, 255, 255, 250]) }),
                None,
                Animated::Static([0.0, 0.0]),
                Animated::Static(0.0),
                Animated::Static([1.0, 1.0]),
                Vec::new(),
                Vec::new(),
                BlendMode::Normal,
            ),
            mk_part_layer(
                "lantern_ribs",
                Some("lantern_pivot"),
                dur,
                "M -94 -182 L 94 -182 L 106 -156 L -106 -156 Z M -86 90 L 86 90 L 76 116 L -76 116 Z",
                Some(grad_fill([71, 85, 105, 255], [15, 23, 42, 255], [0.0, -182.0], [0.0, 116.0])),
                ink,
                Animated::Static([0.0, 0.0]),
                Animated::Static(0.0),
                Animated::Static([1.0, 1.0]),
                Vec::new(),
                Vec::new(),
                BlendMode::Normal,
            ),
        ],
    }
}

/// Macro Insert 2: Low-angle cyber boot stomping into a glowing neon rooftop puddle!
pub fn build_macro_boot_splash_clip() -> VectorSymbol {
    let dur = 1.0_f32;
    let ink = Some(ink_stroke([8, 10, 22, 255], 3.5));
    VectorSymbol {
        id: "macro_boot_splash".to_string(),
        duration: dur,
        default_slots: std::collections::HashMap::new(),
            glyph_runs: Vec::new(),
parts: Vec::new(),
        layers: vec![
            mk_part_layer(
                "puddle_ripple",
                None,
                dur,
                "M -260 40 A 260 42 0 1 0 260 40 A 260 42 0 1 0 -260 40 Z",
                None,
                Some(ink_stroke([56, 189, 248, 220], 6.0)),
                Animated::Static([0.0, 110.0]),
                Animated::Static(0.0),
                anim_vec2(vec![
                    kf(0.0, [0.25, 0.25], Easing::EaseOut),
                    kf(0.35, [0.35, 0.35], Easing::EaseOut),
                    kf(dur, [1.55, 1.45], Easing::EaseOut),
                ]),
                Vec::new(),
                vec![LayerFilter::Glow { color: Animated::Static([56, 189, 248, 210]), blur: 12.0, strength: 1.0 }],
                BlendMode::Add,
            ),
            mk_part_layer(
                "boot_stomp",
                None,
                dur,
                "M -110 -320 L 45 -320 L 65 -60 L 210 10 L 210 95 L -135 95 L -120 -60 Z",
                Some(grad_fill([71, 85, 105, 255], [15, 23, 42, 255], [-110.0, -320.0], [180.0, 95.0])),
                ink,
                anim_vec2(vec![
                    kf(0.0, [0.0, -140.0], Easing::EaseIn),
                    kf(0.32, [0.0, 26.0], Easing::EaseOut),
                    kf(dur, [0.0, 20.0], Easing::EaseOut),
                ]),
                anim_f32(vec![
                    kf(0.0, -14.0, Easing::EaseIn),
                    kf(0.32, 0.0, Easing::EaseOut),
                    kf(dur, 0.0, Easing::Linear),
                ]),
                Animated::Static([1.0, 1.0]),
                Vec::new(),
                Vec::new(),
                BlendMode::Normal,
            ),
            mk_part_layer(
                "splash_crown",
                None,
                dur,
                "M -220 90 Q -140 -60 -80 40 Q -15 -90 25 35 Q 110 -75 235 85 L 180 120 L -180 120 Z",
                Some(grad_fill([186, 230, 253, 215], [56, 189, 248, 120], [0.0, -80.0], [0.0, 120.0])),
                None,
                Animated::Static([0.0, 20.0]),
                Animated::Static(0.0),
                anim_vec2(vec![
                    kf(0.0, [0.1, 0.05], Easing::Step),
                    kf(0.30, [0.2, 0.1], Easing::EaseOut),
                    kf(0.62, [1.25, 1.15], Easing::EaseOut),
                    kf(dur, [1.5, 0.6], Easing::EaseIn),
                ]),
                Vec::new(),
                vec![LayerFilter::Glow { color: Animated::Static([125, 211, 252, 180]), blur: 10.0, strength: 1.0 }],
                BlendMode::Screen,
            ),
        ],
    }
}

/// Macro Insert 3: Anime horizontal ECU of Cat-Samurai's glowing visor & narrowing fierce eyes!
pub fn build_macro_eyes_visor_clip() -> VectorSymbol {
    let dur = 1.0_f32;
    let ink = Some(ink_stroke([8, 10, 22, 255], 4.0));
    VectorSymbol {
        id: "macro_eyes_visor".to_string(),
        duration: dur,
        default_slots: std::collections::HashMap::new(),
            glyph_runs: Vec::new(),
parts: Vec::new(),
        layers: vec![
            mk_part_layer(
                "face_band",
                None,
                dur,
                "M -520 -180 L 520 -180 L 480 180 L -480 180 Z",
                Some(grad_fill([226, 232, 240, 255], [148, 163, 184, 255], [0.0, -180.0], [0.0, 180.0])),
                ink.clone(),
                Animated::Static([0.0, 0.0]),
                Animated::Static(0.0),
                Animated::Static([1.0, 1.0]),
                Vec::new(),
                Vec::new(),
                BlendMode::Normal,
            ),
            mk_part_layer(
                "visor_frame",
                None,
                dur,
                "M -460 -86 Q 0 -132 460 -86 L 410 74 Q 0 112 -410 74 Z",
                Some(grad_fill([56, 189, 248, 255], [30, 58, 138, 255], [-460.0, -100.0], [460.0, 100.0])),
                ink,
                Animated::Static([0.0, 0.0]),
                Animated::Static(0.0),
                Animated::Static([1.0, 1.0]),
                Vec::new(),
                vec![LayerFilter::Glow { color: Animated::Static([56, 189, 248, 220]), blur: 24.0, strength: 1.0 }],
                BlendMode::Normal,
            ),
            // Fierce glowing feline eyes narrowing with determination!
            mk_part_layer(
                "fierce_eyes",
                None,
                dur,
                "M -290 -18 L -95 -6 L -120 34 L -265 24 Z M 290 -18 L 95 -6 L 120 34 L 265 24 Z",
                Some(VectorFill::Solid { color: Animated::Static([255, 255, 255, 250]) }),
                None,
                Animated::Static([0.0, 0.0]),
                Animated::Static(0.0),
                anim_vec2(vec![
                    kf(0.0, [1.0, 1.15], Easing::EaseInOut),
                    kf(0.45, [1.05, 0.55], Easing::EaseOut),
                    kf(dur, [1.08, 0.65], Easing::EaseInOut),
                ]),
                Vec::new(),
                vec![LayerFilter::Glow { color: Animated::Static([186, 230, 253, 240]), blur: 18.0, strength: 1.0 }],
                BlendMode::Add,
            ),
            // Sweeping specular lens flare across visor
            mk_part_layer(
                "visor_glint_sweep",
                None,
                dur,
                "M -80 -120 L 20 -120 L -60 120 L -160 120 Z",
                Some(VectorFill::Solid { color: Animated::Static([255, 255, 255, 185]) }),
                None,
                anim_vec2(vec![
                    kf(0.0, [-360.0, 0.0], Easing::EaseOut),
                    kf(dur, [380.0, 0.0], Easing::EaseOut),
                ]),
                Animated::Static(0.0),
                Animated::Static([1.0, 1.0]),
                Vec::new(),
                Vec::new(),
                BlendMode::Add,
            ),
        ],
    }
}

/// Macro Insert 4: High-speed close-up of locked magenta & ember plasma blades clashing!
pub fn build_macro_blade_clash_clip() -> VectorSymbol {
    let dur = 0.8_f32;
    VectorSymbol {
        id: "macro_blade_clash".to_string(),
        duration: dur,
        default_slots: std::collections::HashMap::new(),
            glyph_runs: Vec::new(),
parts: Vec::new(),
        layers: vec![
            mk_part_layer(
                "blade_magenta",
                None,
                dur,
                "M -560 220 L 540 -260 L 560 -210 L -520 270 Z",
                Some(grad_fill([244, 114, 182, 255], [192, 38, 211, 255], [-500.0, 220.0], [500.0, -220.0])),
                Some(ink_stroke([255, 255, 255, 250], 3.0)),
                anim_vec2(vec![
                    kf(0.0, [-80.0, 40.0], Easing::EaseOut),
                    kf(0.25, [0.0, 0.0], Easing::EaseOut),
                    kf(0.55, [8.0, -6.0], Easing::EaseInOut),
                    kf(dur, [0.0, 0.0], Easing::Linear),
                ]),
                Animated::Static(0.0),
                Animated::Static([1.0, 1.0]),
                Vec::new(),
                vec![LayerFilter::Glow { color: Animated::Static([236, 72, 153, 240]), blur: 24.0, strength: 1.0 }],
                BlendMode::Normal,
            ),
            mk_part_layer(
                "blade_ember",
                None,
                dur,
                "M 560 220 L -540 -260 L -560 -210 L 520 270 Z",
                Some(grad_fill([253, 186, 116, 255], [234, 88, 12, 255], [500.0, 220.0], [-500.0, -220.0])),
                Some(ink_stroke([255, 247, 237, 250], 3.0)),
                anim_vec2(vec![
                    kf(0.0, [80.0, 40.0], Easing::EaseOut),
                    kf(0.25, [0.0, 0.0], Easing::EaseOut),
                    kf(0.55, [-8.0, -6.0], Easing::EaseInOut),
                    kf(dur, [0.0, 0.0], Easing::Linear),
                ]),
                Animated::Static(0.0),
                Animated::Static([1.0, 1.0]),
                Vec::new(),
                vec![LayerFilter::Glow { color: Animated::Static([251, 146, 60, 240]), blur: 24.0, strength: 1.0 }],
                BlendMode::Normal,
            ),
            mk_part_layer(
                "clash_flare",
                None,
                dur,
                "M 0 -170 L 32 -32 L 190 0 L 32 32 L 0 170 L -32 32 L -190 0 L -32 -32 Z",
                Some(VectorFill::Solid { color: Animated::Static([255, 255, 255, 250]) }),
                None,
                Animated::Static([0.0, 0.0]),
                anim_f32(vec![kf(0.0, 0.0, Easing::Linear), kf(dur, 48.0, Easing::EaseOut)]),
                anim_vec2(vec![
                    kf(0.0, [0.2, 0.2], Easing::EaseOut),
                    kf(0.28, [1.55, 1.55], Easing::EaseOut),
                    kf(dur, [0.85, 0.85], Easing::EaseIn),
                ]),
                Vec::new(),
                vec![LayerFilter::Glow { color: Animated::Static([56, 189, 248, 250]), blur: 28.0, strength: 1.0 }],
                BlendMode::Add,
            ),
        ],
    }
}
