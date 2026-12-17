use crate::{Animated, Easing, Keyframe, Keyframes, LipSyncTrack, Transform, Viseme, VisemeCue};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

/// Reusable Disney-12-Principles procedural acting presets for 2D/2.5D characters.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ActionPreset {
    /// Subtle breathing + slight head/body sway.
    IdleBreathe,
    /// Rhythmic walk bob with squash-and-stretch footfalls.
    WalkCycle,
    /// Forward-leaning high-speed dash with stretch & landing settle.
    RunDash,
    /// Anticipation crouch -> explosive vertical stretch -> apex -> squash landing.
    JumpLand,
    /// Wind-up anticipation -> snappy forward slash -> follow-through recoil.
    SwordSlash,
    /// Rising hover + pulsing energy scale + rhythmic casting tilt.
    CastSpell,
    /// Expressive rhythmic speaking nods and emphatic beats.
    TalkGesture,
    /// Sudden backward recoil with squash-and-stretch recovery.
    ShockRecoil,
}

impl ActionPreset {
    /// Infers an acting preset from natural-language action tags (Chinese or English).
    pub fn from_hint(hint: &str) -> Self {
        let h = hint.to_lowercase();
        if h.contains("slash") || h.contains("sword") || h.contains("duel") || h.contains("剑") || h.contains("斩") || h.contains("决斗") {
            Self::SwordSlash
        } else if h.contains("cast") || h.contains("magic") || h.contains("spell") || h.contains("施法") || h.contains("法术") || h.contains("魔法") {
            Self::CastSpell
        } else if h.contains("jump") || h.contains("leap") || h.contains("跳") || h.contains("跃") || h.contains("飞") {
            Self::JumpLand
        } else if h.contains("run") || h.contains("dash") || h.contains("rush") || h.contains("跑") || h.contains("冲") || h.contains("追") {
            Self::RunDash
        } else if h.contains("walk") || h.contains("march") || h.contains("stroll") || h.contains("走") || h.contains("迈步") || h.contains("行") {
            Self::WalkCycle
        } else if h.contains("shock") || h.contains("hit") || h.contains("recoil") || h.contains("惊") || h.contains("退") || h.contains("伤") {
            Self::ShockRecoil
        } else if h.contains("talk") || h.contains("speak") || h.contains("say") || h.contains("说") || h.contains("唱") || h.contains("念") {
            Self::TalkGesture
        } else {
            Self::IdleBreathe
        }
    }
}

