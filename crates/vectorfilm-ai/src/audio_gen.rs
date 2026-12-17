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

/// Synthesizes spoken dialogue WAV using Windows native `System.Speech.Synthesis` (offline, zero API keys).
/// Returns the exact WAV duration in seconds if synthesis succeeded.
pub fn synthesize_tts_wav(text: &str, out_path: &Path) -> Result<Option<f32>, AiError> {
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
    let abs_out = out_path
        .canonicalize()
        .unwrap_or_else(|_| out_path.to_path_buf());
    let path_str = abs_out.to_string_lossy().replace('\'', "''");

    let ps_script = format!(
        "Add-Type -AssemblyName System.Speech; $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; $s.Rate = 0; $s.SetOutputToWaveFile('{path_str}'); $s.Speak('{clean_text}'); $s.Dispose()"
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

/// Generates ambient BGM + spoken TTS dialogue tracks for a compiled screenplay `Project`,
/// returning the list of generated WAV filenames.
pub fn attach_story_audio(
    screenplay: &Screenplay,
    project: &mut Project,
    audio_dir: &Path,
    audio_prefix: &str,
) -> Result<Vec<String>, AiError> {
    fs::create_dir_all(audio_dir)?;
    let mut generated = Vec::new();

    // 1. Ambient fairy-tale BGM track spanning full project duration
    let bgm_name = "story_bgm.wav".to_string();
    let bgm_path = audio_dir.join(&bgm_name);
    synthesize_ambient_bgm_wav(project.duration, &bgm_path)?;
    generated.push(bgm_name.clone());
    project.audio.push(AudioTrack {
        id: "bgm_main".to_string(),
        source: format!("{audio_prefix}/{bgm_name}"),
        start: 0.0,
        volume: 0.28,
        kind: "bgm".to_string(),
    });

    // 2. Spoken TTS voice clips for every timed dialogue cue across all shots
    for (s_idx, sb) in screenplay.shots.iter().enumerate() {
        let Some(shot) = project.shots.get(s_idx) else {
            continue;
        };
        for (c_idx, cue) in sb.dialogue.iter().enumerate() {
            let wav_name = format!("voice_{}_{}.wav", sb.id, c_idx);
            let wav_path = audio_dir.join(&wav_name);
            if let Ok(Some(_dur)) = synthesize_tts_wav(&cue.text, &wav_path) {
                generated.push(wav_name.clone());
                project.audio.push(AudioTrack {
                    id: format!("voice_{}_{}", sb.id, c_idx),
                    source: format!("{audio_prefix}/{wav_name}"),
                    start: shot.start + cue.from.max(0.0),
                    volume: 1.0,
                    kind: "voice".to_string(),
                });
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
}
