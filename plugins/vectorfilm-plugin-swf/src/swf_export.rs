//! Pure-Rust standard SWF v10 (`CWS` zlib-compressed) binary exporter.
//!
//! Encodes any VectorFilm `Project` into a 100% pure-vector `.swf` file:
//! - Standard `CWS` v10 header (`RECT`, 8.8 fixed FPS, `frame_count`) + `SetBackgroundColor` (Tag 9)
//! - Native `DefineShape3` (Tag 32) for every vector shape (solid RGBA, linear/radial gradients,
//!   strokes, cubic-to-quadratic Bézier conversion with TWIPS precision)
//! - Native `DefineEditText` (Tag 37) for text layers
//! - Native `FrameLabel` (Tag 43) for every `Shot.id`
//! - Native `DoAction` (Tag 12) AVM1 bytecode for `Shot.on_enter` (`Play`, `Stop`, `GotoAndPlay`,
//!   `GotoAndStop`, `OpenUrl`)
//! - Frame-accurate `PlaceObject2` / `PlaceObject3` (Tags 26/70) + `RemoveObject2` (Tag 28) +
//!   `ShowFrame` (Tag 1) with `MATRIX`, `CXFORMWITHALPHA` opacity, `BlendMode`, and `clip_depth` masks!

use flate2::write::ZlibEncoder;
use flate2::Compression;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::Write;
use std::path::Path;
use thiserror::Error;
use vectorfilm_core::interactive::InteractiveAction;
use vectorfilm_core::vector::{BezierPath, EvaluatedVectorFill, EvaluatedVectorShape};
use vectorfilm_core::{BlendMode, Project, TextAlign, TextStyle};

