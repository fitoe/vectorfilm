use crate::screenplay::Screenplay;
use crate::AiError;
use std::fs;
use std::path::Path;
use std::process::Command;
use vectorfilm_core::{AudioTrack, Project};

/// Synthesizes a warm, atmospheric fairy-tale ambient BGM WAV (44.1kHz 16-bit stereo) in pure Rust.
pub fn synthesize_ambient_bgm_wav(duration_secs: f32, out_path: &Path) -> Result<(), AiError> {
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let sample_rate: u32 = 22_050;
    let total_samples = ((duration_secs.max(1.0)) * sample_rate as f32) as usize;
    let mut pcm: Vec<i16> = Vec::with_capacity(total_samples * 2);

    // Warm fairy-tale chord progression (Am -> F -> C -> G), 4 seconds per chord
    let chords: [[f32; 4]; 4] = [
        [220.00, 261.63, 329.63, 440.00], // Am
        [174.61, 220.00, 261.63, 349.23], // F
        [130.81, 196.00, 261.63, 329.63], // C
        [196.00, 246.94, 293.66, 392.00], // G
    ];

    for i in 0..total_samples {
        let t = i as f32 / sample_rate as f32;
        let chord_idx = ((t / 4.0) as usize) % chords.len();
        let local_beat = t % 4.0;
        let pad_env = (local_beat / 0.5).min(1.0) * ((4.0 - local_beat) / 0.6).clamp(0.25, 1.0);
        let global_env = (t / 1.0).min(1.0) * ((duration_secs - t) / 1.5).clamp(0.0, 1.0);

        let freqs = chords[chord_idx];
        let mut l = 0.0_f32;
        let mut r = 0.0_f32;
        for (k, &f) in freqs.iter().enumerate() {
            let phase = t * f * std::f32::consts::TAU;
            let detune = t * (f * 1.003) * std::f32::consts::TAU;
            let s_l = phase.sin() * 0.22 + (phase * 2.0).sin() * 0.05;
            let s_r = detune.sin() * 0.22 + (detune * 2.0).sin() * 0.05;
            // Gentle harp arpeggio pluck every 1.0s
            let pluck_t = (t - k as f32 * 0.5).rem_euclid(2.0);
            let harp = (-pluck_t * 3.8).exp() * (t * (f * 2.0) * std::f32::consts::TAU).sin() * 0.16;
            l += (s_l * pad_env + harp * (if k % 2 == 0 { 1.0 } else { 0.6 })) * 0.45;
            r += (s_r * pad_env + harp * (if k % 2 == 1 { 1.0 } else { 0.6 })) * 0.45;
        }
        let scale = global_env * 16_000.0;
        pcm.push((l * scale).clamp(-32_000.0, 32_000.0) as i16);
        pcm.push((r * scale).clamp(-32_000.0, 32_000.0) as i16);
    }

    write_wav_16bit(out_path, sample_rate, 2, &pcm)
}

/// Character vocal archetype for multi-voice TTS synthesis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoiceRole {
    Narrator,
    Heroine,
    Hero,
    Villain,
    Companion,
}

impl VoiceRole {
    pub fn from_speaker(speaker: &str) -> Self {
        let s = speaker.to_lowercase();
        if s.contains("queen") || s.contains("villain") || s.contains("dark") || s.contains("皇后") || s.contains("魔") || s.contains("反派") {
            Self::Villain
        } else if s.contains("snow") || s.contains("princess") || s.contains("girl") || s.contains("白雪") || s.contains("公主") || s.contains("少女") || s.contains("嫦娥") {
            Self::Heroine
        } else if s.contains("dwarf") || s.contains("elf") || s.contains("cat") || s.contains("矮人") || s.contains("精灵") || s.contains("猫") {
            Self::Companion
        } else if s.contains("prince") || s.contains("hero") || s.contains("knight") || s.contains("samurai") || s.contains("王子") || s.contains("武士") || s.contains("悟空") {
            Self::Hero
        } else {
            Self::Narrator
        }
    }

    fn edge_voice(self) -> &'static str {
        match self {
            Self::Narrator => "zh-CN-YunyangNeural",
            Self::Heroine => "zh-CN-XiaoxiaoNeural",
            Self::Hero => "zh-CN-YunxiNeural",
            Self::Villain => "zh-CN-YunjianNeural",
            Self::Companion => "zh-CN-XiaoyiNeural",
        }
    }

    fn sapi_rate(self) -> i32 {
        match self {
            Self::Narrator => 0,
            Self::Heroine => 1,
            Self::Hero => 0,
            Self::Villain => -2,
            Self::Companion => 2,
        }
    }
}

