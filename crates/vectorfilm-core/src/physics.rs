use crate::rig::{DeformedMesh, DeformedVertex, EvaluatedBone, Skeleton};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Deterministic 2D hash / value noise for wind turbulence and curl noise.
fn hash2(ix: i32, iy: i32, seed: u32) -> f32 {
    let mut n = (ix as u32)
        .wrapping_mul(374761393)
        .wrapping_add((iy as u32).wrapping_mul(668265263))
        .wrapping_add(seed.wrapping_mul(1442695041));
    n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    n ^= n >> 16;
    (n as f32) / (u32::MAX as f32)
}

fn smoothstep(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// Smooth 2D value noise in [0, 1].
pub fn noise2d(x: f32, y: f32, seed: u32) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = smoothstep(x - ix as f32);
    let fy = smoothstep(y - iy as f32);

    let v00 = hash2(ix, iy, seed);
    let v10 = hash2(ix + 1, iy, seed);
    let v01 = hash2(ix, iy + 1, seed);
    let v11 = hash2(ix + 1, iy + 1, seed);

    let vx0 = v00 + (v10 - v00) * fx;
    let vx1 = v01 + (v11 - v01) * fx;
    vx0 + (vx1 - vx0) * fy
}

/// Divergence-free 2D curl noise vector in approximately [-1, 1]^2.
/// Ideal for swirling magic dust, smoke, fire, leaves, and snow.
pub fn curl_noise_2d(x: f32, y: f32, time: f32, seed: u32) -> [f32; 2] {
    let eps = 0.05;
    let sx = x + time * 0.35;
    let sy = y - time * 0.22;
    let n_py = noise2d(sx, sy + eps, seed);
    let n_my = noise2d(sx, sy - eps, seed);
    let n_px = noise2d(sx + eps, sy, seed);
    let n_mx = noise2d(sx - eps, sy, seed);
    let dndy = (n_py - n_my) / (2.0 * eps);
    let dndx = (n_px - n_mx) / (2.0 * eps);
    // Curl of scalar potential psi: (dpsi/dy, -dpsi/dx)
    [dndy.clamp(-1.5, 1.5), (-dndx).clamp(-1.5, 1.5)]
}

// ============================================================================
// 1. Verlet / XPBD Cloth, Hair & Cape Bone-Chain Physics
// ============================================================================

/// Declarative Verlet/XPBD physics driver for a bone chain (cape, hair, skirt, ribbon).
/// Automatically simulates gravity, wind, turbulence, inertia from character movement,
/// and distance constraints deterministically so timeline scrubbing is always rock-solid.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PhysicsChain {
    /// Ordered bone IDs from root-most simulated bone to tip.
    pub bones: Vec<String>,
    #[serde(default = "default_gravity")]
    pub gravity: f32,
    #[serde(default = "default_wind")]
    pub wind: [f32; 2],
    #[serde(default = "default_turbulence")]
    pub turbulence: f32,
    #[serde(default = "default_stiffness")]
    pub stiffness: f32,
    #[serde(default = "default_damping")]
    pub damping: f32,
    #[serde(default = "default_seed")]
    pub seed: u32,
}

fn default_gravity() -> f32 {
    520.0
}
fn default_wind() -> [f32; 2] {
    [-120.0, -15.0]
}
fn default_turbulence() -> f32 {
    0.55
}
fn default_stiffness() -> f32 {
    0.35
}
fn default_damping() -> f32 {
    0.94
}
fn default_seed() -> u32 {
    17
}

/// Runs deterministic fixed-step (60 Hz) Verlet/XPBD simulation for all `physics_chains`
/// attached to `skeleton` up to `target_time`, overriding the simulated bones' positions & angles.
pub fn apply_skeleton_physics(
    skeleton: &Skeleton,
    target_time: f32,
    base_eval: &mut HashMap<String, EvaluatedBone>,
    eval_fk_at: impl Fn(f32) -> HashMap<String, EvaluatedBone>,
) {
    if skeleton.physics_chains.is_empty() {
        return;
    }

    let dt = 1.0_f32 / 60.0;
    let steps = ((target_time.max(0.0) / dt).round() as usize).min(1800);

    for chain in &skeleton.physics_chains {
        if chain.bones.is_empty() {
            continue;
        }
        let lengths: Vec<f32> = chain
            .bones
            .iter()
            .filter_map(|id| skeleton.bones.iter().find(|b| &b.id == id).map(|b| b.length.max(1.0)))
            .collect();
        if lengths.len() != chain.bones.len() {
            continue;
        }

        // Initialize particles at t = 0 from base FK pose
        let init_fk = eval_fk_at(0.0);
        let n = chain.bones.len() + 1;
        let mut pos = vec![[0.0_f32; 2]; n];
        let mut prev = vec![[0.0_f32; 2]; n];

        if let Some(first_b) = init_fk.get(&chain.bones[0]) {
            pos[0] = first_b.start;
            prev[0] = first_b.start;
        }
        for (i, bid) in chain.bones.iter().enumerate() {
            if let Some(b) = init_fk.get(bid) {
                pos[i + 1] = b.end;
                prev[i + 1] = b.end;
            }
        }

        let damping = chain.damping.clamp(0.5, 0.995);
        let stiffness = chain.stiffness.clamp(0.0, 0.95);

        for step in 1..=steps {
            let t = step as f32 * dt;
            let fk = eval_fk_at(t);
            let Some(root_b) = fk.get(&chain.bones[0]) else {
                continue;
            };
            // Pin root particle to animated parent anchor
            pos[0] = root_b.start;
            prev[0] = root_b.start;

            // Verlet integration for free nodes
            for i in 1..n {
                let vx = (pos[i][0] - prev[i][0]) * damping;
                let vy = (pos[i][1] - prev[i][1]) * damping;
                prev[i] = pos[i];

                // Gusty wind + curl noise turbulence
                let gust = 0.75 + 0.55 * (t * 2.3 + i as f32 * 0.7).sin();
                let turb = curl_noise_2d(
                    pos[i][0] * 0.008,
                    pos[i][1] * 0.008,
                    t * 1.4,
                    chain.seed.wrapping_add(i as u32),
                );
                let ax = chain.wind[0] * gust + turb[0] * chain.turbulence * 260.0;
                let ay = chain.gravity + chain.wind[1] * gust + turb[1] * chain.turbulence * 200.0;

                pos[i][0] += vx + ax * dt * dt;
                pos[i][1] += vy + ay * dt * dt;

                // Softly pull toward FK rest target according to stiffness (scaled by dt)
                if stiffness > 0.001 {
                    if let Some(target_b) = fk.get(&chain.bones[i - 1]) {
                        let k = (stiffness * 1.5 * dt).min(0.25);
                        pos[i][0] += (target_b.end[0] - pos[i][0]) * k;
                        pos[i][1] += (target_b.end[1] - pos[i][1]) * k;
                    }
                }
            }

            // XPBD distance constraint solver (4 iterations)
            for _ in 0..4 {
                pos[0] = root_b.start;
                for i in 0..chain.bones.len() {
                    let dx = pos[i + 1][0] - pos[i][0];
                    let dy = pos[i + 1][1] - pos[i][1];
                    let dist = dx.hypot(dy).max(1e-5);
                    let target_len = lengths[i];
                    let diff = (dist - target_len) / dist;
                    if i == 0 {
                        pos[1][0] -= dx * diff;
                        pos[1][1] -= dy * diff;
                    } else {
                        pos[i][0] += dx * diff * 0.35;
                        pos[i][1] += dy * diff * 0.35;
                        pos[i + 1][0] -= dx * diff * 0.65;
                        pos[i + 1][1] -= dy * diff * 0.65;
                    }
                }
            }
        }

        // Write simulated bone transforms back into base_eval
        for (i, bid) in chain.bones.iter().enumerate() {
            if let Some(b) = base_eval.get_mut(bid) {
                let start = pos[i];
                let end = pos[i + 1];
                b.start = start;
                b.end = end;
                b.angle_deg = (end[1] - start[1]).atan2(end[0] - start[0]).to_degrees();
            }
        }
    }
}

