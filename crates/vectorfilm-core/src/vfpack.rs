use crate::vector::{
    GradientStop, LayerFilter, LoopMode, VectorDeform, VectorFill, VectorShape, VectorStroke,
    VectorSymbol,
};
use crate::{
    Animated, BlendMode, Easing, Keyframe, Keyframes, Layer, Project, Transform, Visibility,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

/// Standardized reusable pure-vector asset pack (`.vfpack.json`) for characters, props, VFX, and title cards.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VfPack {
    pub schema: String,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Reusable color slot presets (`slot_name -> [r, g, b, a]`) for instant recoloring across stories.
    #[serde(default)]
    pub color_palettes: HashMap<String, HashMap<String, [u8; 4]>>,
    /// Reusable Flash `MovieClip` / Graphic `VectorSymbol` definitions.
    pub symbols: Vec<VectorSymbol>,
}

impl VfPack {
    pub fn save_to_file(&self, path: &Path) -> Result<(), std::io::Error> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let json = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        fs::write(path, json)
    }

    pub fn load_from_file(path: &Path) -> Result<Self, std::io::Error> {
        let raw = fs::read_to_string(path)?;
        serde_json::from_str(&raw)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
    }

    /// Mounts all symbols from this `.vfpack` into a `Project` without duplicating existing IDs.
    pub fn mount_into(&self, project: &mut Project) -> usize {
        let mut added = 0usize;
        for sym in &self.symbols {
            if !project.symbols.iter().any(|s| s.id == sym.id) {
                project.symbols.push(sym.clone());
                added += 1;
            }
        }
        added
    }
}

/// Built-in reusable commercial VFX & Title Card `.vfpack` (`vfx_magic_circle`, `vfx_fire_flame`,
/// `vfx_speed_lines`, `vfx_lens_flare`, `card_title_plate`) — 100% pure vector, zero bitmaps!
pub fn build_builtin_vfx_pack() -> VfPack {
    let mut palettes = HashMap::new();
    let mut cyber = HashMap::new();
    cyber.insert("primary".to_string(), [56, 189, 248, 255]);
    cyber.insert("accent".to_string(), [244, 114, 182, 255]);
    palettes.insert("cyberpunk".to_string(), cyber);

    let mut mythic = HashMap::new();
    mythic.insert("primary".to_string(), [250, 204, 21, 255]);
    mythic.insert("accent".to_string(), [239, 68, 68, 255]);
    palettes.insert("mythic".to_string(), mythic);

    VfPack {
        schema: "vectorfilm.pack/v0".to_string(),
        id: "builtin_cinema_vfx".to_string(),
        name: "VectorFilm Built-in Cinema VFX & Title Pack".to_string(),
        version: "0.3.0".to_string(),
        author: "VectorFilm".to_string(),
        tags: vec![
            "vfx".to_string(),
            "magic".to_string(),
            "fire".to_string(),
            "anime".to_string(),
            "title_card".to_string(),
        ],
        color_palettes: palettes,
        symbols: vec![
            build_vfx_magic_circle(),
            build_vfx_fire_flame(),
            build_vfx_speed_lines(),
            build_vfx_lens_flare(),
            build_title_plate_symbol(),
        ],
    }
}

