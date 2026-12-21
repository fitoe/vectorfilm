use serde::de::{self, SeqAccess, Visitor};
use serde::ser::SerializeSeq;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use thiserror::Error;

pub mod acting;
pub mod humanoid;
pub mod interactive;
pub mod physics;
pub mod plugin;
pub mod rig;
pub mod rig3d;
pub mod state_machine;
pub mod stream;
pub mod vector;
pub mod vfpack;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub schema: String,
    pub project: String,
    pub duration: f32,
    #[serde(default = "default_canvas")]
    pub canvas: Canvas,
    #[serde(default)]
    pub assets: Vec<Asset>,
    #[serde(default)]
    pub audio: Vec<AudioTrack>,
    /// Reusable vector symbols/prefabs instantiated via `Layer.symbol_instance`.
    #[serde(default)]
    pub symbols: Vec<vector::VectorSymbol>,
    /// Shared compact font glyph tables (`font_id -> glyph_idx -> compact SVG d`) used by `GlyphRun`.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub glyph_fonts: HashMap<String, HashMap<String, String>>,
    /// Rive-style multi-layer animation state machines with crossfade & 1D blend trees.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub state_machines: Vec<state_machine::StateMachine>,
    /// Commercial host data bindings mapping external data paths to layer properties.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub data_bindings: Vec<state_machine::DataBinding>,
    /// Pixar OpenTimelineIO-style multi-track non-linear timeline tracks (`subtitle`, `overlay`, `hud`)
    /// whose clips span continuously across sub-second camera cuts without per-shot flickering or resetting.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<TimelineTrack>,
    pub shots: Vec<Shot>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimelineTrack {
    pub id: String,
    #[serde(default = "default_track_kind")]
    pub kind: String,
    #[serde(default)]
    pub clips: Vec<TimelineClip>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimelineClip {
    pub id: String,
    pub start: f32,
    pub duration: f32,
    #[serde(default)]
    pub layers: Vec<Layer>,
}

fn default_track_kind() -> String {
    "overlay".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AudioTrack {
    pub id: String,
    pub source: String,
    #[serde(default)]
    pub start: f32,
    #[serde(default = "default_volume")]
    pub volume: f32,
    #[serde(default = "default_audio_kind")]
    pub kind: String,
    /// Optional loop count from SWF StartSound `HasLoops` (`None` = play once, `Some(n)` = loop `n` times).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_count: Option<u32>,
    /// Optional stop timestamp in seconds (from SWF StartSound `SyncStop` or explicit `end`).
    #[serde(default, alias = "end", skip_serializing_if = "Option::is_none")]
    pub stop_at: Option<f32>,
    /// Clip duration in seconds (used for speaker lip-sync windowing and BGM auto-ducking).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<f32>,
    /// Optional fade-in duration in seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fade_in: Option<f32>,
    /// Optional fade-out duration in seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fade_out: Option<f32>,
    /// Dialogue speaker identifier (e.g. `"queen"`, `"snow_white"`) for speaker-isolated lip-sync.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speaker: Option<String>,
    /// Rhubarb / Preston Blair 8-Viseme phoneme cues (`[[local_sec, "X"|"A".."H"], ...]`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub visemes: Vec<(f32, String)>,
    /// Optional precomputed amplitude envelope (`0..=9` or `0.0..=1.0`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub envelope: Vec<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub envelope_fps: Option<f32>,
}

impl Default for AudioTrack {
    fn default() -> Self {
        Self {
            id: String::new(),
            source: String::new(),
            start: 0.0,
            volume: 1.0,
            kind: "bgm".to_string(),
            loop_count: None,
            stop_at: None,
            duration: None,
            fade_in: None,
            fade_out: None,
            speaker: None,
            visemes: Vec::new(),
            envelope: Vec::new(),
            envelope_fps: None,
        }
    }
}

fn default_volume() -> f32 {
    1.0
}

fn default_audio_kind() -> String {
    "bgm".to_string()
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct Canvas {
    pub width: u32,
    pub height: u32,
    #[serde(default = "default_background")]
    pub background: [u8; 4],
}

fn default_background() -> [u8; 4] {
    [248, 250, 252, 255]
}

fn default_canvas() -> Canvas {
    Canvas {
        width: 1280,
        height: 720,
        background: default_background(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Asset {
    pub id: String,
    pub kind: String,
    pub source: String,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            position: Animated::Static([0.0, 0.0]),
            zoom: Animated::Static(1.0),
            z: Animated::Static(0.0),
            perspective: 0.0,
            yaw: Animated::Static(0.0),
            pitch: Animated::Static(0.0),
            roll: Animated::Static(0.0),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum TransitionKind {
    #[default]
    Fade,
    /// Bright white anime impact flash cut.
    FlashCut,
    /// Classic Adobe Flash circular iris wipe opening/closing from center.
    IrisCircle,
    /// Directional cinema wipe from left to right.
    WipeLeft,
    /// Directional cinema wipe from right to left.
    WipeRight,
    /// High-speed horizontal camera whip pan.
    WhipPan,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct EvaluatedTransition {
    pub kind: TransitionKind,
    /// Normalized transition completeness: `0.0` = fully covered/obscured, `1.0` = fully revealed.
    pub progress: f32,
    pub is_out: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct Transition {
    #[serde(default)]
    pub kind: TransitionKind,
    pub duration: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Shot {
    pub id: String,
    pub start: f32,
    pub duration: f32,
    #[serde(default)]
    pub background: Option<[u8; 4]>,
    #[serde(default)]
    pub ground_y: Option<f32>,
    #[serde(default)]
    pub transition_in: Option<Transition>,
    #[serde(default)]
    pub transition_out: Option<Transition>,
    #[serde(default)]
    pub camera: Camera,
    #[serde(default)]
    pub skeletons: Vec<rig::Skeleton>,
    #[serde(default)]
    pub physics_world: Option<physics::PhysicsWorld>,
    #[serde(default)]
    pub post_process: Option<physics::PostProcess>,
    #[serde(default)]
    pub camera_shake: Option<physics::CameraShake>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on_enter: Vec<interactive::InteractiveAction>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on_exit: Vec<interactive::InteractiveAction>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on_key: Vec<interactive::KeyTrigger>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on_event: Vec<interactive::EventTrigger>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on_tick: Vec<interactive::InteractiveAction>,
    pub layers: Vec<Layer>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Camera {
    pub position: Animated<[f32; 2]>,
    pub zoom: Animated<f32>,
    /// Optional 2.5D camera Z dolly offset (default 0.0; negative moves toward background, positive pulls back).
    #[serde(default = "default_rotation_animated")]
    pub z: Animated<f32>,
    /// Optional 2.5D perspective focal distance in canvas pixels (0.0 = pure 2D orthographic; e.g. 900.0 = cinematic multiplane 2.5D!).
    #[serde(default)]
    pub perspective: f32,
    /// Optional 2.5D camera horizontal pan rotation (degrees).
    #[serde(default = "default_rotation_animated")]
    pub yaw: Animated<f32>,
    /// Optional 2.5D camera vertical tilt rotation (degrees).
    #[serde(default = "default_rotation_animated")]
    pub pitch: Animated<f32>,
    /// Optional cinema Dutch-angle camera roll rotation (degrees).
    #[serde(default = "default_rotation_animated")]
    pub roll: Animated<f32>,
}



#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum BlendMode {
    #[default]
    Normal,
    Multiply,
    Screen,
    Add,
    Overlay,
    Darken,
    Lighten,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "snake_case")]
pub enum Viseme {
    #[default]
    Rest,
    A,
    E,
    I,
    O,
    U,
    M,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct VisemeCue {
    pub time: f32,
    pub viseme: Viseme,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct LipSyncTrack {
    pub cues: Vec<VisemeCue>,
    #[serde(default)]
    pub mouth_assets: HashMap<Viseme, String>,
}

impl LipSyncTrack {
    pub fn viseme_at(&self, local_time: f32) -> Viseme {
        let mut current = Viseme::Rest;
        for cue in &self.cues {
            if cue.time <= local_time + f32::EPSILON {
                current = cue.viseme;
            } else {
                break;
            }
        }
        current
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TextStyle {
    pub content: String,
    #[serde(default = "default_font_size")]
    pub font_size: f32,
    #[serde(default = "default_text_color")]
    pub color: [u8; 4],
    #[serde(default)]
    pub font_family: Option<String>,
    #[serde(default)]
    pub align: TextAlign,
    #[serde(default)]
    pub max_width: Option<f32>,
    #[serde(default)]
    pub stroke_color: Option<[u8; 4]>,
    #[serde(default)]
    pub stroke_width: f32,
    #[serde(default = "default_line_height")]
    pub line_height: f32,
    /// Interactive editable input box (HTML5 `<vf-player>` / Studio runtime).
    #[serde(default, skip_serializing_if = "is_false")]
    pub input: bool,
    /// Placeholder text shown when `input` is true and content is empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    /// Optional VF-Action variable name bound bidirectionally to this text/input layer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub var_name: Option<String>,
    /// Allow multi-line wrapping / editing.
    #[serde(default, skip_serializing_if = "is_false")]
    pub multiline: bool,
    /// Ordered fallback font families for multilingual rendering.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub font_fallback: Vec<String>,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            content: String::new(),
            font_size: default_font_size(),
            color: default_text_color(),
            font_family: None,
            align: TextAlign::Left,
            max_width: None,
            stroke_color: None,
            stroke_width: 0.0,
            line_height: default_line_height(),
            input: false,
            placeholder: None,
            var_name: None,
            multiline: false,
            font_fallback: Vec::new(),
        }
    }
}

fn is_false(v: &bool) -> bool {
    !*v
}

fn default_line_height() -> f32 {
    1.35
}

fn default_font_size() -> f32 {
    36.0
}

fn default_text_color() -> [u8; 4] {
    [15, 23, 42, 255]
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct ParticleEmitter {
    #[serde(default)]
    pub seed: u64,
    pub rate: f32,
    pub lifetime: f32,
    #[serde(default)]
    pub spread: [f32; 2],
    #[serde(default)]
    pub velocity: [f32; 2],
    #[serde(default)]
    pub velocity_jitter: [f32; 2],
    #[serde(default)]
    pub gravity: [f32; 2],
    #[serde(default = "default_particle_scale_range")]
    pub scale_range: [f32; 2],
    #[serde(default)]
    pub rotation_speed: f32,
    /// Optional 2D Curl Noise vortex turbulence strength (px/s).
    #[serde(default)]
    pub turbulence_strength: f32,
    /// Spatial frequency scale for Curl Noise (default 0.008).
    #[serde(default = "default_turbulence_scale")]
    pub turbulence_scale: f32,
}

fn default_turbulence_scale() -> f32 {
    0.008
}

fn default_particle_scale_range() -> [f32; 2] {
    [0.25, 0.05]
}



#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Anchor {
    #[default]
    TopLeft,
    Center,
    BottomCenter,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BehaviorKind {
    Walk,
    IdleBreathe,
    Float,
    Pulse,
    WindSway,
    SpringBounce,
    AutoBlink,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct Behavior {
    pub kind: BehaviorKind,
    #[serde(default = "default_behavior_speed")]
    pub speed: f32,
    #[serde(default = "default_behavior_amp")]
    pub amplitude: f32,
}

fn default_behavior_speed() -> f32 {
    1.5
}

fn default_behavior_amp() -> f32 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BoneBinding {
    pub skeleton: String,
    pub bone: String,
    #[serde(default)]
    pub attach_to_end: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ImageLayer {
    pub source: String,
    #[serde(default)]
    pub width: Option<f32>,
    #[serde(default)]
    pub height: Option<f32>,
    #[serde(default)]
    pub anchor: Option<[f32; 2]>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VideoLayer {
    pub source: String,
    #[serde(default = "default_video_width")]
    pub width: u32,
    #[serde(default = "default_video_height")]
    pub height: u32,
    #[serde(default)]
    pub start: f32,
    #[serde(default)]
    pub loop_video: bool,
    #[serde(default = "default_true")]
    pub muted: bool,
}

fn default_video_width() -> u32 {
    320
}
fn default_video_height() -> u32 {
    240
}
fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Layer {
    pub id: String,
    #[serde(default)]
    pub parent: Option<String>,
    #[serde(default)]
    pub bone: Option<BoneBinding>,
    #[serde(default)]
    pub rigid_body: Option<String>,
    #[serde(default)]
    pub spring: Option<physics::SpringDynamics>,
    #[serde(default)]
    pub look_at: Option<physics::LookAt>,
    #[serde(default)]
    pub face_rig: Option<rig::FaceRig>,
    #[serde(default)]
    pub skinned_ribbon: Option<rig::SkinnedRibbon>,
    #[serde(default)]
    pub water: Option<physics::WaterSurface>,
    #[serde(default)]
    pub sph_fluid: Option<physics::SphFluid>,
    #[serde(default)]
    pub god_rays: Option<physics::GodRays>,
    #[serde(default)]
    pub trail: Option<physics::MotionTrail>,
    #[serde(default)]
    pub light: Option<physics::PointLight2D>,
    #[serde(default)]
    pub weather: Option<physics::WeatherEffect>,
    /// Native live cubic Bézier vector shape (Shape Morphing, Trim Paths, Control-Point Deformers).
    #[serde(default)]
    pub vector_shape: Option<vector::VectorShape>,
    /// Instantiate a reusable `Project.symbols` vector prefab with optional per-part color overrides.
    #[serde(default)]
    pub symbol_instance: Option<vector::SymbolInstance>,
    /// Move this layer smoothly along a Bézier curve (optional tangent rotation).
    #[serde(default)]
    pub follow_path: Option<vector::FollowPath>,
    /// Optional SVG `d` vector clipping mask path (clips this layer inside an arbitrary Bézier silhouette).
    #[serde(default)]
    pub clip_mask_d: Option<String>,
    /// Flash Mask Layer flag: if true, this layer's vector_shape is not rendered directly, but acts as a hardware mask for layers referencing it via `masked_by`.
    #[serde(default)]
    pub is_mask: bool,
    /// References a mask layer's `id` in the same shot or symbol (Flash multi-layer Mask Layer!).
    #[serde(default)]
    pub masked_by: Option<String>,
    /// Per-layer Flash vector filters (DropShadow, Glow, Blur).
    #[serde(default)]
    pub filters: Vec<vector::LayerFilter>,
    /// When true, layer is rendered in screen space (unaffected by camera pan, zoom, or shake).
    #[serde(default)]
    pub screen_space: bool,
    #[serde(default)]
    pub asset: String,
    #[serde(default)]
    pub text: Option<TextStyle>,
    #[serde(default)]
    pub particles: Option<ParticleEmitter>,
    #[serde(default)]
    pub clip_rect: Option<[f32; 4]>,
    #[serde(default)]
    pub anchor: Anchor,
    #[serde(default)]
    pub behaviors: Vec<Behavior>,
    #[serde(default)]
    pub transform: Transform,
    #[serde(default = "Visibility::full_shot")]
    pub visibility: Visibility,
    #[serde(default)]
    pub blend_mode: BlendMode,
    #[serde(default)]
    pub lip_sync: Option<LipSyncTrack>,
    #[serde(default)]
    pub ground: bool,
    #[serde(default)]
    pub ground_offset: f32,
    #[serde(default)]
    pub parallax: Option<f32>,
    #[serde(default)]
    pub slot: Option<String>,
    #[serde(default)]
    pub slot_variant: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interaction: Option<interactive::LayerInteraction>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video: Option<VideoLayer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<ImageLayer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_transform: Option<[f32; 8]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skew: Option<[f32; 2]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Transform {
    pub position: Animated<[f32; 2]>,
    #[serde(default = "default_scale_animated")]
    pub scale: Animated<[f32; 2]>,
    #[serde(default = "default_rotation_animated")]
    pub rotation: Animated<f32>,
    #[serde(default = "default_opacity_animated")]
    pub opacity: Animated<f32>,
    /// 2.5D Z depth in pixels (negative = farther background, 0 = focal plane, positive = foreground).
    #[serde(default = "default_rotation_animated")]
    pub z: Animated<f32>,
    /// 2.5D X-axis pitch rotation in degrees (e.g. top-down card flip / floor tilt).
    #[serde(default = "default_rotation_animated")]
    pub rotation_x: Animated<f32>,
    /// 2.5D Y-axis yaw rotation in degrees (e.g. book page flip / door swing / spinning card).
    #[serde(default = "default_rotation_animated")]
    pub rotation_y: Animated<f32>,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            position: Animated::Static([0.0, 0.0]),
            scale: default_scale_animated(),
            rotation: default_rotation_animated(),
            opacity: default_opacity_animated(),
            z: default_rotation_animated(),
            rotation_x: default_rotation_animated(),
            rotation_y: default_rotation_animated(),
        }
    }
}

fn default_scale_animated() -> Animated<[f32; 2]> {
    Animated::Static([1.0, 1.0])
}

fn default_rotation_animated() -> Animated<f32> {
    Animated::Static(0.0)
}

fn default_opacity_animated() -> Animated<f32> {
    Animated::Static(1.0)
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Visibility {
    pub from: f32,
    pub to: f32,
}

impl Visibility {
    /// Sentinel spanning the entire parent shot duration (used when `visibility` is omitted).
    pub fn full_shot() -> Self {
        Self { from: 0.0, to: f32::MAX }
    }
}

impl Visibility {
    pub fn is_visible_at(&self, local_time: f32) -> bool {
        local_time >= self.from && local_time <= self.to
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Easing {
    #[default]
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
    Step,
    CubicBezier(f32, f32, f32, f32),
}

impl Easing {
    pub fn apply(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Easing::Linear => t,
            Easing::EaseIn => t * t * t,
            Easing::EaseOut => {
                let u = 1.0 - t;
                1.0 - u * u * u
            }
            Easing::EaseInOut => {
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
                }
            }
            Easing::Step => {
                if t < 1.0 {
                    0.0
                } else {
                    1.0
                }
            }
            Easing::CubicBezier(x1, y1, x2, y2) => solve_cubic_bezier(t, x1, y1, x2, y2),
        }
    }
}

fn solve_cubic_bezier(x: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let mut lo = 0.0_f32;
    let mut hi = 1.0_f32;
    for _ in 0..16 {
        let mid = 0.5 * (lo + hi);
        let u = 1.0 - mid;
        let bx = 3.0 * u * u * mid * x1 + 3.0 * u * mid * mid * x2 + mid * mid * mid;
        if bx < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let s = 0.5 * (lo + hi);
    let u = 1.0 - s;
    3.0 * u * u * s * y1 + 3.0 * u * s * s * y2 + s * s * s
}

/// A single keyframe serialized as `[time, value]` or `[time, value, easing]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Keyframe<T> {
    pub time: f32,
    pub value: T,
    pub easing: Easing,
}

impl<T> Keyframe<T> {
    pub fn new(time: f32, value: T) -> Self {
        Self {
            time,
            value,
            easing: Easing::Linear,
        }
    }

    pub fn with_easing(time: f32, value: T, easing: Easing) -> Self {
        Self {
            time,
            value,
            easing,
        }
    }
}

impl<T: Serialize> Serialize for Keyframe<T> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let len = if self.easing == Easing::Linear { 2 } else { 3 };
        let mut seq = serializer.serialize_seq(Some(len))?;
        seq.serialize_element(&self.time)?;
        seq.serialize_element(&self.value)?;
        if self.easing != Easing::Linear {
            seq.serialize_element(&self.easing)?;
        }
        seq.end()
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Keyframe<T> {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct KeyframeVisitor<T>(PhantomData<T>);

        impl<'de, T: Deserialize<'de>> Visitor<'de> for KeyframeVisitor<T> {
            type Value = Keyframe<T>;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("a keyframe array [time, value] or [time, value, easing]")
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
            where
                A: SeqAccess<'de>,
            {
                let time: f32 = seq
                    .next_element()?
                    .ok_or_else(|| de::Error::invalid_length(0, &self))?;
                let value: T = seq
                    .next_element()?
                    .ok_or_else(|| de::Error::invalid_length(1, &self))?;
                let easing: Easing = seq.next_element()?.unwrap_or_default();
                if seq.next_element::<serde::de::IgnoredAny>()?.is_some() {
                    return Err(de::Error::invalid_length(4, &self));
                }
                Ok(Keyframe {
                    time,
                    value,
                    easing,
                })
            }
        }

        deserializer.deserialize_seq(KeyframeVisitor(PhantomData))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Keyframes<T> {
    pub keyframes: Vec<Keyframe<T>>,
}

impl<T> Default for Keyframes<T> {
    fn default() -> Self {
        Self {
            keyframes: Vec::new(),
        }
    }
}

/// Either a static value or an animated keyframe track.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum Animated<T> {
    Keyframes(Keyframes<T>),
    Static(T),
}

pub trait Interpolate: Copy {
    fn lerp(a: Self, b: Self, alpha: f32) -> Self;
}

impl Interpolate for f32 {
    fn lerp(a: Self, b: Self, alpha: f32) -> Self {
        a + (b - a) * alpha
    }
}

impl Interpolate for [f32; 2] {
    fn lerp(a: Self, b: Self, alpha: f32) -> Self {
        [a[0] + (b[0] - a[0]) * alpha, a[1] + (b[1] - a[1]) * alpha]
    }
}

impl Interpolate for [u8; 4] {
    fn lerp(a: Self, b: Self, alpha: f32) -> Self {
        let t = alpha.clamp(0.0, 1.0);
        [
            (a[0] as f32 + (b[0] as f32 - a[0] as f32) * t).round().clamp(0.0, 255.0) as u8,
            (a[1] as f32 + (b[1] as f32 - a[1] as f32) * t).round().clamp(0.0, 255.0) as u8,
            (a[2] as f32 + (b[2] as f32 - a[2] as f32) * t).round().clamp(0.0, 255.0) as u8,
            (a[3] as f32 + (b[3] as f32 - a[3] as f32) * t).round().clamp(0.0, 255.0) as u8,
        ]
    }
}

impl<T: Interpolate> Keyframes<T> {
    pub fn sample(&self, time: f32) -> Option<T> {
        let first = self.keyframes.first()?;
        if time <= first.time {
            return Some(first.value);
        }
        for pair in self.keyframes.windows(2) {
            let k0 = &pair[0];
            let k1 = &pair[1];
            if time <= k1.time {
                let span = k1.time - k0.time;
                let linear_alpha = if span <= f32::EPSILON {
                    1.0
                } else {
                    ((time - k0.time) / span).clamp(0.0, 1.0)
                };
                // Use the destination keyframe's easing curve for the incoming segment.
                let eased = k1.easing.apply(linear_alpha);
                return Some(T::lerp(k0.value, k1.value, eased));
            }
        }
        self.keyframes.last().map(|k| k.value)
    }
}

impl<T: Interpolate> Animated<T> {
    pub fn sample(&self, time: f32) -> Option<T> {
        match self {
            Animated::Static(v) => Some(*v),
            Animated::Keyframes(kf) => kf.sample(time),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct EvaluatedCamera {
    pub position: [f32; 2],
    pub zoom: f32,
    pub z: f32,
    pub perspective: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct EvaluatedTransform {
    pub position: [f32; 2],
    pub scale: [f32; 2],
    pub rotation: f32,
    pub opacity: f32,
    pub z: f32,
    pub rotation_x: f32,
    pub rotation_y: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EvaluatedLayer {
    pub shot_id: String,
    pub layer_id: String,
    pub asset_id: String,
    pub asset_source: String,
    pub text: Option<TextStyle>,
    pub blend_mode: BlendMode,
    pub active_viseme: Option<Viseme>,
    pub clip_rect: Option<[f32; 4]>,
    pub clip_mask: Option<vector::EvaluatedClipMask>,
    pub filters: Vec<vector::EvaluatedLayerFilter>,
    pub anchor: Anchor,
    pub screen_space: bool,
    pub deformed_mesh: Option<rig::DeformedMesh>,
    pub vector_shape: Option<vector::EvaluatedVectorShape>,
    pub transform: EvaluatedTransform,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EvaluatedScene {
    pub time: f32,
    pub canvas: Canvas,
    pub background: [u8; 4],
    pub shot_fade: f32,
    #[serde(default)]
    pub active_transition: Option<EvaluatedTransition>,
    pub camera: Option<EvaluatedCamera>,
    pub post_process: Option<physics::PostProcess>,
    /// Evaluated world-space 2D bone segments `[start_x, start_y, end_x, end_y]` for Studio debug overlay.
    #[serde(default)]
    pub debug_bones: Vec<[f32; 4]>,
    pub layers: Vec<EvaluatedLayer>,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ValidationError {
    #[error("schema must start with vectorfilm.scene/")]
    UnsupportedSchema,
    #[error("project duration must be positive")]
    InvalidDuration,
    #[error("canvas dimensions must be positive")]
    InvalidCanvas,
    #[error("duplicate id: {0}")]
    DuplicateId(String),
    #[error("asset reference not found: {0}")]
    MissingAsset(String),
    #[error("shot interval is outside project duration: {0}")]
    ShotOutsideProject(String),
    #[error("invalid transition in shot: {0}")]
    InvalidTransition(String),
    #[error("invalid camera in shot: {0}")]
    InvalidCamera(String),
    #[error("invalid visibility range in layer: {0}")]
    InvalidVisibility(String),
    #[error("invalid keyframe data in layer: {0}")]
    InvalidKeyframes(String),
    #[error("invalid audio track: {0}")]
    InvalidAudio(String),
    #[error("invalid lip sync track in layer: {0}")]
    InvalidLipSync(String),
    #[error("invalid text layer: {0}")]
    InvalidText(String),
    #[error("invalid parent hierarchy or cycle in layer: {0}")]
    InvalidHierarchy(String),
    #[error("invalid particle emitter in layer: {0}")]
    InvalidParticles(String),
}

impl Project {
    pub fn validate(&self) -> Result<(), Vec<ValidationError>> {
        let mut errors = Vec::new();
        if !self.schema.starts_with("vectorfilm.scene/") {
            errors.push(ValidationError::UnsupportedSchema);
        }
        if !self.duration.is_finite() || self.duration <= 0.0 {
            errors.push(ValidationError::InvalidDuration);
        }
        if self.canvas.width == 0 || self.canvas.height == 0 {
            errors.push(ValidationError::InvalidCanvas);
        }

        let mut ids = HashSet::new();
        let mut assets = HashSet::new();
        for asset in &self.assets {
            if !ids.insert(asset.id.clone()) {
                errors.push(ValidationError::DuplicateId(asset.id.clone()));
            }
            assets.insert(asset.id.clone());
        }

        for track in &self.audio {
            if !ids.insert(track.id.clone()) {
                errors.push(ValidationError::DuplicateId(track.id.clone()));
            }
            if !track.start.is_finite()
                || track.start < 0.0
                || track.start > self.duration
                || !track.volume.is_finite()
                || !(0.0..=2.0).contains(&track.volume)
            {
                errors.push(ValidationError::InvalidAudio(track.id.clone()));
            }
        }

        for shot in &self.shots {
            if !ids.insert(shot.id.clone()) {
                errors.push(ValidationError::DuplicateId(shot.id.clone()));
            }
            if !shot.start.is_finite()
                || !shot.duration.is_finite()
                || shot.start < 0.0
                || shot.duration <= 0.0
                || shot.start + shot.duration > self.duration + f32::EPSILON
            {
                errors.push(ValidationError::ShotOutsideProject(shot.id.clone()));
            }

            if let Some(t) = shot.transition_in {
                if !t.duration.is_finite() || t.duration < 0.0 || t.duration > shot.duration {
                    errors.push(ValidationError::InvalidTransition(shot.id.clone()));
                }
            }
            if let Some(t) = shot.transition_out {
                if !t.duration.is_finite() || t.duration < 0.0 || t.duration > shot.duration {
                    errors.push(ValidationError::InvalidTransition(shot.id.clone()));
                }
            }

            let valid_cam_pos = valid_animated(&shot.camera.position, shot.duration, |p| {
                p[0].is_finite() && p[1].is_finite()
            });
            let valid_cam_zoom = valid_animated(&shot.camera.zoom, shot.duration, |z| {
                z.is_finite() && *z > 0.0
            });
            if !(valid_cam_pos && valid_cam_zoom) {
                errors.push(ValidationError::InvalidCamera(shot.id.clone()));
            }

            for layer in &shot.layers {
                if !ids.insert(layer.id.clone()) {
                    errors.push(ValidationError::DuplicateId(layer.id.clone()));
                }
                if let Some(txt) = &layer.text {
                    if txt.content.trim().is_empty()
                        || !txt.font_size.is_finite()
                        || txt.font_size <= 0.0
                    {
                        errors.push(ValidationError::InvalidText(layer.id.clone()));
                    }
                } else if layer.skinned_ribbon.is_some()
                    || layer.water.is_some()
                    || layer.sph_fluid.is_some()
                    || layer.god_rays.is_some()
                    || layer.trail.is_some()
                    || layer.light.is_some()
                    || layer.weather.is_some()
                    || layer.vector_shape.is_some()
                    || layer.symbol_instance.is_some()
                {
                    // Procedural meshes (LBS ribbon, water, SPH fluid, god rays, trails, lights, weather) do not require an external SVG asset.
                } else if !layer.asset.is_empty() && !assets.contains(&layer.asset) {
                    errors.push(ValidationError::MissingAsset(layer.asset.clone()));
                }
                let is_full_shot = layer.visibility.to >= 1.0e30;
                if !layer.visibility.from.is_finite()
                    || (!is_full_shot && !layer.visibility.to.is_finite())
                    || (layer.particles.is_none() && layer.visibility.from < 0.0)
                    || (!is_full_shot && layer.visibility.from > layer.visibility.to)
                    || (!is_full_shot && layer.visibility.to > shot.duration + f32::EPSILON)
                {
                    errors.push(ValidationError::InvalidVisibility(layer.id.clone()));
                }

                let valid_pos = valid_animated(&layer.transform.position, shot.duration, |p| {
                    p[0].is_finite() && p[1].is_finite()
                });
                let valid_scale = valid_animated(&layer.transform.scale, shot.duration, |s| {
                    s[0].is_finite() && s[1].is_finite()
                });
                let valid_rot = valid_animated(&layer.transform.rotation, shot.duration, |r| {
                    r.is_finite()
                });
                let valid_opacity =
                    valid_animated(&layer.transform.opacity, shot.duration, |o| {
                        o.is_finite() && (0.0..=1.0).contains(o)
                    });

                if !(valid_pos && valid_scale && valid_rot && valid_opacity) {
                    errors.push(ValidationError::InvalidKeyframes(layer.id.clone()));
                }

                if let Some(lip) = &layer.lip_sync {
                    let mut prev_t = -f32::INFINITY;
                    let valid_cues = lip.cues.iter().all(|c| {
                        let ok = c.time.is_finite()
                            && c.time >= 0.0
                            && c.time <= shot.duration + f32::EPSILON
                            && c.time >= prev_t;
                        prev_t = c.time;
                        ok
                    });
                    let valid_assets = lip.mouth_assets.values().all(|aid| assets.contains(aid));
                    if !(valid_cues && valid_assets) {
                        errors.push(ValidationError::InvalidLipSync(layer.id.clone()));
                    }
                }

                if let Some(p) = &layer.particles {
                    let valid = p.rate.is_finite()
                        && p.rate > 0.0
                        && p.lifetime.is_finite()
                        && p.lifetime > 0.0
                        && (p.rate * p.lifetime) <= 5000.0;
                    if !valid {
                        errors.push(ValidationError::InvalidParticles(layer.id.clone()));
                    }
                }
            }

            // Validate parent-child layer hierarchy within the shot (existence & no cycles).
            let shot_layer_map: HashMap<&str, Option<&str>> = shot
                .layers
                .iter()
                .map(|l| (l.id.as_str(), l.parent.as_deref()))
                .collect();
            for layer in &shot.layers {
                if let Some(mut cur_parent) = layer.parent.as_deref() {
                    let mut visited = HashSet::new();
                    visited.insert(layer.id.as_str());
                    loop {
                        if !shot_layer_map.contains_key(cur_parent) || !visited.insert(cur_parent) {
                            errors.push(ValidationError::InvalidHierarchy(layer.id.clone()));
                            break;
                        }
                        match shot_layer_map.get(cur_parent).copied().flatten() {
                            Some(next_parent) => cur_parent = next_parent,
                            None => break,
                        }
                    }
                }
            }
        }

        for track in &self.tracks {
            if !ids.insert(track.id.clone()) {
                errors.push(ValidationError::DuplicateId(track.id.clone()));
            }
            for clip in &track.clips {
                if !ids.insert(clip.id.clone()) {
                    errors.push(ValidationError::DuplicateId(clip.id.clone()));
                }
                if !clip.start.is_finite()
                    || !clip.duration.is_finite()
                    || clip.start < 0.0
                    || clip.duration <= 0.0
                    || clip.start + clip.duration > self.duration + f32::EPSILON
                {
                    errors.push(ValidationError::ShotOutsideProject(clip.id.clone()));
                }
                for layer in &clip.layers {
                    if !ids.insert(layer.id.clone()) {
                        errors.push(ValidationError::DuplicateId(layer.id.clone()));
                    }
                    if let Some(txt) = &layer.text {
                        if txt.content.trim().is_empty()
                            || !txt.font_size.is_finite()
                            || txt.font_size <= 0.0
                        {
                            errors.push(ValidationError::InvalidText(layer.id.clone()));
                        }
                    }
                }
            }
        }

        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    pub fn validate_assets_exist(&self, base_dir: &Path) -> Vec<PathBuf> {
        self.assets
            .iter()
            .map(|a| base_dir.join(&a.source))
            .filter(|p| !p.exists())
            .collect()
    }

    pub fn sample_position(&self, shot_id: &str, layer_id: &str, time: f32) -> Option<[f32; 2]> {
        let shot = self.shots.iter().find(|s| s.id == shot_id)?;
        let layer = shot.layers.iter().find(|l| l.id == layer_id)?;
        layer.transform.position.sample(time)
    }

    pub fn sample_layer(
        &self,
        shot_id: &str,
        layer_id: &str,
        local_time: f32,
    ) -> Option<EvaluatedTransform> {
        let shot = self.shots.iter().find(|s| s.id == shot_id)?;
        let layer = shot.layers.iter().find(|l| l.id == layer_id)?;
        Some(evaluate_transform(&layer.transform, local_time))
    }

    pub fn evaluate_at(&self, global_time: f32) -> EvaluatedScene {
        let time = global_time.clamp(0.0, self.duration);
        let mut active_camera = None;
        let mut active_post_process = None;
        let mut active_transition: Option<EvaluatedTransition> = None;
        let mut debug_bones: Vec<[f32; 4]> = Vec::new();
        let mut background = self.canvas.background;
        let mut shot_fade = 1.0_f32;
        let mut evaluated_layers = Vec::new();

        // Pick the active shot (if multiple overlap, prefer the latest shot starting <= time).
        let active_shot = self.shots.iter().rev().find(|shot| {
            let shot_end = shot.start + shot.duration;
            time >= shot.start && time <= shot_end + f32::EPSILON
        });

        if let Some(shot) = active_shot {
            let local_time = (time - shot.start).clamp(0.0, shot.duration);
            if let Some(bg) = shot.background {
                background = bg;
            }
            active_post_process = shot.post_process;
            let mut cam_pos = shot.camera.position.sample(local_time).unwrap_or([0.0, 0.0]);
            if let Some(shake) = &shot.camera_shake {
                let offset = physics::evaluate_camera_shake(shake, local_time);
                cam_pos[0] += offset[0];
                cam_pos[1] += offset[1];
            }
            active_camera = Some(EvaluatedCamera {
                position: cam_pos,
                zoom: shot.camera.zoom.sample(local_time).unwrap_or(1.0).max(0.01),
                z: shot.camera.z.sample(local_time).unwrap_or(0.0),
                perspective: shot.camera.perspective.max(0.0),
                yaw: shot.camera.yaw.sample(local_time).unwrap_or(0.0),
                pitch: shot.camera.pitch.sample(local_time).unwrap_or(0.0),
                roll: shot.camera.roll.sample(local_time).unwrap_or(0.0),
            });

            if let Some(t_in) = shot.transition_in {
                if t_in.duration > 0.0 && local_time < t_in.duration {
                    let p = (local_time / t_in.duration).clamp(0.0, 1.0);
                    if t_in.kind == TransitionKind::Fade {
                        shot_fade = shot_fade.min(p);
                    } else if t_in.kind == TransitionKind::WhipPan {
                        let ease = 1.0 - (1.0 - p) * (1.0 - p);
                        if let Some(cam) = &mut active_camera {
                            cam.position[0] -= (1.0 - ease) * self.canvas.width as f32 * 0.85;
                        }
                    }
                    active_transition = Some(EvaluatedTransition {
                        kind: t_in.kind,
                        progress: p,
                        is_out: false,
                    });
                }
            }
            if let Some(t_out) = shot.transition_out {
                let remaining = shot.duration - local_time;
                if t_out.duration > 0.0 && remaining < t_out.duration {
                    let p = (remaining / t_out.duration).clamp(0.0, 1.0);
                    if t_out.kind == TransitionKind::Fade {
                        shot_fade = shot_fade.min(p);
                    } else if t_out.kind == TransitionKind::WhipPan {
                        let ease = 1.0 - p * p;
                        if let Some(cam) = &mut active_camera {
                            cam.position[0] += ease * self.canvas.width as f32 * 0.85;
                        }
                    }
                    active_transition = Some(EvaluatedTransition {
                        kind: t_out.kind,
                        progress: p,
                        is_out: true,
                    });
                }
            }

            let mut evaluated_skeletons: HashMap<&str, HashMap<String, rig::EvaluatedBone>> =
                HashMap::with_capacity(shot.skeletons.len());
            for skel in &shot.skeletons {
                let eval_bones = rig::evaluate_skeleton(skel, local_time);
                for b in eval_bones.values() {
                    debug_bones.push([b.start[0], b.start[1], b.end[0], b.end[1]]);
                }
                for wm in &skel.weighted_meshes {
                    let dm = rig::evaluate_weighted_mesh(wm, &eval_bones);
                    evaluated_layers.push(EvaluatedLayer {
                        shot_id: shot.id.clone(),
                        layer_id: format!("{}_{}", skel.id, wm.id),
                        asset_id: String::new(),
                        asset_source: String::new(),
                        text: None,
                        blend_mode: BlendMode::Normal,
                        active_viseme: None,
                        clip_rect: None,
                        clip_mask: None,
                        filters: Vec::new(),
                        anchor: Anchor::TopLeft,
                        screen_space: false,
                        deformed_mesh: Some(dm),
                        vector_shape: None,
                        transform: EvaluatedTransform {
                            position: [0.0, 0.0],
                            scale: [1.0, 1.0],
                            rotation: 0.0,
                            opacity: shot_fade,
                            z: 0.0,
                            rotation_x: 0.0,
                            rotation_y: 0.0,
                        },
                    });
                }
                evaluated_skeletons.insert(skel.id.as_str(), eval_bones);
            }

            let evaluated_bodies = shot
                .physics_world
                .as_ref()
                .map(|w| physics::evaluate_physics_world(w, local_time))
                .unwrap_or_default();

            let mut local_evals: HashMap<&str, EvaluatedTransform> =
                HashMap::with_capacity(shot.layers.len());
            let mut parent_map: HashMap<&str, Option<&str>> =
                HashMap::with_capacity(shot.layers.len());
            for layer in &shot.layers {
                let mut eval = evaluate_transform(&layer.transform, local_time);
                if let Some(spring) = &layer.spring {
                    eval.position = physics::evaluate_spring_vec2(spring, local_time, |t| {
                        layer.transform.position.sample(t).unwrap_or([0.0, 0.0])
                    });
                }
                if let Some(fp) = &layer.follow_path {
                    if let Some((pt, ang)) = fp.evaluate(local_time) {
                        eval.position = pt;
                        if fp.orient_to_path {
                            eval.rotation += ang;
                        }
                    }
                }
                apply_behaviors(&mut eval, &layer.behaviors, local_time);
                if let Some(face) = &layer.face_rig {
                    let period = face.blink_interval.max(0.8);
                    let blink_dur = face.blink_duration.clamp(0.05, 0.35);
                    let ph = local_time % period;
                    if ph < blink_dur {
                        let close = ((ph / blink_dur) * std::f32::consts::PI).sin();
                        eval.scale[1] *= (1.0 - close * 0.90).max(0.1);
                    }
                    if face.smile_pulse.abs() > 1e-4 {
                        let sp = 1.0 + (local_time * 1.8).sin() * face.smile_pulse.clamp(0.0, 0.12);
                        eval.scale[0] *= sp;
                    }
                }
                if let Some(body_id) = &layer.rigid_body {
                    if let Some(body) = evaluated_bodies.get(body_id) {
                        eval.position = body.position;
                        eval.rotation += body.rotation;
                    }
                }
                if let Some(binding) = &layer.bone {
                    if let Some(bone) = evaluated_skeletons
                        .get(binding.skeleton.as_str())
                        .and_then(|m| m.get(&binding.bone))
                    {
                        let anchor_pt = if binding.attach_to_end {
                            bone.end
                        } else {
                            bone.start
                        };
                        let rad = bone.angle_deg.to_radians();
                        let (s, c) = rad.sin_cos();
                        let lx = eval.position[0];
                        let ly = eval.position[1];
                        eval.position = [
                            anchor_pt[0] + lx * c - ly * s,
                            anchor_pt[1] + lx * s + ly * c,
                        ];
                        eval.rotation += bone.angle_deg;
                    }
                }
                local_evals.insert(layer.id.as_str(), eval);
                parent_map.insert(layer.id.as_str(), layer.parent.as_deref());
            }

            let mut world_map: HashMap<&str, EvaluatedTransform> =
                HashMap::with_capacity(shot.layers.len());
            for layer in &shot.layers {
                let wt = resolve_world_transform(layer.id.as_str(), &local_evals, &parent_map);
                world_map.insert(layer.id.as_str(), wt);
            }

            // Pre-evaluate Flash Mask Layers (`is_mask: true`) so any layer referencing `masked_by` gets its world-space clip mask!
            let mut shot_masks: HashMap<&str, vector::EvaluatedClipMask> = HashMap::new();
            for layer in &shot.layers {
                if layer.is_mask && layer.visibility.is_visible_at(local_time) {
                    if let Some(vs) = &layer.vector_shape {
                        if let Some(ev) = vector::evaluate_vector_shape(vs, local_time) {
                            let mask_tf = resolve_world_transform(
                                layer.id.as_str(),
                                &local_evals,
                                &parent_map,
                            );
                            shot_masks.insert(
                                layer.id.as_str(),
                                vector::EvaluatedClipMask {
                                    path: ev.path,
                                    transform: mask_tf,
                                },
                            );
                        }
                    }
                }
            }

            for layer in &shot.layers {
                if layer.is_mask || !layer.visibility.is_visible_at(local_time) {
                    continue;
                }
                let active_viseme = layer
                    .lip_sync
                    .as_ref()
                    .map(|lip| lip.viseme_at(local_time));
                let effective_asset_id = active_viseme
                    .and_then(|v| {
                        layer
                            .lip_sync
                            .as_ref()
                            .and_then(|lip| lip.mouth_assets.get(&v))
                    })
                    .cloned()
                    .unwrap_or_else(|| layer.asset.clone());

                let asset_source = self
                    .assets
                    .iter()
                    .find(|a| a.id == effective_asset_id)
                    .map(|a| a.source.clone())
                    .unwrap_or_default();

                let mut world_transform = world_map
                    .get(layer.id.as_str())
                    .copied()
                    .unwrap_or_else(|| {
                        resolve_world_transform(layer.id.as_str(), &local_evals, &parent_map)
                    });

                if let Some(look) = &layer.look_at {
                    let target_pt = look
                        .target_layer
                        .as_deref()
                        .and_then(|tid| {
                            world_map
                                .get(tid)
                                .map(|wt| wt.position)
                                .or_else(|| evaluated_bodies.get(tid).map(|b| b.position))
                        })
                        .or(look.point);
                    if let Some(tp) = target_pt {
                        let dx = tp[0] - world_transform.position[0];
                        let dy = tp[1] - world_transform.position[1];
                        let dist = dx.hypot(dy).max(1e-3);
                        let raw_deg = dy.atan2(dx).to_degrees();
                        let clamped_deg = raw_deg.clamp(-look.max_angle_deg, look.max_angle_deg);
                        world_transform.rotation += clamped_deg * 0.5;
                        if look.max_shift > 0.0 {
                            world_transform.position[0] += (dx / dist) * look.max_shift;
                            world_transform.position[1] += (dy / dist) * look.max_shift;
                        }
                    }
                }

                if layer.ground {
                    if let Some(gy) = shot.ground_y {
                        world_transform.position[1] = gy + layer.ground_offset;
                    }
                }
                if !layer.screen_space {
                    if let Some(px) = layer.parallax {
                        world_transform.position[0] += cam_pos[0] * (1.0 - px);
                        world_transform.position[1] += cam_pos[1] * (1.0 - px);
                    }
                }

                let deformed_mesh = if let Some(ribbon) = &layer.skinned_ribbon {
                    evaluated_skeletons
                        .get(ribbon.skeleton.as_str())
                        .and_then(|bones| rig::evaluate_skinned_ribbon(ribbon, bones))
                        .map(|mut m| {
                            if let Some(tex_id) = &ribbon.texture_asset {
                                m.texture_source = self
                                    .assets
                                    .iter()
                                    .find(|a| a.id == *tex_id)
                                    .map(|a| a.source.clone());
                            }
                            m
                        })
                } else if let Some(water) = &layer.water {
                    Some(physics::evaluate_water_surface(
                        water,
                        world_transform.position,
                        local_time,
                    ))
                } else if let Some(sph) = &layer.sph_fluid {
                    Some(physics::evaluate_sph_fluid(sph, local_time))
                } else if let Some(rays) = &layer.god_rays {
                    Some(physics::evaluate_god_rays(rays, local_time))
                } else if let Some(light) = &layer.light {
                    Some(physics::evaluate_point_light(
                        light,
                        world_transform.position,
                        local_time,
                    ))
                } else if let Some(weather) = &layer.weather {
                    Some(physics::evaluate_weather(
                        weather,
                        self.canvas.width as f32,
                        self.canvas.height as f32,
                        local_time,
                    ))
                } else if let Some(trail) = &layer.trail {
                    let samples = trail.samples.clamp(3, 64) as usize;
                    let mut pts = Vec::with_capacity(samples);
                    let target_layer = shot.layers.iter().find(|l| l.id == trail.target);
                    for s in 0..samples {
                        let frac = s as f32 / (samples - 1) as f32;
                        let st = (local_time - trail.duration * (1.0 - frac)).max(0.0);
                        if let Some(tl) = target_layer {
                            if let Some(bid) = &tl.rigid_body {
                                if let Some(pw) = &shot.physics_world {
                                    if let Some(b) = physics::evaluate_physics_world(pw, st).get(bid) {
                                        pts.push(b.position);
                                        continue;
                                    }
                                }
                            }
                            let mut te = evaluate_transform(&tl.transform, st);
                            apply_behaviors(&mut te, &tl.behaviors, st);
                            pts.push(te.position);
                        } else if let Some(pw) = &shot.physics_world {
                            if let Some(b) = physics::evaluate_physics_world(pw, st).get(&trail.target) {
                                pts.push(b.position);
                            }
                        }
                    }
                    physics::evaluate_motion_trail(trail, &pts)
                } else {
                    None
                };

                let evaluated_vector = layer
                    .vector_shape
                    .as_ref()
                    .and_then(|vs| vector::evaluate_vector_shape(vs, local_time));
                let evaluated_clip_mask = if let Some(mask_id) = &layer.masked_by {
                    shot_masks.get(mask_id.as_str()).cloned()
                } else {
                    layer
                        .clip_mask_d
                        .as_deref()
                        .and_then(|d| vector::BezierPath::from_svg_d(d).ok())
                        .map(|path| vector::EvaluatedClipMask {
                            path,
                            transform: world_transform,
                        })
                };
                let evaluated_filters: Vec<vector::EvaluatedLayerFilter> = layer
                    .filters
                    .iter()
                    .map(|f| f.evaluate(local_time))
                    .collect();

                if let Some(inst) = &layer.symbol_instance {
                    self.expand_symbol_instance(
                        inst,
                        &shot.id,
                        &layer.id,
                        time,
                        local_time,
                        world_transform,
                        layer.blend_mode,
                        layer.clip_rect,
                        evaluated_clip_mask.as_ref(),
                        &evaluated_filters,
                        layer.anchor,
                        layer.screen_space,
                        0,
                        &mut evaluated_layers,
                    );
                } else if let Some(emitter) = &layer.particles {
                    let emit_start = layer.visibility.from;
                    let emit_local_t = (local_time - emit_start).max(0.0);
                    let first_idx = ((emit_local_t - emitter.lifetime) * emitter.rate)
                        .floor()
                        .max(0.0) as u64;
                    let last_idx = (emit_local_t * emitter.rate).floor().max(0.0) as u64;

                    for idx in first_idx..=last_idx {
                        let spawn_t = idx as f32 / emitter.rate;
                        let age = emit_local_t - spawn_t;
                        if age < 0.0 || age >= emitter.lifetime {
                            continue;
                        }
                        let progress = (age / emitter.lifetime).clamp(0.0, 1.0);
                        let rx = rand_signed(emitter.seed, idx, 1);
                        let ry = rand_signed(emitter.seed, idx, 2);
                        let rvx = rand_signed(emitter.seed, idx, 3);
                        let rvy = rand_signed(emitter.seed, idx, 4);
                        let rrot = rand_unit(emitter.seed, idx, 5) * 360.0;

                        let vx = emitter.velocity[0] + rvx * emitter.velocity_jitter[0];
                        let vy = emitter.velocity[1] + rvy * emitter.velocity_jitter[1];
                        let mut px = world_transform.position[0]
                            + rx * emitter.spread[0] * 0.5
                            + vx * age
                            + 0.5 * emitter.gravity[0] * age * age;
                        let mut py = world_transform.position[1]
                            + ry * emitter.spread[1] * 0.5
                            + vy * age
                            + 0.5 * emitter.gravity[1] * age * age;
                        if emitter.turbulence_strength.abs() > 1e-4 {
                            let scale = emitter.turbulence_scale.max(0.0005);
                            let curl = physics::curl_noise_2d(
                                px * scale,
                                py * scale,
                                local_time,
                                (emitter.seed as u32).wrapping_add(idx as u32),
                            );
                            px += curl[0] * emitter.turbulence_strength * age;
                            py += curl[1] * emitter.turbulence_strength * age;
                        }
                        let scale = emitter.scale_range[0]
                            + (emitter.scale_range[1] - emitter.scale_range[0]) * progress;
                        let fade = if progress < 0.1 {
                            progress / 0.1
                        } else {
                            1.0 - (progress - 0.1) / 0.9
                        };

                        evaluated_layers.push(EvaluatedLayer {
                            shot_id: shot.id.clone(),
                            layer_id: format!("{}_p{idx}", layer.id),
                            asset_id: effective_asset_id.clone(),
                            asset_source: asset_source.clone(),
                            text: layer.text.clone(),
                            blend_mode: layer.blend_mode,
                            active_viseme,
                            clip_rect: layer.clip_rect,
                            clip_mask: evaluated_clip_mask.clone(),
                            filters: evaluated_filters.clone(),
                            anchor: layer.anchor,
                            screen_space: layer.screen_space,
                            deformed_mesh: None,
                            vector_shape: None,
                            transform: EvaluatedTransform {
                                position: [px, py],
                                scale: [
                                    world_transform.scale[0] * scale,
                                    world_transform.scale[1] * scale,
                                ],
                                rotation: world_transform.rotation
                                    + rrot
                                    + emitter.rotation_speed * age,
                                opacity: (world_transform.opacity * fade).clamp(0.0, 1.0),
                                z: world_transform.z,
                                rotation_x: world_transform.rotation_x,
                                rotation_y: world_transform.rotation_y,
                            },
                        });
                    }
                } else {
                    evaluated_layers.push(EvaluatedLayer {
                        shot_id: shot.id.clone(),
                        layer_id: layer.id.clone(),
                        asset_id: effective_asset_id,
                        asset_source,
                        text: layer.text.clone(),
                        blend_mode: layer.blend_mode,
                        active_viseme,
                        clip_rect: layer.clip_rect,
                        clip_mask: evaluated_clip_mask,
                        filters: evaluated_filters,
                        anchor: layer.anchor,
                        screen_space: layer.screen_space,
                        deformed_mesh,
                        vector_shape: evaluated_vector,
                        transform: world_transform,
                    });
                }
            }
        }

        // Evaluate OpenTimelineIO-style multi-track timeline clips (`self.tracks`) continuously across camera cuts!
        for track in &self.tracks {
            for clip in &track.clips {
                let is_last_moment = (time - (clip.start + clip.duration)).abs() <= 1e-4 && time >= self.duration - 0.05;
                if !(time >= clip.start && (time < clip.start + clip.duration || is_last_moment)) {
                    continue;
                }
                let clip_local_t = (time - clip.start).clamp(0.0, clip.duration);
                let mut local_evals: HashMap<&str, EvaluatedTransform> = HashMap::with_capacity(clip.layers.len());
                let mut parent_map: HashMap<&str, Option<&str>> = HashMap::with_capacity(clip.layers.len());
                for layer in &clip.layers {
                    let mut eval = evaluate_transform(&layer.transform, clip_local_t);
                    apply_behaviors(&mut eval, &layer.behaviors, clip_local_t);
                    local_evals.insert(layer.id.as_str(), eval);
                    parent_map.insert(layer.id.as_str(), layer.parent.as_deref());
                }
                for layer in &clip.layers {
                    if layer.is_mask || !layer.visibility.is_visible_at(clip_local_t) {
                        continue;
                    }
                    let world_transform = resolve_world_transform(layer.id.as_str(), &local_evals, &parent_map);
                    let evaluated_vector = layer
                        .vector_shape
                        .as_ref()
                        .and_then(|vs| vector::evaluate_vector_shape(vs, clip_local_t));
                    let evaluated_clip_mask = layer
                        .clip_mask_d
                        .as_deref()
                        .and_then(|d| vector::BezierPath::from_svg_d(d).ok())
                        .map(|path| vector::EvaluatedClipMask {
                            path,
                            transform: world_transform,
                        });
                    let evaluated_filters: Vec<vector::EvaluatedLayerFilter> = layer
                        .filters
                        .iter()
                        .map(|f| f.evaluate(clip_local_t))
                        .collect();
                    if let Some(inst) = &layer.symbol_instance {
                        self.expand_symbol_instance(
                            inst,
                            &clip.id,
                            &layer.id,
                            time,
                            clip_local_t,
                            world_transform,
                            layer.blend_mode,
                            layer.clip_rect,
                            evaluated_clip_mask.as_ref(),
                            &evaluated_filters,
                            layer.anchor,
                            layer.screen_space,
                            0,
                            &mut evaluated_layers,
                        );
                    } else {
                        let asset_source = self
                            .assets
                            .iter()
                            .find(|a| a.id == layer.asset)
                            .map(|a| a.source.clone())
                            .unwrap_or_default();
                        evaluated_layers.push(EvaluatedLayer {
                            shot_id: clip.id.clone(),
                            layer_id: layer.id.clone(),
                            asset_id: layer.asset.clone(),
                            asset_source,
                            text: layer.text.clone(),
                            blend_mode: layer.blend_mode,
                            active_viseme: None,
                            clip_rect: layer.clip_rect,
                            clip_mask: evaluated_clip_mask,
                            filters: evaluated_filters,
                            anchor: layer.anchor,
                            screen_space: layer.screen_space,
                            deformed_mesh: None,
                            vector_shape: evaluated_vector,
                            transform: world_transform,
                        });
                    }
                }
            }
        }

        // In 2.5D mode (any non-zero Z depth), stably sort world-space layers back-to-front (painter's order) while keeping screen_space overlays on top.
        let has_depth = evaluated_layers.iter().any(|l| !l.screen_space && l.transform.z.abs() > 1e-4);
        if has_depth {
            evaluated_layers.sort_by(|a, b| {
                match (a.screen_space, b.screen_space) {
                    (false, true) => std::cmp::Ordering::Less,
                    (true, false) => std::cmp::Ordering::Greater,
                    (true, true) => std::cmp::Ordering::Equal,
                    (false, false) => a
                        .transform
                        .z
                        .partial_cmp(&b.transform.z)
                        .unwrap_or(std::cmp::Ordering::Equal),
                }
            });
        }

        EvaluatedScene {
            time,
            canvas: self.canvas,
            background,
            shot_fade,
            active_transition,
            camera: active_camera,
            post_process: active_post_process,
            debug_bones,
            layers: evaluated_layers,
        }
    }

    /// Samples speaker-isolated Rhubarb 8-Viseme / envelope mouth openness `(viseme_code, openness_0_to_1)`
    /// at `global_time` — matching `VectorFilmPlayer` in `runtime/vectorfilm-player.js` 1-to-1!
    pub fn sample_speaker_mouth(&self, global_time: f32, speaker: &str) -> (Option<String>, f32) {
        let mut best_code: Option<String> = None;
        let mut peak_open = 0.0_f32;
        for tr in &self.audio {
            if tr.kind != "voice" {
                continue;
            }
            if speaker != "any" && tr.speaker.as_deref() != Some(speaker) {
                continue;
            }
            let local = global_time - tr.start;
            let end_rel = tr
                .duration
                .or_else(|| tr.stop_at.map(|e| (e - tr.start).max(0.0)))
                .unwrap_or(0.0);
            if local < 0.0 || (end_rel > 0.0 && local > end_rel) {
                continue;
            }
            if !tr.visemes.is_empty() {
                let mut code = "X";
                for (ct, c) in &tr.visemes {
                    if local >= *ct {
                        code = c.as_str();
                    } else {
                        break;
                    }
                }
                let open = match code {
                    "X" | "A" => 0.0,
                    "B" => 0.34,
                    "F" => 0.36,
                    "G" => 0.44,
                    "H" => 0.50,
                    "C" => 0.62,
                    "E" => 0.72,
                    "D" => 0.94,
                    _ => 0.0,
                };
                best_code = Some(code.to_string());
                if open > peak_open {
                    peak_open = open;
                }
            } else if !tr.envelope.is_empty() {
                let efps = tr.envelope_fps.unwrap_or(15.0).max(1.0);
                let idx_f = local * efps;
                let i0 = idx_f.floor() as usize;
                if i0 < tr.envelope.len() {
                    let i1 = (i0 + 1).min(tr.envelope.len() - 1);
                    let f = idx_f - i0 as f32;
                    let raw = tr.envelope[i0] * (1.0 - f) + tr.envelope[i1] * f;
                    let norm = if raw > 1.05 { raw / 9.0 } else { raw };
                    if norm > peak_open {
                        peak_open = norm.clamp(0.0, 1.0);
                    }
                }
            } else if end_rel > 0.0 {
                let syll = ((local * 14.5).sin() * 0.55 + (local * 23.1).sin() * 0.3 + 0.35).max(0.0);
                if syll > peak_open {
                    peak_open = syll.min(1.0);
                }
            }
        }
        (best_code, peak_open)
    }

    #[allow(clippy::too_many_arguments)]
    fn expand_symbol_instance(
        &self,
        inst: &vector::SymbolInstance,
        shot_id: &str,
        prefix_id: &str,
        global_time: f32,
        parent_time: f32,
        parent_world: EvaluatedTransform,
        parent_blend: BlendMode,
        parent_clip_rect: Option<[f32; 4]>,
        parent_clip_mask: Option<&vector::EvaluatedClipMask>,
        parent_filters: &[vector::EvaluatedLayerFilter],
        parent_anchor: Anchor,
        parent_screen_space: bool,
        depth: usize,
        out: &mut Vec<EvaluatedLayer>,
    ) {
        if depth > 8 {
            return;
        }
        let Some(sym) = self.symbols.iter().find(|s| s.id == inst.symbol) else {
            return;
        };
        if let Some(rig3d_def) = sym.rig3d_value() {
            let lip_enabled = inst.auto_lip_sync().or_else(|| sym.auto_lip_sync()).unwrap_or(false);
            let lip_speaker = if lip_enabled {
                inst.lip_sync_speaker()
                    .or_else(|| sym.lip_sync_speaker())
                    .or(Some("any"))
            } else {
                inst.lip_sync_speaker()
            };
            let (vis_code, mo) = if let Some(spk) = lip_speaker {
                self.sample_speaker_mouth(global_time, spk)
            } else {
                (None, 0.0)
            };
            let (rig_parts, _sockets) = rig3d::evaluate_rig3d_instance(
                &rig3d_def,
                inst.rig3d_track(),
                parent_time,
                vis_code.as_deref(),
                mo,
                &inst.color_overrides,
            );
            // Preserve optical depth-of-field blur on Rig3D parts, while NEVER duplicating outer silhouette
            // `drop_shadow` / `glow` filters onto 40 internal face/bang/ear/brow sub-paths!
            let rig_part_filters: Vec<vector::EvaluatedLayerFilter> = parent_filters
                .iter()
                .filter(|f| matches!(f, vector::EvaluatedLayerFilter::Blur { .. }))
                .cloned()
                .collect();
            for rp in rig_parts {
                let mut part_tf = parent_world;
                part_tf.opacity = (parent_world.opacity * rp.opacity).clamp(0.0, 1.0);
                part_tf.z = parent_world.z + rp.z.clamp(-950.0, 950.0) * 5e-4;
                let eff_blend = if rp.blend_mode != BlendMode::Normal {
                    rp.blend_mode
                } else {
                    parent_blend
                };
                out.push(EvaluatedLayer {
                    shot_id: shot_id.to_string(),
                    layer_id: format!("{prefix_id}_{}", rp.id),
                    asset_id: String::new(),
                    asset_source: String::new(),
                    text: None,
                    blend_mode: eff_blend,
                    active_viseme: None,
                    clip_rect: parent_clip_rect,
                    clip_mask: parent_clip_mask.cloned(),
                    filters: rig_part_filters.clone(),
                    anchor: parent_anchor,
                    screen_space: parent_screen_space,
                    deformed_mesh: None,
                    vector_shape: Some(rp.shape),
                    transform: part_tf,
                });
            }
            return;
        }
        let internal_time = inst.resolve_internal_time(parent_time, sym.duration);

        // 1. Expand shorthand `parts` (backward-compatible static/deforming parts)
        for part in &sym.parts {
            let mut part_shape = part.shape.clone();
            if let Some(&ov_col) = inst.color_overrides.get(&part.id) {
                if let Some(fill) = &part_shape.fill {
                    part_shape.fill = Some(fill.with_color_override(ov_col));
                }
            }
            if let Some(ev_part) = vector::evaluate_vector_shape(&part_shape, internal_time) {
                let rad = parent_world.rotation.to_radians();
                let (s, c) = rad.sin_cos();
                let ox = part.offset[0] * parent_world.scale[0];
                let oy = part.offset[1] * parent_world.scale[1];
                let mut part_tf = parent_world;
                part_tf.position = [
                    parent_world.position[0] + ox * c - oy * s,
                    parent_world.position[1] + ox * s + oy * c,
                ];
                out.push(EvaluatedLayer {
                    shot_id: shot_id.to_string(),
                    layer_id: format!("{prefix_id}_{}", part.id),
                    asset_id: String::new(),
                    asset_source: String::new(),
                    text: None,
                    blend_mode: parent_blend,
                    active_viseme: None,
                    clip_rect: parent_clip_rect,
                    clip_mask: parent_clip_mask.cloned(),
                    filters: parent_filters.to_vec(),
                    anchor: parent_anchor,
                    screen_space: parent_screen_space,
                    deformed_mesh: None,
                    vector_shape: Some(ev_part),
                    transform: part_tf,
                });
            }
        }

        // 2. Expand full Flash MovieClip nested `layers` (with independent timeline, internal hierarchy, masks, filters, and recursive nested symbols!)
        if sym.layers.is_empty() {
            return;
        }

        let mut local_evals: HashMap<&str, EvaluatedTransform> =
            HashMap::with_capacity(sym.layers.len());
        let mut parent_map: HashMap<&str, Option<&str>> =
            HashMap::with_capacity(sym.layers.len());
        // Resolve active slots (symbol defaults overridden by instance slots + speaker-isolated Rhubarb lip-sync!)
        let mut active_slots: HashMap<String, String> = sym.default_slots.clone();
        for (k, v) in &inst.slots {
            if !k.starts_with("__") {
                if let Some(val) = vector::resolve_slot_value(v, parent_time) {
                    active_slots.insert(k.clone(), val);
                }
            }
        }
        let cur_expr = inst
            .expression_at(parent_time)
            .or_else(|| active_slots.get("expression").cloned())
            .unwrap_or_default();
        if !cur_expr.is_empty() && !active_slots.contains_key("expression") {
            active_slots.insert("expression".to_string(), cur_expr.clone());
        }
        let lip_enabled = inst.auto_lip_sync().or_else(|| sym.auto_lip_sync()).unwrap_or(false);
        let lip_speaker = if lip_enabled {
            inst.lip_sync_speaker()
                .or_else(|| sym.lip_sync_speaker())
                .or(Some("any"))
        } else {
            inst.lip_sync_speaker()
        };
        let mut mouth_open = 0.0_f32;
        if let Some(spk) = lip_speaker {
            if cur_expr != "sleep" {
                let (_vis, mo) = self.sample_speaker_mouth(global_time, spk);
                mouth_open = mo;
            }
        }
        if lip_enabled && !inst.slots.contains_key("mouth") {
            let slot_val = if cur_expr == "sleep" || mouth_open < 0.15 {
                "idle"
            } else if mouth_open >= 0.55 {
                "gasp"
            } else {
                "speak"
            };
            active_slots.insert("mouth".to_string(), slot_val.to_string());
        }

        // Deterministic per-actor blink phase so offline renders blink naturally like JS player
        let actor_phase = prefix_id
            .bytes()
            .fold(0u32, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u32)) as f32
            * 0.17;
        let blink_cycle = (global_time + actor_phase).rem_euclid(3.7);
        let blink_scale_y = if cur_expr != "sleep" && blink_cycle < 0.13 {
            let p = (blink_cycle / 0.13) * std::f32::consts::PI;
            (1.0 - p.sin() * 0.88).max(0.12)
        } else {
            1.0
        };

        for child in &sym.layers {
            if let (Some(sl), Some(sv)) = (&child.slot, &child.slot_variant) {
                if let Some(active) = active_slots.get(sl) {
                    if active != sv {
                        continue;
                    }
                }
            }
            let mut eval = evaluate_transform(&child.transform, internal_time);
            if let Some(fp) = &child.follow_path {
                if let Some((pt, ang)) = fp.evaluate(internal_time) {
                    eval.position = pt;
                    if fp.orient_to_path {
                        eval.rotation += ang;
                    }
                }
            }
            apply_behaviors(&mut eval, &child.behaviors, internal_time);
            if blink_scale_y < 0.99 && (child.id.ends_with("_eye_l") || child.id.ends_with("_eye_r")) {
                eval.scale[1] *= blink_scale_y;
            }
            if mouth_open > 0.03 && child.slot.is_none() && child.id.ends_with("_mouth") {
                eval.scale[1] *= 1.0 + mouth_open * 1.15;
            }
            local_evals.insert(child.id.as_str(), eval);
            parent_map.insert(child.id.as_str(), child.parent.as_deref());
        }

        let mut sym_masks: HashMap<&str, vector::EvaluatedClipMask> = HashMap::new();
        for child in &sym.layers {
            if let (Some(sl), Some(sv)) = (&child.slot, &child.slot_variant) {
                if let Some(active) = active_slots.get(sl) {
                    if active != sv {
                        continue;
                    }
                }
            }
            if child.is_mask && child.visibility.is_visible_at(internal_time) {
                if let Some(vs) = &child.vector_shape {
                    if let Some(ev) = vector::evaluate_vector_shape(vs, internal_time) {
                        let child_local_world =
                            resolve_world_transform(child.id.as_str(), &local_evals, &parent_map);
                        let mut combined_tf = compose_transform(parent_world, child_local_world);
                        combined_tf.z = parent_world.z + child_local_world.z * 1e-3;
                        sym_masks.insert(
                            child.id.as_str(),
                            vector::EvaluatedClipMask {
                                path: ev.path,
                                transform: combined_tf,
                            },
                        );
                    }
                }
            }
        }

        for child in &sym.layers {
            if let (Some(sl), Some(sv)) = (&child.slot, &child.slot_variant) {
                if let Some(active) = active_slots.get(sl) {
                    if active != sv {
                        continue;
                    }
                }
            }
            if child.is_mask || !child.visibility.is_visible_at(internal_time) {
                continue;
            }
            let child_local_world =
                resolve_world_transform(child.id.as_str(), &local_evals, &parent_map);
            let mut combined_tf = compose_transform(parent_world, child_local_world);
            combined_tf.z = parent_world.z + child_local_world.z * 1e-3;

            let child_clip_mask = if let Some(mid) = &child.masked_by {
                sym_masks.get(mid.as_str()).cloned().or_else(|| parent_clip_mask.cloned())
            } else if let Some(d) = &child.clip_mask_d {
                vector::BezierPath::from_svg_d(d)
                    .ok()
                    .map(|path| vector::EvaluatedClipMask {
                        path,
                        transform: combined_tf,
                    })
                    .or_else(|| parent_clip_mask.cloned())
            } else {
                parent_clip_mask.cloned()
            };

            let mut combined_filters = parent_filters.to_vec();
            for f in &child.filters {
                combined_filters.push(f.evaluate(internal_time));
            }

            let child_prefix = format!("{prefix_id}_{}", child.id);
            if let Some(nested_inst) = &child.symbol_instance {
                let mut merged_inst = nested_inst.clone();
                for (k, v) in &inst.color_overrides {
                    merged_inst.color_overrides.entry(k.clone()).or_insert(*v);
                }
                self.expand_symbol_instance(
                    &merged_inst,
                    shot_id,
                    &child_prefix,
                    global_time,
                    internal_time,
                    combined_tf,
                    child.blend_mode,
                    child.clip_rect.or(parent_clip_rect),
                    child_clip_mask.as_ref(),
                    &combined_filters,
                    child.anchor,
                    child.screen_space || parent_screen_space,
                    depth + 1,
                    out,
                );
            } else if let Some(vs) = &child.vector_shape {
                let mut vs_cloned = vs.clone();
                if let Some(&ov_col) = inst.color_overrides.get(&child.id) {
                    if let Some(fill) = &vs_cloned.fill {
                        vs_cloned.fill = Some(fill.with_color_override(ov_col));
                    }
                }
                if let Some(ev_vs) = vector::evaluate_vector_shape(&vs_cloned, internal_time) {
                    out.push(EvaluatedLayer {
                        shot_id: shot_id.to_string(),
                        layer_id: child_prefix,
                        asset_id: String::new(),
                        asset_source: String::new(),
                        text: child.text.clone(),
                        blend_mode: child.blend_mode,
                        active_viseme: None,
                        clip_rect: child.clip_rect.or(parent_clip_rect),
                        clip_mask: child_clip_mask,
                        filters: combined_filters,
                        anchor: child.anchor,
                        screen_space: child.screen_space || parent_screen_space,
                        deformed_mesh: None,
                        vector_shape: Some(ev_vs),
                        transform: combined_tf,
                    });
                }
            }
        }
    }
}

fn compose_transform(parent: EvaluatedTransform, child: EvaluatedTransform) -> EvaluatedTransform {
    let rad = parent.rotation.to_radians();
    let (sin_r, cos_r) = rad.sin_cos();
    let sx = child.position[0] * parent.scale[0];
    let sy = child.position[1] * parent.scale[1];
    let flip_sign = if parent.scale[0] * parent.scale[1] < 0.0 {
        -1.0
    } else {
        1.0
    };
    EvaluatedTransform {
        position: [
            parent.position[0] + sx * cos_r - sy * sin_r,
            parent.position[1] + sx * sin_r + sy * cos_r,
        ],
        scale: [
            parent.scale[0] * child.scale[0],
            parent.scale[1] * child.scale[1],
        ],
        rotation: parent.rotation + child.rotation * flip_sign,
        opacity: (parent.opacity * child.opacity).clamp(0.0, 1.0),
        z: parent.z + child.z,
        rotation_x: parent.rotation_x + child.rotation_x,
        rotation_y: parent.rotation_y + child.rotation_y * flip_sign,
    }
}

fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e3779b97f4a7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}

fn rand_unit(seed: u64, idx: u64, channel: u64) -> f32 {
    let h = splitmix64(seed ^ idx.wrapping_mul(0x517cc1b727220a95) ^ channel.wrapping_mul(0x9e3779b9));
    ((h >> 40) as f32) / ((1u64 << 24) as f32)
}

fn rand_signed(seed: u64, idx: u64, channel: u64) -> f32 {
    rand_unit(seed, idx, channel) * 2.0 - 1.0
}

fn resolve_world_transform(
    layer_id: &str,
    local_evals: &HashMap<&str, EvaluatedTransform>,
    parent_map: &HashMap<&str, Option<&str>>,
) -> EvaluatedTransform {
    let mut chain = Vec::new();
    let mut visited = HashSet::new();
    let mut cur = Some(layer_id);
    while let Some(id) = cur {
        if !visited.insert(id) {
            break;
        }
        if let Some(t) = local_evals.get(id) {
            chain.push(*t);
        }
        cur = parent_map.get(id).copied().flatten();
    }
    chain.reverse();
    let mut acc = EvaluatedTransform {
        position: [0.0, 0.0],
        scale: [1.0, 1.0],
        rotation: 0.0,
        opacity: 1.0,
        z: 0.0,
        rotation_x: 0.0,
        rotation_y: 0.0,
    };
    for child in chain {
        acc = compose_transform(acc, child);
    }
    acc
}

fn apply_behaviors(eval: &mut EvaluatedTransform, behaviors: &[Behavior], local_time: f32) {
    for b in behaviors {
        let phase = local_time * b.speed * std::f32::consts::TAU;
        match b.kind {
            BehaviorKind::Walk => {
                // Stepping vertical bounce + rhythmic body sway.
                eval.position[1] -= phase.sin().abs() * 10.0 * b.amplitude;
                eval.rotation += (phase * 0.5).sin() * 4.5 * b.amplitude;
            }
            BehaviorKind::IdleBreathe => {
                let s = 1.0 + phase.sin() * 0.025 * b.amplitude;
                eval.scale[0] *= s;
                eval.scale[1] *= 2.0 - s;
            }
            BehaviorKind::Float => {
                eval.position[1] += phase.sin() * 12.0 * b.amplitude;
                eval.rotation += (phase * 0.5).cos() * 3.0 * b.amplitude;
            }
            BehaviorKind::Pulse => {
                let s = 1.0 + phase.sin() * 0.08 * b.amplitude;
                eval.scale[0] *= s;
                eval.scale[1] *= s;
            }
            BehaviorKind::WindSway => {
                // Multi-frequency organic wind sway for trees, grass, and foliage.
                let sway = (phase.sin() + 0.45 * (phase * 2.17 + 1.1).sin()) * 4.5 * b.amplitude;
                eval.rotation += sway;
                eval.position[0] += sway * 0.8;
            }
            BehaviorKind::SpringBounce => {
                // Damped harmonic spring bounce with squash & stretch volume preservation.
                let cycle = (local_time * b.speed) % 1.0;
                let bounce = (cycle * std::f32::consts::PI).sin().abs();
                eval.position[1] -= bounce * 28.0 * b.amplitude;
                let squash = (1.0 - bounce) * 0.14 * b.amplitude;
                eval.scale[0] *= 1.0 + squash;
                eval.scale[1] *= (1.0 - squash).max(0.5);
            }
            BehaviorKind::AutoBlink => {
                // Natural periodic eye blink (closes quickly for ~0.14s every ~3.2s).
                let period = (3.2 / b.speed.max(0.2)).max(0.8);
                let phase_t = local_time % period;
                let blink_dur = 0.14;
                if phase_t < blink_dur {
                    let close = ((phase_t / blink_dur) * std::f32::consts::PI).sin();
                    eval.scale[1] *= (1.0 - close * 0.92 * b.amplitude.clamp(0.2, 1.0)).max(0.08);
                }
            }
        }
    }
}

fn evaluate_transform(transform: &Transform, local_time: f32) -> EvaluatedTransform {
    EvaluatedTransform {
        position: transform.position.sample(local_time).unwrap_or([0.0, 0.0]),
        scale: transform.scale.sample(local_time).unwrap_or([1.0, 1.0]),
        rotation: transform.rotation.sample(local_time).unwrap_or(0.0),
        opacity: transform
            .opacity
            .sample(local_time)
            .unwrap_or(1.0)
            .clamp(0.0, 1.0),
        z: transform.z.sample(local_time).unwrap_or(0.0),
        rotation_x: transform.rotation_x.sample(local_time).unwrap_or(0.0),
        rotation_y: transform.rotation_y.sample(local_time).unwrap_or(0.0),
    }
}

fn valid_animated<T, F>(anim: &Animated<T>, duration: f32, check_value: F) -> bool
where
    F: Fn(&T) -> bool,
{
    match anim {
        Animated::Static(v) => check_value(v),
        Animated::Keyframes(kf) => valid_keyframes(kf, duration, check_value),
    }
}

fn valid_keyframes<T, F>(frames: &Keyframes<T>, duration: f32, check_value: F) -> bool
where
    F: Fn(&T) -> bool,
{
    if frames.keyframes.is_empty() {
        return false;
    }
    let mut previous = -f32::INFINITY;
    frames.keyframes.iter().all(|kf| {
        let valid = kf.time.is_finite()
            && kf.time >= 0.0
            && kf.time <= duration + f32::EPSILON
            && kf.time >= previous
            && check_value(&kf.value);
        previous = kf.time;
        valid
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_project() -> Project {
        Project {
            schema: "vectorfilm.scene/v0".to_string(),
            project: "test-proj".to_string(),
            duration: 8.0,
            canvas: default_canvas(),
            assets: vec![Asset {
                id: "fox".to_string(),
                kind: "character".to_string(),
                source: "assets/fox.svg".to_string(),
            }],
            audio: Vec::new(),
            symbols: Vec::new(),
            glyph_fonts: std::collections::HashMap::new(),
            state_machines: Vec::new(),
            data_bindings: Vec::new(),
            tracks: Vec::new(),
            shots: vec![Shot {
                id: "shot-001".to_string(),
                start: 0.0,
                duration: 8.0,
                background: None,
                ground_y: None,
                transition_in: None,
                transition_out: None,
                camera: Camera {
                    position: Animated::Static([0.0, 0.0]),
                    zoom: Animated::Static(1.0), ..Default::default()
                },
                skeletons: Vec::new(),
                physics_world: None,
                post_process: None,
                camera_shake: None,
                on_enter: Vec::new(),
                on_exit: Vec::new(),
            on_key: Vec::new(),
            on_event: Vec::new(),
            on_tick: Vec::new(),
                layers: vec![Layer {
                    id: "fox-main".to_string(),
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
                    asset: "fox".to_string(),
                    anchor: Anchor::TopLeft,
                    behaviors: Vec::new(),
                    transform: Transform {
                        position: Animated::Keyframes(Keyframes {
                            keyframes: vec![
                                Keyframe::new(0.0, [0.0, 0.0]),
                                Keyframe::new(8.0, [120.0, 40.0]),
                            ],
                        }),
                        scale: default_scale_animated(),
                        rotation: default_rotation_animated(),
                        opacity: default_opacity_animated(),
                        ..Default::default()
                    },
                    visibility: Visibility { from: 0.0, to: 8.0 },
                    text: None,
                    particles: None,
                    clip_rect: None,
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
                }],
            }],
        }
    }

    #[test]
    fn validates_and_samples_position() {
        let project = sample_project();
        assert!(project.validate().is_ok());
        assert_eq!(
            project.sample_position("shot-001", "fox-main", 4.0),
            Some([60.0, 20.0])
        );
    }

    #[test]
    fn evaluates_visibility_and_camera() {
        let mut project = sample_project();
        project.shots[0].layers[0].visibility = Visibility { from: 2.0, to: 6.0 };

        let before = project.evaluate_at(1.0);
        assert!(before.layers.is_empty());

        let during = project.evaluate_at(4.0);
        assert_eq!(during.layers.len(), 1);
        assert_eq!(during.layers[0].transform.position, [60.0, 20.0]);
        assert_eq!(during.layers[0].transform.opacity, 1.0);

        let after = project.evaluate_at(7.0);
        assert!(after.layers.is_empty());
    }

    #[test]
    fn catches_invalid_visibility_and_camera() {
        let mut project = sample_project();
        project.shots[0].camera.zoom = Animated::Static(0.0);
        project.shots[0].layers[0].visibility = Visibility {
            from: 5.0,
            to: 3.0,
        };
        let errs = project.validate().unwrap_err();
        assert!(errs.contains(&ValidationError::InvalidCamera("shot-001".to_string())));
        assert!(errs.contains(&ValidationError::InvalidVisibility("fox-main".to_string())));
    }

    #[test]
    fn supports_easing_and_fade_transitions() {
        let kf = Keyframes {
            keyframes: vec![
                Keyframe::new(0.0, 0.0_f32),
                Keyframe::with_easing(2.0, 100.0_f32, Easing::EaseInOut),
            ],
        };
        // Midpoint of ease-in-out is 50.0, quarter point is < 25.0 (slow start)
        assert!((kf.sample(1.0).unwrap() - 50.0).abs() < 1e-4);
        assert!(kf.sample(0.5).unwrap() < 20.0);

        let mut project = sample_project();
        project.shots[0].transition_in = Some(Transition {
            kind: TransitionKind::Fade,
            duration: 2.0,
        });
        assert!((project.evaluate_at(1.0).shot_fade - 0.5).abs() < 1e-4);
        assert!((project.evaluate_at(3.0).shot_fade - 1.0).abs() < 1e-4);
    }

    #[test]
    fn evaluates_lip_sync_blend_mode_and_audio_validation() {
        let mut project = sample_project();
        project.assets.push(Asset {
            id: "fox-mouth-a".to_string(),
            kind: "prop".to_string(),
            source: "assets/fox-a.svg".to_string(),
        });
        project.audio.push(AudioTrack {
            id: "bgm".to_string(),
            source: "audio/theme.wav".to_string(),
            start: 0.0,
            volume: 0.8,
            kind: "bgm".to_string(),
            ..Default::default()
        });
        project.shots[0].layers[0].blend_mode = BlendMode::Multiply;
        let mut mouth_assets = HashMap::new();
        mouth_assets.insert(Viseme::A, "fox-mouth-a".to_string());
        project.shots[0].layers[0].lip_sync = Some(LipSyncTrack {
            cues: vec![
                VisemeCue {
                    time: 0.0,
                    viseme: Viseme::Rest,
                },
                VisemeCue {
                    time: 1.5,
                    viseme: Viseme::A,
                },
            ],
            mouth_assets,
        });

        assert!(project.validate().is_ok());
        let at_2s = project.evaluate_at(2.0);
        assert_eq!(at_2s.layers[0].blend_mode, BlendMode::Multiply);
        assert_eq!(at_2s.layers[0].active_viseme, Some(Viseme::A));
        assert_eq!(at_2s.layers[0].asset_id, "fox-mouth-a");
    }

    #[test]
    fn evaluates_parent_hierarchy_and_catches_cycles() {
        let mut project = sample_project();
        project.shots[0].layers.push(Layer {
            id: "fox-hat".to_string(),
            parent: Some("fox-main".to_string()),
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
            asset: "fox".to_string(),
            text: None,
            particles: None,
            clip_rect: None,
            anchor: Anchor::TopLeft,
            behaviors: Vec::new(),
            transform: Transform {
                position: Animated::Static([10.0, -20.0]),
                scale: Animated::Static([0.5, 0.5]),
                rotation: Animated::Static(15.0),
                opacity: Animated::Static(0.8), ..Default::default()
            },
            visibility: Visibility { from: 0.0, to: 8.0 },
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

        assert!(project.validate().is_ok());
        // At t=4.0s, fox-main is at [60.0, 20.0], so fox-hat inherits [70.0, 0.0]
        let eval = project.evaluate_at(4.0);
        assert_eq!(eval.layers[1].transform.position, [70.0, 0.0]);
        assert_eq!(eval.layers[1].transform.scale, [0.5, 0.5]);
        assert_eq!(eval.layers[1].transform.rotation, 15.0);
        assert!((eval.layers[1].transform.opacity - 0.8).abs() < 1e-5);

        // Introduce cycle: fox-main -> fox-hat -> fox-main
        project.shots[0].layers[0].parent = Some("fox-hat".to_string());
        let errs = project.validate().unwrap_err();
        assert!(errs.contains(&ValidationError::InvalidHierarchy("fox-main".to_string())));
        assert!(errs.contains(&ValidationError::InvalidHierarchy("fox-hat".to_string())));
    }

    #[test]
    fn evaluates_deterministic_particles() {
        let mut project = sample_project();
        project.shots[0].layers.push(Layer {
            id: "stardust".to_string(),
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
            asset: "fox".to_string(),
            text: None,
            particles: Some(ParticleEmitter {
                seed: 42,
                rate: 10.0,
                lifetime: 2.0,
                spread: [200.0, 40.0],
                velocity: [0.0, 50.0],
                velocity_jitter: [20.0, 10.0],
                gravity: [0.0, 30.0],
                scale_range: [0.3, 0.05],
                rotation_speed: 45.0,
                turbulence_strength: 0.0,
                turbulence_scale: 0.008,
            }),
            clip_rect: None,
            anchor: Anchor::TopLeft,
            behaviors: Vec::new(),
            transform: Transform {
                position: Animated::Static([640.0, 100.0]),
                scale: default_scale_animated(),
                rotation: default_rotation_animated(),
                opacity: default_opacity_animated(), ..Default::default()
            },
            visibility: Visibility { from: 0.0, to: 8.0 },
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

        assert!(project.validate().is_ok());
        let first = project.evaluate_at(3.5);
        let _other = project.evaluate_at(1.2);
        let second = project.evaluate_at(3.5);
        assert_eq!(first.layers.len(), second.layers.len());
        assert!(first.layers.len() > 15);
        assert_eq!(first.layers, second.layers);
    }

    #[test]
    fn evaluates_speaker_isolated_rhubarb_lipsync_in_symbols() {
        let json = serde_json::json!({
            "schema": "vectorfilm.scene/v0",
            "project": "lipsync_parity",
            "duration": 4.0,
            "canvas": { "width": 1280, "height": 720, "background": [0, 0, 0, 255] },
            "audio": [{
                "id": "vo_queen",
                "kind": "voice",
                "speaker": "queen",
                "source": "vo_queen.mp3",
                "start": 1.0,
                "duration": 2.0,
                "visemes": [[0.0, "X"], [0.2, "B"], [0.6, "D"], [1.4, "X"]]
            }],
            "symbols": [
                {
                    "id": "queen_sym",
                    "duration": 2.0,
                    "auto_lip_sync": true,
                    "lip_sync_speaker": "queen",
                    "default_slots": { "mouth": "idle" },
                    "layers": [
                        { "id": "m_idle", "slot": "mouth", "slot_variant": "idle", "vector_shape": { "d": "M 0 0 L 10 0", "stroke": { "color": [255,0,0,255], "width": 2.0 } }, "transform": { "position": [0.0, 0.0] } },
                        { "id": "m_speak", "slot": "mouth", "slot_variant": "speak", "vector_shape": { "d": "M 0 0 L 10 4 L 0 4 Z", "fill": { "kind": "solid", "color": [200,0,0,255] } }, "transform": { "position": [0.0, 0.0] } },
                        { "id": "m_gasp", "slot": "mouth", "slot_variant": "gasp", "vector_shape": { "d": "M 0 0 L 10 10 L 0 10 Z", "fill": { "kind": "solid", "color": [255,0,0,255] } }, "transform": { "position": [0.0, 0.0] } }
                    ]
                },
                {
                    "id": "dwarf_sym",
                    "duration": 2.0,
                    "auto_lip_sync": true,
                    "lip_sync_speaker": "dwarf",
                    "default_slots": { "mouth": "idle" },
                    "layers": [
                        { "id": "d_idle", "slot": "mouth", "slot_variant": "idle", "vector_shape": { "d": "M 0 0 L 10 0", "stroke": { "color": [0,255,0,255], "width": 2.0 } }, "transform": { "position": [0.0, 0.0] } },
                        { "id": "d_gasp", "slot": "mouth", "slot_variant": "gasp", "vector_shape": { "d": "M 0 0 L 10 10 L 0 10 Z", "fill": { "kind": "solid", "color": [0,255,0,255] } }, "transform": { "position": [0.0, 0.0] } }
                    ]
                }
            ],
            "shots": [{
                "id": "S01",
                "start": 0.0,
                "duration": 4.0,
                "layers": [
                    { "id": "queen_speaking", "symbol_instance": { "symbol": "queen_sym", "auto_lip_sync": true, "lip_sync_speaker": "queen" }, "transform": { "position": [400.0, 360.0] } },
                    { "id": "queen_muted_clone", "symbol_instance": { "symbol": "queen_sym", "auto_lip_sync": false }, "transform": { "position": [600.0, 360.0] } },
                    { "id": "dwarf_listener", "symbol_instance": { "symbol": "dwarf_sym" }, "transform": { "position": [800.0, 360.0] } }
                ]
            }]
        });

        let proj: Project = serde_json::from_value(json).expect("parse project");
        // At t = 1.7s (local = 0.7s -> viseme "D" -> openness 0.94 -> "gasp"):
        // ONLY queen_speaking opens to "gasp"; queen_muted_clone (auto_lip_sync=false) and dwarf_listener stay "idle"!
        let ev = proj.evaluate_at(1.7);
        let ids: Vec<&str> = ev.layers.iter().map(|l| l.layer_id.as_str()).collect();
        assert!(ids.contains(&"queen_speaking_m_gasp"), "got: {ids:?}");
        assert!(ids.contains(&"queen_muted_clone_m_idle"), "got: {ids:?}");
        assert!(ids.contains(&"dwarf_listener_d_idle"), "got: {ids:?}");
    }
}