// ============================================================================
// 2. 1D Shallow-Water Surface with Ripples & Foam Crest
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WaterRipple {
    pub time: f32,
    /// Normalized horizontal position in [0.0, 1.0].
    pub x_ratio: f32,
    #[serde(default = "default_ripple_strength")]
    pub strength: f32,
}

fn default_ripple_strength() -> f32 {
    18.0
}

/// Procedural 2D water body using 1D spring-wave propagation + multi-octave Gerstner swells.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WaterSurface {
    pub width: f32,
    pub height: f32,
    #[serde(default = "default_water_columns")]
    pub columns: u32,
    #[serde(default = "default_wave_amplitude")]
    pub wave_amplitude: f32,
    #[serde(default = "default_wave_speed")]
    pub wave_speed: f32,
    #[serde(default = "default_water_top_color")]
    pub color_top: [u8; 4],
    #[serde(default = "default_water_bottom_color")]
    pub color_bottom: [u8; 4],
    #[serde(default = "default_foam_color")]
    pub foam_color: [u8; 4],
    #[serde(default)]
    pub ripples: Vec<WaterRipple>,
}

fn default_water_columns() -> u32 {
    64
}
fn default_wave_amplitude() -> f32 {
    8.0
}
fn default_wave_speed() -> f32 {
    2.2
}
fn default_water_top_color() -> [u8; 4] {
    [56, 189, 248, 210]
}
fn default_water_bottom_color() -> [u8; 4] {
    [12, 74, 110, 245]
}
fn default_foam_color() -> [u8; 4] {
    [240, 249, 255, 225]
}

/// Evaluates the 2D water mesh (body + glowing foam crest) at `origin` and `local_time`.
pub fn evaluate_water_surface(
    water: &WaterSurface,
    origin: [f32; 2],
    local_time: f32,
) -> DeformedMesh {
    let cols = water.columns.clamp(8, 256) as usize;
    let dx = water.width / cols as f32;
    let mut heights = vec![0.0_f32; cols + 1];

    // 1. Multi-octave analytical swells
    for (i, h) in heights.iter_mut().enumerate() {
        let u = i as f32 / cols as f32;
        let x = u * water.width;
        let w1 = (x * 0.014 + local_time * water.wave_speed).sin() * water.wave_amplitude;
        let w2 = (x * 0.031 - local_time * water.wave_speed * 1.45).sin()
            * (water.wave_amplitude * 0.45);
        let w3 = (x * 0.068 + local_time * water.wave_speed * 2.1).cos()
            * (water.wave_amplitude * 0.18);
        *h = w1 + w2 + w3;
    }

    // 2. Superpose decaying circular wave ripples (1D wave equation analytical kernel)
    for ripple in &water.ripples {
        let age = local_time - ripple.time;
        if age < 0.0 || age > 4.0 {
            continue;
        }
        let center_x = ripple.x_ratio.clamp(0.0, 1.0) * water.width;
        let speed = 190.0_f32;
        let decay = (-age * 1.15).exp();
        for (i, h) in heights.iter_mut().enumerate() {
            let x = (i as f32 / cols as f32) * water.width;
            let dist = (x - center_x).abs();
            let wavefront = (dist - age * speed).abs();
            if wavefront < 95.0 {
                let env = (-wavefront * wavefront / 1800.0).exp();
                *h += (dist * 0.09 - age * 14.0).cos() * ripple.strength * decay * env;
            }
        }
    }

    let c_top = [
        water.color_top[0] as f32 / 255.0,
        water.color_top[1] as f32 / 255.0,
        water.color_top[2] as f32 / 255.0,
        water.color_top[3] as f32 / 255.0,
    ];
    let c_bot = [
        water.color_bottom[0] as f32 / 255.0,
        water.color_bottom[1] as f32 / 255.0,
        water.color_bottom[2] as f32 / 255.0,
        water.color_bottom[3] as f32 / 255.0,
    ];
    let c_foam = [
        water.foam_color[0] as f32 / 255.0,
        water.foam_color[1] as f32 / 255.0,
        water.foam_color[2] as f32 / 255.0,
        water.foam_color[3] as f32 / 255.0,
    ];

    let mut vertices = Vec::with_capacity((cols + 1) * 4);
    let mut indices = Vec::with_capacity(cols * 12);

    // Water body strip
    for i in 0..=cols {
        let x = origin[0] + i as f32 * dx;
        let y_top = origin[1] + heights[i];
        let y_bot = origin[1] + water.height;
        vertices.push(DeformedVertex {
            position: [x, y_top],
            color: c_top, uv: [0.0, 0.0] });
        vertices.push(DeformedVertex {
            position: [x, y_bot],
            color: c_bot, uv: [0.0, 0.0] });
    }
    for i in 0..cols as u32 {
        let base = i * 2;
        indices.extend_from_slice(&[base, base + 1, base + 2, base + 2, base + 1, base + 3]);
    }

    // Foam highlight ribbon along the crest
    let foam_base = vertices.len() as u32;
    let foam_thickness = (water.wave_amplitude * 0.55).clamp(3.0, 8.0);
    for i in 0..=cols {
        let x = origin[0] + i as f32 * dx;
        let y_top = origin[1] + heights[i];
        vertices.push(DeformedVertex {
            position: [x, y_top - 1.5],
            color: c_foam, uv: [0.0, 0.0] });
        vertices.push(DeformedVertex {
            position: [x, y_top + foam_thickness],
            color: [c_foam[0], c_foam[1], c_foam[2], 0.0], uv: [0.0, 0.0] });
    }
    for i in 0..cols as u32 {
        let base = foam_base + i * 2;
        indices.extend_from_slice(&[base, base + 1, base + 2, base + 2, base + 1, base + 3]);
    }

    DeformedMesh { vertices, indices, texture_source: None }
}

// ============================================================================
// 3. 2D SPH (Smoothed Particle Hydrodynamics) Liquid Simulation
// ============================================================================

/// Deterministic 2D SPH liquid simulation inside a bounding container `[x, y, w, h]`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SphFluid {
    /// Bounding container `[x, y, width, height]` in canvas pixels.
    pub bounds: [f32; 4],
    #[serde(default = "default_sph_count")]
    pub particle_count: u32,
    #[serde(default = "default_sph_radius")]
    pub radius: f32,
    #[serde(default = "default_sph_gravity")]
    pub gravity: f32,
    #[serde(default = "default_sph_color")]
    pub color: [u8; 4],
    #[serde(default = "default_sph_highlight")]
    pub highlight_color: [u8; 4],
    #[serde(default = "default_seed")]
    pub seed: u32,
}

fn default_sph_count() -> u32 {
    48
}
fn default_sph_radius() -> f32 {
    14.0
}
fn default_sph_gravity() -> f32 {
    480.0
}
fn default_sph_color() -> [u8; 4] {
    [56, 189, 248, 220]
}
fn default_sph_highlight() -> [u8; 4] {
    [224, 242, 254, 235]
}

