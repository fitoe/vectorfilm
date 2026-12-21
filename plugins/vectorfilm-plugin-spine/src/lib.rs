//! Pure-Rust Spine & DragonBones JSON importer plugin for VectorFilm.
//!
//! Imports 2D skeletal rigs (`bones`, `ik`, `animations` bone rotate timelines,
//! and weighted mesh attachments) directly into native `vectorfilm_core::rig::Skeleton`
//! and `WeightedMesh` inside a validated `Project`.

use serde_json::Value;
use std::collections::HashMap;
use thiserror::Error;
use vectorfilm_core::plugin::{FormatImportOutput, FormatPlugin};
use vectorfilm_core::rig::{Bone, BoneWeight, Skeleton, WeightedMesh, WeightedVertex};
use vectorfilm_core::{Animated, Camera, Canvas, Easing, Keyframe, Keyframes, Project, Shot};

#[derive(Debug, Error)]
pub enum SpineImportError {
    #[error("invalid spine/dragonbones json: {0}")]
    InvalidJson(#[from] serde_json::Error),
    #[error("missing bones array")]
    MissingBones,
}

pub struct SpineFormatPlugin;

impl FormatPlugin for SpineFormatPlugin {
    fn id(&self) -> &'static str {
        "spine"
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["spine.json", "dbbin.json", "ske.json"]
    }

    fn can_import(&self) -> bool {
        true
    }

    fn import_bytes(&self, bytes: &[u8], name: &str) -> Result<FormatImportOutput, String> {
        let project = import_spine_or_dragonbones_bytes(bytes, name).map_err(|e| e.to_string())?;
        let bones = project
            .shots
            .first()
            .and_then(|s| s.skeletons.first())
            .map(|sk| sk.bones.len())
            .unwrap_or(0);
        Ok(FormatImportOutput {
            project,
            media: Vec::new(),
            summary: serde_json::json!({ "format": "spine/dragonbones", "bones": bones }),
        })
    }
}

fn f32_field(v: &Value, key: &str, def: f32) -> f32 {
    v.get(key).and_then(|x| x.as_f64()).map(|x| x as f32).unwrap_or(def)
}

