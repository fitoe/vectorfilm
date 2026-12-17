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
            color: c_top,
        });
        vertices.push(DeformedVertex {
            position: [x, y_bot],
            color: c_bot,
        });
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
            color: c_foam,
        });
        vertices.push(DeformedVertex {
            position: [x, y_top + foam_thickness],
            color: [c_foam[0], c_foam[1], c_foam[2], 0.0],
        });
    }
    for i in 0..cols as u32 {
        let base = foam_base + i * 2;
        indices.extend_from_slice(&[base, base + 1, base + 2, base + 2, base + 1, base + 3]);
    }

    DeformedMesh { vertices, indices }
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
            color: center_col,
        });
        let draw_r = r * 1.28;
        for s in 0..segs {
            let ang = (s as f32 / segs as f32) * std::f32::consts::TAU;
            vertices.push(DeformedVertex {
                position: [cx + draw_r * ang.cos(), cy + draw_r * ang.sin()],
                color: c_edge,
            });
        }
        for s in 0..segs {
            let next = (s + 1) % segs;
            indices.extend_from_slice(&[center_idx, center_idx + 1 + s, center_idx + 1 + next]);
        }
    }

    DeformedMesh { vertices, indices }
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

    let mut vertices = Vec::with_capacity(count * 4);
    let mut indices = Vec::with_capacity(count * 6);

    for i in 0..count {
        let u = if count == 1 {
            0.5
        } else {
            i as f32 / (count - 1) as f32
        };
        let sway = (local_time * rays.shimmer_speed * 0.6 + i as f32 * 1.3).sin() * 2.5;
        let center_deg = a0 + (a1 - a0) * u + sway;
        let half_spread = 3.2 + (i % 3) as f32 * 1.4;
        let shimmer = 0.68 + 0.32 * (local_time * rays.shimmer_speed + i as f32 * 2.1).sin();

        let ang_l = (center_deg - half_spread).to_radians();
        let ang_r = (center_deg + half_spread).to_radians();
        let near_w = 14.0_f32;
        let len = rays.length * (0.85 + 0.15 * ((i * 7) % 3) as f32 / 2.0);

        let p0 = [
            rays.origin[0] + near_w * ang_l.cos(),
            rays.origin[1] + near_w * ang_l.sin(),
        ];
        let p1 = [
            rays.origin[0] + near_w * ang_r.cos(),
            rays.origin[1] + near_w * ang_r.sin(),
        ];
        let p2 = [
            rays.origin[0] + len * ang_l.cos(),
            rays.origin[1] + len * ang_l.sin(),
        ];
        let p3 = [
            rays.origin[0] + len * ang_r.cos(),
            rays.origin[1] + len * ang_r.sin(),
        ];

        let col_near = [c_base[0], c_base[1], c_base[2], c_base[3] * shimmer];
        let col_far = [c_base[0], c_base[1], c_base[2], 0.0];

        let base = vertices.len() as u32;
        vertices.push(DeformedVertex { position: p0, color: col_near });
        vertices.push(DeformedVertex { position: p1, color: col_near });
        vertices.push(DeformedVertex { position: p2, color: col_far });
        vertices.push(DeformedVertex { position: p3, color: col_far });
        indices.extend_from_slice(&[base, base + 1, base + 2, base + 2, base + 1, base + 3]);
    }

    DeformedMesh { vertices, indices }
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
        assert_eq!(gm.vertices.len(), 20);
        assert_eq!(gm.indices.len(), 30);
    }
}
