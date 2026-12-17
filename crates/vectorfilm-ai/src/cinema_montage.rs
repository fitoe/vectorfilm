use crate::puppet_rig::{
    build_articulated_samurai_clip, build_macro_blade_clash_clip, build_macro_boot_splash_clip,
    build_macro_eyes_visor_clip, build_macro_lantern_clip, PuppetAction,
};
use crate::screenplay::{
    ActingPreset, ActorBeat, CustomSetLayer, DialogueCue, LocationKind, Mood, Screenplay, ShotType,
    StoryboardShot,
};
use std::collections::HashMap;
use vectorfilm_core::vector::VectorSymbol;

/// Narrative complexity & pacing profile automatically inferred from the user's prompt.
#[derive(Debug, Clone)]
pub struct DynamicPlanProfile {
    pub has_keepsake: bool,
    pub has_conflict: bool,
    pub has_setback: bool,
    pub has_chase: bool,
    pub target_duration: f32,
}

impl DynamicPlanProfile {
    pub fn analyze(prompt: &str, duration_hint: Option<f32>) -> Self {
        let p = prompt.to_lowercase();
        let has_keepsake = contains_any(&p, &["灯", "芯片", "记忆", "信物", "怀表", "玉", "守护", "lantern", "chip", "protect"]);
        let has_setback = contains_any(&p, &["受挫", "逆转", "绝境", "倒下", "伤", "低谷", "setback", "comeback", "turnaround"]);
        let has_conflict = has_setback
            || contains_any(&p, &["决斗", "战", "剑", "斩", "敌", "浪人", "突袭", "夺", "duel", "fight", "battle", "sword"]);
        let has_chase = contains_any(&p, &["追", "冲", "逃", "雨", "风暴", "chase", "dash", "run", "rain"]);

        // Count natural clause breaks (commas / Chinese punctuation) to estimate story richness
        let clauses = prompt
            .split(|c| matches!(c, '，' | '。' | '、' | '！' | ',' | '.' | ';' | '；'))
            .filter(|s| !s.trim().is_empty())
            .count()
            .max(1);

        let inferred_dur = match (has_conflict, has_setback, clauses) {
            (true, true, _) => 18.0,
            (true, false, c) if c >= 2 => 13.5,
            (true, false, _) => 11.0,
            (false, _, c) if c >= 3 => 12.0,
            (false, _, 2) => 9.0,
            _ => 7.0,
        };
        let target_duration = duration_hint
            .filter(|d| d.is_finite() && *d >= 4.0)
            .unwrap_or(inferred_dur)
            .clamp(4.0, 60.0);

        Self {
            has_keepsake,
            has_conflict,
            has_setback,
            has_chase,
            target_duration,
        }
    }
}

fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|n| haystack.contains(n))
}

