pub use resvg::tiny_skia::Pixmap;
pub use resvg;
use resvg::tiny_skia::{
    BlendMode as SkiaBlendMode, Color, FilterQuality, Paint, PixmapPaint, Rect,
    Transform as SkiaTransform,
};
use resvg::usvg;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use thiserror::Error;
use vectorfilm_core::{BlendMode, EvaluatedScene, Project, TextStyle};

pub mod gpu;
pub mod svg_import;
pub mod svg_pipe;
pub mod trace_image;
pub mod vello_backend;

#[derive(Debug, Error)]
pub enum RenderError {
    #[error("failed to read asset {path}: {source}")]
    AssetRead {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("failed to parse SVG {path}: {source}")]
    SvgParse {
        path: PathBuf,
        source: usvg::Error,
    },
    #[error("failed to allocate pixmap ({width}x{height})")]
    PixmapAlloc { width: u32, height: u32 },
    #[error("failed to encode PNG: {message}")]
    PngEncode { message: String },
    #[error("failed to save PNG {path}: {message}")]
    PngSave { path: PathBuf, message: String },
    #[error("invalid fps: {0}")]
    InvalidFps(f32),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

/// Unified renderer interface for CPU (resvg) and future GPU (lyon + wgpu) backends.
pub trait VectorRenderer {
    fn backend_name(&self) -> &'static str;

    fn clear_cache(&mut self) {}

    fn render_scene(
        &mut self,
        scene: &EvaluatedScene,
        override_size: Option<(u32, u32)>,
    ) -> Result<Pixmap, RenderError>;

    fn render_frame_to_png_bytes(
        &mut self,
        project: &Project,
        time: f32,
        override_size: Option<(u32, u32)>,
    ) -> Result<Vec<u8>, RenderError> {
        let scene = project.evaluate_at(time);
        let pixmap = self.render_scene(&scene, override_size)?;
        pixmap
            .encode_png()
            .map_err(|e| RenderError::PngEncode { message: e.to_string() })
    }

    fn render_frame_to_png(
        &mut self,
        project: &Project,
        time: f32,
        output_path: &Path,
        override_size: Option<(u32, u32)>,
    ) -> Result<(), RenderError> {
        if let Some(parent) = output_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let scene = project.evaluate_at(time);
        let pixmap = self.render_scene(&scene, override_size)?;
        pixmap
            .save_png(output_path)
            .map_err(|e| RenderError::PngSave {
                path: output_path.to_path_buf(),
                message: e.to_string(),
            })?;
        Ok(())
    }

    fn render_sequence_to_png(
        &mut self,
        project: &Project,
        fps: f32,
        output_dir: &Path,
        override_size: Option<(u32, u32)>,
    ) -> Result<Vec<PathBuf>, RenderError> {
        if !fps.is_finite() || fps <= 0.0 {
            return Err(RenderError::InvalidFps(fps));
        }
        fs::create_dir_all(output_dir)?;
        let total_frames = ((project.duration * fps).round() as usize).max(1);
        let mut paths = Vec::with_capacity(total_frames);

        for frame_idx in 0..total_frames {
            let time = (frame_idx as f32 / fps).min(project.duration);
            let file_path = output_dir.join(format!("frame_{:04}.png", frame_idx));
            self.render_frame_to_png(project, time, &file_path, override_size)?;
            paths.push(file_path);
        }

        Ok(paths)
    }

    /// Renders a multi-frame film contact sheet (grid of keyframes) for Vision LLM / director review.
    fn render_contact_sheet_png(
        &mut self,
        project: &Project,
        times: &[f32],
        cols: u32,
        cell_size: (u32, u32),
        output_path: &Path,
    ) -> Result<(), RenderError> {
        let count = times.len().max(1) as u32;
        let cols = cols.max(1).min(count);
        let rows = (count + cols - 1) / cols;
        let pad = 8u32;
        let sheet_w = cols * cell_size.0 + (cols + 1) * pad;
        let sheet_h = rows * cell_size.1 + (rows + 1) * pad;
        let mut sheet = Pixmap::new(sheet_w, sheet_h).ok_or(RenderError::PixmapAlloc {
            width: sheet_w,
            height: sheet_h,
        })?;
        sheet.fill(Color::from_rgba8(12, 16, 28, 255));

        for (i, &t) in times.iter().enumerate() {
            let scene = project.evaluate_at(t.clamp(0.0, project.duration));
            let cell = self.render_scene(&scene, Some(cell_size))?;
            let col = (i as u32) % cols;
            let row = (i as u32) / cols;
            let ox = (pad + col * (cell_size.0 + pad)) as f32;
            let oy = (pad + row * (cell_size.1 + pad)) as f32;
            sheet.draw_pixmap(
                0,
                0,
                cell.as_ref(),
                &PixmapPaint::default(),
                SkiaTransform::from_translate(ox, oy),
                None,
            );
        }

        if let Some(parent) = output_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        sheet.save_png(output_path).map_err(|e| RenderError::PngSave {
            path: output_path.to_path_buf(),
            message: e.to_string(),
        })?;
        Ok(())
    }
}

pub(crate) fn shared_fontdb() -> Arc<usvg::fontdb::Database> {
    static DB: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = usvg::fontdb::Database::new();
        db.load_system_fonts();
        Arc::new(db)
    })
    .clone()
}

