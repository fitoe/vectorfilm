use crate::audio_gen::{
    attach_story_audio, mix_master_audio_wav, synthesize_adaptive_bgm_wav, MusicMood,
};
use crate::create_pipeline::{create_film_from_prompt, CreateFilmOptions, DetectedGenre};
use crate::qa_loop::{run_visual_qa_and_repair, VisualQaReport};
use crate::AiError;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use vectorfilm_core::vector::{SymbolInstance, SymbolPlayMode};
use vectorfilm_core::vfpack::build_builtin_vfx_pack;
use vectorfilm_core::{
    Anchor, Animated, AudioTrack, BlendMode, Camera, Easing, Keyframe, Keyframes, Layer, Project,
    Shot, TextAlign, TextStyle, Transform, Transition, TransitionKind, Visibility,
};

/// Persistent character appearance & voice entry in a `StoryBible` for cross-chapter continuity.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterEntry {
    pub id: String,
    pub display_name: String,
    pub symbol_id: String,
    pub voice_role: String,
    #[serde(default)]
    pub color_overrides: HashMap<String, [u8; 4]>,
}

/// One narrative chapter/scene extracted from a multi-paragraph written story.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChapterSpec {
    pub index: usize,
    pub title: String,
    pub summary: String,
    pub music_mood: String,
}

/// Persistent continuity bible extracted from a written story text.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoryBible {
    pub title: String,
    pub logline: String,
    pub genre: DetectedGenre,
    pub characters: Vec<CharacterEntry>,
    pub chapters: Vec<ChapterSpec>,
}

/// Output from full long-form story adaptation (`Story -> Bible -> Compiled 2.5D Film -> Audio Master -> Visual QA`).
#[derive(Debug, Clone)]
pub struct AdaptedStoryResult {
    pub bible: StoryBible,
    pub project: Project,
    pub qa_report: VisualQaReport,
    pub master_audio_path: Option<String>,
}

/// Parses a multi-paragraph written story into a persistent `StoryBible` with consistent
/// character identities, genre detection, and chapter-level emotional curve.
pub fn extract_story_bible(story_text: &str, explicit_title: Option<&str>) -> StoryBible {
    let paragraphs: Vec<String> = story_text
        .split('\n')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    let title = explicit_title
        .map(|s| s.to_string())
        .or_else(|| {
            paragraphs
                .first()
                .map(|p| p.chars().take(20).collect::<String>())
        })
        .unwrap_or_else(|| "无题纯矢量故事".to_string());

    let full = paragraphs.join(" ");
    let genre = DetectedGenre::detect(&full);
    let logline = paragraphs
        .first()
        .cloned()
        .unwrap_or_else(|| "一段由 VectorFilm 引擎编排的纯矢量动画故事。".to_string());

    let (lead_sym, rival_sym, lead_name, rival_name) = match genre {
        DetectedGenre::Cyberpunk => ("hero_stand", "rival_walk", "猫武士", "暗影浪人"),
        DetectedGenre::InkWashMyth => ("celestial_sage", "celestial_sage", "仙旅者", "云影客"),
        DetectedGenre::SciFiSpace => ("astro_explorer", "astro_explorer", "星际探险员", "深空守卫"),
        DetectedGenre::FairyTale => ("snow_white", "queen", "主角", "对手"),
    };

    let characters = vec![
        CharacterEntry {
            id: "lead".to_string(),
            display_name: lead_name.to_string(),
            symbol_id: lead_sym.to_string(),
            voice_role: "hero".to_string(),
            color_overrides: HashMap::new(),
        },
        CharacterEntry {
            id: "rival".to_string(),
            display_name: rival_name.to_string(),
            symbol_id: rival_sym.to_string(),
            voice_role: "villain".to_string(),
            color_overrides: HashMap::new(),
        },
    ];

    let total_p = paragraphs.len().max(1);
    let mut chapters = Vec::new();
    for (idx, para) in paragraphs.iter().enumerate() {
        let ratio = idx as f32 / total_p as f32;
        let mood = if idx == 0 {
            "calm"
        } else if idx + 1 == total_p {
            "triumph"
        } else if ratio >= 0.55 {
            "battle"
        } else {
            "suspense"
        };
        chapters.push(ChapterSpec {
            index: idx + 1,
            title: format!("第 {} 章 · {}", idx + 1, para.chars().take(12).collect::<String>()),
            summary: para.clone(),
            music_mood: mood.to_string(),
        });
    }
    if chapters.is_empty() {
        chapters.push(ChapterSpec {
            index: 1,
            title: "第一章 · 启程".to_string(),
            summary: title.clone(),
            music_mood: "calm".to_string(),
        });
    }

    StoryBible {
        title,
        logline,
        genre,
        characters,
        chapters,
    }
}