/// Dynamically plans the exact number of storyboard shots (typically 4 to 16+ cuts — never hardcoded!)
/// based on the prompt's narrative beats, emotional turns, and target duration.
pub fn plan_dynamic_cinema_screenplay(
    prompt: &str,
    duration_hint: Option<f32>,
    rooftop_set: Vec<CustomSetLayer>,
    keepsake_sym: VectorSymbol,
) -> Screenplay {
    let profile = DynamicPlanProfile::analyze(prompt, duration_hint);
    let mut custom_sets = HashMap::new();
    custom_sets.insert("cyber_rooftop".to_string(), rooftop_set);

    let syms = vec![
        build_articulated_samurai_clip("hero_stand", PuppetAction::StandBreathe, false, true),
        build_articulated_samurai_clip("hero_run", PuppetAction::RunDash, false, false),
        build_articulated_samurai_clip("hero_kneel", PuppetAction::KneelSetback, false, true),
        build_articulated_samurai_clip("hero_slash", PuppetAction::SlashStrike, false, true),
        build_articulated_samurai_clip("hero_victory", PuppetAction::VictoryRaise, false, true),
        build_articulated_samurai_clip("rival_walk", PuppetAction::WalkStride, true, true),
        build_articulated_samurai_clip("rival_run", PuppetAction::RunDash, true, false),
        build_articulated_samurai_clip("rival_slash", PuppetAction::SlashStrike, true, false),
        build_articulated_samurai_clip("rival_kneel", PuppetAction::KneelSetback, true, false),
        keepsake_sym,
        build_macro_lantern_clip(),
        build_macro_boot_splash_clip(),
        build_macro_eyes_visor_clip(),
        build_macro_blade_clash_clip(),
    ];

    let actor = |id: &str, role: &str, s: [f32; 2], e: [f32; 2], z: f32, sc: f32| ActorBeat {
        id: id.to_string(),
        role: role.to_string(),
        start_pos: s,
        end_pos: e,
        z,
        scale: sc,
        acting: Some(ActingPreset::StandRegal),
        color_overrides: HashMap::new(),
        time_offset: 0.0,
    };

    let mut shots: Vec<StoryboardShot> = Vec::new();
    let mut add_cut = |id: &str,
                       act: u8,
                       title: &str,
                       mood: Mood,
                       shot_type: ShotType,
                       duration: f32,
                       actors: Vec<ActorBeat>,
                       dialogue: Vec<DialogueCue>| {
        shots.push(StoryboardShot {
            id: id.to_string(),
            act,
            title: title.to_string(),
            location: LocationKind::DarkForest,
            custom_location: Some("cyber_rooftop".to_string()),
            mood,
            shot_type,
            duration,
            actors,
            dialogue,
        });
    };

    // -------------------------------------------------------------------------
    // ACT 1: Establishing & Optional Keepsake Hook
    // -------------------------------------------------------------------------
    let mut act1_actors = vec![actor("c1_hero", "hero_stand", [380.0, 576.0], [415.0, 576.0], 20.0, 1.0)];
    if profile.has_keepsake {
        act1_actors.push(actor("c1_lantern", "memory_lantern", [495.0, 468.0], [520.0, 462.0], 30.0, 0.85));
    }
    add_cut(
        "cut_wide_open",
        1,
        "雨夜孤影",
        Mood::RoyalTwilight,
        ShotType::WideEstablishing,
        1.8,
        act1_actors,
        vec![],
    );

    if profile.has_keepsake {
        add_cut(
            "cut_macro_lantern",
            1,
            "微光信物特写",
            Mood::RoyalTwilight,
            ShotType::MediumTwoShot,
            1.4,
            vec![actor("c2_macro", "macro_lantern", [640.0, 390.0], [640.0, 380.0], 60.0, 1.05)],
            vec![DialogueCue {
                speaker: "samurai".to_string(),
                text: "「只要这盏微光还亮着……」".to_string(),
                from: 0.15,
                to: 1.3,
            }],
        );
    }

    // -------------------------------------------------------------------------
    // ACT 2: Conflict Escalation (only inserted when prompt has conflict/threat!)
    // -------------------------------------------------------------------------
    if profile.has_conflict {
        if profile.has_chase && profile.target_duration >= 10.0 {
            add_cut(
                "cut_boot_splash",
                1,
                "踏水骤响",
                Mood::JealousCrimson,
                ShotType::MediumTwoShot,
                0.9,
                vec![actor("c3_boot", "macro_boot_splash", [640.0, 450.0], [640.0, 450.0], 50.0, 1.0)],
                vec![],
            );
        }

        add_cut(
            "cut_rival_enter",
            1,
            "暗影逼近",
            Mood::JealousCrimson,
            ShotType::MediumTwoShot,
            1.7,
            vec![
                actor("c4_hero", "hero_stand", [360.0, 576.0], [380.0, 576.0], 20.0, 1.0),
                actor("c4_rival", "rival_walk", [1040.0, 576.0], [840.0, 576.0], 28.0, 1.08),
            ],
            vec![DialogueCue {
                speaker: "villain".to_string(),
                text: if profile.has_keepsake {
                    "「交出那盏旧时代的灯。」".to_string()
                } else {
                    "「今晚，这里只能留下一个人。」".to_string()
                },
                from: 0.2,
                to: 1.55,
            }],
        );

        if profile.target_duration >= 9.0 {
            add_cut(
                "cut_eyes_react",
                2,
                "寒光凝眸",
                Mood::StormPanic,
                ShotType::MediumTwoShot,
                0.9,
                vec![actor("c5_eyes", "macro_eyes_visor", [640.0, 360.0], [640.0, 360.0], 65.0, 1.05)],
                vec![],
            );
        }

        if profile.has_chase || profile.target_duration >= 12.0 {
            add_cut(
                "cut_dash_charge",
                2,
                "双雄疾冲",
                Mood::StormPanic,
                ShotType::DollyThrough25D,
                1.1,
                vec![
                    actor("c6_hero", "hero_run", [240.0, 576.0], [560.0, 570.0], 35.0, 1.06),
                    actor("c6_rival", "rival_run", [1040.0, 576.0], [720.0, 570.0], 32.0, 1.06),
                ],
                vec![],
            );
        }

        add_cut(
            "cut_blade_clash",
            2,
            "双刃交锋决斗",
            Mood::StormPanic,
            ShotType::DollyThrough25D,
            0.7,
            vec![actor("c7_clash", "macro_blade_clash", [640.0, 360.0], [640.0, 360.0], 70.0, 1.05)],
            vec![],
        );
    }

    // -------------------------------------------------------------------------
    // ACT 2b: Setback & Silent Turning Point (when prompt has setback or extended arc)
    // -------------------------------------------------------------------------
    if profile.has_conflict && (profile.has_setback || profile.target_duration >= 15.0) {
        let mut setback_actors = vec![
            actor("c8_hero_recoil", "hero_kneel", [470.0, 576.0], [310.0, 580.0], 25.0, 1.04),
            actor("c8_rival", "rival_slash", [800.0, 576.0], [710.0, 576.0], 30.0, 1.08),
        ];
        if profile.has_keepsake {
            setback_actors.insert(1, actor("c8_lantern", "memory_lantern", [530.0, 480.0], [460.0, 558.0], 36.0, 0.78));
        }
        add_cut(
            "cut_setback_kneel",
            2,
            "受挫单膝跪地",
            Mood::MoonlitGrief,
            ShotType::MediumTwoShot,
            1.5,
            setback_actors,
            vec![DialogueCue {
                speaker: "samurai".to_string(),
                text: "「唔……好沉的刀！」".to_string(),
                from: 0.2,
                to: 1.35,
            }],
        );

        if profile.has_keepsake {
            add_cut(
                "cut_silent_lantern",
                2,
                "雨中微光摇曳",
                Mood::MoonlitGrief,
                ShotType::MediumTwoShot,
                1.3,
                vec![actor("c9_macro", "macro_lantern", [640.0, 430.0], [640.0, 422.0], 60.0, 0.92)],
                vec![],
            );
        }

        add_cut(
            "cut_eyes_ignite",
            3,
            "决意重燃",
            Mood::DawnAwakening,
            ShotType::MediumTwoShot,
            0.8,
            vec![actor("c10_eyes", "macro_eyes_visor", [640.0, 360.0], [640.0, 355.0], 65.0, 1.15)],
            vec![],
        );
    }

    // -------------------------------------------------------------------------
    // ACT 3: Climax Comeback & Emotional Payoff
    // -------------------------------------------------------------------------
    if profile.has_conflict {
        add_cut(
            "cut_comeback_slash",
            3,
            "绝境逆转斩击决斗",
            Mood::StormPanic,
            ShotType::DollyThrough25D,
            1.4,
            vec![
                actor("c11_hero_slash", "hero_slash", [340.0, 574.0], [680.0, 556.0], 48.0, 1.12),
                actor("c11_rival_recoil", "rival_kneel", [800.0, 576.0], [970.0, 580.0], 18.0, 1.05),
            ],
            vec![DialogueCue {
                speaker: "samurai".to_string(),
                text: "「答应过她的约定，我绝不退让！」".to_string(),
                from: 0.1,
                to: 1.3,
            }],
        );

        if profile.target_duration >= 14.0 {
            add_cut(
                "cut_final_flash",
                3,
                "破刃闪白决斗",
                Mood::DawnAwakening,
                ShotType::DollyThrough25D,
                0.7,
                vec![actor("c12_clash", "macro_blade_clash", [640.0, 360.0], [640.0, 360.0], 70.0, 1.18)],
                vec![],
            );
            add_cut(
                "cut_rival_respect",
                3,
                "浪人收刀退去",
                Mood::RoyalTwilight,
                ShotType::MediumTwoShot,
                1.4,
                vec![
                    actor("c13_hero", "hero_stand", [420.0, 576.0], [435.0, 576.0], 24.0, 1.04),
                    actor("c13_rival", "rival_walk", [840.0, 576.0], [990.0, 576.0], 20.0, 1.02),
                ],
                vec![DialogueCue {
                    speaker: "villain".to_string(),
                    text: "「……守好你的光吧。」".to_string(),
                    from: 0.2,
                    to: 1.3,
                }],
            );
        }
    } else {
        // Contemplative / non-combat story beat: quiet reflective ECU before payoff!
        add_cut(
            "cut_quiet_gaze",
            2,
            "静默凝望",
            Mood::MoonlitGrief,
            ShotType::MediumTwoShot,
            1.6,
            vec![actor("c_gaze_eyes", "macro_eyes_visor", [640.0, 360.0], [640.0, 355.0], 65.0, 1.08)],
            vec![],
        );
    }

    let mut finale_actors = vec![actor("c14_hero", "hero_victory", [590.0, 576.0], [600.0, 574.0], 30.0, 1.08)];
    if profile.has_keepsake {
        finale_actors.push(actor("c14_lantern", "memory_lantern", [710.0, 448.0], [715.0, 418.0], 40.0, 1.08));
    }
    add_cut(
        "cut_dawn_payoff",
        3,
        "破晓归途",
        Mood::DawnAwakening,
        ShotType::PullBackFinale,
        2.5,
        finale_actors,
        vec![DialogueCue {
            speaker: "samurai".to_string(),
            text: if profile.has_keepsake {
                "「雨停了……我们回家吧。」".to_string()
            } else {
                "「雨停了，新的一天开始了。」".to_string()
            },
            from: 0.4,
            to: 2.3,
        }],
    );

    // Smoothly normalize shot durations to match `profile.target_duration` while preserving cinema rhythm
    let raw_total: f32 = shots.iter().map(|s| s.duration).sum();
    if raw_total > 0.1 {
        let ratio = (profile.target_duration / raw_total).clamp(0.55, 2.2);
        for (idx, s) in shots.iter_mut().enumerate() {
            s.duration = (s.duration * ratio).clamp(0.55, 4.5);
            s.title = format!("{:02} · {}", idx + 1, s.title);
            for cue in &mut s.dialogue {
                cue.from = (cue.from * ratio).min(s.duration * 0.6);
                cue.to = (cue.to * ratio).clamp(cue.from + 0.3, s.duration);
            }
        }
    }

    Screenplay {
        title: format!("动态{}镜短片：{}", shots.len(), prompt.chars().take(18).collect::<String>()),
        logline: prompt.to_string(),
        custom_symbols: syms,
        custom_sets,
        shots,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dynamically_plans_different_shot_counts_for_simple_vs_complex_prompts() {
        let simple = plan_dynamic_cinema_screenplay(
            "赛博猫武士在雨夜屋顶赏月",
            None,
            Vec::new(),
            build_macro_lantern_clip(),
        );
        let complex = plan_dynamic_cinema_screenplay(
            "雨夜霓虹天台，猫武士为守护妹妹留下的发光记忆灯笼，遭遇暗影浪人突袭，受挫后绝境逆转",
            None,
            Vec::new(),
            build_macro_lantern_clip(),
        );
        assert!(
            simple.shots.len() < complex.shots.len(),
            "expected simple prompt ({}) to plan fewer shots than complex dramatic prompt ({})",
            simple.shots.len(),
            complex.shots.len()
        );
        assert!(simple.shots.len() <= 5);
        assert!(complex.shots.len() >= 12);
    }
}