pub(crate) fn parse_text_svg(text: &TextStyle) -> Result<usvg::Tree, RenderError> {
    let escaped = text
        .content
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let [r, g, b, a] = text.color;
    let alpha = a as f32 / 255.0;
    let family = text
        .font_family
        .as_deref()
        .unwrap_or("Microsoft YaHei, Segoe UI, Arial, sans-serif");
    let line_h = text.font_size * text.line_height.max(1.0);
    let max_w = text.max_width.filter(|&w| w > text.font_size);

    // Industry-standard Unicode/CJK shaping & line-breaking via `cosmic-text` (`FontSystem` + `Buffer`)
    let mut font_system = cosmic_text::FontSystem::new();
    let metrics = cosmic_text::Metrics::new(text.font_size.max(8.0), line_h.max(8.0));
    let mut buffer = cosmic_text::Buffer::new(&mut font_system, metrics);
    buffer.set_wrap(cosmic_text::Wrap::WordOrGlyph);
    buffer.set_size(max_w, None);
    buffer.set_text(
        &text.content,
        &cosmic_text::Attrs::new(),
        cosmic_text::Shaping::Advanced,
        None,
    );
    buffer.shape_until_scroll(&mut font_system, false);

    let mut lines: Vec<String> = Vec::new();
    let mut measured_max_w = 0.0_f32;
    for run in buffer.layout_runs() {
        measured_max_w = measured_max_w.max(run.line_w);
        if let Some(first_glyph) = run.glyphs.first() {
            let start = first_glyph.start;
            let end = run.glyphs.last().map(|g| g.end).unwrap_or(start);
            if let Some(slice) = run.text.get(start..end) {
                lines.push(slice.trim_end_matches(['\r', '\n']).to_string());
                continue;
            }
        }
        lines.push(run.text.to_string());
    }
    if lines.is_empty() {
        lines.push(String::new());
    }

    let est_max_line_w = if measured_max_w > 1.0 {
        measured_max_w
    } else {
        lines
            .iter()
            .map(|l| {
                l.chars()
                    .map(|ch| {
                        if ch.is_ascii() {
                            text.font_size * 0.6
                        } else {
                            text.font_size * 1.05
                        }
                    })
                    .sum::<f32>()
            })
            .fold(0.0_f32, f32::max)
    };
    let pad = text.stroke_width.max(0.0) * 2.0 + 12.0;
    let width = max_w
        .unwrap_or(est_max_line_w)
        .max(est_max_line_w)
        .max(text.font_size * 2.0)
        + pad * 2.0;
    let height = (lines.len() as f32 * line_h + text.font_size * 0.4 + pad).max(text.font_size * 1.5);

    let (anchor_attr, x_pos) = match text.align {
        vectorfilm_core::TextAlign::Left => ("start", pad),
        vectorfilm_core::TextAlign::Center => ("middle", width * 0.5),
        vectorfilm_core::TextAlign::Right => ("end", width - pad),
    };

    let stroke_attr = if let Some([sr, sg, sb, sa]) = text.stroke_color {
        if text.stroke_width > 0.1 {
            let s_alpha = sa as f32 / 255.0;
            format!(
                r#" stroke="rgb({sr},{sg},{sb})" stroke-opacity="{s_alpha}" stroke-width="{}" stroke-linejoin="round" paint-order="stroke fill""#,
                text.stroke_width
            )
        } else {
            String::new()
        }
    } else {
        String::new()
    };

    let family_esc = family
        .replace('&', "&amp;")
        .replace('"', "'")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let mut tspans = String::new();
    for (i, line) in lines.iter().enumerate() {
        let esc = line
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        let y = pad * 0.5 + text.font_size * 1.02 + i as f32 * line_h;
        tspans.push_str(&format!(
            r#"  <text x="{x_pos}" y="{y}" text-anchor="{anchor_attr}" font-family="{family_esc}" font-size="{}" fill="rgb({r},{g},{b})" fill-opacity="{alpha}"{stroke_attr}>{esc}</text>
"#,
            text.font_size
        ));
    }
    let _ = escaped;
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}">
{tspans}</svg>"#
    );
    let mut options = usvg::Options::default();
    options.fontdb = shared_fontdb();
    usvg::Tree::from_str(&svg, &options).map_err(|source| RenderError::SvgParse {
        path: PathBuf::from("<inline-text>"),
        source,
    })
}

pub struct ResvgRenderer {
    base_dir: PathBuf,
    asset_cache: HashMap<String, usvg::Tree>,
    pixmap_cache: HashMap<String, Pixmap>,
    text_cache: HashMap<String, usvg::Tree>,
}

pub type SceneRenderer = ResvgRenderer;

impl ResvgRenderer {
    pub fn new(base_dir: impl AsRef<Path>) -> Self {
        Self {
            base_dir: base_dir.as_ref().to_path_buf(),
            asset_cache: HashMap::new(),
            pixmap_cache: HashMap::new(),
            text_cache: HashMap::new(),
        }
    }

    fn load_png(&mut self, relative_path: &str) -> Result<&Pixmap, RenderError> {
        if !self.pixmap_cache.contains_key(relative_path) {
            let full_path = self.base_dir.join(relative_path);
            let pix = Pixmap::load_png(&full_path).map_err(|e| RenderError::PngEncode {
                message: format!("failed to load PNG {}: {e}", full_path.display()),
            })?;
            self.pixmap_cache.insert(relative_path.to_string(), pix);
        }
        Ok(self.pixmap_cache.get(relative_path).unwrap())
    }

    fn load_text(&mut self, text: &TextStyle) -> Result<&usvg::Tree, RenderError> {
        let key = format!(
            "{}|{}|{:?}|{:?}|{:?}|{:?}|{:?}|{}",
            text.content,
            text.font_size,
            text.color,
            text.font_family,
            text.align,
            text.max_width,
            text.stroke_color,
            text.stroke_width
        );
        if !self.text_cache.contains_key(&key) {
            let tree = parse_text_svg(text)?;
            self.text_cache.insert(key.clone(), tree);
        }
        Ok(self.text_cache.get(&key).unwrap())
    }

    fn load_svg(&mut self, relative_path: &str) -> Result<&usvg::Tree, RenderError> {
        if !self.asset_cache.contains_key(relative_path) {
            let full_path = self.base_dir.join(relative_path);
            let bytes = fs::read(&full_path).map_err(|source| RenderError::AssetRead {
                path: full_path.clone(),
                source,
            })?;
            let mut options = usvg::Options::default();
            options.resources_dir = full_path.parent().map(|p| p.to_path_buf());
            let tree =
                usvg::Tree::from_data(&bytes, &options).map_err(|source| RenderError::SvgParse {
                    path: full_path,
                    source,
                })?;
            self.asset_cache.insert(relative_path.to_string(), tree);
        }
        Ok(self
            .asset_cache
            .get(relative_path)
            .expect("inserted into asset_cache"))
    }
}