/// Evaluates 2D SPH particles up to `local_time` and tessellates smooth liquid droplets.
pub fn evaluate_sph_fluid(fluid: &SphFluid, local_time: f32) -> DeformedMesh {
    let n = fluid.particle_count.clamp(4, 160) as usize;
    let [bx, by, bw, bh] = fluid.bounds;
    let r = fluid.radius.max(4.0);
    let h = r * 2.2;
    let h2 = h * h;

    let mut px = vec![0.0_f32; n];
    let mut py = vec![0.0_f32; n];
    let mut vx = vec![0.0_f32; n];
    let mut vy = vec![0.0_f32; n];

    // Spawn particles in an initial pouring column at the top-left of bounds
    let cols = ((n as f32).sqrt().ceil() as usize).max(1);
    let spacing = r * 1.35;
    for i in 0..n {
        let c = i % cols;
        let row = i / cols;
        let jitter = (hash2(i as i32, 1, fluid.seed) - 0.5) * 4.0;
        px[i] = bx + bw * 0.28 + c as f32 * spacing + jitter;
        py[i] = by + r + row as f32 * spacing;
        vx[i] = 35.0 + (hash2(i as i32, 2, fluid.seed) - 0.5) * 30.0;
    }

    let dt = 1.0_f32 / 60.0;
    let steps = ((local_time.max(0.0) / dt).round() as usize).min(600);
    let rest_density = 1.2_f32;
    let stiffness = 950.0_f32;
    let viscosity = 0.08_f32;

    let mut density = vec![0.0_f32; n];
    let mut pressure = vec![0.0_f32; n];

    for _ in 0..steps {
        // 1. Density & Pressure
        for i in 0..n {
            let mut rho = 0.0_f32;
            for j in 0..n {
                let dx = px[j] - px[i];
                let dy = py[j] - py[i];
                let d2 = dx * dx + dy * dy;
                if d2 < h2 {
                    let q = 1.0 - d2.sqrt() / h;
                    rho += q * q;
                }
            }
            density[i] = rho.max(0.01);
            pressure[i] = stiffness * (density[i] - rest_density).max(0.0);
        }

        // 2. Pressure + Viscosity Forces
        for i in 0..n {
            let mut fx = 0.0_f32;
            let mut fy = fluid.gravity;
            for j in 0..n {
                if i == j {
                    continue;
                }
                let dx = px[i] - px[j];
                let dy = py[i] - py[j];
                let d2 = dx * dx + dy * dy;
                if d2 < h2 && d2 > 1e-5 {
                    let d = d2.sqrt();
                    let q = 1.0 - d / h;
                    let p_term = (pressure[i] + pressure[j]) * 0.5 * q / density[j];
                    fx += (dx / d) * p_term;
                    fy += (dy / d) * p_term;
                    // Viscosity
                    fx += (vx[j] - vx[i]) * viscosity * q;
                    fy += (vy[j] - vy[i]) * viscosity * q;
                }
            }
            vx[i] = (vx[i] + fx * dt) * 0.992;
            vy[i] = (vy[i] + fy * dt) * 0.992;
        }

        // 3. Integrate & Container Collision
        for i in 0..n {
            px[i] += vx[i] * dt;
            py[i] += vy[i] * dt;
            if px[i] < bx + r {
                px[i] = bx + r;
                vx[i] *= -0.45;
            } else if px[i] > bx + bw - r {
                px[i] = bx + bw - r;
                vx[i] *= -0.45;
            }
            if py[i] < by + r {
                py[i] = by + r;
                vy[i] *= -0.45;
            } else if py[i] > by + bh - r {
                py[i] = by + bh - r;
                vy[i] *= -0.35;
                vx[i] *= 0.96;
            }
        }
    }

    // Tessellate soft overlapping metaball-style droplets (outer halo + core + specular)
    let c_main = [
        fluid.color[0] as f32 / 255.0,
        fluid.color[1] as f32 / 255.0,
        fluid.color[2] as f32 / 255.0,
        fluid.color[3] as f32 / 255.0,
    ];
    let c_edge = [c_main[0], c_main[1], c_main[2], c_main[3] * 0.25];
    let c_hi = [
        fluid.highlight_color[0] as f32 / 255.0,
        fluid.highlight_color[1] as f32 / 255.0,
        fluid.highlight_color[2] as f32 / 255.0,
        fluid.highlight_color[3] as f32 / 255.0,
    ];

    let segs = 10_u32;
    let mut vertices = Vec::with_capacity(n * (segs as usize + 2));
    let mut indices = Vec::with_capacity(n * (segs as usize * 3));

    for i in 0..n {
        let cx = px[i];
        let cy = py[i];
        let center_idx = vertices.len() as u32;
        let hi_mix = (density[i] * 0.25).clamp(0.0, 0.55);
        let center_col = [
            c_main[0] + (c_hi[0] - c_main[0]) * hi_mix,
            c_main[1] + (c_hi[1] - c_main[1]) * hi_mix,
            c_main[2] + (c_hi[2] - c_main[2]) * hi_mix,
            c_main[3],
        ];
        vertices.push(DeformedVertex {
            position: [cx, cy],
            color: center_col, uv: [0.0, 0.0] });
        let draw_r = r * 1.28;
        for s in 0..segs {
            let ang = (s as f32 / segs as f32) * std::f32::consts::TAU;
            vertices.push(DeformedVertex {
                position: [cx + draw_r * ang.cos(), cy + draw_r * ang.sin()],
                color: c_edge, uv: [0.0, 0.0] });
        }
        for s in 0..segs {
            let next = (s + 1) % segs;
            indices.extend_from_slice(&[center_idx, center_idx + 1 + s, center_idx + 1 + next]);
        }
    }

    DeformedMesh { vertices, indices, texture_source: None }
}

// ============================================================================
// 4. Volumetric God Rays (Tyndall / Sunbeams)
// ============================================================================

/// Procedural volumetric sunbeams / Tyndall light shafts with gentle atmospheric shimmer.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GodRays {
    /// Light source origin `[x, y]` in canvas space.
    pub origin: [f32; 2],
    #[serde(default = "default_ray_count")]
    pub count: u32,
    /// Spread angle range `[min_deg, max_deg]` (0 = right, 90 = down, 135 = down-left).
    #[serde(default = "default_ray_angles")]
    pub angle_range: [f32; 2],
    #[serde(default = "default_ray_length")]
    pub length: f32,
    #[serde(default = "default_ray_color")]
    pub color: [u8; 4],
    #[serde(default = "default_ray_shimmer")]
    pub shimmer_speed: f32,
}

fn default_ray_count() -> u32 {
    5
}
fn default_ray_angles() -> [f32; 2] {
    [108.0, 148.0]
}
fn default_ray_length() -> f32 {
    820.0
}
fn default_ray_color() -> [u8; 4] {
    [254, 249, 195, 78]
}
fn default_ray_shimmer() -> f32 {
    1.1
}

