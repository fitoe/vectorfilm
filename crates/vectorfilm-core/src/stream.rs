use crate::vector::VectorSymbol;
use crate::{Asset, AudioTrack, Canvas, EvaluatedScene, Project, Shot};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

/// Lightweight HLS-style streaming manifest (`manifest.vf.json`) for long-form pure-vector films.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StreamManifest {
    pub schema: String,
    pub project: String,
    pub duration: f32,
    pub canvas: Canvas,
    #[serde(default)]
    pub assets: Vec<Asset>,
    /// Shared reusable `VectorSymbol` registry: `symbol_id -> relative_chunk_path`.
    #[serde(default)]
    pub symbol_files: HashMap<String, String>,
    /// Ordered non-overlapping time-range chunks (`chunks/chunk_000.json`, ...).
    pub chunks: Vec<ChunkDescriptor>,
}

/// Metadata for one streamable time chunk in `StreamManifest`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChunkDescriptor {
    pub id: String,
    pub start: f32,
    pub end: f32,
    pub source: String,
    #[serde(default)]
    pub required_symbols: Vec<String>,
    #[serde(default)]
    pub audio_tracks: Vec<AudioTrack>,
}

/// Payload stored in each individual `chunks/chunk_NNN.json` file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SceneChunk {
    pub id: String,
    pub shots: Vec<Shot>,
    #[serde(default)]
    pub local_symbols: Vec<VectorSymbol>,
}

/// Telemetry returned by `StreamingProject::prepare_window` for monitoring memory & prefetch health.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StreamWindowStats {
    pub loaded_chunks: usize,
    pub newly_loaded: usize,
    pub evicted_chunks: usize,
    pub loaded_symbols: usize,
}

/// Packs a monolithic `Project` into a streamable directory (`manifest.vf.json` + `symbols/` + `chunks/`).
pub fn pack_project_to_stream(
    project: &Project,
    out_dir: &Path,
    target_chunk_secs: f32,
) -> Result<StreamManifest, std::io::Error> {
    let chunks_dir = out_dir.join("chunks");
    let symbols_dir = out_dir.join("symbols");
    fs::create_dir_all(&chunks_dir)?;
    fs::create_dir_all(&symbols_dir)?;

    let mut symbol_files = HashMap::new();
    for sym in &project.symbols {
        let rel = format!("symbols/{}.sym.json", sanitize_filename(&sym.id));
        let json = serde_json::to_string(sym).map_err(std::io::Error::other)?;
        fs::write(out_dir.join(&rel), json)?;
        symbol_files.insert(sym.id.clone(), rel);
    }

    let chunk_span = target_chunk_secs.max(2.0);
    let mut descriptors = Vec::new();
    let mut bucket_shots: Vec<Shot> = Vec::new();
    let mut bucket_start = 0.0f32;
    let mut bucket_end = 0.0f32;
    let mut chunk_idx = 0usize;

    let flush_bucket = |idx: &mut usize,
                        shots: &mut Vec<Shot>,
                        b_start: f32,
                        b_end: f32,
                        descs: &mut Vec<ChunkDescriptor>|
     -> Result<(), std::io::Error> {
        if shots.is_empty() {
            return Ok(());
        }
        let cid = format!("chunk_{:03}", *idx);
        *idx += 1;
        let rel = format!("chunks/{cid}.json");

        // Collect all symbol IDs referenced by shots in this chunk
        let mut req_syms: HashSet<String> = HashSet::new();
        for s in shots.iter() {
            for l in &s.layers {
                if let Some(inst) = &l.symbol_instance {
                    req_syms.insert(inst.symbol.clone());
                }
            }
        }
        let mut required_symbols: Vec<String> = req_syms.into_iter().collect();
        required_symbols.sort();

        // Collect audio tracks overlapping this chunk
        let audio_tracks: Vec<AudioTrack> = project
            .audio
            .iter()
            .filter(|a| a.kind == "bgm" || (a.start >= b_start - 0.5 && a.start <= b_end + 0.5))
            .cloned()
            .collect();

        let chunk = SceneChunk {
            id: cid.clone(),
            shots: std::mem::take(shots),
            local_symbols: Vec::new(),
        };
        let json = serde_json::to_string(&chunk).map_err(std::io::Error::other)?;
        fs::write(out_dir.join(&rel), json)?;

        descs.push(ChunkDescriptor {
            id: cid,
            start: b_start,
            end: b_end,
            source: rel,
            required_symbols,
            audio_tracks,
        });
        Ok(())
    };

    for shot in &project.shots {
        let s_end = shot.start + shot.duration;
        if bucket_shots.is_empty() {
            bucket_start = shot.start;
            bucket_end = s_end;
            bucket_shots.push(shot.clone());
        } else if (s_end - bucket_start) > chunk_span {
            flush_bucket(
                &mut chunk_idx,
                &mut bucket_shots,
                bucket_start,
                bucket_end,
                &mut descriptors,
            )?;
            bucket_start = shot.start;
            bucket_end = s_end;
            bucket_shots.push(shot.clone());
        } else {
            bucket_end = bucket_end.max(s_end);
            bucket_shots.push(shot.clone());
        }
    }
    flush_bucket(
        &mut chunk_idx,
        &mut bucket_shots,
        bucket_start,
        bucket_end,
        &mut descriptors,
    )?;

    let manifest = StreamManifest {
        schema: "vectorfilm.stream/v0".to_string(),
        project: project.project.clone(),
        duration: project.duration,
        canvas: project.canvas,
        assets: project.assets.clone(),
        symbol_files,
        chunks: descriptors,
    };
    let manifest_json =
        serde_json::to_string_pretty(&manifest).map_err(std::io::Error::other)?;
    fs::write(out_dir.join("manifest.vf.json"), manifest_json)?;
    Ok(manifest)
}

