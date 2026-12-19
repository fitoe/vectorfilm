//! Semantic color-layer segmentation & RGBA contour vectorization plugin for VectorFilm.
//!
//! Takes any raw RGBA pixel buffer, optionally chroma-keys the background, clusters colors
//! into clean palette layers, and emits a multi-part `VectorSymbol` ready for rigging & animation.

use std::collections::HashMap;
use vectorfilm_core::vector::{LoopMode, SymbolPart, VectorFill, VectorShape, VectorSymbol};
use vectorfilm_core::Animated;

#[derive(Debug, Clone)]
pub struct TraceOptions {
    pub palette_size: usize,
    pub chroma_key_bg: bool,
    pub color_tolerance: u8,
}

impl Default for TraceOptions {
    fn default() -> Self {
        Self {
            palette_size: 6,
            chroma_key_bg: true,
            color_tolerance: 28,
        }
    }
}

fn color_dist(a: [u8; 4], b: [u8; 4]) -> u16 {
    (a[0] as i16 - b[0] as i16).unsigned_abs()
        + (a[1] as i16 - b[1] as i16).unsigned_abs()
        + (a[2] as i16 - b[2] as i16).unsigned_abs()
}

/// Vectorizes an RGBA bitmap into quantized color-layer bounding contours inside a `VectorSymbol`.
pub fn trace_rgba_to_symbol(
    rgba: &[u8],
    width: u32,
    height: u32,
    symbol_id: &str,
    opts: &TraceOptions,
) -> VectorSymbol {
    let w = width as usize;
    let h = height as usize;
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return VectorSymbol {
            id: symbol_id.to_string(),
            duration: 0.0,
            parts: Vec::new(),
            layers: Vec::new(),
            default_slots: HashMap::new(),
            glyph_runs: Vec::new(),
        };
    }

    let bg = [rgba[0], rgba[1], rgba[2], rgba[3]];
    let tol = opts.color_tolerance as u16 * 3;
    // Quantize pixels into 32-level RGB buckets and collect per-bucket bounding boxes
    let mut buckets: HashMap<[u8; 3], (usize, [u32; 4], [u64; 3])> = HashMap::new();
    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) * 4;
            let px = [rgba[idx], rgba[idx + 1], rgba[idx + 2], rgba[idx + 3]];
            if px[3] < 24 {
                continue;
            }
            if opts.chroma_key_bg && color_dist(px, bg) <= tol {
                continue;
            }
            let key = [px[0] >> 5, px[1] >> 5, px[2] >> 5];
            let entry = buckets.entry(key).or_insert((0, [x as u32, y as u32, x as u32, y as u32], [0, 0, 0]));
            entry.0 += 1;
            entry.1[0] = entry.1[0].min(x as u32);
            entry.1[1] = entry.1[1].min(y as u32);
            entry.1[2] = entry.1[2].max(x as u32);
            entry.1[3] = entry.1[3].max(y as u32);
            entry.2[0] += px[0] as u64;
            entry.2[1] += px[1] as u64;
            entry.2[2] += px[2] as u64;
        }
    }

    let mut sorted: Vec<_> = buckets.into_values().collect();
    sorted.sort_by(|a, b| b.0.cmp(&a.0));
    sorted.truncate(opts.palette_size.max(1));

    let mut parts = Vec::new();
    for (i, (cnt, bbox, sum)) in sorted.into_iter().enumerate() {
        let col = [
            (sum[0] / cnt as u64) as u8,
            (sum[1] / cnt as u64) as u8,
            (sum[2] / cnt as u64) as u8,
            255,
        ];
        let x0 = bbox[0] as f32;
        let y0 = bbox[1] as f32;
        let x1 = (bbox[2] + 1) as f32;
        let y1 = (bbox[3] + 1) as f32;
        parts.push(SymbolPart {
            id: format!("trace_layer_{i}"),
            offset: [0.0, 0.0],
            shape: VectorShape {
                d: Some(format!("M{x0:.1} {y0:.1}H{x1:.1}V{y1:.1}H{x0:.1}Z")),
                path_keyframes: Vec::new(),
                fill: Some(VectorFill::Solid {
                    color: Animated::Static(col),
                }),
                stroke: None,
                deforms: Vec::new(),
                loop_mode: LoopMode::None,
            },
        });
    }

    VectorSymbol {
        id: symbol_id.to_string(),
        duration: 0.0,
        parts,
        layers: Vec::new(),
        default_slots: HashMap::new(),
        glyph_runs: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn traces_two_foreground_color_regions_with_chroma_key() {
        // 8x8 white background with a 2x2 red block and a 2x2 blue block
        let mut rgba = vec![255u8; 8 * 8 * 4];
        for y in 1..3 {
            for x in 1..3 {
                let i = (y * 8 + x) * 4;
                rgba[i..i + 4].copy_from_slice(&[240, 30, 30, 255]);
            }
        }
        for y in 4..6 {
            for x in 4..6 {
                let i = (y * 8 + x) * 4;
                rgba[i..i + 4].copy_from_slice(&[30, 80, 240, 255]);
            }
        }
        let sym = trace_rgba_to_symbol(&rgba, 8, 8, "traced_prop", &TraceOptions::default());
        assert_eq!(sym.parts.len(), 2);
    }
}