/// Evaluates animated volumetric god-ray light shafts.
pub fn evaluate_god_rays(rays: &GodRays, local_time: f32) -> DeformedMesh {
    let count = rays.count.clamp(1, 24) as usize;
    let [a0, a1] = rays.angle_range;
    let c_base = [
        rays.color[0] as f32 / 255.0,
        rays.color[1] as f32 / 255.0,
        rays.color[2] as f32 / 255.0,
        rays.color[3] as f32 / 255.0,
    ];

    let mut vertices = Vec::with_capacity(count * 9);
    let mut indices = Vec::with_capacity(count * 24);

    for i in 0..count {
        let u = if count == 1 {
            0.5
        } else {
            i as f32 / (count - 1) as f32
        };
        let sway = (local_time * rays.shimmer_speed * 0.55 + i as f32 * 1.3).sin() * 2.2;
        let center_deg = a0 + (a1 - a0) * u + sway;
        let half_spread = 5.0 + (i % 3) as f32 * 2.0;
        let shimmer = 0.55 + 0.30 * (local_time * rays.shimmer_speed + i as f32 * 2.1).sin();

        let ang_l = (center_deg - half_spread).to_radians();
        let ang_c = center_deg.to_radians();
        let ang_r = (center_deg + half_spread).to_radians();
        let len = rays.length * (0.86 + 0.14 * ((i * 7) % 3) as f32 / 2.0);
        let dists = [18.0_f32, len * 0.34, len];
        // Soft longitudinal falloff (gentle onset -> glowing mid-shaft -> zero tip)
        let row_alphas = [0.42_f32, 0.72_f32, 0.0_f32];
        // Soft lateral feathering (0.0 at left edge -> 1.0 at center core -> 0.0 at right edge)
        let col_angles = [ang_l, ang_c, ang_r];
        let col_alphas = [0.0_f32, 1.0_f32, 0.0_f32];

        let base = vertices.len() as u32;
        for (ri, (&d, &ra)) in dists.iter().zip(row_alphas.iter()).enumerate() {
            for (ci, (&ang, &ca)) in col_angles.iter().zip(col_alphas.iter()).enumerate() {
                let pos = [
                    rays.origin[0] + d * ang.cos(),
                    rays.origin[1] + d * ang.sin(),
                ];
                let a = c_base[3] * shimmer * ra * ca;
                let col = [c_base[0], c_base[1], c_base[2], a];
                vertices.push(DeformedVertex {
                    position: pos,
                    color: col,
                    uv: [ci as f32 * 0.5, ri as f32 * 0.5],
                });
            }
        }
        // 2x2 quads = 8 triangles per feathered ray
        for r in 0..2u32 {
            for c in 0..2u32 {
                let i00 = base + r * 3 + c;
                let i10 = i00 + 1;
                let i01 = i00 + 3;
                let i11 = i01 + 1;
                indices.extend_from_slice(&[i00, i10, i01, i01, i10, i11]);
            }
        }
    }

    DeformedMesh { vertices, indices, texture_source: None }
}

// ============================================================================
// 5. Built-in Deterministic 2D Rigid-Body Physics Engine
// ============================================================================

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RigidBodyShape {
    Circle { radius: f32 },
    Box { width: f32, height: f32 },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RigidBodySpec {
    pub id: String,
    pub shape: RigidBodyShape,
    pub position: [f32; 2],
    #[serde(default)]
    pub velocity: [f32; 2],
    #[serde(default)]
    pub rotation: f32,
    #[serde(default)]
    pub angular_velocity: f32,
    #[serde(default = "default_mass")]
    pub mass: f32,
    #[serde(default = "default_restitution")]
    pub restitution: f32,
    #[serde(default = "default_friction")]
    pub friction: f32,
    #[serde(default)]
    pub is_static: bool,
}

fn default_mass() -> f32 {
    1.0
}
fn default_restitution() -> f32 {
    0.58
}
fn default_friction() -> f32 {
    0.88
}

/// Deterministic 2D rigid-body physics world attached to a shot.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PhysicsWorld {
    #[serde(default = "default_world_gravity")]
    pub gravity: [f32; 2],
    /// Optional world bounds `[min_x, min_y, max_x, max_y]` acting as floor & walls.
    #[serde(default)]
    pub bounds: Option<[f32; 4]>,
    pub bodies: Vec<RigidBodySpec>,
}

