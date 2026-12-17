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

/// Builds a 14-cut / ~17s rapid-edited, narrative-first pure-vector cinema `Screenplay`
/// featuring 11-layer articulated MovieClip puppets (real leg stride, sword-arm swing,
/// eye blink, mouth motion, contact shadows) and 4 dedicated macro insert cuts!
pub fn build_cinema_14cut_screenplay(
    prompt: &str,
    rooftop_set: Vec<CustomSetLayer>,
    keepsake_sym: VectorSymbol,
) -> Screenplay {
    let mut custom_sets = HashMap::new();
    custom_sets.insert("cyber_rooftop".to_string(), rooftop_set);

    let syms = vec![
        // Articulated 11-layer Flash MovieClip puppets for each dramatic action!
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
        // 4 dedicated macro insert symbols for tight 0.7s-1.2s cinema cuts!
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

    let cut = |id: &str,
               act: u8,
               title: &str,
               mood: Mood,
               shot_type: ShotType,
               duration: f32,
               actors: Vec<ActorBeat>,
               dialogue: Vec<DialogueCue>| StoryboardShot {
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
    };

    Screenplay {
        title: format!("十四镜电影短片：{}", prompt.chars().take(18).collect::<String>()),
        logline: prompt.to_string(),
        custom_symbols: syms,
        custom_sets,
        shots: vec![
            // Cut 01 (1.8s): Silent Wide Establishing — Rain & lone guardian
            cut(
                "cut01_wide_rain",
                1,
                "01 · 雨夜孤影",
                Mood::RoyalTwilight,
                ShotType::WideEstablishing,
                1.8,
                vec![
                    actor("c1_hero", "hero_stand", [380.0, 576.0], [410.0, 576.0], 20.0, 1.0),
                    actor("c1_lantern", "memory_lantern", [495.0, 468.0], [520.0, 462.0], 30.0, 0.85),
                ],
                vec![],
            ),
            // Cut 02 (1.4s): Macro Insert — Glowing Memory Lantern swaying in rain
            cut(
                "cut02_macro_lantern",
                1,
                "02 · 微光信物特写",
                Mood::RoyalTwilight,
                ShotType::MediumTwoShot,
                1.4,
                vec![actor("c2_macro", "macro_lantern", [640.0, 390.0], [640.0, 380.0], 60.0, 1.05)],
                vec![DialogueCue {
                    speaker: "samurai".to_string(),
                    text: "「只要这盏灯还亮着……」".to_string(),
                    from: 0.15,
                    to: 1.3,
                }],
            ),
            // Cut 03 (0.9s): Low-Angle Footstep Splash Insert (SILENT)
            cut(
                "cut03_boot_splash",
                1,
                "03 · 踏水骤响",
                Mood::JealousCrimson,
                ShotType::MediumTwoShot,
                0.9,
                vec![actor("c3_boot", "macro_boot_splash", [640.0, 450.0], [640.0, 450.0], 50.0, 1.0)],
                vec![],
            ),
            // Cut 04 (1.8s): Rival Strides Out of Neon Mist
            cut(
                "cut04_rival_enter",
                1,
                "04 · 暗影逼近",
                Mood::JealousCrimson,
                ShotType::MediumTwoShot,
                1.8,
                vec![
                    actor("c4_hero", "hero_stand", [360.0, 576.0], [380.0, 576.0], 20.0, 1.0),
                    actor("c4_rival", "rival_walk", [1040.0, 576.0], [840.0, 576.0], 28.0, 1.08),
                ],
                vec![DialogueCue {
                    speaker: "villain".to_string(),
                    text: "「交出那盏旧时代的灯。」".to_string(),
                    from: 0.25,
                    to: 1.65,
                }],
            ),
            // Cut 05 (0.9s): Eyes & Visor Reaction ECU + Dutch Roll (SILENT)
            cut(
                "cut05_eyes_react",
                2,
                "05 · 寒光凝眸",
                Mood::StormPanic,
                ShotType::MediumTwoShot,
                0.9,
                vec![actor("c5_eyes", "macro_eyes_visor", [640.0, 360.0], [640.0, 360.0], 65.0, 1.05)],
                vec![],
            ),
            // Cut 06 (1.1s): Articulated High-Speed Run Dash (Legs & Arms Pumping!)
            cut(
                "cut06_dash_charge",
                2,
                "06 · 双雄疾冲",
                Mood::StormPanic,
                ShotType::DollyThrough25D,
                1.1,
                vec![
                    actor("c6_hero", "hero_run", [240.0, 576.0], [560.0, 570.0], 35.0, 1.06),
                    actor("c6_rival", "rival_run", [1040.0, 576.0], [720.0, 570.0], 32.0, 1.06),
                ],
                vec![],
            ),
            // Cut 07 (0.7s): Macro Locked Blades Clash + Impact Flash (SILENT)
            cut(
                "cut07_blade_clash",
                2,
                "07 · 双刃交锋决斗",
                Mood::StormPanic,
                ShotType::DollyThrough25D,
                0.7,
                vec![actor("c7_clash", "macro_blade_clash", [640.0, 360.0], [640.0, 360.0], 70.0, 1.05)],
                vec![],
            ),
            // Cut 08 (1.5s): Setback — Hero Knocked to One Knee, Lantern Falls!
            cut(
                "cut08_setback_kneel",
                2,
                "08 · 受挫单膝跪地",
                Mood::MoonlitGrief,
                ShotType::MediumTwoShot,
                1.5,
                vec![
                    actor("c8_hero_recoil", "hero_kneel", [470.0, 576.0], [310.0, 580.0], 25.0, 1.04),
                    actor("c8_lantern", "memory_lantern", [530.0, 480.0], [460.0, 558.0], 36.0, 0.78),
                    actor("c8_rival", "rival_slash", [800.0, 576.0], [710.0, 576.0], 30.0, 1.08),
                ],
                vec![DialogueCue {
                    speaker: "samurai".to_string(),
                    text: "「唔……好沉的刀！」".to_string(),
                    from: 0.2,
                    to: 1.35,
                }],
            ),
            // Cut 09 (1.3s): Silent Fallen Lantern Flicker (PURE VISUAL TENSION!)
            cut(
                "cut09_silent_lantern",
                2,
                "09 · 雨中微光摇曳",
                Mood::MoonlitGrief,
                ShotType::MediumTwoShot,
                1.3,
                vec![actor("c9_macro", "macro_lantern", [640.0, 430.0], [640.0, 422.0], 60.0, 0.92)],
                vec![],
            ),
            // Cut 10 (0.8s): Eyes Re-Igniting ECU (SILENT)
            cut(
                "cut10_eyes_ignite",
                3,
                "10 · 决意重燃",
                Mood::DawnAwakening,
                ShotType::MediumTwoShot,
                0.8,
                vec![actor("c10_eyes", "macro_eyes_visor", [640.0, 360.0], [640.0, 355.0], 65.0, 1.15)],
                vec![],
            ),
            // Cut 11 (1.4s): Articulated Sword-Arm Comeback Slash + Anime Arc & Lightning!
            cut(
                "cut11_comeback_slash",
                3,
                "11 · 绝境逆转斩击决斗",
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
                    to: 1.35,
                }],
            ),
            // Cut 12 (0.7s): Final Blade Break Flash (SILENT)
            cut(
                "cut12_final_flash",
                3,
                "12 · 破刃闪白决斗",
                Mood::DawnAwakening,
                ShotType::DollyThrough25D,
                0.7,
                vec![actor("c12_clash", "macro_blade_clash", [640.0, 360.0], [640.0, 360.0], 70.0, 1.18)],
                vec![],
            ),
            // Cut 13 (1.4s): Rival Steps Back in Respect
            cut(
                "cut13_rival_respect",
                3,
                "13 · 浪人收刀退去",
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
            ),
            // Cut 14 (2.5s): Dawn Pull-Back Payoff — Hero Raises Arm & Glowing Lantern!
            cut(
                "cut14_dawn_payoff",
                3,
                "14 · 破晓归途",
                Mood::DawnAwakening,
                ShotType::PullBackFinale,
                2.5,
                vec![
                    actor("c14_hero", "hero_victory", [590.0, 576.0], [600.0, 574.0], 30.0, 1.08),
                    actor("c14_lantern", "memory_lantern", [710.0, 448.0], [715.0, 418.0], 40.0, 1.08),
                ],
                vec![DialogueCue {
                    speaker: "samurai".to_string(),
                    text: "「雨停了……我们回家吧。」".to_string(),
                    from: 0.4,
                    to: 2.3,
                }],
            ),
        ],
    }
}
