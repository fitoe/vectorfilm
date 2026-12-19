//! Pluggable TTS & automatic amplitude-envelope LipSyncTrack plugin for VectorFilm.
//!
//! Defines a clean `TtsProvider` trait (for Sherpa-ONNX, SAPI, GPT-SoVITS, Edge-TTS, etc.),
//! includes a deterministic offline `SynthVoiceProvider` fallback, and computes frame-accurate
//! `LipSyncTrack` viseme cues from any 16-bit PCM waveform!

use serde::{Deserialize, Serialize};
use vectorfilm_core::{LipSyncTrack, Viseme, VisemeCue};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TtsRequest {
    pub text: String,
    pub voice: String,
    #[serde(default = "default_rate")]
    pub speed: f32,
}

fn default_rate() -> f32 {
    1.0
}

#[derive(Debug, Clone)]
pub struct TtsOutput {
    pub sample_rate: u32,
    pub pcm_i16: Vec<i16>,
    pub duration_sec: f32,
    pub lip_sync: LipSyncTrack,
}

pub trait TtsProvider: Send + Sync {
    fn id(&self) -> &'static str;
    fn synthesize(&self, req: &TtsRequest) -> Result<TtsOutput, String>;
}

/// Deterministic zero-dependency syllable-envelope synthesizer (useful for offline previews & tests).
pub struct OfflineSyllableTts;

impl TtsProvider for OfflineSyllableTts {
    fn id(&self) -> &'static str {
        "offline-syllable"
    }

    fn synthesize(&self, req: &TtsRequest) -> Result<TtsOutput, String> {
        let sr = 16_000u32;
        let chars = req.text.chars().filter(|c| !c.is_whitespace()).count().max(1);
        let dur = ((chars as f32 * 0.16) / req.speed.max(0.25)).clamp(0.4, 30.0);
        let total = (dur * sr as f32) as usize;
        let mut pcm = Vec::with_capacity(total);
        for i in 0..total {
            let t = i as f32 / sr as f32;
            let env = (t * std::f32::consts::PI * 5.0).sin().abs();
            let tone = (t * 2.0 * std::f32::consts::PI * 210.0).sin();
            pcm.push((tone * env * 12_000.0) as i16);
        }
        let lip_sync = extract_lipsync_from_pcm(&pcm, sr, 20.0);
        Ok(TtsOutput {
            sample_rate: sr,
            pcm_i16: pcm,
            duration_sec: dur,
            lip_sync,
        })
    }
}

/// Extracts `LipSyncTrack` viseme cues from mono 16-bit PCM audio at `fps` samples/sec.
pub fn extract_lipsync_from_pcm(pcm: &[i16], sample_rate: u32, fps: f32) -> LipSyncTrack {
    let step = ((sample_rate as f32 / fps.max(1.0)).round() as usize).max(1);
    let mut cues = Vec::new();
    let mut last_viseme = Viseme::Rest;
    for (idx, chunk) in pcm.chunks(step).enumerate() {
        let rms = (chunk.iter().map(|&s| (s as f32 / 32768.0).powi(2)).sum::<f32>()
            / chunk.len().max(1) as f32)
            .sqrt();
        let v = if rms < 0.04 {
            Viseme::Rest
        } else if rms < 0.14 {
            Viseme::E
        } else if rms < 0.28 {
            Viseme::O
        } else {
            Viseme::A
        };
        if idx == 0 || v != last_viseme {
            cues.push(VisemeCue {
                time: idx as f32 / fps.max(1.0),
                viseme: v,
            });
            last_viseme = v;
        }
    }
    LipSyncTrack {
        cues,
        mouth_assets: std::collections::HashMap::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_tts_synthesizes_pcm_and_visemes() {
        let tts = OfflineSyllableTts;
        let out = tts
            .synthesize(&TtsRequest {
                text: "你好世界".into(),
                voice: "default".into(),
                speed: 1.0,
            })
            .unwrap();
        assert!(out.duration_sec > 0.3);
        assert!(!out.pcm_i16.is_empty());
        assert!(!out.lip_sync.cues.is_empty());
    }
}