/// Generates a rich keyframed `Transform` embodying Disney's 12 principles
/// (anticipation, squash & stretch, overshoot, follow-through) over `duration` seconds.
pub fn build_acting_transform(
    preset: ActionPreset,
    start_pos: [f32; 2],
    end_pos: [f32; 2],
    base_scale: [f32; 2],
    z_depth: f32,
    duration: f32,
) -> Transform {
    let dur = duration.max(0.2);
    let sx = base_scale[0];
    let sy = base_scale[1];
    let dir = if end_pos[0] >= start_pos[0] { 1.0f32 } else { -1.0f32 };

    let mut pos_kfs: Vec<Keyframe<[f32; 2]>> = Vec::new();
    let mut scale_kfs: Vec<Keyframe<[f32; 2]>> = Vec::new();
    let mut rot_kfs: Vec<Keyframe<f32>> = Vec::new();

    match preset {
        ActionPreset::IdleBreathe => {
            let steps = ((dur * 2.0).round() as usize).max(2);
            for i in 0..=steps {
                let u = i as f32 / steps as f32;
                let tm = u * dur;
                let p = [
                    start_pos[0] + (end_pos[0] - start_pos[0]) * u,
                    start_pos[1] + (end_pos[1] - start_pos[1]) * u,
                ];
                let breath = (u * std::f32::consts::TAU * (dur * 0.45).max(1.0)).sin();
                pos_kfs.push(kf(tm, p, Easing::EaseInOut));
                scale_kfs.push(kf(tm, [sx * (1.0 - breath * 0.022), sy * (1.0 + breath * 0.028)], Easing::EaseInOut));
                rot_kfs.push(kf(tm, breath * 1.4, Easing::EaseInOut));
            }
        }
        ActionPreset::WalkCycle => {
            let steps = ((dur * 4.5).round() as usize).max(4);
            for i in 0..=steps {
                let u = i as f32 / steps as f32;
                let tm = u * dur;
                let lift = if i % 2 == 1 { -14.0 } else { 0.0 };
                let squash = if i % 2 == 1 { -0.055 } else { 0.045 };
                let lean = dir * (3.5 + if i % 2 == 1 { 2.0 } else { -1.0 });
                pos_kfs.push(kf(
                    tm,
                    [
                        start_pos[0] + (end_pos[0] - start_pos[0]) * u,
                        start_pos[1] + (end_pos[1] - start_pos[1]) * u + lift,
                    ],
                    Easing::EaseInOut,
                ));
                scale_kfs.push(kf(tm, [sx * (1.0 + squash), sy * (1.0 - squash)], Easing::EaseInOut));
                rot_kfs.push(kf(tm, lean, Easing::EaseInOut));
            }
        }
        ActionPreset::RunDash => {
            // Anticipation crouch -> high-speed horizontal stretch -> overshoot brake -> settle
            pos_kfs.push(kf(0.0, start_pos, Easing::EaseIn));
            pos_kfs.push(kf(dur * 0.14, [start_pos[0] - dir * 24.0, start_pos[1] + 8.0], Easing::EaseOut));
            pos_kfs.push(kf(dur * 0.78, [end_pos[0] + dir * 26.0, end_pos[1] - 12.0], Easing::EaseOut));
            pos_kfs.push(kf(dur, end_pos, Easing::EaseInOut));

            scale_kfs.push(kf(0.0, [sx, sy], Easing::EaseIn));
            scale_kfs.push(kf(dur * 0.14, [sx * 1.14, sy * 0.86], Easing::EaseOut));
            scale_kfs.push(kf(dur * 0.45, [sx * 1.18, sy * 0.88], Easing::Linear));
            scale_kfs.push(kf(dur * 0.82, [sx * 0.90, sy * 1.12], Easing::EaseOut));
            scale_kfs.push(kf(dur, [sx, sy], Easing::EaseInOut));

            rot_kfs.push(kf(0.0, 0.0, Easing::EaseIn));
            rot_kfs.push(kf(dur * 0.14, -dir * 10.0, Easing::EaseOut));
            rot_kfs.push(kf(dur * 0.55, dir * 16.0, Easing::EaseInOut));
            rot_kfs.push(kf(dur * 0.85, -dir * 5.0, Easing::EaseOut));
            rot_kfs.push(kf(dur, 0.0, Easing::EaseInOut));
        }
        ActionPreset::JumpLand => {
            let mid_x = (start_pos[0] + end_pos[0]) * 0.5;
            let apex_y = start_pos[1].min(end_pos[1]) - 135.0;
            pos_kfs.push(kf(0.0, start_pos, Easing::EaseIn));
            pos_kfs.push(kf(dur * 0.16, [start_pos[0], start_pos[1] + 12.0], Easing::EaseOut));
            pos_kfs.push(kf(dur * 0.50, [mid_x, apex_y], Easing::EaseInOut));
            pos_kfs.push(kf(dur * 0.84, [end_pos[0], end_pos[1] + 14.0], Easing::EaseOut));
            pos_kfs.push(kf(dur, end_pos, Easing::EaseInOut));

            scale_kfs.push(kf(0.0, [sx, sy], Easing::EaseIn));
            scale_kfs.push(kf(dur * 0.16, [sx * 1.22, sy * 0.78], Easing::EaseOut)); // crouch squash
            scale_kfs.push(kf(dur * 0.34, [sx * 0.84, sy * 1.24], Easing::EaseOut)); // takeoff stretch
            scale_kfs.push(kf(dur * 0.52, [sx * 1.04, sy * 0.96], Easing::EaseInOut)); // apex float
            scale_kfs.push(kf(dur * 0.84, [sx * 1.24, sy * 0.76], Easing::EaseOut)); // impact squash
            scale_kfs.push(kf(dur, [sx, sy], Easing::EaseInOut));

            rot_kfs.push(kf(0.0, 0.0, Easing::EaseIn));
            rot_kfs.push(kf(dur * 0.35, dir * 11.0, Easing::EaseOut));
            rot_kfs.push(kf(dur * 0.75, -dir * 7.0, Easing::EaseIn));
            rot_kfs.push(kf(dur, 0.0, Easing::EaseOut));
        }
        ActionPreset::SwordSlash => {
            // Wind-up back -> explosive lunge -> snappy follow-through
            pos_kfs.push(kf(0.0, start_pos, Easing::EaseIn));
            pos_kfs.push(kf(dur * 0.25, [start_pos[0] - dir * 38.0, start_pos[1] + 6.0], Easing::EaseInOut));
            pos_kfs.push(kf(dur * 0.44, [end_pos[0] + dir * 48.0, end_pos[1] - 18.0], Easing::EaseOut));
            pos_kfs.push(kf(dur * 0.72, [end_pos[0] + dir * 18.0, end_pos[1]], Easing::EaseInOut));
            pos_kfs.push(kf(dur, end_pos, Easing::EaseOut));

            scale_kfs.push(kf(0.0, [sx, sy], Easing::EaseIn));
            scale_kfs.push(kf(dur * 0.25, [sx * 0.90, sy * 1.10], Easing::EaseInOut));
            scale_kfs.push(kf(dur * 0.42, [sx * 1.24, sy * 0.84], Easing::EaseOut));
            scale_kfs.push(kf(dur * 0.70, [sx * 0.96, sy * 1.04], Easing::EaseInOut));
            scale_kfs.push(kf(dur, [sx, sy], Easing::EaseOut));

            rot_kfs.push(kf(0.0, 0.0, Easing::EaseIn));
            rot_kfs.push(kf(dur * 0.25, -dir * 18.0, Easing::EaseInOut));
            rot_kfs.push(kf(dur * 0.44, dir * 22.0, Easing::EaseOut));
            rot_kfs.push(kf(dur * 0.75, dir * 6.0, Easing::EaseInOut));
            rot_kfs.push(kf(dur, 0.0, Easing::EaseOut));
        }
        ActionPreset::CastSpell => {
            let steps = ((dur * 3.0).round() as usize).max(4);
            for i in 0..=steps {
                let u = i as f32 / steps as f32;
                let tm = u * dur;
                let hover = -(u * std::f32::consts::PI).sin() * 34.0;
                let pulse = (u * std::f32::consts::TAU * 2.5).sin() * 0.06;
                pos_kfs.push(kf(
                    tm,
                    [
                        start_pos[0] + (end_pos[0] - start_pos[0]) * u,
                        start_pos[1] + (end_pos[1] - start_pos[1]) * u + hover,
                    ],
                    Easing::EaseInOut,
                ));
                scale_kfs.push(kf(tm, [sx * (1.0 - pulse), sy * (1.0 + pulse * 1.2)], Easing::EaseInOut));
                rot_kfs.push(kf(tm, (u * std::f32::consts::TAU).sin() * 5.0, Easing::EaseInOut));
            }
        }
        ActionPreset::TalkGesture => {
            let beats = ((dur * 3.5).round() as usize).max(4);
            for i in 0..=beats {
                let u = i as f32 / beats as f32;
                let tm = u * dur;
                let nod = if i % 2 == 1 { -5.0 } else { 0.0 };
                let emph = if i % 3 == 1 { 0.045 } else { -0.02 };
                pos_kfs.push(kf(
                    tm,
                    [
                        start_pos[0] + (end_pos[0] - start_pos[0]) * u,
                        start_pos[1] + (end_pos[1] - start_pos[1]) * u + nod,
                    ],
                    Easing::EaseInOut,
                ));
                scale_kfs.push(kf(tm, [sx * (1.0 - emph), sy * (1.0 + emph)], Easing::EaseInOut));
                rot_kfs.push(kf(tm, if i % 2 == 1 { dir * 3.2 } else { -dir * 1.8 }, Easing::EaseInOut));
            }
        }
        ActionPreset::ShockRecoil => {
            pos_kfs.push(kf(0.0, start_pos, Easing::EaseOut));
            pos_kfs.push(kf(dur * 0.18, [start_pos[0] - dir * 42.0, start_pos[1] - 24.0], Easing::EaseOut));
            pos_kfs.push(kf(dur * 0.55, [end_pos[0] - dir * 12.0, end_pos[1] + 6.0], Easing::EaseInOut));
            pos_kfs.push(kf(dur, end_pos, Easing::EaseOut));

            scale_kfs.push(kf(0.0, [sx, sy], Easing::EaseOut));
            scale_kfs.push(kf(dur * 0.16, [sx * 0.82, sy * 1.22], Easing::EaseOut));
            scale_kfs.push(kf(dur * 0.45, [sx * 1.12, sy * 0.88], Easing::EaseInOut));
            scale_kfs.push(kf(dur, [sx, sy], Easing::EaseOut));

            rot_kfs.push(kf(0.0, 0.0, Easing::EaseOut));
            rot_kfs.push(kf(dur * 0.18, -dir * 16.0, Easing::EaseOut));
            rot_kfs.push(kf(dur * 0.60, dir * 4.0, Easing::EaseInOut));
            rot_kfs.push(kf(dur, 0.0, Easing::EaseOut));
        }
    }

    Transform {
        position: Animated::Keyframes(Keyframes { keyframes: pos_kfs }),
        scale: Animated::Keyframes(Keyframes { keyframes: scale_kfs }),
        rotation: Animated::Keyframes(Keyframes { keyframes: rot_kfs }),
        opacity: Animated::Static(1.0),
        z: Animated::Static(z_depth),
        rotation_x: Animated::Static(0.0),
        rotation_y: Animated::Static(0.0),
    }
}

