use crate::Animated;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// A single bone in a 2D skeletal hierarchy.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Bone {
    pub id: String,
    #[serde(default)]
    pub parent: Option<String>,
    /// Local offset from parent's tail (or skeleton origin if root).
    #[serde(default)]
    pub rest_pos: [f32; 2],
    /// Bone length along its local +X axis (in pixels).
    pub length: f32,
    /// Rest rotation in degrees.
    #[serde(default)]
    pub rest_angle: f32,
    /// Animated pose rotation offset in degrees.
    #[serde(default = "default_pose_angle")]
    pub pose_angle: Animated<f32>,
}

fn default_pose_angle() -> Animated<f32> {
    Animated::Static(0.0)
}

/// Optional 2-bone IK constraint targeting a world/skeleton-space point.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct IkConstraint {
    pub upper_bone: String,
    pub lower_bone: String,
    pub target: Animated<[f32; 2]>,
    #[serde(default = "default_bend_sign")]
    pub bend_sign: f32,
}

fn default_bend_sign() -> f32 {
    1.0
}

fn default_origin() -> Animated<[f32; 2]> {
    Animated::Static([0.0, 0.0])
}

/// Parametric character acting clip for reusable, lifelike skeletal choreography.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    WalkGraceful,
    IdleCurious,
    ReachGentle,
    ReactSurprised,
    TalkGesture,
    WaveHello,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ActionClip {
    pub kind: ActionKind,
    pub start: f32,
    pub end: f32,
    #[serde(default = "default_action_intensity")]
    pub intensity: f32,
}

fn default_action_intensity() -> f32 {
    1.0
}

/// Procedural facial micro-expression controller (natural blinking + gentle smile/talk pulse).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct FaceRig {
    /// Average seconds between blinks (default 3.2s).
    #[serde(default = "default_blink_interval")]
    pub blink_interval: f32,
    /// Blink close-open duration in seconds (default 0.14s).
    #[serde(default = "default_blink_duration")]
    pub blink_duration: f32,
    /// Subtle expressive head/cheek scale pulse (0.0..0.1).
    #[serde(default)]
    pub smile_pulse: f32,
}

fn default_blink_interval() -> f32 {
    3.2
}
fn default_blink_duration() -> f32 {
    0.14
}

/// A 2D skeleton attached to a shot.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Skeleton {
    pub id: String,
    #[serde(default = "default_origin")]
    pub origin: Animated<[f32; 2]>,
    pub bones: Vec<Bone>,
    #[serde(default)]
    pub ik_constraints: Vec<IkConstraint>,
    #[serde(default)]
    pub physics_chains: Vec<crate::physics::PhysicsChain>,
    #[serde(default)]
    pub actions: Vec<ActionClip>,
    /// Arbitrary triangulated meshes skinned to multiple bones via Linear Blend Skinning (LBS).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub weighted_meshes: Vec<WeightedMesh>,
}

/// Bone influence weight for a vertex in a `WeightedMesh`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BoneWeight {
    pub bone: String,
    pub weight: f32,
}

/// Vertex in a multi-bone weighted mesh (Spine/Live2D-style linear blend skinning).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WeightedVertex {
    pub rest_pos: [f32; 2],
    #[serde(default)]
    pub uv: [f32; 2],
    #[serde(default = "default_mesh_color")]
    pub color: [u8; 4],
    pub weights: Vec<BoneWeight>,
}

fn default_mesh_color() -> [u8; 4] {
    [255, 255, 255, 255]
}

/// General-purpose 2D triangulated mesh deformed by weighted bone influences.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WeightedMesh {
    pub id: String,
    pub vertices: Vec<WeightedVertex>,
    pub indices: Vec<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline_color: Option<[u8; 4]>,
    #[serde(default = "default_outline_width")]
    pub outline_width: f32,
}

