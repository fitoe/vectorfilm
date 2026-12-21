pub mod audio_gen;
pub mod cinema_montage;
pub mod cinema_polish;
pub mod create_pipeline;
pub mod critic;
pub mod director;
pub mod patch;
pub mod puppet_rig;
pub mod qa_loop;
pub mod screenplay;
pub mod snow_white_story;
pub mod story_bible;
pub mod svg_gen;
pub mod vfx_binder;

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::process::Command;
use thiserror::Error;
use vectorfilm_core::{
    Animated, Asset, BlendMode, Camera, Canvas, Easing, Keyframe, Keyframes, Layer, LipSyncTrack,
    Project, Shot, Transform, Transition, TransitionKind, ValidationError, Viseme, VisemeCue,
    Visibility,
};

#[derive(Debug, Error)]
pub enum AiError {
    #[error("failed to parse generated scene JSON: {0}")]
    InvalidJson(#[from] serde_json::Error),
    #[error("validation failed after {attempts} repair attempt(s): {diagnostics:?}")]
    ValidationFailed {
        attempts: usize,
        diagnostics: Vec<String>,
    },
    #[error("planner error: {0}")]
    Planner(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntentRequest {
    pub prompt: String,
    #[serde(default = "default_duration")]
    pub duration_hint: f32,
    #[serde(default)]
    pub available_assets: Vec<Asset>,
}

fn default_duration() -> f32 {
    8.0
}

pub fn scene_dsl_contract() -> serde_json::Value {
    serde_json::json!({
        "schema": "vectorfilm.scene/v0",
        "description": "Self-describing AI-native pure-vector 2.5D physics & Flash MovieClip animation engine DSL.",
        "root_fields": {
            "schema": "vectorfilm.scene/v0",
            "project": "string",
            "duration": "f32 (> 0)",
            "canvas": "{ width: u32, height: u32, background: [r, g, b, a] }",
            "symbols": "Vec<VectorSymbol> (reusable Flash MovieClips & Graphics with parts and/or nested animated layers)",
            "audio": "Vec<{ id, source, start, volume, kind: 'bgm'|'voice'|'sfx' }>",
            "shots": "Vec<Shot>"
        },
        "camera_25d": {
            "position": "Animated<[x, y]>",
            "zoom": "Animated<f32> (> 0)",
            "z": "Animated<f32> (dolly offset)",
            "perspective": "f32 (0 = 2D ortho; e.g. 880 = cinematic 2.5D multiplane)",
            "yaw": "Animated<f32> (degrees)",
            "pitch": "Animated<f32> (degrees)",
            "roll": "Animated<f32> (Dutch-angle camera tilt in degrees)"
        },
        "vector_symbol_movieclip": {
            "id": "string",
            "duration": "f32 (independent nested timeline duration)",
            "parts": "Vec<{ id, offset, shape: VectorShape }>",
            "layers": "Vec<Layer> (full Flash MovieClip nested layers with parent hierarchy, keyframes, masks & filters)",
            "symbol_instance": "{ symbol, color_overrides, time_offset, speed, play_mode: 'loop'|'play_once'|'single_frame', frame_time }"
        },
        "vector_shape": {
            "d": "SVG path string (M/L/H/V/C/S/Q/A/Z; supports EvenOdd compound holes)",
            "path_keyframes": "Vec<{ time, d, easing }> (automatic anti-twist Bézier shape morphing)",
            "shape_hints": "Vec<[from_seg_idx, to_seg_idx]> (Adobe Flash-style morph anchor correspondence hints)",
            "fill": "Solid { color } | LinearGradient { start, end, color_start, color_end, stops }",
            "stroke": "{ color, width, trim_start, trim_end, trim_offset, taper_start, taper_end }",
            "deforms": "Vec<Wave { amplitude, frequency, speed, vertical } | Bend { angle_deg, pivot, span } | SquashStretch { amount, pivot } | PuppetPins { pins: [{ rest, offset, radius }] }>"
        },
        "layer_vfx_and_physics": {
            "masking": "is_mask: bool, masked_by: Option<mask_layer_id> (GPU 4x MSAA Stencil Buffer)",
            "filters": "Vec<DropShadow { color, offset, blur } | Glow { color, blur, strength } | Blur { radius }>",
            "blend_mode": "normal | multiply | screen | add | overlay | darken | lighten",
            "screen_space": "bool (locks subtitles/HUD against camera zoom, shake, and Dutch roll)",
            "physics_and_vfx": "god_rays | water (WaterSurface) | sph_fluid | weather (rain/snow/fog/lightning) | skinned_ribbon | rigid_body | lip_sync",
            "shot_effects": "camera_shake | transitions (fade | flash_cut | iris_circle | wipe_left | wipe_right | whip_pan) | post_process { bloom_threshold, bloom_intensity, vignette, warmth, letterbox, dof_blur, rim_color, rim_intensity, rim_angle_deg } | physics_world | skeletons"
        },
        "vf_action_interactive": {
            "description": "Native zero-eval declarative interactive engine (60fps HTML5 / <vf-player> / Studio).",
            "layer_interactive": {
                "cursor": "pointer | grab | default",
                "draggable": "bool",
                "drag_bounds": "[min_x, min_y, max_x, max_y]",
                "triggers": "on_click | on_down | on_up | on_hover_in | on_hover_out | on_drag_start | on_drag_move | on_drag_end",
                "on_collide": "Vec<{ target: 'layer_id_or_prefix*', actions: Vec<InteractiveAction> }> (supports $self and $other targets)"
            },
            "shot_triggers": {
                "on_key": "Vec<{ key: 'ArrowLeft'|'KeyW'|'Space'|..., event: 'down'|'up', actions }>",
                "on_event": "Vec<{ event: 'custom_event', actions }>",
                "on_tick": "Vec<InteractiveAction> (runs every animation frame with dt)"
            },
            "actions": [
                "play | pause | toggle_play | next_frame | prev_frame | stop_sounds",
                "goto_and_play { time } | goto_and_stop { time } | goto_label { label, play }",
                "set_visible { target, visible } | set_opacity { target, opacity }",
                "set_prop { target, prop: 'x'|'y'|'scale'|'scale_x'|'scale_y'|'rotation'|'opacity'|'text', value|expr }",
                "tween_prop { target, prop, to, duration, easing }",
                "set_var { name, value } | eval_var { name, expr } | set_local_var { target, name, value|expr }",
                "save_var { name } | load_var { name, default }",
                "spawn { symbol, id, x, y, scale, vars } | destroy { target }",
                "set_velocity { target, vx, vy, gravity, friction, bounce } | apply_impulse { target, ix, iy }",
                "emit { event, payload } | after { delay, actions } | every { interval, id, actions } | cancel_timer { id }",
                "if { cond, then, else } | play_sound { id } | open_url { url }"
            ],
            "safe_expressions": "Zero-eval recursive-descent expressions supporting $self, $other, vars.*, dt, time, pointer.x/y, arithmetic, comparisons, &&/||/!, and sin/cos/abs/min/max/clamp/floor/round/rand/sqrt."
        },
        "compact_fonts_and_formats": {
            "glyph_fonts": "Map<font_id, { units_per_em, glyphs: Vec<svg_d> }> shared font table",
            "glyph_runs": "Compact per-symbol text runs referencing glyph_fonts (g: [glyph_idx, adv_x10, ...])",
            "export_formats": "VF02 binary (.vf, zero-Base64 + <vf-player>), standalone 60fps HTML5 (.html), pure-Rust CWS SWF v10 (.swf), Lottie (.json), GIF (.gif), MP4/WebM"
        },
        "state_machine_and_data_binding": {
            "state_machines": "Vec<{ id, inputs: [Bool|Number|Trigger], layers: [{ name, initial_state, blend_mode: 'override'|'additive', states: [{ name, target_layer, props, blend_tree: { input, stops } }], transitions: [{ from, to, blend_duration, trigger, conditions }] }] }>",
            "data_bindings": "Vec<{ source: 'dot.path', target_layer, target_prop, format, scale, offset }> (maps host data directly to vector layers)",
            "weighted_meshes": "Skeleton.weighted_meshes: Vec<{ id, vertices: [{ rest_pos, uv, color, weights: [{ bone, weight }] }], indices }> (Linear Blend Skinning)",
            "dynamic_text_input": "TextStyle supports input: bool, placeholder, var_name, multiline, font_fallback",
            "cross_platform_crates": "8-crate workspace including vectorfilm-wasm (browser WASM unified core) and vectorfilm-ffi (C-ABI for iOS/Android/Flutter/RN)"
        },
        "constraints": [
            "All asset, symbol, shot, and layer IDs must be globally unique.",
            "Shot start >= 0, duration >= 0.35, and start + duration <= project.duration.",
            "Camera zoom > 0.0; animated fields accept static value or { keyframes: [{ time, value, easing }] }.",
            "Keyframe times must be monotonically non-decreasing within [0.0, shot.duration].",
            "Supported easings: linear, ease_in, ease_out, ease_in_out, step, cubic_bezier.",
            "Layer opacity must be within [0.0, 1.0]; lip_sync cues must lie within [0.0, shot.duration]."
        ],
        "mcp_tools": [
            "vectorfilm_schema",
            "vectorfilm_validate",
            "vectorfilm_plan",
            "vectorfilm_patch",
            "vectorfilm_render",
            "vectorfilm_export",
            "vectorfilm_generate_asset",
            "vectorfilm_direct",
            "vectorfilm_story",
            "vectorfilm_import_svg",
            "vectorfilm_import_swf",
            "vectorfilm_trace_image",
            "vectorfilm_create",
            "vectorfilm_adapt_story"
        ],
        "patch_operations": [
            "set_duration",
            "add_shot",
            "remove_shot",
            "update_camera",
            "update_layer_transform",
            "set_shot_background",
            "set_shot_transitions"
        ]
    })
}

pub trait ScenePlanner {
    fn plan_scene(&self, request: &IntentRequest) -> Result<Project, AiError>;

    fn repair_scene(
        &self,
        _request: &IntentRequest,
        mut broken: Project,
        _diagnostics: &[String],
    ) -> Result<Project, AiError> {
        auto_repair_project(&mut broken);
        Ok(broken)
    }
}

/// Deterministic offline planner that maps natural-language prompts and local SVG assets
/// into a valid `vectorfilm.scene/v0` project.
pub struct RuleBasedPlanner;

impl ScenePlanner for RuleBasedPlanner {
    fn plan_scene(&self, request: &IntentRequest) -> Result<Project, AiError> {
        let prompt_lower = request.prompt.to_lowercase();
        let duration = request.duration_hint.max(2.0);

        let mut assets = request.available_assets.clone();
        if assets.is_empty() {
            assets.push(Asset {
                id: "fox".to_string(),
                kind: "character".to_string(),
                source: "assets/fox.svg".to_string(),
            });
        }

        let has_night = request.prompt.contains("夜")
            || request.prompt.contains("星")
            || prompt_lower.contains("night")
            || prompt_lower.contains("star");
        let has_forest = request.prompt.contains("森")
            || request.prompt.contains("林")
            || request.prompt.contains("草")
            || prompt_lower.contains("forest");

        let fox_asset = assets
            .iter()
            .find(|a| a.id.contains("fox") || a.kind == "character")
            .unwrap_or(&assets[0])
            .id
            .clone();
        let forest_asset = assets
            .iter()
            .find(|a| a.id.contains("forest") || a.kind == "background")
            .map(|a| a.id.clone());
        let star_asset = assets
            .iter()
            .find(|a| a.id.contains("star") || a.kind == "prop")
            .map(|a| a.id.clone());

        let mut shots = Vec::new();
        if has_night && has_forest {
            let half = duration * 0.5;
            let mut day_layers = Vec::new();
            if let Some(bg_id) = &forest_asset {
                day_layers.push(Layer {
                    id: "shot1-bg".to_string(),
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
                    asset: bg_id.clone(),
                    transform: static_transform([0.0, 0.0]),
                    visibility: Visibility {
                        from: 0.0,
                        to: half,
                    },
                    text: None,
                    particles: None,
                    clip_rect: None,
                    anchor: Default::default(),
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
            }
            day_layers.push(Layer {
                id: "shot1-main".to_string(),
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
                asset: fox_asset.clone(),
                transform: Transform {
                    position: Animated::Keyframes(Keyframes {
                        keyframes: vec![
                            Keyframe::new(0.0, [140.0, 380.0]),
                            Keyframe::with_easing(half, [540.0, 370.0], Easing::EaseInOut),
                        ],
                    }),
                    scale: Animated::Static([1.0, 1.0]),
                    rotation: Animated::Static(0.0),
                    opacity: Animated::Static(1.0),
                 ..Default::default() },
                visibility: Visibility {
                    from: 0.0,
                    to: half,
                },
                text: None,
                particles: None,
                clip_rect: None,
                anchor: Default::default(),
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

            shots.push(Shot {
                id: "shot-day".to_string(),
                start: 0.0,
                duration: half,
                background: Some([224, 242, 254, 255]),
                skeletons: Vec::new(),
                physics_world: None,
                post_process: None,
                camera_shake: None,
            on_enter: Vec::new(),
            on_exit: Vec::new(),
            on_key: Vec::new(),
            on_event: Vec::new(),
            on_tick: Vec::new(),
                ground_y: None,
                transition_in: Some(Transition {
                    kind: TransitionKind::Fade,
                    duration: (half * 0.15).min(0.6),
                }),
                transition_out: None,
                camera: Camera {
                    position: Animated::Static([0.0, 0.0]),
                    zoom: Animated::Keyframes(Keyframes {
                        keyframes: vec![
                            Keyframe::new(0.0, 1.0),
                            Keyframe::with_easing(half, 1.15, Easing::EaseInOut),
                        ],
                    }),
                 ..Default::default() },
                layers: day_layers,
            });

            let mut night_layers = Vec::new();
            if let Some(star_id) = &star_asset {
                night_layers.push(Layer {
                    id: "shot2-star".to_string(),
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
                    asset: star_id.clone(),
                    transform: Transform {
                        position: Animated::Static([840.0, 110.0]),
                        scale: Animated::Static([1.0, 1.0]),
                        rotation: Animated::Keyframes(Keyframes {
                            keyframes: vec![
                                Keyframe::new(0.0, 0.0),
                                Keyframe::new(half, 180.0),
                            ],
                        }),
                        opacity: Animated::Static(1.0),
                     ..Default::default() },
                    visibility: Visibility {
                        from: 0.0,
                        to: half,
                    },
                    text: None,
                    particles: None,
                    clip_rect: None,
                    anchor: Default::default(),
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
            }
            night_layers.push(Layer {
                id: "shot2-main".to_string(),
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
                asset: fox_asset,
                transform: Transform {
                    position: Animated::Static([520.0, 360.0]),
                    scale: Animated::Keyframes(Keyframes {
                        keyframes: vec![
                            Keyframe::new(0.0, [1.0, 1.0]),
                            Keyframe::with_easing(half, [1.18, 1.18], Easing::EaseOut),
                        ],
                    }),
                    rotation: Animated::Static(-6.0),
                    opacity: Animated::Static(1.0),
                 ..Default::default() },
                visibility: Visibility {
                    from: 0.0,
                    to: half,
                },
                text: None,
                particles: None,
                clip_rect: None,
                anchor: Default::default(),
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

            shots.push(Shot {
                id: "shot-night".to_string(),
                start: half,
                duration: half,
                background: Some([15, 23, 42, 255]),
                skeletons: Vec::new(),
                physics_world: None,
                post_process: None,
                camera_shake: None,
            on_enter: Vec::new(),
            on_exit: Vec::new(),
            on_key: Vec::new(),
            on_event: Vec::new(),
            on_tick: Vec::new(),
                ground_y: None,
                transition_in: None,
                transition_out: Some(Transition {
                    kind: TransitionKind::Fade,
                    duration: (half * 0.15).min(0.6),
                }),
                camera: Camera {
                    position: Animated::Static([0.0, 0.0]),
                    zoom: Animated::Static(1.1),
                 ..Default::default() },
                layers: night_layers,
            });
        } else {
            let mut layers = Vec::new();
            if has_forest {
                if let Some(bg_id) = &forest_asset {
                    layers.push(Layer {
                        id: "shot1-bg".to_string(),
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
                        asset: bg_id.clone(),
                        transform: static_transform([0.0, 0.0]),
                        visibility: Visibility {
                            from: 0.0,
                            to: duration,
                        },
                        text: None,
                        particles: None,
                        clip_rect: None,
                        anchor: Default::default(),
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
                }
            }
            if has_night {
                if let Some(star_id) = &star_asset {
                    layers.push(Layer {
                        id: "shot1-star".to_string(),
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
                        asset: star_id.clone(),
                        transform: static_transform([860.0, 110.0]),
                        visibility: Visibility {
                            from: 0.0,
                            to: duration,
                        },
                        text: None,
                        particles: None,
                        clip_rect: None,
                        anchor: Default::default(),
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
                }
            }
            layers.push(Layer {
                id: "shot1-main".to_string(),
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
                asset: fox_asset,
                transform: Transform {
                    position: Animated::Keyframes(Keyframes {
                        keyframes: vec![
                            Keyframe::new(0.0, [160.0, 360.0]),
                            Keyframe::with_easing(duration, [640.0, 360.0], Easing::EaseInOut),
                        ],
                    }),
                    scale: Animated::Static([1.0, 1.0]),
                    rotation: Animated::Static(0.0),
                    opacity: Animated::Static(1.0),
                 ..Default::default() },
                visibility: Visibility {
                    from: 0.0,
                    to: duration,
                },
                text: None,
                particles: None,
                clip_rect: None,
                anchor: Default::default(),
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

            let bg_color = if has_night {
                [15, 23, 42, 255]
            } else {
                [224, 242, 254, 255]
            };

            shots.push(Shot {
                id: "shot-001".to_string(),
                start: 0.0,
                duration,
                background: Some(bg_color),
                skeletons: Vec::new(),
                physics_world: None,
                post_process: None,
                camera_shake: None,
            on_enter: Vec::new(),
            on_exit: Vec::new(),
            on_key: Vec::new(),
            on_event: Vec::new(),
            on_tick: Vec::new(),
                ground_y: None,
                transition_in: Some(Transition {
                    kind: TransitionKind::Fade,
                    duration: 0.5_f32.min(duration * 0.2),
                }),
                transition_out: Some(Transition {
                    kind: TransitionKind::Fade,
                    duration: 0.5_f32.min(duration * 0.2),
                }),
                camera: Camera {
                    position: Animated::Static([0.0, 0.0]),
                    zoom: Animated::Static(1.0),
                 ..Default::default() },
                layers,
            });
        }

        Ok(Project {
            schema: "vectorfilm.scene/v0".to_string(),
            project: "ai-planned-scene".to_string(),
            duration,
            canvas: Canvas {
                width: 1280,
                height: 720,
                background: [248, 250, 252, 255],
            },
            assets,
            audio: Vec::new(),
            symbols: Vec::new(),
        glyph_fonts: std::collections::HashMap::new(),
        state_machines: Vec::new(),
        data_bindings: Vec::new(),
        tracks: Vec::new(),
            shots,
        })
    }
}

fn static_transform(pos: [f32; 2]) -> Transform {
    Transform {
        position: Animated::Static(pos),
        scale: Animated::Static([1.0, 1.0]),
        rotation: Animated::Static(0.0),
        opacity: Animated::Static(1.0),
        ..Default::default()
    }
}

pub fn discover_svg_assets(assets_dir: &Path, relative_prefix: &str) -> Vec<Asset> {
    let Ok(entries) = fs::read_dir(assets_dir) else {
        return Vec::new();
    };
    let mut assets = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("svg") {
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                let kind = if stem.contains("forest") || stem.contains("bg") {
                    "background"
                } else if stem.contains("fox") {
                    "character"
                } else {
                    "prop"
                };
                let file_name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default();
                let source = if relative_prefix.is_empty() {
                    file_name.to_string()
                } else {
                    format!("{relative_prefix}/{file_name}")
                };
                assets.push(Asset {
                    id: stem.to_string(),
                    kind: kind.to_string(),
                    source,
                });
            }
        }
    }
    assets.sort_by(|a, b| a.id.cmp(&b.id));
    assets
}

/// Compile-Validate-Repair loop: generates a project and repairs mechanical validation errors.
pub fn compile_with_repair<P: ScenePlanner>(
    planner: &P,
    request: &IntentRequest,
    max_repairs: usize,
) -> Result<Project, AiError> {
    let mut project = planner.plan_scene(request)?;
    for attempt in 0..=max_repairs {
        match project.validate() {
            Ok(()) => return Ok(project),
            Err(errors) => {
                let diagnostics: Vec<String> = errors.iter().map(|e| e.to_string()).collect();
                if attempt == max_repairs {
                    return Err(AiError::ValidationFailed {
                        attempts: max_repairs,
                        diagnostics,
                    });
                }
                project = planner.repair_scene(request, project, &diagnostics)?;
            }
        }
    }
    unreachable!()
}

/// Deterministically repairs common mechanical DSL errors (camera zoom, visibility bounds,
/// keyframe ordering/clamping, opacity range).
pub fn auto_repair_project(project: &mut Project) -> Vec<String> {
    let mut notes = Vec::new();
    if !project.schema.starts_with("vectorfilm.scene/") {
        project.schema = "vectorfilm.scene/v0".to_string();
        notes.push("reset schema to vectorfilm.scene/v0".to_string());
    }
    if !project.duration.is_finite() || project.duration <= 0.0 {
        project.duration = 8.0;
        notes.push("reset invalid project duration to 8.0".to_string());
    }
    if project.canvas.width == 0 || project.canvas.height == 0 {
        project.canvas.width = 1280;
        project.canvas.height = 720;
        notes.push("reset canvas dimensions to 1280x720".to_string());
    }

    for shot in &mut project.shots {
        if shot.start < 0.0 {
            shot.start = 0.0;
        }
        if shot.duration <= 0.0 {
            shot.duration = 1.0;
        }
        if shot.start + shot.duration > project.duration {
            shot.duration = (project.duration - shot.start).max(0.1);
            notes.push(format!("clamped shot {} duration", shot.id));
        }
        if let Animated::Static(z) = &mut shot.camera.zoom {
            if !z.is_finite() || *z <= 0.0 {
                *z = 1.0;
                notes.push(format!("fixed camera zoom in {}", shot.id));
            }
        }
        for layer in &mut shot.layers {
            layer.visibility.from = layer.visibility.from.clamp(0.0, shot.duration);
            layer.visibility.to = layer
                .visibility
                .to
                .clamp(layer.visibility.from, shot.duration);
            clamp_keyframes(&mut layer.transform.position, shot.duration);
            clamp_keyframes(&mut layer.transform.scale, shot.duration);
            clamp_keyframes(&mut layer.transform.rotation, shot.duration);
            clamp_keyframes(&mut layer.transform.opacity, shot.duration);
            if let Animated::Keyframes(kf) = &mut layer.transform.opacity {
                for frame in &mut kf.keyframes {
                    frame.value = frame.value.clamp(0.0, 1.0);
                }
            } else if let Animated::Static(o) = &mut layer.transform.opacity {
                *o = o.clamp(0.0, 1.0);
            }
        }
    }
    notes
}

fn clamp_keyframes<T>(anim: &mut Animated<T>, duration: f32) {
    if let Animated::Keyframes(kf) = anim {
        for frame in &mut kf.keyframes {
            frame.time = frame.time.clamp(0.0, duration);
        }
        kf.keyframes
            .sort_by(|a, b| a.time.partial_cmp(&b.time).unwrap_or(std::cmp::Ordering::Equal));
    }
}

pub fn format_validation_diagnostics(errors: &[ValidationError]) -> Vec<String> {
    errors.iter().map(|e| e.to_string()).collect()
}

/// Generates deterministic `LipSyncTrack` viseme cues from dialogue text over `[start_time, start_time + duration]`.
pub fn text_to_lip_sync(dialogue: &str, start_time: f32, duration: f32) -> LipSyncTrack {
    let chars: Vec<char> = dialogue
        .chars()
        .filter(|c| !c.is_whitespace() && !c.is_ascii_punctuation())
        .collect();
    if chars.is_empty() || duration <= 0.0 {
        return LipSyncTrack::default();
    }
    let step = duration / (chars.len() as f32 + 1.0);
    let mut cues = Vec::with_capacity(chars.len() + 1);
    for (i, ch) in chars.iter().enumerate() {
        let viseme = match ch.to_ascii_lowercase() {
            'a' | '啊' | '哈' | '拉' => Viseme::A,
            'e' | '鹅' | '得' | '的' => Viseme::E,
            'i' | '衣' | '一' | '你' | '星' => Viseme::I,
            'o' | '哦' | '我' | '多' => Viseme::O,
            'u' | '乌' | '不' | '狐' => Viseme::U,
            'm' | 'p' | 'b' | '吗' | '吧' | '妈' => Viseme::M,
            _ => match i % 5 {
                0 => Viseme::A,
                1 => Viseme::E,
                2 => Viseme::O,
                3 => Viseme::I,
                _ => Viseme::U,
            },
        };
        cues.push(VisemeCue {
            time: start_time + i as f32 * step,
            viseme,
        });
    }
    cues.push(VisemeCue {
        time: start_time + duration,
        viseme: Viseme::Rest,
    });
    LipSyncTrack {
        cues,
        mouth_assets: Default::default(),
    }
}

/// Optional OpenAI-compatible Chat Completions planner using system `curl` (zero extra crates).
/// Configured via `endpoint`, `api_key`, and `model` (e.g. from env vars).
pub struct OpenAiCompatiblePlanner {
    pub endpoint: String,
    pub api_key: String,
    pub model: String,
}

impl OpenAiCompatiblePlanner {
    pub fn from_env() -> Result<Self, AiError> {
        let endpoint = std::env::var("VECTORFILM_LLM_URL")
            .unwrap_or_else(|_| "https://api.openai.com/v1/chat/completions".to_string());
        let api_key = std::env::var("VECTORFILM_LLM_API_KEY")
            .map_err(|_| AiError::Planner("VECTORFILM_LLM_API_KEY is not set".to_string()))?;
        let model =
            std::env::var("VECTORFILM_LLM_MODEL").unwrap_or_else(|_| "gpt-4o-mini".to_string());
        Ok(Self {
            endpoint,
            api_key,
            model,
        })
    }

    fn call_chat(&self, system: &str, user: &str) -> Result<Project, AiError> {
        let body = serde_json::json!({
            "model": self.model,
            "temperature": 0.2,
            "response_format": { "type": "json_object" },
            "messages": [
                { "role": "system", "content": system },
                { "role": "user", "content": user }
            ]
        });
        let output = Command::new("curl")
            .args([
                "-sS",
                "-X",
                "POST",
                &self.endpoint,
                "-H",
                "Content-Type: application/json",
                "-H",
                &format!("Authorization: Bearer {}", self.api_key),
                "-d",
                &body.to_string(),
            ])
            .output()
            .map_err(|e| AiError::Planner(format!("failed to invoke curl: {e}")))?;

        if !output.status.success() {
            return Err(AiError::Planner(format!(
                "LLM HTTP request failed: {}",
                String::from_utf8_lossy(&output.stderr)
            )));
        }

        let resp: serde_json::Value = serde_json::from_slice(&output.stdout)?;
        let content = resp["choices"][0]["message"]["content"]
            .as_str()
            .ok_or_else(|| AiError::Planner(format!("unexpected LLM response: {resp}")))?;
        let project: Project = serde_json::from_str(content)?;
        Ok(project)
    }
}

impl ScenePlanner for OpenAiCompatiblePlanner {
    fn plan_scene(&self, request: &IntentRequest) -> Result<Project, AiError> {
        let system = format!(
            "You are VectorFilm AI Director. Output ONLY valid JSON matching this contract:\n{}",
            serde_json::to_string_pretty(&scene_dsl_contract())?
        );
        let user = format!(
            "Prompt: {}\nDuration hint: {}s\nAvailable assets: {}",
            request.prompt,
            request.duration_hint,
            serde_json::to_string(&request.available_assets)?
        );
        self.call_chat(&system, &user)
    }

    fn repair_scene(
        &self,
        request: &IntentRequest,
        mut broken: Project,
        diagnostics: &[String],
    ) -> Result<Project, AiError> {
        auto_repair_project(&mut broken);
        if broken.validate().is_ok() {
            return Ok(broken);
        }
        let system = "Repair the VectorFilm JSON so it passes all validation diagnostics. Output ONLY valid JSON.";
        let user = format!(
            "Original prompt: {}\nDiagnostics: {:?}\nBroken JSON:\n{}",
            request.prompt,
            diagnostics,
            serde_json::to_string(&broken)?
        );
        self.call_chat(system, &user)
    }
}
