//! Color management engine: CMYK <-> RGB <-> HSL <-> HEX conversions and CorelDRAW-style palettes.

use serde::{Deserialize, Serialize};

/// Print-ready CMYK color (`0.0..=1.0` per channel).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CmykColor {
    pub c: f32,
    pub m: f32,
    pub y: f32,
    pub k: f32,
}

impl CmykColor {
    pub fn from_rgba(rgba: [u8; 4]) -> Self {
        let r = rgba[0] as f32 / 255.0;
        let g = rgba[1] as f32 / 255.0;
        let b = rgba[2] as f32 / 255.0;
        let k = 1.0 - r.max(g).max(b);
        if (1.0 - k).abs() < 1e-6 {
            return Self { c: 0.0, m: 0.0, y: 0.0, k: 1.0 };
        }
        Self {
            c: ((1.0 - r - k) / (1.0 - k)).clamp(0.0, 1.0),
            m: ((1.0 - g - k) / (1.0 - k)).clamp(0.0, 1.0),
            y: ((1.0 - b - k) / (1.0 - k)).clamp(0.0, 1.0),
            k: k.clamp(0.0, 1.0),
        }
    }

    pub fn to_rgba(self, alpha: u8) -> [u8; 4] {
        let r = 255.0 * (1.0 - self.c) * (1.0 - self.k);
        let g = 255.0 * (1.0 - self.m) * (1.0 - self.k);
        let b = 255.0 * (1.0 - self.y) * (1.0 - self.k);
        [
            r.clamp(0.0, 255.0).round() as u8,
            g.clamp(0.0, 255.0).round() as u8,
            b.clamp(0.0, 255.0).round() as u8,
            alpha,
        ]
    }
}

pub fn rgba_to_hex(c: [u8; 4]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

pub fn hex_to_rgba(hex: &str) -> Option<[u8; 4]> {
    let h = hex.trim().trim_start_matches('#');
    if h.len() == 6 {
        let r = u8::from_str_radix(&h[0..2], 16).ok()?;
        let g = u8::from_str_radix(&h[2..4], 16).ok()?;
        let b = u8::from_str_radix(&h[4..6], 16).ok()?;
        Some([r, g, b, 255])
    } else if h.len() == 8 {
        let r = u8::from_str_radix(&h[0..2], 16).ok()?;
        let g = u8::from_str_radix(&h[2..4], 16).ok()?;
        let b = u8::from_str_radix(&h[4..6], 16).ok()?;
        let a = u8::from_str_radix(&h[6..8], 16).ok()?;
        Some([r, g, b, a])
    } else {
        None
    }
}

/// Linearly interpolates two RGBA colors.
pub fn lerp_rgba(a: [u8; 4], b: [u8; 4], t: f32) -> [u8; 4] {
    let t = t.clamp(0.0, 1.0);
    [
        (a[0] as f32 + (b[0] as f32 - a[0] as f32) * t).round() as u8,
        (a[1] as f32 + (b[1] as f32 - a[1] as f32) * t).round() as u8,
        (a[2] as f32 + (b[2] as f32 - a[2] as f32) * t).round() as u8,
        (a[3] as f32 + (b[3] as f32 - a[3] as f32) * t).round() as u8,
    ]
}

/// Named swatch in a CorelDRAW-style dock palette.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Swatch {
    pub name: String,
    pub rgba: [u8; 4],
    pub cmyk: CmykColor,
}

/// Returns the default CorelDRAW-inspired CMYK/RGB quick palette.
pub fn default_cmyk_palette() -> Vec<Swatch> {
    let raw: &[(&str, [u8; 4])] = &[
        ("Black", [0, 0, 0, 255]),
        ("90% Black", [26, 26, 26, 255]),
        ("70% Black", [77, 77, 77, 255]),
        ("50% Black", [128, 128, 128, 255]),
        ("20% Black", [204, 204, 204, 255]),
        ("White", [255, 255, 255, 255]),
        ("Cyan", [0, 160, 233, 255]),
        ("Sky Blue", [56, 189, 248, 255]),
        ("Royal Blue", [37, 99, 235, 255]),
        ("Indigo", [99, 102, 241, 255]),
        ("Violet", [139, 92, 246, 255]),
        ("Magenta", [228, 0, 127, 255]),
        ("Crimson", [225, 29, 72, 255]),
        ("Red", [239, 68, 68, 255]),
        ("Orange", [249, 115, 22, 255]),
        ("Amber", [245, 158, 11, 255]),
        ("Yellow", [250, 204, 21, 255]),
        ("Lime", [132, 204, 22, 255]),
        ("Green", [34, 197, 94, 255]),
        ("Emerald", [16, 185, 129, 255]),
        ("Teal", [20, 184, 166, 255]),
    ];
    raw.iter()
        .map(|(name, rgba)| Swatch {
            name: (*name).to_string(),
            rgba: *rgba,
            cmyk: CmykColor::from_rgba(*rgba),
        })
        .collect()
}
