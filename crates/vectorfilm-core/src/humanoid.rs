use crate::vector::{
    GradientStop, LayerFilter, LoopMode, VectorFill, VectorPathKeyframe, VectorShape, VectorStroke,
    VectorSymbol,
};
use crate::{Anchor, Animated, BlendMode, Easing, Keyframe, Keyframes, Layer, Transform, Visibility};
use serde::{Deserialize, Serialize};

/// Reusable procedural cinema motion presets for any 2D character mounted on `HumanoidRig`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum HumanoidMotion {
    IdleBreathe,
    WalkCycle,
    RunFlee,
    WaveGreet,
    OfferProp,
    CollapseFaint,
    MournKneel,
    DanceSpin,
}

/// Five standard facial expressions supported across all `HumanoidSkin` characters.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FacialExpression {
    Neutral,
    Happy,
    Surprised,
    Angry,
    Sleeping,
}

/// Style-agnostic color & silhouette skin that plugs into the universal 12-bone `HumanoidRig`.
/// Supports illustrated cel-shading (base + highlight + shadow planes, hair locks, cape folds, props).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HumanoidSkin {
    pub id: String,
    /// Overall height scale (1.0 = ~275px adult hero; 0.56 = dwarf)
    pub height_scale: f32,
    pub skin_base: [u8; 4],
    pub skin_shadow: [u8; 4],
    pub hair_base: [u8; 4],
    pub hair_highlight: [u8; 4],
    pub outfit_primary: [u8; 4],
    pub outfit_primary_dark: [u8; 4],
    pub outfit_secondary: [u8; 4],
    pub outfit_secondary_dark: [u8; 4],
    pub cape_color: Option<[u8; 4]>,
    pub cape_dark: Option<[u8; 4]>,
    pub accent_color: [u8; 4],
    pub eye_color: [u8; 4],
    pub lip_color: [u8; 4],
    pub is_dress: bool,
    pub has_crown: bool,
    pub has_bow: bool,
    pub has_beard: bool,
    pub has_pointed_hat: bool,
    pub has_high_collar: bool,
    pub held_prop: Option<String>,
}

fn solid(c: [u8; 4]) -> VectorFill {
    VectorFill::Solid {
        color: Animated::Static(c),
    }
}

fn linear(x0: f32, y0: f32, x1: f32, y1: f32, c0: [u8; 4], c1: [u8; 4]) -> VectorFill {
    VectorFill::LinearGradient {
        start: [x0, y0],
        end: [x1, y1],
        color_start: Animated::Static(c0),
        color_end: Animated::Static(c1),
        stops: vec![
            GradientStop { offset: 0.0, color: Animated::Static(c0) },
            GradientStop { offset: 1.0, color: Animated::Static(c1) },
        ],
    }
}

fn stroke_s(c: [u8; 4], w: f32) -> Option<VectorStroke> {
    Some(VectorStroke {
        color: Animated::Static(c),
        width: Animated::Static(w),
        trim_start: Animated::Static(0.0),
        trim_end: Animated::Static(1.0),
        trim_offset: Animated::Static(0.0),
        taper_start: 1.0,
        taper_end: 1.0,
    })
}

fn make_part_layer(
    id: &str,
    parent: Option<&str>,
    dur: f32,
    d: &str,
    fill: Option<VectorFill>,
    stroke: Option<VectorStroke>,
    tf: Transform,
    filters: Vec<LayerFilter>,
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
            path_keyframes: Vec::<VectorPathKeyframe>::new(),
            loop_mode: LoopMode::None,
            fill,
            stroke,
            deforms: Vec::new(),
        }),
        symbol_instance: None,
        follow_path: None,
        clip_mask_d: None,
        is_mask: false,
        masked_by: None,
        filters,
        screen_space: false,
        asset: String::new(),
        transform: tf,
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

fn kf_f32(points: &[(f32, f32)]) -> Animated<f32> {
    Animated::Keyframes(Keyframes {
        keyframes: points
            .iter()
            .map(|&(time, value)| Keyframe {
                time,
                value,
                easing: Easing::EaseInOut,
            })
            .collect(),
    })
}

fn kf_pos(points: &[(f32, [f32; 2])]) -> Animated<[f32; 2]> {
    Animated::Keyframes(Keyframes {
        keyframes: points
            .iter()
            .map(|&(time, value)| Keyframe {
                time,
                value,
                easing: Easing::EaseInOut,
            })
            .collect(),
    })
}

