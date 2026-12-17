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
}