/// Procedural Foley SFX types synthesized in pure Rust (zero external samples required).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SfxKind {
    Whoosh,
    SwordClang,
    MagicChime,
    ImpactBoom,
    Sparkle,
    RainDrop,
}

impl SfxKind {
    pub fn infer_from_text(text: &str) -> Option<Self> {
        let s = text.to_lowercase();
        if s.contains("剑") || s.contains("斩") || s.contains("决斗") || s.contains("sword") || s.contains("slash") {
            Some(Self::SwordClang)
        } else if s.contains("魔法") || s.contains("魔镜") || s.contains("施法") || s.contains("星") || s.contains("magic") || s.contains("spell") {
            Some(Self::MagicChime)
        } else if s.contains("雷") || s.contains("爆") || s.contains("撞") || s.contains("thunder") || s.contains("impact") {
            Some(Self::ImpactBoom)
        } else if s.contains("风") || s.contains("飞") || s.contains("冲") || s.contains("dash") || s.contains("wind") {
            Some(Self::Whoosh)
        } else if s.contains("雨") || s.contains("水") || s.contains("rain") || s.contains("water") {
            Some(Self::RainDrop)
        } else if s.contains("光") || s.contains("醒") || s.contains("喜") || s.contains("sparkle") {
            Some(Self::Sparkle)
        } else {
            None
        }
    }
}

/// Synthesizes a procedural 16-bit stereo Foley SFX WAV in pure Rust.
pub fn synthesize_sfx_wav(kind: SfxKind, out_path: &Path) -> Result<f32, AiError> {
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let sample_rate: u32 = 22_050;
    let duration = match kind {
        SfxKind::Whoosh => 0.75,
        SfxKind::SwordClang => 0.90,
        SfxKind::MagicChime => 1.30,
        SfxKind::ImpactBoom => 0.95,
        SfxKind::Sparkle => 0.85,
        SfxKind::RainDrop => 0.65,
    };
    let total = (duration * sample_rate as f32) as usize;
    let mut pcm = Vec::with_capacity(total * 2);
    let mut rng: u32 = 0x5EED_F01E;
    let mut next_noise = || -> f32 {
        rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
        ((rng >> 8) as f32 / 8_388_608.0) - 1.0
    };

    for i in 0..total {
        let t = i as f32 / sample_rate as f32;
        let u = t / duration;
        let sample = match kind {
            SfxKind::Whoosh => {
                let env = (u * std::f32::consts::PI).sin().powf(1.4);
                let sweep = (t * (160.0 + u * 520.0) * std::f32::consts::TAU).sin() * 0.28;
                (next_noise() * 0.55 + sweep) * env
            }
            SfxKind::SwordClang => {
                let env = (-t * 5.2).exp();
                let ring = (t * 1420.0 * std::f32::consts::TAU).sin() * 0.40
                    + (t * 2185.0 * std::f32::consts::TAU).sin() * 0.30
                    + (t * 3640.0 * std::f32::consts::TAU).sin() * 0.22;
                let transient = (-t * 45.0).exp() * next_noise() * 0.65;
                (ring + transient) * env
            }
            SfxKind::MagicChime => {
                let notes = [523.25_f32, 659.25, 783.99, 1046.50, 1318.51];
                let mut acc = 0.0_f32;
                for (k, &f) in notes.iter().enumerate() {
                    let dt = t - k as f32 * 0.14;
                    if dt >= 0.0 {
                        acc += (-dt * 4.2).exp() * (dt * f * std::f32::consts::TAU).sin() * 0.28;
                    }
                }
                acc
            }
            SfxKind::ImpactBoom => {
                let env = (-t * 4.8).exp();
                let freq = 135.0 * (-t * 6.0).exp() + 38.0;
                let sub = (t * freq * std::f32::consts::TAU).sin() * 0.78;
                let crack = (-t * 28.0).exp() * next_noise() * 0.55;
                (sub + crack) * env
            }
            SfxKind::Sparkle => {
                let env = (-t * 4.0).exp();
                let fm = (t * 18.0 * std::f32::consts::TAU).sin() * 140.0;
                ((t * (1180.0 + fm) * std::f32::consts::TAU).sin() * 0.45
                    + (t * 1760.0 * std::f32::consts::TAU).sin() * 0.30)
                    * env
            }
            SfxKind::RainDrop => {
                let env = (-t * 8.5).exp();
                let f = 680.0 + u * 520.0;
                (t * f * std::f32::consts::TAU).sin() * 0.55 * env
            }
        };
        let v = (sample * 22_000.0).clamp(-32_000.0, 32_000.0) as i16;
        pcm.push(v);
        pcm.push(v);
    }

    write_wav_16bit(out_path, sample_rate, 2, &pcm)?;
    Ok(duration)
}

