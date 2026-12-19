use crate::screenplay::{
    ActorBeat, ActingPreset, CustomSetLayer, DialogueCue, LocationKind, Mood, Screenplay,
    ShotType, StoryboardShot,
};
use std::collections::HashMap;
use vectorfilm_core::vector::{
    LayerFilter, LoopMode, SymbolPart, VectorFill, VectorPathKeyframe, VectorShape, VectorStroke,
    VectorSymbol,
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

/// Full-height (~275px) pure-vector Prince symbol with facial features, arms, crimson cape & crown.
pub fn build_prince_symbol() -> VectorSymbol {
    let cape_part = static_part(
        "prince_cape",
        "M -36 -184 L 36 -184 L 56 -24 L -56 -24 Z",
        linear(-30.0, -184.0, 30.0, -24.0, vec![(0.0, [186, 30, 48, 255]), (1.0, [112, 14, 28, 255])]),
        stroke(78, 10, 20, 255, 2.5),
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
                    Keyframe { time: 0.0, value: -2.0, easing: Easing::EaseInOut },
                    Keyframe { time: 0.8, value: 2.5, easing: Easing::EaseInOut },
                    Keyframe { time: 1.6, value: -2.0, easing: Easing::EaseInOut },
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
    cape_layer.transform.z = Animated::Static(-1.0);
    VectorSymbol {
        id: "prince".to_string(),
        duration: 1.6,
        layers: vec![cape_layer],
        default_slots: std::collections::HashMap::new(),
            glyph_runs: Vec::new(),
parts: vec![
            static_part(
                "prince_legs",
                "M -22 -74 L -6 -74 L -8 0 L -24 0 Z M 6 -74 L 22 -74 L 24 0 L 8 0 Z",
                solid(38, 46, 76, 255),
                stroke(20, 24, 42, 255, 2.2),
                0.0,
            ),
            static_part(
                "prince_boots",
                "M -25 -22 L -7 -22 L -7 0 L -26 0 Z M 7 -22 L 25 -22 L 26 0 L 7 0 Z",
                solid(54, 34, 24, 255),
                stroke(28, 16, 10, 255, 2.0),
                0.5,
            ),
            static_part(
                "prince_arms",
                "M -34 -176 L -54 -116 L -40 -110 L -24 -162 Z M 34 -176 L 62 -136 L 52 -124 L 24 -162 Z",
                linear(0.0, -176.0, 0.0, -110.0, vec![(0.0, [52, 104, 198, 255]), (1.0, [34, 68, 146, 255])]),
                stroke(218, 182, 74, 255, 2.0),
                0.8,
            ),
            static_part(
                "prince_hands",
                "M -47 -112 C -42 -112 -38 -108 -38 -103 C -38 -98 -42 -94 -47 -94 C -52 -94 -56 -98 -56 -103 C -56 -108 -52 -112 -47 -112 Z M 58 -134 C 63 -134 67 -130 67 -125 C 67 -120 63 -116 58 -116 C 53 -116 49 -120 49 -125 C 49 -130 53 -134 58 -134 Z",
                solid(252, 218, 194, 255),
                stroke(140, 96, 74, 255, 1.5),
                0.9,
            ),
            static_part(
                "prince_tunic",
                "M -34 -184 C -38 -138 -28 -96 -26 -72 L 26 -72 C 28 -96 38 -138 34 -184 Z",
                linear(-30.0, -184.0, 30.0, -72.0, vec![(0.0, [56, 108, 206, 255]), (1.0, [26, 54, 128, 255])]),
                stroke(226, 188, 78, 255, 2.8),
                1.0,
            ),
            static_part(
                "prince_sash",
                "M -28 -182 L 28 -92 L 18 -80 L -34 -170 Z",
                solid(240, 198, 76, 255),
                None,
                1.5,
            ),
            static_part(
                "prince_head",
                "M 0 -254 C 24 -254 34 -234 34 -212 C 34 -190 18 -180 0 -180 C -18 -180 -34 -190 -34 -212 C -34 -234 -24 -254 0 -254 Z",
                solid(252, 220, 196, 255),
                stroke(126, 86, 66, 255, 2.2),
                2.0,
            ),
            static_part(
                "prince_hair",
                "M -36 -218 C -38 -254 -16 -266 0 -266 C 18 -266 38 -252 36 -218 C 24 -232 10 -238 0 -235 C -12 -232 -24 -228 -36 -218 Z",
                solid(66, 42, 26, 255),
                None,
                2.5,
            ),
            static_part(
                "prince_eyes",
                "M -15 -218 C -12 -218 -10 -215 -10 -212 C -10 -209 -12 -206 -15 -206 C -18 -206 -20 -209 -20 -212 C -20 -215 -18 -218 -15 -218 Z M 15 -218 C 18 -218 20 -215 20 -212 C 20 -209 18 -206 15 -206 C 12 -206 10 -209 10 -212 C 10 -215 12 -218 15 -218 Z",
                solid(28, 34, 52, 255),
                None,
                2.7,
            ),
            static_part(
                "prince_brows_smile",
                "M -22 -224 Q -15 -228 -8 -224 M 8 -224 Q 15 -228 22 -224 M -9 -196 Q 0 -188 9 -196",
                solid(0, 0, 0, 0),
                stroke(102, 54, 42, 255, 2.4),
                2.8,
            ),
            static_part(
                "prince_crown",
                "M -26 -256 L -20 -282 L -7 -266 L 0 -288 L 7 -266 L 20 -282 L 26 -256 Z",
                linear(0.0, -288.0, 0.0, -256.0, vec![(0.0, [255, 236, 122, 255]), (1.0, [212, 152, 34, 255])]),
                stroke(148, 98, 16, 255, 2.0),
                3.0,
            ),
        ],
    }
}

/// Full-height (~268px) pure-vector Forest Huntsman symbol with facial features, arms & dagger.
pub fn build_huntsman_symbol() -> VectorSymbol {
    VectorSymbol {
        id: "huntsman".to_string(),
        duration: 1.5,
        layers: Vec::new(),
        default_slots: std::collections::HashMap::new(),
            glyph_runs: Vec::new(),
parts: vec![
            static_part(
                "huntsman_cloak",
                "M -36 -180 L 36 -180 L 54 -30 L -54 -30 Z",
                linear(0.0, -180.0, 0.0, -30.0, vec![(0.0, [44, 98, 58, 255]), (1.0, [24, 54, 34, 255])]),
                stroke(16, 36, 22, 255, 2.2),
                -1.0,
            ),
            static_part(
                "huntsman_boots",
                "M -24 -68 L -8 -68 L -10 0 L -26 0 Z M 8 -68 L 24 -68 L 26 0 L 10 0 Z",
                solid(72, 46, 28, 255),
                stroke(38, 22, 12, 255, 2.2),
                0.0,
            ),
            static_part(
                "huntsman_arms",
                "M -32 -172 L -52 -114 L -38 -108 L -22 -156 Z M 32 -172 L 58 -126 L 46 -116 L 22 -156 Z",
                solid(64, 102, 58, 255),
                stroke(32, 56, 30, 255, 2.0),
                0.8,
            ),
            static_part(
                "huntsman_dagger",
                "M 52 -122 L 88 -134 L 58 -110 Z",
                linear(52.0, -122.0, 88.0, -134.0, vec![(0.0, [215, 226, 238, 255]), (1.0, [142, 158, 176, 255])]),
                stroke(72, 84, 98, 255, 1.8),
                0.9,
            ),
            static_part(
                "huntsman_tunic",
                "M -32 -180 L 32 -180 L 28 -68 L -28 -68 Z",
                solid(78, 116, 70, 255),
                stroke(42, 68, 38, 255, 2.2),
                1.0,
            ),
            static_part(
                "huntsman_belt",
                "M -30 -106 L 30 -106 L 30 -94 L -30 -94 Z",
                solid(84, 52, 30, 255),
                stroke(212, 174, 68, 255, 1.8),
                1.2,
            ),
            static_part(
                "huntsman_head",
                "M 0 -248 C 22 -248 32 -228 32 -208 C 32 -188 16 -178 0 -178 C -16 -178 -32 -188 -32 -208 C -32 -228 -22 -248 0 -248 Z",
                solid(238, 198, 168, 255),
                stroke(110, 76, 54, 255, 2.2),
                2.0,
            ),
            static_part(
                "huntsman_beard",
                "M -28 -204 C -24 -182 -10 -172 0 -172 C 10 -172 24 -182 28 -204 C 18 -194 -18 -194 -28 -204 Z",
                solid(92, 64, 44, 255),
                None,
                2.2,
            ),
            static_part(
                "huntsman_eyes",
                "M -14 -216 C -11 -216 -9 -213 -9 -210 C -9 -207 -11 -204 -14 -204 C -17 -204 -19 -207 -19 -210 C -19 -213 -17 -216 -14 -216 Z M 14 -216 C 17 -216 19 -213 19 -210 C 19 -207 17 -204 14 -204 C 11 -204 9 -207 9 -210 C 9 -213 11 -216 14 -216 Z",
                solid(32, 26, 22, 255),
                None,
                2.5,
            ),
            static_part(
                "huntsman_brows",
                "M -22 -224 L -7 -220 M 7 -220 L 22 -224",
                solid(0, 0, 0, 0),
                stroke(72, 46, 30, 255, 2.6),
                2.6,
            ),
            static_part(
                "huntsman_hat",
                "M -38 -232 L 38 -232 L 22 -268 L -24 -266 Z",
                solid(38, 84, 48, 255),
                stroke(20, 48, 26, 255, 2.2),
                3.0,
            ),
            static_part(
                "huntsman_feather",
                "M 18 -262 C 42 -286 52 -282 46 -260 C 36 -250 24 -252 18 -262 Z",
                solid(232, 74, 62, 255),
                None,
                3.5,
            ),
        ],
    }
}

/// Horizontal sleeping Snow White symbol nestled flat inside the glass coffin!
pub fn build_snow_white_sleeping_symbol() -> VectorSymbol {
    VectorSymbol {
        id: "snow_white_sleeping".to_string(),
        duration: 2.0,
        layers: Vec::new(),
        default_slots: std::collections::HashMap::new(),
            glyph_runs: Vec::new(),
parts: vec![
            // Velvet pillow inside left end of coffin
            static_part(
                "pillow",
                "M -126 -42 C -126 -58 -86 -58 -86 -42 L -86 -18 L -126 -18 Z",
                solid(236, 226, 242, 255),
                stroke(182, 168, 198, 255, 1.8),
                0.0,
            ),
            // Horizontal golden skirt draped neatly inside coffin
            static_part(
                "sleep_skirt",
                "M -22 -46 L 122 -38 L 124 -14 L -24 -14 Z",
                linear(-22.0, -46.0, 124.0, -14.0, vec![(0.0, [252, 222, 82, 255]), (1.0, [224, 166, 32, 255])]),
                stroke(166, 114, 18, 255, 2.0),
                1.0,
            ),
            // Horizontal royal blue bodice
            static_part(
                "sleep_bodice",
                "M -74 -48 L -22 -48 L -20 -16 L -74 -16 Z",
                linear(-74.0, -48.0, -22.0, -16.0, vec![(0.0, [48, 86, 186, 255]), (1.0, [26, 48, 124, 255])]),
                stroke(22, 38, 92, 255, 1.8),
                1.2,
            ),
            // Hair & Head resting on pillow
            static_part(
                "sleep_hair",
                "M -118 -46 C -118 -64 -84 -64 -76 -46 C -72 -32 -84 -16 -102 -16 C -114 -16 -118 -28 -118 -46 Z",
                solid(26, 26, 36, 255),
                None,
                1.5,
            ),
            static_part(
                "sleep_face",
                "M -108 -44 C -108 -56 -82 -56 -82 -40 C -82 -26 -108 -26 -108 -44 Z",
                solid(255, 232, 222, 255),
                stroke(168, 128, 116, 255, 1.5),
                2.0,
            ),
            // Peaceful closed eyelashes & rosy lips
            static_part(
                "sleep_expression",
                "M -102 -44 Q -97 -40 -92 -44 M -89 -36 Q -86 -34 -84 -36",
                solid(0, 0, 0, 0),
                stroke(120, 42, 52, 255, 2.0),
                2.2,
            ),
            // Signature red hair bow
            static_part(
                "sleep_bow",
                "M -118 -56 L -106 -52 L -116 -46 Z M -108 -62 L -104 -50 L -114 -54 Z",
                solid(224, 34, 52, 255),
                None,
                2.5,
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
        default_slots: std::collections::HashMap::new(),
            glyph_runs: Vec::new(),
parts: vec![
            static_part(
                "coffin_base",
                "M -154 -14 L 154 -14 L 140 16 L -140 16 Z",
                linear(0.0, -14.0, 0.0, 16.0, vec![(0.0, [196, 158, 76, 255]), (1.0, [118, 88, 36, 255])]),
                stroke(86, 62, 22, 255, 2.5),
                0.0,
            ),
            static_part(
                "coffin_glass_body",
                "M -146 -76 L 146 -76 L 154 -14 L -154 -14 Z",
                linear(-146.0, -76.0, 146.0, -14.0, vec![
                    (0.0, [210, 242, 255, 92]),
                    (0.5, [245, 252, 255, 55]),
                    (1.0, [175, 224, 255, 108]),
                ]),
                stroke(228, 248, 255, 225, 3.0),
                1.0,
            ),
            static_part(
                "coffin_glint",
                "M -112 -70 L -66 -70 L -90 -20 L -132 -20 Z M 24 -70 L 54 -70 L 30 -20 L 2 -20 Z",
                solid(255, 255, 255, 82),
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
        default_slots: std::collections::HashMap::new(),
            glyph_runs: Vec::new(),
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
        default_slots: std::collections::HashMap::new(),
            glyph_runs: Vec::new(),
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
        default_slots: std::collections::HashMap::new(),
            glyph_runs: Vec::new(),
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
        default_slots: std::collections::HashMap::new(),
            glyph_runs: Vec::new(),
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

fn build_cottage_interior_set() -> Vec<CustomSetLayer> {
    let mut layers = vec![
        CustomSetLayer {
            id: "cottage_wall".to_string(),
            d: "M 0,0 L 1280,0 L 1280,520 L 0,520 Z".to_string(),
            fill: Some(linear(0.0, 0.0, 0.0, 520.0, vec![(0.0, [74, 46, 28, 255]), (1.0, [118, 76, 44, 255])])),
            stroke: None,
            z: -120.0,
            filters: Vec::new(),
        },
        CustomSetLayer {
            id: "cottage_floor".to_string(),
            d: "M 0,510 L 1280,510 L 1280,720 L 0,720 Z".to_string(),
            fill: Some(linear(0.0, 510.0, 0.0, 720.0, vec![(0.0, [94, 58, 34, 255]), (1.0, [58, 34, 18, 255])])),
            stroke: None,
            z: -115.0,
            filters: Vec::new(),
        },
        // Warm night window with moonlight
        CustomSetLayer {
            id: "cottage_window".to_string(),
            d: "M 540,95 L 740,95 L 740,255 L 540,255 Z".to_string(),
            fill: Some(linear(640.0, 95.0, 640.0, 255.0, vec![(0.0, [28, 42, 86, 255]), (1.0, [68, 92, 148, 255])])),
            stroke: Some(VectorStroke {
                color: Animated::Static([168, 114, 62, 255]),
                width: Animated::Static(8.0),
                trim_start: Animated::Static(0.0),
                trim_end: Animated::Static(1.0),
                trim_offset: Animated::Static(0.0),
                taper_start: 1.0,
                taper_end: 1.0,
            }),
            z: -110.0,
            filters: Vec::new(),
        },
        // Long wooden dining table with 7 tiny bowls
        CustomSetLayer {
            id: "cottage_table".to_string(),
            d: "M 220,425 L 1060,425 L 1060,446 L 220,446 Z M 260,446 L 284,446 L 284,522 L 260,522 Z M 996,446 L 1020,446 L 1020,522 L 996,522 Z".to_string(),
            fill: Some(solid(134, 82, 42, 255)),
            stroke: stroke(76, 44, 22, 255, 2.0),
            z: -95.0,
            filters: Vec::new(),
        },
    ];

    // 7 tiny beds along back wall + 7 tiny bowls on table
    let mut beds_d = String::new();
    let mut bowls_d = String::new();
    for i in 0..7 {
        let bx = 110.0 + i as f32 * 155.0;
        beds_d.push_str(&format!(
            "M {bx},340 L {},340 L {},380 L {bx},380 Z ",
            bx + 115.0,
            bx + 115.0
        ));
        let tx = 275.0 + i as f32 * 116.0;
        bowls_d.push_str(&format!(
            "M {tx},410 L {},410 C {},424 {},424 {tx},410 Z ",
            tx + 44.0,
            tx + 38.0,
            tx + 6.0
        ));
    }
    layers.push(CustomSetLayer {
        id: "seven_tiny_beds".to_string(),
        d: beds_d,
        fill: Some(solid(198, 122, 92, 255)),
        stroke: stroke(108, 62, 44, 255, 2.2),
        z: -102.0,
        filters: Vec::new(),
    });
    layers.push(CustomSetLayer {
        id: "seven_tiny_bowls".to_string(),
        d: bowls_d,
        fill: Some(solid(246, 226, 178, 255)),
        stroke: stroke(156, 118, 66, 255, 1.8),
        z: -90.0,
        filters: Vec::new(),
    });
    layers
}

fn build_mountain_peak_set() -> Vec<CustomSetLayer> {
    vec![
        CustomSetLayer {
            id: "peak_sky".to_string(),
            d: "M 0,0 L 1280,0 L 1280,720 L 0,720 Z".to_string(),
            fill: Some(linear(0.0, 0.0, 0.0, 720.0, vec![
                (0.0, [10, 16, 40, 255]),
                (0.55, [28, 42, 86, 255]),
                (1.0, [44, 58, 96, 255]),
            ])),
            stroke: None,
            z: -130.0,
            filters: Vec::new(),
        },
        CustomSetLayer {
            id: "peak_moon".to_string(),
            d: "M 970,130 A 56,56 0 1,0 1082,130 A 56,56 0 1,0 970,130 Z".to_string(),
            fill: Some(solid(255, 250, 224, 255)),
            stroke: None,
            z: -120.0,
            filters: vec![LayerFilter::Glow {
                color: Animated::Static([210, 226, 255, 160]),
                blur: 22.0,
                strength: 1.0,
            }],
        },
        CustomSetLayer {
            id: "peak_far_range".to_string(),
            d: "M 0,460 L 210,250 L 420,410 L 660,210 L 920,390 L 1140,240 L 1280,380 L 1280,720 L 0,720 Z".to_string(),
            fill: Some(linear(0.0, 210.0, 0.0, 560.0, vec![(0.0, [46, 62, 108, 255]), (1.0, [22, 30, 58, 255])])),
            stroke: None,
            z: -105.0,
            filters: Vec::new(),
        },
        CustomSetLayer {
            id: "peak_snow_caps".to_string(),
            d: "M 162,298 L 210,250 L 262,292 L 222,286 L 194,302 Z M 604,264 L 660,210 L 718,258 L 672,250 L 638,268 Z M 1094,284 L 1140,240 L 1184,282 Z".to_string(),
            fill: Some(solid(226, 238, 252, 220)),
            stroke: None,
            z: -100.0,
            filters: Vec::new(),
        },
        CustomSetLayer {
            id: "peak_plateau".to_string(),
            d: "M 0,520 Q 640,475 1280,520 L 1280,720 L 0,720 Z".to_string(),
            fill: Some(linear(0.0, 480.0, 0.0, 720.0, vec![(0.0, [38, 72, 68, 255]), (1.0, [18, 36, 38, 255])])),
            stroke: None,
            z: -80.0,
            filters: Vec::new(),
        },
    ]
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
        ov.insert("head_hat".to_string(), hat);
        ov.insert("torso".to_string(), tunic);
        ov.insert("arm_l".to_string(), tunic);
        ov.insert("arm_r".to_string(), tunic);
        let role = match acting {
            ActingPreset::MournKneel => "rig_dwarf_mourn",
            ActingPreset::CelebrateWave => "rig_dwarf_wave",
            _ => "rig_dwarf_walk",
        };
        ActorBeat {
            id: format!("dwarf_{}", idx + 1),
            role: role.to_string(),
            start_pos: [sx, sy],
            end_pos: [ex, ey],
            z,
            scale: 0.92 + (idx % 3) as f32 * 0.04,
            acting: Some(acting),
            color_overrides: ov,
            time_offset: idx as f32 * 0.14,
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

    let mut custom_symbols = vectorfilm_core::vfpack::build_builtin_fairy_cast_pack().symbols;
    custom_symbols.push(build_snow_white_sleeping_symbol());
    custom_symbols.push(build_glass_coffin_symbol());
    custom_symbols.push(build_blood_snow_drop_symbol());
    custom_symbols.extend(build_fairy_props_symbols());

    let mut custom_sets = HashMap::new();
    custom_sets.insert("cottage_interior".to_string(), build_cottage_interior_set());
    custom_sets.insert("mountain_peak".to_string(), build_mountain_peak_set());

    // Shot 7: 7 dwarfs marching home & greeting Snow White
    let mut s7_actors = vec![actor("snow_white", "rig_sw_wave", 370.0, 575.0, 400.0, 575.0, 5.0, 0.96, None)];
    for i in 0..7 {
        let sx = 600.0 + i as f32 * 82.0;
        let ex = 530.0 + i as f32 * 82.0;
        let sy = 574.0 + (i % 2) as f32 * 8.0;
        s7_actors.push(make_dwarf(i, sx, sy, ex, sy, i as f32 * 2.0, ActingPreset::WalkParade));
    }

    // Shot 12: Glass coffin on the starlit mountain peak with Snow White lying horizontally INSIDE!
    let mut s12_actors = vec![
        actor("snow_white_sleeping", "snow_white_sleeping", 640.0, 566.0, 640.0, 566.0, 8.0, 1.04, None),
        actor("glass_coffin", "glass_coffin", 640.0, 574.0, 640.0, 574.0, 11.0, 1.12, None),
    ];
    for i in 0..5 {
        let x = if i < 2 { 240.0 + i as f32 * 125.0 } else { 865.0 + (i - 2) as f32 * 115.0 };
        s12_actors.push(make_dwarf(i, x, 576.0, x, 576.0, 12.0, ActingPreset::MournKneel));
    }

    // Shot 15: Grand Finale with Snow White, Prince & all 7 dwarfs
    let mut s15_actors = vec![
        actor("snow_white", "rig_sw_wave", 575.0, 575.0, 575.0, 575.0, 6.0, 1.0, None),
        actor("prince", "rig_prince_wave", 715.0, 575.0, 715.0, 575.0, 7.0, 1.0, None),
    ];
    for (i, &x) in [145.0, 240.0, 335.0, 430.0, 860.0, 955.0, 1050.0].iter().enumerate() {
        s15_actors.push(make_dwarf(i, x, 576.0, x, 576.0, 12.0 + i as f32, ActingPreset::CelebrateWave));
    }

    Screenplay {
        title: "白雪公主与七个小矮人".to_string(),
        logline: "雪地三滴血的许愿 · 七个小矮人的守护 · 纯矢量 2.5D 童话长片".to_string(),
        custom_symbols,
        custom_sets,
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
                    actor("mother_queen", "rig_queen_regal", 480.0, 575.0, 500.0, 575.0, 4.0, 0.96, None),
                    actor("blood_snow", "blood_snow_drop", 770.0, 575.0, 770.0, 575.0, 8.0, 1.0, None),
                ],
                dialogue: vec![DialogueCue {
                    speaker: "旁白".to_string(),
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
                    actor("magic_mirror", "magic_mirror", 460.0, 545.0, 460.0, 545.0, 2.0, 0.96, None),
                    actor("queen", "rig_queen_regal", 780.0, 575.0, 740.0, 575.0, 6.0, 0.98, None),
                ],
                dialogue: vec![
                    DialogueCue {
                        speaker: "王后".to_string(),
                        text: "魔镜魔镜，谁是世界上最美的女人？".to_string(),
                        from: 0.3,
                        to: 2.3,
                    },
                    DialogueCue {
                        speaker: "魔镜".to_string(),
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
                    actor("snow_white", "rig_sw_wave", 380.0, 548.0, 410.0, 548.0, 4.0, 0.92, None),
                    actor("magic_mirror", "magic_mirror", 640.0, 535.0, 640.0, 535.0, 2.0, 0.92, None),
                    actor("queen", "rig_queen_regal", 880.0, 548.0, 845.0, 548.0, 8.0, 0.96, None),
                ],
                dialogue: vec![DialogueCue {
                    speaker: "魔镜".to_string(),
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
                    actor("huntsman", "rig_huntsman_stand", 450.0, 575.0, 470.0, 575.0, 6.0, 0.98, None),
                    actor("snow_white", "rig_sw_run", 715.0, 575.0, 865.0, 575.0, 8.0, 0.96, None),
                ],
                dialogue: vec![DialogueCue {
                    speaker: "旁白".to_string(),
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
                actors: vec![actor("snow_white", "rig_sw_run", 310.0, 575.0, 920.0, 575.0, 8.0, 0.96, None)],
                dialogue: vec![DialogueCue {
                    speaker: "白雪公主".to_string(),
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
                custom_location: Some("cottage_interior".to_string()),
                mood: Mood::WarmHearth,
                shot_type: ShotType::WideEstablishing,
                duration: 4.2,
                actors: vec![actor("snow_white", "rig_sw_faint", 500.0, 565.0, 635.0, 565.0, 6.0, 0.94, None)],
                dialogue: vec![DialogueCue {
                    speaker: "旁白".to_string(),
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
                    speaker: "小矮人".to_string(),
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
                    actor("magic_mirror", "magic_mirror", 470.0, 535.0, 470.0, 535.0, 2.0, 0.94, None),
                    actor("queen", "rig_queen_regal", 770.0, 548.0, 730.0, 548.0, 6.0, 0.98, None),
                ],
                dialogue: vec![DialogueCue {
                    speaker: "王后".to_string(),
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
                    actor("queen_peddler", "rig_queen_offer", 440.0, 575.0, 505.0, 575.0, 5.0, 0.96, None),
                    actor("silk_ribbon", "silk_ribbon", 620.0, 520.0, 670.0, 510.0, 12.0, 0.9, None),
                    actor("snow_white", "rig_sw_faint", 760.0, 575.0, 760.0, 575.0, 7.0, 0.96, None),
                    make_dwarf(0, 230.0, 575.0, 320.0, 575.0, 10.0, ActingPreset::WalkParade),
                ],
                dialogue: vec![DialogueCue {
                    speaker: "旁白".to_string(),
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
                    actor("queen_comb", "rig_queen_offer", 450.0, 575.0, 515.0, 575.0, 5.0, 0.96, None),
                    actor("poison_comb", "poison_comb", 625.0, 500.0, 680.0, 475.0, 12.0, 0.85, None),
                    actor("snow_white", "rig_sw_faint", 770.0, 575.0, 770.0, 575.0, 7.0, 0.96, None),
                    make_dwarf(1, 980.0, 575.0, 890.0, 575.0, 10.0, ActingPreset::WalkParade),
                ],
                dialogue: vec![DialogueCue {
                    speaker: "旁白".to_string(),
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
                    actor("queen_farmer", "rig_queen_offer", 460.0, 548.0, 510.0, 548.0, 4.0, 0.96, None),
                    actor("poison_apple", "apple", 635.0, 495.0, 705.0, 510.0, 16.0, 0.68, None),
                    actor("snow_white", "rig_sw_faint", 785.0, 548.0, 785.0, 548.0, 8.0, 0.94, None),
                ],
                dialogue: vec![DialogueCue {
                    speaker: "旁白".to_string(),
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
                custom_location: Some("mountain_peak".to_string()),
                mood: Mood::MoonlitGrief,
                shot_type: ShotType::WideEstablishing,
                duration: 4.4,
                actors: s12_actors,
                dialogue: vec![DialogueCue {
                    speaker: "旁白".to_string(),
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
                    actor("prince", "rig_prince_regal", 390.0, 575.0, 460.0, 575.0, 8.0, 0.98, None),
                    actor("glass_coffin", "glass_coffin", 630.0, 576.0, 610.0, 576.0, 5.0, 0.96, None),
                    actor("snow_white", "rig_sw_wave", 790.0, 575.0, 760.0, 575.0, 9.0, 0.96, None),
                    actor("dislodged_apple", "apple", 795.0, 465.0, 935.0, 565.0, 15.0, 0.42, None),
                ],
                dialogue: vec![DialogueCue {
                    speaker: "旁白".to_string(),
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
                    actor("magic_mirror", "magic_mirror", 310.0, 540.0, 310.0, 540.0, 2.0, 0.88, None),
                    actor("queen", "rig_queen_dance", 640.0, 558.0, 675.0, 558.0, 8.0, 0.96, None),
                    actor("iron_shoes", "iron_shoes", 650.0, 568.0, 678.0, 568.0, 12.0, 0.96, None),
                ],
                dialogue: vec![DialogueCue {
                    speaker: "旁白".to_string(),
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
                    speaker: "白雪公主".to_string(),
                    text: "谢谢七个小矮人，我们终于幸福地生活在一起啦！".to_string(),
                    from: 0.4,
                    to: 4.5,
                }],
            },
        ],
    }
}