fn kf<T>(time: f32, value: T, easing: Easing) -> Keyframe<T> {
    Keyframe {
        time,
        value,
        easing,
    }
}

/// Result of audio-driven lip-sync analysis from a WAV file.
#[derive(Debug, Clone)]
pub struct LipSyncAnalysis {
    pub track: LipSyncTrack,
    /// Normalized `0.0..=1.0` mouth openness keyframes suitable for `SymbolInstance.frame_time`.
    pub frame_time_curve: Animated<f32>,
    pub duration: f32,
}

/// Analyzes a 16-bit PCM WAV file and generates both a `LipSyncTrack` (`VisemeCue`s)
/// and a normalized `frame_time` animation curve for Flash-style `SingleFrame` mouth MovieClips.
pub fn analyze_wav_lipsync(wav_path: &Path, fps: f32) -> Result<LipSyncAnalysis, std::io::Error> {
    let bytes = fs::read(wav_path)?;
    let (sample_rate, channels, samples) = parse_pcm16_wav(&bytes).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "unsupported or malformed PCM16 WAV file",
        )
    })?;
    Ok(analyze_pcm16_lipsync(&samples, sample_rate, channels, fps))
}

/// Analyzes interleaved 16-bit PCM samples into viseme cues and mouth openness keyframes.
pub fn analyze_pcm16_lipsync(
    samples: &[i16],
    sample_rate: u32,
    channels: u16,
    fps: f32,
) -> LipSyncAnalysis {
    let ch = (channels as usize).max(1);
    let sr = sample_rate.max(8000) as f32;
    let total_frames = samples.len() / ch;
    let duration = total_frames as f32 / sr;
    let step_fps = fps.clamp(8.0, 60.0);
    let window = ((sr / step_fps).round() as usize).max(1);

    let mut energies: Vec<f32> = Vec::new();
    let mut max_rms = 0.001f32;
    let mut pos = 0usize;
    while pos < total_frames {
        let end = (pos + window).min(total_frames);
        let mut sum_sq = 0.0f64;
        let mut cnt = 0usize;
        for f in pos..end {
            let s = samples[f * ch] as f64 / 32768.0;
            sum_sq += s * s;
            cnt += 1;
        }
        let rms = if cnt > 0 { (sum_sq / cnt as f64).sqrt() as f32 } else { 0.0 };
        if rms > max_rms {
            max_rms = rms;
        }
        energies.push(rms);
        pos += window;
    }

    let mut cues = Vec::new();
    let mut kfs = Vec::new();
    let mut last_viseme = Viseme::Rest;

    for (i, &rms) in energies.iter().enumerate() {
        let tm = i as f32 / step_fps;
        let norm = (rms / max_rms).clamp(0.0, 1.0);
        let (viseme, open) = if norm < 0.12 {
            (Viseme::Rest, 0.0)
        } else if norm < 0.30 {
            (Viseme::M, 0.25)
        } else if norm < 0.55 {
            (Viseme::E, 0.55)
        } else if norm < 0.78 {
            (Viseme::O, 0.80)
        } else {
            (Viseme::A, 1.0)
        };
        if i == 0 || viseme != last_viseme {
            cues.push(VisemeCue { time: tm, viseme });
            kfs.push(Keyframe {
                time: tm,
                value: open,
                easing: Easing::Step,
            });
            last_viseme = viseme;
        }
    }
    if kfs.is_empty() {
        kfs.push(Keyframe::new(0.0, 0.0));
    }

    LipSyncAnalysis {
        track: LipSyncTrack {
            cues,
            mouth_assets: Default::default(),
        },
        frame_time_curve: Animated::Keyframes(Keyframes { keyframes: kfs }),
        duration,
    }
}