/// Evaluate a general `WeightedMesh` against evaluated bones using normalized Linear Blend Skinning.
pub fn evaluate_weighted_mesh(
    mesh: &WeightedMesh,
    bones: &HashMap<String, EvaluatedBone>,
) -> DeformedMesh {
    let mut out_verts = Vec::with_capacity(mesh.vertices.len());
    for v in &mesh.vertices {
        let mut sx = 0.0f32;
        let mut sy = 0.0f32;
        let mut total_w = 0.0f32;
        for bw in &v.weights {
            if bw.weight <= 0.0 {
                continue;
            }
            if let Some(b) = bones.get(&bw.bone) {
                let d_ang = (b.angle_deg - b.rest_angle_deg).to_radians();
                let (sin_a, cos_a) = d_ang.sin_cos();
                let lx = v.rest_pos[0] - b.rest_start[0];
                let ly = v.rest_pos[1] - b.rest_start[1];
                let wx = b.start[0] + lx * cos_a - ly * sin_a;
                let wy = b.start[1] + lx * sin_a + ly * cos_a;
                sx += wx * bw.weight;
                sy += wy * bw.weight;
                total_w += bw.weight;
            }
        }
        let pos = if total_w > 1e-6 {
            [sx / total_w, sy / total_w]
        } else {
            v.rest_pos
        };
        out_verts.push(DeformedVertex {
            position: pos,
            color: [
                v.color[0] as f32 / 255.0,
                v.color[1] as f32 / 255.0,
                v.color[2] as f32 / 255.0,
                v.color[3] as f32 / 255.0,
            ],
            uv: v.uv,
        });
    }
    DeformedMesh {
        vertices: out_verts,
        indices: mesh.indices.clone(),
        texture_source: None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct EvaluatedBone {
    pub start: [f32; 2],
    pub end: [f32; 2],
    pub angle_deg: f32,
    pub rest_start: [f32; 2],
    pub rest_angle_deg: f32,
}

/// Evaluates all bones in a 2D skeleton (FK + optional 2-bone IK + Verlet physics chains) at `local_time`.
pub fn evaluate_skeleton(skeleton: &Skeleton, local_time: f32) -> HashMap<String, EvaluatedBone> {
    let mut world = evaluate_skeleton_fk_ik(skeleton, local_time);
    if !skeleton.physics_chains.is_empty() {
        crate::physics::apply_skeleton_physics(skeleton, local_time, &mut world, |t| {
            evaluate_skeleton_fk_ik(skeleton, t)
        });
    }
    world
}

fn evaluate_skeleton_fk_ik(skeleton: &Skeleton, local_time: f32) -> HashMap<String, EvaluatedBone> {
    let origin = skeleton.origin.sample(local_time).unwrap_or([0.0, 0.0]);
    let mut rest_map: HashMap<String, ([f32; 2], [f32; 2], f32)> = HashMap::new();
    let mut pose_angles: HashMap<String, f32> = HashMap::new();

    for bone in &skeleton.bones {
        let (p_end, p_angle) = bone
            .parent
            .as_ref()
            .and_then(|pid| rest_map.get(pid))
            .map(|(_, end, ang)| (*end, *ang))
            .unwrap_or((origin, 0.0));
        let rad = p_angle.to_radians();
        let (s, c) = rad.sin_cos();
        let start = [
            p_end[0] + bone.rest_pos[0] * c - bone.rest_pos[1] * s,
            p_end[1] + bone.rest_pos[0] * s + bone.rest_pos[1] * c,
        ];
        let angle = p_angle + bone.rest_angle;
        let arad = angle.to_radians();
        let end = [
            start[0] + bone.length * arad.cos(),
            start[1] + bone.length * arad.sin(),
        ];
        rest_map.insert(bone.id.clone(), (start, end, angle));
        let delta = bone.pose_angle.sample(local_time).unwrap_or(0.0);
        pose_angles.insert(bone.id.clone(), delta);
    }

    // Apply parametric ActionClip library with smooth 0.25s pose-blending envelopes
    let mut origin_offset = [0.0_f32; 2];
    for clip in &skeleton.actions {
        if local_time < clip.start || local_time > clip.end || clip.end <= clip.start {
            continue;
        }
        let dur = clip.end - clip.start;
        let t = local_time - clip.start;
        let fade = 0.25_f32.min(dur * 0.25);
        let w_in = if fade > 0.0 { (t / fade).clamp(0.0, 1.0) } else { 1.0 };
        let w_out = if fade > 0.0 { ((dur - t) / fade).clamp(0.0, 1.0) } else { 1.0 };
        let w = w_in.min(w_out) * clip.intensity.clamp(0.0, 2.0);
        let phase = t * std::f32::consts::TAU;

        match clip.kind {
            ActionKind::WalkGraceful => {
                origin_offset[1] -= (phase * 1.4).sin().abs() * 6.5 * w;
                *pose_angles.entry("spine".to_string()).or_insert(0.0) += (phase * 0.7).sin() * 3.5 * w;
                *pose_angles.entry("arm_l_upper".to_string()).or_insert(0.0) += (phase * 0.7).sin() * 16.0 * w;
                *pose_angles.entry("arm_r_upper".to_string()).or_insert(0.0) -= (phase * 0.7).sin() * 14.0 * w;
            }
            ActionKind::IdleCurious => {
                origin_offset[1] += (phase * 0.45).sin() * 2.5 * w;
                *pose_angles.entry("spine".to_string()).or_insert(0.0) += (phase * 0.45).sin() * 2.2 * w;
                *pose_angles.entry("neck".to_string()).or_insert(0.0) += (phase * 0.35).cos() * 5.0 * w;
            }
            ActionKind::ReachGentle => {
                // Anticipation pullback (0..0.25) -> graceful curved-elbow reach (0.25..1.0)
                let u = (t / dur).clamp(0.0, 1.0);
                let lean = if u < 0.25 { -2.5 * (u / 0.25) } else { 6.5 * ((u - 0.25) / 0.75) };
                *pose_angles.entry("spine".to_string()).or_insert(0.0) += lean * w;
                *pose_angles.entry("arm_l_upper".to_string()).or_insert(0.0) -= lean * 1.6 * w;
            }
            ActionKind::ReactSurprised => {
                let u = (t / dur).clamp(0.0, 1.0);
                let recoil = (u * std::f32::consts::PI).sin();
                origin_offset[0] -= recoil * 12.0 * w;
                origin_offset[1] -= recoil * 5.0 * w;
                *pose_angles.entry("spine".to_string()).or_insert(0.0) -= recoil * 8.5 * w;
                *pose_angles.entry("neck".to_string()).or_insert(0.0) -= recoil * 7.0 * w;
            }
            ActionKind::TalkGesture => {
                *pose_angles.entry("neck".to_string()).or_insert(0.0) += (phase * 1.1).sin() * 6.0 * w;
                *pose_angles.entry("arm_l_upper".to_string()).or_insert(0.0) += (phase * 0.9).sin() * 14.0 * w;
                *pose_angles.entry("arm_l_lower".to_string()).or_insert(0.0) -= (phase * 0.9).cos().abs() * 18.0 * w;
            }
            ActionKind::WaveHello => {
                *pose_angles.entry("arm_r_upper".to_string()).or_insert(0.0) -= 48.0 * w;
                *pose_angles.entry("arm_r_lower".to_string()).or_insert(0.0) += (phase * 2.2).sin() * 24.0 * w;
                *pose_angles.entry("neck".to_string()).or_insert(0.0) += 5.0 * w;
            }
        }
    }
    let effective_origin = [origin[0] + origin_offset[0], origin[1] + origin_offset[1]];

    // First FK pass
    let mut world = compute_fk(skeleton, effective_origin, &pose_angles, &rest_map);

    // Apply 2-bone IK constraints
    if !skeleton.ik_constraints.is_empty() {
        for ik in &skeleton.ik_constraints {
            let Some(target) = ik.target.sample(local_time) else {
                continue;
            };
            let (Some(u_bone), Some(l_bone)) = (
                skeleton.bones.iter().find(|b| b.id == ik.upper_bone),
                skeleton.bones.iter().find(|b| b.id == ik.lower_bone),
            ) else {
                continue;
            };
            let Some(u_eval) = world.get(&ik.upper_bone).copied() else {
                continue;
            };
            let parent_angle = u_bone
                .parent
                .as_ref()
                .and_then(|pid| world.get(pid))
                .map(|b| b.angle_deg)
                .unwrap_or(0.0);
            let (_, _, upper_world_deg, lower_rel_deg) =
                solve_two_bone_ik(u_eval.start, u_bone.length, l_bone.length, target, ik.bend_sign);
            pose_angles.insert(
                ik.upper_bone.clone(),
                upper_world_deg - parent_angle - u_bone.rest_angle,
            );
            pose_angles.insert(ik.lower_bone.clone(), lower_rel_deg - l_bone.rest_angle);
        }
        world = compute_fk(skeleton, effective_origin, &pose_angles, &rest_map);
    }

    world
}

fn compute_fk(
    skeleton: &Skeleton,
    origin: [f32; 2],
    pose_angles: &HashMap<String, f32>,
    rest_map: &HashMap<String, ([f32; 2], [f32; 2], f32)>,
) -> HashMap<String, EvaluatedBone> {
    let mut out: HashMap<String, EvaluatedBone> = HashMap::new();
    for bone in &skeleton.bones {
        let (p_end, p_angle) = bone
            .parent
            .as_ref()
            .and_then(|pid| out.get(pid))
            .map(|b| (b.end, b.angle_deg))
            .unwrap_or((origin, 0.0));
        let rad = p_angle.to_radians();
        let (s, c) = rad.sin_cos();
        let start = [
            p_end[0] + bone.rest_pos[0] * c - bone.rest_pos[1] * s,
            p_end[1] + bone.rest_pos[0] * s + bone.rest_pos[1] * c,
        ];
        let delta = pose_angles.get(&bone.id).copied().unwrap_or(0.0);
        let angle = p_angle + bone.rest_angle + delta;
        let arad = angle.to_radians();
        let end = [
            start[0] + bone.length * arad.cos(),
            start[1] + bone.length * arad.sin(),
        ];
        let (rest_start, _, rest_angle_deg) =
            rest_map.get(&bone.id).copied().unwrap_or((start, end, angle));
        out.insert(
            bone.id.clone(),
            EvaluatedBone {
                start,
                end,
                angle_deg: angle,
                rest_start,
                rest_angle_deg,
            },
        );
    }
    out
}

/// Deformable ribbon/cloth mesh skinned to a chain of bones via Linear Blend Skinning (LBS).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SkinnedRibbon {
    pub skeleton: String,
    pub bones: Vec<String>,
    pub width_top: f32,
    pub width_bottom: f32,
    #[serde(default = "default_ribbon_segments")]
    pub segments: u32,
    pub color_top: [u8; 4],
    pub color_bottom: [u8; 4],
    /// Optional cloth fold shading intensity (0.0 = flat, 0.25 = natural drapery folds).
    #[serde(default)]
    pub fold_intensity: f32,
    /// Optional cel-shaded outer contour color `[r, g, b, a]` along ribbon edges.
    #[serde(default)]
    pub outline_color: Option<[u8; 4]>,
    /// Outer contour thickness in pixels (default 2.5).
    #[serde(default = "default_outline_width")]
    pub outline_width: f32,
    /// Optional wavy/scalloped hem amplitude in pixels along the bottom edge (e.g. 6.0 for ballgown skirts/capes).
    #[serde(default)]
    pub hem_wave: f32,
    /// Bell-curve flare exponent (< 1.0 = puffy ballgown waist-out flare, 1.0 = linear, > 1.0 = narrow top flare).
    #[serde(default = "default_flare_curve")]
    pub flare_curve: f32,
    /// Number of vertical cloth pleats/folds across the ribbon width (default 5).
    #[serde(default = "default_pleat_count")]
    pub pleat_count: u32,
    /// Optional PNG texture asset ID for UV-mapped textured LBS cloth/hair deformation!
    #[serde(default)]
    pub texture_asset: Option<String>,
}

fn default_outline_width() -> f32 {
    2.5
}
fn default_flare_curve() -> f32 {
    1.0
}
fn default_pleat_count() -> u32 {
    5
}

fn default_ribbon_segments() -> u32 {
    12
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DeformedVertex {
    pub position: [f32; 2],
    pub color: [f32; 4],
    pub uv: [f32; 2],
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DeformedMesh {
    pub vertices: Vec<DeformedVertex>,
    pub indices: Vec<u32>,
    #[serde(default)]
    pub texture_source: Option<String>,
}

/// Builds and LBS-deforms a smooth skinned ribbon/cape/skirt mesh along the evaluated bone chain.
pub fn evaluate_skinned_ribbon(
    ribbon: &SkinnedRibbon,
    bones: &HashMap<String, EvaluatedBone>,
) -> Option<DeformedMesh> {
    let chain: Vec<EvaluatedBone> = ribbon
        .bones
        .iter()
        .filter_map(|id| bones.get(id).copied())
        .collect();
    if chain.is_empty() {
        return None;
    }

    let segs = ribbon.segments.max(2) as usize;
    let mut vertices = Vec::with_capacity((segs + 1) * 2);
    let mut indices = Vec::with_capacity(segs * 6);

    for i in 0..=segs {
        let u = i as f32 / segs as f32;
        let scaled = u * chain.len() as f32;
        let idx = (scaled.floor() as usize).min(chain.len() - 1);
        let local_u = (scaled - idx as f32).clamp(0.0, 1.0);
        let b = chain[idx];

        // Smooth normal blending with neighbor bone (2-bone Linear Blend Skinning)
        let angle_rad = if idx + 1 < chain.len() && local_u > 0.5 {
            let w = (local_u - 0.5) * 2.0;
            lerp_angle_deg(b.angle_deg, chain[idx + 1].angle_deg, w * 0.5).to_radians()
        } else if idx > 0 && local_u < 0.5 {
            let w = (0.5 - local_u) * 2.0;
            lerp_angle_deg(b.angle_deg, chain[idx - 1].angle_deg, w * 0.5).to_radians()
        } else {
            b.angle_deg.to_radians()
        };

        let cx = b.start[0] + (b.end[0] - b.start[0]) * local_u;
        let cy = b.start[1] + (b.end[1] - b.start[1]) * local_u;
        let flare_u = u.powf(ribbon.flare_curve.clamp(0.35, 2.5));
        let half_w = (ribbon.width_top + (ribbon.width_bottom - ribbon.width_top) * flare_u) * 0.5;
        let nx = -angle_rad.sin();
        let ny = angle_rad.cos();

        let base_col = [
            (ribbon.color_top[0] as f32 + (ribbon.color_bottom[0] as f32 - ribbon.color_top[0] as f32) * u) / 255.0,
            (ribbon.color_top[1] as f32 + (ribbon.color_bottom[1] as f32 - ribbon.color_top[1] as f32) * u) / 255.0,
            (ribbon.color_top[2] as f32 + (ribbon.color_bottom[2] as f32 - ribbon.color_top[2] as f32) * u) / 255.0,
            (ribbon.color_top[3] as f32 + (ribbon.color_bottom[3] as f32 - ribbon.color_top[3] as f32) * u) / 255.0,
        ];

        if ribbon.fold_intensity > 0.001 {
            // High-resolution 15-column pleated drapery mesh with realistic crests, deep valleys,
            // waist ambient occlusion shadow, directional rim lighting, and scalloped hem folds!
            let cols = 15_usize;
            let fx = angle_rad.cos();
            let fy = angle_rad.sin();
            let pleats = (ribbon.pleat_count.clamp(2, 9)) as f32;
            let waist_ao = 0.80 + 0.20 * (u * 3.5).clamp(0.0, 1.0);
            for c in 0..cols {
                let v = c as f32 / (cols - 1) as f32; // 0..1 across width
                let s = 1.0 - 2.0 * v; // +1 .. -1
                let pleat_phase = v * pleats * std::f32::consts::PI;
                let primary_fold = pleat_phase.sin();
                let secondary_fold = (pleat_phase * 2.0 + u * 2.2).cos() * 0.28;
                // Deeper valleys, crisp silk highlights on fold crests
                let fold_term = (primary_fold + secondary_fold) * ribbon.fold_intensity * (0.28 + 0.72 * u);
                // Directional studio lighting: right side warm rim light, left side soft shadow
                let dir_light = (v - 0.45) * 0.16;
                let edge_shade = if c == 0 || c == cols - 1 { -0.18 } else { 0.0 };
                let shade = ((1.0 + fold_term + dir_light + edge_shade) * waist_ao).clamp(0.42, 1.36);

                // Organic bell-curve hem scallop synced with each pleat crest
                let hem_ext = if ribbon.hem_wave.abs() > 0.01 {
                    let scallop = (pleat_phase.sin().abs() * 0.75 + 0.25) * ribbon.hem_wave;
                    // Slight center drape drop for natural gravity hang
                    let drape_arc = (1.0 - s * s) * ribbon.hem_wave * 0.45;
                    (scallop + drape_arc) * u * u
                } else {
                    0.0
                };
                // Subtle lateral pinch at waist/pleat valleys
                let pinch = 1.0 + primary_fold * 0.03 * u;
                vertices.push(DeformedVertex {
                    position: [
                        cx + nx * half_w * s * pinch + fx * hem_ext,
                        cy + ny * half_w * s * pinch + fy * hem_ext,
                    ],
                    color: [
                        (base_col[0] * shade).clamp(0.0, 1.0),
                        (base_col[1] * shade).clamp(0.0, 1.0),
                        (base_col[2] * shade).clamp(0.0, 1.0),
                        base_col[3],
                    ],
                    uv: [v, u],
                });
            }
            if i < segs {
                let row0 = (i * cols) as u32;
                let row1 = ((i + 1) * cols) as u32;
                for c in 0..(cols - 1) as u32 {
                    indices.extend_from_slice(&[
                        row0 + c,
                        row0 + c + 1,
                        row1 + c,
                        row0 + c + 1,
                        row1 + c + 1,
                        row1 + c,
                    ]);
                }
            }
        } else {
            vertices.push(DeformedVertex {
                position: [cx + nx * half_w, cy + ny * half_w],
                color: base_col,
                uv: [0.0, u],
            });
            vertices.push(DeformedVertex {
                position: [cx - nx * half_w, cy - ny * half_w],
                color: base_col,
                uv: [1.0, u],
            });

            if i < segs {
                let base = (i * 2) as u32;
                indices.extend_from_slice(&[base, base + 1, base + 2, base + 1, base + 3, base + 2]);
            }
        }
    }

    // Optional cel-shaded outer contour stroke along left, right, and bottom hem edges
    if let Some(oc) = ribbon.outline_color {
        let ocol = [
            oc[0] as f32 / 255.0,
            oc[1] as f32 / 255.0,
            oc[2] as f32 / 255.0,
            oc[3] as f32 / 255.0,
        ];
        let ow = ribbon.outline_width.clamp(1.0, 8.0);
        let cols = if ribbon.fold_intensity > 0.001 { 15 } else { 2 };
        for side in [0_usize, cols - 1] {
            let sign = if side == 0 { 1.0_f32 } else { -1.0_f32 };
            let start_v = vertices.len() as u32;
            for i in 0..=segs {
                let p = vertices[i * cols + side].position;
                let prev = vertices[i.saturating_sub(1) * cols + side].position;
                let next = vertices[(i + 1).min(segs) * cols + side].position;
                let tx = next[0] - prev[0];
                let ty = next[1] - prev[1];
                let len = tx.hypot(ty).max(1e-4);
                let onx = (-ty / len) * sign;
                let ony = (tx / len) * sign;
                vertices.push(DeformedVertex {
                    position: [p[0] - onx * (ow * 0.35), p[1] - ony * (ow * 0.35)],
                    color: ocol,
                    uv: [0.0, 0.0],
                });
                vertices.push(DeformedVertex {
                    position: [p[0] + onx * ow, p[1] + ony * ow],
                    color: ocol,
                    uv: [0.0, 0.0],
                });
            }
            for i in 0..segs as u32 {
                let b = start_v + i * 2;
                indices.extend_from_slice(&[b, b + 1, b + 2, b + 2, b + 1, b + 3]);
            }
        }

        // Bottom hem contour line
        let hem_start = vertices.len() as u32;
        for c in 0..cols {
            let p = vertices[segs * cols + c].position;
            let prev = vertices[segs * cols + c.saturating_sub(1)].position;
            let next = vertices[segs * cols + (c + 1).min(cols - 1)].position;
            let tx = next[0] - prev[0];
            let ty = next[1] - prev[1];
            let len = tx.hypot(ty).max(1e-4);
            let onx = ty / len;
            let ony = -tx / len;
            vertices.push(DeformedVertex {
                position: [p[0] - onx * (ow * 0.4), p[1] - ony * (ow * 0.4)],
                color: ocol,
                uv: [0.0, 0.0],
            });
            vertices.push(DeformedVertex {
                position: [p[0] + onx * ow, p[1] + ony * ow],
                color: ocol,
                uv: [0.0, 0.0],
            });
        }
        for c in 0..(cols - 1) as u32 {
            let b = hem_start + c * 2;
            indices.extend_from_slice(&[b, b + 1, b + 2, b + 2, b + 1, b + 3]);
        }
    }

    Some(DeformedMesh {
        vertices,
        indices,
        texture_source: None,
    })
}

fn lerp_angle_deg(a: f32, b: f32, t: f32) -> f32 {
    let mut diff = (b - a) % 360.0;
    if diff > 180.0 {
        diff -= 360.0;
    } else if diff < -180.0 {
        diff += 360.0;
    }
    a + diff * t
}

/// Analytic 2D Two-Bone Inverse Kinematics solver.
/// Returns `(joint_pos, end_effector_pos, upper_angle_deg, lower_relative_angle_deg)`.
pub fn solve_two_bone_ik(
    root: [f32; 2],
    len1: f32,
    len2: f32,
    target: [f32; 2],
    bend_sign: f32,
) -> ([f32; 2], [f32; 2], f32, f32) {
    let dx = target[0] - root[0];
    let dy = target[1] - root[1];
    let min_reach = (len1 - len2).abs() + 1e-4;
    let max_reach = (len1 + len2 - 1e-4).max(min_reach);
    let dist = (dx * dx + dy * dy).sqrt().clamp(min_reach, max_reach);

    let base_angle = dy.atan2(dx);
    let cos_a = ((len1 * len1 + dist * dist - len2 * len2) / (2.0 * len1 * dist)).clamp(-1.0, 1.0);
    let angle_a = cos_a.acos();
    let sign = if bend_sign >= 0.0 { 1.0 } else { -1.0 };

    let upper_angle = base_angle + sign * angle_a;
    let joint = [
        root[0] + len1 * upper_angle.cos(),
        root[1] + len1 * upper_angle.sin(),
    ];

    let cos_b = ((len1 * len1 + len2 * len2 - dist * dist) / (2.0 * len1 * len2)).clamp(-1.0, 1.0);
    let interior_b = cos_b.acos();
    let lower_rel = -sign * (std::f32::consts::PI - interior_b);
    let lower_world = upper_angle + lower_rel;
    let end = [
        joint[0] + len2 * lower_world.cos(),
        joint[1] + len2 * lower_world.sin(),
    ];

    (
        joint,
        end,
        upper_angle.to_degrees(),
        lower_rel.to_degrees(),
    )
}

/// Resamples a polyline to `target_count` evenly spaced vertices, then linearly morphs `from -> to`.
pub fn morph_path(from: &[[f32; 2]], to: &[[f32; 2]], alpha: f32) -> Vec<[f32; 2]> {
    if from.is_empty() || to.is_empty() {
        return Vec::new();
    }
    let t = alpha.clamp(0.0, 1.0);
    let count = from.len().max(to.len());
    let a = resample_points(from, count);
    let b = resample_points(to, count);

    a.into_iter()
        .zip(b)
        .map(|(p0, p1)| [p0[0] + (p1[0] - p0[0]) * t, p0[1] + (p1[1] - p0[1]) * t])
        .collect()
}

fn resample_points(pts: &[[f32; 2]], count: usize) -> Vec<[f32; 2]> {
    if pts.len() == count || pts.len() < 2 {
        return pts.to_vec();
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let u = (i as f32 / (count - 1).max(1) as f32) * (pts.len() - 1) as f32;
        let idx = (u.floor() as usize).min(pts.len() - 2);
        let frac = u - idx as f32;
        let p0 = pts[idx];
        let p1 = pts[idx + 1];
        out.push([p0[0] + (p1[0] - p0[0]) * frac, p0[1] + (p1[1] - p0[1]) * frac]);
    }
    out
}

pub fn points_to_svg_path_d(pts: &[[f32; 2]], closed: bool) -> String {
    if pts.is_empty() {
        return String::new();
    }
    let mut d = format!("M {:.2} {:.2}", pts[0][0], pts[0][1]);
    for p in &pts[1..] {
        d.push_str(&format!(" L {:.2} {:.2}", p[0], p[1]));
    }
    if closed {
        d.push_str(" Z");
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_bone_ik_reaches_target_preserving_lengths() {
        let root = [0.0, 0.0];
        let target = [120.0, 40.0];
        let (joint, end, _, _) = solve_two_bone_ik(root, 80.0, 70.0, target, 1.0);

        let d1 = ((joint[0] - root[0]).powi(2) + (joint[1] - root[1]).powi(2)).sqrt();
        let d2 = ((end[0] - joint[0]).powi(2) + (end[1] - joint[1]).powi(2)).sqrt();
        assert!((d1 - 80.0).abs() < 1e-3);
        assert!((d2 - 70.0).abs() < 1e-3);
        assert!((end[0] - target[0]).abs() < 1e-2);
        assert!((end[1] - target[1]).abs() < 1e-2);
    }

    #[test]
    fn path_morph_interpolates_even_with_different_counts() {
        let tri = [[0.0, 0.0], [100.0, 0.0], [50.0, 100.0]];
        let square = [[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0]];
        let mid = morph_path(&tri, &square, 0.5);
        assert_eq!(mid.len(), 4);
        assert!(!points_to_svg_path_d(&mid, true).is_empty());
    }

    #[test]
    fn skeleton_fk_ik_and_skinned_ribbon_evaluate_cleanly() {
        let skel = Skeleton {
            id: "hero-rig".to_string(),
            origin: Animated::Static([100.0, 200.0]),
            bones: vec![
                Bone {
                    id: "upper".to_string(),
                    parent: None,
                    rest_pos: [0.0, 0.0],
                    length: 60.0,
                    rest_angle: 0.0,
                    pose_angle: Animated::Static(0.0),
                },
                Bone {
                    id: "lower".to_string(),
                    parent: Some("upper".to_string()),
                    rest_pos: [0.0, 0.0],
                    length: 50.0,
                    rest_angle: 0.0,
                    pose_angle: Animated::Static(0.0),
                },
            ],
            ik_constraints: vec![IkConstraint {
                upper_bone: "upper".to_string(),
                lower_bone: "lower".to_string(),
                target: Animated::Static([180.0, 230.0]),
                bend_sign: 1.0,
            }],
            physics_chains: Vec::new(),
            actions: vec![ActionClip {
                kind: ActionKind::IdleCurious,
                start: 0.0,
                end: 2.0,
                intensity: 1.0,
            }],
            weighted_meshes: Vec::new(),
        };

        let eval = evaluate_skeleton(&skel, 0.0);
        let lower = eval.get("lower").unwrap();
        assert!((lower.end[0] - 180.0).abs() < 1e-2);
        assert!((lower.end[1] - 230.0).abs() < 1e-2);

        let ribbon = SkinnedRibbon {
            skeleton: "hero-rig".to_string(),
            bones: vec!["upper".to_string(), "lower".to_string()],
            width_top: 24.0,
            width_bottom: 16.0,
            segments: 8,
            color_top: [239, 68, 68, 255],
            color_bottom: [153, 27, 27, 255],
            fold_intensity: 0.0,
            outline_color: None,
            outline_width: 2.5,
            hem_wave: 0.0,
            flare_curve: 1.0,
            pleat_count: 5,
            texture_asset: None,
        };
        let mesh = evaluate_skinned_ribbon(&ribbon, &eval).unwrap();
        assert_eq!(mesh.vertices.len(), 18);
        assert_eq!(mesh.indices.len(), 48);

        let wmesh = WeightedMesh {
            id: "cape_mesh".to_string(),
            vertices: vec![
                WeightedVertex {
                    rest_pos: [100.0, 200.0],
                    uv: [0.0, 0.0],
                    color: [255, 255, 255, 255],
                    weights: vec![BoneWeight { bone: "upper".into(), weight: 1.0 }],
                },
                WeightedVertex {
                    rest_pos: [160.0, 200.0],
                    uv: [0.5, 0.0],
                    color: [255, 255, 255, 255],
                    weights: vec![
                        BoneWeight { bone: "upper".into(), weight: 0.5 },
                        BoneWeight { bone: "lower".into(), weight: 0.5 },
                    ],
                },
                WeightedVertex {
                    rest_pos: [210.0, 200.0],
                    uv: [1.0, 1.0],
                    color: [255, 255, 255, 255],
                    weights: vec![BoneWeight { bone: "lower".into(), weight: 1.0 }],
                },
            ],
            indices: vec![0, 1, 2],
            outline_color: None,
            outline_width: 1.5,
        };
        let deformed = evaluate_weighted_mesh(&wmesh, &eval);
        assert_eq!(deformed.vertices.len(), 3);
        assert_eq!(deformed.indices, vec![0, 1, 2]);
        // Tip vertex bound 100% to lower bone should track lower bone's IK end [180, 230]
        assert!((deformed.vertices[2].position[0] - 180.0).abs() < 1e-1);
        assert!((deformed.vertices[2].position[1] - 230.0).abs() < 1e-1);
    }
}
