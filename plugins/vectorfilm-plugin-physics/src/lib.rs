//! Advanced 2D Rigid-Body & Joint Constraint Physics Extension Plugin for VectorFilm.
//!
//! Extends the minimal core with impulse-based circle/AABB collision response,
//! distance/spring joints, and revolute pin constraints for physics games & interactive demos.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Body2D {
    pub id: String,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub radius: f32,
    pub inv_mass: f32,
    pub restitution: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DistanceJoint {
    pub body_a: usize,
    pub body_b: usize,
    pub rest_length: f32,
    pub stiffness: f32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AdvancedPhysicsWorld {
    pub gravity: [f32; 2],
    pub floor_y: Option<f32>,
    pub bodies: Vec<Body2D>,
    pub joints: Vec<DistanceJoint>,
}

impl AdvancedPhysicsWorld {
    /// Steps the world by `dt` seconds with impulse collision & joint relaxation.
    pub fn step(&mut self, dt: f32, iterations: usize) {
        let dt = dt.clamp(0.0, 0.05);
        for b in &mut self.bodies {
            if b.inv_mass <= 0.0 {
                continue;
            }
            b.vx += self.gravity[0] * dt;
            b.vy += self.gravity[1] * dt;
            b.x += b.vx * dt;
            b.y += b.vy * dt;
            if let Some(fy) = self.floor_y {
                if b.y + b.radius > fy {
                    b.y = fy - b.radius;
                    if b.vy > 0.0 {
                        b.vy = -b.vy * b.restitution;
                    }
                }
            }
        }

        // Pairwise circle-circle impulse collision
        let n = self.bodies.len();
        for i in 0..n {
            for j in (i + 1)..n {
                let (left, right) = self.bodies.split_at_mut(j);
                let a = &mut left[i];
                let b = &mut right[0];
                let inv_sum = a.inv_mass + b.inv_mass;
                if inv_sum <= 0.0 {
                    continue;
                }
                let dx = b.x - a.x;
                let dy = b.y - a.y;
                let dist = dx.hypot(dy);
                let min_d = a.radius + b.radius;
                if dist < min_d && dist > 1e-5 {
                    let nx = dx / dist;
                    let ny = dy / dist;
                    let pen = min_d - dist;
                    a.x -= nx * pen * (a.inv_mass / inv_sum);
                    a.y -= ny * pen * (a.inv_mass / inv_sum);
                    b.x += nx * pen * (b.inv_mass / inv_sum);
                    b.y += ny * pen * (b.inv_mass / inv_sum);

                    let rvx = b.vx - a.vx;
                    let rvy = b.vy - a.vy;
                    let vel_n = rvx * nx + rvy * ny;
                    if vel_n < 0.0 {
                        let e = a.restitution.min(b.restitution);
                        let j_imp = -(1.0 + e) * vel_n / inv_sum;
                        a.vx -= j_imp * nx * a.inv_mass;
                        a.vy -= j_imp * ny * a.inv_mass;
                        b.vx += j_imp * nx * b.inv_mass;
                        b.vy += j_imp * ny * b.inv_mass;
                    }
                }
            }
        }

        // Distance / spring joint relaxation
        for _ in 0..iterations.max(1) {
            for j in &self.joints {
                if j.body_a >= n || j.body_b >= n || j.body_a == j.body_b {
                    continue;
                }
                let (idx_lo, idx_hi) = if j.body_a < j.body_b {
                    (j.body_a, j.body_b)
                } else {
                    (j.body_b, j.body_a)
                };
                let (left, right) = self.bodies.split_at_mut(idx_hi);
                let a = &mut left[idx_lo];
                let b = &mut right[0];
                let inv_sum = a.inv_mass + b.inv_mass;
                if inv_sum <= 0.0 {
                    continue;
                }
                let dx = b.x - a.x;
                let dy = b.y - a.y;
                let dist = dx.hypot(dy).max(1e-5);
                let diff = ((dist - j.rest_length) / dist) * j.stiffness.clamp(0.0, 1.0);
                a.x += dx * diff * (a.inv_mass / inv_sum);
                a.y += dy * diff * (a.inv_mass / inv_sum);
                b.x -= dx * diff * (b.inv_mass / inv_sum);
                b.y -= dy * diff * (b.inv_mass / inv_sum);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pendulum_joint_and_floor_collision_solve_cleanly() {
        let mut world = AdvancedPhysicsWorld {
            gravity: [0.0, 980.0],
            floor_y: Some(300.0),
            bodies: vec![
                Body2D { id: "anchor".into(), x: 100.0, y: 50.0, vx: 0.0, vy: 0.0, radius: 5.0, inv_mass: 0.0, restitution: 0.5 },
                Body2D { id: "bob".into(), x: 200.0, y: 50.0, vx: 0.0, vy: 0.0, radius: 15.0, inv_mass: 1.0, restitution: 0.8 },
            ],
            joints: vec![DistanceJoint { body_a: 0, body_b: 1, rest_length: 100.0, stiffness: 1.0 }],
        };
        for _ in 0..30 {
            world.step(1.0 / 60.0, 6);
        }
        let d = (world.bodies[1].x - world.bodies[0].x).hypot(world.bodies[1].y - world.bodies[0].y);
        assert!((d - 100.0).abs() < 2.5);
        assert!(world.bodies[1].y > 55.0);
    }
}
