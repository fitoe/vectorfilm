use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;
use vectorfilm_core::{Camera, Project, Shot, Transform, Transition};

#[derive(Debug, Error)]
pub enum PatchError {
    #[error("shot not found: {0}")]
    ShotNotFound(String),
    #[error("layer {layer_id} not found in shot {shot_id}")]
    LayerNotFound { shot_id: String, layer_id: String },
    #[error("patched project failed validation (rolled back): {0:?}")]
    ValidationFailed(Vec<String>),
    #[error("version not found: v{0:04}")]
    VersionNotFound(u32),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScenePatch {
    pub description: String,
    pub operations: Vec<PatchOp>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum PatchOp {
    SetDuration {
        duration: f32,
    },
    AddShot {
        shot: Shot,
    },
    RemoveShot {
        shot_id: String,
    },
    UpdateCamera {
        shot_id: String,
        camera: Camera,
    },
    UpdateLayerTransform {
        shot_id: String,
        layer_id: String,
        transform: Transform,
    },
    SetShotBackground {
        shot_id: String,
        background: Option<[u8; 4]>,
    },
    SetShotTransitions {
        shot_id: String,
        transition_in: Option<Transition>,
        transition_out: Option<Transition>,
    },
}

pub fn apply_patch_atomic(
    project: &mut Project,
    patch: &ScenePatch,
) -> Result<Vec<String>, PatchError> {
    let mut candidate = project.clone();
    let mut summary = Vec::with_capacity(patch.operations.len());

    for op in &patch.operations {
        match op {
            PatchOp::SetDuration { duration } => {
                candidate.duration = *duration;
                summary.push(format!("set duration -> {duration}s"));
            }
            PatchOp::AddShot { shot } => {
                let id = shot.id.clone();
                candidate.shots.push(shot.clone());
                summary.push(format!("added shot {id}"));
            }
            PatchOp::RemoveShot { shot_id } => {
                let before = candidate.shots.len();
                candidate.shots.retain(|s| &s.id != shot_id);
                if candidate.shots.len() == before {
                    return Err(PatchError::ShotNotFound(shot_id.clone()));
                }
                summary.push(format!("removed shot {shot_id}"));
            }
            PatchOp::UpdateCamera { shot_id, camera } => {
                let shot = candidate
                    .shots
                    .iter_mut()
                    .find(|s| &s.id == shot_id)
                    .ok_or_else(|| PatchError::ShotNotFound(shot_id.clone()))?;
                shot.camera = camera.clone();
                summary.push(format!("updated camera in {shot_id}"));
            }
            PatchOp::UpdateLayerTransform {
                shot_id,
                layer_id,
                transform,
            } => {
                let shot = candidate
                    .shots
                    .iter_mut()
                    .find(|s| &s.id == shot_id)
                    .ok_or_else(|| PatchError::ShotNotFound(shot_id.clone()))?;
                let layer = shot
                    .layers
                    .iter_mut()
                    .find(|l| &l.id == layer_id)
                    .ok_or_else(|| PatchError::LayerNotFound {
                        shot_id: shot_id.clone(),
                        layer_id: layer_id.clone(),
                    })?;
                layer.transform = transform.clone();
                summary.push(format!("updated transform of {shot_id}/{layer_id}"));
            }
            PatchOp::SetShotBackground {
                shot_id,
                background,
            } => {
                let shot = candidate
                    .shots
                    .iter_mut()
                    .find(|s| &s.id == shot_id)
                    .ok_or_else(|| PatchError::ShotNotFound(shot_id.clone()))?;
                shot.background = *background;
                summary.push(format!("updated background of {shot_id}"));
            }
            PatchOp::SetShotTransitions {
                shot_id,
                transition_in,
                transition_out,
            } => {
                let shot = candidate
                    .shots
                    .iter_mut()
                    .find(|s| &s.id == shot_id)
                    .ok_or_else(|| PatchError::ShotNotFound(shot_id.clone()))?;
                shot.transition_in = *transition_in;
                shot.transition_out = *transition_out;
                summary.push(format!("updated transitions of {shot_id}"));
            }
        }
    }

    if let Err(errors) = candidate.validate() {
        let msgs: Vec<String> = errors.into_iter().map(|e| e.to_string()).collect();
        return Err(PatchError::ValidationFailed(msgs));
    }

    *project = candidate;
    Ok(summary)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionEntry {
    pub version: u32,
    pub message: String,
    pub snapshot_file: String,
}

pub struct VersionStore {
    root: PathBuf,
}

impl VersionStore {
    pub fn new(root: impl AsRef<Path>) -> Self {
        Self {
            root: root.as_ref().to_path_buf(),
        }
    }

    pub fn list(&self) -> Result<Vec<VersionEntry>, PatchError> {
        let index_path = self.root.join("history.json");
        if !index_path.exists() {
            return Ok(Vec::new());
        }
        let text = fs::read_to_string(index_path)?;
        Ok(serde_json::from_str(&text)?)
    }

    pub fn commit(&self, project: &Project, message: &str) -> Result<VersionEntry, PatchError> {
        fs::create_dir_all(&self.root)?;
        let mut entries = self.list()?;
        let next_ver = entries.last().map(|e| e.version + 1).unwrap_or(1);
        let snapshot_file = format!("v{next_ver:04}.json");
        let snapshot_path = self.root.join(&snapshot_file);
        fs::write(&snapshot_path, serde_json::to_string_pretty(project)?)?;

        let entry = VersionEntry {
            version: next_ver,
            message: message.to_string(),
            snapshot_file,
        };
        entries.push(entry.clone());
        fs::write(
            self.root.join("history.json"),
            serde_json::to_string_pretty(&entries)?,
        )?;
        Ok(entry)
    }

    pub fn load_version(&self, version: u32) -> Result<Project, PatchError> {
        let entries = self.list()?;
        let entry = entries
            .into_iter()
            .find(|e| e.version == version)
            .ok_or(PatchError::VersionNotFound(version))?;
        let text = fs::read_to_string(self.root.join(entry.snapshot_file))?;
        Ok(serde_json::from_str(&text)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{compile_with_repair, IntentRequest, RuleBasedPlanner};
    use vectorfilm_core::{Animated, Asset};

    #[test]
    fn planner_and_repair_loop_produce_valid_project() {
        let planner = RuleBasedPlanner;
        let req = IntentRequest {
            prompt: "小狐狸在森林里散步，然后夜晚看星星".to_string(),
            duration_hint: 8.0,
            available_assets: vec![
                Asset {
                    id: "fox".to_string(),
                    kind: "character".to_string(),
                    source: "assets/fox.svg".to_string(),
                },
                Asset {
                    id: "forest".to_string(),
                    kind: "background".to_string(),
                    source: "assets/forest.svg".to_string(),
                },
                Asset {
                    id: "star".to_string(),
                    kind: "prop".to_string(),
                    source: "assets/star.svg".to_string(),
                },
            ],
        };
        let project = compile_with_repair(&planner, &req, 2).expect("valid planned project");
        assert_eq!(project.shots.len(), 2);
        assert!(project.validate().is_ok());
    }

    #[test]
    fn atomic_patch_rolls_back_on_invalid_change() {
        let planner = RuleBasedPlanner;
        let mut project = compile_with_repair(
            &planner,
            &IntentRequest {
                prompt: "fox".to_string(),
                duration_hint: 6.0,
                available_assets: vec![],
            },
            1,
        )
        .unwrap();

        let bad_patch = ScenePatch {
            description: "invalid negative zoom".to_string(),
            operations: vec![PatchOp::UpdateCamera {
                shot_id: project.shots[0].id.clone(),
                camera: Camera {
                    position: Animated::Static([0.0, 0.0]),
                    zoom: Animated::Static(-1.0),
                 ..Default::default() },
            }],
        };

        let err = apply_patch_atomic(&mut project, &bad_patch).unwrap_err();
        assert!(matches!(err, PatchError::ValidationFailed(_)));
        // Original camera zoom must remain intact.
        assert_eq!(project.shots[0].camera.zoom, Animated::Static(1.0));
    }
}
