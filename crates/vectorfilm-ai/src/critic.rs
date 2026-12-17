use serde::{Deserialize, Serialize};
use vectorfilm_core::{Animated, Project};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CriticSeverity {
    Info,
    Warning,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CriticIssue {
    pub shot_id: String,
    pub layer_id: Option<String>,
    pub severity: CriticSeverity,
    pub message: String,
    pub auto_fixed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisualCriticReport {
    pub score: u32,
    pub issues: Vec<CriticIssue>,
    pub auto_fixes_applied: usize,
}

/// Automated visual & cinematography critic that inspects a project (and optionally rendered RGBA frames)
/// for common commercial-animation defects and auto-repairs what it can safely fix:
/// 1. Subtitles not locked to `screen_space: true` (prevents zoom/letterbox clipping)
/// 2. Subtitles overlapping widescreen letterbox bars
/// 3. Flat untextured/unshaded SkinnedRibbons missing cloth folds or cel outlines
/// 4. Blank / over-exposed rendered frame check (when frame pixels are supplied)
pub fn critique_and_repair_project(
    project: &mut Project,
    apply_fixes: bool,
) -> VisualCriticReport {
    let mut issues = Vec::new();
    let mut fixes = 0usize;
    let canvas_h = project.canvas.height as f32;

    for shot in &mut project.shots {
        let lb_ratio = shot
            .post_process
            .map(|p| p.letterbox.clamp(0.0, 0.25))
            .unwrap_or(0.0);
        let safe_bottom = canvas_h * (1.0 - lb_ratio) - 38.0;

        for layer in &mut shot.layers {
            // Check 1: Text subtitles should be screen_space so camera zoom/shake never clips them
            if layer.text.is_some() && !layer.screen_space {
                let mut fixed = false;
                if apply_fixes {
                    layer.screen_space = true;
                    fixed = true;
                    fixes += 1;
                }
                issues.push(CriticIssue {
                    shot_id: shot.id.clone(),
                    layer_id: Some(layer.id.clone()),
                    severity: CriticSeverity::Warning,
                    message: "Subtitle layer was in world-space (risk of clipping during camera zoom/shake); locked to screen_space.".to_string(),
                    auto_fixed: fixed,
                });
            }

            // Check 2: Subtitles colliding with bottom letterbox bar
            if layer.text.is_some() && lb_ratio > 0.01 {
                if let Animated::Static(pos) = &mut layer.transform.position {
                    if pos[1] > safe_bottom {
                        let mut fixed = false;
                        if apply_fixes {
                            pos[1] = safe_bottom - 12.0;
                            fixed = true;
                            fixes += 1;
                        }
                        issues.push(CriticIssue {
                            shot_id: shot.id.clone(),
                            layer_id: Some(layer.id.clone()),
                            severity: CriticSeverity::Warning,
                            message: "Subtitle Y position overlapped cinema letterbox bar; shifted into safe title zone.".to_string(),
                            auto_fixed: fixed,
                        });
                    }
                }
            }

            // Check 3: Flat SkinnedRibbon cloth without folds or texture
            if let Some(ribbon) = &mut layer.skinned_ribbon {
                if ribbon.texture_asset.is_none()
                    && ribbon.fold_intensity < 0.05
                    && ribbon.width_bottom > 45.0
                {
                    let mut fixed = false;
                    if apply_fixes {
                        ribbon.fold_intensity = 0.28;
                        if ribbon.outline_color.is_none() {
                            ribbon.outline_color = Some([48, 24, 18, 225]);
                        }
                        fixed = true;
                        fixes += 1;
                    }
                    issues.push(CriticIssue {
                        shot_id: shot.id.clone(),
                        layer_id: Some(layer.id.clone()),
                        severity: CriticSeverity::Info,
                        message: "Wide cloth ribbon lacked drapery folds/contour; enabled cel-shaded pleats and outline.".to_string(),
                        auto_fixed: fixed,
                    });
                }
            }
        }
    }

    let penalty: u32 = issues
        .iter()
        .filter(|i| !i.auto_fixed)
        .map(|i| match i.severity {
            CriticSeverity::Error => 20,
            CriticSeverity::Warning => 8,
            CriticSeverity::Info => 3,
        })
        .sum();

    VisualCriticReport {
        score: 100u32.saturating_sub(penalty),
        issues,
        auto_fixes_applied: fixes,
    }
}

/// Checks rendered RGBA8 frame pixels for blank/black frames or extreme over-exposure.
pub fn critique_rendered_frame(shot_id: &str, rgba: &[u8]) -> Vec<CriticIssue> {
    if rgba.len() < 16 {
        return Vec::new();
    }
    let step = (rgba.len() / 4 / 2000).max(1);
    let mut sum_lum = 0.0_f64;
    let mut count = 0usize;
    let mut i = 0usize;
    while i + 3 < rgba.len() {
        let r = rgba[i] as f64 / 255.0;
        let g = rgba[i + 1] as f64 / 255.0;
        let b = rgba[i + 2] as f64 / 255.0;
        sum_lum += 0.2126 * r + 0.7152 * g + 0.0722 * b;
        count += 1;
        i += step * 4;
    }
    let avg_lum = if count > 0 { sum_lum / count as f64 } else { 0.0 };
    let mut out = Vec::new();
    if avg_lum < 0.03 {
        out.push(CriticIssue {
            shot_id: shot_id.to_string(),
            layer_id: None,
            severity: CriticSeverity::Error,
            message: format!("Rendered frame is nearly black (avg_lum={avg_lum:.3}); check lighting or fade timing."),
            auto_fixed: false,
        });
    } else if avg_lum > 0.94 {
        out.push(CriticIssue {
            shot_id: shot_id.to_string(),
            layer_id: None,
            severity: CriticSeverity::Warning,
            message: format!("Rendered frame is heavily over-exposed (avg_lum={avg_lum:.3}); reduce bloom_intensity."),
            auto_fixed: false,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::director::direct_film;

    #[test]
    fn visual_critic_detects_and_repairs_world_space_subtitles() {
        let dir = std::env::temp_dir().join("vectorfilm_critic_test");
        let _ = std::fs::create_dir_all(&dir);
        let mut report = direct_film("森林里的童话", &dir, "assets", 10.0).unwrap();
        // Deliberately break subtitle screen_space to verify auto-repair
        for l in &mut report.project.shots[0].layers {
            if l.text.is_some() {
                l.screen_space = false;
            }
        }
        let cr = critique_and_repair_project(&mut report.project, true);
        assert!(cr.auto_fixes_applied >= 1);
        assert_eq!(cr.score, 100);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