impl VectorRenderer for ResvgRenderer {
    fn backend_name(&self) -> &'static str {
        "cpu-resvg"
    }

    fn clear_cache(&mut self) {
        self.asset_cache.clear();
        self.pixmap_cache.clear();
        self.text_cache.clear();
    }

    fn render_scene(
        &mut self,
        scene: &EvaluatedScene,
        override_size: Option<(u32, u32)>,
    ) -> Result<Pixmap, RenderError> {
        let (width, height) = override_size.unwrap_or((scene.canvas.width, scene.canvas.height));
        let mut pixmap =
            Pixmap::new(width, height).ok_or(RenderError::PixmapAlloc { width, height })?;
        let [r, g, b, a] = scene.background;
        pixmap.fill(Color::from_rgba8(r, g, b, a));

        let scale_x = width as f32 / scene.canvas.width.max(1) as f32;
        let scale_y = height as f32 / scene.canvas.height.max(1) as f32;
        let canvas_scale = SkiaTransform::from_scale(scale_x, scale_y);

        let camera_transform = if let Some(cam) = scene.camera {
            let cx = scene.canvas.width as f32 * 0.5;
            let cy = scene.canvas.height as f32 * 0.5;
            SkiaTransform::from_translate(cx, cy)
                .pre_scale(cam.zoom, cam.zoom)
                .pre_rotate(-cam.roll)
                .pre_translate(-cx - cam.position[0], -cy - cam.position[1])
        } else {
            SkiaTransform::identity()
        };

        for layer in &scene.layers {
            if layer.transform.opacity <= 0.0 {
                continue;
            }
            let effective_cam = if layer.screen_space {
                SkiaTransform::identity()
            } else {
                camera_transform
            };
            if let Some(mesh) = &layer.deformed_mesh {
                let mut paint = resvg::tiny_skia::Paint::default();
                paint.anti_alias = true;
                paint.blend_mode = map_blend_mode(layer.blend_mode);
                let world_tf = canvas_scale.pre_concat(effective_cam);
                for tri in mesh.indices.chunks_exact(3) {
                    let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
                    if let (Some(v0), Some(v1), Some(v2)) = (
                        mesh.vertices.get(i0),
                        mesh.vertices.get(i1),
                        mesh.vertices.get(i2),
                    ) {
                        let mut pb = resvg::tiny_skia::PathBuilder::new();
                        pb.move_to(v0.position[0], v0.position[1]);
                        pb.line_to(v1.position[0], v1.position[1]);
                        pb.line_to(v2.position[0], v2.position[1]);
                        pb.close();
                        if let Some(path) = pb.finish() {
                            let c0 = v0.color;
                            let c1 = v1.color;
                            let c2 = v2.color;
                            let r = (c0[0] + c1[0] + c2[0]) / 3.0;
                            let g = (c0[1] + c1[1] + c2[1]) / 3.0;
                            let b = (c0[2] + c1[2] + c2[2]) / 3.0;
                            let a = ((c0[3] + c1[3] + c2[3]) / 3.0) * layer.transform.opacity;
                            paint.set_color(Color::from_rgba(r, g, b, a).unwrap_or(Color::TRANSPARENT));
                            pixmap.fill_path(
                                &path,
                                &paint,
                                resvg::tiny_skia::FillRule::Winding,
                                world_tf,
                                None,
                            );
                        }
                    }
                }
                continue;
            }
            if let Some(vs) = &layer.vector_shape {
                let layer_local = SkiaTransform::from_translate(
                    layer.transform.position[0],
                    layer.transform.position[1],
                )
                .pre_rotate(layer.transform.rotation)
                .pre_scale(layer.transform.scale[0], layer.transform.scale[1]);
                let final_tf = canvas_scale
                    .pre_concat(effective_cam)
                    .pre_concat(layer_local);

                // Optional arbitrary Bézier vector clipping mask (supports Flash Mask Layer world transform & compound subpaths!)
                let mut vec_mask = None;
                if let Some(cm) = &layer.clip_mask {
                    if let Some(mut m) = resvg::tiny_skia::Mask::new(width, height) {
                        let mask_local = SkiaTransform::from_translate(
                            cm.transform.position[0],
                            cm.transform.position[1],
                        )
                        .pre_rotate(cm.transform.rotation)
                        .pre_scale(cm.transform.scale[0], cm.transform.scale[1]);
                        let mask_tf = canvas_scale
                            .pre_concat(effective_cam)
                            .pre_concat(mask_local);
                        if let Some(mpath) = build_skia_bezier_path(&cm.path) {
                            let rule = match cm.path.fill_rule {
                                vectorfilm_core::vector::FillRule::EvenOdd => {
                                    resvg::tiny_skia::FillRule::EvenOdd
                                }
                                vectorfilm_core::vector::FillRule::NonZero => {
                                    resvg::tiny_skia::FillRule::Winding
                                }
                            };
                            m.fill_path(&mpath, rule, true, mask_tf);
                            vec_mask = Some(m);
                        }
                    }
                }

                if let Some(fill) = &vs.fill {
                    if let Some(path) = build_skia_bezier_path(&vs.path) {
                        let skia_rule = match vs.path.fill_rule {
                            vectorfilm_core::vector::FillRule::EvenOdd => {
                                resvg::tiny_skia::FillRule::EvenOdd
                            }
                            vectorfilm_core::vector::FillRule::NonZero => {
                                resvg::tiny_skia::FillRule::Winding
                            }
                        };
                        let mut paint = resvg::tiny_skia::Paint::default();
                        paint.anti_alias = true;
                        paint.blend_mode = map_blend_mode(layer.blend_mode);
                        match fill {
                            vectorfilm_core::vector::EvaluatedVectorFill::Solid { color } => {
                                let a = ((color[3] as f32 / 255.0) * layer.transform.opacity)
                                    .clamp(0.0, 1.0);
                                paint.set_color(
                                    Color::from_rgba(
                                        color[0] as f32 / 255.0,
                                        color[1] as f32 / 255.0,
                                        color[2] as f32 / 255.0,
                                        a,
                                    )
                                    .unwrap_or(Color::TRANSPARENT),
                                );
                            }
                            vectorfilm_core::vector::EvaluatedVectorFill::LinearGradient {
                                start,
                                end,
                                color_start,
                                color_end,
                                stops,
                            } => {
                                let skia_stops: Vec<resvg::tiny_skia::GradientStop> = if stops.len() >= 2 {
                                    stops
                                        .iter()
                                        .map(|s| {
                                            let c = Color::from_rgba(
                                                s.color[0] as f32 / 255.0,
                                                s.color[1] as f32 / 255.0,
                                                s.color[2] as f32 / 255.0,
                                                (s.color[3] as f32 / 255.0) * layer.transform.opacity,
                                            )
                                            .unwrap_or(Color::TRANSPARENT);
                                            resvg::tiny_skia::GradientStop::new(s.offset, c)
                                        })
                                        .collect()
                                } else {
                                    let c0 = Color::from_rgba(
                                        color_start[0] as f32 / 255.0,
                                        color_start[1] as f32 / 255.0,
                                        color_start[2] as f32 / 255.0,
                                        (color_start[3] as f32 / 255.0) * layer.transform.opacity,
                                    )
                                    .unwrap_or(Color::TRANSPARENT);
                                    let c1 = Color::from_rgba(
                                        color_end[0] as f32 / 255.0,
                                        color_end[1] as f32 / 255.0,
                                        color_end[2] as f32 / 255.0,
                                        (color_end[3] as f32 / 255.0) * layer.transform.opacity,
                                    )
                                    .unwrap_or(Color::TRANSPARENT);
                                    vec![
                                        resvg::tiny_skia::GradientStop::new(0.0, c0),
                                        resvg::tiny_skia::GradientStop::new(1.0, c1),
                                    ]
                                };
                                if let Some(sh) = resvg::tiny_skia::LinearGradient::new(
                                    resvg::tiny_skia::Point::from_xy(start[0], start[1]),
                                    resvg::tiny_skia::Point::from_xy(end[0], end[1]),
                                    skia_stops,
                                    resvg::tiny_skia::SpreadMode::Pad,
                                    SkiaTransform::identity(),
                                ) {
                                    paint.shader = sh;
                                }
                            }
                            vectorfilm_core::vector::EvaluatedVectorFill::RadialGradient {
                                center,
                                radius,
                                color_inner,
                                color_outer,
                                stops,
                            } => {
                                let skia_stops: Vec<resvg::tiny_skia::GradientStop> = if stops.len() >= 2 {
                                    stops
                                        .iter()
                                        .map(|s| {
                                            let c = Color::from_rgba(
                                                s.color[0] as f32 / 255.0,
                                                s.color[1] as f32 / 255.0,
                                                s.color[2] as f32 / 255.0,
                                                (s.color[3] as f32 / 255.0) * layer.transform.opacity,
                                            )
                                            .unwrap_or(Color::TRANSPARENT);
                                            resvg::tiny_skia::GradientStop::new(s.offset, c)
                                        })
                                        .collect()
                                } else {
                                    let c0 = Color::from_rgba(
                                        color_inner[0] as f32 / 255.0,
                                        color_inner[1] as f32 / 255.0,
                                        color_inner[2] as f32 / 255.0,
                                        (color_inner[3] as f32 / 255.0) * layer.transform.opacity,
                                    )
                                    .unwrap_or(Color::TRANSPARENT);
                                    let c1 = Color::from_rgba(
                                        color_outer[0] as f32 / 255.0,
                                        color_outer[1] as f32 / 255.0,
                                        color_outer[2] as f32 / 255.0,
                                        (color_outer[3] as f32 / 255.0) * layer.transform.opacity,
                                    )
                                    .unwrap_or(Color::TRANSPARENT);
                                    vec![
                                        resvg::tiny_skia::GradientStop::new(0.0, c0),
                                        resvg::tiny_skia::GradientStop::new(1.0, c1),
                                    ]
                                };
                                if let Some(sh) = resvg::tiny_skia::RadialGradient::new(
                                    resvg::tiny_skia::Point::from_xy(center[0], center[1]),
                                    resvg::tiny_skia::Point::from_xy(center[0], center[1]),
                                    (*radius).max(1.0),
                                    skia_stops,
                                    resvg::tiny_skia::SpreadMode::Pad,
                                    SkiaTransform::identity(),
                                ) {
                                    paint.shader = sh;
                                }
                            }
                            vectorfilm_core::vector::EvaluatedVectorFill::MatrixRadialGradient {
                                matrix,
                                color_inner,
                                color_outer,
                                stops,
                                ..
                            } => {
                                let skia_stops: Vec<resvg::tiny_skia::GradientStop> = if stops.len() >= 2 {
                                    stops
                                        .iter()
                                        .map(|s| {
                                            let c = Color::from_rgba(
                                                s.color[0] as f32 / 255.0,
                                                s.color[1] as f32 / 255.0,
                                                s.color[2] as f32 / 255.0,
                                                (s.color[3] as f32 / 255.0) * layer.transform.opacity,
                                            )
                                            .unwrap_or(Color::TRANSPARENT);
                                            resvg::tiny_skia::GradientStop::new(s.offset, c)
                                        })
                                        .collect()
                                } else {
                                    let c0 = Color::from_rgba(
                                        color_inner[0] as f32 / 255.0,
                                        color_inner[1] as f32 / 255.0,
                                        color_inner[2] as f32 / 255.0,
                                        (color_inner[3] as f32 / 255.0) * layer.transform.opacity,
                                    )
                                    .unwrap_or(Color::TRANSPARENT);
                                    let c1 = Color::from_rgba(
                                        color_outer[0] as f32 / 255.0,
                                        color_outer[1] as f32 / 255.0,
                                        color_outer[2] as f32 / 255.0,
                                        (color_outer[3] as f32 / 255.0) * layer.transform.opacity,
                                    )
                                    .unwrap_or(Color::TRANSPARENT);
                                    vec![
                                        resvg::tiny_skia::GradientStop::new(0.0, c0),
                                        resvg::tiny_skia::GradientStop::new(1.0, c1),
                                    ]
                                };
                                let gtf = SkiaTransform::from_row(
                                    matrix[0], matrix[1], matrix[2], matrix[3], matrix[4], matrix[5],
                                );
                                if let Some(sh) = resvg::tiny_skia::RadialGradient::new(
                                    resvg::tiny_skia::Point::from_xy(0.0, 0.0),
                                    resvg::tiny_skia::Point::from_xy(0.0, 0.0),
                                    819.2,
                                    skia_stops,
                                    resvg::tiny_skia::SpreadMode::Pad,
                                    gtf,
                                ) {
                                    paint.shader = sh;
                                }
                            }
                            vectorfilm_core::vector::EvaluatedVectorFill::Bitmap { .. } => {
                                paint.set_color_rgba8(200, 200, 200, (255.0 * layer.transform.opacity) as u8);
                            }
                        }
                        pixmap.fill_path(
                            &path,
                            &paint,
                            skia_rule,
                            final_tf,
                            vec_mask.as_ref(),
                        );
                    }
                }

                if let Some(st) = &vs.stroke {
                    let mut pieces = Vec::new();
                    for sub_path in std::iter::once(&vs.path).chain(vs.path.subpaths.iter()) {
                        let poly = sub_path.flatten(14);
                        pieces.extend(vectorfilm_core::vector::trim_polyline(
                            &poly,
                            st.trim_start,
                            st.trim_end,
                            st.trim_offset,
                        ));
                    }
                    let mut paint = resvg::tiny_skia::Paint::default();
                    paint.anti_alias = true;
                    paint.blend_mode = map_blend_mode(layer.blend_mode);
                    let a = ((st.color[3] as f32 / 255.0) * layer.transform.opacity).clamp(0.0, 1.0);
                    paint.set_color(
                        Color::from_rgba(
                            st.color[0] as f32 / 255.0,
                            st.color[1] as f32 / 255.0,
                            st.color[2] as f32 / 255.0,
                            a,
                        )
                        .unwrap_or(Color::TRANSPARENT),
                    );
                    let has_taper = st.taper_start > 0.001 || st.taper_end > 0.001;
                    let mut stroke = resvg::tiny_skia::Stroke::default();
                    stroke.width = st.width;
                    stroke.line_cap = resvg::tiny_skia::LineCap::Round;
                    stroke.line_join = resvg::tiny_skia::LineJoin::Round;
                    for piece in pieces {
                        if piece.len() < 2 {
                            continue;
                        }
                        if has_taper {
                            let outline = vectorfilm_core::vector::build_tapered_stroke_outline(
                                &piece,
                                st.width,
                                st.taper_start,
                                st.taper_end,
                            );
                            if outline.len() >= 3 {
                                let mut pb = resvg::tiny_skia::PathBuilder::new();
                                pb.move_to(outline[0][0], outline[0][1]);
                                for p in &outline[1..] {
                                    pb.line_to(p[0], p[1]);
                                }
                                pb.close();
                                if let Some(path) = pb.finish() {
                                    pixmap.fill_path(
                                        &path,
                                        &paint,
                                        resvg::tiny_skia::FillRule::Winding,
                                        final_tf,
                                        vec_mask.as_ref(),
                                    );
                                }
                            }
                        } else {
                            let mut pb = resvg::tiny_skia::PathBuilder::new();
                            pb.move_to(piece[0][0], piece[0][1]);
                            for p in &piece[1..] {
                                pb.line_to(p[0], p[1]);
                            }
                            if let Some(path) = pb.finish() {
                                pixmap.stroke_path(
                                    &path,
                                    &paint,
                                    &stroke,
                                    final_tf,
                                    vec_mask.as_ref(),
                                );
                            }
                        }
                    }
                }
                continue;
            }
            let is_png = layer.text.is_none()
                && layer
                    .asset_source
                    .to_ascii_lowercase()
                    .ends_with(".png");

            if is_png {
                let src = self.load_png(&layer.asset_source)?;
                let img_w = src.width() as f32;
                let img_h = src.height() as f32;
                let half_w = img_w * 0.5;
                let half_h = img_h * 0.5;
                let anchor_offset = match layer.anchor {
                    vectorfilm_core::Anchor::TopLeft => [0.0, 0.0],
                    vectorfilm_core::Anchor::Center => [-half_w, -half_h],
                    vectorfilm_core::Anchor::BottomCenter => [-half_w, -img_h],
                };
                let layer_local = SkiaTransform::from_translate(
                    layer.transform.position[0] + anchor_offset[0],
                    layer.transform.position[1] + anchor_offset[1],
                )
                .pre_translate(half_w, half_h)
                .pre_rotate(layer.transform.rotation)
                .pre_scale(layer.transform.scale[0], layer.transform.scale[1])
                .pre_translate(-half_w, -half_h);
                let final_transform = canvas_scale
                    .pre_concat(effective_cam)
                    .pre_concat(layer_local);
                let paint = PixmapPaint {
                    opacity: layer.transform.opacity,
                    blend_mode: map_blend_mode(layer.blend_mode),
                    quality: FilterQuality::Bilinear,
                };
                pixmap.draw_pixmap(0, 0, src.as_ref(), &paint, final_transform, None);
                continue;
            }

            let tree = if let Some(txt) = &layer.text {
                self.load_text(txt)?
            } else if layer.asset_source.is_empty() {
                continue;
            } else {
                self.load_svg(&layer.asset_source)?
            };
            let svg_size = tree.size();
            let half_w = svg_size.width() * 0.5;
            let half_h = svg_size.height() * 0.5;
            let anchor_offset = match layer.anchor {
                vectorfilm_core::Anchor::TopLeft => [0.0, 0.0],
                vectorfilm_core::Anchor::Center => [-half_w, -half_h],
                vectorfilm_core::Anchor::BottomCenter => [-half_w, -svg_size.height()],
            };

            let layer_local = SkiaTransform::from_translate(
                layer.transform.position[0] + anchor_offset[0],
                layer.transform.position[1] + anchor_offset[1],
            )
            .pre_translate(half_w, half_h)
            .pre_rotate(layer.transform.rotation)
            .pre_scale(layer.transform.scale[0], layer.transform.scale[1])
            .pre_translate(-half_w, -half_h);

            let final_transform = canvas_scale
                .pre_concat(camera_transform)
                .pre_concat(layer_local);

            let needs_offscreen = layer.transform.opacity < 1.0 - f32::EPSILON
                || layer.blend_mode != BlendMode::Normal
                || layer.clip_rect.is_some();

            if !needs_offscreen {
                resvg::render(tree, final_transform, &mut pixmap.as_mut());
            } else {
                let mut layer_pixmap = Pixmap::new(width, height)
                    .ok_or(RenderError::PixmapAlloc { width, height })?;
                resvg::render(tree, final_transform, &mut layer_pixmap.as_mut());

                let mut mask = None;
                if let Some([cx, cy, cw, ch]) = layer.clip_rect {
                    if let Some(mut m) = resvg::tiny_skia::Mask::new(width, height) {
                        let sx = (cx * scale_x).max(0.0);
                        let sy = (cy * scale_y).max(0.0);
                        let sw = (cw * scale_x).max(0.0);
                        let sh = (ch * scale_y).max(0.0);
                        if let Some(r) = Rect::from_xywh(sx, sy, sw, sh) {
                            let mut pb = resvg::tiny_skia::PathBuilder::new();
                            pb.push_rect(r);
                            if let Some(path) = pb.finish() {
                                m.fill_path(
                                    &path,
                                    resvg::tiny_skia::FillRule::Winding,
                                    false,
                                    SkiaTransform::identity(),
                                );
                                mask = Some(m);
                            }
                        }
                    }
                }

                let paint = PixmapPaint {
                    opacity: layer.transform.opacity,
                    blend_mode: map_blend_mode(layer.blend_mode),
                    ..PixmapPaint::default()
                };
                pixmap.draw_pixmap(
                    0,
                    0,
                    layer_pixmap.as_ref(),
                    &paint,
                    SkiaTransform::identity(),
                    mask.as_ref(),
                );
            }
        }

        if let Some(pp) = scene.post_process {
            apply_post_process(&mut pixmap, pp);
        }
        if let Some(tr) = scene.active_transition {
            apply_transition_overlay(&mut pixmap, tr);
        }

        if scene.shot_fade < 1.0 - f32::EPSILON {
            let fade_alpha = ((1.0 - scene.shot_fade).clamp(0.0, 1.0) * 255.0).round() as u8;
            if let Some(rect) = Rect::from_xywh(0.0, 0.0, width as f32, height as f32) {
                let mut paint = Paint::default();
                paint.set_color_rgba8(0, 0, 0, fade_alpha);
                pixmap.fill_rect(rect, &paint, SkiaTransform::identity(), None);
            }
        }

        Ok(pixmap)
    }
}

