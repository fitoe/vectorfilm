//! Zero-Browser Multi-Core Pure-SVG Streaming Rasterizer (`svg_pipe.rs`)
//!
//! Reads a length-prefixed binary stream of raw UTF-8 SVG frames from `stdin`:
//!   `[u32 LE byte_len][svg_bytes]...` (`byte_len == 0` or EOF terminates)
//! Rasterizes batches in parallel across all available CPU cores via `resvg` + `tiny-skia`
//! with a single shared system `fontdb` (supporting crisp CJK `Microsoft YaHei` subtitles),
//! and streams raw RGBA pixel buffers (`width * height * 4` bytes/frame) directly to `stdout`
//! for zero-disk piping into `ffmpeg -f rawvideo -pix_fmt rgba -c:v h264_nvenc`.

use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg;
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// Build shared `usvg::Options` with Windows/OS system fonts preloaded once (including CJK sans-serif).
pub fn build_shared_usvg_options() -> Arc<usvg::Options<'static>> {
    let mut opts = usvg::Options::default();
    let mut db = usvg::fontdb::Database::new();
    db.load_system_fonts();
    // Ensure CJK subtitles render crisply even if SVG omits explicit font-family
    db.set_sans_serif_family("Microsoft YaHei");
    opts.font_family = "Microsoft YaHei".to_string();
    opts.fontdb = Arc::new(db);
    Arc::new(opts)
}

/// Render a single SVG byte slice into a newly allocated `width x height` RGBA buffer.
fn render_one_svg_rgba(
    svg_bytes: &[u8],
    width: u32,
    height: u32,
    opts: &usvg::Options<'_>,
) -> Vec<u8> {
    let mut pixmap = Pixmap::new(width, height).expect("failed to allocate RGBA pixmap");
    if let Ok(tree) = usvg::Tree::from_data(svg_bytes, opts) {
        let sz = tree.size();
        let sx = width as f32 / sz.width().max(1.0);
        let sy = height as f32 / sz.height().max(1.0);
        resvg::render(&tree, Transform::from_scale(sx, sy), &mut pixmap.as_mut());
    }
    pixmap.take()
}

/// Stream length-prefixed SVG frames from `stdin`, rasterize in parallel on `threads` cores,
/// and write ordered raw RGBA frames to `stdout`. Emits `Rendered <done>/<total>` on `stderr`.
pub fn run_svg_pipe_stdio(
    width: u32,
    height: u32,
    threads: usize,
    total_frames: usize,
) -> Result<usize, String> {
    let worker_count = threads.max(1).min(64);
    let batch_cap = (worker_count * 2).clamp(8, 64);
    let opts = build_shared_usvg_options();

    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = BufReader::with_capacity(1024 * 1024, stdin.lock());
    let mut writer = BufWriter::with_capacity((width as usize * height as usize * 4).min(16 * 1024 * 1024), stdout.lock());

    let mut rendered_total: usize = 0;
    let mut len_buf = [0u8; 4];

    loop {
        let mut batch: Vec<Vec<u8>> = Vec::with_capacity(batch_cap);
        for _ in 0..batch_cap {
            match reader.read_exact(&mut len_buf) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => break,
                Err(e) => return Err(format!("stdin length read error: {e}")),
            }
            let len = u32::from_le_bytes(len_buf) as usize;
            if len == 0 {
                break;
            }
            let mut svg_buf = vec![0u8; len];
            reader
                .read_exact(&mut svg_buf)
                .map_err(|e| format!("stdin SVG payload read error ({len} bytes): {e}"))?;
            batch.push(svg_buf);
        }

        if batch.is_empty() {
            break;
        }

        let batch_len = batch.len();
        let mut outputs: Vec<Vec<u8>> = vec![Vec::new(); batch_len];
        let next_idx = AtomicUsize::new(0);
        let opts_ref = opts.as_ref();

        std::thread::scope(|s| {
            let out_ptr = outputs.as_mut_ptr() as usize;
            let batch_ref = &batch;
            let next_ref = &next_idx;
            let n_workers = worker_count.min(batch_len);

            for _ in 0..n_workers {
                s.spawn(move || {
                    loop {
                        let i = next_ref.fetch_add(1, Ordering::Relaxed);
                        if i >= batch_len {
                            break;
                        }
                        let rgba = render_one_svg_rgba(&batch_ref[i], width, height, opts_ref);
                        // SAFETY: each index `i` is claimed uniquely by exactly one thread via `fetch_add`.
                        unsafe {
                            let slot = (out_ptr as *mut Vec<u8>).add(i);
                            *slot = rgba;
                        }
                    }
                });
            }
        });

        for rgba in &outputs {
            if let Err(e) = writer.write_all(rgba) {
                if e.kind() == io::ErrorKind::BrokenPipe {
                    return Ok(rendered_total);
                }
                return Err(format!("stdout rawvideo write error: {e}"));
            }
        }
        if let Err(e) = writer.flush() {
            if e.kind() == io::ErrorKind::BrokenPipe {
                return Ok(rendered_total);
            }
            return Err(format!("stdout flush error: {e}"));
        }

        rendered_total += batch_len;
        if total_frames > 0 {
            eprintln!("Rendered {}/{}", rendered_total.min(total_frames), total_frames);
        } else {
            eprintln!("Rendered {rendered_total}/{rendered_total}");
        }
    }

    Ok(rendered_total)
}