/// Compiles any `HumanoidSkin` + `HumanoidMotion` + `FacialExpression` into a fully articulated
/// multi-layer, cel-shaded pure-vector Flash `VectorSymbol` (12-bone hierarchy + shadow/highlight planes).
pub fn compile_humanoid_to_symbol(
    symbol_id: &str,
    skin: &HumanoidSkin,
    motion: HumanoidMotion,
    expr: FacialExpression,
    duration: f32,
) -> VectorSymbol {
    let dur = duration.max(0.6);
    let q1 = dur * 0.25;
    let q2 = dur * 0.5;
    let q3 = dur * 0.75;
    let sc = skin.height_scale.clamp(0.45, 1.35);

    // 1. Root Pelvis / Hip motion choreography
    let (pelvis_pos, pelvis_rot) = match motion {
        HumanoidMotion::IdleBreathe => (
            kf_pos(&[(0.0, [0.0, 0.0]), (q2, [0.0, -3.5]), (dur, [0.0, 0.0])]),
            Animated::Static(0.0),
        ),
        HumanoidMotion::WalkCycle => (
            kf_pos(&[
                (0.0, [0.0, 0.0]),
                (q1, [0.0, -8.0]),
                (q2, [0.0, 0.0]),
                (q3, [0.0, -8.0]),
                (dur, [0.0, 0.0]),
            ]),
            kf_f32(&[(0.0, -2.5), (q2, 2.5), (dur, -2.5)]),
        ),
        HumanoidMotion::RunFlee => (
            kf_pos(&[
                (0.0, [0.0, -2.0]),
                (q1, [0.0, -14.0]),
                (q2, [0.0, -2.0]),
                (q3, [0.0, -14.0]),
                (dur, [0.0, -2.0]),
            ]),
            kf_f32(&[(0.0, 10.0), (q2, 15.0), (dur, 10.0)]),
        ),
        HumanoidMotion::WaveGreet => (
            kf_pos(&[(0.0, [0.0, 0.0]), (q2, [0.0, -6.0]), (dur, [0.0, 0.0])]),
            kf_f32(&[(0.0, -2.0), (q2, 3.0), (dur, -2.0)]),
        ),
        HumanoidMotion::OfferProp => (
            kf_pos(&[(0.0, [0.0, 0.0]), (q2, [8.0, -2.0]), (dur, [0.0, 0.0])]),
            kf_f32(&[(0.0, 2.0), (q2, 8.0), (dur, 2.0)]),
        ),
        HumanoidMotion::CollapseFaint => (
            kf_pos(&[(0.0, [0.0, 0.0]), (q2, [14.0, 22.0]), (dur, [26.0, 36.0])]),
            kf_f32(&[(0.0, 0.0), (q2, -18.0), (dur, -42.0)]),
        ),
        HumanoidMotion::MournKneel => (
            kf_pos(&[(0.0, [0.0, 12.0]), (q2, [0.0, 15.0]), (dur, [0.0, 12.0])]),
            kf_f32(&[(0.0, 6.0), (q2, 9.0), (dur, 6.0)]),
        ),
        HumanoidMotion::DanceSpin => (
            kf_pos(&[
                (0.0, [0.0, 0.0]),
                (q1, [-12.0, -16.0]),
                (q2, [0.0, 0.0]),
                (q3, [12.0, -16.0]),
                (dur, [0.0, 0.0]),
            ]),
            kf_f32(&[(0.0, -12.0), (q1, 14.0), (q2, -14.0), (q3, 12.0), (dur, -12.0)]),
        ),
    };

    let mut layers = Vec::new();

    // Invisible pelvis bone root (scaled by skin.height_scale)
    let mut pelvis_tf = Transform {
        position: pelvis_pos,
        rotation: pelvis_rot,
        scale: Animated::Static([sc, sc]),
        z: Animated::Static(0.0),
        ..Transform::default()
    };
    pelvis_tf.opacity = Animated::Static(1.0);
    layers.push(Layer {
        id: "pelvis".to_string(),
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
        transform: pelvis_tf,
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
    });

    // 2. Flowing Cape (z = -3, behind everything!)
    if let Some(cape_c) = skin.cape_color {
        let cape_dark = skin.cape_dark.unwrap_or(cape_c);
        let cape_rot = match motion {
            HumanoidMotion::RunFlee => kf_f32(&[(0.0, 22.0), (q2, 34.0), (dur, 22.0)]),
            HumanoidMotion::DanceSpin => kf_f32(&[(0.0, -16.0), (q2, 18.0), (dur, -16.0)]),
            HumanoidMotion::WalkCycle => kf_f32(&[(0.0, 5.0), (q2, 12.0), (dur, 5.0)]),
            _ => kf_f32(&[(0.0, -2.5), (q2, 3.5), (dur, -2.5)]),
        };
        let cape_tf = Transform {
            position: Animated::Static([0.0, -188.0]),
            rotation: cape_rot,
            z: Animated::Static(-3.0),
            ..Transform::default()
        };
        layers.push(make_part_layer(
            "cape",
            Some("pelvis"),
            dur,
            "M -30,0 C -46,56 -64,126 -72,174 C -24,188 24,188 72,174 C 64,126 46,56 30,0 Z",
            Some(linear(-30.0, 0.0, 35.0, 180.0, cape_c, cape_dark)),
            stroke_s([42, 14, 24, 210], 2.2),
            cape_tf,
            Vec::new(),
        ));
    }

    // 3. Articulated Legs (z = -1)
    let (leg_l_rot, leg_r_rot) = match motion {
        HumanoidMotion::WalkCycle => (
            kf_f32(&[(0.0, -22.0), (q2, 22.0), (dur, -22.0)]),
            kf_f32(&[(0.0, 22.0), (q2, -22.0), (dur, 22.0)]),
        ),
        HumanoidMotion::RunFlee => (
            kf_f32(&[(0.0, -38.0), (q2, 36.0), (dur, -38.0)]),
            kf_f32(&[(0.0, 36.0), (q2, -38.0), (dur, 36.0)]),
        ),
        HumanoidMotion::DanceSpin => (
            kf_f32(&[(0.0, -18.0), (q1, 24.0), (q2, -18.0), (q3, 24.0), (dur, -18.0)]),
            kf_f32(&[(0.0, 24.0), (q1, -18.0), (q2, 24.0), (q3, -18.0), (dur, 24.0)]),
        ),
        _ => (Animated::Static(0.0), Animated::Static(0.0)),
    };

    if !skin.is_dress {
        let leg_c = skin.outfit_secondary_dark;
        layers.push(make_part_layer(
            "leg_l",
            Some("pelvis"),
            dur,
            "M -12,0 L 12,0 L 11,102 L 15,102 L 15,120 L -14,120 L -14,102 L -12,102 Z",
            Some(linear(0.0, 0.0, 0.0, 120.0, leg_c, [42, 26, 18, 255])),
            stroke_s([24, 18, 16, 220], 2.0),
            Transform {
                position: Animated::Static([-15.0, -120.0]),
                rotation: leg_l_rot,
                z: Animated::Static(-1.0),
                ..Transform::default()
            },
            Vec::new(),
        ));
        layers.push(make_part_layer(
            "leg_r",
            Some("pelvis"),
            dur,
            "M -12,0 L 12,0 L 12,102 L 14,102 L 14,120 L -15,120 L -15,102 L -11,102 Z",
            Some(linear(0.0, 0.0, 0.0, 120.0, leg_c, [42, 26, 18, 255])),
            stroke_s([24, 18, 16, 220], 2.0),
            Transform {
                position: Animated::Static([15.0, -120.0]),
                rotation: leg_r_rot,
                z: Animated::Static(-0.8),
                ..Transform::default()
            },
            Vec::new(),
        ));
    } else {
        // Illustrated pleated cel-shaded skirt with highlight & shadow fold planes!
        let skirt_rot = match motion {
            HumanoidMotion::RunFlee => kf_f32(&[(0.0, 6.0), (q2, 13.0), (dur, 6.0)]),
            HumanoidMotion::WalkCycle => kf_f32(&[(0.0, -3.5), (q2, 3.5), (dur, -3.5)]),
            HumanoidMotion::DanceSpin => kf_f32(&[(0.0, -10.0), (q2, 10.0), (dur, -10.0)]),
            _ => kf_f32(&[(0.0, -1.2), (q2, 1.2), (dur, -1.2)]),
        };
        layers.push(make_part_layer(
            "skirt_base",
            Some("pelvis"),
            dur,
            "M -28,-126 C -48,-76 -66,-28 -74,-2 C -26,10 26,10 74,-2 C 66,-28 48,-76 28,-126 Z",
            Some(linear(-45.0, -126.0, 55.0, 8.0, skin.outfit_secondary, skin.outfit_secondary_dark)),
            stroke_s([56, 38, 18, 180], 2.2),
            Transform {
                rotation: skirt_rot.clone(),
                z: Animated::Static(-0.5),
                ..Transform::default()
            },
            Vec::new(),
        ));
        // Cel-shaded bright left highlight fold + right shadow fold
        layers.push(make_part_layer(
            "skirt_folds",
            Some("pelvis"),
            dur,
            "M -20,-122 C -32,-74 -44,-30 -48,-4 C -36,-1 -24,0 -14,-2 C -14,-44 -14,-82 -10,-122 Z",
            Some(solid([255, 255, 255, 58])),
            None,
            Transform {
                rotation: skirt_rot,
                z: Animated::Static(-0.2),
                ..Transform::default()
            },
            Vec::new(),
        ));
    }

    // 4. Back Arm (arm_l, z = -0.6) & Front Arm (arm_r, z = 2.4)
    let (arm_l_rot, arm_r_rot) = match motion {
        HumanoidMotion::WalkCycle => (
            kf_f32(&[(0.0, 24.0), (q2, -24.0), (dur, 24.0)]),
            kf_f32(&[(0.0, -24.0), (q2, 24.0), (dur, -24.0)]),
        ),
        HumanoidMotion::RunFlee => (
            kf_f32(&[(0.0, 44.0), (q2, -38.0), (dur, 44.0)]),
            kf_f32(&[(0.0, -40.0), (q2, 42.0), (dur, -40.0)]),
        ),
        HumanoidMotion::WaveGreet => (
            kf_f32(&[(0.0, 10.0), (q2, 16.0), (dur, 10.0)]),
            kf_f32(&[(0.0, -122.0), (q1, -148.0), (q2, -118.0), (q3, -148.0), (dur, -122.0)]),
        ),
        HumanoidMotion::OfferProp => (
            Animated::Static(14.0),
            kf_f32(&[(0.0, -56.0), (q2, -82.0), (dur, -56.0)]),
        ),
        HumanoidMotion::DanceSpin => (
            kf_f32(&[(0.0, -110.0), (q2, -45.0), (dur, -110.0)]),
            kf_f32(&[(0.0, -45.0), (q2, -115.0), (dur, -45.0)]),
        ),
        HumanoidMotion::MournKneel => (
            Animated::Static(-22.0),
            Animated::Static(22.0),
        ),
        _ => (
            kf_f32(&[(0.0, 6.0), (q2, 11.0), (dur, 6.0)]),
            kf_f32(&[(0.0, -6.0), (q2, -11.0), (dur, -6.0)]),
        ),
    };

    layers.push(make_part_layer(
        "arm_l",
        Some("pelvis"),
        dur,
        "M -10,-6 C -16,18 -14,44 -10,66 C -4,72 6,72 10,66 C 12,42 12,18 10,-6 Z",
        Some(linear(-10.0, 0.0, 10.0, 68.0, skin.outfit_primary, skin.outfit_primary_dark)),
        stroke_s([36, 24, 24, 180], 1.8),
        Transform {
            position: Animated::Static([-32.0, -176.0]),
            rotation: arm_l_rot,
            z: Animated::Static(-0.6),
            ..Transform::default()
        },
        Vec::new(),
    ));

    // 5. Torso / Bodice / Tunic (z = 1.0) with cel-shaded waist & sash/collar highlights
    layers.push(make_part_layer(
        "torso",
        Some("pelvis"),
        dur,
        "M -32,-188 C -36,-156 -30,-134 -26,-116 L 26,-116 C 30,-134 36,-156 32,-188 C 14,-196 -14,-196 -32,-188 Z",
        Some(linear(-30.0, -190.0, 32.0, -116.0, skin.outfit_primary, skin.outfit_primary_dark)),
        stroke_s([34, 24, 28, 200], 2.2),
        Transform {
            z: Animated::Static(1.0),
            ..Transform::default()
        },
        Vec::new(),
    ));
    // Cel-shaded chest highlight + belt/sash accent
    layers.push(make_part_layer(
        "torso_detail",
        Some("pelvis"),
        dur,
        "M -27,-126 L 27,-126 L 25,-114 L -25,-114 Z M -10,-128 L 10,-128 L 10,-112 L -10,-112 Z",
        Some(solid(skin.accent_color)),
        stroke_s([64, 42, 16, 200], 1.6),
        Transform {
            z: Animated::Static(1.4),
            ..Transform::default()
        },
        Vec::new(),
    ));

    // Optional Royal High Collar (Evil Queen)
    if skin.has_high_collar {
        layers.push(make_part_layer(
            "high_collar",
            Some("pelvis"),
            dur,
            "M -26,-184 L -64,-256 L -18,-222 L 18,-222 L 64,-256 L 26,-184 Z",
            Some(linear(0.0, -256.0, 0.0, -184.0, [252, 250, 255, 255], [206, 200, 224, 255])),
            stroke_s([112, 96, 138, 210], 2.0),
            Transform {
                z: Animated::Static(1.6),
                ..Transform::default()
            },
            Vec::new(),
        ));
    }

    // 6. Front Arm (arm_r, z = 2.4) + Hand + Optional Held Prop
    layers.push(make_part_layer(
        "arm_r",
        Some("pelvis"),
        dur,
        "M -10,-6 C -12,18 -12,42 -10,66 C -6,74 6,74 10,66 C 14,44 16,18 10,-6 Z",
        Some(linear(-10.0, 0.0, 10.0, 68.0, skin.outfit_primary, skin.outfit_primary_dark)),
        stroke_s([36, 24, 24, 180], 1.8),
        Transform {
            position: Animated::Static([32.0, -176.0]),
            rotation: arm_r_rot.clone(),
            z: Animated::Static(2.4),
            ..Transform::default()
        },
        Vec::new(),
    ));
    layers.push(make_part_layer(
        "hand_r",
        Some("arm_r"),
        dur,
        "M -8,62 C -10,72 -6,80 0,80 C 6,80 10,72 8,62 Z",
        Some(solid(skin.skin_base)),
        stroke_s(skin.skin_shadow, 1.4),
        Transform {
            z: Animated::Static(2.5),
            ..Transform::default()
        },
        Vec::new(),
    ));
    if let Some(ref prop) = skin.held_prop {
        if prop == "dagger" {
            layers.push(make_part_layer(
                "prop_dagger",
                Some("arm_r"),
                dur,
                "M 2,70 L 42,60 L 8,82 Z M -4,68 L 8,68 L 8,78 L -4,78 Z",
                Some(linear(0.0, 60.0, 42.0, 82.0, [232, 240, 248, 255], [134, 148, 166, 255])),
                stroke_s([56, 68, 84, 220], 1.6),
                Transform {
                    z: Animated::Static(2.6),
                    ..Transform::default()
                },
                Vec::new(),
            ));
        }
    }

    // 7. Articulated Head Bone (z = 3.0) with layered cel-shaded hair, expressive eyes + catchlights!
    let head_rot = match motion {
        HumanoidMotion::MournKneel => kf_f32(&[(0.0, 14.0), (q2, 20.0), (dur, 14.0)]),
        HumanoidMotion::WaveGreet => kf_f32(&[(0.0, -5.0), (q2, 6.0), (dur, -5.0)]),
        HumanoidMotion::RunFlee => kf_f32(&[(0.0, -8.0), (q2, 6.0), (dur, -8.0)]),
        _ => kf_f32(&[(0.0, -2.0), (q2, 2.0), (dur, -2.0)]),
    };
    let head_tf = Transform {
        position: Animated::Static([0.0, -222.0]),
        rotation: head_rot,
        z: Animated::Static(3.0),
        ..Transform::default()
    };

    // Back hair volume (behind face)
    layers.push(make_part_layer(
        "head_hair_back",
        Some("pelvis"),
        dur,
        "M -42,-8 C -46,-46 -22,-62 0,-62 C 22,-62 46,-46 42,-8 C 44,18 32,32 0,34 C -32,32 -44,18 -42,-8 Z",
        Some(linear(-30.0, -60.0, 30.0, 34.0, skin.hair_base, [18, 16, 24, 255])),
        stroke_s([16, 14, 22, 220], 2.0),
        head_tf.clone(),
        Vec::new(),
    ));

    // Neck (separate single subpath so it never punches an evenodd hole in the chin!)
    layers.push(make_part_layer(
        "head_neck",
        Some("head_hair_back"),
        dur,
        "M -9,18 L 9,18 L 9,38 L -9,38 Z",
        Some(solid(skin.skin_shadow)),
        None,
        Transform {
            z: Animated::Static(3.05),
            ..Transform::default()
        },
        Vec::new(),
    ));

    // Cel-shaded Face Silhouette
    layers.push(make_part_layer(
        "head_face",
        Some("head_hair_back"),
        dur,
        "M 0,-42 C 24,-42 32,-22 32,-2 C 32,18 16,28 0,28 C -16,28 -32,18 -32,-2 C -32,-22 -24,-42 0,-42 Z",
        Some(linear(-18.0, -38.0, 26.0, 26.0, skin.skin_base, skin.skin_shadow)),
        stroke_s([124, 86, 68, 190], 2.0),
        Transform {
            z: Animated::Static(3.1),
            ..Transform::default()
        },
        Vec::new(),
    ));

    // Soft rosy cheek blush
    layers.push(make_part_layer(
        "head_blush",
        Some("head_hair_back"),
        dur,
        "M -22,6 C -22,2 -12,2 -12,6 C -12,10 -22,10 -22,6 Z M 12,6 C 12,2 22,2 22,6 C 22,10 12,10 12,6 Z",
        Some(solid([244, 132, 142, 92])),
        None,
        Transform {
            z: Animated::Static(3.15),
            ..Transform::default()
        },
        Vec::new(),
    ));

    // Layered Front Bangs + Glossy Hair Highlight
    layers.push(make_part_layer(
        "head_hair_bangs",
        Some("head_hair_back"),
        dur,
        "M -34,-14 C -36,-44 -14,-54 0,-54 C 14,-54 36,-44 34,-14 C 22,-28 8,-32 0,-26 C -8,-32 -22,-28 -34,-14 Z",
        Some(linear(0.0, -54.0, 0.0, -14.0, skin.hair_highlight, skin.hair_base)),
        None,
        Transform {
            z: Animated::Static(3.4),
            ..Transform::default()
        },
        Vec::new(),
    ));

    // Beard (Dwarfs & Huntsman)
    if skin.has_beard {
        let beard_d = if skin.has_pointed_hat {
            "M -30,4 C -32,34 -14,54 0,56 C 14,54 32,34 30,4 C 16,16 -16,16 -30,4 Z"
        } else {
            "M -29,2 C -26,22 -12,32 0,32 C 12,32 26,22 29,2 C 18,12 -18,12 -29,2 Z"
        };
        let beard_c = if skin.has_pointed_hat { [246, 244, 240, 255] } else { skin.hair_base };
        layers.push(make_part_layer(
            "head_beard",
            Some("head_hair_back"),
            dur,
            beard_d,
            Some(solid(beard_c)),
            stroke_s([148, 138, 128, 170], 1.6),
            Transform {
                z: Animated::Static(3.35),
                ..Transform::default()
            },
            Vec::new(),
        ));
    }

    // 8. Expressive Eyes + Specular Catchlights + Brows + Mouth (5 Expressions!)
    match expr {
        FacialExpression::Sleeping => {
            layers.push(make_part_layer(
                "face_expr",
                Some("head_hair_back"),
                dur,
                "M -20,-4 Q -14,2 -8,-4 M 8,-4 Q 14,2 20,-4 M -6,14 Q 0,18 6,14",
                None,
                stroke_s([72, 42, 46, 240], 2.6),
                Transform { z: Animated::Static(3.3), ..Transform::default() },
                Vec::new(),
            ));
        }
        _ => {
            // Eye whites + pupils
            layers.push(make_part_layer(
                "face_eyes_iris",
                Some("head_hair_back"),
                dur,
                "M -14,-11 C -9,-11 -7,-7 -7,-3 C -7,1 -9,4 -14,4 C -19,4 -21,1 -21,-3 C -21,-7 -19,-11 -14,-11 Z M 14,-11 C 19,-11 21,-7 21,-3 C 21,1 19,4 14,4 C 9,4 7,1 7,-3 C 7,-7 9,-11 14,-11 Z",
                Some(solid(skin.eye_color)),
                stroke_s([24, 20, 32, 220], 1.4),
                Transform { z: Animated::Static(3.25), ..Transform::default() },
                Vec::new(),
            ));
            // Crisp anime specular catchlights inside both eyes
            layers.push(make_part_layer(
                "face_eyes_sparkle",
                Some("head_hair_back"),
                dur,
                "M -16,-8 A 2.6,2.6 0 1,0 -11,-8 A 2.6,2.6 0 1,0 -16,-8 Z M 12,-8 A 2.6,2.6 0 1,0 17,-8 A 2.6,2.6 0 1,0 12,-8 Z",
                Some(solid([255, 255, 255, 245])),
                None,
                Transform { z: Animated::Static(3.28), ..Transform::default() },
                Vec::new(),
            ));
            let (brows_d, mouth_d, mouth_fill) = match expr {
                FacialExpression::Happy => (
                    "M -22,-16 Q -14,-21 -6,-16 M 6,-16 Q 14,-21 22,-16",
                    "M -10,12 Q 0,23 10,12 Z",
                    Some(solid(skin.lip_color)),
                ),
                FacialExpression::Surprised => (
                    "M -22,-19 Q -14,-25 -6,-19 M 6,-19 Q 14,-25 22,-19",
                    "M -5,14 A 5,6 0 1,0 5,14 A 5,6 0 1,0 -5,14 Z",
                    Some(solid(skin.lip_color)),
                ),
                FacialExpression::Angry => (
                    "M -23,-18 L -6,-12 M 6,-12 L 23,-18",
                    "M -9,16 Q 0,11 9,16",
                    None,
                ),
                _ => (
                    "M -21,-16 Q -14,-19 -7,-16 M 7,-16 Q 14,-19 21,-16",
                    "M -8,14 Q 0,19 8,14",
                    None,
                ),
            };
            layers.push(make_part_layer(
                "face_brows",
                Some("head_hair_back"),
                dur,
                brows_d,
                None,
                stroke_s([48, 32, 28, 230], 2.5),
                Transform { z: Animated::Static(3.32), ..Transform::default() },
                Vec::new(),
            ));
            layers.push(make_part_layer(
                "face_mouth",
                Some("head_hair_back"),
                dur,
                mouth_d,
                mouth_fill,
                stroke_s(skin.lip_color, 2.4),
                Transform { z: Animated::Static(3.32), ..Transform::default() },
                Vec::new(),
            ));
        }
    }

    // 9. Headgear (Crown / Red Bow / Pointed Dwarf Hat)
    if skin.has_crown {
        layers.push(make_part_layer(
            "head_crown",
            Some("head_hair_back"),
            dur,
            "M -28,-46 L -32,-80 L -12,-60 L 0,-88 L 12,-60 L 32,-80 L 28,-46 Z",
            Some(linear(0.0, -88.0, 0.0, -46.0, [255, 236, 118, 255], [208, 146, 28, 255])),
            stroke_s([146, 94, 16, 230], 2.0),
            Transform { z: Animated::Static(3.6), ..Transform::default() },
            Vec::new(),
        ));
    }
    if skin.has_bow {
        layers.push(make_part_layer(
            "head_bow",
            Some("head_hair_back"),
            dur,
            "M 0,-60 C -14,-78 -34,-74 -32,-56 C -30,-44 -14,-48 0,-54 C 14,-48 30,-44 32,-56 C 34,-74 14,-78 0,-60 Z",
            Some(linear(-30.0, -76.0, 30.0, -44.0, [246, 52, 68, 255], [178, 18, 34, 255])),
            stroke_s([124, 12, 24, 220], 1.8),
            Transform { z: Animated::Static(3.65), ..Transform::default() },
            Vec::new(),
        ));
    }
    if skin.has_pointed_hat {
        layers.push(make_part_layer(
            "head_hat",
            Some("head_hair_back"),
            dur,
            "M -36,-28 C -28,-74 4,-96 24,-104 C 28,-76 34,-48 36,-28 C 16,-36 -16,-36 -36,-28 Z",
            Some(linear(-20.0, -104.0, 28.0, -28.0, skin.accent_color, skin.outfit_primary_dark)),
            stroke_s([42, 24, 24, 190], 2.0),
            Transform { z: Animated::Static(3.6), ..Transform::default() },
            Vec::new(),
        ));
    }

    VectorSymbol {
        id: symbol_id.to_string(),
        duration: dur,
        parts: Vec::new(),
        layers,
        default_slots: std::collections::HashMap::new(),
            glyph_runs: Vec::new(),
    }
}