fn build_skia_bezier_path(
    bp: &vectorfilm_core::vector::BezierPath,
) -> Option<resvg::tiny_skia::Path> {
    let mut pb = resvg::tiny_skia::PathBuilder::new();
    pb.move_to(bp.start[0], bp.start[1]);
    for seg in &bp.segments {
        pb.cubic_to(
            seg.ctrl1[0],
            seg.ctrl1[1],
            seg.ctrl2[0],
            seg.ctrl2[1],
            seg.to[0],
            seg.to[1],
        );
    }
    if bp.closed {
        pb.close();
    }
    for sub in &bp.subpaths {
        pb.move_to(sub.start[0], sub.start[1]);
        for seg in &sub.segments {
            pb.cubic_to(
                seg.ctrl1[0],
                seg.ctrl1[1],
                seg.ctrl2[0],
                seg.ctrl2[1],
                seg.to[0],
                seg.to[1],
            );
        }
        if sub.closed {
            pb.close();
        }
    }
    pb.finish()
}

fn map_blend_mode(mode: BlendMode) -> SkiaBlendMode {
    match mode {
        BlendMode::Normal => SkiaBlendMode::SourceOver,
        BlendMode::Multiply => SkiaBlendMode::Multiply,
        BlendMode::Screen => SkiaBlendMode::Screen,
        BlendMode::Add => SkiaBlendMode::Plus,
        BlendMode::Overlay => SkiaBlendMode::Overlay,
        BlendMode::Darken => SkiaBlendMode::Darken,
        BlendMode::Lighten => SkiaBlendMode::Lighten,
    }
}

