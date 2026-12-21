//! Pure-Rust `.srt` & `.ass` subtitle plugin for VectorFilm.
//!
//! Supports bidirectional SRT/ASS parsing and exporting, plus mounting screen-space
//! outlined safe-zone subtitle layers directly onto any `vectorfilm_core::Project`.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use vectorfilm_core::plugin::{FormatImportOutput, FormatPlugin};
use vectorfilm_core::{
    Anchor, Animated, BlendMode, Camera, Canvas, Layer, Project, Shot, TextAlign, TextStyle,
    Transform, Visibility,
};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SubtitleCue {
    pub start: f32,
    pub end: f32,
    pub text: String,
}

pub struct SubtitleFormatPlugin;

impl FormatPlugin for SubtitleFormatPlugin {
    fn id(&self) -> &'static str {
        "subtitle"
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["srt", "ass"]
    }

    fn can_import(&self) -> bool {
        true
    }

    fn can_export(&self) -> bool {
        true
    }

    fn import_bytes(&self, bytes: &[u8], name: &str) -> Result<FormatImportOutput, String> {
        let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
        let cues = if text.contains("[Events]") || text.contains("Dialogue:") {
            parse_ass(text)
        } else {
            parse_srt(text)
        };
        let duration = cues
            .iter()
            .map(|c| c.end)
            .fold(1.0f32, f32::max);
        let mut project = Project {
            schema: "vectorfilm.scene/v1".to_string(),
            project: name.to_string(),
            duration,
            canvas: Canvas {
                width: 1280,
                height: 720,
                background: [10, 14, 24, 255],
            },
            assets: Vec::new(),
            audio: Vec::new(),
            symbols: Vec::new(),
            glyph_fonts: HashMap::new(),
            state_machines: Vec::new(),
            data_bindings: Vec::new(),
            tracks: Vec::new(),
            shots: vec![Shot {
                id: "subtitle_timeline".to_string(),
                start: 0.0,
                duration,
                background: Some([10, 14, 24, 255]),
                ground_y: None,
                transition_in: None,
                transition_out: None,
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
                layers: Vec::new(),
            }],
        };
        mount_subtitles_onto_project(&mut project, &cues);
        Ok(FormatImportOutput {
            project,
            media: Vec::new(),
            summary: serde_json::json!({ "cues": cues.len(), "duration": duration }),
        })
    }

    fn export_bytes(&self, project: &Project, _fps: f32) -> Result<Vec<u8>, String> {
        let mut cues = Vec::new();
        for shot in &project.shots {
            for layer in &shot.layers {
                if let Some(tx) = &layer.text {
                    if !tx.content.trim().is_empty() {
                        cues.push(SubtitleCue {
                            start: shot.start + layer.visibility.from,
                            end: shot.start + layer.visibility.to.min(shot.duration),
                            text: tx.content.clone(),
                        });
                    }
                }
            }
        }
        Ok(export_srt(&cues).into_bytes())
    }
}

fn parse_srt_ts(s: &str) -> Option<f32> {
    let clean = s.trim().replace(',', ".");
    let parts: Vec<&str> = clean.split(':').collect();
    if parts.len() != 3 {
        return None;
    }
    let h: f32 = parts[0].parse().ok()?;
    let m: f32 = parts[1].parse().ok()?;
    let sec: f32 = parts[2].parse().ok()?;
    Some(h * 3600.0 + m * 60.0 + sec)
}

pub fn parse_srt(input: &str) -> Vec<SubtitleCue> {
    let mut cues = Vec::new();
    let normalized = input.replace("\r\n", "\n");
    for block in normalized.split("\n\n") {
        let lines: Vec<&str> = block.lines().map(|l| l.trim()).filter(|l| !l.is_empty()).collect();
        let Some(ts_idx) = lines.iter().position(|l| l.contains("-->")) else {
            continue;
        };
        let mut split = lines[ts_idx].split("-->");
        let (Some(a), Some(b)) = (split.next(), split.next()) else {
            continue;
        };
        if let (Some(start), Some(end)) = (parse_srt_ts(a), parse_srt_ts(b)) {
            let text = lines[ts_idx + 1..].join("\n");
            if !text.is_empty() && end > start {
                cues.push(SubtitleCue { start, end, text });
            }
        }
    }
    cues
}