fn parse_pcm16_wav(bytes: &[u8]) -> Option<(u32, u16, Vec<i16>)> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let mut offset = 12usize;
    let mut sample_rate = 22050u32;
    let mut channels = 1u16;
    let mut bits_per_sample = 16u16;

    while offset + 8 <= bytes.len() {
        let id = &bytes[offset..offset + 4];
        let size = u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().ok()?) as usize;
        let data_start = offset + 8;
        let data_end = (data_start + size).min(bytes.len());
        if id == b"fmt " && data_end - data_start >= 16 {
            channels = u16::from_le_bytes(bytes[data_start + 2..data_start + 4].try_into().ok()?);
            sample_rate = u32::from_le_bytes(bytes[data_start + 4..data_start + 8].try_into().ok()?);
            bits_per_sample = u16::from_le_bytes(bytes[data_start + 14..data_start + 16].try_into().ok()?);
        } else if id == b"data" && bits_per_sample == 16 {
            let payload = &bytes[data_start..data_end];
            let mut out = Vec::with_capacity(payload.len() / 2);
            for chunk in payload.chunks_exact(2) {
                out.push(i16::from_le_bytes([chunk[0], chunk[1]]));
            }
            return Some((sample_rate, channels, out));
        }
        offset = data_end + (size % 2);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acting_preset_generates_squash_and_stretch_keyframes() {
        let tr = build_acting_transform(
            ActionPreset::JumpLand,
            [200.0, 500.0],
            [600.0, 500.0],
            [1.0, 1.0],
            0.0,
            2.0,
        );
        let apex = tr.position.sample(1.0).unwrap();
        assert!(apex[1] < 400.0, "expected jump apex above ground, got {}", apex[1]);
        let crouch = tr.scale.sample(0.32).unwrap();
        assert!(crouch[0] > 1.1 && crouch[1] < 0.9, "expected crouch squash, got {:?}", crouch);
    }

    #[test]
    fn audio_lipsync_extracts_visemes_from_speech_envelope() {
        // 0.25s silence + 0.5s loud tone + 0.25s silence at 8000 Hz
        let mut samples = vec![0i16; 8000];
        for i in 2000..6000 {
            let s = ((i as f32 * 0.25).sin() * 24000.0) as i16;
            samples[i] = s;
        }
        let res = analyze_pcm16_lipsync(&samples, 8000, 1, 20.0);
        assert!(res.track.cues.len() >= 3);
        assert_eq!(res.track.viseme_at(0.05), Viseme::Rest);
        assert_eq!(res.track.viseme_at(0.50), Viseme::A);
        assert_eq!(res.track.viseme_at(0.95), Viseme::Rest);
    }
}