fn default_world_gravity() -> [f32; 2] {
    [0.0, 780.0]
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct EvaluatedRigidBody {
    pub position: [f32; 2],
    pub velocity: [f32; 2],
    pub rotation: f32,
}

impl RigidBodyShape {
    fn half_extents(&self) -> [f32; 2] {
        match *self {
            RigidBodyShape::Circle { radius } => [radius.max(1.0), radius.max(1.0)],
            RigidBodyShape::Box { width, height } => [(width * 0.5).max(1.0), (height * 0.5).max(1.0)],
        }
    }

    fn effective_radius(&self) -> f32 {
        match *self {
            RigidBodyShape::Circle { radius } => radius.max(1.0),
            RigidBodyShape::Box { width, height } => (width * 0.5).hypot(height * 0.5).max(1.0),
        }
    }
}

/// Runs deterministic 60Hz impulse-based 2D rigid-body simulation up to `target_time`.
pub fn evaluate_physics_world(
    world: &PhysicsWorld,
    target_time: f32,
) -> HashMap<String, EvaluatedRigidBody> {
    let n = world.bodies.len();
    let mut pos: Vec<[f32; 2]> = world.bodies.iter().map(|b| b.position).collect();
    let mut vel: Vec<[f32; 2]> = world.bodies.iter().map(|b| b.velocity).collect();
    let mut rot: Vec<f32> = world.bodies.iter().map(|b| b.rotation).collect();
    let mut ang_vel: Vec<f32> = world.bodies.iter().map(|b| b.angular_velocity).collect();
    let inv_mass: Vec<f32> = world
        .bodies
        .iter()
        .map(|b| {
            if b.is_static || b.mass <= 0.0 {
                0.0
            } else {
                1.0 / b.mass
            }
        })
        .collect();

    let dt = 1.0_f32 / 60.0;
    let steps = ((target_time.max(0.0) / dt).round() as usize).min(1800);

    for _ in 0..steps {
        // 1. Integrate forces & velocities
        for i in 0..n {
            if inv_mass[i] == 0.0 {
                continue;
            }
            vel[i][0] += world.gravity[0] * dt;
            vel[i][1] += world.gravity[1] * dt;
            pos[i][0] += vel[i][0] * dt;
            pos[i][1] += vel[i][1] * dt;
            rot[i] += ang_vel[i] * dt;
        }

        // 2. Pairwise collision detection & impulse resolution
        for i in 0..n {
            for j in (i + 1)..n {
                let im_sum = inv_mass[i] + inv_mass[j];
                if im_sum <= 0.0 {
                    continue;
                }
                let si = world.bodies[i].shape;
                let sj = world.bodies[j].shape;

                let contact = match (si, sj) {
                    (RigidBodyShape::Circle { radius: ri }, RigidBodyShape::Circle { radius: rj }) => {
                        let dx = pos[j][0] - pos[i][0];
                        let dy = pos[j][1] - pos[i][1];
                        let dist = dx.hypot(dy);
                        let min_d = ri + rj;
                        if dist < min_d {
                            let (nx, ny) = if dist > 1e-4 {
                                (dx / dist, dy / dist)
                            } else {
                                (0.0, -1.0)
                            };
                            Some(([nx, ny], min_d - dist))
                        } else {
                            None
                        }
                    }
                    _ => {
                        // AABB overlap test for Box-Box or Circle-Box
                        let hi = si.half_extents();
                        let hj = sj.half_extents();
                        let dx = pos[j][0] - pos[i][0];
                        let dy = pos[j][1] - pos[i][1];
                        let ox = hi[0] + hj[0] - dx.abs();
                        let oy = hi[1] + hj[1] - dy.abs();
                        if ox > 0.0 && oy > 0.0 {
                            if ox < oy {
                                Some(([if dx < 0.0 { -1.0 } else { 1.0 }, 0.0], ox))
                            } else {
                                Some(([0.0, if dy < 0.0 { -1.0 } else { 1.0 }], oy))
                            }
                        } else {
                            None
                        }
                    }
                };

                if let Some(([nx, ny], pen)) = contact {
                    // Positional correction
                    let corr = pen / im_sum;
                    pos[i][0] -= nx * corr * inv_mass[i];
                    pos[i][1] -= ny * corr * inv_mass[i];
                    pos[j][0] += nx * corr * inv_mass[j];
                    pos[j][1] += ny * corr * inv_mass[j];

                    // Relative velocity along normal
                    let rvx = vel[j][0] - vel[i][0];
                    let rvy = vel[j][1] - vel[i][1];
                    let vel_along_n = rvx * nx + rvy * ny;
                    if vel_along_n < 0.0 {
                        let e = world.bodies[i]
                            .restitution
                            .min(world.bodies[j].restitution)
                            .clamp(0.0, 0.98);
                        let j_imp = -(1.0 + e) * vel_along_n / im_sum;
                        vel[i][0] -= j_imp * nx * inv_mass[i];
                        vel[i][1] -= j_imp * ny * inv_mass[i];
                        vel[j][0] += j_imp * nx * inv_mass[j];
                        vel[j][1] += j_imp * ny * inv_mass[j];

                        // Tangential spin coupling
                        let tx = -ny;
                        let ty = nx;
                        let vt = rvx * tx + rvy * ty;
                        let spin = vt * 0.45;
                        if inv_mass[i] > 0.0 {
                            ang_vel[i] += spin / si.effective_radius() * 18.0;
                        }
                        if inv_mass[j] > 0.0 {
                            ang_vel[j] -= spin / sj.effective_radius() * 18.0;
                        }
                    }
                }
            }
        }

        // 3. World boundary collisions (floor & walls)
        if let Some([min_x, min_y, max_x, max_y]) = world.bounds {
            for i in 0..n {
                if inv_mass[i] == 0.0 {
                    continue;
                }
                let [hx, hy] = world.bodies[i].shape.half_extents();
                let e = world.bodies[i].restitution.clamp(0.0, 0.98);
                let fric = world.bodies[i].friction.clamp(0.5, 0.995);

                if pos[i][0] - hx < min_x {
                    pos[i][0] = min_x + hx;
                    if vel[i][0] < 0.0 {
                        vel[i][0] = -vel[i][0] * e;
                    }
                } else if pos[i][0] + hx > max_x {
                    pos[i][0] = max_x - hx;
                    if vel[i][0] > 0.0 {
                        vel[i][0] = -vel[i][0] * e;
                    }
                }

                if pos[i][1] - hy < min_y {
                    pos[i][1] = min_y + hy;
                    if vel[i][1] < 0.0 {
                        vel[i][1] = -vel[i][1] * e;
                    }
                } else if pos[i][1] + hy > max_y {
                    pos[i][1] = max_y - hy;
                    if vel[i][1] > 0.0 {
                        vel[i][1] = if vel[i][1] < 24.0 {
                            0.0
                        } else {
                            -vel[i][1] * e
                        };
                    }
                    vel[i][0] *= fric;
                    // Rolling angular velocity matched to horizontal ground speed
                    let r = world.bodies[i].shape.effective_radius();
                    ang_vel[i] = (vel[i][0] / r).to_degrees();
                }
            }
        }
    }

    let mut out = HashMap::with_capacity(n);
    for (i, spec) in world.bodies.iter().enumerate() {
        out.insert(
            spec.id.clone(),
            EvaluatedRigidBody {
                position: pos[i],
                velocity: vel[i],
                rotation: rot[i],
            },
        );
    }
    out
}

// ============================================================================
// 6. Dynamic Motion / Ribbon Trail
// ============================================================================

/// Generates a tapered glowing motion ribbon behind a moving layer or rigid body.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MotionTrail {
    /// Layer ID or RigidBody ID to trace.
    pub target: String,
    #[serde(default = "default_trail_duration")]
    pub duration: f32,
    #[serde(default = "default_trail_samples")]
    pub samples: u32,
    #[serde(default = "default_trail_width")]
    pub width: f32,
    #[serde(default = "default_trail_color_head")]
    pub color_head: [u8; 4],
    #[serde(default = "default_trail_color_tail")]
    pub color_tail: [u8; 4],
}

fn default_trail_duration() -> f32 {
    0.45
}
fn default_trail_samples() -> u32 {
    18
}
fn default_trail_width() -> f32 {
    24.0
}
fn default_trail_color_head() -> [u8; 4] {
    [254, 240, 138, 235]
}
fn default_trail_color_tail() -> [u8; 4] {
    [251, 146, 60, 0]
}

/// Builds a tapered triangle strip mesh from sampled historical positions (oldest -> newest).
pub fn evaluate_motion_trail(trail: &MotionTrail, points: &[[f32; 2]]) -> Option<DeformedMesh> {
    if points.len() < 2 {
        return None;
    }
    let n = points.len();
    let c_head = [
        trail.color_head[0] as f32 / 255.0,
        trail.color_head[1] as f32 / 255.0,
        trail.color_head[2] as f32 / 255.0,
        trail.color_head[3] as f32 / 255.0,
    ];
    let c_tail = [
        trail.color_tail[0] as f32 / 255.0,
        trail.color_tail[1] as f32 / 255.0,
        trail.color_tail[2] as f32 / 255.0,
        trail.color_tail[3] as f32 / 255.0,
    ];

    let mut vertices = Vec::with_capacity(n * 2);
    let mut indices = Vec::with_capacity((n - 1) * 6);

    for i in 0..n {
        let u = i as f32 / (n - 1) as f32; // 0 = tail (oldest), 1 = head (newest)
        let prev = points[i.saturating_sub(1)];
        let next = points[(i + 1).min(n - 1)];
        let tx = next[0] - prev[0];
        let ty = next[1] - prev[1];
        let len = tx.hypot(ty).max(1e-4);
        let nx = -ty / len;
        let ny = tx / len;

        let half_w = trail.width * 0.5 * u;
        let col = [
            c_tail[0] + (c_head[0] - c_tail[0]) * u,
            c_tail[1] + (c_head[1] - c_tail[1]) * u,
            c_tail[2] + (c_head[2] - c_tail[2]) * u,
            c_tail[3] + (c_head[3] - c_tail[3]) * u,
        ];
        vertices.push(DeformedVertex {
            position: [points[i][0] + nx * half_w, points[i][1] + ny * half_w],
            color: col, uv: [0.0, 0.0] });
        vertices.push(DeformedVertex {
            position: [points[i][0] - nx * half_w, points[i][1] - ny * half_w],
            color: col, uv: [0.0, 0.0] });
    }

    for i in 0..(n as u32 - 1) {
        let base = i * 2;
        indices.extend_from_slice(&[base, base + 1, base + 2, base + 2, base + 1, base + 3]);
    }

    Some(DeformedMesh { vertices, indices, texture_source: None })
}

// ============================================================================
// 7. 2D Real-Time Point Light
// ============================================================================

/// Radial 2D atmospheric point light with optional animated flicker.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PointLight2D {
    pub radius: f32,
    #[serde(default = "default_light_color")]
    pub color: [u8; 4],
    #[serde(default = "default_light_intensity")]
    pub intensity: f32,
    #[serde(default)]
    pub flicker_speed: f32,
    #[serde(default)]
    pub flicker_amount: f32,
}

fn default_light_color() -> [u8; 4] {
    [253, 224, 71, 180]
}
fn default_light_intensity() -> f32 {
    0.85
}

