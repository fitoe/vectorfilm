//! Real-time Live2D-style face capture & voice stream driver plugin for VectorFilm.
//!
//! Converts webcam / ARKit blendshape telemetry + live microphone RMS energy into
//! smoothed `DataBinding` / `StateMachine` parameters with secondary spring physics
//! for hair, ears, and clothing sway at 60fps.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Incoming face-tracking + audio telemetry frame (normalized ranges).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FaceTelemetry {
    /// Head yaw in degrees (-35..35)
    pub head_yaw: f32,
    /// Head pitch in degrees (-25..25)
    pub head_pitch: f32,
    /// Head roll in degrees (-25..25)
    pub head_roll: f32,
    /// Left/right eye blink (0 = open, 1 = closed)
    pub eye_blink_l: f32,
    pub eye_blink_r: f32,
    /// Eye gaze (-1..1)
    pub gaze_x: f32,
    pub gaze_y: f32,
    /// Visual mouth open (0..1)
    pub mouth_open: f32,
    /// Smile intensity (0..1)
    pub mouth_smile: f32,
    /// Optional live microphone RMS amplitude (0..1)
    pub audio_rms: f32,
}

/// Output rig parameter frame ready to bind to VectorFilm StateMachine / DataBinding.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AvatarRigFrame {
    pub head_yaw: f32,
    pub head_pitch: f32,
    pub head_roll: f32,
    pub eye_open_l: f32,
    pub eye_open_r: f32,
    pub gaze_x: f32,
    pub gaze_y: f32,
    pub mouth_open: f32,
    pub mouth_smile: f32,
    pub hair_sway_x: f32,
    pub hair_sway_y: f32,
}

impl AvatarRigFrame {
    /// Flattens the rig frame into a `DataBinding` / `StateMachine` numeric variable map.
    pub fn to_binding_map(&self) -> HashMap<String, f32> {
        let mut m = HashMap::new();
        m.insert("param_head_yaw".into(), self.head_yaw);
        m.insert("param_head_pitch".into(), self.head_pitch);
        m.insert("param_head_roll".into(), self.head_roll);
        m.insert("param_eye_open_l".into(), self.eye_open_l);
        m.insert("param_eye_open_r".into(), self.eye_open_r);
        m.insert("param_gaze_x".into(), self.gaze_x);
        m.insert("param_gaze_y".into(), self.gaze_y);
        m.insert("param_mouth_open".into(), self.mouth_open);
        m.insert("param_mouth_smile".into(), self.mouth_smile);
        m.insert("param_hair_sway_x".into(), self.hair_sway_x);
        m.insert("param_hair_sway_y".into(), self.hair_sway_y);
        m
    }
}

/// Stateful 60fps avatar driver with exponential smoothing and secondary spring physics.
#[derive(Debug, Clone)]
pub struct AvatarDriver {
    pub smoothing: f32,
    pub spring_stiffness: f32,
    pub spring_damping: f32,
    current: AvatarRigFrame,
    hair_vel_x: f32,
    hair_vel_y: f32,
}

impl Default for AvatarDriver {
    fn default() -> Self {
        Self {
            smoothing: 0.35,
            spring_stiffness: 120.0,
            spring_damping: 14.0,
            current: AvatarRigFrame {
                eye_open_l: 1.0,
                eye_open_r: 1.0,
                ..Default::default()
            },
            hair_vel_x: 0.0,
            hair_vel_y: 0.0,
        }
    }
}

impl AvatarDriver {
    pub fn step(&mut self, input: &FaceTelemetry, dt: f32) -> AvatarRigFrame {
        let dt = dt.clamp(1.0 / 240.0, 0.1);
        let alpha = self.smoothing.clamp(0.05, 1.0);
        let lerp = |a: f32, b: f32| a + (b - a) * alpha;

        let target_yaw = input.head_yaw.clamp(-35.0, 35.0);
        let target_pitch = input.head_pitch.clamp(-25.0, 25.0);
        let target_roll = input.head_roll.clamp(-25.0, 25.0);
        let target_eye_l = (1.0 - input.eye_blink_l).clamp(0.0, 1.0);
        let target_eye_r = (1.0 - input.eye_blink_r).clamp(0.0, 1.0);
        // Voice RMS boosts mouth opening seamlessly when speaking
        let target_mouth = input.mouth_open.max((input.audio_rms * 1.4).min(1.0)).clamp(0.0, 1.0);

        let prev_yaw = self.current.head_yaw;
        let prev_pitch = self.current.head_pitch;

        self.current.head_yaw = lerp(self.current.head_yaw, target_yaw);
        self.current.head_pitch = lerp(self.current.head_pitch, target_pitch);
        self.current.head_roll = lerp(self.current.head_roll, target_roll);
        self.current.eye_open_l = lerp(self.current.eye_open_l, target_eye_l);
        self.current.eye_open_r = lerp(self.current.eye_open_r, target_eye_r);
        self.current.gaze_x = lerp(self.current.gaze_x, input.gaze_x.clamp(-1.0, 1.0));
        self.current.gaze_y = lerp(self.current.gaze_y, input.gaze_y.clamp(-1.0, 1.0));
        self.current.mouth_open = lerp(self.current.mouth_open, target_mouth);
        self.current.mouth_smile = lerp(self.current.mouth_smile, input.mouth_smile.clamp(0.0, 1.0));

        // Secondary spring physics for hair/ribbon inertia driven by head acceleration
        let head_impulse_x = -(self.current.head_yaw - prev_yaw) * 0.45;
        let head_impulse_y = -(self.current.head_pitch - prev_pitch) * 0.45;
        let acc_x = -self.spring_stiffness * self.current.hair_sway_x
            - self.spring_damping * self.hair_vel_x
            + head_impulse_x * 60.0;
        let acc_y = -self.spring_stiffness * self.current.hair_sway_y
            - self.spring_damping * self.hair_vel_y
            + head_impulse_y * 60.0;

        self.hair_vel_x += acc_x * dt;
        self.hair_vel_y += acc_y * dt;
        self.current.hair_sway_x = (self.current.hair_sway_x + self.hair_vel_x * dt).clamp(-20.0, 20.0);
        self.current.hair_sway_y = (self.current.hair_sway_y + self.hair_vel_y * dt).clamp(-20.0, 20.0);

        self.current.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live2d_driver_smooths_head_voice_lipsync_and_hair_inertia() {
        let mut driver = AvatarDriver::default();
        let telemetry = FaceTelemetry {
            head_yaw: 24.0,
            head_pitch: -8.0,
            eye_blink_l: 0.9,
            audio_rms: 0.65,
            ..Default::default()
        };
        let mut frame = AvatarRigFrame::default();
        for _ in 0..10 {
            frame = driver.step(&telemetry, 1.0 / 60.0);
        }
        assert!(frame.head_yaw > 18.0);
        assert!(frame.eye_open_l < 0.25);
        assert!(frame.mouth_open > 0.7);
        assert!(frame.hair_sway_x.abs() > 0.01);
        let bindings = frame.to_binding_map();
        assert!(bindings.contains_key("param_hair_sway_x"));
    }
}