/// Curated cel-shaded fairy-tale skins built on the universal `HumanoidRig`.
pub fn skin_snow_white() -> HumanoidSkin {
    HumanoidSkin {
        id: "snow_white".to_string(),
        height_scale: 0.96,
        skin_base: [255, 236, 226, 255],
        skin_shadow: [238, 204, 190, 255],
        hair_base: [26, 24, 38, 255],
        hair_highlight: [64, 62, 92, 255],
        outfit_primary: [44, 88, 198, 255],
        outfit_primary_dark: [24, 48, 124, 255],
        outfit_secondary: [255, 224, 84, 255],
        outfit_secondary_dark: [218, 158, 28, 255],
        cape_color: Some([214, 34, 52, 255]),
        cape_dark: Some([132, 16, 30, 255]),
        accent_color: [232, 48, 66, 255],
        eye_color: [42, 34, 56, 255],
        lip_color: [224, 42, 64, 255],
        is_dress: true,
        has_crown: false,
        has_bow: true,
        has_beard: false,
        has_pointed_hat: false,
        has_high_collar: false,
        held_prop: None,
    }
}

pub fn skin_evil_queen() -> HumanoidSkin {
    HumanoidSkin {
        id: "evil_queen".to_string(),
        height_scale: 1.02,
        skin_base: [248, 242, 246, 255],
        skin_shadow: [218, 206, 224, 255],
        hair_base: [22, 18, 32, 255],
        hair_highlight: [54, 42, 76, 255],
        outfit_primary: [94, 32, 138, 255],
        outfit_primary_dark: [46, 14, 74, 255],
        outfit_secondary: [72, 24, 112, 255],
        outfit_secondary_dark: [32, 10, 56, 255],
        cape_color: Some([56, 16, 86, 255]),
        cape_dark: Some([22, 6, 38, 255]),
        accent_color: [238, 194, 68, 255],
        eye_color: [42, 142, 92, 255],
        lip_color: [198, 22, 46, 255],
        is_dress: true,
        has_crown: true,
        has_bow: false,
        has_beard: false,
        has_pointed_hat: false,
        has_high_collar: true,
        held_prop: None,
    }
}