/// Sliding-window runtime that dynamically loads upcoming chunks & symbols and evicts old ones,
/// keeping RAM bounded even for multi-hour pure-vector films!
pub struct StreamingProject {
    pub manifest: StreamManifest,
    pub window_behind: f32,
    pub window_ahead: f32,
    loaded_chunks: HashMap<String, SceneChunk>,
    loaded_symbols: HashMap<String, VectorSymbol>,
}

impl StreamingProject {
    pub fn from_manifest_file(manifest_path: &Path) -> Result<Self, std::io::Error> {
        let raw = fs::read_to_string(manifest_path)?;
        let manifest: StreamManifest =
            serde_json::from_str(&raw).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        Ok(Self::new(manifest))
    }

    pub fn new(manifest: StreamManifest) -> Self {
        Self {
            manifest,
            window_behind: 5.0,
            window_ahead: 15.0,
            loaded_chunks: HashMap::new(),
            loaded_symbols: HashMap::new(),
        }
    }

    /// Loads all chunks & symbols overlapping `[time - window_behind, time + window_ahead]`
    /// and evicts everything outside the active window!
    pub fn prepare_window(
        &mut self,
        time: f32,
        base_dir: &Path,
    ) -> Result<StreamWindowStats, std::io::Error> {
        let win_start = (time - self.window_behind).max(0.0);
        let win_end = (time + self.window_ahead).min(self.manifest.duration.max(0.0));

        let mut needed_chunks: HashSet<String> = HashSet::new();
        let mut needed_symbols: HashSet<String> = HashSet::new();
        let mut newly_loaded = 0usize;

        for desc in &self.manifest.chunks {
            if desc.end >= win_start && desc.start <= win_end {
                needed_chunks.insert(desc.id.clone());
                for sym_id in &desc.required_symbols {
                    needed_symbols.insert(sym_id.clone());
                }
                if !self.loaded_chunks.contains_key(&desc.id) {
                    let raw = fs::read_to_string(base_dir.join(&desc.source))?;
                    let chunk: SceneChunk = serde_json::from_str(&raw)
                        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
                    self.loaded_chunks.insert(desc.id.clone(), chunk);
                    newly_loaded += 1;
                }
            }
        }

        // Load newly required shared symbols on-demand
        for sym_id in &needed_symbols {
            if !self.loaded_symbols.contains_key(sym_id) {
                if let Some(rel) = self.manifest.symbol_files.get(sym_id) {
                    let raw = fs::read_to_string(base_dir.join(rel))?;
                    let sym: VectorSymbol = serde_json::from_str(&raw)
                        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
                    self.loaded_symbols.insert(sym_id.clone(), sym);
                }
            }
        }

        // Evict out-of-window chunks and unreferenced symbols to keep memory strictly bounded
        let before = self.loaded_chunks.len();
        self.loaded_chunks.retain(|id, _| needed_chunks.contains(id));
        let evicted_chunks = before.saturating_sub(self.loaded_chunks.len());
        self.loaded_symbols.retain(|id, _| needed_symbols.contains(id));

        Ok(StreamWindowStats {
            loaded_chunks: self.loaded_chunks.len(),
            newly_loaded,
            evicted_chunks,
            loaded_symbols: self.loaded_symbols.len(),
        })
    }