/// Adapts a full multi-paragraph written story into a complete commercial-structured 2.5D pure-vector `Project`:
/// - Extracts persistent `StoryBible`
/// - Mounts built-in `.vfpack` VFX & Title Card library
/// - Prepends stylized Opening Title Card (`IrisCircle`) + per-chapter scenes (`WipeLeft`/`FlashCut`) + Closing Credits (`Fade`)
/// - Optionally synthesizes adaptive multi-mood BGM + voice + SFX + Auto-Ducking `master_mix.wav`
/// - Runs automated shot-by-shot Visual QA & Auto-Repair loop!
pub fn adapt_written_story(
    story_text: &str,
    explicit_title: Option<&str>,
    with_audio: bool,
    audio_dir: Option<&Path>,
    audio_prefix: &str,
) -> Result<AdaptedStoryResult, AiError> {
    let bible = extract_story_bible(story_text, explicit_title);

    let is_full_snow_white = story_text.contains("白雪公主")
        && (story_text.contains("三滴血")
            || story_text.contains("玻璃棺")
            || story_text.contains("铁舞鞋"));

    let (screenplay, mut project) = if is_full_snow_white {
        let sp = crate::snow_white_story::build_snow_white_complete_screenplay();
        let proj = crate::screenplay::compile_screenplay_to_project(&sp);
        (sp, proj)
    } else {
        let mut opts = CreateFilmOptions::new(story_text);
        opts.with_audio = false;
        let base = create_film_from_prompt(&opts)?;
        (base.screenplay, base.project)
    };
    project.project = format!("story-{}", bible.title.chars().take(16).collect::<String>());

    // Mount built-in reusable `.vfpack` VFX & Title Card symbols!
    let vfx_pack = build_builtin_vfx_pack();
    vfx_pack.mount_into(&mut project);

    // Bind `.vfpack` pure-vector VFX overlays to dramatic beats
    for shot in &mut project.shots {
        let vfx_id = if shot.id.contains("mirror") {
            Some(("vfx_magic_circle", [460.0, 445.0], 0.78, 6.0))
        } else if shot.id.contains("iron_shoes") {
            Some(("vfx_fire_flame", [662.0, 560.0], 0.52, 14.0))
        } else if shot.id.contains("escape") {
            Some(("vfx_speed_lines", [640.0, 360.0], 1.0, 30.0))
        } else if shot.id.contains("happily_ever_after") {
            Some(("vfx_lens_flare", [640.0, 185.0], 1.05, 28.0))
        } else {
            None
        };
        if let Some((sym_id, pos, scale, z)) = vfx_id {
            shot.layers.push(Layer {
                id: format!("{}_{}", shot.id, sym_id),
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
                symbol_instance: Some(SymbolInstance {
                    symbol: sym_id.to_string(),
                    play_mode: SymbolPlayMode::Loop,
                    time_offset: 0.0,
                    speed: 1.0,
                    frame_time: None,
                    slots: std::collections::HashMap::new(),
                    color_overrides: HashMap::new(),
                }),
                follow_path: None,
                clip_mask_d: None,
                is_mask: false,
                masked_by: None,
                filters: Vec::new(),
                screen_space: false,
                asset: String::new(),
                transform: Transform {
                    position: Animated::Static(pos),
                    scale: Animated::Static([scale, scale]),
                    z: Animated::Static(z),
                    ..Transform::default()
                },
                visibility: Visibility { from: 0.0, to: shot.duration },
                text: None,
                particles: None,
                clip_rect: None,
                anchor: Anchor::Center,
                behaviors: Vec::new(),
                blend_mode: BlendMode::Add,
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

    // Shift existing story shots forward to insert a 2.6s Cinema Opening Title Card (IrisCircle!)
    let intro_dur = 2.6_f32;
    let outro_dur = 2.4_f32;
    for shot in &mut project.shots {
        shot.start += intro_dur;
    }
    for tr in &mut project.audio {
        if tr.kind != "bgm" {
            tr.start += intro_dur;
        }
    }

    let opening_subtitle = if is_full_snow_white {
        "雪地三滴血的许愿 · 七个小矮人的守护 · 纯矢量 2.5D 童话长片".to_string()
    } else {
        clean_title_subtitle(&bible.logline, 34)
    };
    let opening_shot = build_title_card_shot(
        "opening_title_card",
        0.0,
        intro_dur,
        &bible.title,
        &opening_subtitle,
        TransitionKind::IrisCircle,
        TransitionKind::Fade,
    );
    project.shots.insert(0, opening_shot);

    let story_end = project
        .shots
        .last()
        .map(|s| s.start + s.duration)
        .unwrap_or(intro_dur);
    let closing_shot = build_title_card_shot(
        "closing_credits_card",
        story_end,
        outro_dur,
        "全剧终 · THE END",
        "Produced by VectorFilm Pure-Vector 2.5D Engine",
        TransitionKind::Fade,
        TransitionKind::Fade,
    );
    project.shots.push(closing_shot);
    project.duration = story_end + outro_dur;

    // Optional studio audio pipeline: adaptive multi-mood BGM + multi-voice TTS + Auto-Ducking Master Mix!
    let mut master_audio_path = None;
    if with_audio {
        if let Some(adir) = audio_dir {
            std::fs::create_dir_all(adir)?;
            let _ = attach_story_audio(&screenplay, &mut project, adir, audio_prefix)?;
            // Replace flat BGM with emotion-adaptive chapter-synced BGM
            let seg_dur = project.duration / bible.chapters.len().max(1) as f32;
            let segments: Vec<(f32, f32, MusicMood)> = bible
                .chapters
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    let m = match c.music_mood.as_str() {
                        "battle" => MusicMood::Battle,
                        "suspense" => MusicMood::Suspense,
                        "triumph" => MusicMood::Triumph,
                        _ => MusicMood::Calm,
                    };
                    (i as f32 * seg_dur, (i + 1) as f32 * seg_dur, m)
                })
                .collect();
            let adaptive_bgm = adir.join("story_bgm.wav");
            let _ = synthesize_adaptive_bgm_wav(project.duration, &segments, &adaptive_bgm);

            // Auto-Ducking Broadcast Master Mix
            let master_name = "master_mix.wav";
            let master_full = adir.join(master_name);
            let base_dir = adir.parent().and_then(|p| p.parent()).unwrap_or(adir);
            if mix_master_audio_wav(&project.audio, base_dir, project.duration, &master_full).is_ok() {
                master_audio_path = Some(format!("{audio_prefix}/{master_name}"));
                project.audio.push(AudioTrack {
                    id: "master_ducked".to_string(),
                    source: format!("{audio_prefix}/{master_name}"),
                    start: 0.0,
                    volume: 1.0,
                    kind: "master".to_string(),
                    loop_count: None,
                    stop_at: None,
                });
            }
        }
    }

    // Cinema Look-Dev Pass: contact shadows, volumetric god rays, foreground bokeh & ambient particles!
    let _ = crate::cinema_polish::apply_cinema_lookdev(&mut project);

    // Automated Shot-by-Shot Visual QA & Auto-Repair Loop
    let qa_report = run_visual_qa_and_repair(&mut project, 2);

    Ok(AdaptedStoryResult {
        bible,
        project,
        qa_report,
        master_audio_path,
    })
}

fn build_title_card_shot(
    id: &str,
    start: f32,
    duration: f32,
    heading: &str,
    subtitle: &str,
    t_in: TransitionKind,
    t_out: TransitionKind,
) -> Shot {
    let plate_layer = Layer {
        id: format!("{id}_plate"),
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
        symbol_instance: Some(SymbolInstance {
            symbol: "card_title_plate".to_string(),
            color_overrides: HashMap::new(),
            time_offset: 0.0,
            speed: 1.0,
            play_mode: SymbolPlayMode::PlayOnce,
            frame_time: None,
            slots: std::collections::HashMap::new(),
        }),
        follow_path: None,
        clip_mask_d: None,
        is_mask: false,
        masked_by: None,
        filters: Vec::new(),
        screen_space: true,
        asset: String::new(),
        transform: Transform {
            position: Animated::Static([640.0, 316.0]),
            ..Default::default()
        },
        visibility: Visibility { from: 0.0, to: duration },
        text: None,
        particles: None,
        clip_rect: None,
        anchor: Anchor::Center,
        behaviors: Vec::new(),
        blend_mode: BlendMode::Add,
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

    let title_layer = Layer {
        id: format!("{id}_heading"),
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
        screen_space: true,
        asset: String::new(),
        transform: Transform {
            position: Animated::Static([640.0, 290.0]),
            opacity: Animated::Keyframes(Keyframes {
                keyframes: vec![
                    Keyframe { time: 0.0, value: 0.0, easing: Easing::EaseOut },
                    Keyframe { time: 0.45, value: 1.0, easing: Easing::Linear },
                    Keyframe { time: (duration - 0.4).max(0.5), value: 1.0, easing: Easing::EaseIn },
                    Keyframe { time: duration, value: 0.0, easing: Easing::Linear },
                ],
            }),
            ..Default::default()
        },
        visibility: Visibility { from: 0.0, to: duration },
        text: Some(TextStyle {
            content: heading.to_string(),
            font_size: 48.0,
            color: [248, 250, 252, 255],
            font_family: None,
            align: TextAlign::Center,
            max_width: Some(1040.0),
            stroke_color: Some([15, 23, 42, 220]),
            stroke_width: 3.0,
            line_height: 1.3,
            ..Default::default()
        }),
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
    };

    let sub_layer = Layer {
        id: format!("{id}_sub"),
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
        screen_space: true,
        asset: String::new(),
        transform: Transform {
            position: Animated::Static([640.0, 422.0]),
            ..Default::default()
        },
        visibility: Visibility { from: 0.25, to: duration },
        text: Some(TextStyle {
            content: subtitle.chars().take(46).collect(),
            font_size: 22.0,
            color: [148, 163, 184, 240],
            font_family: None,
            align: TextAlign::Center,
            max_width: Some(980.0),
            stroke_color: None,
            stroke_width: 0.0,
            line_height: 1.35,
            ..Default::default()
        }),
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
    };

    Shot {
        id: id.to_string(),
        start,
        duration,
        background: Some([7, 10, 20, 255]),
        ground_y: None,
        transition_in: Some(Transition { kind: t_in, duration: 0.55 }),
        transition_out: Some(Transition { kind: t_out, duration: 0.45 }),
        camera: Camera::default(),
        skeletons: Vec::new(),
        physics_world: None,
        post_process: None,
        camera_shake: None,
        on_enter: Vec::new(),
        on_exit: Vec::new(),
            on_key: Vec::new(),
            on_event: Vec::new(),
            on_tick: Vec::new(),
        layers: vec![plate_layer, title_layer, sub_layer],
    }
}

fn clean_title_subtitle(raw: &str, max_chars: usize) -> String {
    let trimmed = raw.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    // Prefer stopping at a clean punctuation boundary if present within range
    let chars: Vec<char> = trimmed.chars().collect();
    for i in (10..max_chars.min(chars.len())).rev() {
        if matches!(chars[i], '。' | '！' | '？' | '.' | '!' | '?' | '，' | ',') {
            return chars[..=i].iter().collect();
        }
    }
    let mut s: String = chars[..max_chars.saturating_sub(1)].iter().collect();
    s.push('…');
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adapts_multi_paragraph_story_with_bible_title_cards_and_qa() {
        let story = "雨夜霓虹天台，猫武士守护妹妹留下的微光灯笼。\n暗影浪人从霓虹迷雾中现身，企图夺走灯笼。\n经历受挫与低谷，猫武士在暴雨中绝境逆转，迎来破晓。";
        let res = adapt_written_story(story, Some("雨夜守灯人"), false, None, "assets/audio")
            .expect("adapt story");
        assert_eq!(res.bible.chapters.len(), 3);
        assert_eq!(res.bible.title, "雨夜守灯人");
        assert_eq!(res.project.shots.first().unwrap().id, "opening_title_card");
        assert_eq!(res.project.shots.last().unwrap().id, "closing_credits_card");
        assert!(res.project.symbols.iter().any(|s| s.id == "vfx_magic_circle"));
        assert!(res.project.validate().is_ok());
        assert!(res.qa_report.final_score >= 90);
    }
}