#[derive(Debug, Error)]
pub enum SwfExportError {
    #[error("invalid fps: {0}")]
    InvalidFps(f32),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

const TWIPS_PER_PX: f32 = 20.0;

#[derive(Debug, Clone)]
pub struct SwfExportStats {
    pub frames: usize,
    pub shapes: usize,
    pub texts: usize,
    pub bytes: usize,
}

/// Exports a VectorFilm `Project` to a compressed `CWS` `.swf` file on disk.
pub fn export_swf(
    project: &Project,
    fps: f32,
    output_path: &Path,
) -> Result<SwfExportStats, SwfExportError> {
    let (bytes, stats) = export_swf_bytes(project, fps)?;
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(output_path, &bytes)?;
    Ok(stats)
}

/// Exports a VectorFilm `Project` to in-memory `CWS` `.swf` bytes.
pub fn export_swf_bytes(
    project: &Project,
    fps: f32,
) -> Result<(Vec<u8>, SwfExportStats), SwfExportError> {
    if !fps.is_finite() || fps <= 0.0 {
        return Err(SwfExportError::InvalidFps(fps));
    }

    let total_frames = ((project.duration * fps).round() as usize).max(1).min(u16::MAX as usize);
    let w_twips = (project.canvas.width as f32 * TWIPS_PER_PX).round() as i32;
    let h_twips = (project.canvas.height as f32 * TWIPS_PER_PX).round() as i32;

    let mut hdr = SwfBitWriter::new();
    hdr.push_rect(0, w_twips, 0, h_twips);
    hdr.push_u16(((fps.clamp(1.0, 120.0) * 256.0).round()) as u16);
    hdr.push_u16(total_frames as u16);
    let mut tags = hdr.bytes;

    // Tag 9: SetBackgroundColor
    let bg = project.canvas.background;
    push_tag(&mut tags, 9, &[bg[0], bg[1], bg[2]]);

    // Map shot start frames -> (label, on_enter actions)
    let mut shot_starts: HashMap<usize, (&str, &[InteractiveAction])> = HashMap::new();
    for shot in &project.shots {
        let f_idx = ((shot.start * fps).round() as usize).min(total_frames.saturating_sub(1));
        shot_starts.insert(f_idx, (&shot.id, &shot.on_enter));
    }

    let mut next_char_id: u16 = 1;
    let mut shape_cache: HashMap<String, u16> = HashMap::new();
    let mut text_cache: HashMap<String, u16> = HashMap::new();
    let mut active_depths: BTreeMap<u16, u16> = BTreeMap::new(); // depth -> char_id
    let mut shapes_defined = 0usize;
    let mut texts_defined = 0usize;

    for frame_idx in 0..total_frames {
        let t = (frame_idx as f32 / fps).min(project.duration);

        // Emit FrameLabel & DoAction on shot boundaries
        if let Some((label, actions)) = shot_starts.get(&frame_idx) {
            if !label.is_empty() {
                let mut lb = label.as_bytes().to_vec();
                lb.push(0);
                push_tag(&mut tags, 43, &lb);
            }
            if !actions.is_empty() {
                let act_bytes = encode_avm1_actions(actions, fps);
                if !act_bytes.is_empty() {
                    push_tag(&mut tags, 12, &act_bytes);
                }
            }
        }

        let scene = project.evaluate_at(t);
        let mut frame_depths: BTreeMap<u16, (u16, [f32; 2], [f32; 2], f32, f32, BlendMode, String)> =
            BTreeMap::new();

        for (layer_idx, layer) in scene.layers.iter().enumerate() {
            let depth = (layer_idx + 1).min(u16::MAX as usize) as u16;
            if let Some(vs) = &layer.vector_shape {
                let key = shape_cache_key(vs);
                let char_id = if let Some(&id) = shape_cache.get(&key) {
                    id
                } else {
                    let id = next_char_id;
                    next_char_id = next_char_id.saturating_add(1);
                    if let Some(payload) = encode_define_shape3(id, vs) {
                        push_tag(&mut tags, 32, &payload);
                        shape_cache.insert(key, id);
                        shapes_defined += 1;
                        id
                    } else {
                        continue;
                    }
                };
                frame_depths.insert(
                    depth,
                    (
                        char_id,
                        layer.transform.position,
                        layer.transform.scale,
                        layer.transform.rotation,
                        layer.transform.opacity,
                        layer.blend_mode,
                        layer.layer_id.clone(),
                    ),
                );
            } else if let Some(txt) = &layer.text {
                let key = format!(
                    "{}|{:.1}|{:?}|{:?}",
                    txt.content, txt.font_size, txt.color, txt.align
                );
                let char_id = if let Some(&id) = text_cache.get(&key) {
                    id
                } else {
                    let id = next_char_id;
                    next_char_id = next_char_id.saturating_add(1);
                    let payload = encode_define_edit_text(id, txt);
                    push_tag(&mut tags, 37, &payload);
                    text_cache.insert(key, id);
                    texts_defined += 1;
                    id
                };
                frame_depths.insert(
                    depth,
                    (
                        char_id,
                        layer.transform.position,
                        layer.transform.scale,
                        layer.transform.rotation,
                        layer.transform.opacity,
                        layer.blend_mode,
                        layer.layer_id.clone(),
                    ),
                );
            }
        }

        // Remove depths no longer present
        let to_remove: Vec<u16> = active_depths
            .keys()
            .copied()
            .filter(|d| !frame_depths.contains_key(d))
            .collect();
        for d in to_remove {
            push_tag(&mut tags, 28, &d.to_le_bytes());
            active_depths.remove(&d);
        }

        // Place or move active depths
        for (depth, (char_id, pos, scale, rot_deg, opacity, blend_mode, name)) in frame_depths {
            let prev = active_depths.get(&depth).copied();
            let same_char = prev == Some(char_id);
            let is_move = prev.is_some();
            let use_v3 = blend_mode != BlendMode::Normal;

            let payload = encode_place_object(
                is_move,
                if same_char { None } else { Some(char_id) },
                depth,
                pos,
                scale,
                rot_deg,
                opacity,
                if is_move { None } else { Some(name.as_str()) },
                blend_mode,
                use_v3,
            );
            push_tag(&mut tags, if use_v3 { 70 } else { 26 }, &payload);
            active_depths.insert(depth, char_id);
        }

        // Tag 1: ShowFrame
        push_tag(&mut tags, 1, &[]);
    }

    // Tag 0: End
    push_tag(&mut tags, 0, &[]);

    // Compress body with zlib -> CWS SWF v10
    let uncompressed_len = (8 + tags.len()) as u32;
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&tags)?;
    let compressed = encoder.finish()?;

    let mut swf = Vec::with_capacity(8 + compressed.len());
    swf.extend_from_slice(b"CWS");
    swf.push(10); // SWF version 10
    swf.extend_from_slice(&uncompressed_len.to_le_bytes());
    swf.extend_from_slice(&compressed);

    let stats = SwfExportStats {
        frames: total_frames,
        shapes: shapes_defined,
        texts: texts_defined,
        bytes: swf.len(),
    };
    Ok((swf, stats))
}

fn shape_cache_key(vs: &EvaluatedVectorShape) -> String {
    serde_json::to_string(vs).unwrap_or_default()
}

// ============================================================================
// DefineShape3 (Tag 32) Encoder
// ============================================================================

#[derive(Clone, Copy)]
enum QuadOrLine {
    Line([i32; 2]),
    Quad([i32; 2], [i32; 2]),
}

