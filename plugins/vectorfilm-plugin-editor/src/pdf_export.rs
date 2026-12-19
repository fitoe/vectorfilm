//! Pure-Rust print-ready PDF 1.4 vector exporter (supports RGB & CMYK vector paths).
//! Zero external crate dependencies.

use crate::color::CmykColor;
use crate::model::{EditorDocument, ObjectKind};

/// Exports an `EditorDocument` to a valid, print-ready PDF 1.4 binary with true vector Bezier curves.
pub fn export_pdf_bytes(doc: &EditorDocument, use_cmyk: bool) -> Vec<u8> {
    let w_pt = doc.unit.to_px(doc.width) * 0.75; // 96 DPI -> 72 pt/in
    let h_pt = doc.unit.to_px(doc.height) * 0.75;
    let sx = w_pt / doc.width.max(1.0);
    let sy = h_pt / doc.height.max(1.0);

    let mut stream = String::new();
    stream.push_str("q\n");
    for id in &doc.order {
        let Some(obj) = doc.objects.get(id) else {
            continue;
        };
        if !obj.visible {
            continue;
        }
        if matches!(obj.kind, ObjectKind::Text { .. }) {
            continue;
        }
        let path = obj.kind.to_editable_path();
        if path.nodes.is_empty() {
            continue;
        }

        if let Some(fill) = obj.style.fill {
            if use_cmyk {
                let c = CmykColor::from_rgba(fill);
                stream.push_str(&format!("{:.3} {:.3} {:.3} {:.3} k\n", c.c, c.m, c.y, c.k));
            } else {
                stream.push_str(&format!(
                    "{:.3} {:.3} {:.3} rg\n",
                    fill[0] as f32 / 255.0,
                    fill[1] as f32 / 255.0,
                    fill[2] as f32 / 255.0
                ));
            }
        }
        if let Some(stroke) = obj.style.stroke {
            stream.push_str(&format!("{:.2} w\n", (obj.style.stroke_width * sx).max(0.25)));
            if use_cmyk {
                let c = CmykColor::from_rgba(stroke);
                stream.push_str(&format!("{:.3} {:.3} {:.3} {:.3} K\n", c.c, c.m, c.y, c.k));
            } else {
                stream.push_str(&format!(
                    "{:.3} {:.3} {:.3} RG\n",
                    stroke[0] as f32 / 255.0,
                    stroke[1] as f32 / 255.0,
                    stroke[2] as f32 / 255.0
                ));
            }
        }

        let map_pt = |p: [f32; 2]| (p[0] * sx, h_pt - p[1] * sy);
        let (x0, y0) = map_pt(path.nodes[0].anchor);
        stream.push_str(&format!("{x0:.2} {y0:.2} m\n"));
        let segs = if path.closed {
            path.nodes.len()
        } else {
            path.nodes.len().saturating_sub(1)
        };
        for i in 0..segs {
            let a = path.nodes[i];
            let b = path.nodes[(i + 1) % path.nodes.len()];
            let (c1x, c1y) = map_pt(a.handle_out);
            let (c2x, c2y) = map_pt(b.handle_in);
            let (tx, ty) = map_pt(b.anchor);
            stream.push_str(&format!("{c1x:.2} {c1y:.2} {c2x:.2} {c2y:.2} {tx:.2} {ty:.2} c\n"));
        }
        if path.closed {
            stream.push_str("h\n");
        }
        let paint_op = match (obj.style.fill.is_some(), obj.style.stroke.is_some()) {
            (true, true) => "B",
            (true, false) => "f",
            (false, true) => "S",
            (false, false) => "n",
        };
        stream.push_str(&format!("{paint_op}\n"));
    }
    stream.push_str("Q\n");

    // Assemble minimal valid PDF 1.4 object table
    let mut pdf = Vec::<u8>::new();
    pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
    let mut offsets = Vec::new();

    let push_obj = |pdf: &mut Vec<u8>, offsets: &mut Vec<usize>, id: usize, body: &str| {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{id} 0 obj\n{body}\nendobj\n").as_bytes());
    };

    push_obj(&mut pdf, &mut offsets, 1, "<< /Type /Catalog /Pages 2 0 R >>");
    push_obj(&mut pdf, &mut offsets, 2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
    push_obj(
        &mut pdf,
        &mut offsets,
        3,
        &format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w_pt:.2} {h_pt:.2}] /Contents 4 0 R /Resources << >> >>"
        ),
    );
    push_obj(
        &mut pdf,
        &mut offsets,
        4,
        &format!(
            "<< /Length {} >>\nstream\n{}endstream",
            stream.len(),
            stream
        ),
    );

    let xref_pos = pdf.len();
    pdf.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes());
    for off in offsets {
        pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n"
        )
        .as_bytes(),
    );
    pdf
}