pub fn evaluate_point_light(
    light: &PointLight2D,
    center: [f32; 2],
    local_time: f32,
) -> DeformedMesh {
    let flicker = if light.flicker_speed > 0.0 {
        1.0 + (local_time * light.flicker_speed * std::f32::consts::TAU).sin()
            * light.flicker_amount
    } else {
        1.0
    };
    let r = (light.radius * flicker).max(4.0);
    let alpha = ((light.color[3] as f32 / 255.0) * light.intensity * flicker).clamp(0.0, 1.0);
    let rgb = [
        light.color[0] as f32 / 255.0,
        light.color[1] as f32 / 255.0,
        light.color[2] as f32 / 255.0,
    ];

    let segs = 28_u32;
    let rings: &[(f32, f32)] = &[(0.0, alpha), (0.35, alpha * 0.55), (0.7, alpha * 0.18), (1.0, 0.0)];
    let mut vertices = Vec::with_capacity(1 + segs as usize * 3);
    let mut indices = Vec::with_capacity(segs as usize * 15);

    vertices.push(DeformedVertex { position: center, color: [rgb[0], rgb[1], rgb[2], rings[0].1], uv: [0.0, 0.0] });

    for &(rf, af) in &rings[1..] {
        for s in 0..segs {
            let ang = (s as f32 / segs as f32) * std::f32::consts::TAU;
            vertices.push(DeformedVertex {
                position: [center[0] + r * rf * ang.cos(), center[1] + r * rf * ang.sin()],
                color: [rgb[0], rgb[1], rgb[2], af], uv: [0.0, 0.0] });
        }
    }

    // Inner fan
    for s in 0..segs {
        let next = (s + 1) % segs;
        indices.extend_from_slice(&[0, 1 + s, 1 + next]);
    }
    // Outer rings
    for ring_idx in 0..2_u32 {
        let r0 = 1 + ring_idx * segs;
        let r1 = 1 + (ring_idx + 1) * segs;
        for s in 0..segs {
            let next = (s + 1) % segs;
            indices.extend_from_slice(&[r0 + s, r1 + s, r0 + next, r0 + next, r1 + s, r1 + next]);
        }
    }

    DeformedMesh { vertices, indices, texture_source: None }
}

// ============================================================================
// 8. Procedural Weather System (Rain + Splashes, Snow, Fog, Lightning)
// ============================================================================

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WeatherKind {
    Rain,
    Snow,
    Fog,
    Lightning,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WeatherEffect {
    pub kind: WeatherKind,
    #[serde(default = "default_weather_intensity")]
    pub intensity: f32,
    #[serde(default = "default_weather_wind")]
    pub wind_x: f32,
    #[serde(default = "default_weather_color")]
    pub color: [u8; 4],
    /// Ground Y coordinate for rain splash rings.
    #[serde(default = "default_splash_y")]
    pub splash_y: f32,
    #[serde(default = "default_seed")]
    pub seed: u32,
}

fn default_weather_intensity() -> f32 {
    0.75
}
fn default_weather_wind() -> f32 {
    -90.0
}
fn default_weather_color() -> [u8; 4] {
    [224, 242, 254, 170]
}
fn default_splash_y() -> f32 {
    585.0
}

pub fn evaluate_weather(
    weather: &WeatherEffect,
    canvas_w: f32,
    canvas_h: f32,
    local_time: f32,
) -> DeformedMesh {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let col = [
        weather.color[0] as f32 / 255.0,
        weather.color[1] as f32 / 255.0,
        weather.color[2] as f32 / 255.0,
        weather.color[3] as f32 / 255.0,
    ];
    let intensity = weather.intensity.clamp(0.05, 2.0);

    match weather.kind {
        WeatherKind::Rain => {
            let count = (intensity * 110.0) as usize;
            let fall_speed = 680.0_f32;
            let dx = weather.wind_x * 0.045;
            let dy = 26.0_f32;
            let half_w = 1.2_f32;

            for i in 0..count {
                let rx = hash2(i as i32, 1, weather.seed);
                let ry = hash2(i as i32, 2, weather.seed);
                let speed = fall_speed * (0.8 + 0.4 * hash2(i as i32, 3, weather.seed));
                let x = ((rx * (canvas_w + 260.0) + weather.wind_x * local_time)
                    .rem_euclid(canvas_w + 260.0))
                    - 130.0;
                let y = (ry * canvas_h + speed * local_time).rem_euclid(canvas_h + 40.0) - 20.0;

                let base = vertices.len() as u32;
                let c_top = [col[0], col[1], col[2], col[3] * 0.15];
                vertices.push(DeformedVertex { position: [x - half_w, y], color: c_top, uv: [0.0, 0.0] });
                vertices.push(DeformedVertex { position: [x + half_w, y], color: c_top, uv: [0.0, 0.0] });
                vertices.push(DeformedVertex { position: [x + dx - half_w, y + dy], color: col, uv: [0.0, 0.0] });
                vertices.push(DeformedVertex { position: [x + dx + half_w, y + dy], color: col, uv: [0.0, 0.0] });
                indices.extend_from_slice(&[base, base + 1, base + 2, base + 2, base + 1, base + 3]);
            }

            // Ground splash ovals
            let splashes = (intensity * 18.0) as usize;
            for i in 0..splashes {
                let cycle = (local_time * 2.2 + hash2(i as i32, 9, weather.seed) * 5.0) % 1.0;
                let sx = hash2(i as i32, 10, weather.seed) * canvas_w;
                let sy = weather.splash_y + (hash2(i as i32, 11, weather.seed) - 0.5) * 18.0;
                let rx = 4.0 + cycle * 18.0;
                let ry = 1.5 + cycle * 5.0;
                let sa = col[3] * (1.0 - cycle);
                let segs = 10_u32;
                let base = vertices.len() as u32;
                vertices.push(DeformedVertex {
                    position: [sx, sy],
                    color: [col[0], col[1], col[2], sa * 0.1], uv: [0.0, 0.0] });
                for s in 0..segs {
                    let ang = (s as f32 / segs as f32) * std::f32::consts::TAU;
                    vertices.push(DeformedVertex {
                        position: [sx + rx * ang.cos(), sy + ry * ang.sin()],
                        color: [col[0], col[1], col[2], sa], uv: [0.0, 0.0] });
                }
                for s in 0..segs {
                    let next = (s + 1) % segs;
                    indices.extend_from_slice(&[base, base + 1 + s, base + 1 + next]);
                }
            }
        }
        WeatherKind::Snow => {
            let count = (intensity * 90.0) as usize;
            for i in 0..count {
                let rx = hash2(i as i32, 1, weather.seed);
                let ry = hash2(i as i32, 2, weather.seed);
                let sz = 2.5 + hash2(i as i32, 3, weather.seed) * 4.5;
                let speed = 55.0 + hash2(i as i32, 4, weather.seed) * 65.0;
                let drift = (local_time * 1.8 + i as f32).sin() * 24.0;
                let x = (rx * canvas_w + weather.wind_x * 0.35 * local_time + drift)
                    .rem_euclid(canvas_w);
                let y = (ry * canvas_h + speed * local_time).rem_euclid(canvas_h);
                let segs = 6_u32;
                let base = vertices.len() as u32;
                vertices.push(DeformedVertex { position: [x, y], color: col, uv: [0.0, 0.0] });
                for s in 0..segs {
                    let ang = (s as f32 / segs as f32) * std::f32::consts::TAU;
                    vertices.push(DeformedVertex {
                        position: [x + sz * ang.cos(), y + sz * ang.sin()],
                        color: [col[0], col[1], col[2], col[3] * 0.2], uv: [0.0, 0.0] });
                }
                for s in 0..segs {
                    let next = (s + 1) % segs;
                    indices.extend_from_slice(&[base, base + 1 + s, base + 1 + next]);
                }
            }
        }
        WeatherKind::Fog => {
            let bands = 4_usize;
            for b in 0..bands {
                let bf = b as f32 / bands as f32;
                let y_mid = canvas_h * (0.58 + bf * 0.11);
                let band_h = 75.0 + bf * 35.0;
                let scroll = local_time * (18.0 + bf * 14.0) * if weather.wind_x < 0.0 { -1.0 } else { 1.0 };
                let cols = 16_usize;
                let dx = canvas_w / cols as f32;
                let base = vertices.len() as u32;
                for i in 0..=cols {
                    let x = i as f32 * dx;
                    let wave = ((x + scroll) * 0.008 + b as f32 * 1.7).sin() * 18.0;
                    let a_mid = col[3] * intensity * 0.32;
                    vertices.push(DeformedVertex {
                        position: [x, y_mid + wave - band_h * 0.5],
                        color: [col[0], col[1], col[2], 0.0], uv: [0.0, 0.0] });
                    vertices.push(DeformedVertex {
                        position: [x, y_mid + wave],
                        color: [col[0], col[1], col[2], a_mid], uv: [0.0, 0.0] });
                    vertices.push(DeformedVertex {
                        position: [x, y_mid + wave + band_h * 0.5],
                        color: [col[0], col[1], col[2], 0.0], uv: [0.0, 0.0] });
                }
                for i in 0..cols as u32 {
                    let c0 = base + i * 3;
                    let c1 = c0 + 3;
                    indices.extend_from_slice(&[
                        c0, c0 + 1, c1, c1, c0 + 1, c1 + 1,
                        c0 + 1, c0 + 2, c1 + 1, c1 + 1, c0 + 2, c1 + 2,
                    ]);
                }
            }
        }
        WeatherKind::Lightning => {
            // Brief atmospheric flash every ~3.2s
            let phase = local_time % 3.2;
            let flash = if phase < 0.18 {
                (1.0 - phase / 0.18) * intensity * 0.65
            } else {
                0.0
            };
            if flash > 0.01 {
                let fc = [col[0], col[1], col[2], flash.clamp(0.0, 0.85)];
                vertices.push(DeformedVertex { position: [0.0, 0.0], color: fc, uv: [0.0, 0.0] });
                vertices.push(DeformedVertex { position: [canvas_w, 0.0], color: fc, uv: [0.0, 0.0] });
                vertices.push(DeformedVertex { position: [0.0, canvas_h], color: fc, uv: [0.0, 0.0] });
                vertices.push(DeformedVertex { position: [canvas_w, canvas_h], color: fc, uv: [0.0, 0.0] });
                indices.extend_from_slice(&[0, 1, 2, 2, 1, 3]);
            }
        }
    }

    DeformedMesh { vertices, indices, texture_source: None }
}

// ============================================================================
// 9. Second-Order Spring Dynamics & Look-At
// ============================================================================

/// Second-order spring filter (Disney follow-through & overshoot).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct SpringDynamics {
    /// Natural frequency in Hz (typical 1.5 .. 4.0).
    #[serde(default = "default_spring_freq")]
    pub frequency: f32,
    /// Damping ratio (< 1.0 gives elastic overshoot; 0.35..0.65 feels lively).
    #[serde(default = "default_spring_damping")]
    pub damping: f32,
}