/// Synthesizes spoken dialogue WAV using Edge-TTS neural voices (if installed) with automatic
/// fallback to role-differentiated Windows native `System.Speech.Synthesis` (100% offline).
pub fn synthesize_tts_with_role(
    text: &str,
    role: VoiceRole,
    out_path: &Path,
) -> Result<Option<f32>, AiError> {
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let clean_text = text
        .replace('\'', " ")
        .replace('"', " ")
        .replace('「', "")
        .replace('」', "")
        .replace('—', " ");

    // Optional Tier 1: Edge-TTS neural voice + ffmpeg -> WAV (if both are present on PATH)
    let tmp_mp3 = out_path.with_extension("tmp.mp3");
    if let Ok(st) = Command::new("edge-tts")
        .args([
            "--voice",
            role.edge_voice(),
            "--text",
            &clean_text,
            "--write-media",
            &tmp_mp3.to_string_lossy(),
        ])
        .status()
    {
        if st.success() && tmp_mp3.exists() {
            let conv = Command::new("ffmpeg")
                .args([
                    "-y",
                    "-loglevel",
                    "error",
                    "-i",
                    &tmp_mp3.to_string_lossy(),
                    "-ar",
                    "22050",
                    "-ac",
                    "1",
                    "-sample_fmt",
                    "s16",
                    &out_path.to_string_lossy(),
                ])
                .status();
            let _ = fs::remove_file(&tmp_mp3);
            if matches!(conv, Ok(c) if c.success()) && out_path.exists() {
                if let Some(dur) = read_wav_duration_secs(out_path) {
                    return Ok(Some(dur));
                }
            }
        }
    }

    // Tier 2: Offline Windows SAPI with role-specific speaking rate
    let abs_out = out_path
        .canonicalize()
        .unwrap_or_else(|_| out_path.to_path_buf());
    let path_str = abs_out.to_string_lossy().replace('\'', "''");
    let rate = role.sapi_rate();

    let ps_script = format!(
        "Add-Type -AssemblyName System.Speech; $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; $s.Rate = {rate}; $s.SetOutputToWaveFile('{path_str}'); $s.Speak('{clean_text}'); $s.Dispose()"
    );
    let status = Command::new("powershell")
        .args(["-NoProfile", "-Command", &ps_script])
        .status();

    if let Ok(st) = status {
        if st.success() && out_path.exists() {
            if let Some(dur) = read_wav_duration_secs(out_path) {
                return Ok(Some(dur));
            }
        }
    }
    Ok(None)
}

/// Backwards-compatible helper defaulting to `VoiceRole::Narrator`.
pub fn synthesize_tts_wav(text: &str, out_path: &Path) -> Result<Option<f32>, AiError> {
    synthesize_tts_with_role(text, VoiceRole::Narrator, out_path)
}