pub fn skin_prince() -> HumanoidSkin {
    HumanoidSkin {
        id: "prince".to_string(),
        height_scale: 1.02,
        skin_base: [252, 222, 198, 255],
        skin_shadow: [228, 190, 164, 255],
        hair_base: [72, 46, 28, 255],
        hair_highlight: [118, 78, 48, 255],
        outfit_primary: [52, 108, 206, 255],
        outfit_primary_dark: [26, 56, 132, 255],
        outfit_secondary: [46, 56, 92, 255],
        outfit_secondary_dark: [28, 34, 62, 255],
        cape_color: Some([192, 32, 50, 255]),
        cape_dark: Some([112, 14, 28, 255]),
        accent_color: [242, 200, 74, 255],
        eye_color: [34, 52, 86, 255],
        lip_color: [186, 92, 82, 255],
        is_dress: false,
        has_crown: true,
        has_bow: false,
        has_beard: false,
        has_pointed_hat: false,
        has_high_collar: false,
        held_prop: None,
    }
}

pub fn skin_huntsman() -> HumanoidSkin {
    HumanoidSkin {
        id: "huntsman".to_string(),
        height_scale: 1.0,
        skin_base: [240, 202, 172, 255],
        skin_shadow: [210, 168, 136, 255],
        hair_base: [86, 56, 36, 255],
        hair_highlight: [122, 82, 54, 255],
        outfit_primary: [72, 114, 66, 255],
        outfit_primary_dark: [38, 66, 36, 255],
        outfit_secondary: [84, 58, 38, 255],
        outfit_secondary_dark: [52, 34, 20, 255],
        cape_color: Some([44, 88, 52, 255]),
        cape_dark: Some([22, 48, 28, 255]),
        accent_color: [212, 174, 68, 255],
        eye_color: [44, 34, 28, 255],
        lip_color: [164, 94, 78, 255],
        is_dress: false,
        has_crown: false,
        has_bow: false,
        has_beard: true,
        has_pointed_hat: true,
        has_high_collar: false,
        held_prop: Some("dagger".to_string()),
    }
}