    /// Evaluates the exact `EvaluatedScene` at `time`, dynamically loading/evicting chunks as needed.
    pub fn evaluate_at(
        &mut self,
        time: f32,
        base_dir: &Path,
    ) -> Result<EvaluatedScene, std::io::Error> {
        let _stats = self.prepare_window(time, base_dir)?;
        let mut active_shots = Vec::new();
        let mut active_symbols: Vec<VectorSymbol> = self.loaded_symbols.values().cloned().collect();
        for desc in &self.manifest.chunks {
            if let Some(chunk) = self.loaded_chunks.get(&desc.id) {
                active_shots.extend(chunk.shots.iter().cloned());
                active_symbols.extend(chunk.local_symbols.iter().cloned());
            }
        }
        let temp_project = Project {
            schema: "vectorfilm.scene/v0".to_string(),
            project: self.manifest.project.clone(),
            duration: self.manifest.duration,
            canvas: self.manifest.canvas,
            assets: self.manifest.assets.clone(),
            audio: Vec::new(),
            symbols: active_symbols,
            glyph_fonts: std::collections::HashMap::new(),
            state_machines: Vec::new(),
            data_bindings: Vec::new(),
            tracks: Vec::new(),
            shots: active_shots,
        };
        Ok(temp_project.evaluate_at(time))
    }
}

fn sanitize_filename(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Animated, Camera, Layer, Transform, Visibility};

    #[test]
    fn packs_and_streams_long_project_with_sliding_window_eviction() {
        // Build a 60-second, 12-shot project
        let mut shots = Vec::new();
        for i in 0..12 {
            shots.push(Shot {
                id: format!("s{i:02}"),
                start: i as f32 * 5.0,
                duration: 5.0,
                background: Some([10 + i as u8 * 8, 20, 40, 255]),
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
                layers: vec![Layer {
                    id: format!("l{i:02}"),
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
                    asset: String::new(),
                    transform: Transform {
                        position: Animated::Static([100.0 + i as f32 * 20.0, 200.0]),
                        ..Default::default()
                    },
                    visibility: Visibility { from: 0.0, to: 5.0 },
                    text: None,
                    particles: None,
                    clip_rect: None,
                    anchor: Default::default(),
                    behaviors: Vec::new(),
                    blend_mode: Default::default(),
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
            });
        }
        let proj = Project {
            schema: "vectorfilm.scene/v0".to_string(),
            project: "long-stream-test".to_string(),
            duration: 60.0,
            canvas: Canvas { width: 1280, height: 720, background: [0, 0, 0, 255] },
            assets: Vec::new(),
            audio: Vec::new(),
            symbols: Vec::new(),
            glyph_fonts: std::collections::HashMap::new(),
            state_machines: Vec::new(),
            data_bindings: Vec::new(),
            tracks: Vec::new(),
            shots,
        };

        let dir = std::env::temp_dir().join("vectorfilm_stream_unit_test");
        let _ = fs::remove_dir_all(&dir);
        let manifest = pack_project_to_stream(&proj, &dir, 10.0).expect("pack stream");
        assert_eq!(manifest.chunks.len(), 6);

        let mut streamer = StreamingProject::from_manifest_file(&dir.join("manifest.vf.json")).unwrap();
        streamer.window_behind = 4.0;
        streamer.window_ahead = 8.0;

        // At t=2.0s: only chunk 0 & chunk 1 should be loaded (not all 6!)
        let st1 = streamer.prepare_window(2.0, &dir).unwrap();
        assert!(st1.loaded_chunks <= 2, "expected <=2 chunks loaded, got {}", st1.loaded_chunks);

        // Seek far ahead to t=52.0s: old chunks must be evicted and chunk 5 loaded!
        let st2 = streamer.prepare_window(52.0, &dir).unwrap();
        assert!(st2.evicted_chunks >= 1, "expected old chunks to be evicted on seek");
        assert!(st2.loaded_chunks <= 2);

        // Exact frame parity with monolithic Project::evaluate_at!
        let streamed_scene = streamer.evaluate_at(52.5, &dir).unwrap();
        let full_scene = proj.evaluate_at(52.5);
        assert_eq!(streamed_scene.background, full_scene.background);
        assert_eq!(streamed_scene.layers.len(), full_scene.layers.len());

        let _ = fs::remove_dir_all(&dir);
    }
}