/// Generates ambient BGM + multi-voice TTS dialogue + procedural Foley SFX + Audio-Driven Lip-Sync
/// for a compiled screenplay `Project`, returning the list of generated WAV filenames.
pub fn attach_story_audio(
    screenplay: &Screenplay,
    project: &mut Project,
    audio_dir: &Path,
    audio_prefix: &str,
) -> Result<Vec<String>, AiError> {
    fs::create_dir_all(audio_dir)?;
    let mut generated = Vec::new();

    // 1. Ambient BGM track spanning full project duration
    let bgm_name = "story_bgm.wav".to_string();
    let bgm_path = audio_dir.join(&bgm_name);
    synthesize_ambient_bgm_wav(project.duration, &bgm_path)?;
    generated.push(bgm_name.clone());
    project.audio.push(AudioTrack {
        id: "bgm_main".to_string(),
        source: format!("{audio_prefix}/{bgm_name}"),
        start: 0.0,
        volume: 0.26,
        kind: "bgm".to_string(),
        ..Default::default()
    });

    // 2. Multi-voice TTS dialogue + Audio-Driven Lip-Sync + Foley SFX per shot
    for (s_idx, sb) in screenplay.shots.iter().enumerate() {
        let Some(shot) = project.shots.get_mut(s_idx) else {
            continue;
        };
        // Procedural Foley SFX inferred from shot title/mood/dialogue
        let combined_hint = format!(
            "{} {:?} {:?}",
            sb.title,
            sb.mood,
            sb.dialogue.iter().map(|d| d.text.as_str()).collect::<Vec<_>>().join(" ")
        );
        if let Some(sfx_kind) = SfxKind::infer_from_text(&combined_hint) {
            let sfx_name = format!("sfx_{}.wav", sb.id);
            let sfx_path = audio_dir.join(&sfx_name);
            if synthesize_sfx_wav(sfx_kind, &sfx_path).is_ok() {
                generated.push(sfx_name.clone());
                project.audio.push(AudioTrack {
                    id: format!("sfx_{}", sb.id),
                    source: format!("{audio_prefix}/{sfx_name}"),
                    start: shot.start + (shot.duration * 0.25).min(0.8),
                    volume: 0.55,
                    kind: "sfx".to_string(),
                    ..Default::default()
                });
            }
        }

        for (c_idx, cue) in sb.dialogue.iter().enumerate() {
            let wav_name = format!("voice_{}_{}.wav", sb.id, c_idx);
            let wav_path = audio_dir.join(&wav_name);
            let role = VoiceRole::from_speaker(&cue.speaker);
            if let Ok(Some(_dur)) = synthesize_tts_with_role(&cue.text, role, &wav_path) {
                generated.push(wav_name.clone());
                project.audio.push(AudioTrack {
                    id: format!("voice_{}_{}", sb.id, c_idx),
                    source: format!("{audio_prefix}/{wav_name}"),
                    start: shot.start + cue.from.max(0.0),
                    volume: 1.0,
                    kind: "voice".to_string(),
                    speaker: if cue.speaker.is_empty() { None } else { Some(cue.speaker.clone()) },
                    duration: Some(_dur),
                    ..Default::default()
                });

                // Audio-Driven Lip-Sync: analyze WAV envelope and bind LipSyncTrack to speaker layer!
                if let Ok(analysis) = vectorfilm_core::acting::analyze_wav_lipsync(&wav_path, 20.0) {
                    let sp_lower = cue.speaker.to_lowercase();
                    if let Some(target_layer) = shot.layers.iter_mut().find(|l| {
                        l.symbol_instance.is_some()
                            && (l.id.to_lowercase().contains(&sp_lower)
                                || !sp_lower.is_empty())
                    }) {
                        let mut track = analysis.track;
                        let shot_dur = shot.duration;
                        let offset = cue.from.max(0.0);
                        for c in &mut track.cues {
                            c.time = (c.time + offset).clamp(0.0, shot_dur);
                        }
                        track.cues.dedup_by(|b, a| (b.time - a.time).abs() < 1e-4);
                        target_layer.lip_sync = Some(track);
                    }
                }
            }
        }
    }

    Ok(generated)
}

pub fn read_wav_duration_secs(path: &Path) -> Option<f32> {
    let bytes = fs::read(path).ok()?;
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" {
        return None;
    }
    let byte_rate = u32::from_le_bytes([bytes[28], bytes[29], bytes[30], bytes[31]]);
    if byte_rate == 0 {
        return None;
    }
    // Locate "data" chunk
    let mut pos = 12usize;
    while pos + 8 <= bytes.len() {
        let tag = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes([bytes[pos + 4], bytes[pos + 5], bytes[pos + 6], bytes[pos + 7]]);
        if tag == b"data" {
            return Some(size as f32 / byte_rate as f32);
        }
        pos += 8 + size as usize;
    }
    None
}

