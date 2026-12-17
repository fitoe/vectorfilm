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
    GradientStop, LayerFilter, LoopMode, SymbolPart, VectorFill, VectorShape, VectorSymbol,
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
}

impl CreateFilmOptions {
    pub fn new(prompt: impl Into<String>) -> Self {
        Self {
            prompt: prompt.into(),
            with_audio: false,
            audio_dir: None,
            audio_prefix: "assets/story_audio".to_string(),
            custom_symbols: Vec::new(),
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
    let mut screenplay = expand_prompt_to_screenplay(&opts.prompt, genre, &opts.custom_symbols);

    // Register any user-supplied traced/imported symbols
    for sym in &opts.custom_symbols {
        if !screenplay.custom_symbols.iter().any(|s| s.id == sym.id) {
            screenplay.custom_symbols.push(sym.clone());
        }
    }

    let mut project = compile_screenplay_to_project(&screenplay);
    project.project = format!("create-{:?}", genre).to_lowercase();

    // Stage 2b & 3: Upgrade character motion with Disney-12-Principles acting + bind semantic VFX
    let mut vfx_bound = Vec::new();
    for (s_idx, shot) in project.shots.iter_mut().enumerate() {
        if let Some(sb) = screenplay.shots.get(s_idx) {
            let shot_context = format!(
                "{} {} {} {}",
                opts.prompt,
                sb.title,
                format!("{:?}", sb.mood),
                sb.dialogue.iter().map(|d| d.text.as_str()).collect::<Vec<_>>().join(" ")
            );
            let rep = bind_semantic_vfx(shot, &shot_context, &format!("{:?}", sb.mood));
            for tag in rep.tags {
                if !vfx_bound.contains(&tag) {
                    vfx_bound.push(tag);
                }
            }

            // Apply procedural squash-and-stretch acting to custom actor layers
            for ab in &sb.actors {
                if let Some(layer) = shot.layers.iter_mut().find(|l| l.id == ab.id) {
                    let action_hint = format!("{} {}", sb.title, opts.prompt);
                    let preset = ActionPreset::from_hint(&action_hint);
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

/// Expands a single-sentence prompt into a structured 3-act 4-shot `Screenplay`
/// with genre-matched 2.5D multiplane sets, bespoke pure-vector character symbols,
/// dynamic cinematography, and timed dialogue.
pub fn expand_prompt_to_screenplay(
    prompt: &str,
    genre: DetectedGenre,
    custom_symbols: &[VectorSymbol],
) -> Screenplay {
    let lead_custom = custom_symbols.first().map(|s| s.id.clone());

    match genre {
        DetectedGenre::Cyberpunk => {
            let mut custom_sets = HashMap::new();
            custom_sets.insert("cyber_rooftop".to_string(), build_cyber_rooftop_set());
            let hero_id = lead_custom.unwrap_or_else(|| "cyber_samurai".to_string());
            let mut syms = vec![build_cyber_samurai_symbol(), build_shadow_ronin_symbol()];
            syms.extend(custom_symbols.iter().cloned());

            Screenplay {
                title: format!("霓虹雨夜：{}", truncate_title(prompt)),
                logline: prompt.to_string(),
                custom_symbols: syms,
                custom_sets,
                shots: vec![
                    StoryboardShot {
                        id: "act1_rooftop_intro".to_string(),
                        act: 1,
                        title: "雨夜霓虹天台远景".to_string(),
                        location: LocationKind::DarkForest,
                        custom_location: Some("cyber_rooftop".to_string()),
                        mood: Mood::RoyalTwilight,
                        shot_type: ShotType::WideEstablishing,
                        duration: 4.5,
                        actors: vec![ActorBeat {
                            id: "hero_intro".to_string(),
                            role: hero_id.clone(),
                            start_pos: [280.0, 560.0],
                            end_pos: [430.0, 560.0],
                            z: 20.0,
                            scale: 1.05,
                            acting: Some(ActingPreset::StandRegal),
                            color_overrides: HashMap::new(),
                            time_offset: 0.0,
                        }],
                        dialogue: vec![DialogueCue {
                            speaker: "narrator".to_string(),
                            text: format!("霓虹雨夜之下，{}", truncate_title(prompt)),
                            from: 0.4,
                            to: 4.0,
                        }],
                    },
                    StoryboardShot {
                        id: "act2_confrontation".to_string(),
                        act: 2,
                        title: "双雄对峙拔剑".to_string(),
                        location: LocationKind::DarkForest,
                        custom_location: Some("cyber_rooftop".to_string()),
                        mood: Mood::JealousCrimson,
                        shot_type: ShotType::MediumTwoShot,
                        duration: 4.5,
                        actors: vec![
                            ActorBeat {
                                id: "hero_standoff".to_string(),
                                role: hero_id.clone(),
                                start_pos: [350.0, 565.0],
                                end_pos: [440.0, 565.0],
                                z: 30.0,
                                scale: 1.1,
                                acting: Some(ActingPreset::StandRegal),
                                color_overrides: HashMap::new(),
                                time_offset: 0.0,
                            },
                            ActorBeat {
                                id: "rival_standoff".to_string(),
                                role: "shadow_ronin".to_string(),
                                start_pos: [960.0, 565.0],
                                end_pos: [850.0, 565.0],
                                z: 25.0,
                                scale: 1.1,
                                acting: Some(ActingPreset::StandRegal),
                                color_overrides: HashMap::new(),
                                time_offset: 0.2,
                            },
                        ],
                        dialogue: vec![DialogueCue {
                            speaker: "samurai".to_string(),
                            text: "「今夜的雨，就由这把等离子光刃来斩断！」".to_string(),
                            from: 0.5,
                            to: 4.0,
                        }],
                    },
                    StoryboardShot {
                        id: "act2_climax_duel".to_string(),
                        act: 2,
                        title: "雷鸣电光挥剑决斗".to_string(),
                        location: LocationKind::DarkForest,
                        custom_location: Some("cyber_rooftop".to_string()),
                        mood: Mood::StormPanic,
                        shot_type: ShotType::DollyThrough25D,
                        duration: 4.5,
                        actors: vec![
                            ActorBeat {
                                id: "hero_slash".to_string(),
                                role: hero_id.clone(),
                                start_pos: [300.0, 555.0],
                                end_pos: [760.0, 545.0],
                                z: 50.0,
                                scale: 1.15,
                                acting: Some(ActingPreset::FleeRight),
                                color_overrides: HashMap::new(),
                                time_offset: 0.0,
                            },
                            ActorBeat {
                                id: "rival_recoil".to_string(),
                                role: "shadow_ronin".to_string(),
                                start_pos: [820.0, 555.0],
                                end_pos: [990.0, 565.0],
                                z: 10.0,
                                scale: 1.05,
                                acting: Some(ActingPreset::StandRegal),
                                color_overrides: HashMap::new(),
                                time_offset: 0.1,
                            },
                        ],
                        dialogue: vec![DialogueCue {
                            speaker: "villain".to_string(),
                            text: "「好快的斩击……霓虹城的传说名不虚传！」".to_string(),
                            from: 0.6,
                            to: 4.1,
                        }],
                    },
                    StoryboardShot {
                        id: "act3_dawn_victory".to_string(),
                        act: 3,
                        title: "破晓圣光收刀远眺".to_string(),
                        location: LocationKind::DawnGlade,
                        custom_location: Some("cyber_rooftop".to_string()),
                        mood: Mood::DawnAwakening,
                        shot_type: ShotType::PullBackFinale,
                        duration: 4.5,
                        actors: vec![ActorBeat {
                            id: "hero_finale".to_string(),
                            role: hero_id,
                            start_pos: [620.0, 560.0],
                            end_pos: [640.0, 555.0],
                            z: 35.0,
                            scale: 1.12,
                            acting: Some(ActingPreset::AwakenSmile),
                            color_overrides: HashMap::new(),
                            time_offset: 0.0,
                        }],
                        dialogue: vec![DialogueCue {
                            speaker: "narrator".to_string(),
                            text: "暴雨初歇，破晓的第一缕微光映照在城市之巅。".to_string(),
                            from: 0.5,
                            to: 4.1,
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
    vec![
        grad_layer(
            "cyber_sky",
            "M 0 0 L 1280 0 L 1280 720 L 0 720 Z",
            -380.0,
            vec![
                (0.0, [8, 10, 28, 255]),
                (0.55, [34, 16, 72, 255]),
                (1.0, [14, 24, 52, 255]),
            ],
            [0.0, 0.0],
            [0.0, 720.0],
        ),
        CustomSetLayer {
            id: "cyber_moon".to_string(),
            d: "M 920 140 A 78 78 0 1 0 920 141 Z".to_string(),
            fill: Some(VectorFill::Solid {
                color: Animated::Static([244, 114, 182, 225]),
            }),
            stroke: None,
            z: -320.0,
            filters: vec![LayerFilter::Glow {
                color: Animated::Static([236, 72, 153, 200]),
                blur: 28.0,
                strength: 1.0,
            }],
        },
        grad_layer(
            "cyber_skyline_far",
            "M 0 720 L 0 360 L 110 360 L 110 240 L 220 240 L 220 410 L 340 410 L 340 190 L 470 190 L 470 350 L 610 350 L 610 230 L 760 230 L 760 390 L 920 390 L 920 210 L 1060 210 L 1060 330 L 1280 330 L 1280 720 Z",
            -220.0,
            vec![(0.0, [24, 22, 58, 255]), (1.0, [10, 14, 34, 255])],
            [0.0, 190.0],
            [0.0, 720.0],
        ),
        CustomSetLayer {
            id: "cyber_neon_signs".to_string(),
            d: "M 365 245 L 445 245 L 445 268 L 365 268 Z M 635 280 L 735 280 L 735 304 L 635 304 Z M 945 255 L 1030 255 L 1030 278 L 945 278 Z".to_string(),
            fill: Some(VectorFill::Solid {
                color: Animated::Static([56, 189, 248, 235]),
            }),
            stroke: None,
            z: -190.0,
            filters: vec![LayerFilter::Glow {
                color: Animated::Static([56, 189, 248, 220]),
                blur: 18.0,
                strength: 1.0,
            }],
        },
        grad_layer(
            "cyber_rooftop_floor",
            "M -100 570 L 1380 570 L 1380 760 L -100 760 Z",
            -10.0,
            vec![(0.0, [30, 41, 69, 255]), (1.0, [9, 13, 26, 255])],
            [0.0, 570.0],
            [0.0, 760.0],
        ),
    ]
}

fn build_cyber_samurai_symbol() -> VectorSymbol {
    VectorSymbol {
        id: "cyber_samurai".to_string(),
        duration: 0.0,
        parts: vec![
            solid_part("cloak", "M -48 -145 L 44 -145 L 72 0 L -64 0 Z", [30, 27, 75, 255]),
            solid_part("armor", "M -34 -138 L 34 -138 L 28 -55 L -28 -55 Z", [51, 65, 85, 255]),
            solid_part("head", "M -28 -198 Q 0 -224 28 -198 L 32 -152 Q 0 -138 -32 -152 Z", [226, 232, 240, 255]),
            solid_part("cat_ears", "M -26 -196 L -38 -232 L -8 -206 Z M 26 -196 L 38 -232 L 8 -206 Z", [99, 102, 241, 255]),
            solid_part("visor", "M -24 -180 L 24 -180 L 20 -168 L -20 -168 Z", [56, 189, 248, 255]),
            solid_part("katana", "M 22 -110 L 138 -178 L 144 -168 L 28 -98 Z", [244, 114, 182, 255]),
        ],
        layers: Vec::new(),
    }
}

fn build_shadow_ronin_symbol() -> VectorSymbol {
    VectorSymbol {
        id: "shadow_ronin".to_string(),
        duration: 0.0,
        parts: vec![
            solid_part("cloak", "M -52 -145 L 48 -145 L 68 0 L -66 0 Z", [24, 24, 38, 255]),
            solid_part("hat", "M -68 -182 Q 0 -238 68 -182 Q 0 -168 -68 -182 Z", [68, 24, 52, 255]),
            solid_part("visor", "M -20 -174 L 20 -174 L 16 -164 L -16 -164 Z", [244, 63, 94, 255]),
            solid_part("blade", "M -24 -110 L -140 -168 L -134 -178 L -18 -98 Z", [251, 146, 60, 255]),
        ],
        layers: Vec::new(),
    }
}

fn build_ink_mountains_set() -> Vec<CustomSetLayer> {
    vec![
        grad_layer(
            "ink_paper_sky",
            "M 0 0 L 1280 0 L 1280 720 L 0 720 Z",
            -380.0,
            vec![
                (0.0, [22, 30, 48, 255]),
                (0.55, [62, 74, 96, 255]),
                (1.0, [218, 224, 232, 255]),
            ],
            [0.0, 0.0],
            [0.0, 720.0],
        ),
        CustomSetLayer {
            id: "ink_full_moon".to_string(),
            d: "M 640 165 A 96 96 0 1 0 640 166 Z".to_string(),
            fill: Some(VectorFill::Solid {
                color: Animated::Static([255, 250, 230, 245]),
            }),
            stroke: None,
            z: -310.0,
            filters: vec![LayerFilter::Glow {
                color: Animated::Static([254, 240, 138, 200]),
                blur: 32.0,
                strength: 1.0,
            }],
        },
        grad_layer(
            "ink_peak_far",
            "M 0 720 L 0 430 Q 220 260 440 410 Q 680 210 920 390 Q 1120 270 1280 400 L 1280 720 Z",
            -210.0,
            vec![(0.0, [48, 60, 78, 235]), (1.0, [148, 163, 184, 180])],
            [0.0, 210.0],
            [0.0, 720.0],
        ),
        grad_layer(
            "ink_cliff_near",
            "M -60 720 L -60 560 Q 320 510 640 570 Q 980 520 1340 575 L 1340 720 Z",
            -15.0,
            vec![(0.0, [24, 32, 44, 255]), (1.0, [12, 16, 24, 255])],
            [0.0, 510.0],
            [0.0, 720.0],
        ),
    ]
}

fn build_celestial_sage_symbol() -> VectorSymbol {
    VectorSymbol {
        id: "celestial_sage".to_string(),
        duration: 0.0,
        parts: vec![
            solid_part("ribbon", "M -78 -165 Q 0 -220 78 -155 Q 110 -80 55 -30 Q 10 -65 -55 -25 Q -105 -85 -78 -165 Z", [254, 215, 170, 200]),
            solid_part("robe", "M -36 -140 L 36 -140 L 56 0 L -56 0 Z", [241, 245, 249, 255]),
            solid_part("sash", "M -28 -108 L 28 -108 L 34 -88 L -34 -88 Z", [56, 189, 248, 255]),
            solid_part("head", "M -22 -186 A 22 22 0 1 0 22 -186 A 22 22 0 1 0 -22 -186 Z", [255, 237, 213, 255]),
            solid_part("hair_bun", "M -26 -196 Q 0 -232 26 -196 Q 18 -182 -18 -182 Z", [15, 23, 42, 255]),
        ],
        layers: Vec::new(),
    }
}

fn build_space_ridge_set() -> Vec<CustomSetLayer> {
    vec![
        grad_layer(
            "space_nebula",
            "M 0 0 L 1280 0 L 1280 720 L 0 720 Z",
            -380.0,
            vec![
                (0.0, [6, 8, 22, 255]),
                (0.5, [28, 20, 68, 255]),
                (1.0, [14, 32, 62, 255]),
            ],
            [0.0, 0.0],
            [1280.0, 720.0],
        ),
        CustomSetLayer {
            id: "space_planet".to_string(),
            d: "M 940 180 A 110 110 0 1 0 940 181 Z".to_string(),
            fill: Some(VectorFill::Solid {
                color: Animated::Static([234, 88, 12, 235]),
            }),
            stroke: None,
            z: -300.0,
            filters: vec![LayerFilter::Glow {
                color: Animated::Static([251, 146, 60, 190]),
                blur: 30.0,
                strength: 1.0,
            }],
        },
        grad_layer(
            "mars_ground",
            "M -80 560 Q 420 510 860 555 Q 1120 535 1360 565 L 1360 760 L -80 760 Z",
            -10.0,
            vec![(0.0, [154, 52, 18, 255]), (1.0, [67, 20, 7, 255])],
            [0.0, 510.0],
            [0.0, 760.0],
        ),
    ]
}

fn build_astro_explorer_symbol() -> VectorSymbol {
    VectorSymbol {
        id: "astro_explorer".to_string(),
        duration: 0.0,
        parts: vec![
            solid_part("backpack", "M -44 -148 L 44 -148 L 44 -68 L -44 -68 Z", [148, 163, 184, 255]),
            solid_part("suit", "M -34 -142 L 34 -142 L 42 0 L -42 0 Z", [248, 250, 252, 255]),
            solid_part("helmet", "M -30 -184 A 30 30 0 1 0 30 -184 A 30 30 0 1 0 -30 -184 Z", [241, 245, 249, 255]),
            solid_part("visor", "M -20 -192 Q 0 -204 20 -192 Q 22 -172 0 -168 Q -22 -172 -20 -192 Z", [56, 189, 248, 255]),
        ],
        layers: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_complete_cyberpunk_film_from_one_sentence() {
        let opts = CreateFilmOptions::new("做一个赛博朋克猫武士在雨夜屋顶挥剑决斗的动画");
        let res = create_film_from_prompt(&opts).expect("create film");
        assert_eq!(res.genre, DetectedGenre::Cyberpunk);
        assert!(res.project.shots.len() >= 3);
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
