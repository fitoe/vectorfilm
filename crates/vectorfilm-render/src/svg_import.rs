use crate::RenderError;
use resvg::usvg;
use std::fs;
use std::path::{Path, PathBuf};
use vectorfilm_core::vector::{
    BezierPath, CubicSegment, FillRule, GradientStop, LoopMode, SymbolPart, VectorFill,
    VectorShape, VectorStroke, VectorSymbol,
};
use vectorfilm_core::Animated;

/// Imports an external SVG file (Figma / Illustrator / AI-generated vector art) into a native,
/// live-deformable `VectorSymbol` (preserving Bézier curves, compound holes, multi-stop gradients,
/// strokes, and `<g id="...">` part names).
pub fn import_svg_file_as_symbol(
    svg_path: &Path,
    symbol_id: &str,
    pivot_bottom_center: bool,
) -> Result<VectorSymbol, RenderError> {
    let bytes = fs::read(svg_path).map_err(|source| RenderError::AssetRead {
        path: svg_path.to_path_buf(),
        source,
    })?;
    import_svg_bytes_as_symbol(&bytes, symbol_id, pivot_bottom_center)
}

/// Parses raw SVG bytes into a native `VectorSymbol`.
pub fn import_svg_bytes_as_symbol(
    svg_bytes: &[u8],
    symbol_id: &str,
    pivot_bottom_center: bool,
) -> Result<VectorSymbol, RenderError> {
    let mut options = usvg::Options::default();
    options.fontdb = crate::shared_fontdb();
    let tree = usvg::Tree::from_data(svg_bytes, &options).map_err(|source| RenderError::SvgParse {
        path: PathBuf::from(format!("<import:{symbol_id}>")),
        source,
    })?;

    let sz = tree.size();
    let pivot = if pivot_bottom_center {
        [sz.width() * 0.5, sz.height()]
    } else {
        [sz.width() * 0.5, sz.height() * 0.5]
    };

    let mut parts = Vec::new();
    let mut counter = 0usize;
    collect_group_parts(tree.root(), None, pivot, &mut counter, &mut parts);

    Ok(VectorSymbol {
        id: symbol_id.to_string(),
        duration: 0.0,
        parts,
        layers: Vec::new(),
        default_slots: std::collections::HashMap::new(),
            glyph_runs: Vec::new(),
    })
}

fn collect_group_parts(
    group: &usvg::Group,
    parent_group_id: Option<&str>,
    pivot: [f32; 2],
    counter: &mut usize,
    out: &mut Vec<SymbolPart>,
) {
    let gid = if !group.id().is_empty() {
        Some(group.id())
    } else {
        parent_group_id
    };
    for node in group.children() {
        match node {
            usvg::Node::Group(sub) => collect_group_parts(sub, gid, pivot, counter, out),
            usvg::Node::Path(path) => {
                if !path.is_visible() {
                    continue;
                }
                let abs_t = path.abs_transform();
                let Some(mut bp) = convert_usvg_path(path.data(), abs_t, pivot) else {
                    continue;
                };
                if let Some(fill) = path.fill() {
                    if matches!(fill.rule(), usvg::FillRule::EvenOdd) {
                        bp.fill_rule = FillRule::EvenOdd;
                    }
                }
                let vfill = path
                    .fill()
                    .and_then(|f| convert_usvg_paint(f.paint(), f.opacity().get(), abs_t, pivot));
                let vstroke = path.stroke().and_then(|st| {
                    let color = match st.paint() {
                        usvg::Paint::Color(c) => [
                            c.red,
                            c.green,
                            c.blue,
                            (st.opacity().get() * 255.0).round() as u8,
                        ],
                        _ => [32, 32, 40, (st.opacity().get() * 255.0).round() as u8],
                    };
                    let scale_est = ((abs_t.sx * abs_t.sx + abs_t.ky * abs_t.ky).sqrt()
                        + (abs_t.kx * abs_t.kx + abs_t.sy * abs_t.sy).sqrt())
                        * 0.5;
                    Some(VectorStroke {
                        color: Animated::Static(color),
                        width: Animated::Static((st.width().get() * scale_est.max(0.01)).max(0.5)),
                        trim_start: Animated::Static(0.0),
                        trim_end: Animated::Static(1.0),
                        trim_offset: Animated::Static(0.0),
                        taper_start: 0.0,
                        taper_end: 0.0,
                    })
                });
                if vfill.is_none() && vstroke.is_none() {
                    continue;
                }

                let part_id = if !path.id().is_empty() {
                    path.id().to_string()
                } else if let Some(g) = gid {
                    let id = format!("{g}_{}", *counter);
                    *counter += 1;
                    id
                } else {
                    let id = format!("part_{}", *counter);
                    *counter += 1;
                    id
                };

                out.push(SymbolPart {
                    id: part_id,
                    offset: [0.0, 0.0],
                    shape: VectorShape {
                        d: None,
                        path_keyframes: vec![vectorfilm_core::vector::VectorPathKeyframe {
                            time: 0.0,
                            d: None,
                            path: Some(bp),
                            easing: vectorfilm_core::Easing::Linear,
                        }],
                        loop_mode: LoopMode::None,
                        fill: vfill,
                        stroke: vstroke,
                        deforms: Vec::new(),
                    },
                });
            }
            usvg::Node::Text(text) => {
                collect_group_parts(text.flattened(), gid, pivot, counter, out);
            }
            usvg::Node::Image(_) => {}
        }
    }
}