fn default_spring_freq() -> f32 {
    2.4
}
fn default_spring_damping() -> f32 {
    0.45
}

/// Deterministically integrates a 2D second-order spring following `target_fn(t)` up to `target_time`.
pub fn evaluate_spring_vec2(
    spring: &SpringDynamics,
    target_time: f32,
    target_fn: impl Fn(f32) -> [f32; 2],
) -> [f32; 2] {
    let dt = 1.0_f32 / 60.0;
    let steps = ((target_time.max(0.0) / dt).round() as usize).min(1800);
    let mut y = target_fn(0.0);
    let mut yd = [0.0_f32; 2];
    let w = (spring.frequency.max(0.2)) * std::f32::consts::TAU;
    let z = spring.damping.clamp(0.08, 2.0);

    for step in 1..=steps {
        let t = step as f32 * dt;
        let x = target_fn(t);
        let ax = w * w * (x[0] - y[0]) - 2.0 * z * w * yd[0];
        let ay = w * w * (x[1] - y[1]) - 2.0 * z * w * yd[1];
        yd[0] += ax * dt;
        yd[1] += ay * dt;
        y[0] += yd[0] * dt;
        y[1] += yd[1] * dt;
    }
    y
}

/// Automatically rotates or shifts a layer (eyes / head) to look toward a target layer or point.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LookAt {
    /// Target layer ID (optional; if omitted uses `point`).
    #[serde(default)]
    pub target_layer: Option<String>,
    /// Fallback world point `[x, y]`.
    #[serde(default)]
    pub point: Option<[f32; 2]>,
    /// Maximum rotation offset in degrees (e.g. 18.0 for head).
    #[serde(default = "default_look_max_deg")]
    pub max_angle_deg: f32,
    /// Optional subtle positional shift in pixels (e.g. 6.0 for pupils).
    #[serde(default)]
    pub max_shift: f32,
}

fn default_look_max_deg() -> f32 {
    16.0
}

// ============================================================================
// 10. Post-Processing Pipeline Config (Bloom, Vignette, Warmth)
// ============================================================================

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct CameraShake {
    /// Peak shake amplitude in pixels (e.g. 8.0..18.0).
    pub intensity: f32,
    /// Shake oscillation frequency in Hz (default 22.0).
    #[serde(default = "default_shake_freq")]
    pub frequency: f32,
    /// Local shot time when shake starts.
    #[serde(default)]
    pub start: f32,
    /// Shake decay duration in seconds.
    #[serde(default = "default_shake_dur")]
    pub duration: f32,
}

fn default_shake_freq() -> f32 {
    22.0
}
fn default_shake_dur() -> f32 {
    0.6
}