/// Applies commercial post-processing filters (Bloom glow, film vignette, warmth grading)
/// to a rendered RGBA8 premultiplied Pixmap in-place.
pub(crate) fn apply_post_process(pixmap: &mut Pixmap, pp: vectorfilm_core::physics::PostProcess) {
    let w = pixmap.width() as usize;
    let h = pixmap.height() as usize;
    if w < 4 || h < 4 {
        return;
    }

    // 1. Fast 4x downsampled separable Bloom glow
    let bloom_intensity = pp.bloom_intensity.clamp(0.0, 2.0);
    let mut bloom_buf: Option<(usize, usize, Vec<[f32; 3]>)> = None;
    if bloom_intensity > 0.005 {
        let bw = (w / 4).max(1);
        let bh = (h / 4).max(1);
        let thresh = pp.bloom_threshold.clamp(0.1, 0.99);
        let data = pixmap.data();
        let mut bright = vec![[0.0_f32; 3]; bw * bh];

        for by in 0..bh {
            let sy = (by * 4).min(h - 1);
            for bx in 0..bw {
                let sx = (bx * 4).min(w - 1);
                let idx = (sy * w + sx) * 4;
                let r = data[idx] as f32 / 255.0;
                let g = data[idx + 1] as f32 / 255.0;
                let b = data[idx + 2] as f32 / 255.0;
                let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                if lum > thresh {
                    let boost = ((lum - thresh) / (1.0 - thresh).max(0.01)).min(1.5);
                    bright[by * bw + bx] = [r * boost, g * boost, b * boost];
                }
            }
        }

        // Two-pass separable box blur (radius 4 in quarter-res = ~16px glow)
        let mut tmp = vec![[0.0_f32; 3]; bw * bh];
        let rad: isize = 4;
        for _ in 0..2 {
            for y in 0..bh {
                for x in 0..bw {
                    let mut acc = [0.0_f32; 3];
                    let mut cnt = 0.0_f32;
                    for dx in -rad..=rad {
                        let nx = (x as isize + dx).clamp(0, bw as isize - 1) as usize;
                        let p = bright[y * bw + nx];
                        acc[0] += p[0];
                        acc[1] += p[1];
                        acc[2] += p[2];
                        cnt += 1.0;
                    }
                    tmp[y * bw + x] = [acc[0] / cnt, acc[1] / cnt, acc[2] / cnt];
                }
            }
            for y in 0..bh {
                for x in 0..bw {
                    let mut acc = [0.0_f32; 3];
                    let mut cnt = 0.0_f32;
                    for dy in -rad..=rad {
                        let ny = (y as isize + dy).clamp(0, bh as isize - 1) as usize;
                        let p = tmp[ny * bw + x];
                        acc[0] += p[0];
                        acc[1] += p[1];
                        acc[2] += p[2];
                        cnt += 1.0;
                    }
                    bright[y * bw + x] = [acc[0] / cnt, acc[1] / cnt, acc[2] / cnt];
                }
            }
        }
        bloom_buf = Some((bw, bh, bright));
    }

    // 2. Composite Bloom + Film Vignette + Warmth grading
    let vignette = pp.vignette.clamp(0.0, 0.9);
    let warmth = pp.warmth.clamp(-0.5, 0.5);
    let data = pixmap.data_mut();
    let inv_w = 1.0 / (w as f32);
    let inv_h = 1.0 / (h as f32);

    for y in 0..h {
        let ny = y as f32 * inv_h * 2.0 - 1.0;
        for x in 0..w {
            let nx = x as f32 * inv_w * 2.0 - 1.0;
            let idx = (y * w + x) * 4;
            let mut r = data[idx] as f32 / 255.0;
            let mut g = data[idx + 1] as f32 / 255.0;
            let mut b = data[idx + 2] as f32 / 255.0;

            if let Some((bw, bh, ref bdata)) = bloom_buf {
                let bx = (x / 4).min(bw - 1);
                let by = (y / 4).min(bh - 1);
                let gl = bdata[by * bw + bx];
                r += gl[0] * bloom_intensity;
                g += gl[1] * bloom_intensity;
                b += gl[2] * bloom_intensity;
            }

            if warmth.abs() > 0.001 {
                r *= 1.0 + warmth * 0.16;
                b *= 1.0 - warmth * 0.16;
            }

            if vignette > 0.001 {
                let dist2 = (nx * nx + ny * ny) * 0.5;
                let vig = (1.0 - dist2 * vignette).clamp(0.25, 1.0);
                r *= vig;
                g *= vig;
                b *= vig;
            }

            data[idx] = (r.clamp(0.0, 1.0) * 255.0).round() as u8;
            data[idx + 1] = (g.clamp(0.0, 1.0) * 255.0).round() as u8;
            data[idx + 2] = (b.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }

    // 2.5 Optional Radial Depth-of-Field edge blur (keeps center subject razor-sharp)
    let dof = pp.dof_blur.clamp(0.0, 1.0);
    if dof > 0.01 {
        let bw = (w / 2).max(1);
        let bh = (h / 2).max(1);
        let src = pixmap.data();
        let mut half = vec![[0.0_f32; 3]; bw * bh];
        for by in 0..bh {
            let sy = (by * 2).min(h - 1);
            for bx in 0..bw {
                let sx = (bx * 2).min(w - 1);
                let idx = (sy * w + sx) * 4;
                half[by * bw + bx] = [
                    src[idx] as f32 / 255.0,
                    src[idx + 1] as f32 / 255.0,
                    src[idx + 2] as f32 / 255.0,
                ];
            }
        }
        let mut blurred = vec![[0.0_f32; 3]; bw * bh];
        for y in 0..bh {
            for x in 0..bw {
                let mut acc = [0.0_f32; 3];
                let mut cnt = 0.0_f32;
                for dy in -2isize..=2 {
                    let ny = (y as isize + dy).clamp(0, bh as isize - 1) as usize;
                    for dx in -2isize..=2 {
                        let nx = (x as isize + dx).clamp(0, bw as isize - 1) as usize;
                        let p = half[ny * bw + nx];
                        acc[0] += p[0];
                        acc[1] += p[1];
                        acc[2] += p[2];
                        cnt += 1.0;
                    }
                }
                blurred[y * bw + x] = [acc[0] / cnt, acc[1] / cnt, acc[2] / cnt];
            }
        }
        let dst = pixmap.data_mut();
        for y in 0..h {
            let ny = y as f32 * inv_h * 2.0 - 1.0;
            for x in 0..w {
                let nx = x as f32 * inv_w * 2.0 - 1.0;
                let r2 = (nx * nx + ny * ny).sqrt();
                let mix = ((r2 - 0.45) / 0.75).clamp(0.0, 1.0) * dof;
                if mix > 0.01 {
                    let bx = (x / 2).min(bw - 1);
                    let by = (y / 2).min(bh - 1);
                    let bl = blurred[by * bw + bx];
                    let idx = (y * w + x) * 4;
                    let r = dst[idx] as f32 / 255.0;
                    let g = dst[idx + 1] as f32 / 255.0;
                    let b = dst[idx + 2] as f32 / 255.0;
                    dst[idx] = ((r + (bl[0] - r) * mix).clamp(0.0, 1.0) * 255.0).round() as u8;
                    dst[idx + 1] = ((g + (bl[1] - g) * mix).clamp(0.0, 1.0) * 255.0).round() as u8;
                    dst[idx + 2] = ((b + (bl[2] - b) * mix).clamp(0.0, 1.0) * 255.0).round() as u8;
                }
            }
        }
    }

    // 2.5. Scene-wide directional rim-light & atmospheric key wash
    let rim_int = pp.rim_intensity.clamp(0.0, 1.0);
    if rim_int > 0.005 {
        let data = pixmap.data_mut();
        let rad = pp.rim_angle_deg.to_radians();
        let lx = rad.cos();
        let ly = rad.sin();
        let rc = [
            pp.rim_color[0] as f32 / 255.0,
            pp.rim_color[1] as f32 / 255.0,
            pp.rim_color[2] as f32 / 255.0,
        ];
        let wf = (w.max(1) - 1) as f32;
        let hf = (h.max(1) - 1) as f32;
        for y in 0..h {
            let ny = (y as f32 / hf) * 2.0 - 1.0;
            for x in 0..w {
                let nx = (x as f32 / wf) * 2.0 - 1.0;
                // Directional light falloff strongest toward light-source side of frame
                let proj = ((nx * lx + ny * ly) * 0.5 + 0.5).clamp(0.0, 1.0);
                let boost = proj * proj * rim_int * 0.42;
                if boost > 0.002 {
                    let idx = (y * w + x) * 4;
                    let r = data[idx] as f32 / 255.0;
                    let g = data[idx + 1] as f32 / 255.0;
                    let b = data[idx + 2] as f32 / 255.0;
                    // Screen-blend directional rim tint so highlights stay silky without clipping
                    let nr = 1.0 - (1.0 - r) * (1.0 - rc[0] * boost);
                    let ng = 1.0 - (1.0 - g) * (1.0 - rc[1] * boost);
                    let nb = 1.0 - (1.0 - b) * (1.0 - rc[2] * boost);
                    data[idx] = (nr.clamp(0.0, 1.0) * 255.0).round() as u8;
                    data[idx + 1] = (ng.clamp(0.0, 1.0) * 255.0).round() as u8;
                    data[idx + 2] = (nb.clamp(0.0, 1.0) * 255.0).round() as u8;
                }
            }
        }
    }

    // 3. Cinematic widescreen letterbox bars (e.g. 0.11 = 2.39:1 anamorphic scope)
    let lb = pp.letterbox.clamp(0.0, 0.25);
    if lb > 0.005 {
        let data = pixmap.data_mut();
        let bar_h = ((h as f32) * lb).round() as usize;
        for y in 0..bar_h.min(h) {
            let row_start = y * w * 4;
            for x in 0..w {
                let idx = row_start + x * 4;
                data[idx] = 8;
                data[idx + 1] = 10;
                data[idx + 2] = 15;
                data[idx + 3] = 255;
            }
        }
        for y in h.saturating_sub(bar_h)..h {
            let row_start = y * w * 4;
            for x in 0..w {
                let idx = row_start + x * 4;
                data[idx] = 8;
                data[idx + 1] = 10;
                data[idx + 2] = 15;
                data[idx + 3] = 255;
            }
        }
    }
}

/// Applies non-fade cinematic transitions (`FlashCut`, `IrisCircle`, `WipeLeft`, `WipeRight`)
/// identically across both GPU (`WgpuRenderer`) and CPU (`ResvgRenderer`) backends.
pub(crate) fn apply_transition_overlay(
    pixmap: &mut Pixmap,
    tr: vectorfilm_core::EvaluatedTransition,
) {
    use vectorfilm_core::TransitionKind;
    let p = tr.progress.clamp(0.0, 1.0);
    if p >= 0.999 || matches!(tr.kind, TransitionKind::Fade | TransitionKind::WhipPan) {
        return;
    }
    let w = pixmap.width() as usize;
    let h = pixmap.height() as usize;
    let data = pixmap.data_mut();
    match tr.kind {
        TransitionKind::FlashCut => {
            let flash = (1.0 - p).clamp(0.0, 1.0);
            for px in data.chunks_exact_mut(4) {
                px[0] = (px[0] as f32 + (255.0 - px[0] as f32) * flash).round() as u8;
                px[1] = (px[1] as f32 + (255.0 - px[1] as f32) * flash).round() as u8;
                px[2] = (px[2] as f32 + (255.0 - px[2] as f32) * flash).round() as u8;
            }
        }
        TransitionKind::IrisCircle => {
            let cx = w as f32 * 0.5;
            let cy = h as f32 * 0.5;
            let max_r = cx.hypot(cy) + 6.0;
            let cur_r = max_r * p;
            let feather = 6.0_f32;
            for y in 0..h {
                let dy = y as f32 - cy;
                for x in 0..w {
                    let dx = x as f32 - cx;
                    let dist = dx.hypot(dy);
                    if dist > cur_r {
                        let mask = ((dist - cur_r) / feather).clamp(0.0, 1.0);
                        let keep = 1.0 - mask;
                        let idx = (y * w + x) * 4;
                        data[idx] = (data[idx] as f32 * keep) as u8;
                        data[idx + 1] = (data[idx + 1] as f32 * keep) as u8;
                        data[idx + 2] = (data[idx + 2] as f32 * keep) as u8;
                    }
                }
            }
        }
        TransitionKind::WipeLeft | TransitionKind::WipeRight => {
            let cut_x = if tr.kind == TransitionKind::WipeLeft {
                (w as f32 * p) as usize
            } else {
                (w as f32 * (1.0 - p)) as usize
            };
            for y in 0..h {
                let row = y * w * 4;
                for x in 0..w {
                    let hide = if tr.kind == TransitionKind::WipeLeft {
                        x > cut_x
                    } else {
                        x < cut_x
                    };
                    if hide {
                        let idx = row + x * 4;
                        data[idx] = 6;
                        data[idx + 1] = 8;
                        data[idx + 2] = 14;
                        data[idx + 3] = 255;
                    }
                }
            }
        }
        TransitionKind::Fade | TransitionKind::WhipPan => {}
    }
}

/// Draws a non-destructive 2D skeleton bone & joint debug overlay onto a rendered Pixmap.
pub fn draw_debug_bones_overlay(pixmap: &mut Pixmap, scene: &EvaluatedScene) {
    if scene.debug_bones.is_empty() {
        return;
    }
    let width = pixmap.width();
    let height = pixmap.height();
    let scale_x = width as f32 / scene.canvas.width.max(1) as f32;
    let scale_y = height as f32 / scene.canvas.height.max(1) as f32;
    let canvas_scale = SkiaTransform::from_scale(scale_x, scale_y);
    let camera_transform = if let Some(cam) = scene.camera {
        let cx = scene.canvas.width as f32 * 0.5;
        let cy = scene.canvas.height as f32 * 0.5;
        SkiaTransform::from_translate(cx, cy)
            .pre_scale(cam.zoom, cam.zoom)
            .pre_rotate(-cam.roll)
            .pre_translate(-cx - cam.position[0], -cy - cam.position[1])
    } else {
        SkiaTransform::identity()
    };
    let tf = canvas_scale.pre_concat(camera_transform);

    let mut line_paint = Paint::default();
    line_paint.anti_alias = true;
    line_paint.set_color_rgba8(56, 189, 248, 225);
    let mut stroke = resvg::tiny_skia::Stroke::default();
    stroke.width = 2.4;

    let mut joint_paint = Paint::default();
    joint_paint.anti_alias = true;
    joint_paint.set_color_rgba8(250, 204, 21, 240);

    for &[x0, y0, x1, y1] in &scene.debug_bones {
        let mut pb = resvg::tiny_skia::PathBuilder::new();
        pb.move_to(x0, y0);
        pb.line_to(x1, y1);
        if let Some(path) = pb.finish() {
            pixmap.stroke_path(&path, &line_paint, &stroke, tf, None);
        }
        if let Some(circle) = resvg::tiny_skia::PathBuilder::from_circle(x0, y0, 4.0) {
            pixmap.fill_path(&circle, &joint_paint, resvg::tiny_skia::FillRule::Winding, tf, None);
        }
        if let Some(circle) = resvg::tiny_skia::PathBuilder::from_circle(x1, y1, 3.0) {
            pixmap.fill_path(&circle, &joint_paint, resvg::tiny_skia::FillRule::Winding, tf, None);
        }
    }
}

/// Render all frames of a project in parallel using `std::thread::scope`.
pub fn render_frames_parallel(
    project: &Project,
    base_dir: &Path,
    fps: f32,
    override_size: Option<(u32, u32)>,
    threads: usize,
) -> Result<Vec<Pixmap>, RenderError> {
    if !fps.is_finite() || fps <= 0.0 {
        return Err(RenderError::InvalidFps(fps));
    }
    let total_frames = ((project.duration * fps).round() as usize).max(1);
    let worker_count = threads.max(1).min(total_frames);
    let chunk_size = total_frames.div_ceil(worker_count);

    let mut chunk_results: Vec<Result<Vec<Pixmap>, RenderError>> = Vec::with_capacity(worker_count);
    std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(worker_count);
        for worker_idx in 0..worker_count {
            let start_idx = worker_idx * chunk_size;
            let end_idx = ((worker_idx + 1) * chunk_size).min(total_frames);
            if start_idx >= end_idx {
                continue;
            }
            handles.push(scope.spawn(move || {
                let mut renderer = ResvgRenderer::new(base_dir);
                let mut frames = Vec::with_capacity(end_idx - start_idx);
                for idx in start_idx..end_idx {
                    let t = (idx as f32 / fps).min(project.duration);
                    let scene = project.evaluate_at(t);
                    frames.push(renderer.render_scene(&scene, override_size)?);
                }
                Ok(frames)
            }));
        }
        for handle in handles {
            chunk_results.push(
                handle
                    .join()
                    .map_err(|_| RenderError::PngEncode {
                        message: "render worker panicked".to_string(),
                    })?,
            );
        }
        Ok::<(), RenderError>(())
    })?;

    let mut all_frames = Vec::with_capacity(total_frames);
    for chunk in chunk_results {
        all_frames.extend(chunk?);
    }
    Ok(all_frames)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu::WgpuRenderer;

    #[test]
    fn cpu_and_gpu_render_match_closely() {
        let examples_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        let project_text = fs::read_to_string(examples_dir.join("fox-adventure.json"))
            .expect("read fox-adventure.json");
        let project: Project = serde_json::from_str(&project_text).expect("parse project");
        let scene = project.evaluate_at(6.0);

        let mut cpu = ResvgRenderer::new(&examples_dir);
        let cpu_pix = cpu
            .render_scene(&scene, Some((320, 180)))
            .expect("cpu render");

        let Ok(mut gpu) = WgpuRenderer::new(&examples_dir) else {
            // Skip GPU comparison cleanly if running on a headless machine without GPU adapter.
            return;
        };
        let gpu_pix = gpu
            .render_scene(&scene, Some((320, 180)))
            .expect("gpu render");

        assert_eq!(cpu_pix.width(), gpu_pix.width());
        assert_eq!(cpu_pix.height(), gpu_pix.height());

        let total_diff: u64 = cpu_pix
            .data()
            .iter()
            .zip(gpu_pix.data().iter())
            .map(|(&a, &b)| a.abs_diff(b) as u64)
            .sum();
        let mean_abs_diff = total_diff as f64 / cpu_pix.data().len() as f64;
        assert!(
            mean_abs_diff < 5.0,
            "CPU vs GPU mean channel diff too high: {mean_abs_diff:.3}"
        );
    }
}