fn xform_pt(x: f32, y: f32, t: usvg::Transform, pivot: [f32; 2]) -> [f32; 2] {
    let mut pt = resvg::tiny_skia::Point::from_xy(x, y);
    t.map_point(&mut pt);
    [pt.x - pivot[0], pt.y - pivot[1]]
}

fn convert_usvg_path(
    data: &resvg::tiny_skia::Path,
    abs_t: usvg::Transform,
    pivot: [f32; 2],
) -> Option<BezierPath> {
    let mut subpaths: Vec<BezierPath> = Vec::new();
    let mut start = [0.0_f32; 2];
    let mut cur = [0.0_f32; 2];
    let mut segs: Vec<CubicSegment> = Vec::new();
    let mut closed = false;
    let mut has_start = false;

    for seg in data.segments() {
        match seg {
            resvg::tiny_skia::PathSegment::MoveTo(p) => {
                if has_start && !segs.is_empty() {
                    subpaths.push(BezierPath {
                        start,
                        segments: std::mem::take(&mut segs),
                        closed,
                        subpaths: Vec::new(),
                        fill_rule: FillRule::NonZero,
                    });
                    closed = false;
                }
                start = xform_pt(p.x, p.y, abs_t, pivot);
                cur = start;
                has_start = true;
            }
            resvg::tiny_skia::PathSegment::LineTo(p) => {
                let to = xform_pt(p.x, p.y, abs_t, pivot);
                let c1 = [
                    cur[0] + (to[0] - cur[0]) / 3.0,
                    cur[1] + (to[1] - cur[1]) / 3.0,
                ];
                let c2 = [
                    cur[0] + (to[0] - cur[0]) * 2.0 / 3.0,
                    cur[1] + (to[1] - cur[1]) * 2.0 / 3.0,
                ];
                segs.push(CubicSegment {
                    ctrl1: c1,
                    ctrl2: c2,
                    to,
                });
                cur = to;
            }
            resvg::tiny_skia::PathSegment::QuadTo(q, p) => {
                let qp = xform_pt(q.x, q.y, abs_t, pivot);
                let to = xform_pt(p.x, p.y, abs_t, pivot);
                let c1 = [
                    cur[0] + (qp[0] - cur[0]) * (2.0 / 3.0),
                    cur[1] + (qp[1] - cur[1]) * (2.0 / 3.0),
                ];
                let c2 = [
                    to[0] + (qp[0] - to[0]) * (2.0 / 3.0),
                    to[1] + (qp[1] - to[1]) * (2.0 / 3.0),
                ];
                segs.push(CubicSegment {
                    ctrl1: c1,
                    ctrl2: c2,
                    to,
                });
                cur = to;
            }
            resvg::tiny_skia::PathSegment::CubicTo(p1, p2, p) => {
                let c1 = xform_pt(p1.x, p1.y, abs_t, pivot);
                let c2 = xform_pt(p2.x, p2.y, abs_t, pivot);
                let to = xform_pt(p.x, p.y, abs_t, pivot);
                segs.push(CubicSegment {
                    ctrl1: c1,
                    ctrl2: c2,
                    to,
                });
                cur = to;
            }
            resvg::tiny_skia::PathSegment::Close => {
                closed = true;
                if (cur[0] - start[0]).hypot(cur[1] - start[1]) > 0.5 {
                    let c1 = [
                        cur[0] + (start[0] - cur[0]) / 3.0,
                        cur[1] + (start[1] - cur[1]) / 3.0,
                    ];
                    let c2 = [
                        cur[0] + (start[0] - cur[0]) * 2.0 / 3.0,
                        cur[1] + (start[1] - cur[1]) * 2.0 / 3.0,
                    ];
                    segs.push(CubicSegment {
                        ctrl1: c1,
                        ctrl2: c2,
                        to: start,
                    });
                }
                cur = start;
            }
        }
    }

    if !segs.is_empty() {
        subpaths.push(BezierPath {
            start,
            segments: segs,
            closed,
            subpaths: Vec::new(),
            fill_rule: FillRule::NonZero,
        });
    }
    if subpaths.is_empty() {
        return None;
    }
    let mut primary = subpaths.remove(0);
    if !subpaths.is_empty() {
        primary.subpaths = subpaths;
        primary.fill_rule = FillRule::EvenOdd;
    }
    Some(primary)
}

