//! VF-Rig3D v2 — Native Dual-Engine 2.5D Parametric Vector Art Mesh, Cel-Shading, Spring-Physics & Socket Runtime
//! (`crates/vectorfilm-core/src/rig3d.rs`)
//!
//! Mirrors `framework/rig3d/parametric-3d-rig.mjs` and `runtime/vectorfilm-player.js` 1-to-1 so `.json`
//! WebGPU/resvg renders and `.vf` (`VF02`) H5 Canvas playback achieve pixel-identical 60fps 2.5D output
//! while storing the character art rig ONCE in `project.symbols[].rig3d`!

use crate::vector::{BezierPath, EvaluatedStroke, EvaluatedVectorFill, EvaluatedVectorShape};
use crate::BlendMode;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

const DEG: f32 = std::f32::consts::PI / 180.0;
const KAPPA: f32 = 0.552_284_8;

#[derive(Debug, Clone)]
pub struct EvaluatedRig3DPart {
    pub id: String,
    pub shape: EvaluatedVectorShape,
    pub z: f32,
    pub opacity: f32,
    pub blend_mode: BlendMode,
}

#[derive(Debug, Clone, Copy)]
pub struct Rig3DSocket2D {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub rot: f32,
    pub s: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Rig3DColors {
    pub skin: [u8; 4],
    #[serde(rename = "skinShade")]
    pub skin_shade: [u8; 4],
    pub blush: [u8; 4],
    pub hair: [u8; 4],
    #[serde(rename = "hairHi")]
    pub hair_hi: Option<[u8; 4]>,
    pub eye: [u8; 4],
    pub lip: [u8; 4],
    pub primary: [u8; 4],
    #[serde(rename = "primaryDark")]
    pub primary_dark: [u8; 4],
    pub secondary: [u8; 4],
    #[serde(rename = "secDark")]
    pub sec_dark: [u8; 4],
    pub cape: [u8; 4],
    #[serde(rename = "capeDark")]
    pub cape_dark: Option<[u8; 4]>,
    pub boot: [u8; 4],
}

impl Default for Rig3DColors {
    fn default() -> Self {
        Self {
            skin: [255, 245, 238, 255],
            skin_shade: [232, 206, 196, 255],
            blush: [242, 132, 146, 115],
            hair: [30, 32, 46, 255],
            hair_hi: Some([86, 96, 142, 135]),
            eye: [58, 42, 62, 255],
            lip: [204, 48, 72, 255],
            primary: [158, 42, 64, 255],
            primary_dark: [98, 22, 38, 255],
            secondary: [238, 198, 98, 255],
            sec_dark: [182, 138, 48, 255],
            cape: [128, 28, 46, 255],
            cape_dark: Some([78, 14, 28, 255]),
            boot: [68, 36, 42, 255],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Rig3DSpec {
    #[serde(rename = "hipY")]
    pub hip_y: f32,
    #[serde(rename = "spineLen")]
    pub spine_len: f32,
    #[serde(rename = "neckLen")]
    pub neck_len: f32,
    #[serde(rename = "headRx")]
    pub head_rx: f32,
    #[serde(rename = "headRy")]
    pub head_ry: f32,
    #[serde(rename = "headRz")]
    pub head_rz: f32,
    #[serde(rename = "shoulderW")]
    pub shoulder_w: f32,
    #[serde(rename = "upperArmLen")]
    pub upper_arm_len: f32,
    #[serde(rename = "foreArmLen")]
    pub fore_arm_len: f32,
    #[serde(rename = "hipW")]
    pub hip_w: f32,
    #[serde(rename = "thighLen")]
    pub thigh_len: f32,
    #[serde(rename = "shinLen")]
    pub shin_len: f32,
    #[serde(rename = "waistR")]
    pub waist_r: [f32; 2],
    #[serde(rename = "chestR")]
    pub chest_r: [f32; 2],
    #[serde(rename = "skirtHemY")]
    pub skirt_hem_y: f32,
    #[serde(rename = "skirtR")]
    pub skirt_r: [f32; 2],
    #[serde(rename = "hasGown")]
    pub has_gown: bool,
    #[serde(rename = "hasCloak")]
    pub has_cloak: bool,
    #[serde(rename = "collarStyle")]
    pub collar_style: String,
    pub headgear: String,
    #[serde(rename = "hairStyle")]
    pub hair_style: String,
    pub beard: String,
    #[serde(rename = "hasGlasses")]
    pub has_glasses: bool,
    #[serde(rename = "faceShape")]
    pub face_shape: String,
    pub colors: Rig3DColors,
}

impl Default for Rig3DSpec {
    fn default() -> Self {
        Self {
            hip_y: 112.0,
            spine_len: 68.0,
            neck_len: 16.0,
            head_rx: 25.0,
            head_ry: 28.0,
            head_rz: 25.0,
            shoulder_w: 21.0,
            upper_arm_len: 34.0,
            fore_arm_len: 31.0,
            hip_w: 13.0,
            thigh_len: 52.0,
            shin_len: 52.0,
            waist_r: [15.0, 12.0],
            chest_r: [17.0, 13.0],
            skirt_hem_y: -108.0,
            skirt_r: [54.0, 44.0],
            has_gown: true,
            has_cloak: true,
            collar_style: "sweetheart".to_string(),
            headgear: "ribbon_bow".to_string(),
            hair_style: "bob_locks".to_string(),
            beard: "none".to_string(),
            has_glasses: false,
            face_shape: "auto".to_string(),
            colors: Rig3DColors::default(),
        }
    }
}

#[derive(Debug, Clone)]
struct PoseState {
    t: f32,
    easing: String,
    pos: [f32; 3],
    pelvis_rot: [f32; 3],
    spine_rot: [f32; 3],
    head_rot: [f32; 3],
    arm_l_sh: [f32; 3],
    arm_l_el: f32,
    arm_r_sh: [f32; 3],
    arm_r_el: f32,
    leg_l_hp: [f32; 3],
    leg_l_kn: f32,
    leg_r_hp: [f32; 3],
    leg_r_kn: f32,
    gaze: [f32; 2],
    blink: f32,
    brow_lift: f32,
    eye_squint: f32,
    eye_wide: f32,
    mouth_open: f32,
    mouth_spread: f32,
    brow_mood: String,
    hand_l_pose: String,
    hand_r_pose: String,
}

fn add3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}
fn norm3(a: [f32; 3]) -> [f32; 3] {
    let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    if l > 1e-6 {
        [a[0] / l, a[1] / l, a[2] / l]
    } else {
        [0.0, 0.0, 1.0]
    }
}
fn norm2(v: [f32; 2], fb: [f32; 2]) -> [f32; 2] {
    let l = v[0].hypot(v[1]);
    if l > 1e-4 {
        [v[0] / l, v[1] / l]
    } else {
        fb
    }
}

type Mat3 = [[f32; 3]; 3];

fn mul_mat3(a: Mat3, b: Mat3) -> Mat3 {
    let mut out = [[0.0_f32; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            out[i][j] = a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j];
        }
    }
    out
}

fn rot_mat3(pitch_deg: f32, yaw_deg: f32, roll_deg: f32) -> Mat3 {
    let (sx, cx) = (pitch_deg * DEG).sin_cos();
    let (sy, cy) = (yaw_deg * DEG).sin_cos();
    let (sz, cz) = (roll_deg * DEG).sin_cos();
    let rx = [[1.0, 0.0, 0.0], [0.0, cx, -sx], [0.0, sx, cx]];
    let ry = [[cy, 0.0, sy], [0.0, 1.0, 0.0], [-sy, 0.0, cy]];
    let rz = [[cz, -sz, 0.0], [sz, cz, 0.0], [0.0, 0.0, 1.0]];
    mul_mat3(rz, mul_mat3(ry, rx))
}

fn xf_vec3(m: Mat3, v: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

#[derive(Clone, Copy)]
struct ProjPt {
    x: f32,
    y: f32,
    z: f32,
    s: f32,
}

struct Camera3D {
    fov: f32,
    rcam: Mat3,
    target: [f32; 3],
}

impl Camera3D {
    fn new(fov: f32, orbit_yaw: f32, orbit_pitch: f32, target: [f32; 3]) -> Self {
        let rcam = mul_mat3(rot_mat3(-orbit_pitch, 0.0, 0.0), rot_mat3(0.0, -orbit_yaw, 0.0));
        Self { fov, rcam, target }
    }
    fn transform_point(&self, p3: [f32; 3]) -> [f32; 3] {
        add3(xf_vec3(self.rcam, sub3(p3, self.target)), self.target)
    }
    fn transform_dir(&self, d3: [f32; 3]) -> [f32; 3] {
        norm3(xf_vec3(self.rcam, d3))
    }
    fn project(&self, p3: [f32; 3]) -> ProjPt {
        let cp = self.transform_point(p3);
        let s = if self.fov > 50.0 {
            self.fov / (self.fov - cp[2]).max(120.0)
        } else {
            1.0
        };
        ProjPt {
            x: cp[0] * s,
            y: -cp[1] * s,
            z: cp[2],
            s,
        }
    }
}

fn oriented_ellipse_d(cx: f32, cy: f32, ux: f32, uy: f32, vx: f32, vy: f32) -> String {
    let p0 = [cx + ux, cy + uy];
    let p1 = [cx + vx, cy + vy];
    let p2 = [cx - ux, cy - uy];
    let p3 = [cx - vx, cy - vy];
    let c01a = [p0[0] + vx * KAPPA, p0[1] + vy * KAPPA];
    let c01b = [p1[0] + ux * KAPPA, p1[1] + uy * KAPPA];
    let c12a = [p1[0] - ux * KAPPA, p1[1] - uy * KAPPA];
    let c12b = [p2[0] + vx * KAPPA, p2[1] + vy * KAPPA];
    let c23a = [p2[0] - vx * KAPPA, p2[1] - vy * KAPPA];
    let c23b = [p3[0] - ux * KAPPA, p3[1] - uy * KAPPA];
    let c30a = [p3[0] + ux * KAPPA, p3[1] + uy * KAPPA];
    let c30b = [p0[0] - vx * KAPPA, p0[1] - vy * KAPPA];
    format!(
        "M {:.1},{:.1} C {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} C {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} C {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} C {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} Z",
        p0[0], p0[1], c01a[0], c01a[1], c01b[0], c01b[1], p1[0], p1[1],
        c12a[0], c12a[1], c12b[0], c12b[1], p2[0], p2[1],
        c23a[0], c23a[1], c23b[0], c23b[1], p3[0], p3[1],
        c30a[0], c30a[1], c30b[0], c30b[1], p0[0], p0[1]
    )
}

fn sculpted_portrait_head_d(
    cx: f32,
    cy: f32,
    ux: f32,
    uy: f32,
    vx: f32,
    vy: f32,
    yaw_sin: f32,
    chin_taper: f32,
) -> String {
    let cheek_l = 0.84 + (-yaw_sin).max(0.0) * 0.08;
    let cheek_r = 0.84 + yaw_sin.max(0.0) * 0.08;
    let jaw_shift = yaw_sin * 0.08;
    let ct = 0.42 * chin_taper;

    let top = [cx + vx * 1.02, cy + vy * 1.02];
    let temple_r = [cx + ux * 0.98 + vx * 0.28, cy + uy * 0.98 + vy * 0.28];
    let cheek_pt_r = [cx + ux * cheek_r - vx * 0.34, cy + uy * cheek_r - vy * 0.34];
    let chin = [cx + ux * jaw_shift - vx * 0.98, cy + uy * jaw_shift - vy * 0.98];
    let cheek_pt_l = [cx - ux * cheek_l - vx * 0.34, cy - uy * cheek_l - vy * 0.34];
    let temple_l = [cx - ux * 0.98 + vx * 0.28, cy - uy * 0.98 + vy * 0.28];

    format!(
        "M {:.1},{:.1} C {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} C {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} C {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} C {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} C {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} C {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} Z",
        top[0], top[1],
        top[0] + ux * 0.58, top[1] + uy * 0.58, temple_r[0] + vx * 0.38, temple_r[1] + vy * 0.38, temple_r[0], temple_r[1],
        temple_r[0] - vx * 0.24, temple_r[1] - vy * 0.24, cheek_pt_r[0] + vx * 0.22, cheek_pt_r[1] + vy * 0.22, cheek_pt_r[0], cheek_pt_r[1],
        cheek_pt_r[0] - vx * 0.34, cheek_pt_r[1] - vy * 0.34, chin[0] + ux * ct, chin[1] + uy * ct, chin[0], chin[1],
        chin[0] - ux * ct, chin[1] - uy * ct, cheek_pt_l[0] - vx * 0.34, cheek_pt_l[1] - vy * 0.34, cheek_pt_l[0], cheek_pt_l[1],
        cheek_pt_l[0] + vx * 0.22, cheek_pt_l[1] + vy * 0.22, temple_l[0] - vx * 0.24, temple_l[1] - vy * 0.24, temple_l[0], temple_l[1],
        temple_l[0] + vx * 0.38, temple_l[1] + vy * 0.38, top[0] - ux * 0.58, top[1] - uy * 0.58, top[0], top[1]
    )
}

#[allow(clippy::too_many_arguments)]
fn crescent_shading_d(
    cx: f32,
    cy: f32,
    ux: f32,
    uy: f32,
    vx: f32,
    vy: f32,
    light_u: f32,
    light_v: f32,
    is_rim: bool,
) -> String {
    let len = light_u.hypot(light_v);
    let sgn = if is_rim { 1.0 } else { -1.0 };
    let (lu, lv) = if len > 1e-4 {
        ((light_u / len) * sgn, (light_v / len) * sgn)
    } else if is_rim {
        (-0.7, 0.7)
    } else {
        (0.7, -0.7)
    };
    let pu = -lv;
    let pv = lu;
    let axis_x = ux * lu + vx * lv;
    let axis_y = uy * lu + vy * lv;
    let perp_x = ux * pu + vx * pv;
    let perp_y = uy * pu + vy * pv;

    let p_top = [cx + perp_x, cy + perp_y];
    let p_mid = [cx + axis_x, cy + axis_y];
    let p_bot = [cx - perp_x, cy - perp_y];
    let inset = if is_rim { 0.84 } else { 0.42 };
    let p_in = [cx + axis_x * inset, cy + axis_y * inset];
    let ki = KAPPA * inset;
    let kp = KAPPA * 0.88;

    format!(
        "M {:.1},{:.1} C {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} C {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} C {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} C {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} Z",
        p_top[0], p_top[1],
        p_top[0] + axis_x * KAPPA, p_top[1] + axis_y * KAPPA, p_mid[0] + perp_x * KAPPA, p_mid[1] + perp_y * KAPPA, p_mid[0], p_mid[1],
        p_mid[0] - perp_x * KAPPA, p_mid[1] - perp_y * KAPPA, p_bot[0] + axis_x * KAPPA, p_bot[1] + axis_y * KAPPA, p_bot[0], p_bot[1],
        p_bot[0] + axis_x * ki, p_bot[1] + axis_y * ki, p_in[0] - perp_x * kp, p_in[1] - perp_y * kp, p_in[0], p_in[1],
        p_in[0] + perp_x * kp, p_in[1] + perp_y * kp, p_top[0] + axis_x * ki, p_top[1] + axis_y * ki, p_top[0], p_top[1]
    )
}

fn project_2bone_limb_d(
    cam: &Camera3D,
    p0: [f32; 3],
    p1: [f32; 3],
    p2: [f32; 3],
    w0: f32,
    w1: f32,
    w2: f32,
) -> String {
    let a = cam.project(p0);
    let b = cam.project(p1);
    let c = cam.project(p2);

    let perp = |p: ProjPt, q: ProjPt, fb: [f32; 2]| -> [f32; 2] {
        let dx = q.x - p.x;
        let dy = q.y - p.y;
        let l = dx.hypot(dy);
        if l > 0.5 { [-dy / l, dx / l] } else { fb }
    };
    let dir = |p: ProjPt, q: ProjPt, fb: [f32; 2]| -> [f32; 2] {
        let dx = q.x - p.x;
        let dy = q.y - p.y;
        let l = dx.hypot(dy);
        if l > 0.5 { [dx / l, dy / l] } else { fb }
    };

    let n1 = perp(a, b, [1.0, 0.0]);
    let n2 = perp(b, c, n1);
    let d1 = dir(a, b, [0.0, 1.0]);
    let d2 = dir(b, c, d1);
    let raw_mx = (n1[0] + n2[0]) * 0.5;
    let raw_my = (n1[1] + n2[1]) * 0.5;
    let ml = raw_mx.hypot(raw_my).max(0.58);
    let nm = [raw_mx / ml, raw_my / ml];

    let r0 = w0 * a.s;
    let r1w = w1 * b.s;
    let r2w = w2 * c.s;
    let seg1 = (b.x - a.x).hypot(b.y - a.y) * 0.36;
    let seg2 = (c.x - b.x).hypot(c.y - b.y) * 0.36;

    let l0 = [a.x + n1[0] * r0, a.y + n1[1] * r0];
    let r0p = [a.x - n1[0] * r0, a.y - n1[1] * r0];
    let l1 = [b.x + nm[0] * r1w, b.y + nm[1] * r1w];
    let r1p = [b.x - nm[0] * r1w, b.y - nm[1] * r1w];
    let l2 = [c.x + n2[0] * r2w, c.y + n2[1] * r2w];
    let r2p = [c.x - n2[0] * r2w, c.y - n2[1] * r2w];

    let t1x = d1[0] * seg1;
    let t1y = d1[1] * seg1;
    let t2x = d2[0] * seg2;
    let t2y = d2[1] * seg2;
    let tm = norm2([d1[0] + d2[0], d1[1] + d2[1]], d1);
    let cap0 = r0 * 0.85;
    let cap2 = r2w * 0.92;

    format!(
        "M {:.1},{:.1} C {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} C {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} C {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} C {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} C {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} C {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} Z",
        l0[0], l0[1],
        l0[0] + t1x, l0[1] + t1y, l1[0] - tm[0] * seg1, l1[1] - tm[1] * seg1, l1[0], l1[1],
        l1[0] + tm[0] * seg2, l1[1] + tm[1] * seg2, l2[0] - t2x, l2[1] - t2y, l2[0], l2[1],
        l2[0] + d2[0] * cap2, l2[1] + d2[1] * cap2, r2p[0] + d2[0] * cap2, r2p[1] + d2[1] * cap2, r2p[0], r2p[1],
        r2p[0] - t2x, r2p[1] - t2y, r1p[0] + tm[0] * seg2, r1p[1] + tm[1] * seg2, r1p[0], r1p[1],
        r1p[0] - tm[0] * seg1, r1p[1] - tm[1] * seg1, r0p[0] + t1x, r0p[1] + t1y, r0p[0], r0p[1],
        r0p[0] - d1[0] * cap0, r0p[1] - d1[1] * cap0, l0[0] - d1[0] * cap0, l0[1] - d1[1] * cap0, l0[0], l0[1]
    )
}

fn project_joint_crease_d(cam: &Camera3D, p0: [f32; 3], p1: [f32; 3], p2: [f32; 3], w1: f32) -> String {
    let a = cam.project(p0);
    let b = cam.project(p1);
    let c = cam.project(p2);
    let v1 = norm2([a.x - b.x, a.y - b.y], [0.0, -1.0]);
    let v2 = norm2([c.x - b.x, c.y - b.y], [1.0, 0.0]);
    let bis = norm2([v1[0] + v2[0], v1[1] + v2[1]], [1.0, 0.0]);
    let len = w1 * b.s * 0.82;
    let ps = [b.x + bis[0] * (len * 0.18), b.y + bis[1] * (len * 0.18)];
    let pe = [b.x + bis[0] * len, b.y + bis[1] * len];
    let perp = [-bis[1] * len * 0.18, bis[0] * len * 0.18];
    format!(
        "M {:.1},{:.1} C {:.1},{:.1} {:.1},{:.1} {:.1},{:.1}",
        ps[0], ps[1],
        ps[0] + bis[0] * len * 0.4 + perp[0], ps[1] + bis[1] * len * 0.4 + perp[1],
        pe[0] - bis[0] * len * 0.25 + perp[0], pe[1] - bis[1] * len * 0.25 + perp[1],
        pe[0], pe[1]
    )
}

fn tapered_ribbon_d(p0: [f32; 2], p1: [f32; 2], p2: [f32; 2], w0: f32, w1: f32, w2: f32) -> String {
    let n0 = norm2([-(p1[1] - p0[1]), p1[0] - p0[0]], [0.0, 1.0]);
    let n2 = norm2([-(p2[1] - p1[1]), p2[0] - p1[0]], n0);
    let nm = norm2([n0[0] + n2[0], n0[1] + n2[1]], n0);
    let al = [p0[0] + n0[0] * w0, p0[1] + n0[1] * w0];
    let ar = [p0[0] - n0[0] * w0, p0[1] - n0[1] * w0];
    let ml = [p1[0] + nm[0] * w1, p1[1] + nm[1] * w1];
    let mr = [p1[0] - nm[0] * w1, p1[1] - nm[1] * w1];
    let bl = [p2[0] + n2[0] * w2, p2[1] + n2[1] * w2];
    let br = [p2[0] - n2[0] * w2, p2[1] - n2[1] * w2];
    format!(
        "M {:.1},{:.1} Q {:.1},{:.1} {:.1},{:.1} L {:.1},{:.1} Q {:.1},{:.1} {:.1},{:.1} Z",
        al[0], al[1], ml[0], ml[1], bl[0], bl[1], br[0], br[1], mr[0], mr[1], ar[0], ar[1]
    )
}

#[allow(clippy::too_many_arguments)]
fn project_3d_garment_frustum_d(
    cam: &Camera3D,
    origin3: [f32; 3],
    r: Mat3,
    top_y: f32,
    top_rx: f32,
    top_rz: f32,
    bot_y: f32,
    bot_rx: f32,
    bot_rz: f32,
    z_bias: f32,
    hem_offset3: [f32; 3],
    scallop_amp: f32,
) -> String {
    let c_top3 = add3(origin3, xf_vec3(r, [0.0, top_y, z_bias]));
    let c_bot3 = add3(add3(origin3, xf_vec3(r, [0.0, bot_y, z_bias])), hem_offset3);
    let p_top = cam.project(c_top3);
    let p_bot = cam.project(c_bot3);

    let ax_x = cam.transform_dir(xf_vec3(r, [1.0, 0.0, 0.0]));
    let ax_z = cam.transform_dir(xf_vec3(r, [0.0, 0.0, 1.0]));
    let ax_y = cam.transform_dir(xf_vec3(r, [0.0, 1.0, 0.0]));

    let sil_dir = |rx: f32, rz: f32| -> [f32; 2] {
        let vx = ax_x[0] * rx;
        let vz = ax_z[0] * rz;
        let vy_x = -ax_x[1] * rx;
        let vy_z = -ax_z[1] * rz;
        let len_x = vx.hypot(vz);
        if len_x < 1e-3 {
            [rx, 0.0]
        } else {
            [len_x, vy_x * (vx / len_x) + vy_z * (vz / len_x)]
        }
    };

    let t_sil = sil_dir(top_rx, top_rz);
    let b_sil = sil_dir(bot_rx, bot_rz);
    let tl = [p_top.x - t_sil[0] * p_top.s, p_top.y - t_sil[1] * p_top.s];
    let tr = [p_top.x + t_sil[0] * p_top.s, p_top.y + t_sil[1] * p_top.s];
    let bl = [p_bot.x - b_sil[0] * p_bot.s, p_bot.y - b_sil[1] * p_bot.s];
    let br = [p_bot.x + b_sil[0] * p_bot.s, p_bot.y + b_sil[1] * p_bot.s];

    let down_x = -ax_y[0] * p_bot.s;
    let down_y = ax_y[1] * p_bot.s;
    let bow_bot = ax_y[2].abs() * bot_rz * 0.52 + 4.5;
    let bow_top = ax_y[2].abs() * top_rz * 0.35 + 2.0;

    let bm1 = [
        bl[0] * 0.66 + br[0] * 0.34 + down_x * (bow_bot + scallop_amp),
        bl[1] * 0.66 + br[1] * 0.34 + down_y * (bow_bot + scallop_amp),
    ];
    let bm2 = [
        bl[0] * 0.34 + br[0] * 0.66 + down_x * (bow_bot + scallop_amp),
        bl[1] * 0.34 + br[1] * 0.66 + down_y * (bow_bot + scallop_amp),
    ];
    let mid_c = [
        (bl[0] + br[0]) * 0.5 + down_x * (bow_bot - scallop_amp * 0.35),
        (bl[1] + br[1]) * 0.5 + down_y * (bow_bot - scallop_amp * 0.35),
    ];
    let flare_x = (br[0] - bl[0]) * 0.04;
    let flare_y = (br[1] - bl[1]) * 0.04;

    format!(
        "M {:.1},{:.1} C {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} C {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} C {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} C {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} C {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} Z",
        tl[0], tl[1],
        tl[0] * 0.62 + bl[0] * 0.38 - flare_x, tl[1] * 0.62 + bl[1] * 0.38 - flare_y, tl[0] * 0.25 + bl[0] * 0.75 - flare_x, tl[1] * 0.25 + bl[1] * 0.75 - flare_y, bl[0], bl[1],
        bl[0] * 0.72 + bm1[0] * 0.28 + down_x * scallop_amp, bl[1] * 0.72 + bm1[1] * 0.28 + down_y * scallop_amp, bm1[0] * 0.85 + mid_c[0] * 0.15, bm1[1] * 0.85 + mid_c[1] * 0.15, mid_c[0], mid_c[1],
        mid_c[0] * 0.15 + bm2[0] * 0.85, mid_c[1] * 0.15 + bm2[1] * 0.85, bm2[0] * 0.28 + br[0] * 0.72 + down_x * scallop_amp, bm2[1] * 0.28 + br[1] * 0.72 + down_y * scallop_amp, br[0], br[1],
        tr[0] * 0.25 + br[0] * 0.75 + flare_x, tr[1] * 0.25 + br[1] * 0.75 + flare_y, tr[0] * 0.62 + br[0] * 0.38 + flare_x, tr[1] * 0.62 + br[1] * 0.38 + flare_y, tr[0], tr[1],
        tr[0] * 0.66 + tl[0] * 0.34 + down_x * bow_top, tr[1] * 0.66 + tl[1] * 0.34 + down_y * bow_top, tr[0] * 0.34 + tl[0] * 0.66 + down_x * bow_top, tr[1] * 0.34 + tl[1] * 0.66 + down_y * bow_top, tl[0], tl[1]
    )
}

fn ease_scalar(easing: &str, u: f32) -> f32 {
    let t = u.clamp(0.0, 1.0);
    match easing {
        "ease_in" => t * t,
        "ease_out" => 1.0 - (1.0 - t) * (1.0 - t),
        "ease_in_out" => {
            if t < 0.5 {
                2.0 * t * t
            } else {
                1.0 - (-2.0 * t + 2.0).powi(2) / 2.0
            }
        }
        _ => t,
    }
}

fn val_vec3(v: Option<&Value>, fb: [f32; 3]) -> [f32; 3] {
    if let Some(arr) = v.and_then(|x| x.as_array()) {
        if arr.len() >= 3 {
            return [
                arr[0].as_f64().unwrap_or(fb[0] as f64) as f32,
                arr[1].as_f64().unwrap_or(fb[1] as f64) as f32,
                arr[2].as_f64().unwrap_or(fb[2] as f64) as f32,
            ];
        }
    }
    fb
}

fn val_vec2(v: Option<&Value>, fb: [f32; 2]) -> [f32; 2] {
    if let Some(arr) = v.and_then(|x| x.as_array()) {
        if arr.len() >= 2 {
            return [
                arr[0].as_f64().unwrap_or(fb[0] as f64) as f32,
                arr[1].as_f64().unwrap_or(fb[1] as f64) as f32,
            ];
        }
    }
    fb
}

fn val_rgba(v: Option<&Value>, fb: [u8; 4]) -> [u8; 4] {
    if let Some(arr) = v.and_then(|x| x.as_array()) {
        if arr.len() >= 4 {
            return [
                arr[0].as_u64().unwrap_or(fb[0] as u64).min(255) as u8,
                arr[1].as_u64().unwrap_or(fb[1] as u64).min(255) as u8,
                arr[2].as_u64().unwrap_or(fb[2] as u64).min(255) as u8,
                arr[3].as_u64().unwrap_or(fb[3] as u64).min(255) as u8,
            ];
        }
    }
    fb
}

fn parse_pose(p: &Value) -> PoseState {
    let arm_l = p.get("armL");
    let arm_r = p.get("armR");
    let leg_l = p.get("legL");
    let leg_r = p.get("legR");
    PoseState {
        t: p.get("t").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
        easing: p
            .get("easing")
            .and_then(|x| x.as_str())
            .unwrap_or("ease_in_out")
            .to_string(),
        pos: val_vec3(p.get("pos"), [0.0, 0.0, 0.0]),
        pelvis_rot: val_vec3(p.get("pelvisRot"), [0.0, 0.0, 0.0]),
        spine_rot: val_vec3(p.get("spineRot"), [0.0, 0.0, 0.0]),
        head_rot: val_vec3(p.get("headRot"), [0.0, 0.0, 0.0]),
        arm_l_sh: val_vec3(
            arm_l.and_then(|a| a.get("shoulder")).or_else(|| p.get("armL_sh")),
            [8.0, 0.0, 16.0],
        ),
        arm_l_el: arm_l
            .and_then(|a| a.get("elbow"))
            .or_else(|| p.get("armL_el"))
            .and_then(|x| x.as_f64())
            .unwrap_or(18.0) as f32,
        arm_r_sh: val_vec3(
            arm_r.and_then(|a| a.get("shoulder")).or_else(|| p.get("armR_sh")),
            [8.0, 0.0, -16.0],
        ),
        arm_r_el: arm_r
            .and_then(|a| a.get("elbow"))
            .or_else(|| p.get("armR_el"))
            .and_then(|x| x.as_f64())
            .unwrap_or(18.0) as f32,
        leg_l_hp: val_vec3(
            leg_l.and_then(|a| a.get("hip")).or_else(|| p.get("legL_hp")),
            [0.0, 0.0, 2.0],
        ),
        leg_l_kn: leg_l
            .and_then(|a| a.get("knee"))
            .or_else(|| p.get("legL_kn"))
            .and_then(|x| x.as_f64())
            .unwrap_or(4.0) as f32,
        leg_r_hp: val_vec3(
            leg_r.and_then(|a| a.get("hip")).or_else(|| p.get("legR_hp")),
            [0.0, 0.0, -2.0],
        ),
        leg_r_kn: leg_r
            .and_then(|a| a.get("knee"))
            .or_else(|| p.get("legR_kn"))
            .and_then(|x| x.as_f64())
            .unwrap_or(4.0) as f32,
        gaze: val_vec2(p.get("gaze"), [0.0, 0.0]),
        blink: p.get("blink").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
        brow_lift: p.get("browLift").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
        eye_squint: p.get("eyeSquint").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
        eye_wide: p.get("eyeWide").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
        mouth_open: p.get("mouthOpen").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
        mouth_spread: p.get("mouthSpread").and_then(|x| x.as_f64()).unwrap_or(0.1) as f32,
        brow_mood: p
            .get("browMood")
            .and_then(|x| x.as_str())
            .unwrap_or("gentle")
            .to_string(),
        hand_l_pose: p
            .get("handLPose")
            .or_else(|| arm_l.and_then(|a| a.get("handPose")))
            .and_then(|x| x.as_str())
            .unwrap_or("auto")
            .to_string(),
        hand_r_pose: p
            .get("handRPose")
            .or_else(|| arm_r.and_then(|a| a.get("handPose")))
            .and_then(|x| x.as_str())
            .unwrap_or("auto")
            .to_string(),
    }
}

fn sample_pose_track(poses_val: Option<&Value>, t: f32) -> PoseState {
    let Some(arr) = poses_val.and_then(|v| v.as_array()) else {
        return parse_pose(&Value::Null);
    };
    if arr.is_empty() {
        return parse_pose(&Value::Null);
    }
    let first = parse_pose(&arr[0]);
    if arr.len() == 1 || t <= first.t {
        return first;
    }
    let last = parse_pose(&arr[arr.len() - 1]);
    if t >= last.t {
        return last;
    }
    for i in 0..(arr.len() - 1) {
        let a = parse_pose(&arr[i]);
        let b = parse_pose(&arr[i + 1]);
        if t >= a.t && t <= b.t {
            let u = ease_scalar(&b.easing, (t - a.t) / (b.t - a.t).max(1e-5));
            let lv3 = |va: [f32; 3], vb: [f32; 3]| {
                [
                    va[0] + (vb[0] - va[0]) * u,
                    va[1] + (vb[1] - va[1]) * u,
                    va[2] + (vb[2] - va[2]) * u,
                ]
            };
            let ls = |sa: f32, sb: f32| sa + (sb - sa) * u;
            return PoseState {
                t,
                easing: b.easing,
                pos: lv3(a.pos, b.pos),
                pelvis_rot: lv3(a.pelvis_rot, b.pelvis_rot),
                spine_rot: lv3(a.spine_rot, b.spine_rot),
                head_rot: lv3(a.head_rot, b.head_rot),
                arm_l_sh: lv3(a.arm_l_sh, b.arm_l_sh),
                arm_l_el: ls(a.arm_l_el, b.arm_l_el),
                arm_r_sh: lv3(a.arm_r_sh, b.arm_r_sh),
                arm_r_el: ls(a.arm_r_el, b.arm_r_el),
                leg_l_hp: lv3(a.leg_l_hp, b.leg_l_hp),
                leg_l_kn: ls(a.leg_l_kn, b.leg_l_kn),
                leg_r_hp: lv3(a.leg_r_hp, b.leg_r_hp),
                leg_r_kn: ls(a.leg_r_kn, b.leg_r_kn),
                gaze: [
                    a.gaze[0] + (b.gaze[0] - a.gaze[0]) * u,
                    a.gaze[1] + (b.gaze[1] - a.gaze[1]) * u,
                ],
                blink: ls(a.blink, b.blink),
                brow_lift: ls(a.brow_lift, b.brow_lift),
                eye_squint: ls(a.eye_squint, b.eye_squint),
                eye_wide: ls(a.eye_wide, b.eye_wide),
                mouth_open: ls(a.mouth_open, b.mouth_open),
                mouth_spread: ls(a.mouth_spread, b.mouth_spread),
                brow_mood: if u < 0.5 { a.brow_mood } else { b.brow_mood },
                hand_l_pose: if u < 0.5 { a.hand_l_pose } else { b.hand_l_pose },
                hand_r_pose: if u < 0.5 { a.hand_r_pose } else { b.hand_r_pose },
            };
        }
    }
    last
}

fn sample_spring_track(springs_val: Option<&Value>, t: f32) -> [f32; 6] {
    let Some(arr) = springs_val.and_then(|v| v.as_array()) else {
        return [0.0; 6];
    };
    if arr.is_empty() {
        return [0.0; 6];
    }
    let row = |v: &Value| -> (f32, [f32; 6]) {
        let mut s = [0.0_f32; 6];
        let mut kt = 0.0_f32;
        if let Some(a) = v.as_array() {
            kt = a.first().and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
            for idx in 0..6 {
                s[idx] = a.get(idx + 1).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
            }
        }
        (kt, s)
    };
    let (t0, s0) = row(&arr[0]);
    if t <= t0 {
        return s0;
    }
    let (tn, sn) = row(&arr[arr.len() - 1]);
    if t >= tn {
        return sn;
    }
    for i in 0..(arr.len() - 1) {
        let (ta, sa) = row(&arr[i]);
        let (tb, sb) = row(&arr[i + 1]);
        if t >= ta && t <= tb {
            let u = (t - ta) / (tb - ta).max(1e-5);
            let mut out = [0.0_f32; 6];
            for k in 0..6 {
                out[k] = sa[k] + (sb[k] - sa[k]) * u;
            }
            return out;
        }
    }
    sn
}

fn sample_num_track(val: Option<&Value>, t: f32, fb: f32) -> f32 {
    let Some(v) = val else {
        return fb;
    };
    if let Some(n) = v.as_f64() {
        return n as f32;
    }
    if let Some(kfs) = v.get("keyframes").and_then(|k| k.as_array()) {
        if kfs.is_empty() {
            return fb;
        }
        fn kf(item: &Value, fb: f32) -> (f32, f32, &str) {
            if let Some(a) = item.as_array() {
                (
                    a.first().and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
                    a.get(1).and_then(|x| x.as_f64()).unwrap_or(fb as f64) as f32,
                    a.get(2).and_then(|x| x.as_str()).unwrap_or("ease_in_out"),
                )
            } else {
                (0.0, fb, "ease_in_out")
            }
        }
        let (t0, v0, _) = kf(&kfs[0], fb);
        if t <= t0 {
            return v0;
        }
        let (tn, vn, _) = kf(&kfs[kfs.len() - 1], fb);
        if t >= tn {
            return vn;
        }
        for i in 0..(kfs.len() - 1) {
            let (ta, va, ea) = kf(&kfs[i], fb);
            let (tb, vb, eb) = kf(&kfs[i + 1], fb);
            if t >= ta && t <= tb {
                let e = if !eb.is_empty() { eb } else { ea };
                let u = ease_scalar(e, (t - ta) / (tb - ta).max(1e-5));
                return va + (vb - va) * u;
            }
        }
    }
    fb
}

fn viseme_shape(code: &str) -> Option<(f32, f32)> {
    match code {
        "X" => Some((0.0, 0.12)),
        "A" => Some((0.04, 0.05)),
        "B" => Some((0.34, 0.18)),
        "C" => Some((0.62, 0.24)),
        "D" => Some((0.92, 0.08)),
        "E" => Some((0.70, -0.18)),
        "F" => Some((0.36, -0.24)),
        "G" => Some((0.44, 0.14)),
        "H" => Some((0.52, 0.06)),
        _ => None,
    }
}

fn make_eval_part(
    id: &str,
    d: &str,
    fill_col: Option<[u8; 4]>,
    stroke: Option<([u8; 4], f32)>,
    z: f32,
    opacity: f32,
    blend_mode: BlendMode,
) -> Option<EvaluatedRig3DPart> {
    if opacity <= 0.015 {
        return None;
    }
    let path = BezierPath::from_svg_d(d).ok()?;
    let fill = fill_col.map(|color| EvaluatedVectorFill::Solid { color });
    let stroke = stroke.map(|(color, width)| EvaluatedStroke {
        color,
        width,
        trim_start: 0.0,
        trim_end: 1.0,
        trim_offset: 0.0,
        taper_start: 1.0,
        taper_end: 1.0,
    });
    Some(EvaluatedRig3DPart {
        id: id.to_string(),
        shape: EvaluatedVectorShape { path, fill, stroke },
        z,
        opacity,
        blend_mode,
    })
}

fn transform_svg_path_2d(d: &str, tx: f32, ty: f32, ux: f32, uy: f32, vx: f32, vy: f32) -> String {
    let mut out = String::with_capacity(d.len() + 32);
    let mut chars = d.chars().peekable();
    let mut nums: Vec<f32> = Vec::with_capacity(8);
    let mut cur_cmd = ' ';

    let flush_cmd = |cmd: char, ns: &mut Vec<f32>, buf: &mut String| {
        if ns.is_empty() {
            return;
        }
        let xform = |lx: f32, ly: f32| -> (f32, f32) {
            (tx + lx * ux + ly * vx, ty + lx * uy + ly * vy)
        };
        match cmd {
            'M' | 'L' | 'T' => {
                for pair in ns.chunks(2) {
                    if pair.len() == 2 {
                        let (px, py) = xform(pair[0], pair[1]);
                        buf.push_str(&format!("{cmd} {px:.1},{py:.1} "));
                    }
                }
            }
            'Q' | 'S' => {
                for q in ns.chunks(4) {
                    if q.len() == 4 {
                        let (x1, y1) = xform(q[0], q[1]);
                        let (x2, y2) = xform(q[2], q[3]);
                        buf.push_str(&format!("{cmd} {x1:.1},{y1:.1} {x2:.1},{y2:.1} "));
                    }
                }
            }
            'C' => {
                for c in ns.chunks(6) {
                    if c.len() == 6 {
                        let (x1, y1) = xform(c[0], c[1]);
                        let (x2, y2) = xform(c[2], c[3]);
                        let (x3, y3) = xform(c[4], c[5]);
                        buf.push_str(&format!("C {x1:.1},{y1:.1} {x2:.1},{y2:.1} {x3:.1},{y3:.1} "));
                    }
                }
            }
            _ => {}
        }
        ns.clear();
    };

    while let Some(&ch) = chars.peek() {
        if ch.is_ascii_alphabetic() {
            chars.next();
            flush_cmd(cur_cmd, &mut nums, &mut out);
            if ch == 'Z' || ch == 'z' {
                out.push_str("Z ");
                cur_cmd = ' ';
            } else {
                cur_cmd = ch.to_ascii_uppercase();
            }
        } else if ch.is_ascii_digit() || ch == '-' || ch == '+' || ch == '.' {
            let mut s = String::new();
            s.push(chars.next().unwrap());
            while let Some(&nc) = chars.peek() {
                if nc.is_ascii_digit() || nc == '.' || nc == 'e' || nc == 'E' {
                    s.push(chars.next().unwrap());
                    if (s.ends_with('e') || s.ends_with('E'))
                        && chars.peek().is_some_and(|&c2| c2 == '+' || c2 == '-')
                    {
                        s.push(chars.next().unwrap());
                    }
                } else {
                    break;
                }
            }
            if let Ok(v) = s.parse::<f32>() {
                nums.push(v);
            }
        } else {
            chars.next();
        }
    }
    flush_cmd(cur_cmd, &mut nums, &mut out);
    out.trim().to_string()
}

fn append_socket_prop(
    out: &mut Vec<EvaluatedRig3DPart>,
    prop_item: &Value,
    prop_kind: &str,
    sock: Rig3DSocket2D,
    prop_idx: usize,
) {
    let k = prop_kind.to_lowercase();
    let (sa, ca) = (sock.rot * DEG).sin_cos();
    let s = sock.s.max(0.2);
    let ux = ca * s;
    let uy = sa * s;
    let vx = -sa * s;
    let vy = ca * s;
    let zb = sock.z + 0.9;

    // 0. Custom Harvested / Mesh2Vec Vector Prop Paths (`socket.paths = [{ d, fill, stroke, z_off }]`)
    if let Some(paths_arr) = prop_item.get("paths").and_then(|v| v.as_array()) {
        if !paths_arr.is_empty() {
            let p_scale = prop_item.get("scale").and_then(|x| x.as_f64()).unwrap_or(1.0) as f32;
            for (pi, pval) in paths_arr.iter().enumerate() {
                let Some(raw_d) = pval.get("d").and_then(|x| x.as_str()) else {
                    continue;
                };
                let xfd = transform_svg_path_2d(
                    raw_d,
                    sock.x,
                    sock.y,
                    ux * p_scale,
                    uy * p_scale,
                    vx * p_scale,
                    vy * p_scale,
                );
                let fill_opt = pval.get("fill").map(|fv| val_rgba(Some(fv), [232, 192, 92, 255]));
                let st_opt = pval.get("stroke").map(|sv| {
                    let col = val_rgba(sv.get("color").or(Some(sv)), [72, 48, 28, 235]);
                    let w = sv.get("width").and_then(|x| x.as_f64()).unwrap_or(1.6) as f32;
                    (col, w * s.sqrt())
                });
                let z_off = pval.get("z_off").and_then(|x| x.as_f64()).unwrap_or(pi as f64 * 0.04) as f32;
                if let Some(part) = make_eval_part(
                    &format!("prop_{prop_idx}_custom_{pi}"),
                    &xfd,
                    fill_opt,
                    st_opt,
                    zb + z_off,
                    1.0,
                    BlendMode::Normal,
                ) {
                    out.push(part);
                }
            }
            return;
        }
    }

    let mut push = |id: String, d: String, fill: [u8; 4], st: Option<([u8; 4], f32)>, z: f32, bm: BlendMode| {
        if let Some(p) = make_eval_part(&id, &d, Some(fill), st, z, 1.0, bm) {
            out.push(p);
        }
    };

    if k.contains("apple") || k.contains("苹果") || k.contains("果") {
        push(
            format!("prop_{prop_idx}_apple_green"),
            oriented_ellipse_d(sock.x - ux * 3.0, sock.y - uy * 3.0 - 5.0 * s, ux * 8.5, uy * 8.5, vx * 9.5, vy * 9.5),
            [132, 204, 22, 255],
            Some(([48, 74, 18, 220], 1.6)),
            zb,
            BlendMode::Normal,
        );
        push(
            format!("prop_{prop_idx}_apple_red"),
            oriented_ellipse_d(sock.x + ux * 2.5, sock.y + uy * 2.5 - 5.0 * s, ux * 8.8, uy * 8.8, vx * 9.8, vy * 9.8),
            [220, 38, 48, 255],
            Some(([96, 16, 24, 220], 1.6)),
            zb + 0.1,
            BlendMode::Normal,
        );
        push(
            format!("prop_{prop_idx}_apple_shine"),
            oriented_ellipse_d(sock.x + ux * 5.0, sock.y + uy * 5.0 - 8.0 * s, ux * 2.4, uy * 2.4, vx * 3.8, vy * 3.8),
            [255, 238, 238, 210],
            None,
            zb + 0.2,
            BlendMode::Normal,
        );
        return;
    }

    if k.contains("lantern") || k.contains("lamp") || k.contains("灯") || k.contains("火") || k.contains("烛") {
        push(
            format!("prop_{prop_idx}_lantern_glow"),
            oriented_ellipse_d(sock.x, sock.y + 12.0 * s, 18.0 * s, 0.0, 0.0, 20.0 * s),
            [255, 198, 78, 90],
            None,
            zb - 0.1,
            BlendMode::Screen,
        );
        push(
            format!("prop_{prop_idx}_lantern_body"),
            oriented_ellipse_d(sock.x, sock.y + 12.0 * s, 8.5 * s, 0.0, 0.0, 12.5 * s),
            [255, 214, 102, 245],
            Some(([78, 52, 28, 255], 2.2)),
            zb + 0.1,
            BlendMode::Normal,
        );
        return;
    }

    if k.contains("dagger") || k.contains("sword") || k.contains("blade") || k.contains("knife") || k.contains("匕首") || k.contains("剑") || k.contains("刀") {
        // True tapered steel dagger silhouette: leather grip -> brass crossguard -> tapered pointed blade + fuller highlight!
        let dir_x = (ux * 0.55 - vx * 0.84) / s;
        let dir_y = (uy * 0.55 - vy * 0.84) / s;
        let perp_x = -dir_y;
        let perp_y = dir_x;
        let hilt_base = [sock.x - dir_x * 6.5 * s, sock.y - dir_y * 6.5 * s];
        let guard_c = [sock.x + dir_x * 3.5 * s, sock.y + dir_y * 3.5 * s];
        let blade_mid = [sock.x + dir_x * 16.5 * s, sock.y + dir_y * 16.5 * s];
        let blade_tip = [sock.x + dir_x * 31.0 * s, sock.y + dir_y * 31.0 * s];
        push(
            format!("prop_{prop_idx}_grip"),
            tapered_ribbon_d(hilt_base, sock_xy(sock), guard_c, 2.1 * s, 2.4 * s, 2.2 * s),
            [96, 56, 34, 255],
            Some(([48, 26, 16, 245], 1.2)),
            zb + 0.12,
            BlendMode::Normal,
        );
        push(
            format!("prop_{prop_idx}_pommel"),
            oriented_ellipse_d(hilt_base[0], hilt_base[1], 2.7 * s, 0.0, 0.0, 2.7 * s),
            [224, 178, 72, 255],
            Some(([120, 82, 22, 240], 1.0)),
            zb + 0.16,
            BlendMode::Normal,
        );
        push(
            format!("prop_{prop_idx}_blade"),
            tapered_ribbon_d(guard_c, blade_mid, blade_tip, 4.2 * s, 3.1 * s, 0.25 * s),
            [226, 236, 248, 255],
            Some(([76, 92, 114, 255], 1.45)),
            zb + 0.20,
            BlendMode::Normal,
        );
        push(
            format!("prop_{prop_idx}_fuller"),
            tapered_ribbon_d(
                [guard_c[0] + dir_x * 2.0 * s, guard_c[1] + dir_y * 2.0 * s],
                blade_mid,
                [blade_tip[0] - dir_x * 3.5 * s, blade_tip[1] - dir_y * 3.5 * s],
                1.1 * s,
                0.8 * s,
                0.15 * s,
            ),
            [255, 255, 255, 210],
            None,
            zb + 0.24,
            BlendMode::Normal,
        );
        push(
            format!("prop_{prop_idx}_guard"),
            tapered_ribbon_d(
                [guard_c[0] - perp_x * 7.2 * s, guard_c[1] - perp_y * 7.2 * s],
                guard_c,
                [guard_c[0] + perp_x * 7.2 * s, guard_c[1] + perp_y * 7.2 * s],
                1.3 * s,
                2.4 * s,
                1.3 * s,
            ),
            [228, 182, 74, 255],
            Some(([124, 84, 22, 245], 1.2)),
            zb + 0.28,
            BlendMode::Normal,
        );
        return;
    }

    push(
        format!("prop_{prop_idx}_token"),
        oriented_ellipse_d(sock.x, sock.y - 5.0 * s, 8.5 * s, 0.0, 0.0, 9.5 * s),
        [246, 198, 72, 250],
        Some(([138, 94, 24, 240], 1.8)),
        zb + 0.1,
        BlendMode::Normal,
    );
}

fn sock_xy(sock: Rig3DSocket2D) -> [f32; 2] {
    [sock.x, sock.y]
}

/// Live2D / Spine / Toon Boom Topological Draw-Order Slot Encoder (`[-890 .. +890]`):
/// Guarantees invariant anatomical layering (e.g., `back_hair` & `cloak` NEVER sort in front of `neck`/`torso`,
/// and `mouth` ALWAYS sorts in front of `beard`) regardless of 3D head pitch, spine lean, or supine roll!
#[inline]
fn topo_slot_z(slot_base: f32, local_z: f32) -> f32 {
    slot_base + local_z.clamp(-35.0, 35.0) * 0.45
}

fn sample_mouth_kfs_smooth(mkfs_opt: Option<&Value>, t: f32, fb_open: f32, fb_spread: f32) -> (f32, f32) {
    let Some(arr) = mkfs_opt.and_then(|v| v.as_array()) else {
        return (fb_open, fb_spread);
    };
    if arr.is_empty() {
        return (fb_open, fb_spread);
    }
    let row = |v: &Value| -> (f32, f32, f32) {
        if let Some(a) = v.as_array() {
            (
                a.first().and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
                (a.get(1).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32).clamp(0.0, 1.0),
                (a.get(2).and_then(|x| x.as_f64()).unwrap_or(0.1) as f32).clamp(-0.4, 0.4),
            )
        } else {
            (0.0, fb_open, fb_spread)
        }
    };
    let (t0, o0, s0) = row(&arr[0]);
    if t <= t0 {
        return (o0, s0);
    }
    let (tn, on, sn) = row(&arr[arr.len() - 1]);
    if t >= tn {
        return (on, sn);
    }
    for i in 0..(arr.len() - 1) {
        let (ta, oa, sa) = row(&arr[i]);
        let (tb, ob, sb) = row(&arr[i + 1]);
        if t >= ta && t <= tb {
            let span = (tb - ta).max(1e-4);
            // Smooth co-articulation blend across up to 0.11s transition window so jaw/lips never snap harshly
            let blend_w = span.min(0.11);
            let u = ((t - ta) / blend_w).clamp(0.0, 1.0);
            let su = u * u * (3.0 - 2.0 * u);
            return (oa + (ob - oa) * su, sa + (sb - sa) * su);
        }
    }
    (on, sn)
}

/// Evaluates a `rig3d` symbol definition + `rig3d_track` JSON at `local_time`,
/// returning depth-sorted pure-vector parts + 2D projected sockets!
pub fn evaluate_rig3d_instance(
    rig3d_def: &Value,
    track_opt: Option<&Value>,
    local_time: f32,
    voice_viseme: Option<&str>,
    voice_open: f32,
    color_overrides: &HashMap<String, [u8; 4]>,
) -> (Vec<EvaluatedRig3DPart>, HashMap<String, Rig3DSocket2D>) {
    let spec: Rig3DSpec = rig3d_def
        .get("spec")
        .and_then(|s| serde_json::from_value(s.clone()).ok())
        .unwrap_or_default();
    let track = track_opt.unwrap_or(&Value::Null);

    let mut pose = sample_pose_track(track.get("poses"), local_time);
    let spring = sample_spring_track(track.get("springs"), local_time);

    // Pre-sample smooth co-articulated mouth opening so active speakers don't shut their eyes mid-vowel!
    let (mut pre_m_open, pre_m_spread) = sample_mouth_kfs_smooth(
        track.get("mouth_kfs"),
        local_time,
        pose.mouth_open.clamp(0.0, 1.0),
        pose.mouth_spread.clamp(-0.4, 0.4),
    );
    if let Some(code) = voice_viseme {
        if let Some((vo, _)) = viseme_shape(code) {
            pre_m_open = pre_m_open.max(vo);
        }
    } else {
        pre_m_open = pre_m_open.max(voice_open.clamp(0.0, 1.0));
    }

    // Conscious procedural micro-breathing & natural blink (suppressed during wide-open spoken vowels!)
    if pose.pelvis_rot[2].abs() < 45.0 {
        let breath = (local_time * 2.15).sin() * 1.2;
        pose.spine_rot[0] += breath * 0.6;
        if pose.blink < 0.15 && pre_m_open < 0.18 {
            let phase = (local_time + (spec.hip_y % 7.0) * 0.41).rem_euclid(4.1);
            if phase < 0.13 {
                pose.blink = pose.blink.max(((phase / 0.13) * std::f32::consts::PI).sin());
            }
        }
    }

    let cam_val = track.get("camera");
    let fov = cam_val
        .and_then(|c| c.get("fov"))
        .and_then(|x| x.as_f64())
        .unwrap_or(950.0) as f32;
    let orbit_yaw = sample_num_track(cam_val.and_then(|c| c.get("orbit_yaw")), local_time, 0.0);
    let orbit_pitch = sample_num_track(cam_val.and_then(|c| c.get("orbit_pitch")), local_time, 0.0);
    let target3 = val_vec3(cam_val.and_then(|c| c.get("target")), [0.0, 90.0, 0.0]);
    let cam = Camera3D::new(fov, orbit_yaw, orbit_pitch, target3);

    let light_world = norm3(val_vec3(track.get("light_dir"), [-0.52, 0.64, 0.56]));
    let light_cam = cam.transform_dir(light_world);
    let rim_color = val_rgba(track.get("rim_color"), [255, 232, 182, 138]);
    let c = &spec.colors;

    let mut root_pos = add3([0.0, spec.hip_y, 0.0], pose.pos);
    let r_pelvis = rot_mat3(pose.pelvis_rot[0], pose.pelvis_rot[1], pose.pelvis_rot[2]);
    let r_spine = mul_mat3(r_pelvis, rot_mat3(pose.spine_rot[0], pose.spine_rot[1], pose.spine_rot[2]));
    let r_head = mul_mat3(r_spine, rot_mat3(pose.head_rot[0], pose.head_rot[1], pose.head_rot[2]));
    let r_hair = mul_mat3(r_head, rot_mat3(spring[0], 0.0, spring[1]));
    let r_cape = mul_mat3(r_spine, rot_mat3(spring[2], 0.0, spring[3]));

    // Engine-Native Ground-Contact & Posture Pinning Constraint (`y = 0` Ground Plane):
    // Prevents mid-air "frog squats" on `kneeling` poses AND prevents underground sinking on `seated` poses!
    let solve_leg_at = |rp: [f32; 3], side: f32, hp: [f32; 3], kn_bend: f32| {
        let hp_pos = add3(rp, xf_vec3(r_pelvis, [side * spec.hip_w, -4.0, 0.0]));
        let r_th = mul_mat3(r_pelvis, rot_mat3(hp[0], hp[1], hp[2]));
        let kn_pos = add3(hp_pos, xf_vec3(r_th, [0.0, -spec.thigh_len, 0.0]));
        let r_sh = mul_mat3(r_th, rot_mat3(kn_bend.abs(), 0.0, 0.0));
        let ak_pos = add3(kn_pos, xf_vec3(r_sh, [0.0, -spec.shin_len, 0.0]));
        // Yaw-invariant pelvis-local ankle plantarflexion on horizontal backward-kneeling shins (`local_shin_back > 0.76`)
        let local_shin_back = ((hp[0] + kn_bend.abs()) * DEG).sin();
        let plantar = ((local_shin_back - 0.76) / 0.24).clamp(0.0, 1.0) * 74.0;
        let r_foot = if plantar > 0.01 {
            mul_mat3(r_sh, rot_mat3(-plantar, 0.0, 0.0))
        } else {
            r_sh
        };
        let toe_pos = add3(ak_pos, xf_vec3(r_foot, [0.0, -4.0, 12.0]));
        (hp_pos, kn_pos, ak_pos, toe_pos)
    };
    let supine_ratio = (pose.pelvis_rot[2] * DEG).sin().abs().clamp(0.0, 1.0);
    if supine_ratio < 0.45 {
        let pre_l = solve_leg_at(root_pos, -1.0, pose.leg_l_hp, pose.leg_l_kn);
        let pre_r = solve_leg_at(root_pos, 1.0, pose.leg_r_hp, pose.leg_r_kn);
        let min_y = pre_l.1[1]
            .min(pre_l.2[1])
            .min(pre_l.3[1])
            .min(pre_r.1[1])
            .min(pre_r.2[1])
            .min(pre_r.3[1]);
        let is_bent_posture = pose.leg_l_kn.abs() > 45.0 || pose.leg_r_kn.abs() > 45.0;
        if min_y < -2.0 || (is_bent_posture && min_y > 2.5) {
            root_pos[1] -= min_y;
        }
    }

    let chest_pos = add3(root_pos, xf_vec3(r_spine, [0.0, spec.spine_len * 0.86, 0.0]));
    let neck_base = add3(root_pos, xf_vec3(r_spine, [0.0, spec.spine_len, 0.0]));
    let head_center = add3(
        neck_base,
        xf_vec3(r_head, [0.0, spec.neck_len + spec.head_ry * 0.72, 0.0]),
    );

    let solve_arm = |side: f32, sh: [f32; 3], el_bend: f32| {
        // Biomechanical Throat-Repulsion Clamp: prevent extreme >108° elbow hyper-flexion from folding hands into the chin!
        let safe_el = el_bend.abs().min(104.0);
        let sh_pos = add3(chest_pos, xf_vec3(r_spine, [side * spec.shoulder_w, 0.0, 0.0]));
        let r_ua = mul_mat3(r_spine, rot_mat3(sh[0], sh[1], sh[2]));
        let el_pos = add3(sh_pos, xf_vec3(r_ua, [0.0, -spec.upper_arm_len, 0.0]));
        let r_fa = mul_mat3(r_ua, rot_mat3(-safe_el, 0.0, -side * 5.0));
        let wr_pos = add3(el_pos, xf_vec3(r_fa, [0.0, -spec.fore_arm_len, 0.0]));
        let hd_pos = add3(wr_pos, xf_vec3(r_fa, [0.0, -6.5, 2.0]));
        (sh_pos, el_pos, wr_pos, hd_pos, r_fa, safe_el)
    };
    let arm_l = solve_arm(-1.0, pose.arm_l_sh, pose.arm_l_el);
    let arm_r = solve_arm(1.0, pose.arm_r_sh, pose.arm_r_el);

    let leg_l = solve_leg_at(root_pos, -1.0, pose.leg_l_hp, pose.leg_l_kn);
    let leg_r = solve_leg_at(root_pos, 1.0, pose.leg_r_hp, pose.leg_r_kn);

    let mut shapes: Vec<EvaluatedRig3DPart> = Vec::with_capacity(36);
    let mut sockets: HashMap<String, Rig3DSocket2D> = HashMap::with_capacity(6);
    let mut emit = |id: &str,
                    d: String,
                    fill: Option<[u8; 4]>,
                    z: f32,
                    opacity: f32,
                    stroke: Option<([u8; 4], f32)>,
                    bm: BlendMode| {
        let eff_fill = color_overrides.get(id).copied().or(fill);
        if let Some(p) = make_eval_part(id, &d, eff_fill, stroke, z, opacity, bm) {
            shapes.push(p);
        }
    };

    // Dual-Ring Ground Contact Shadow + Tight Core AO
    let g_shadow = cam.project([root_pos[0], 0.0, root_pos[2]]);
    let shadow_rx = (if spec.has_gown { 48.0 } else { 30.0 }) * (1.0 + supine_ratio * 0.9) * g_shadow.s;
    emit(
        "ground_shadow",
        oriented_ellipse_d(g_shadow.x, g_shadow.y, shadow_rx, 0.0, 0.0, 9.5 * g_shadow.s),
        Some([10, 12, 22, 85]),
        -882.0,
        0.45,
        None,
        BlendMode::Normal,
    );
    emit(
        "ground_core_ao",
        oriented_ellipse_d(g_shadow.x, g_shadow.y, shadow_rx * 0.56, 0.0, 0.0, 4.8 * g_shadow.s),
        Some([6, 8, 16, 138]),
        -880.0,
        0.62,
        None,
        BlendMode::Normal,
    );

    let p_pelvis = cam.project(root_pos);
    let p_chest = cam.project(lerp3(root_pos, chest_pos, 0.55));
    // Clamp lower garment hem to drape on the ground plane (`y >= 2.0`) when seated or kneeling!
    let eff_skirt_hem_y = if supine_ratio < 0.45 {
        spec.skirt_hem_y.max(-(root_pos[1] - 2.0).max(16.0))
    } else {
        spec.skirt_hem_y
    };

    if spec.has_cloak {
        let cape_origin = add3(neck_base, xf_vec3(r_spine, [0.0, -2.0, -6.0]));
        let cape_mid = add3(cape_origin, xf_vec3(r_cape, [0.0, -(spec.spine_len * 0.72), -14.0]));
        let z_cape = cam.project(cape_mid).z;
        let cape_swing = [spring[3] * 0.55, 0.0, -spring[2] * 0.45];
        let eff_cape_bot = if supine_ratio < 0.45 {
            (-(spec.spine_len - eff_skirt_hem_y * 0.88)).max(-(neck_base[1] - 3.0).max(24.0))
        } else {
            -(spec.spine_len - spec.skirt_hem_y * 0.88)
        };
        emit(
            "cloak",
            project_3d_garment_frustum_d(
                &cam,
                cape_origin,
                r_cape,
                0.0,
                spec.shoulder_w * 0.94,
                7.0,
                eff_cape_bot,
                spec.skirt_r[0] * 1.08,
                22.0,
                -12.0,
                cape_swing,
                5.5,
            ),
            Some(c.cape),
            topo_slot_z(-560.0, z_cape),
            1.0,
            Some((c.cape_dark.unwrap_or(c.primary_dark), 2.3)),
            BlendMode::Normal,
        );
    }

    for (tag, lg) in [("L", leg_l), ("R", leg_r)] {
        let z_leg = cam.project(lerp3(lg.1, lg.2, 0.5)).z;
        if !spec.has_gown {
            let upper_attach = lerp3(lg.0, lg.1, 0.35);
            emit(
                &format!("leg_{tag}"),
                project_2bone_limb_d(&cam, upper_attach, lg.1, lg.2, 7.6, 6.6, 5.2),
                Some(c.primary_dark),
                topo_slot_z(-240.0, z_leg),
                1.0,
                None,
                BlendMode::Normal,
            );
        }
        let p_ank = cam.project(lg.2);
        let p_toe = cam.project(lg.3);
        let fdx = p_toe.x - p_ank.x;
        let fdy = p_toe.y - p_ank.y;
        let ux = if fdx.abs() < 2.0 && fdy.abs() < 2.0 { 7.6 * p_ank.s } else { fdx * 0.88 };
        let uy = if fdx.abs() < 2.0 && fdy.abs() < 2.0 { 0.0 } else { fdy * 0.88 };
        let vy = if (ux * 0.44).abs() > 0.01 { ux * 0.44 } else { 5.6 * p_ank.s };
        let z_boot = if spec.has_gown {
            topo_slot_z(-260.0, z_leg)
        } else {
            topo_slot_z(-225.0, z_leg)
        };
        emit(
            &format!("boot_{tag}"),
            oriented_ellipse_d((p_ank.x + p_toe.x) * 0.5, (p_ank.y + p_toe.y) * 0.5, ux, uy, -uy * 0.44, vy),
            Some(c.boot),
            z_boot,
            1.0,
            None,
            BlendMode::Normal,
        );
    }

    let skirt_swing = [spring[5] * 0.48, 0.0, -spring[4] * 0.42];
    emit(
        "lower_garment",
        project_3d_garment_frustum_d(
            &cam,
            root_pos,
            r_pelvis,
            6.0,
            spec.waist_r[0],
            spec.waist_r[1],
            eff_skirt_hem_y,
            spec.skirt_r[0],
            spec.skirt_r[1],
            2.0,
            skirt_swing,
            if spec.has_gown { 5.2 } else { 2.8 },
        ),
        Some(if spec.has_gown { c.secondary } else { c.primary }),
        topo_slot_z(-140.0, p_pelvis.z),
        1.0,
        Some((if spec.has_gown { c.sec_dark } else { c.primary_dark }, 2.3)),
        BlendMode::Normal,
    );

    let p_skirt_mid = cam.project(add3(root_pos, xf_vec3(r_pelvis, [0.0, eff_skirt_hem_y * 0.52, 4.0])));
    let sk_right = cam.transform_dir(xf_vec3(r_pelvis, [(spec.waist_r[0] + spec.skirt_r[0]) * 0.46, 0.0, 0.0]));
    let sk_up = cam.transform_dir(xf_vec3(r_pelvis, [0.0, eff_skirt_hem_y.abs() * 0.46, 0.0]));
    let sk_lu = light_cam[0] * if sk_right[0] >= 0.0 { 1.0 } else { -1.0 };
    emit(
        "garment_cel_shadow",
        crescent_shading_d(
            p_skirt_mid.x,
            p_skirt_mid.y,
            sk_right[0] * p_skirt_mid.s,
            -sk_right[1] * p_skirt_mid.s,
            sk_up[0] * p_skirt_mid.s,
            -sk_up[1] * p_skirt_mid.s,
            sk_lu,
            light_cam[1],
            false,
        ),
        Some([20, 14, 40, 52]),
        topo_slot_z(-136.0, p_pelvis.z),
        1.0,
        None,
        BlendMode::Normal,
    );
    emit(
        "garment_rim_light",
        crescent_shading_d(
            p_skirt_mid.x,
            p_skirt_mid.y,
            sk_right[0] * p_skirt_mid.s * 0.98,
            -sk_right[1] * p_skirt_mid.s * 0.98,
            sk_up[0] * p_skirt_mid.s * 0.98,
            -sk_up[1] * p_skirt_mid.s * 0.98,
            sk_lu,
            light_cam[1],
            true,
        ),
        Some(rim_color),
        topo_slot_z(-134.0, p_pelvis.z),
        0.38,
        None,
        BlendMode::Normal,
    );
    let p_waist_ao = cam.project(add3(root_pos, xf_vec3(r_pelvis, [0.0, 1.5, 4.0])));
    emit(
        "waist_ao",
        oriented_ellipse_d(p_waist_ao.x, p_waist_ao.y, spec.waist_r[0] * 0.96 * p_waist_ao.s, 0.0, 0.0, 4.2 * p_waist_ao.s),
        Some([16, 12, 30, 68]),
        topo_slot_z(-128.0, p_pelvis.z),
        1.0,
        None,
        BlendMode::Normal,
    );

    for (ptag, lon_deg) in [("L2", -38.0_f32), ("L", -17.0_f32), ("R", 17.0_f32), ("R2", 38.0_f32)] {
        let lon = lon_deg * DEG;
        let n_cam = cam.transform_dir(xf_vec3(r_pelvis, [lon.sin(), 0.12, lon.cos()]));
        if n_cam[2] > 0.10 {
            let top3 = add3(root_pos, xf_vec3(r_pelvis, [spec.waist_r[0] * 0.72 * lon.sin(), 0.0, spec.waist_r[1] * 0.9 * lon.cos() + 2.0]));
            let mid3 = add3(root_pos, xf_vec3(r_pelvis, [spec.skirt_r[0] * 0.55 * lon.sin(), eff_skirt_hem_y * 0.5, spec.skirt_r[1] * 0.72 * lon.cos() + 2.0]));
            let bot3 = add3(add3(root_pos, xf_vec3(r_pelvis, [spec.skirt_r[0] * 0.78 * lon.sin(), eff_skirt_hem_y * 0.93, spec.skirt_r[1] * 0.88 * lon.cos() + 2.0])), skirt_swing);
            let pt0 = cam.project(top3);
            let pt1 = cam.project(mid3);
            let pt2 = cam.project(bot3);
            emit(
                &format!("garment_pleat_{ptag}"),
                tapered_ribbon_d([pt0.x, pt0.y], [pt1.x, pt1.y], [pt2.x, pt2.y], 0.35 * pt0.s, 1.25 * pt1.s, 0.22 * pt2.s),
                Some(if spec.has_gown { c.sec_dark } else { c.primary_dark }),
                topo_slot_z(-132.0, p_pelvis.z),
                ((n_cam[2] - 0.10) * 2.0).clamp(0.0, 0.55),
                None,
                BlendMode::Normal,
            );
        }
    }

    emit(
        "torso",
        project_3d_garment_frustum_d(
            &cam,
            root_pos,
            r_spine,
            spec.spine_len - 2.0,
            spec.chest_r[0],
            spec.chest_r[1],
            2.0,
            spec.waist_r[0],
            spec.waist_r[1],
            0.0,
            [0.0, 0.0, 0.0],
            1.8,
        ),
        Some(c.primary),
        topo_slot_z(0.0, p_chest.z),
        1.0,
        Some((c.primary_dark, 2.3)),
        BlendMode::Normal,
    );
    let tr_right = cam.transform_dir(xf_vec3(r_spine, [spec.chest_r[0] * 0.9, 0.0, 0.0]));
    let tr_up = cam.transform_dir(xf_vec3(r_spine, [0.0, spec.spine_len * 0.44, 0.0]));
    emit(
        "torso_cel_shadow",
        crescent_shading_d(
            p_chest.x,
            p_chest.y,
            tr_right[0] * p_chest.s,
            -tr_right[1] * p_chest.s,
            tr_up[0] * p_chest.s,
            -tr_up[1] * p_chest.s,
            light_cam[0] * if tr_right[0] >= 0.0 { 1.0 } else { -1.0 },
            light_cam[1],
            false,
        ),
        Some([18, 12, 34, 42]),
        topo_slot_z(4.0, p_chest.z),
        1.0,
        None,
        BlendMode::Normal,
    );

    let chest_front_n = cam.transform_dir(xf_vec3(r_spine, [0.0, 0.0, 1.0]));
    if chest_front_n[2] > 0.08 {
        let p_panel = cam.project(add3(root_pos, xf_vec3(r_spine, [0.0, spec.spine_len * 0.52, spec.chest_r[1] * 0.82])));
        let pan_r = cam.transform_dir(xf_vec3(r_spine, [spec.chest_r[0] * 0.46, 0.0, 0.0]));
        let pan_u = cam.transform_dir(xf_vec3(r_spine, [0.0, spec.spine_len * 0.36, 0.0]));
        emit(
            "bodice_panel",
            oriented_ellipse_d(p_panel.x, p_panel.y, pan_r[0] * p_panel.s, -pan_r[1] * p_panel.s, pan_u[0] * p_panel.s, -pan_u[1] * p_panel.s),
            Some(if spec.has_gown { c.primary_dark } else { c.secondary }),
            topo_slot_z(8.0, p_panel.z),
            ((chest_front_n[2] - 0.08) * 1.8).clamp(0.0, 0.82),
            None,
            BlendMode::Normal,
        );
    }

    if spec.collar_style == "royal_high" {
        let hc3 = add3(neck_base, xf_vec3(r_spine, [0.0, 10.0, -7.0]));
        let p_hc = cam.project(hc3);
        let hc_r = cam.transform_dir(xf_vec3(r_spine, [spec.chest_r[0] * 1.48, 0.0, 0.0]));
        let hc_u = cam.transform_dir(xf_vec3(r_spine, [0.0, 15.0, -4.0]));
        emit(
            "royal_collar",
            oriented_ellipse_d(p_hc.x, p_hc.y, hc_r[0] * p_hc.s, -hc_r[1] * p_hc.s, hc_u[0] * p_hc.s, -hc_u[1] * p_hc.s),
            Some([244, 238, 248, 255]),
            topo_slot_z(-36.0, p_hc.z),
            1.0,
            Some((c.secondary, 1.8)),
            BlendMode::Normal,
        );
    }

    let p_collar = cam.project(add3(root_pos, xf_vec3(r_spine, [0.0, spec.spine_len - 4.0, 2.5])));
    let col_r = cam.transform_dir(xf_vec3(r_spine, [spec.chest_r[0] * 0.94, 0.0, 0.0]));
    let col_u = cam.transform_dir(xf_vec3(r_spine, [0.0, -5.8, 4.5]));
    emit(
        "collar",
        oriented_ellipse_d(p_collar.x, p_collar.y, col_r[0] * p_collar.s, -col_r[1] * p_collar.s, col_u[0] * p_collar.s, -col_u[1] * p_collar.s),
        Some(c.secondary),
        topo_slot_z(14.0, p_collar.z),
        1.0,
        Some((c.sec_dark, 1.2)),
        BlendMode::Normal,
    );
    // Tailored Waist Sash/Belt + Gleaming Buckle & Collar Brooch Gem
    let p_belt = cam.project(add3(root_pos, xf_vec3(r_spine, [0.0, 4.2, 2.2])));
    let belt_r = cam.transform_dir(xf_vec3(r_spine, [spec.waist_r[0] * 1.03, 0.0, 0.0]));
    let belt_u = cam.transform_dir(xf_vec3(r_spine, [0.0, 3.3, 2.0]));
    emit(
        "waist_belt",
        oriented_ellipse_d(p_belt.x, p_belt.y, belt_r[0] * p_belt.s, -belt_r[1] * p_belt.s, belt_u[0] * p_belt.s, -belt_u[1] * p_belt.s),
        Some(if spec.has_gown { c.sec_dark } else { c.boot }),
        topo_slot_z(16.0, p_chest.z),
        1.0,
        Some((c.primary_dark, 1.1)),
        BlendMode::Normal,
    );
    if chest_front_n[2] > 0.14 {
        let p_bkl = cam.project(add3(root_pos, xf_vec3(r_spine, [0.0, 4.4, spec.waist_r[1] * 0.96])));
        emit(
            "belt_buckle",
            oriented_ellipse_d(p_bkl.x, p_bkl.y, 3.6 * p_bkl.s, 0.0, 0.0, 2.8 * p_bkl.s),
            Some([244, 206, 108, 255]),
            topo_slot_z(18.0, p_chest.z),
            ((chest_front_n[2] - 0.14) * 2.4).clamp(0.0, 0.95),
            Some(([142, 98, 28, 240], 1.1)),
            BlendMode::Normal,
        );
        let p_brooch = cam.project(add3(root_pos, xf_vec3(r_spine, [0.0, spec.spine_len - 7.0, spec.chest_r[1] * 0.88])));
        emit(
            "collar_gem",
            oriented_ellipse_d(p_brooch.x, p_brooch.y, 2.5 * p_brooch.s, 0.0, 0.0, 3.1 * p_brooch.s),
            Some(if spec.has_gown { [226, 48, 78, 255] } else { [242, 198, 92, 255] }),
            topo_slot_z(20.0, p_collar.z),
            ((chest_front_n[2] - 0.14) * 2.4).clamp(0.0, 0.95),
            Some(([255, 242, 210, 230], 1.0)),
            BlendMode::Normal,
        );
    }

    // Deep-rooted neck column (`-4.5px` inside collar up to `68%` into head_center) prevents detached floating heads!
    let neck_root = add3(neck_base, xf_vec3(r_spine, [0.0, -4.5, 0.0]));
    let neck_top = lerp3(neck_base, head_center, 0.68);
    let p_neck = cam.project(lerp3(neck_root, neck_top, 0.5));
    let z_neck_slot = topo_slot_z(26.0, p_neck.z);
    emit(
        "neck",
        project_2bone_limb_d(&cam, neck_root, lerp3(neck_root, neck_top, 0.5), neck_top, 7.6, 7.0, 6.8),
        Some(c.skin_shade),
        z_neck_slot,
        1.0,
        None,
        BlendMode::Normal,
    );
    let p_chin_ao = cam.project(lerp3(neck_root, neck_top, 0.80));
    emit(
        "chin_neck_ao",
        oriented_ellipse_d(p_chin_ao.x, p_chin_ao.y, 7.4 * p_chin_ao.s, 0.0, 0.0, 3.6 * p_chin_ao.s),
        Some([72, 42, 48, 86]),
        z_neck_slot + 1.0,
        1.0,
        None,
        BlendMode::Normal,
    );

    let has_active_prop = track
        .get("sockets")
        .and_then(|s| s.as_array())
        .is_some_and(|arr| {
            arr.iter().any(|it| {
                let f = it.get("from").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
                let t = it.get("to").and_then(|x| x.as_f64()).unwrap_or(1e9) as f32;
                local_time >= f && local_time <= t
            })
        });

    let p_foot_mid = {
        let fl = cam.project(leg_l.2);
        let fr = cam.project(leg_r.2);
        Rig3DSocket2D {
            x: (fl.x + fr.x) * 0.5,
            y: (fl.y + fr.y) * 0.5,
            z: topo_slot_z(-225.0, (fl.z + fr.z) * 0.5),
            rot: 0.0,
            s: (fl.s + fr.s) * 0.5,
        }
    };
    sockets.insert("feet".to_string(), p_foot_mid);

    for (tag, arm, t_sign, req_hpose) in [
        ("L", arm_l, -1.0_f32, pose.hand_l_pose.as_str()),
        ("R", arm_r, 1.0_f32, pose.hand_r_pose.as_str()),
    ] {
        let z_sh = cam.project(arm.0).z;
        let z_arm = cam.project(lerp3(arm.1, arm.2, 0.55)).z;
        let z_hand = cam.project(arm.3).z;
        // Classify far vs near arm in 3/4 turns so the back arm tucks cleanly behind torso (`-320`) while the lead/front arm sits cleanly in front (`+520`)!
        let is_far_arm = z_sh < p_chest.z - 5.5 && z_hand < p_chest.z + 4.0;
        let arm_slot_base = if is_far_arm { -320.0 } else { 520.0 };

        // Tailored Upper-Shoulder Puff / Sleeve Cap + Auto-Patch Dual-Pass Union when same material (`!spec.has_gown`)!
        let sleeve_end = lerp3(arm.0, arm.1, if spec.has_gown { 0.44 } else { 0.36 });
        let sleeve_mid = lerp3(arm.0, sleeve_end, 0.5);
        let sleeve_d = project_2bone_limb_d(
            &cam,
            arm.0,
            sleeve_mid,
            sleeve_end,
            if spec.has_gown { 9.2 } else { 8.6 },
            if spec.has_gown { 8.8 } else { 8.0 },
            7.5,
        );
        let arm_d = project_2bone_limb_d(&cam, lerp3(arm.0, arm.1, 0.16), arm.1, arm.2, 7.4, 6.2, 4.9);
        if spec.has_gown {
            emit(
                &format!("sleeve_cap_{tag}"),
                sleeve_d,
                Some(c.secondary),
                topo_slot_z(arm_slot_base - 4.0, z_sh),
                1.0,
                Some((c.sec_dark, 1.6)),
                BlendMode::Normal,
            );
            emit(
                &format!("arm_{tag}"),
                arm_d,
                Some(c.primary),
                topo_slot_z(arm_slot_base, z_arm),
                1.0,
                Some((c.primary_dark, 1.85)),
                BlendMode::Normal,
            );
        } else {
            emit(
                &format!("sleeve_cap_ink_{tag}"),
                sleeve_d.clone(),
                Some(c.primary),
                topo_slot_z(arm_slot_base - 5.0, z_sh),
                1.0,
                Some((c.primary_dark, 3.2)),
                BlendMode::Normal,
            );
            emit(
                &format!("arm_ink_{tag}"),
                arm_d.clone(),
                Some(c.primary),
                topo_slot_z(arm_slot_base - 4.5, z_arm),
                1.0,
                Some((c.primary_dark, 3.5)),
                BlendMode::Normal,
            );
            emit(
                &format!("sleeve_cap_{tag}"),
                sleeve_d,
                Some(c.primary),
                topo_slot_z(arm_slot_base - 1.0, z_sh),
                1.0,
                None,
                BlendMode::Normal,
            );
            emit(
                &format!("arm_{tag}"),
                arm_d,
                Some(c.primary),
                topo_slot_z(arm_slot_base, z_arm),
                1.0,
                None,
                BlendMode::Normal,
            );
        }
        if arm.5 > 36.0 {
            let crease_alpha = ((arm.5 - 36.0) / 55.0).clamp(0.0, 0.58);
            emit(
                &format!("arm_crease_{tag}"),
                project_joint_crease_d(&cam, arm.0, arm.1, arm.2, 6.1),
                None,
                topo_slot_z(arm_slot_base + 8.0, z_arm),
                crease_alpha,
                Some((c.primary_dark, 1.35)),
                BlendMode::Normal,
            );
        }
        let p_wr = cam.project(arm.2);
        emit(
            &format!("cuff_{tag}"),
            oriented_ellipse_d(p_wr.x, p_wr.y, 5.4 * p_wr.s, 0.0, 0.0, 4.4 * p_wr.s),
            Some(c.secondary),
            topo_slot_z(arm_slot_base + 18.0, z_hand),
            1.0,
            Some((c.sec_dark, 1.1)),
            BlendMode::Normal,
        );
        let p_hd = cam.project(arm.3);
        let fa_dir = cam.transform_dir(xf_vec3(arm.4, [0.0, -6.4, 0.0]));
        let (hux, huy) = if fa_dir[0].hypot(fa_dir[1]) > 1.2 {
            (fa_dir[0] * p_hd.s, -fa_dir[1] * p_hd.s)
        } else {
            (6.0 * p_hd.s, 0.0)
        };
        let hlen = hux.hypot(huy).max(3.5);
        let hvx = (-huy / hlen) * 5.2 * p_hd.s;
        let hvy = (hux / hlen) * 5.2 * p_hd.s;

        // 8-Pose Articulated Expressive Hand Swap Library (`relaxed|open|graceful|point|fist|cup|grip|clutch`)
        let eff_hpose = if req_hpose != "auto" && !req_hpose.is_empty() {
            req_hpose
        } else if has_active_prop && tag == "R" {
            "grip"
        } else if arm.5 > 82.0 {
            "clutch"
        } else if arm.5 > 38.0 {
            if spec.has_gown { "graceful" } else { "open" }
        } else {
            "relaxed"
        };

        let hand_line = [
            ((c.skin_shade[0] as f32) * 0.74).round() as u8,
            ((c.skin_shade[1] as f32) * 0.68).round() as u8,
            ((c.skin_shade[2] as f32) * 0.70).round() as u8,
            235,
        ];
        let (f_ext, f_spread, th_mul) = match eff_hpose {
            "open" => (1.30, 1.15, 0.95),
            "graceful" => (1.26, 0.94, 0.85),
            "point" => (0.80, 0.74, 0.55),
            "fist" | "grip" => (0.76, 0.86, 0.50),
            "cup" | "clutch" => (0.98, 0.90, 0.70),
            _ => (1.08, 0.88, 0.74),
        };
        let px = p_hd.x + hux * (f_ext - 1.0) * 0.32;
        let py = p_hd.y + huy * (f_ext - 1.0) * 0.32;
        let hand_z_base = topo_slot_z(arm_slot_base + 28.0, z_hand);
        let palm_d = sculpted_portrait_head_d(
            px,
            py,
            hvx * f_spread,
            hvy * f_spread,
            hux * f_ext,
            huy * f_ext,
            0.18 * t_sign,
            if eff_hpose == "fist" || eff_hpose == "grip" { 1.15 } else { 0.72 },
        );
        let idx_d = if eff_hpose == "point" {
            let p_idx0 = [p_hd.x + hux * 0.35 + hvx * 0.35 * t_sign, p_hd.y + huy * 0.35 + hvy * 0.35 * t_sign];
            let p_idx1 = [p_hd.x + hux * 1.05 + hvx * 0.38 * t_sign, p_hd.y + huy * 1.05 + hvy * 0.38 * t_sign];
            let p_idx2 = [p_hd.x + hux * 1.65 + hvx * 0.34 * t_sign, p_hd.y + huy * 1.65 + hvy * 0.34 * t_sign];
            Some(tapered_ribbon_d(p_idx0, p_idx1, p_idx2, 1.55 * p_hd.s, 1.25 * p_hd.s, 0.75 * p_hd.s))
        } else {
            None
        };
        let th0 = [p_hd.x - hux * 0.35 + hvx * 0.45 * t_sign, p_hd.y - huy * 0.35 + hvy * 0.45 * t_sign];
        let th1 = [p_hd.x + hux * 0.12 + hvx * (0.88 * th_mul) * t_sign, p_hd.y + huy * 0.12 + hvy * (0.88 * th_mul) * t_sign];
        let th2 = [p_hd.x + hux * 0.56 + hvx * (1.05 * th_mul) * t_sign, p_hd.y + huy * 0.56 + hvy * (1.05 * th_mul) * t_sign];
        let thumb_d = tapered_ribbon_d(th0, th1, th2, 1.75 * p_hd.s, 1.45 * p_hd.s, 0.85 * p_hd.s);

        // ToonBoom Harmony Auto-Patch Dual-Pass Union:
        // Pass 1 (`hand_z_base`): outer contour ink underlay (`stroke = 2.4px`)
        // Pass 2 (`hand_z_base + 1.0`): unified stroke-free skin interior (`palm ∪ finger_idx ∪ thumb`) -> ZERO internal sticker seams!
        emit(
            &format!("hand_ink_{tag}"),
            palm_d.clone(),
            Some(c.skin),
            hand_z_base,
            1.0,
            Some((hand_line, 2.4)),
            BlendMode::Normal,
        );
        if let Some(ref fd) = idx_d {
            emit(
                &format!("finger_idx_ink_{tag}"),
                fd.clone(),
                Some(c.skin),
                hand_z_base + 0.1,
                1.0,
                Some((hand_line, 2.1)),
                BlendMode::Normal,
            );
        }
        emit(
            &format!("thumb_ink_{tag}"),
            thumb_d.clone(),
            Some(c.skin),
            hand_z_base + 0.2,
            1.0,
            Some((hand_line, 2.1)),
            BlendMode::Normal,
        );

        emit(
            &format!("hand_{tag}"),
            palm_d,
            Some(c.skin),
            hand_z_base + 1.0,
            1.0,
            None,
            BlendMode::Normal,
        );
        if let Some(fd) = idx_d {
            emit(
                &format!("finger_idx_{tag}"),
                fd,
                Some(c.skin),
                hand_z_base + 1.2,
                1.0,
                None,
                BlendMode::Normal,
            );
        } else if eff_hpose != "fist" && eff_hpose != "grip" {
            for f_off in [-0.28_f32, 0.24_f32] {
                let fs0 = [px + hux * 0.34 + hvx * f_off, py + huy * 0.34 + hvy * f_off];
                let fs1 = [px + hux * (0.84 * f_ext) + hvx * (f_off * 0.88), py + huy * (0.84 * f_ext) + hvy * (f_off * 0.88)];
                emit(
                    &format!("hand_fsep_{tag}_{}", if f_off < 0.0 { "a" } else { "b" }),
                    format!("M {:.1},{:.1} L {:.1},{:.1}", fs0[0], fs0[1], fs1[0], fs1[1]),
                    None,
                    hand_z_base + 2.0,
                    0.52,
                    Some((hand_line, 0.9)),
                    BlendMode::Normal,
                );
            }
        }
        emit(
            &format!("thumb_{tag}"),
            thumb_d,
            Some(c.skin),
            hand_z_base + 1.4,
            1.0,
            None,
            BlendMode::Normal,
        );
        let sock = Rig3DSocket2D {
            x: p_hd.x,
            y: p_hd.y,
            z: hand_z_base + 8.0,
            rot: huy.atan2(hux).to_degrees(),
            s: p_hd.s,
        };
        sockets.insert(format!("hand_{}", tag.to_lowercase()), sock);
        sockets.insert(format!("arm_{}", tag.to_lowercase()), sock);
    }

    // Head, Cel-Shading, Flowing Locks & Spherical Face (Strict Topological Face Stack `200..380`)
    let p_head = cam.project(head_center);
    let h_right_cam = cam.transform_dir(xf_vec3(r_head, [1.0, 0.0, 0.0]));
    let h_up_cam = cam.transform_dir(xf_vec3(r_head, [0.0, 1.0, 0.0]));
    let h_fwd_cam = cam.transform_dir(xf_vec3(r_head, [0.0, 0.0, 1.0]));
    // Strict front-hemisphere facial mask: prevents eyeballs/lashes/mouth from poking out behind >86° back-turned heads!
    let face_hemi = ((h_fwd_cam[2] + 0.02) / 0.28).clamp(0.0, 1.0);

    let up2x = h_up_cam[0];
    let up2y = -h_up_cam[1];
    let up2_len = up2x.hypot(up2y);
    let (head_ux, head_uy, head_vx, head_vy) = if up2_len > 0.15 {
        let nyx = up2x / up2_len;
        let nyy = up2y / up2_len;
        let nxx = -nyy;
        let nxy = nyx;
        let ry2d = (spec.head_ry * up2_len + spec.head_rz * (1.0 - up2_len)) * p_head.s;
        let rx2d = (spec.head_rx * (h_right_cam[0] * nxx - h_right_cam[1] * nxy).abs()
            + spec.head_rz * (h_fwd_cam[0] * nxx - h_fwd_cam[1] * nxy).abs())
            * p_head.s;
        let rx_c = rx2d.max(spec.head_rx * 0.88 * p_head.s);
        (nxx * rx_c, nxy * rx_c, nyx * ry2d, nyy * ry2d)
    } else {
        (spec.head_rx * p_head.s, 0.0, 0.0, -spec.head_rz * p_head.s)
    };

    sockets.insert(
        "head".to_string(),
        Rig3DSocket2D { x: p_head.x, y: p_head.y, z: topo_slot_z(200.0, p_head.z), rot: 0.0, s: p_head.s },
    );
    sockets.insert(
        "torso".to_string(),
        Rig3DSocket2D { x: p_chest.x, y: p_chest.y, z: topo_slot_z(0.0, p_chest.z), rot: 0.0, s: p_chest.s },
    );

    let yaw_sin = h_fwd_cam[0].clamp(-1.0, 1.0);
    let hair_outline = [
        ((c.hair[0] as f32) * 0.52).round() as u8,
        ((c.hair[1] as f32) * 0.50).round() as u8,
        ((c.hair[2] as f32) * 0.56).round() as u8,
        242,
    ];
    // Short cropped male hair (`short_tousled`) stays strictly above the jawline (`y_off = +4.5`, `vy * 0.82`)
    // AND all `back_hair` is topologically pinned to `-480` behind neck, collar, and torso (suppressed when wearing a full `hood`!).
    let is_short_crop = spec.hair_style == "short_tousled";
    let is_hooded = spec.headgear == "hood";
    let bh_offset_y = if is_short_crop { 4.5 } else { -7.0 };
    let p_back_hair = cam.project(add3(head_center, xf_vec3(r_hair, [0.0, bh_offset_y, -6.5])));
    let (bh_sx, bh_sy) = if spec.hair_style == "bob_locks" || spec.hair_style == "long_waves" {
        (1.36, 1.42)
    } else if is_short_crop {
        (1.06, 0.84)
    } else {
        (1.15, 1.12)
    };
    if !is_hooded {
        emit(
            "back_hair",
            sculpted_portrait_head_d(
                p_back_hair.x,
                p_back_hair.y,
                head_ux * bh_sx,
                head_uy * bh_sx,
                head_vx * bh_sy,
                head_vy * bh_sy,
                -yaw_sin * 0.45,
                if is_short_crop { 0.88 } else { 1.14 },
            ),
            Some(c.hair),
            topo_slot_z(-480.0, p_back_hair.z),
            1.0,
            Some((hair_outline, 2.0)),
            BlendMode::Normal,
        );
        if spec.hair_style == "bob_locks" || spec.hair_style == "long_waves" {
            for (st_tag, sgn) in [("L", -1.0_f32), ("R", 1.0_f32)] {
                let pl = cam.project(add3(head_center, xf_vec3(r_hair, [sgn * spec.head_rx * 0.92, -spec.head_ry * 0.85, -7.5])));
                emit(
                    &format!("back_hair_plume_{st_tag}"),
                    oriented_ellipse_d(pl.x, pl.y, head_ux * 0.52, head_uy * 0.52, head_vx * 0.78, head_vy * 0.78),
                    Some(c.hair),
                    topo_slot_z(-486.0, p_back_hair.z),
                    1.0,
                    Some((hair_outline, 1.6)),
                    BlendMode::Normal,
                );
            }
        }
    }

    let chin_taper = match spec.face_shape.as_str() {
        "oval_maiden" => 0.58,
        "regal_cheek" => 0.64,
        "chiseled_hero" => 0.90,
        "round_child" => 0.98,
        "kind_elder" => 0.82,
        _ => {
            if spec.collar_style == "royal_high" {
                0.64
            } else if spec.has_gown && spec.beard == "none" {
                0.58
            } else if spec.hip_y < 105.0 {
                0.92
            } else {
                0.86
            }
        }
    };

    let skin_outline = [
        ((c.skin_shade[0] as f32) * 0.74).round() as u8,
        ((c.skin_shade[1] as f32) * 0.66).round() as u8,
        ((c.skin_shade[2] as f32) * 0.68).round() as u8,
        242,
    ];
    for (etag, esgn) in [("L", -1.0_f32), ("R", 1.0_f32)] {
        let ear_pt = cam.project(add3(head_center, xf_vec3(r_head, [esgn * spec.head_rx * 0.98, -spec.head_ry * 0.08, -1.5])));
        let ear_n = cam.transform_dir(xf_vec3(r_head, [esgn * 0.92, 0.0, 0.38]));
        if ear_n[2] > -0.25 && face_hemi > 0.05 && spec.headgear != "hood" {
            let ez = if ear_n[2] > 0.18 {
                topo_slot_z(204.0, p_head.z)
            } else {
                topo_slot_z(186.0, p_head.z)
            };
            emit(
                &format!("ear_{etag}"),
                oriented_ellipse_d(ear_pt.x, ear_pt.y, head_ux * 0.15, head_uy * 0.15, head_vx * 0.23, head_vy * 0.23),
                Some(c.skin),
                ez,
                face_hemi,
                Some((skin_outline, 1.3)),
                BlendMode::Normal,
            );
            emit(
                &format!("ear_inner_{etag}"),
                oriented_ellipse_d(ear_pt.x - head_ux * 0.02 * esgn, ear_pt.y, head_ux * 0.08, head_uy * 0.08, head_vx * 0.12, head_vy * 0.12),
                Some(c.skin_shade),
                ez + 0.5,
                0.85 * face_hemi,
                None,
                BlendMode::Normal,
            );
        }
    }

    let z_head_slot = topo_slot_z(200.0, p_head.z);
    emit(
        "head_base",
        sculpted_portrait_head_d(p_head.x, p_head.y, head_ux, head_uy, head_vx, head_vy, yaw_sin, chin_taper),
        Some(c.skin),
        z_head_slot,
        1.0,
        Some((skin_outline, 1.85)),
        BlendMode::Normal,
    );

    let u_norm = norm2([head_ux, head_uy], [1.0, 0.0]);
    let v_norm = norm2([head_vx, head_vy], [0.0, -1.0]);
    let l2x = light_cam[0];
    let l2y = -light_cam[1];
    let h_lu = l2x * u_norm[0] + l2y * u_norm[1];
    let h_lv = l2x * v_norm[0] + l2y * v_norm[1];
    emit(
        "head_sss_band",
        crescent_shading_d(p_head.x, p_head.y, head_ux * 0.90, head_uy * 0.90, head_vx * 0.90, head_vy * 0.90, h_lu, h_lv, false),
        Some([238, 108, 96, 26]),
        z_head_slot + 2.0,
        1.0,
        None,
        BlendMode::Normal,
    );
    emit(
        "head_cel_shadow",
        crescent_shading_d(p_head.x, p_head.y, head_ux * 0.96, head_uy * 0.96, head_vx * 0.96, head_vy * 0.96, h_lu, h_lv, false),
        Some([182, 132, 138, 38]),
        z_head_slot + 3.0,
        1.0,
        None,
        BlendMode::Normal,
    );
    emit(
        "head_bounce_light",
        crescent_shading_d(p_head.x, p_head.y, head_ux * 0.96, head_uy * 0.96, head_vx * 0.96, head_vy * 0.96, 0.0, 1.0, true),
        Some(rim_color),
        z_head_slot + 4.0,
        0.24,
        None,
        BlendMode::Normal,
    );
    emit(
        "head_rim_light",
        crescent_shading_d(p_head.x, p_head.y, head_ux * 0.985, head_uy * 0.985, head_vx * 0.985, head_vy * 0.985, h_lu, h_lv, true),
        Some(rim_color),
        z_head_slot + 5.0,
        0.58,
        None,
        BlendMode::Normal,
    );

    let eval_surf = |lon_deg: f32, lat_deg: f32, protrude: f32| {
        let (slon, clon) = (lon_deg * DEG).sin_cos();
        let (slat, clat) = (lat_deg * DEG).sin_cos();
        let lp = [
            spec.head_rx * clat * slon * protrude,
            spec.head_ry * slat * protrude,
            spec.head_rz * clat * clon * protrude,
        ];
        let proj = cam.project(add3(head_center, xf_vec3(r_head, lp)));
        let n_local = norm3([(clat * slon) / spec.head_rx, slat / spec.head_ry, (clat * clon) / spec.head_rz]);
        let n_cam = cam.transform_dir(xf_vec3(r_head, n_local));
        let t_lon = cam.transform_dir(xf_vec3(r_head, [clon, 0.0, -slon]));
        let t_lat = cam.transform_dir(xf_vec3(r_head, [-slat * slon, clat, -slat * clon]));
        let facing = n_cam[2];
        // Tightened front-hemisphere surface falloff so features never wrap past silhouette rim!
        let vis = (((facing - 0.08) / 0.24).clamp(0.0, 1.0)) * face_hemi;
        (proj, facing, vis, [t_lon[0], -t_lon[1]], [t_lat[0], -t_lat[1]])
    };

    // Temple side-locks drape cleanly outside the cheeks when upright, and tuck back behind the pillows when `lying_supine`!
    if !is_short_crop && supine_ratio < 0.45 && spec.headgear != "hood" {
        for (tag, sgn) in [("L", -1.0_f32), ("R", 1.0_f32)] {
            let (la, _, vis, _, _) = eval_surf(sgn * 76.0, 26.0, 1.05);
            if vis > 0.05 {
                let p_tip = cam.project(add3(
                    head_center,
                    xf_vec3(r_hair, [sgn * spec.head_rx * 1.14, -spec.head_ry * 0.78, -2.5]),
                ));
                let dx = p_tip.x - la.x;
                let dy = p_tip.y - la.y;
                let nx = -dy * 0.30 * sgn;
                let ny = dx * 0.30 * sgn;
                emit(
                    &format!("side_lock_{tag}"),
                    format!(
                        "M {:.1},{:.1} C {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} C {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} Z",
                        la.x - nx * 0.7, la.y - ny * 0.7,
                        la.x + dx * 0.45 - nx * 0.95, la.y + dy * 0.45 - ny * 0.95, p_tip.x - dx * 0.2 - nx * 0.4, p_tip.y - dy * 0.2 - ny * 0.4, p_tip.x, p_tip.y,
                        p_tip.x - dx * 0.15 + nx * 0.55, p_tip.y - dy * 0.15 + ny * 0.55, la.x + dx * 0.35 + nx * 0.85, la.y + dy * 0.35 + ny * 0.85, la.x + nx * 0.5, la.y + ny * 0.5
                    ),
                    Some(c.hair),
                    topo_slot_z(332.0, la.z),
                    vis * (1.0 - supine_ratio * 2.0).clamp(0.0, 1.0),
                    None,
                    BlendMode::Normal,
                );
            }
        }
    }

    let (fh, fh_facing, fh_vis, _, _) = eval_surf(0.0, 54.0, 1.03);
    let fh_alpha = ((fh_facing + 0.35) / 0.38).clamp(0.0, 1.0);
    let fh_x = p_head.x + head_vx * 0.80 + head_ux * (yaw_sin * 0.05);
    let fh_y = p_head.y + head_vy * 0.80 + head_uy * (yaw_sin * 0.05);
    if !is_hooded {
        emit(
            "front_hair",
            oriented_ellipse_d(fh_x, fh_y, head_ux * 1.04, head_uy * 1.04, head_vx * 0.27, head_vy * 0.27),
            Some(c.hair),
            topo_slot_z(340.0, fh.z),
            fh_alpha,
            Some((hair_outline, 1.3)),
            BlendMode::Normal,
        );
        // High parted side-swept storybook bangs (`v2 >= 0.36`, NEVER covering the eyes or brows!)
        let bang_specs: [(&str, f32, f32, f32, f32); 3] = if spec.hair_style == "updo_locks" {
            [("L", -0.44, 0.56, -0.92, 0.36), ("C", -0.14, 0.68, 0.06, 0.52), ("R", 0.44, 0.56, 0.92, 0.36)]
        } else if is_short_crop {
            [("L", -0.46, 0.60, -0.78, 0.42), ("C", -0.08, 0.62, 0.14, 0.46), ("R", 0.44, 0.58, 0.78, 0.42)]
        } else {
            [("L", -0.36, 0.58, -0.90, 0.34), ("C", -0.12, 0.66, 0.16, 0.48), ("R", 0.38, 0.58, 0.90, 0.36)]
        };
        for (btag, u0, v0, u2, v2) in bang_specs {
            let p0 = [p_head.x + head_ux * u0 + head_vx * (v0 + 0.24), p_head.y + head_uy * u0 + head_vy * (v0 + 0.24)];
            let p1 = [p_head.x + head_ux * ((u0 + u2) * 0.52) + head_vx * ((v0 + v2) * 0.54 + 0.10), p_head.y + head_uy * ((u0 + u2) * 0.52) + head_vy * ((v0 + v2) * 0.54 + 0.10)];
            let p2 = [p_head.x + head_ux * u2 + head_vx * v2, p_head.y + head_uy * u2 + head_vy * v2];
            emit(
                &format!("bang_clump_{btag}"),
                tapered_ribbon_d(p0, p1, p2, 5.2 * p_head.s, 3.8 * p_head.s, 0.75 * p_head.s),
                Some(c.hair),
                topo_slot_z(342.0, fh.z),
                fh_alpha,
                None,
                BlendMode::Normal,
            );
        }
        if let Some(h_hi) = c.hair_hi {
            if fh_vis > 0.18 {
                emit(
                    "hair_shine",
                    crescent_shading_d(fh_x - head_vx * 0.04, fh_y - head_vy * 0.04, head_ux * 0.66, head_uy * 0.66, head_vx * 0.14, head_vy * 0.14, 0.0, -1.0, true),
                    Some(h_hi),
                    topo_slot_z(345.0, fh.z),
                    fh_vis * 0.55,
                    None,
                    BlendMode::Normal,
                );
            }
        }
    }

    let (crown_top, _, _, _, _) = eval_surf(0.0, 78.0, 1.12);
    let hg_slot = topo_slot_z(360.0, crown_top.z);
    match spec.headgear.as_str() {
        "ribbon_bow" => {
            // Flared butterfly ribbon bow wings + center knot (never 3 concentric target ovals!)
            let bow_l_mid = [crown_top.x - head_ux * 0.24 + head_vx * 0.08, crown_top.y - head_uy * 0.24 + head_vy * 0.08];
            let bow_l_tip = [crown_top.x - head_ux * 0.52 + head_vx * 0.16, crown_top.y - head_uy * 0.52 + head_vy * 0.16];
            let bow_r_mid = [crown_top.x + head_ux * 0.24 + head_vx * 0.08, crown_top.y + head_uy * 0.24 + head_vy * 0.08];
            let bow_r_tip = [crown_top.x + head_ux * 0.52 + head_vx * 0.16, crown_top.y + head_uy * 0.52 + head_vy * 0.16];
            let kc = [crown_top.x, crown_top.y];
            emit(
                "headgear_bow_l",
                tapered_ribbon_d(kc, bow_l_mid, bow_l_tip, 2.2 * crown_top.s, 6.2 * crown_top.s, 4.4 * crown_top.s),
                Some([218, 38, 62, 255]),
                hg_slot,
                1.0,
                Some(([128, 18, 32, 235], 1.3)),
                BlendMode::Normal,
            );
            emit(
                "headgear_bow_r",
                tapered_ribbon_d(kc, bow_r_mid, bow_r_tip, 2.2 * crown_top.s, 6.2 * crown_top.s, 4.4 * crown_top.s),
                Some([218, 38, 62, 255]),
                hg_slot,
                1.0,
                Some(([128, 18, 32, 235], 1.3)),
                BlendMode::Normal,
            );
            emit(
                "headgear",
                oriented_ellipse_d(crown_top.x, crown_top.y, head_ux * 0.14, head_uy * 0.14, head_vx * 0.15, head_vy * 0.15),
                Some([242, 62, 84, 255]),
                hg_slot + 2.0,
                1.0,
                Some(([128, 18, 32, 240], 1.3)),
                BlendMode::Normal,
            );
        }
        "crown" => {
            emit(
                "headgear",
                project_3d_garment_frustum_d(&cam, head_center, r_head, spec.head_ry * 1.24, 15.5, 14.5, spec.head_ry * 0.82, 14.5, 13.5, 0.0, [0.0; 3], -2.6),
                Some(c.secondary),
                hg_slot,
                1.0,
                Some((c.sec_dark, 1.5)),
                BlendMode::Normal,
            );
            for (si, su, sh_h) in [("c", 0.0_f32, 0.48_f32), ("l", -0.36_f32, 0.34_f32), ("r", 0.36_f32, 0.34_f32)] {
                let sp_base = [crown_top.x + head_ux * su, crown_top.y + head_uy * su];
                let sp_mid = [sp_base[0] + head_vx * (sh_h * 0.5), sp_base[1] + head_vy * (sh_h * 0.5)];
                let sp_tip = [sp_base[0] + head_vx * sh_h, sp_base[1] + head_vy * sh_h];
                emit(
                    &format!("crown_spire_{si}"),
                    tapered_ribbon_d(sp_base, sp_mid, sp_tip, 3.6 * crown_top.s, 2.2 * crown_top.s, 0.4 * crown_top.s),
                    Some(c.secondary),
                    hg_slot + 2.0,
                    1.0,
                    Some((c.sec_dark, 1.1)),
                    BlendMode::Normal,
                );
            }
            emit(
                "crown_gem",
                oriented_ellipse_d(crown_top.x + head_vx * 0.08, crown_top.y + head_vy * 0.08, 2.1 * crown_top.s, 0.0, 0.0, 2.7 * crown_top.s),
                Some([218, 34, 68, 255]),
                hg_slot + 4.0,
                1.0,
                None,
                BlendMode::Normal,
            );
        }
        "pointed_cap" | "feather_beret" => {
            let is_cap = spec.headgear == "pointed_cap";
            let cap_swing = [spring[1] * 0.42, 0.0, -spring[0] * 0.35];
            emit(
                "headgear",
                project_3d_garment_frustum_d(
                    &cam,
                    head_center,
                    r_hair,
                    spec.head_ry * if is_cap { 1.98 } else { 1.42 },
                    if is_cap { 5.0 } else { 19.0 },
                    if is_cap { 5.0 } else { 17.0 },
                    spec.head_ry * 0.62,
                    spec.head_rx * 1.06,
                    spec.head_rz * 1.06,
                    -2.0,
                    cap_swing,
                    2.0,
                ),
                Some(if is_cap { c.primary } else { c.cape }),
                hg_slot,
                1.0,
                Some((c.primary_dark, 1.6)),
                BlendMode::Normal,
            );
            if !is_cap {
                // Jaunty storybook side feather plume on `feather_beret`!
                let fp0 = [crown_top.x + head_ux * 0.52, crown_top.y + head_uy * 0.52];
                let fp1 = [fp0[0] + head_ux * 0.42 + head_vx * 0.45, fp0[1] + head_uy * 0.42 + head_vy * 0.45];
                let fp2 = [fp0[0] + head_ux * 0.78 + head_vx * 0.88, fp0[1] + head_uy * 0.78 + head_vy * 0.88];
                emit(
                    "headgear_feather",
                    tapered_ribbon_d(fp0, fp1, fp2, 1.6 * crown_top.s, 3.4 * crown_top.s, 0.4 * crown_top.s),
                    Some([238, 86, 68, 255]),
                    hg_slot + 3.0,
                    1.0,
                    None,
                    BlendMode::Normal,
                );
            }
        }
        "brimmed_hat" => {
            let (brim_c, _, _, _, _) = eval_surf(0.0, 58.0, 1.04);
            emit(
                "headgear_brim",
                oriented_ellipse_d(p_head.x + head_vx * 0.68, p_head.y + head_vy * 0.68, head_ux * 1.48, head_uy * 1.48, head_vx * 0.22, head_vy * 0.22),
                Some(c.primary_dark),
                topo_slot_z(358.0, brim_c.z),
                1.0,
                Some((c.sec_dark, 1.5)),
                BlendMode::Normal,
            );
            emit(
                "headgear",
                project_3d_garment_frustum_d(&cam, head_center, r_hair, spec.head_ry * 1.62, 11.0, 10.0, spec.head_ry * 0.64, spec.head_rx * 0.96, spec.head_rz * 0.96, -1.0, [0.0; 3], 1.5),
                Some(c.primary),
                hg_slot + 2.0,
                1.0,
                Some((c.primary_dark, 1.5)),
                BlendMode::Normal,
            );
        }
        "hood" => {
            let hood_col = c.cape;
            let hood_rim = c.cape_dark.unwrap_or([24, 18, 32, 255]);
            // Cohesive outer hood shroud behind head (`-475`) + arched draped cowl visor wrapping forehead (`+364`)
            emit(
                "headgear",
                sculpted_portrait_head_d(p_head.x, p_head.y - head_vy * 0.10, head_ux * 1.30, head_uy * 1.30, head_vx * 1.32, head_vy * 1.32, -yaw_sin * 0.3, 1.16),
                Some(hood_col),
                topo_slot_z(-475.0, p_head.z),
                1.0,
                Some((hood_rim, 1.8)),
                BlendMode::Normal,
            );
            emit(
                "headgear_cowl",
                crescent_shading_d(p_head.x, p_head.y + head_vy * 0.14, head_ux * 1.24, head_uy * 1.24, head_vx * 1.14, head_vy * 1.14, 0.0, -1.0, false),
                Some(hood_col),
                hg_slot + 4.0,
                1.0,
                Some((hood_rim, 1.5)),
                BlendMode::Normal,
            );
        }
        _ => {}
    }

    // Lower-jaw beard slotted at `265` (BELOW `mouth` at `285`) and anchored lower (`lat = -37°`) so lips & lip-sync are ALWAYS 100% readable!
    if !spec.beard.is_empty() && spec.beard != "none" {
        let (bd, bd_facing, _, _, _) = eval_surf(0.0, -37.0, 1.08);
        let is_gt = spec.beard == "goatee";
        let bs = if is_gt { 0.36 } else { 0.74 };
        let bvs = if is_gt { 0.34 } else { 0.56 };
        emit(
            "beard",
            sculpted_portrait_head_d(bd.x - head_vx * 0.22, bd.y - head_vy * 0.22, head_ux * bs, head_uy * bs, head_vx * bvs, head_vy * bvs, yaw_sin * 0.35, 0.74),
            Some(c.hair),
            topo_slot_z(265.0, bd.z),
            (((bd_facing + 0.15) / 0.35).clamp(0.0, 1.0)) * face_hemi,
            Some(([48, 24, 14, 200], 1.3)),
            BlendMode::Normal,
        );
    }

    let blink = pose.blink.clamp(0.0, 1.0);
    let brow_lift = pose.brow_lift.clamp(-1.0, 1.0);
    let eye_squint = pose.eye_squint.clamp(0.0, 1.0);
    let eye_wide = pose.eye_wide.clamp(0.0, 1.0);
    let gaze_lon = pose.gaze[0].clamp(-18.0, 18.0);
    let gaze_lat = pose.gaze[1].clamp(-10.0, 10.0);
    let mut eye_acc = [0.0_f32, 0.0_f32, 0.0_f32];
    for (tag, sgn) in [("L", -1.0_f32), ("R", 1.0_f32)] {
        let (eye, _, e_vis, e_tlon, e_tlat) = eval_surf(sgn * 21.0, -1.0, 1.03);
        eye_acc[0] += eye.x;
        eye_acc[1] += eye.y;
        eye_acc[2] += eye.s;
        let (iris, _, _, i_tlon, i_tlat) = eval_surf(sgn * 21.0 + gaze_lon * 0.35, -1.0 + gaze_lat * 0.35, 1.055);
        let (brow, _, b_vis, b_tlon, b_tlat) = eval_surf(sgn * 22.0, 16.5 + brow_lift * 5.5, 1.05);
        let (cheek, _, c_vis, c_tlon, c_tlat) = eval_surf(sgn * 31.0, -13.0 + eye_squint * 2.5, 1.03);

        let open_mul = (1.0 + eye_wide * 0.28 - eye_squint * 0.30).clamp(0.55, 1.35);
        let is_fem_eye = spec.has_gown && spec.beard == "none" && spec.headgear != "hood";
        let ew = (if is_fem_eye { 6.1 } else { 5.4 }) * eye.s;
        let eh = ((if is_fem_eye { 5.5 } else { 4.7 }) * open_mul * (1.0 - blink * 0.88) * eye.s).max(0.85 * eye.s);
        let ux = e_tlon[0] * ew;
        let uy = e_tlon[1] * ew;
        let eye_z = topo_slot_z(232.0, eye.z);
        emit(
            &format!("eye_white_{tag}"),
            oriented_ellipse_d(eye.x, eye.y, ux, uy, e_tlat[0] * eh, e_tlat[1] * eh),
            Some([252, 253, 255, 255]),
            eye_z,
            e_vis * (1.0 - blink * 0.85),
            None,
            BlendMode::Normal,
        );
        emit(
            &format!("eye_sclera_sh_{tag}"),
            crescent_shading_d(eye.x, eye.y, ux, uy, e_tlat[0] * eh, e_tlat[1] * eh, 0.0, -1.0, false),
            Some([198, 210, 234, 155]),
            eye_z + 1.0,
            e_vis * (1.0 - blink * 0.88),
            None,
            BlendMode::Normal,
        );

        let iris_sc = 1.0 - eye_wide * 0.08;
        let iw = (if is_fem_eye { 3.85 } else { 3.35 }) * iris_sc * iris.s;
        let ih = ((if is_fem_eye { 4.15 } else { 3.60 }) * iris_sc * open_mul * (1.0 - blink * 0.9) * iris.s).max(0.6 * iris.s);
        emit(
            &format!("iris_{tag}"),
            oriented_ellipse_d(iris.x, iris.y, i_tlon[0] * iw, i_tlon[1] * iw, i_tlat[0] * ih, i_tlat[1] * ih),
            Some(c.eye),
            eye_z + 2.0,
            e_vis * (1.0 - blink * 0.92),
            None,
            BlendMode::Normal,
        );
        let iris_glow_col = [
            (c.eye[0] as u16 + 76).min(255) as u8,
            (c.eye[1] as u16 + 78).min(255) as u8,
            (c.eye[2] as u16 + 86).min(255) as u8,
            195,
        ];
        emit(
            &format!("iris_glow_{tag}"),
            crescent_shading_d(iris.x, iris.y, i_tlon[0] * (iw * 0.88), i_tlon[1] * (iw * 0.88), i_tlat[0] * (ih * 0.88), i_tlat[1] * (ih * 0.88), 0.0, -1.0, true),
            Some(iris_glow_col),
            eye_z + 3.0,
            e_vis * (1.0 - blink * 0.92),
            None,
            BlendMode::Normal,
        );
        emit(
            &format!("pupil_{tag}"),
            oriented_ellipse_d(iris.x, iris.y, i_tlon[0] * (iw * 0.48), i_tlon[1] * (iw * 0.48), i_tlat[0] * (ih * 0.50), i_tlat[1] * (ih * 0.50)),
            Some([18, 14, 28, 248]),
            eye_z + 4.0,
            e_vis * (1.0 - blink * 0.93),
            None,
            BlendMode::Normal,
        );

        let cl_x = iris.x + (-i_tlon[0] * 1.15 + i_tlat[0] * 1.18) * iris.s;
        let cl_y = iris.y + (-i_tlon[1] * 1.15 + i_tlat[1] * 1.18) * iris.s;
        emit(
            &format!("eye_catchlight_{tag}"),
            oriented_ellipse_d(cl_x, cl_y, 1.25 * iris.s, 0.0, 0.0, 1.25 * iris.s),
            Some([255, 255, 255, 250]),
            eye_z + 5.0,
            e_vis * (1.0 - blink * 0.95),
            None,
            BlendMode::Normal,
        );
        let cl2_x = iris.x + (i_tlon[0] * 1.02 - i_tlat[0] * 0.98) * iris.s;
        let cl2_y = iris.y + (i_tlon[1] * 1.02 - i_tlat[1] * 0.98) * iris.s;
        emit(
            &format!("eye_sparkle2_{tag}"),
            oriented_ellipse_d(cl2_x, cl2_y, 0.65 * iris.s, 0.0, 0.0, 0.65 * iris.s),
            Some([255, 255, 255, 215]),
            eye_z + 6.0,
            e_vis * (1.0 - blink * 0.95),
            None,
            BlendMode::Normal,
        );

        if eye_squint > 0.10 && blink < 0.65 {
            let sq_y = -eh * (0.72 - eye_squint * 0.28);
            emit(
                &format!("eye_squint_{tag}"),
                oriented_ellipse_d(
                    eye.x + e_tlat[0] * sq_y,
                    eye.y + e_tlat[1] * sq_y,
                    ux * 1.05,
                    uy * 1.05,
                    e_tlat[0] * (eh * 0.55),
                    e_tlat[1] * (eh * 0.55),
                ),
                Some(c.skin),
                eye_z + 7.0,
                e_vis * (eye_squint * 1.25).clamp(0.0, 0.95),
                None,
                BlendMode::Normal,
            );
        }

        let lash_peak_h = (1.0 - blink * 1.45) * eh;
        let wing_ext = if is_fem_eye { 1.24 } else { 1.06 };
        let wing_lift = if is_fem_eye { 1.25 * eye.s } else { 0.25 * eye.s };
        let lp_in = [
            eye.x - ux * 0.96 * sgn + e_tlat[0] * (lash_peak_h * 0.16),
            eye.y - uy * 0.96 * sgn + e_tlat[1] * (lash_peak_h * 0.16),
        ];
        let lp_mid = [
            eye.x + ux * 0.05 * sgn + e_tlat[0] * (lash_peak_h * 1.72),
            eye.y + uy * 0.05 * sgn + e_tlat[1] * (lash_peak_h * 1.72),
        ];
        let lp_out = [
            eye.x + ux * wing_ext * sgn + e_tlat[0] * (lash_peak_h * 0.28 + wing_lift),
            eye.y + uy * wing_ext * sgn + e_tlat[1] * (lash_peak_h * 0.28 + wing_lift),
        ];
        emit(
            &format!("eye_lash_{tag}"),
            tapered_ribbon_d(
                lp_in,
                lp_mid,
                lp_out,
                0.55 * eye.s,
                (if is_fem_eye { 1.45 } else { 1.22 }) * eye.s,
                0.42 * eye.s,
            ),
            Some([28, 20, 36, 250]),
            eye_z + 9.0,
            e_vis,
            None,
            BlendMode::Normal,
        );
        if blink < 0.72 {
            let cr_h = lash_peak_h + 1.85 * eye.s;
            let cr_in = [eye.x - ux * 0.76 * sgn + e_tlat[0] * (cr_h * 0.48), eye.y - uy * 0.76 * sgn + e_tlat[1] * (cr_h * 0.48)];
            let cr_mid = [eye.x + e_tlat[0] * (cr_h * 1.56), eye.y + e_tlat[1] * (cr_h * 1.56)];
            let cr_out = [eye.x + ux * 0.84 * sgn + e_tlat[0] * (cr_h * 0.52), eye.y + uy * 0.84 * sgn + e_tlat[1] * (cr_h * 0.52)];
            emit(
                &format!("eyelid_crease_{tag}"),
                tapered_ribbon_d(cr_in, cr_mid, cr_out, 0.2 * eye.s, 0.52 * eye.s, 0.2 * eye.s),
                Some(skin_outline),
                eye_z + 8.0,
                e_vis * 0.48,
                None,
                BlendMode::Normal,
            );
        }

        let tilt = match pose.brow_mood.as_str() {
            "fury" => -sgn * 0.36,
            "sorrow" => sgn * 0.32,
            "joy" => sgn * 0.14,
            _ => 0.0,
        };
        let btx = b_tlon[0] + b_tlat[0] * tilt;
        let bty = b_tlon[1] + b_tlat[1] * tilt;
        let b_span = 5.8 * brow.s;
        let b_arch = (1.1 + brow_lift.max(0.0) * 0.9) * brow.s;
        let bp_in = [brow.x - btx * b_span * sgn, brow.y - bty * b_span * sgn];
        let bp_mid = [brow.x + b_tlat[0] * b_arch, brow.y + b_tlat[1] * b_arch];
        let bp_out = [brow.x + btx * b_span * sgn, brow.y + bty * b_span * sgn];
        emit(
            &format!("brow_{tag}"),
            tapered_ribbon_d(bp_in, bp_mid, bp_out, 1.45 * brow.s, 1.30 * brow.s, 0.32 * brow.s),
            Some(c.hair),
            topo_slot_z(252.0, brow.z),
            b_vis,
            None,
            BlendMode::Normal,
        );

        emit(
            &format!("cheek_{tag}"),
            oriented_ellipse_d(cheek.x, cheek.y, c_tlon[0] * (4.9 * cheek.s), c_tlon[1] * (4.9 * cheek.s), c_tlat[0] * (2.9 * cheek.s), c_tlat[1] * (2.9 * cheek.s)),
            Some(c.blush),
            z_head_slot + 6.0,
            c_vis * (0.76 + eye_squint * 0.18),
            None,
            BlendMode::Normal,
        );
    }
    sockets.insert(
        "eyes".to_string(),
        Rig3DSocket2D {
            x: eye_acc[0] * 0.5,
            y: eye_acc[1] * 0.5,
            z: topo_slot_z(235.0, p_head.z),
            rot: 0.0,
            s: eye_acc[2] * 0.5,
        },
    );

    if spec.has_glasses {
        let (gl_l, _, gl_l_vis, gl_l_tlon, gl_l_tlat) = eval_surf(-21.0, -1.0, 1.11);
        let (gl_r, _, gl_r_vis, gl_r_tlon, gl_r_tlat) = eval_surf(21.0, -1.0, 1.11);
        let (gl_b, _, _, _, _) = eval_surf(0.0, 0.5, 1.13);
        let gl_z = topo_slot_z(310.0, gl_b.z);
        for (tag, gl, vis, tlon, tlat) in [
            ("L", gl_l, gl_l_vis, gl_l_tlon, gl_l_tlat),
            ("R", gl_r, gl_r_vis, gl_r_tlon, gl_r_tlat),
        ] {
            if vis > 0.08 {
                let gr = 6.2 * gl.s;
                emit(
                    &format!("glasses_{tag}"),
                    oriented_ellipse_d(gl.x, gl.y, tlon[0] * gr, tlon[1] * gr, tlat[0] * (gr * 0.92), tlat[1] * (gr * 0.92)),
                    Some([215, 242, 255, 42]),
                    gl_z,
                    vis,
                    Some(([212, 168, 64, 245], 1.7)),
                    BlendMode::Normal,
                );
            }
        }
        if gl_l_vis > 0.25 && gl_r_vis > 0.25 {
            emit(
                "glasses_bridge",
                format!(
                    "M {:.1},{:.1} C {:.1},{:.1} {:.1},{:.1} {:.1},{:.1}",
                    gl_l.x + gl_l_tlon[0] * 5.2 * gl_l.s, gl_l.y + gl_l_tlon[1] * 5.2 * gl_l.s,
                    gl_b.x, gl_b.y - 1.8 * gl_b.s,
                    gl_b.x, gl_b.y - 1.8 * gl_b.s,
                    gl_r.x - gl_r_tlon[0] * 5.2 * gl_r.s, gl_r.y - gl_r_tlon[1] * 5.2 * gl_r.s
                ),
                None,
                gl_z + 2.0,
                gl_l_vis.min(gl_r_vis),
                Some(([212, 168, 64, 245], 1.6)),
                BlendMode::Normal,
            );
        }
    }

    let (nose_top, _, _, _, _) = eval_surf(0.0, -2.0, 1.04);
    let (nose_base, nb_facing, _, nb_tlon, nb_tlat) = eval_surf(0.0, -10.5, 1.04);
    let (nose_tip, _, _, _, _) = eval_surf(0.0, -11.5, 1.16);
    let nose_vis = (((nb_facing + 0.15) / 0.35).clamp(0.0, 1.0)) * face_hemi;
    let nose_side = if yaw_sin >= 0.0 { 1.0 } else { -1.0 };
    let nb_p0 = [nose_top.x + nb_tlon[0] * (0.6 * nose_side * nose_base.s), nose_top.y + nb_tlon[1] * (0.6 * nose_side * nose_base.s)];
    let nb_p1 = [nose_tip.x + nb_tlon[0] * (0.9 * nose_side * nose_base.s), nose_tip.y + nb_tlon[1] * (0.9 * nose_side * nose_base.s)];
    let nb_p2 = [nose_base.x - nb_tlon[0] * (0.7 * nose_side * nose_base.s) - nb_tlat[0] * (1.1 * nose_base.s), nose_base.y - nb_tlon[1] * (0.7 * nose_side * nose_base.s) - nb_tlat[1] * (1.1 * nose_base.s)];
    let nose_z = topo_slot_z(256.0, nose_tip.z);
    emit(
        "nose",
        tapered_ribbon_d(nb_p0, nb_p1, nb_p2, 0.35 * nose_base.s, 1.15 * nose_base.s, 0.45 * nose_base.s),
        Some(skin_outline),
        nose_z,
        nose_vis * 0.62,
        None,
        BlendMode::Normal,
    );
    emit(
        "nose_tip_hi",
        oriented_ellipse_d(nose_tip.x, nose_tip.y, 1.05 * nose_base.s, 0.0, 0.0, 0.85 * nose_base.s),
        Some([255, 252, 248, 145]),
        nose_z + 1.0,
        nose_vis * 0.72,
        None,
        BlendMode::Normal,
    );

    // Smooth Co-Articulated Mouth Stack (`topo_slot_z(285..294)` — guaranteed visible ABOVE `beard` at `265`!)
    let (m_surf, _, m_vis, m_tlon, m_tlat) = eval_surf(0.0, -23.5, 1.05);
    sockets.insert(
        "mouth".to_string(),
        Rig3DSocket2D { x: m_surf.x, y: m_surf.y, z: topo_slot_z(285.0, m_surf.z), rot: 0.0, s: m_surf.s },
    );
    let mut m_open = pre_m_open;
    let mut m_spread = pre_m_spread;
    if let Some(code) = voice_viseme {
        if let Some((vo, vs)) = viseme_shape(code) {
            if vo >= m_open {
                m_open = vo;
                m_spread = vs;
            }
        }
    }

    let mouth_z = topo_slot_z(285.0, m_surf.z);
    let mw = (4.6 + m_spread * 2.8) * m_surf.s;
    if m_open < 0.08 {
        let smile_lift = match pose.brow_mood.as_str() {
            "joy" => 1.15,
            "fury" | "sorrow" => -0.75,
            _ => 0.38,
        } * m_surf.s;
        let mp_l = [m_surf.x - m_tlon[0] * mw + m_tlat[0] * smile_lift, m_surf.y - m_tlon[1] * mw + m_tlat[1] * smile_lift];
        let mp_c = [m_surf.x - m_tlat[0] * (0.3 * m_surf.s), m_surf.y - m_tlat[1] * (0.3 * m_surf.s)];
        let mp_r = [m_surf.x + m_tlon[0] * mw + m_tlat[0] * smile_lift, m_surf.y + m_tlon[1] * mw + m_tlat[1] * smile_lift];
        emit(
            "mouth_outer",
            tapered_ribbon_d(mp_l, mp_c, mp_r, 0.50 * m_surf.s, 1.55 * m_surf.s, 0.50 * m_surf.s),
            Some(c.lip),
            mouth_z,
            m_vis,
            None,
            BlendMode::Normal,
        );
    } else {
        let mh = (1.40 + m_open * 4.6) * m_surf.s;
        emit(
            "mouth_outer",
            oriented_ellipse_d(m_surf.x, m_surf.y, m_tlon[0] * mw, m_tlon[1] * mw, m_tlat[0] * mh, m_tlat[1] * mh),
            Some(c.lip),
            mouth_z,
            m_vis,
            None,
            BlendMode::Normal,
        );
        let ih = (m_open * 3.5 * m_surf.s).max(0.5 * m_surf.s);
        emit(
            "mouth_inner",
            oriented_ellipse_d(m_surf.x, m_surf.y, m_tlon[0] * (mw * 0.74), m_tlon[1] * (mw * 0.74), m_tlat[0] * ih, m_tlat[1] * ih),
            Some([68, 16, 28, 255]),
            mouth_z + 3.0,
            m_vis * (m_open * 1.9).clamp(0.0, 1.0),
            None,
            BlendMode::Normal,
        );
        if m_open > 0.24 {
            emit(
                "mouth_tongue",
                crescent_shading_d(m_surf.x, m_surf.y, m_tlon[0] * (mw * 0.58), m_tlon[1] * (mw * 0.58), m_tlat[0] * (ih * 0.85), m_tlat[1] * (ih * 0.85), 0.0, -1.0, true),
                Some([216, 86, 106, 235]),
                mouth_z + 5.0,
                m_vis,
                None,
                BlendMode::Normal,
            );
            emit(
                "mouth_teeth",
                crescent_shading_d(m_surf.x, m_surf.y, m_tlon[0] * (mw * 0.66), m_tlon[1] * (mw * 0.66), m_tlat[0] * (ih * 0.92), m_tlat[1] * (ih * 0.92), 0.0, -1.0, false),
                Some([252, 248, 244, 242]),
                mouth_z + 6.0,
                m_vis,
                None,
                BlendMode::Normal,
            );
        }
    }

    if let Some(sock_arr) = track.get("sockets").and_then(|s| s.as_array()) {
        for (idx, item) in sock_arr.iter().enumerate() {
            let from = item.get("from").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
            let to = item.get("to").and_then(|x| x.as_f64()).unwrap_or(1e9) as f32;
            if local_time >= from && local_time <= to {
                let sk_name = item
                    .get("socket")
                    .and_then(|x| x.as_str())
                    .unwrap_or("hand_r")
                    .to_lowercase();
                let prop_name = item.get("prop").and_then(|x| x.as_str()).unwrap_or("token");
                if let Some(&sock) = sockets.get(&sk_name).or_else(|| sockets.get("hand_r")) {
                    append_socket_prop(&mut shapes, item, prop_name, sock, idx);
                }
            }
        }
    }

    shapes.sort_by(|a, b| a.z.partial_cmp(&b.z).unwrap_or(std::cmp::Ordering::Equal));
    (shapes, sockets)
}
