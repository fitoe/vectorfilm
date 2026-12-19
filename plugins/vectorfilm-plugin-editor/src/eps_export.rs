//! Pure-Rust Encapsulated PostScript (EPS 3.0) print-ready vector exporter.

use crate::color::CmykColor;
use crate::model::{EditorDocument, ObjectKind};

/// Exports an `EditorDocument` to an Encapsulated PostScript (`.eps`) file with CMYK vector curves.
pub fn export_eps_string(doc: &EditorDocument) -> String {
    let w_pt = doc.unit.to_px(doc.width) * 0.75;
    let h_pt = doc.unit.to_px(doc.height) * 0.75;
    let sx = w_pt / doc.width.max(1.0);
    let sy = h_pt / doc.height.max(1.0);

    let mut out = format!(
        "%!PS-Adobe-3.0 EPSF-3.0\n%%BoundingBox: 0 0 {} {}\n%%Creator: VectorFilm Editor Framework\n%%Title: {}\n%%EndComments\ngsave\n",
        w_pt.ceil() as i32,
        h_pt.ceil() as i32,
        doc.title
    );

    for id in &doc.order {
        let Some(obj) = doc.objects.get(id) else {
            continue;
        };
        if !obj.visible || matches!(obj.kind, ObjectKind::Text { .. }) {
            continue;
        }
        let path = obj.kind.to_editable_path();
        if path.nodes.is_empty() {
            continue;
        }
        let map = |p: [f32; 2]| (p[0] * sx, h_pt - p[1] * sy);

        out.push_str("newpath\n");
        let (x0, y0) = map(path.nodes[0].anchor);
        out.push_str(&format!("{x0:.2} {y0:.2} moveto\n"));
        let segs = if path.closed {
            path.nodes.len()
        } else {
            path.nodes.len().saturating_sub(1)
        };
        for i in 0..segs {
            let a = path.nodes[i];
            let b = path.nodes[(i + 1) % path.nodes.len()];
            let (c1x, c1y) = map(a.handle_out);
            let (c2x, c2y) = map(b.handle_in);
            let (tx, ty) = map(b.anchor);
            out.push_str(&format!(
                "{c1x:.2} {c1y:.2} {c2x:.2} {c2y:.2} {tx:.2} {ty:.2} curveto\n"
            ));
        }
        if path.closed {
            out.push_str("closepath\n");
        }
        if let Some(fill) = obj.style.fill {
            let c = CmykColor::from_rgba(fill);
            out.push_str(&format!(
                "gsave {:.3} {:.3} {:.3} {:.3} setcmykcolor fill grestore\n",
                c.c, c.m, c.y, c.k
            ));
        }
        if let Some(stroke) = obj.style.stroke {
            let c = CmykColor::from_rgba(stroke);
            out.push_str(&format!(
                "{:.2} setlinewidth {:.3} {:.3} {:.3} {:.3} setcmykcolor stroke\n",
                (obj.style.stroke_width * sx).max(0.25),
                c.c,
                c.m,
                c.y,
                c.k
            ));
        }
    }

    out.push_str("grestore\n%%EOF\n");
    out
}