fn write_wav_16bit(
    path: &Path,
    sample_rate: u32,
    channels: u16,
    samples: &[i16],
) -> Result<(), AiError> {
    let data_bytes = (samples.len() * 2) as u32;
    let byte_rate = sample_rate * channels as u32 * 2;
    let block_align = channels * 2;
    let riff_size = 36 + data_bytes;

    let mut buf = Vec::with_capacity(44 + data_bytes as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&riff_size.to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes()); // PCM
    buf.extend_from_slice(&channels.to_le_bytes());
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&byte_rate.to_le_bytes());
    buf.extend_from_slice(&block_align.to_le_bytes());
    buf.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in samples {
        buf.extend_from_slice(&s.to_le_bytes());
    }
    fs::write(path, buf)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthesizes_valid_ambient_bgm_wav() {
        let tmp = std::env::temp_dir().join("vectorfilm_bgm_test.wav");
        synthesize_ambient_bgm_wav(2.0, &tmp).expect("write bgm wav");
        let dur = read_wav_duration_secs(&tmp).expect("read wav duration");
        assert!((dur - 2.0).abs() < 0.05);
        let _ = fs::remove_file(tmp);
    }

    #[test]
    fn adaptive_bgm_and_auto_ducking_master_mixer_work() {
        let dir = std::env::temp_dir().join("vectorfilm_mix_test");
        let _ = fs::create_dir_all(&dir);
        let bgm = dir.join("bgm.wav");
        let sfx = dir.join("sfx.wav");
        let master = dir.join("master.wav");

        synthesize_adaptive_bgm_wav(
            3.0,
            &[(0.0, 1.5, MusicMood::Calm), (1.5, 3.0, MusicMood::Battle)],
            &bgm,
        )
        .expect("adaptive bgm");
        synthesize_sfx_wav(SfxKind::SwordClang, &sfx).expect("sfx");

        let tracks = vec![
            AudioTrack { id: "b".into(), source: "bgm.wav".into(), start: 0.0, volume: 0.6, kind: "bgm".into(), ..Default::default() },
            AudioTrack { id: "v".into(), source: "sfx.wav".into(), start: 0.8, volume: 1.0, kind: "voice".into(), ..Default::default() },
        ];
        mix_master_audio_wav(&tracks, &dir, 3.0, &master).expect("master mix");
        let dur = read_wav_duration_secs(&master).expect("master dur");
        assert!((dur - 3.0).abs() < 0.05);
        let _ = fs::remove_dir_all(&dir);
    }
}

/// Emotional music stem archetype for adaptive chapter-synced BGM synthesis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MusicMood {
    Calm,
    Suspense,
    Battle,
    Triumph,
}

/// Synthesizes an emotion-adaptive stereo BGM WAV that dynamically shifts chord progressions,
/// bass ostinato pulse, and brightness across story chapters `(start, end, MusicMood)`.
pub fn synthesize_adaptive_bgm_wav(
    duration_secs: f32,
    segments: &[(f32, f32, MusicMood)],
    out_path: &Path,
) -> Result<(), AiError> {
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let sample_rate: u32 = 22_050;
    let total = ((duration_secs.max(1.0)) * sample_rate as f32) as usize;
    let mut pcm = Vec::with_capacity(total * 2);

    for i in 0..total {
        let t = i as f32 / sample_rate as f32;
        let mood = segments
            .iter()
            .find(|(s, e, _)| t >= *s && t <= *e)
            .map(|(_, _, m)| *m)
            .unwrap_or(MusicMood::Calm);

        let chords: [[f32; 4]; 2] = match mood {
            MusicMood::Calm => [[220.0, 261.63, 329.63, 440.0], [174.61, 220.0, 261.63, 349.23]],
            MusicMood::Suspense => [[146.83, 174.61, 207.65, 293.66], [138.59, 164.81, 196.0, 277.18]],
            MusicMood::Battle => [[110.0, 164.81, 220.0, 329.63], [130.81, 196.0, 261.63, 392.0]],
            MusicMood::Triumph => [[261.63, 329.63, 392.0, 523.25], [196.0, 246.94, 293.66, 392.0]],
        };
        let chord = chords[((t / 3.0) as usize) % 2];
        let env = (t / 0.8).min(1.0) * ((duration_secs - t) / 1.2).clamp(0.0, 1.0);

        let mut l = 0.0f32;
        let mut r = 0.0f32;
        for (k, &f) in chord.iter().enumerate() {
            let ph = t * f * std::f32::consts::TAU;
            let pulse = match mood {
                MusicMood::Battle => 0.55 + 0.45 * (t * 8.0 * std::f32::consts::TAU).sin().max(0.0),
                MusicMood::Suspense => 0.65 + 0.35 * (t * 2.5 * std::f32::consts::TAU).sin().abs(),
                _ => 0.85,
            };
            l += ph.sin() * 0.16 * pulse;
            r += (ph * 1.003 + k as f32 * 0.4).sin() * 0.16 * pulse;
        }
        let sc = env * 18_000.0;
        pcm.push((l * sc).clamp(-32_000.0, 32_000.0) as i16);
        pcm.push((r * sc).clamp(-32_000.0, 32_000.0) as i16);
    }

    write_wav_16bit(out_path, sample_rate, 2, &pcm)
}