pub fn evaluate_camera_shake(shake: &CameraShake, local_time: f32) -> [f32; 2] {
    let dt = local_time - shake.start;
    if dt < 0.0 || dt > shake.duration || shake.duration <= 0.0 {
        return [0.0, 0.0];
    }
    let env = (1.0 - dt / shake.duration).powi(2);
    let amp = shake.intensity * env;
    let w = shake.frequency * std::f32::consts::TAU;
    [
        (dt * w).sin() * amp + (dt * w * 1.73).cos() * amp * 0.4,
        (dt * w * 1.31 + 0.7).cos() * amp + (dt * w * 2.11).sin() * amp * 0.35,
    ]
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct PostProcess {
    /// Luminance threshold in [0.0, 1.0] above which pixels bloom (default 0.72).
    #[serde(default = "default_bloom_threshold")]
    pub bloom_threshold: f32,
    /// Bloom additive intensity (0.0 = off, typical 0.25..0.75).
    #[serde(default = "default_bloom_intensity")]
    pub bloom_intensity: f32,
    /// Film vignette darkening at screen corners (0.0 = off, typical 0.25..0.55).
    #[serde(default = "default_vignette")]
    pub vignette: f32,
    /// Color warmth shift (-1.0 cool moonlight .. +1.0 golden hour).
    #[serde(default)]
    pub warmth: f32,
    /// Cinematic widescreen letterbox bar height ratio per edge (0.0 = off, 0.11 = 2.39:1 scope).
    #[serde(default)]
    pub letterbox: f32,
    /// Radial depth-of-field edge blur intensity (0.0 = off, typical 0.35..0.85 keeps center razor-sharp).
    #[serde(default)]
    pub dof_blur: f32,
    /// Optional scene-wide directional rim-light / atmospheric tint color `[r, g, b, a]`.
    #[serde(default)]
    pub rim_color: [u8; 4],
    /// Scene-wide directional rim-light wash intensity (`0.0` = off, `0.15..0.55` = dramatic cinema rim glow).
    #[serde(default)]
    pub rim_intensity: f32,
    /// Light source angle in degrees (`0` = right, `90` = bottom, `180` = left, `270` = top).
    #[serde(default)]
    pub rim_angle_deg: f32,
}

impl Default for PostProcess {
    fn default() -> Self {
        Self {
            bloom_threshold: default_bloom_threshold(),
            bloom_intensity: default_bloom_intensity(),
            vignette: default_vignette(),
            warmth: 0.0,
            letterbox: 0.0,
            dof_blur: 0.0,
            rim_color: [255, 240, 200, 255],
            rim_intensity: 0.0,
            rim_angle_deg: 225.0,
        }
    }
}

fn default_bloom_threshold() -> f32 {
    0.72
}
fn default_bloom_intensity() -> f32 {
    0.45
}
fn default_vignette() -> f32 {
    0.32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rig::{evaluate_skeleton, Bone};
    use crate::Animated;

    #[test]
    fn verlet_chain_water_sph_and_god_rays_evaluate_deterministically() {
        // 1. Verlet physics chain
        let skel = Skeleton {
            id: "hero".to_string(),
            origin: Animated::Static([300.0, 200.0]),
            bones: vec![
                Bone {
                    id: "c1".to_string(),
                    parent: None,
                    rest_pos: [0.0, 0.0],
                    length: 50.0,
                    rest_angle: 90.0,
                    pose_angle: Animated::Static(0.0),
                },
                Bone {
                    id: "c2".to_string(),
                    parent: Some("c1".to_string()),
                    rest_pos: [0.0, 0.0],
                    length: 50.0,
                    rest_angle: 0.0,
                    pose_angle: Animated::Static(0.0),
                },
            ],
            ik_constraints: Vec::new(),
            physics_chains: vec![PhysicsChain {
                bones: vec!["c1".to_string(), "c2".to_string()],
                gravity: 500.0,
                wind: [-320.0, 0.0],
                turbulence: 0.2,
                stiffness: 0.15,
                damping: 0.94,
                seed: 7,
            }],
            actions: Vec::new(),
            weighted_meshes: Vec::new(),
        };
        let eval_a = evaluate_skeleton(&skel, 1.0);
        let eval_b = evaluate_skeleton(&skel, 1.0);
        assert_eq!(eval_a["c2"].end, eval_b["c2"].end);
        // Wind blows left (-X), so tip should drift left of origin x=300
        assert!(eval_a["c2"].end[0] < 290.0);

        // 2. Water surface
        let water = WaterSurface {
            width: 800.0,
            height: 140.0,
            columns: 32,
            wave_amplitude: 8.0,
            wave_speed: 2.0,
            color_top: default_water_top_color(),
            color_bottom: default_water_bottom_color(),
            foam_color: default_foam_color(),
            ripples: vec![WaterRipple {
                time: 0.5,
                x_ratio: 0.5,
                strength: 16.0,
            }],
        };
        let wm = evaluate_water_surface(&water, [0.0, 560.0], 1.2);
        assert!(!wm.vertices.is_empty());
        assert_eq!(wm.indices.len() % 3, 0);

        // 3. SPH fluid
        let sph = SphFluid {
            bounds: [100.0, 100.0, 200.0, 200.0],
            particle_count: 16,
            radius: 10.0,
            gravity: 480.0,
            color: default_sph_color(),
            highlight_color: default_sph_highlight(),
            seed: 42,
        };
        let sm = evaluate_sph_fluid(&sph, 0.8);
        assert!(!sm.vertices.is_empty());
        assert_eq!(sm.indices.len() % 3, 0);

        // 4. God rays
        let rays = GodRays {
            origin: [980.0, 80.0],
            count: 5,
            angle_range: [110.0, 145.0],
            length: 700.0,
            color: default_ray_color(),
            shimmer_speed: 1.0,
        };
        let gm = evaluate_god_rays(&rays, 1.5);
        assert_eq!(gm.vertices.len(), 45);
        assert_eq!(gm.indices.len(), 120);

        // 5. 2D Rigid-body physics world (gravity + bounce + collision)
        let world = PhysicsWorld {
            gravity: [0.0, 800.0],
            bounds: Some([0.0, 0.0, 1280.0, 560.0]),
            bodies: vec![
                RigidBodySpec {
                    id: "ball_a".to_string(),
                    shape: RigidBodyShape::Circle { radius: 24.0 },
                    position: [400.0, 100.0],
                    velocity: [120.0, 0.0],
                    rotation: 0.0,
                    angular_velocity: 0.0,
                    mass: 1.0,
                    restitution: 0.7,
                    friction: 0.9,
                    is_static: false,
                },
                RigidBodySpec {
                    id: "ball_b".to_string(),
                    shape: RigidBodyShape::Circle { radius: 24.0 },
                    position: [450.0, 536.0],
                    velocity: [0.0, 0.0],
                    rotation: 0.0,
                    angular_velocity: 0.0,
                    mass: 1.0,
                    restitution: 0.7,
                    friction: 0.9,
                    is_static: false,
                },
            ],
        };
        let wb1 = evaluate_physics_world(&world, 1.5);
        let wb2 = evaluate_physics_world(&world, 1.5);
        assert_eq!(wb1["ball_a"].position, wb2["ball_a"].position);
        assert!(wb1["ball_a"].position[1] <= 560.0 - 24.0 + 1e-2);
        assert!(wb1["ball_a"].position[0] > 450.0);

        // 6. Motion trail, PointLight2D, WeatherEffect, Second-Order Spring
        let trail = MotionTrail {
            target: "ball_a".to_string(),
            duration: 0.4,
            samples: 10,
            width: 20.0,
            color_head: default_trail_color_head(),
            color_tail: default_trail_color_tail(),
        };
        let tm = evaluate_motion_trail(&trail, &[[0.0, 0.0], [50.0, 10.0], [100.0, 0.0]]).unwrap();
        assert_eq!(tm.vertices.len(), 6);

        let light = PointLight2D {
            radius: 180.0,
            color: default_light_color(),
            intensity: 0.9,
            flicker_speed: 2.0,
            flicker_amount: 0.08,
        };
        assert!(!evaluate_point_light(&light, [500.0, 300.0], 1.0).indices.is_empty());

        let rain = WeatherEffect {
            kind: WeatherKind::Rain,
            intensity: 0.8,
            wind_x: -80.0,
            color: default_weather_color(),
            splash_y: 560.0,
            seed: 5,
        };
        assert!(!evaluate_weather(&rain, 1280.0, 720.0, 1.0).indices.is_empty());

        let spring = SpringDynamics {
            frequency: 2.5,
            damping: 0.4,
        };
        let sp = evaluate_spring_vec2(&spring, 1.0, |t| if t < 0.2 { [0.0, 0.0] } else { [200.0, 0.0] });
        assert!(sp[0] > 150.0);
    }
}