fn convert_usvg_paint(
    paint: &usvg::Paint,
    opacity: f32,
    abs_t: usvg::Transform,
    pivot: [f32; 2],
) -> Option<VectorFill> {
    match paint {
        usvg::Paint::Color(c) => Some(VectorFill::Solid {
            color: Animated::Static([c.red, c.green, c.blue, (opacity * 255.0).round() as u8]),
        }),
        usvg::Paint::LinearGradient(lg) => {
            let gt = abs_t.pre_concat(lg.transform());
            let start = xform_pt(lg.x1(), lg.y1(), gt, pivot);
            let end = xform_pt(lg.x2(), lg.y2(), gt, pivot);
            let stops: Vec<GradientStop> = lg
                .stops()
                .iter()
                .map(|s| {
                    let c = s.color();
                    let a = (s.opacity().get() * opacity * 255.0).round() as u8;
                    GradientStop {
                        offset: s.offset().get(),
                        color: Animated::Static([c.red, c.green, c.blue, a]),
                    }
                })
                .collect();
            let cs = stops
                .first()
                .map(|s| s.color.clone())
                .unwrap_or(Animated::Static([255, 255, 255, 255]));
            let ce = stops
                .last()
                .map(|s| s.color.clone())
                .unwrap_or(Animated::Static([255, 255, 255, 255]));
            Some(VectorFill::LinearGradient {
                start,
                end,
                color_start: cs,
                color_end: ce,
                stops,
            })
        }
        usvg::Paint::RadialGradient(rg) => {
            let gt = abs_t.pre_concat(rg.transform());
            let center = xform_pt(rg.cx(), rg.cy(), gt, pivot);
            let edge = xform_pt(rg.cx() + rg.r().get(), rg.cy(), gt, pivot);
            let radius = (edge[0] - center[0]).hypot(edge[1] - center[1]).max(1.0);
            let stops: Vec<GradientStop> = rg
                .stops()
                .iter()
                .map(|s| {
                    let c = s.color();
                    let a = (s.opacity().get() * opacity * 255.0).round() as u8;
                    GradientStop {
                        offset: s.offset().get(),
                        color: Animated::Static([c.red, c.green, c.blue, a]),
                    }
                })
                .collect();
            let ci = stops
                .first()
                .map(|s| s.color.clone())
                .unwrap_or(Animated::Static([255, 255, 255, 255]));
            let co = stops
                .last()
                .map(|s| s.color.clone())
                .unwrap_or(Animated::Static([255, 255, 255, 255]));
            Some(VectorFill::RadialGradient {
                center,
                radius,
                color_inner: ci,
                color_outer: co,
                stops,
            })
        }
        usvg::Paint::Pattern(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_svg_with_groups_gradients_and_compound_holes_as_native_symbol() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="200" viewBox="0 0 200 200">
          <defs>
            <linearGradient id="g1" x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" stop-color="#ff6688"/>
              <stop offset="50%" stop-color="#ffcc44"/>
              <stop offset="100%" stop-color="#4488ff"/>
            </linearGradient>
          </defs>
          <g id="badge">
            <path d="M 20,20 L 180,20 L 180,180 L 20,180 Z M 60,60 L 140,60 L 140,140 L 60,140 Z"
                  fill="url(#g1)" fill-rule="evenodd" stroke="#221122" stroke-width="4"/>
          </g>
        </svg>"##;
        let sym = import_svg_bytes_as_symbol(svg, "hero_badge", false).expect("import svg");
        assert_eq!(sym.id, "hero_badge");
        assert_eq!(sym.parts.len(), 1);
        assert!(sym.parts[0].id.starts_with("badge"));
        let bp = sym.parts[0].shape.path_keyframes[0].path.as_ref().unwrap();
        assert_eq!(bp.subpaths.len(), 1);
        assert_eq!(bp.fill_rule, FillRule::EvenOdd);
        assert!(sym.parts[0].shape.stroke.is_some());
        match sym.parts[0].shape.fill.as_ref().unwrap() {
            VectorFill::LinearGradient { stops, .. } => assert_eq!(stops.len(), 3),
            other => panic!("expected linear gradient, got {other:?}"),
        }
    }
}