pub fn parse_ass(input: &str) -> Vec<SubtitleCue> {
    let mut cues = Vec::new();
    for line in input.lines() {
        let Some(rest) = line.strip_prefix("Dialogue:") else {
            continue;
        };
        let fields: Vec<&str> = rest.splitn(10, ',').collect();
        if fields.len() < 10 {
            continue;
        }
        if let (Some(start), Some(end)) = (parse_srt_ts(fields[1]), parse_srt_ts(fields[2])) {
            let text = fields[9].replace("\\N", "\n").trim().to_string();
            if !text.is_empty() && end > start {
                cues.push(SubtitleCue { start, end, text });
            }
        }
    }
    cues
}

fn fmt_srt_ts(sec: f32) -> String {
    let ms_total = (sec.max(0.0) * 1000.0).round() as u64;
    let h = ms_total / 3_600_000;
    let m = (ms_total % 3_600_000) / 60_000;
    let s = (ms_total % 60_000) / 1000;
    let ms = ms_total % 1000;
    format!("{h:02}:{m:02}:{s:02},{ms:03}")
}

pub fn export_srt(cues: &[SubtitleCue]) -> String {
    let mut out = String::new();
    for (i, c) in cues.iter().enumerate() {
        out.push_str(&format!(
            "{}\n{} --> {}\n{}\n\n",
            i + 1,
            fmt_srt_ts(c.start),
            fmt_srt_ts(c.end),
            c.text
        ));
    }
    out
}

/// Mounts screen-space safe-zone centered outlined subtitles onto a `Project`'s first shot.
pub fn mount_subtitles_onto_project(project: &mut Project, cues: &[SubtitleCue]) {
    let w = project.canvas.width as f32;
    let h = project.canvas.height as f32;
    let Some(shot) = project.shots.first_mut() else {
        return;
    };
    for (i, cue) in cues.iter().enumerate() {
        let from = (cue.start - shot.start).clamp(0.0, shot.duration);
        let to = (cue.end - shot.start).clamp(from, shot.duration);
        if to <= from {
            continue;
        }
        shot.layers.push(Layer {
            id: format!("subtitle_{}", i + 1),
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
            text: Some(TextStyle {
                content: cue.text.clone(),
                font_size: (h * 0.048).clamp(20.0, 44.0),
                color: [255, 255, 255, 255],
                align: TextAlign::Center,
                max_width: Some(w * 0.86),
                stroke_color: Some([10, 14, 24, 235]),
                stroke_width: 4.5,
                line_height: 1.3,
                ..Default::default()
            }),
            particles: None,
            clip_rect: None,
            anchor: Anchor::Center,
            behaviors: Vec::new(),
            transform: Transform {
                position: Animated::Static([w * 0.5, h * 0.89]),
                ..Default::default()
            },
            visibility: Visibility { from, to },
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srt_roundtrip_and_project_mount_work() {
        let srt = "1\n00:00:00,500 --> 00:00:02,250\n你好，VectorFilm！\n\n2\n00:00:02,500 --> 00:00:04,000\n纯矢量字幕测试\n";
        let plugin = SubtitleFormatPlugin;
        let out = plugin.import_bytes(srt.as_bytes(), "sub_demo").unwrap();
        out.project.validate().expect("subtitle project must validate");
        assert_eq!(out.project.shots[0].layers.len(), 2);
        let exported = String::from_utf8(plugin.export_bytes(&out.project, 24.0).unwrap()).unwrap();
        assert!(exported.contains("00:00:00,500 --> 00:00:02,250"));
        assert!(exported.contains("纯矢量字幕测试"));
    }
}