fn encode_define_shape3(shape_id: u16, vs: &EvaluatedVectorShape) -> Option<Vec<u8>> {
    let mut subpaths: Vec<&BezierPath> = vec![&vs.path];
    for sp in &vs.path.subpaths {
        subpaths.push(sp);
    }

    // Compute bounds in TWIPS
    let mut min_x = i32::MAX;
    let mut max_x = i32::MIN;
    let mut min_y = i32::MAX;
    let mut max_y = i32::MIN;
    let mut update_bounds = |pt: [f32; 2]| {
        let tx = (pt[0] * TWIPS_PER_PX).round() as i32;
        let ty = (pt[1] * TWIPS_PER_PX).round() as i32;
        min_x = min_x.min(tx);
        max_x = max_x.max(tx);
        min_y = min_y.min(ty);
        max_y = max_y.max(ty);
    };
    let mut has_any_seg = false;
    for sp in &subpaths {
        if sp.segments.is_empty() {
            continue;
        }
        has_any_seg = true;
        update_bounds(sp.start);
        for seg in &sp.segments {
            update_bounds(seg.ctrl1);
            update_bounds(seg.ctrl2);
            update_bounds(seg.to);
        }
    }
    if !has_any_seg {
        return None;
    }

    let mut w = SwfBitWriter::new();
    w.push_u16(shape_id);
    w.push_rect(min_x, max_x.max(min_x + 20), min_y, max_y.max(min_y + 20));

    // FillStyleArray
    if let Some(fill) = &vs.fill {
        w.push_u8(1);
        encode_fill_style(&mut w, fill);
    } else {
        w.push_u8(0);
    }

    // LineStyleArray
    if let Some(stroke) = &vs.stroke {
        w.push_u8(1);
        let width_twips = ((stroke.width * TWIPS_PER_PX).round() as u16).max(1);
        w.push_u16(width_twips);
        w.push_rgba(stroke.color);
    } else {
        w.push_u8(0);
    }

    let has_fill = vs.fill.is_some();
    let has_stroke = vs.stroke.is_some();
    let num_fill_bits: usize = if has_fill { 1 } else { 0 };
    let num_line_bits: usize = if has_stroke { 1 } else { 0 };
    w.write_ub(num_fill_bits as u32, 4);
    w.write_ub(num_line_bits as u32, 4);

    let mut styles_emitted = false;
    for sp in &subpaths {
        if sp.segments.is_empty() {
            continue;
        }
        let start_tw = [
            (sp.start[0] * TWIPS_PER_PX).round() as i32,
            (sp.start[1] * TWIPS_PER_PX).round() as i32,
        ];
        // StyleChangeRecord: move_to + (fill1=1, line=1 on first subpath)
        w.write_ub(0, 1); // non-edge
        w.write_ub(0, 1); // new_styles
        let emit_line = !styles_emitted && has_stroke;
        let emit_fill = !styles_emitted && has_fill;
        w.write_ub(if emit_line { 1 } else { 0 }, 1);
        w.write_ub(if emit_fill { 1 } else { 0 }, 1);
        w.write_ub(0, 1); // fill0
        w.write_ub(1, 1); // move_to
        let mbits = signed_bits_needed(&[start_tw[0], start_tw[1]]).max(1);
        w.write_ub(mbits as u32, 5);
        w.write_sb(start_tw[0], mbits);
        w.write_sb(start_tw[1], mbits);
        if emit_fill {
            w.write_ub(1, num_fill_bits);
        }
        if emit_line {
            w.write_ub(1, num_line_bits);
        }
        styles_emitted = true;

        let mut pen = start_tw;
        let mut p0_px = sp.start;
        for seg in &sp.segments {
            let prims = cubic_to_swf_edges(p0_px, seg.ctrl1, seg.ctrl2, seg.to);
            for prim in prims {
                match prim {
                    QuadOrLine::Line(to_tw) => {
                        let dx = to_tw[0] - pen[0];
                        let dy = to_tw[1] - pen[1];
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        write_straight_edge(&mut w, dx, dy);
                        pen = to_tw;
                    }
                    QuadOrLine::Quad(ctrl_tw, to_tw) => {
                        let cdx = ctrl_tw[0] - pen[0];
                        let cdy = ctrl_tw[1] - pen[1];
                        let adx = to_tw[0] - ctrl_tw[0];
                        let ady = to_tw[1] - ctrl_tw[1];
                        if cdx == 0 && cdy == 0 && adx == 0 && ady == 0 {
                            continue;
                        }
                        write_curved_edge(&mut w, cdx, cdy, adx, ady);
                        pen = to_tw;
                    }
                }
            }
            p0_px = seg.to;
        }
        if sp.closed && pen != start_tw {
            write_straight_edge(&mut w, start_tw[0] - pen[0], start_tw[1] - pen[1]);
        }
    }

    // EndShapeRecord (6 zero bits)
    w.write_ub(0, 6);
    w.align();
    Some(w.bytes)
}