/// Pure-Rust Broadcast Auto-Ducking Stereo Master Mixer:
/// Combines all BGM, Voice, and SFX WAVs, automatically ducking BGM by -8dB (`0.40x`)
/// with smooth attack/release whenever dialogue is active, and applies a soft tanh limiter!
pub fn mix_master_audio_wav(
    tracks: &[AudioTrack],
    base_dir: &Path,
    duration_secs: f32,
    out_path: &Path,
) -> Result<(), AiError> {
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let sr: u32 = 22_050;
    let total = ((duration_secs.max(0.5)) * sr as f32).round() as usize;
    let mut bgm_l = vec![0.0f32; total];
    let mut bgm_r = vec![0.0f32; total];
    let mut vox_l = vec![0.0f32; total];
    let mut vox_r = vec![0.0f32; total];
    let mut sfx_l = vec![0.0f32; total];
    let mut sfx_r = vec![0.0f32; total];

    for tr in tracks {
        let path = base_dir.join(&tr.source);
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        let Some((src_sr, ch, samples)) = decode_wav_pcm16(&bytes) else {
            continue;
        };
        let start_idx = (tr.start.max(0.0) * sr as f32) as usize;
        let src_frames = samples.len() / (ch as usize).max(1);
        let ratio = src_sr as f32 / sr as f32;
        let dst_len = ((src_frames as f32 / ratio) as usize).min(total.saturating_sub(start_idx));
        let (dl, dr) = match tr.kind.as_str() {
            "bgm" => (&mut bgm_l, &mut bgm_r),
            "voice" => (&mut vox_l, &mut vox_r),
            _ => (&mut sfx_l, &mut sfx_r),
        };
        for i in 0..dst_len {
            let si = ((i as f32 * ratio) as usize).min(src_frames.saturating_sub(1));
            let s_l = samples[si * ch as usize] as f32 / 32768.0 * tr.volume;
            let s_r = if ch >= 2 {
                samples[si * ch as usize + 1] as f32 / 32768.0 * tr.volume
            } else {
                s_l
            };
            dl[start_idx + i] += s_l;
            dr[start_idx + i] += s_r;
        }
    }

    // Smooth voice envelope follower for -8dB (0.40x) BGM Auto-Ducking
    let mut env = 0.0f32;
    let attack = 1.0 / (0.12 * sr as f32);
    let release = 1.0 / (0.35 * sr as f32);
    let mut master = Vec::with_capacity(total * 2);

    for i in 0..total {
        let v_lvl = vox_l[i].abs().max(vox_r[i].abs());
        if v_lvl > env {
            env = (env + attack * (v_lvl - env) * 4.0).min(1.0);
        } else {
            env = (env - release * (env - v_lvl) * 2.0).max(0.0);
        }
        let duck = if env > 0.02 { 0.40 } else { 1.0 - (env / 0.02) * 0.60 };
        let l = (bgm_l[i] * duck + vox_l[i] + sfx_l[i]).tanh();
        let r = (bgm_r[i] * duck + vox_r[i] + sfx_r[i]).tanh();
        master.push((l * 31_000.0) as i16);
        master.push((r * 31_000.0) as i16);
    }

    write_wav_16bit(out_path, sr, 2, &master)
}

fn decode_wav_pcm16(bytes: &[u8]) -> Option<(u32, u16, Vec<i16>)> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let mut off = 12usize;
    let mut sr = 22_050u32;
    let mut ch = 1u16;
    let mut bits = 16u16;
    while off + 8 <= bytes.len() {
        let tag = &bytes[off..off + 4];
        let sz = u32::from_le_bytes(bytes[off + 4..off + 8].try_into().ok()?) as usize;
        let ds = off + 8;
        let de = (ds + sz).min(bytes.len());
        if tag == b"fmt " && de - ds >= 16 {
            ch = u16::from_le_bytes(bytes[ds + 2..ds + 4].try_into().ok()?);
            sr = u32::from_le_bytes(bytes[ds + 4..ds + 8].try_into().ok()?);
            bits = u16::from_le_bytes(bytes[ds + 14..ds + 16].try_into().ok()?);
        } else if tag == b"data" && bits == 16 {
            let mut out = Vec::with_capacity((de - ds) / 2);
            for c in bytes[ds..de].chunks_exact(2) {
                out.push(i16::from_le_bytes([c[0], c[1]]));
            }
            return Some((sr, ch, out));
        }
        off = de + (sz % 2);
    }
    None
}