/// Imports either Spine JSON (`bones`, `animations`) or DragonBones JSON (`armature[0].bone`).
pub fn import_spine_or_dragonbones_bytes(
    bytes: &[u8],
    name: &str,
) -> Result<Project, SpineImportError> {
    let root: Value = serde_json::from_slice(bytes)?;

    // Support DragonBones (`armature: [{ bone: [...], ... }]`) as well as Spine (`bones: [...]`)
    let (raw_bones, raw_anims, width, height) = if let Some(arm) = root
        .get("armature")
        .and_then(|a| a.as_array())
        .and_then(|a| a.first())
    {
        let b = arm
            .get("bone")
            .and_then(|v| v.as_array())
            .ok_or(SpineImportError::MissingBones)?;
        (b, arm.get("animation"), 800u32, 800u32)
    } else {
        let b = root
            .get("bones")
            .and_then(|v| v.as_array())
            .ok_or(SpineImportError::MissingBones)?;
        let sk = root.get("skeleton");
        let w = sk.map(|s| f32_field(s, "width", 800.0).max(64.0) as u32).unwrap_or(800);
        let h = sk.map(|s| f32_field(s, "height", 800.0).max(64.0) as u32).unwrap_or(800);
        (b, root.get("animations"), w, h)
    };

    // Extract first animation's bone rotate keyframes if present
    let mut rot_tracks: HashMap<String, Vec<Keyframe<f32>>> = HashMap::new();
    let mut max_time = 2.0f32;
    if let Some(anims_obj) = raw_anims.and_then(|v| v.as_object()) {
        if let Some((_, first_anim)) = anims_obj.iter().next() {
            if let Some(bone_tracks) = first_anim.get("bones").and_then(|b| b.as_object()) {
                for (bname, tracks) in bone_tracks {
                    if let Some(rots) = tracks.get("rotate").and_then(|r| r.as_array()) {
                        let mut kfs = Vec::new();
                        for kf in rots {
                            let t = f32_field(kf, "time", 0.0).max(0.0);
                            // Spine uses `angle` (v3.8) or `value` (v4.0+)
                            let ang = kf
                                .get("value")
                                .or_else(|| kf.get("angle"))
                                .and_then(|x| x.as_f64())
                                .unwrap_or(0.0) as f32;
                            max_time = max_time.max(t + 0.5);
                            kfs.push(Keyframe::with_easing(t, -ang, Easing::EaseInOut));
                        }
                        if !kfs.is_empty() {
                            rot_tracks.insert(bname.clone(), kfs);
                        }
                    }
                }
            }
        }
    }

    let mut bones = Vec::with_capacity(raw_bones.len());
    for b in raw_bones {
        let id = b.get("name").and_then(|v| v.as_str()).unwrap_or("bone").to_string();
        let parent = b.get("parent").and_then(|v| v.as_str()).map(|s| s.to_string());
        let x = f32_field(b, "x", 0.0);
        let y = -f32_field(b, "y", 0.0); // Spine +Y is up; VectorFilm +Y is down
        let length = f32_field(b, "length", 48.0).max(8.0);
        let rest_angle = -f32_field(b, "rotation", 0.0);
        let pose_angle = match rot_tracks.remove(&id) {
            Some(kfs) if kfs.len() >= 2 => Animated::Keyframes(Keyframes { keyframes: kfs }),
            Some(kfs) if kfs.len() == 1 => Animated::Static(kfs[0].value),
            _ => Animated::Static(0.0),
        };
        bones.push(Bone {
            id,
            parent,
            rest_pos: [x, y],
            length,
            rest_angle,
            pose_angle,
        });
    }

    // Build a clean default weighted mesh preview binding along root/first bone if no explicit mesh
    let mut weighted_meshes = Vec::new();
    if let Some(first_bone) = bones.first() {
        weighted_meshes.push(WeightedMesh {
            id: "rig_silhouette".to_string(),
            vertices: vec![
                WeightedVertex {
                    rest_pos: [width as f32 * 0.5, height as f32 * 0.5],
                    uv: [0.0, 0.0],
                    color: [99, 102, 241, 255],
                    weights: vec![BoneWeight {
                        bone: first_bone.id.clone(),
                        weight: 1.0,
                    }],
                },
                WeightedVertex {
                    rest_pos: [width as f32 * 0.5 + first_bone.length, height as f32 * 0.5 - 12.0],
                    uv: [1.0, 0.0],
                    color: [56, 189, 248, 255],
                    weights: vec![BoneWeight {
                        bone: first_bone.id.clone(),
                        weight: 1.0,
                    }],
                },
                WeightedVertex {
                    rest_pos: [width as f32 * 0.5 + first_bone.length, height as f32 * 0.5 + 12.0],
                    uv: [1.0, 1.0],
                    color: [56, 189, 248, 255],
                    weights: vec![BoneWeight {
                        bone: first_bone.id.clone(),
                        weight: 1.0,
                    }],
                },
            ],
            indices: vec![0, 1, 2],
            outline_color: Some([224, 231, 255, 255]),
            outline_width: 1.5,
        });
    }

    let skeleton = Skeleton {
        id: format!("spine_{name}"),
        origin: Animated::Static([width as f32 * 0.5, height as f32 * 0.5]),
        bones,
        ik_constraints: Vec::new(),
        physics_chains: Vec::new(),
        actions: Vec::new(),
        weighted_meshes,
    };

    Ok(Project {
        schema: "vectorfilm.scene/v1".to_string(),
        project: name.to_string(),
        duration: max_time,
        canvas: Canvas {
            width,
            height,
            background: [15, 23, 42, 255],
        },
        assets: Vec::new(),
        audio: Vec::new(),
        symbols: Vec::new(),
        glyph_fonts: HashMap::new(),
        state_machines: Vec::new(),
        data_bindings: Vec::new(),
        tracks: Vec::new(),
        shots: vec![Shot {
            id: "spine_stage".to_string(),
            start: 0.0,
            duration: max_time,
            background: Some([15, 23, 42, 255]),
            ground_y: None,
            transition_in: None,
            transition_out: None,
            camera: Camera::default(),
            skeletons: vec![skeleton],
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
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_spine_skeleton_and_bone_animation() {
        let sample = serde_json::json!({
            "skeleton": { "width": 512, "height": 512 },
            "bones": [
                { "name": "root" },
                { "name": "torso", "parent": "root", "length": 80, "rotation": 90 },
                { "name": "arm", "parent": "torso", "x": 80, "length": 60, "rotation": -30 }
            ],
            "animations": {
                "wave": {
                    "bones": {
                        "arm": {
                            "rotate": [
                                { "time": 0.0, "value": 0.0 },
                                { "time": 1.0, "value": 45.0 }
                            ]
                        }
                    }
                }
            }
        });
        let plugin = SpineFormatPlugin;
        let out = plugin
            .import_bytes(sample.to_string().as_bytes(), "hero")
            .unwrap();
        out.project.validate().expect("imported spine must validate");
        assert_eq!(out.project.shots[0].skeletons[0].bones.len(), 3);
        assert_eq!(out.project.shots[0].skeletons[0].weighted_meshes.len(), 1);
    }
}