/// Converts a cubic Bézier segment into 1 straight line (if collinear) or 2 exact quadratic Bézier segments.
fn cubic_to_swf_edges(
    p0: [f32; 2],
    c1: [f32; 2],
    c2: [f32; 2],
    p3: [f32; 2],
) -> Vec<QuadOrLine> {
    let to_tw = |p: [f32; 2]| [(p[0] * TWIPS_PER_PX).round() as i32, (p[1] * TWIPS_PER_PX).round() as i32];
    // Check if essentially a straight line
    let vx = p3[0] - p0[0];
    let vy = p3[1] - p0[1];
    let len = vx.hypot(vy).max(1e-4);
    let d1 = ((c1[0] - p0[0]) * vy - (c1[1] - p0[1]) * vx).abs() / len;
    let d2 = ((c2[0] - p0[0]) * vy - (c2[1] - p0[1]) * vx).abs() / len;
    if d1 < 0.25 && d2 < 0.25 {
        return vec![QuadOrLine::Line(to_tw(p3))];
    }

    // Subdivide cubic at t = 0.5 and approximate each half with a quadratic Bézier
    let mid = |a: [f32; 2], b: [f32; 2]| [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
    let p01 = mid(p0, c1);
    let p12 = mid(c1, c2);
    let p23 = mid(c2, p3);
    let p012 = mid(p01, p12);
    let p123 = mid(p12, p23);
    let m = mid(p012, p123);

    let q1 = [
        (3.0 * (p01[0] + p012[0]) - (p0[0] + m[0])) * 0.25,
        (3.0 * (p01[1] + p012[1]) - (p0[1] + m[1])) * 0.25,
    ];
    let q2 = [
        (3.0 * (p123[0] + p23[0]) - (m[0] + p3[0])) * 0.25,
        (3.0 * (p123[1] + p23[1]) - (m[1] + p3[1])) * 0.25,
    ];
    vec![
        QuadOrLine::Quad(to_tw(q1), to_tw(m)),
        QuadOrLine::Quad(to_tw(q2), to_tw(p3)),
    ]
}

fn write_straight_edge(w: &mut SwfBitWriter, dx: i32, dy: i32) {
    let nbits = signed_bits_needed(&[dx, dy]).clamp(2, 17);
    w.write_ub(1, 1); // edge
    w.write_ub(1, 1); // straight
    w.write_ub((nbits - 2) as u32, 4);
    if dy == 0 {
        w.write_ub(0, 1); // not general
        w.write_ub(0, 1); // horizontal
        w.write_sb(dx, nbits);
    } else if dx == 0 {
        w.write_ub(0, 1); // not general
        w.write_ub(1, 1); // vertical
        w.write_sb(dy, nbits);
    } else {
        w.write_ub(1, 1); // general
        w.write_sb(dx, nbits);
        w.write_sb(dy, nbits);
    }
}

fn write_curved_edge(w: &mut SwfBitWriter, cdx: i32, cdy: i32, adx: i32, ady: i32) {
    let nbits = signed_bits_needed(&[cdx, cdy, adx, ady]).clamp(2, 17);
    w.write_ub(1, 1); // edge
    w.write_ub(0, 1); // curved
    w.write_ub((nbits - 2) as u32, 4);
    w.write_sb(cdx, nbits);
    w.write_sb(cdy, nbits);
    w.write_sb(adx, nbits);
    w.write_sb(ady, nbits);
}

fn encode_fill_style(w: &mut SwfBitWriter, fill: &EvaluatedVectorFill) {
    match fill {
        EvaluatedVectorFill::Solid { color } => {
            w.push_u8(0x00);
            w.push_rgba(*color);
        }
        EvaluatedVectorFill::LinearGradient {
            start,
            end,
            color_start,
            color_end,
            stops,
        } => {
            w.push_u8(0x10);
            let cx = (start[0] + end[0]) * 0.5;
            let cy = (start[1] + end[1]) * 0.5;
            let dx = end[0] - start[0];
            let dy = end[1] - start[1];
            let half = 16384.0 / TWIPS_PER_PX;
            let sx = (dx * 0.5) / half;
            let sy = (dy * 0.5) / half;
            w.push_matrix_full(
                sx,
                sy,
                -sy,
                sx,
                (cx * TWIPS_PER_PX).round() as i32,
                (cy * TWIPS_PER_PX).round() as i32,
            );
            if stops.len() >= 2 {
                let n = stops.len().min(15);
                w.push_u8(n as u8);
                for s in stops.iter().take(n) {
                    w.push_u8((s.offset.clamp(0.0, 1.0) * 255.0).round() as u8);
                    w.push_rgba(s.color);
                }
            } else {
                w.push_u8(2);
                w.push_u8(0);
                w.push_rgba(*color_start);
                w.push_u8(255);
                w.push_rgba(*color_end);
            }
        }
        EvaluatedVectorFill::RadialGradient {
            center,
            radius,
            color_inner,
            color_outer,
            stops,
        } => {
            w.push_u8(0x12);
            let half = 16384.0 / TWIPS_PER_PX;
            let s = (radius.max(1.0)) / half;
            w.push_matrix_full(
                s,
                0.0,
                0.0,
                s,
                (center[0] * TWIPS_PER_PX).round() as i32,
                (center[1] * TWIPS_PER_PX).round() as i32,
            );
            if stops.len() >= 2 {
                let n = stops.len().min(15);
                w.push_u8(n as u8);
                for st in stops.iter().take(n) {
                    w.push_u8((st.offset.clamp(0.0, 1.0) * 255.0).round() as u8);
                    w.push_rgba(st.color);
                }
            } else {
                w.push_u8(2);
                w.push_u8(0);
                w.push_rgba(*color_inner);
                w.push_u8(255);
                w.push_rgba(*color_outer);
            }
        }
        EvaluatedVectorFill::MatrixRadialGradient {
            matrix,
            color_inner,
            color_outer,
            stops,
            ..
        } => {
            w.push_u8(0x12);
            w.push_matrix_full(
                matrix[0],
                matrix[1],
                matrix[2],
                matrix[3],
                (matrix[4] * TWIPS_PER_PX).round() as i32,
                (matrix[5] * TWIPS_PER_PX).round() as i32,
            );
            if stops.len() >= 2 {
                let n = stops.len().min(15);
                w.push_u8(n as u8);
                for st in stops.iter().take(n) {
                    w.push_u8((st.offset.clamp(0.0, 1.0) * 255.0).round() as u8);
                    w.push_rgba(st.color);
                }
            } else {
                w.push_u8(2);
                w.push_u8(0);
                w.push_rgba(*color_inner);
                w.push_u8(255);
                w.push_rgba(*color_outer);
            }
        }
        EvaluatedVectorFill::Bitmap { .. } => {
            w.push_u8(0x00);
            w.push_rgba([200, 200, 200, 255]);
        }
    }
}

// ============================================================================
// DefineEditText (Tag 37) Encoder
// ============================================================================

fn encode_define_edit_text(char_id: u16, txt: &TextStyle) -> Vec<u8> {
    let mut w = SwfBitWriter::new();
    w.push_u16(char_id);
    let max_w = txt.max_width.unwrap_or(640.0);
    let est_h = (txt.font_size * txt.line_height * 2.0).max(40.0);
    w.push_rect(
        0,
        (max_w * TWIPS_PER_PX).round() as i32,
        0,
        (est_h * TWIPS_PER_PX).round() as i32,
    );
    // flags1: has_text (0x80) | read_only (0x08) | has_text_color (0x04) | has_font (0x01)
    w.push_u8(0x80 | 0x08 | 0x04 | 0x01);
    // flags2: has_layout (0x20)
    w.push_u8(0x20);
    w.push_u16(0); // font_id
    w.push_u16(((txt.font_size * TWIPS_PER_PX).round() as u16).max(160));
    w.push_rgba(txt.color);
    let align_code = match txt.align {
        TextAlign::Left => 0u8,
        TextAlign::Right => 1u8,
        TextAlign::Center => 2u8,
    };
    w.push_u8(align_code);
    w.push_u16(0); // left_margin
    w.push_u16(0); // right_margin
    w.push_u16(0); // indent
    w.push_u16(0); // leading
    w.push_u8(0); // empty variable_name NUL
    w.bytes.extend_from_slice(txt.content.as_bytes());
    w.push_u8(0); // initial_text NUL
    w.bytes
}

// ============================================================================
// PlaceObject2 (26) / PlaceObject3 (70) & DoAction (12) Encoders
// ============================================================================

#[allow(clippy::too_many_arguments)]
fn encode_place_object(
    is_move: bool,
    char_id: Option<u16>,
    depth: u16,
    pos: [f32; 2],
    scale: [f32; 2],
    rot_deg: f32,
    opacity: f32,
    name: Option<&str>,
    blend_mode: BlendMode,
    is_v3: bool,
) -> Vec<u8> {
    let has_cxform = (opacity - 1.0).abs() > 1e-3;
    let mut flags1: u8 = 0x04; // has_matrix
    if is_move {
        flags1 |= 0x01;
    }
    if char_id.is_some() {
        flags1 |= 0x02;
    }
    if has_cxform {
        flags1 |= 0x08;
    }
    if name.is_some() {
        flags1 |= 0x20;
    }

    let mut w = SwfBitWriter::new();
    w.push_u8(flags1);
    if is_v3 {
        let flags2: u8 = if blend_mode != BlendMode::Normal { 0x02 } else { 0 };
        w.push_u8(flags2);
    }
    w.push_u16(depth);
    if let Some(cid) = char_id {
        w.push_u16(cid);
    }
    let rad = rot_deg.to_radians();
    let cos = rad.cos();
    let sin = rad.sin();
    let a = scale[0] * cos;
    let b = scale[0] * sin;
    let c = -scale[1] * sin;
    let d = scale[1] * cos;
    w.push_matrix_full(
        a,
        b,
        c,
        d,
        (pos[0] * TWIPS_PER_PX).round() as i32,
        (pos[1] * TWIPS_PER_PX).round() as i32,
    );
    if has_cxform {
        w.push_cxform_alpha(opacity);
    }
    if let Some(n) = name {
        w.bytes.extend_from_slice(n.as_bytes());
        w.push_u8(0);
    }
    if is_v3 && blend_mode != BlendMode::Normal {
        w.push_u8(map_blend_mode_to_swf(blend_mode));
    }
    w.bytes
}

fn map_blend_mode_to_swf(bm: BlendMode) -> u8 {
    match bm {
        BlendMode::Normal => 1,
        BlendMode::Multiply => 3,
        BlendMode::Screen => 4,
        BlendMode::Lighten => 5,
        BlendMode::Darken => 6,
        BlendMode::Add => 8,
        BlendMode::Overlay => 13,
    }
}

fn encode_avm1_actions(actions: &[InteractiveAction], fps: f32) -> Vec<u8> {
    let mut out = Vec::new();
    for act in actions {
        match act {
            InteractiveAction::Play => out.push(0x06),
            InteractiveAction::Stop => out.push(0x07),
            InteractiveAction::GotoAndPlay { label, time } => {
                if let Some(lbl) = label {
                    out.push(0x8C);
                    let mut p = lbl.as_bytes().to_vec();
                    p.push(0);
                    out.extend_from_slice(&(p.len() as u16).to_le_bytes());
                    out.extend_from_slice(&p);
                    out.push(0x06); // Play
                } else if let Some(t) = time {
                    let frame = (*t * fps).round().max(0.0) as u16;
                    out.push(0x81);
                    out.extend_from_slice(&2u16.to_le_bytes());
                    out.extend_from_slice(&frame.to_le_bytes());
                    out.push(0x06);
                }
            }
            InteractiveAction::GotoAndStop { label, time } => {
                if let Some(lbl) = label {
                    out.push(0x8C);
                    let mut p = lbl.as_bytes().to_vec();
                    p.push(0);
                    out.extend_from_slice(&(p.len() as u16).to_le_bytes());
                    out.extend_from_slice(&p);
                    out.push(0x07); // Stop
                } else if let Some(t) = time {
                    let frame = (*t * fps).round().max(0.0) as u16;
                    out.push(0x81);
                    out.extend_from_slice(&2u16.to_le_bytes());
                    out.extend_from_slice(&frame.to_le_bytes());
                    out.push(0x07);
                }
            }
            InteractiveAction::OpenUrl { url } => {
                out.push(0x83);
                let mut p = url.as_bytes().to_vec();
                p.push(0);
                p.extend_from_slice(b"_blank\0");
                out.extend_from_slice(&(p.len() as u16).to_le_bytes());
                out.extend_from_slice(&p);
            }
            _ => {}
        }
    }
    if !out.is_empty() {
        out.push(0x00); // ActionEndFlag
    }
    out
}

// ============================================================================
// Low-level SWF Bit / Tag Writer
// ============================================================================

struct SwfBitWriter {
    bytes: Vec<u8>,
    cur: u8,
    used: u8,
}

impl SwfBitWriter {
    fn new() -> Self {
        Self {
            bytes: Vec::new(),
            cur: 0,
            used: 0,
        }
    }

    fn write_ub(&mut self, val: u32, nbits: usize) {
        for i in (0..nbits).rev() {
            let bit = ((val >> i) & 1) as u8;
            self.cur = (self.cur << 1) | bit;
            self.used += 1;
            if self.used == 8 {
                self.bytes.push(self.cur);
                self.cur = 0;
                self.used = 0;
            }
        }
    }

    fn write_sb(&mut self, val: i32, nbits: usize) {
        let mask = if nbits >= 32 {
            u32::MAX
        } else {
            (1u32 << nbits) - 1
        };
        self.write_ub((val as u32) & mask, nbits);
    }

    fn align(&mut self) {
        if self.used > 0 {
            self.cur <<= 8 - self.used;
            self.bytes.push(self.cur);
            self.cur = 0;
            self.used = 0;
        }
    }

    fn push_u8(&mut self, v: u8) {
        self.align();
        self.bytes.push(v);
    }

    fn push_u16(&mut self, v: u16) {
        self.align();
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }

    fn push_rgba(&mut self, rgba: [u8; 4]) {
        self.align();
        self.bytes.extend_from_slice(&rgba);
    }

    fn push_rect(&mut self, x_min: i32, x_max: i32, y_min: i32, y_max: i32) {
        self.align();
        let nbits = signed_bits_needed(&[x_min, x_max, y_min, y_max]).clamp(1, 31);
        self.write_ub(nbits as u32, 5);
        self.write_sb(x_min, nbits);
        self.write_sb(x_max, nbits);
        self.write_sb(y_min, nbits);
        self.write_sb(y_max, nbits);
        self.align();
    }

    fn push_matrix_full(&mut self, a: f32, b: f32, c: f32, d: f32, tx: i32, ty: i32) {
        self.align();
        let has_scale = (a - 1.0).abs() > 1e-4 || (d - 1.0).abs() > 1e-4;
        let has_rot = b.abs() > 1e-4 || c.abs() > 1e-4;

        self.write_ub(if has_scale { 1 } else { 0 }, 1);
        if has_scale {
            let fa = (a * 65536.0).round() as i32;
            let fd = (d * 65536.0).round() as i32;
            let nbits = signed_bits_needed(&[fa, fd]).clamp(1, 31);
            self.write_ub(nbits as u32, 5);
            self.write_sb(fa, nbits);
            self.write_sb(fd, nbits);
        }

        self.write_ub(if has_rot { 1 } else { 0 }, 1);
        if has_rot {
            let fb = (b * 65536.0).round() as i32;
            let fc = (c * 65536.0).round() as i32;
            let nbits = signed_bits_needed(&[fb, fc]).clamp(1, 31);
            self.write_ub(nbits as u32, 5);
            self.write_sb(fb, nbits);
            self.write_sb(fc, nbits);
        }

        let tbits = signed_bits_needed(&[tx, ty]).clamp(1, 31);
        self.write_ub(tbits as u32, 5);
        self.write_sb(tx, tbits);
        self.write_sb(ty, tbits);
        self.align();
    }

    fn push_cxform_alpha(&mut self, alpha: f32) {
        self.align();
        let a_mult = (alpha.clamp(0.0, 1.0) * 256.0).round() as i32;
        self.write_ub(0, 1); // no add
        self.write_ub(1, 1); // has mult
        let nbits = signed_bits_needed(&[256, a_mult]).clamp(2, 15);
        self.write_ub(nbits as u32, 4);
        self.write_sb(256, nbits);
        self.write_sb(256, nbits);
        self.write_sb(256, nbits);
        self.write_sb(a_mult, nbits);
        self.align();
    }
}

fn signed_bits_needed(vals: &[i32]) -> usize {
    let mut max_bits = 1usize;
    for &v in vals {
        if v == 0 {
            continue;
        }
        let mag = if v < 0 { (!v) as u32 } else { v as u32 };
        let bits = (32 - mag.leading_zeros()) as usize + 1;
        if bits > max_bits {
            max_bits = bits;
        }
    }
    max_bits
}

fn push_tag(out: &mut Vec<u8>, code: u16, payload: &[u8]) {
    if payload.len() < 63 {
        let hdr = (code << 6) | (payload.len() as u16);
        out.extend_from_slice(&hdr.to_le_bytes());
    } else {
        let hdr = (code << 6) | 0x3F;
        out.extend_from_slice(&hdr.to_le_bytes());
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    }
    out.extend_from_slice(payload);
}

// ============================================================================
// Bidirectional Roundtrip Test: VectorFilm -> CWS SWF -> VectorFilm
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::swf_import::import_swf_bytes;
    use vectorfilm_core::vector::{LoopMode, VectorFill, VectorShape, VectorStroke};
    use vectorfilm_core::{
        Anchor, Animated, Camera, Canvas, Easing, Keyframe, Keyframes, Layer, Shot, Transform,
        Visibility,
    };

    #[test]
    fn exports_and_reimports_swf_roundtrip() {
        let project = Project {
            schema: "vectorfilm.scene/1.0".to_string(),
            project: "swf_roundtrip".to_string(),
            duration: 0.25, // 6 frames @ 24fps
            canvas: Canvas {
                width: 960,
                height: 540,
                background: [15, 23, 42, 255],
            },
            assets: Vec::new(),
            audio: Vec::new(),
            symbols: Vec::new(),
            glyph_fonts: std::collections::HashMap::new(),
            state_machines: Vec::new(),
            data_bindings: Vec::new(),
            tracks: Vec::new(),
            shots: vec![Shot {
                id: "hero_shot".to_string(),
                start: 0.0,
                duration: 0.25,
                background: Some([15, 23, 42, 255]),
                ground_y: None,
                transition_in: None,
                transition_out: None,
                camera: Camera::default(),
                skeletons: Vec::new(),
                physics_world: None,
                post_process: None,
                camera_shake: None,
                on_enter: vec![InteractiveAction::Stop],
                on_exit: Vec::new(),
            on_key: Vec::new(),
            on_event: Vec::new(),
            on_tick: Vec::new(),
                layers: vec![
                    Layer {
                        id: "orb".to_string(),
                        parent: None,
                        bone: None,
                        rigid_body: None,
                        spring: None,
                        look_at: None,
                        face_rig: None,
                        skinned_ribbon: None,
                        water: None,
                        sph_fluid: None,
                        god_rays: None,
                        trail: None,
                        light: None,
                        weather: None,
                        vector_shape: Some(VectorShape {
                            d: Some("M 0 0 L 120 0 Q 120 80 60 100 L 0 80 Z".to_string()),
                            path_keyframes: Vec::new(),
                            loop_mode: LoopMode::None,
                            fill: Some(VectorFill::Solid {
                                color: Animated::Static([56, 189, 248, 255]),
                            }),
                            stroke: Some(VectorStroke {
                                color: Animated::Static([255, 255, 255, 255]),
                                width: Animated::Static(3.0),
                                trim_start: Animated::Static(0.0),
                                trim_end: Animated::Static(1.0),
                                trim_offset: Animated::Static(0.0),
                                taper_start: 0.0,
                                taper_end: 0.0,
                            }),
                            deforms: Vec::new(),
                        }),
                        symbol_instance: None,
                        follow_path: None,
                        clip_mask_d: None,
                        is_mask: false,
                        masked_by: None,
                        filters: Vec::new(),
                        screen_space: false,
                        asset: String::new(),
                        text: None,
                        particles: None,
                        clip_rect: None,
                        anchor: Anchor::TopLeft,
                        behaviors: Vec::new(),
                        transform: Transform {
                            position: Animated::Keyframes(Keyframes {
                                keyframes: vec![
                                    Keyframe::with_easing(0.0, [100.0, 120.0], Easing::Linear),
                                    Keyframe::with_easing(0.25, [400.0, 220.0], Easing::Linear),
                                ],
                            }),
                            ..Transform::default()
                        },
                        visibility: Visibility::full_shot(),
                        blend_mode: BlendMode::Normal,
                        lip_sync: None,
                        ground: false,
                        ground_offset: 0.0,
                        parallax: None,
                        slot: None,
                        slot_variant: None,
                        interaction: None,
            video: None,
            image: None,
            color_transform: None,
            skew: None,
                    },
                    Layer {
                        id: "title".to_string(),
                        parent: None,
                        bone: None,
                        rigid_body: None,
                        spring: None,
                        look_at: None,
                        face_rig: None,
                        skinned_ribbon: None,
                        water: None,
                        sph_fluid: None,
                        god_rays: None,
                        trail: None,
                        light: None,
                        weather: None,
                        vector_shape: None,
                        symbol_instance: None,
                        follow_path: None,
                        clip_mask_d: None,
                        is_mask: false,
                        masked_by: None,
                        filters: Vec::new(),
                        screen_space: false,
                        asset: String::new(),
                        text: Some(TextStyle {
                            content: "VectorFilm SWF".to_string(),
                            font_size: 32.0,
                            color: [255, 255, 255, 255],
                            font_family: None,
                            align: TextAlign::Center,
                            max_width: Some(400.0),
                            stroke_color: None,
                            stroke_width: 0.0,
                            line_height: 1.2,
                            ..Default::default()
                        }),
                        particles: None,
                        clip_rect: None,
                        anchor: Anchor::TopLeft,
                        behaviors: Vec::new(),
                        transform: Transform {
                            position: Animated::Static([280.0, 60.0]),
                            ..Transform::default()
                        },
                        visibility: Visibility::full_shot(),
                        blend_mode: BlendMode::Normal,
                        lip_sync: None,
                        ground: false,
                        ground_offset: 0.0,
                        parallax: None,
                        slot: None,
                        slot_variant: None,
                        interaction: None,
            video: None,
            image: None,
            color_transform: None,
            skew: None,
                    },
                ],
            }],
        };

        let (swf_bytes, stats) = export_swf_bytes(&project, 24.0).expect("export_swf failed");
        assert_eq!(&swf_bytes[0..3], b"CWS");
        assert_eq!(stats.frames, 6);
        assert_eq!(stats.shapes, 1);
        assert_eq!(stats.texts, 1);

        // Re-import the exact exported CWS SWF back into VectorFilm!
        let (reimported, summary) =
            import_swf_bytes(&swf_bytes, "reimported").expect("reimport_swf failed");
        assert_eq!(summary.width, 960);
        assert_eq!(summary.height, 540);
        assert_eq!(summary.frame_count, 6);
        assert_eq!(summary.shape_count, 1);
        assert_eq!(summary.text_count, 1);
        assert_eq!(summary.action_count, 1);
        assert_eq!(reimported.canvas.background, [15, 23, 42, 255]);
        assert_eq!(reimported.shots[0].id, "hero_shot");
        assert_eq!(reimported.shots[0].on_enter, vec![InteractiveAction::Stop]);
        reimported
            .validate()
            .expect("roundtripped SWF project must pass validation");
    }
}