pub fn skin_dwarf(hat_color: [u8; 4], tunic_color: [u8; 4]) -> HumanoidSkin {
    let tunic_dark = [
        tunic_color[0].saturating_sub(42),
        tunic_color[1].saturating_sub(36),
        tunic_color[2].saturating_sub(32),
        255,
    ];
    HumanoidSkin {
        id: "dwarf".to_string(),
        height_scale: 0.56,
        skin_base: [250, 212, 186, 255],
        skin_shadow: [224, 180, 152, 255],
        hair_base: [236, 232, 226, 255],
        hair_highlight: [252, 250, 248, 255],
        outfit_primary: tunic_color,
        outfit_primary_dark: tunic_dark,
        outfit_secondary: [74, 52, 38, 255],
        outfit_secondary_dark: [46, 32, 22, 255],
        cape_color: None,
        cape_dark: None,
        accent_color: hat_color,
        eye_color: [36, 30, 28, 255],
        lip_color: [192, 98, 86, 255],
        is_dress: false,
        has_crown: false,
        has_bow: false,
        has_beard: true,
        has_pointed_hat: true,
        has_high_collar: false,
        held_prop: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiles_universal_humanoid_rig_with_all_motions_and_expressions() {
        let sym = compile_humanoid_to_symbol(
            "snow_white_run",
            &skin_snow_white(),
            HumanoidMotion::RunFlee,
            FacialExpression::Surprised,
            1.2,
        );
        assert_eq!(sym.id, "snow_white_run");
        assert!(sym.layers.len() >= 12);
        assert!(sym.layers.iter().any(|l| l.id == "pelvis"));
        assert!(sym.layers.iter().any(|l| l.id == "cape"));
        assert!(sym.layers.iter().any(|l| l.id == "head_bow"));
    }
}
