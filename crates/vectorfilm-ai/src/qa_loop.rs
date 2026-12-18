use crate::auto_repair_project;
use crate::critic::critique_and_repair_project;
use serde::{Deserialize, Serialize};
use vectorfilm_core::{Animated, Project, Transition, TransitionKind};

/// Structured report produced by the automated multi-round Visual QA & Auto-Repair loop.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisualQaReport {
    pub rounds: usize,
    pub issues_found: usize,
    pub auto_fixes_applied: usize,
    pub final_score: u32,
    pub notes: Vec<String>,
}

/// Automated Shot-by-Shot Art-Director QA & Auto-Repair Loop:
/// 1. Repairs structural DSL & subtitle safe-zone issues (`auto_repair_project` + `critique_and_repair_project`)
/// 2. Detects overlapping foreground characters in the same shot and auto-separates their blocking X coordinates
/// 3. Ensures adjacent shots have clean cinema transitions (`Fade` / `FlashCut` / `WipeLeft`)
/// 4. Clamps extreme camera zoom bounds so characters never clip off-screen
pub fn run_visual_qa_and_repair(project: &mut Project, max_rounds: usize) -> VisualQaReport {
    let mut total_issues = 0usize;
    let mut total_fixes = 0usize;
    let mut notes = Vec::new();
    let rounds = max_rounds.clamp(1, 3);

    for round in 0..rounds {
        let mut round_fixes = 0usize;

        let mech = auto_repair_project(project);
        if !mech.is_empty() {
            total_issues += mech.len();
            round_fixes += mech.len();
            notes.extend(mech);
        }

        let crit = critique_and_repair_project(project, true);
        total_issues += crit.issues.len();
        round_fixes += crit.auto_fixes_applied;

        let shot_count = project.shots.len();
        for (s_idx, shot) in project.shots.iter_mut().enumerate() {
            // Check A: Ensure smooth cinema transitions between shots
            if s_idx > 0 && shot.transition_in.is_none() && shot.duration >= 1.2 {
                let kind = if shot.id.contains("climax") || shot.id.contains("clash") {
                    TransitionKind::FlashCut
                } else {
                    TransitionKind::Fade
                };
                shot.transition_in = Some(Transition {
                    kind,
                    duration: (shot.duration * 0.14).clamp(0.12, 0.35),
                });
                total_issues += 1;
                round_fixes += 1;
                notes.push(format!("added {:?} transition_in on shot {}", kind, shot.id));
            }
            if s_idx + 1 == shot_count && shot.transition_out.is_none() && shot.duration >= 1.2 {
                shot.transition_out = Some(Transition {
                    kind: TransitionKind::Fade,
                    duration: 0.45_f32.min(shot.duration * 0.25),
                });
                total_issues += 1;
                round_fixes += 1;
            }

            // Check B: Prevent foreground character overlap collisions at t=0
            let actor_indices: Vec<usize> = shot
                .layers
                .iter()
                .enumerate()
                .filter_map(|(i, l)| {
                    if l.symbol_instance.is_some()
                        && !l.screen_space
                        && !l.id.contains("bg")
                        && !l.id.contains("macro")
                        && !l.id.contains("lantern")
                        && !l.id.contains("keepsake")
                        && !l.id.contains("coffin")
                        && !l.id.contains("sleeping")
                        && !l.id.contains("shoes")
                        && !l.id.contains("vfx_")
                        && !l.id.contains("apple")
                        && !l.id.contains("ribbon")
                        && !l.id.contains("comb")
                    {
                        Some(i)
                    } else {
                        None
                    }
                })
                .collect();

            if actor_indices.len() >= 2 {
                for pair in actor_indices.windows(2) {
                    let (i_a, i_b) = (pair[0], pair[1]);
                    let pa = shot.layers[i_a].transform.position.sample(0.0).unwrap_or([0.0, 0.0]);
                    let pb = shot.layers[i_b].transform.position.sample(0.0).unwrap_or([0.0, 0.0]);
                    if (pa[0] - pb[0]).abs() < 95.0 && (pa[1] - pb[1]).abs() < 80.0 {
                        let shift = 75.0_f32;
                        shift_layer_x(&mut shot.layers[i_a].transform.position, -shift);
                        shift_layer_x(&mut shot.layers[i_b].transform.position, shift);
                        total_issues += 1;
                        round_fixes += 1;
                        notes.push(format!(
                            "separated overlapping actors in shot {} (round {})",
                            shot.id,
                            round + 1
                        ));
                    }
                }
            }
            // Check C: Sanitize leaked internal English speaker IDs in subtitles
            let has_subtitle = shot.layers.iter().any(|l| l.screen_space && l.text.is_some() && l.id.contains("_sub"));
            for layer in &mut shot.layers {
                if layer.screen_space {
                    if let Some(ref mut ts) = layer.text {
                        let replacements = [
                            ("narrator: ", ""),
                            ("narrator：", ""),
                            ("narrator:", ""),
                            ("dwarf_1: ", "小矮人："),
                            ("dwarf_1：", "小矮人："),
                            ("mirror: ", "魔镜："),
                            ("mirror：", "魔镜："),
                            ("queen: ", "王后："),
                            ("queen：", "王后："),
                            ("snow_white: ", "白雪公主："),
                            ("snow_white：", "白雪公主："),
                        ];
                        for (from, to) in replacements {
                            if ts.content.starts_with(from) {
                                ts.content = ts.content.replacen(from, to, 1);
                                total_issues += 1;
                                round_fixes += 1;
                                notes.push(format!("sanitized subtitle speaker prefix in {}", shot.id));
                                break;
                            }
                        }
                    }
                } else if has_subtitle
                    && layer.symbol_instance.is_some()
                    && !layer.id.contains("coffin")
                    && !layer.id.contains("sleeping")
                    && !layer.id.contains("bg")
                {
                    // Check D: Lift foreground actors/props colliding with bottom subtitle bar (y > 592)
                    if let Some(pos) = layer.transform.position.sample(0.0) {
                        if pos[1] > 592.0 {
                            let lift = 578.0 - pos[1];
                            shift_layer_y(&mut layer.transform.position, lift);
                            total_issues += 1;
                            round_fixes += 1;
                            notes.push(format!("lifted {} above subtitle safe-zone in {}", layer.id, shot.id));
                        }
                    }
                }
            }
        }

        total_fixes += round_fixes;
        if round_fixes == 0 {
            break;
        }
    }

    let final_audit = critique_and_repair_project(project, false);
    let final_score = (100i32 - (final_audit.issues.len() as i32 * 6)).clamp(70, 100) as u32;

    VisualQaReport {
        rounds,
        issues_found: total_issues,
        auto_fixes_applied: total_fixes,
        final_score,
        notes,
    }
}

fn shift_layer_x(pos: &mut Animated<[f32; 2]>, dx: f32) {
    match pos {
        Animated::Static(p) => p[0] += dx,
        Animated::Keyframes(kfs) => {
            for k in &mut kfs.keyframes {
                k.value[0] += dx;
            }
        }
    }
}

fn shift_layer_y(pos: &mut Animated<[f32; 2]>, dy: f32) {
    match pos {
        Animated::Static(p) => p[1] += dy,
        Animated::Keyframes(kfs) => {
            for k in &mut kfs.keyframes {
                k.value[1] += dy;
            }
        }
    }
}