fn simple_vfx_layer(
    id: &str,
    dur: f32,
    d: &str,
    fill: Option<VectorFill>,
    stroke: Option<VectorStroke>,
    rot: Animated<f32>,
    scale: Animated<[f32; 2]>,
    deforms: Vec<VectorDeform>,
    filters: Vec<LayerFilter>,
    blend_mode: BlendMode,
) -> Layer {
    Layer {
        id: id.to_string(),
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
            position: Animated::Static([0.0, 0.0]),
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

fn stroke_s(color: [u8; 4], width: f32) -> VectorStroke {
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

fn build_vfx_magic_circle() -> VectorSymbol {
    let dur = 4.0f32;
    VectorSymbol {
        id: "vfx_magic_circle".to_string(),
        duration: dur,
        parts: Vec::new(),
        default_slots: std::collections::HashMap::new(),
            glyph_runs: Vec::new(),
        layers: vec![
            simple_vfx_layer(
                "outer_ring",
                dur,
                "M -140 0 A 140 140 0 1 0 140 0 A 140 140 0 1 0 -140 0 Z M -116 0 A 116 116 0 1 0 116 0 A 116 116 0 1 0 -116 0 Z",
                None,
                Some(stroke_s([56, 189, 248, 225], 3.2)),
                Animated::Keyframes(Keyframes {
                    keyframes: vec![
                        Keyframe { time: 0.0, value: 0.0, easing: Easing::Linear },
                        Keyframe { time: dur, value: 360.0, easing: Easing::Linear },
                    ],
                }),
                Animated::Static([1.0, 1.0]),
                Vec::new(),
                vec![LayerFilter::Glow {
                    color: Animated::Static([56, 189, 248, 220]),
                    blur: 14.0,
                    strength: 1.0,
                }],
                BlendMode::Add,
            ),
            simple_vfx_layer(
                "inner_star",
                dur,
                "M 0 -112 L 97 56 L -97 56 Z M 0 112 L 97 -56 L -97 -56 Z",
                None,
                Some(stroke_s([254, 240, 138, 210], 2.4)),
                Animated::Keyframes(Keyframes {
                    keyframes: vec![
                        Keyframe { time: 0.0, value: 0.0, easing: Easing::Linear },
                        Keyframe { time: dur, value: -360.0, easing: Easing::Linear },
                    ],
                }),
                Animated::Static([1.0, 1.0]),
                Vec::new(),
                Vec::new(),
                BlendMode::Add,
            ),
        ],
    }
}

fn build_vfx_fire_flame() -> VectorSymbol {
    let dur = 1.2f32;
    let flame_fill = VectorFill::LinearGradient {
        start: [0.0, -140.0],
        end: [0.0, 10.0],
        color_start: Animated::Static([254, 240, 138, 240]),
        color_end: Animated::Static([239, 68, 68, 235]),
        stops: vec![
            GradientStop { offset: 0.0, color: Animated::Static([254, 240, 138, 240]) },
            GradientStop { offset: 0.55, color: Animated::Static([249, 115, 22, 235]) },
            GradientStop { offset: 1.0, color: Animated::Static([220, 38, 38, 220]) },
        ],
    };
    VectorSymbol {
        id: "vfx_fire_flame".to_string(),
        duration: dur,
        parts: Vec::new(),
        default_slots: std::collections::HashMap::new(),
            glyph_runs: Vec::new(),
        layers: vec![simple_vfx_layer(
            "flame_body",
            dur,
            "M 0 -145 Q 52 -82 36 -20 Q 18 12 0 10 Q -24 12 -40 -22 Q -52 -78 0 -145 Z",
            Some(flame_fill),
            None,
            Animated::Static(0.0),
            Animated::Keyframes(Keyframes {
                keyframes: vec![
                    Keyframe { time: 0.0, value: [0.95, 1.0], easing: Easing::EaseInOut },
                    Keyframe { time: 0.6, value: [1.08, 1.14], easing: Easing::EaseInOut },
                    Keyframe { time: dur, value: [0.95, 1.0], easing: Easing::EaseInOut },
                ],
            }),
            vec![VectorDeform::Wave {
                amplitude: 7.0,
                frequency: 0.04,
                speed: 7.5,
                vertical: false,
            }],
            vec![LayerFilter::Glow {
                color: Animated::Static([251, 146, 60, 220]),
                blur: 18.0,
                strength: 1.0,
            }],
            BlendMode::Add,
        )],
    }
}

fn build_vfx_speed_lines() -> VectorSymbol {
    let dur = 0.6f32;
    VectorSymbol {
        id: "vfx_speed_lines".to_string(),
        duration: dur,
        parts: Vec::new(),
        default_slots: std::collections::HashMap::new(),
            glyph_runs: Vec::new(),
        layers: vec![simple_vfx_layer(
            "lines",
            dur,
            "M -620 -340 L -360 -190 M -620 0 L -380 0 M -620 340 L -360 190 M 620 -340 L 360 -190 M 620 0 L 380 0 M 620 340 L 360 190 M -260 -350 L -150 -200 M 260 -350 L 150 -200 M -260 350 L -150 200 M 260 350 L 150 200",
            None,
            Some(VectorStroke {
                color: Animated::Static([224, 242, 254, 175]),
                width: Animated::Static(4.5),
                trim_start: Animated::Static(0.0),
                trim_end: Animated::Static(1.0),
                trim_offset: Animated::Static(0.0),
                taper_start: 0.0,
                taper_end: 0.85,
            }),
            Animated::Static(0.0),
            Animated::Keyframes(Keyframes {
                keyframes: vec![
                    Keyframe { time: 0.0, value: [1.0, 1.0], easing: Easing::Linear },
                    Keyframe { time: 0.3, value: [1.06, 1.04], easing: Easing::Linear },
                    Keyframe { time: dur, value: [1.0, 1.0], easing: Easing::Linear },
                ],
            }),
            Vec::new(),
            Vec::new(),
            BlendMode::Add,
        )],
    }
}

fn build_vfx_lens_flare() -> VectorSymbol {
    let dur = 2.0f32;
    VectorSymbol {
        id: "vfx_lens_flare".to_string(),
        duration: dur,
        parts: Vec::new(),
        default_slots: std::collections::HashMap::new(),
            glyph_runs: Vec::new(),
        layers: vec![simple_vfx_layer(
            "anamorphic_streak",
            dur,
            "M -420 0 Q 0 -14 420 0 Q 0 14 -420 0 Z",
            Some(VectorFill::Solid {
                color: Animated::Static([125, 211, 252, 180]),
            }),
            None,
            Animated::Static(0.0),
            Animated::Keyframes(Keyframes {
                keyframes: vec![
                    Keyframe { time: 0.0, value: [0.85, 0.85], easing: Easing::EaseInOut },
                    Keyframe { time: 1.0, value: [1.2, 1.15], easing: Easing::EaseInOut },
                    Keyframe { time: dur, value: [0.85, 0.85], easing: Easing::EaseInOut },
                ],
            }),
            Vec::new(),
            vec![LayerFilter::Glow {
                color: Animated::Static([56, 189, 248, 220]),
                blur: 20.0,
                strength: 1.0,
            }],
            BlendMode::Add,
        )],
    }
}

fn build_title_plate_symbol() -> VectorSymbol {
    let dur = 3.0f32;
    VectorSymbol {
        id: "card_title_plate".to_string(),
        duration: dur,
        parts: Vec::new(),
        default_slots: std::collections::HashMap::new(),
            glyph_runs: Vec::new(),
        layers: vec![
            simple_vfx_layer(
                "accent_bar",
                dur,
                "M -260 44 L 260 44",
                None,
                Some(VectorStroke {
                    color: Animated::Static([56, 189, 248, 235]),
                    width: Animated::Static(3.5),
                    trim_start: Animated::Static(0.0),
                    trim_end: Animated::Keyframes(Keyframes {
                        keyframes: vec![
                            Keyframe { time: 0.0, value: 0.0, easing: Easing::EaseOut },
                            Keyframe { time: 0.9, value: 1.0, easing: Easing::EaseOut },
                            Keyframe { time: dur, value: 1.0, easing: Easing::Linear },
                        ],
                    }),
                    trim_offset: Animated::Static(0.0),
                    taper_start: 0.1,
                    taper_end: 0.1,
                }),
                Animated::Static(0.0),
                Animated::Static([1.0, 1.0]),
                Vec::new(),
                vec![LayerFilter::Glow {
                    color: Animated::Static([56, 189, 248, 200]),
                    blur: 10.0,
                    strength: 1.0,
                }],
                BlendMode::Add,
            ),
        ],
    }
}

/// Built-in reusable cel-shaded 12-bone articulated Fairy-Tale Cast `.vfpack`
/// (Snow White, Evil Queen, Prince, Huntsman, and 7 Dwarfs across motions & expressions).
pub fn build_builtin_fairy_cast_pack() -> VfPack {
    use crate::humanoid::{
        compile_humanoid_to_symbol, skin_dwarf, skin_evil_queen, skin_huntsman, skin_prince,
        skin_snow_white, FacialExpression, HumanoidMotion,
    };
    let sw = skin_snow_white();
    let eq = skin_evil_queen();
    let pr = skin_prince();
    let hu = skin_huntsman();
    let dw_default = skin_dwarf([220, 62, 58, 255], [168, 92, 54, 255]);

    let symbols = vec![
        compile_humanoid_to_symbol("rig_sw_idle", &sw, HumanoidMotion::IdleBreathe, FacialExpression::Happy, 1.8),
        compile_humanoid_to_symbol("rig_sw_run", &sw, HumanoidMotion::RunFlee, FacialExpression::Surprised, 0.85),
        compile_humanoid_to_symbol("rig_sw_wave", &sw, HumanoidMotion::WaveGreet, FacialExpression::Happy, 1.4),
        compile_humanoid_to_symbol("rig_sw_faint", &sw, HumanoidMotion::CollapseFaint, FacialExpression::Sleeping, 2.2),
        compile_humanoid_to_symbol("rig_queen_regal", &eq, HumanoidMotion::IdleBreathe, FacialExpression::Angry, 2.0),
        compile_humanoid_to_symbol("rig_queen_offer", &eq, HumanoidMotion::OfferProp, FacialExpression::Neutral, 1.8),
        compile_humanoid_to_symbol("rig_queen_dance", &eq, HumanoidMotion::DanceSpin, FacialExpression::Surprised, 0.9),
        compile_humanoid_to_symbol("rig_prince_regal", &pr, HumanoidMotion::IdleBreathe, FacialExpression::Happy, 1.8),
        compile_humanoid_to_symbol("rig_prince_wave", &pr, HumanoidMotion::WaveGreet, FacialExpression::Happy, 1.4),
        compile_humanoid_to_symbol("rig_huntsman_stand", &hu, HumanoidMotion::IdleBreathe, FacialExpression::Neutral, 1.8),
        compile_humanoid_to_symbol("rig_dwarf_walk", &dw_default, HumanoidMotion::WalkCycle, FacialExpression::Happy, 0.9),
        compile_humanoid_to_symbol("rig_dwarf_mourn", &dw_default, HumanoidMotion::MournKneel, FacialExpression::Sleeping, 1.8),
        compile_humanoid_to_symbol("rig_dwarf_wave", &dw_default, HumanoidMotion::WaveGreet, FacialExpression::Happy, 1.3),
    ];

    VfPack {
        schema: "vectorfilm.pack/v0".to_string(),
        id: "builtin_fairy_cast_rig".to_string(),
        name: "VectorFilm Cel-Shaded 12-Bone Fairy Cast Pack".to_string(),
        version: "0.4.0".to_string(),
        author: "VectorFilm".to_string(),
        tags: vec!["humanoid".to_string(), "cel_shaded".to_string(), "fairy_tale".to_string()],
        color_palettes: HashMap::new(),
        symbols,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Canvas;

    #[test]
    fn saves_loads_and_mounts_builtin_vfpack() {
        let pack = build_builtin_vfx_pack();
        assert_eq!(pack.symbols.len(), 5);
        let tmp = std::env::temp_dir().join("vectorfilm_test.vfpack.json");
        pack.save_to_file(&tmp).expect("save vfpack");
        let loaded = VfPack::load_from_file(&tmp).expect("load vfpack");
        assert_eq!(loaded.id, "builtin_cinema_vfx");
        assert_eq!(loaded.symbols.len(), 5);

        let mut proj = Project {
            schema: "vectorfilm.scene/v0".to_string(),
            project: "pack-mount".to_string(),
            duration: 4.0,
            canvas: Canvas { width: 1280, height: 720, background: [0, 0, 0, 255] },
            assets: Vec::new(),
            audio: Vec::new(),
            symbols: Vec::new(),
            glyph_fonts: std::collections::HashMap::new(),
            state_machines: Vec::new(),
            data_bindings: Vec::new(),
            tracks: Vec::new(),
            shots: Vec::new(),
        };
        assert_eq!(loaded.mount_into(&mut proj), 5);
        assert_eq!(loaded.mount_into(&mut proj), 0, "idempotent mount");
        let _ = fs::remove_file(tmp);
    }
}
