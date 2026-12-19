//! VectorFilm Editor Framework Plugin (CorelDRAW-style Headless Vector Graphics Kernel).
//!
//! Provides a UI-agnostic, pure-Rust vector design engine with:
//! - Editable cubic Bezier paths (Cusp / Smooth / Symmetric nodes, de Casteljau subdivision)
//! - Parametric shapes (Rect / Ellipse / Polygon / Star / Text) & Convert-to-Curves
//! - Smart snapping with alignment guides, multi-object Align, Boolean ops, Path offset & Freehand fitting
//! - Snapshot-backed unlimited Undo/Redo command engine
//! - Direct export to standalone SVG and native `vectorfilm_core::Project`

pub mod boolean;
pub mod color;
pub mod command;
pub mod effects;
pub mod eps_export;
pub mod figma_core;
pub mod model;
pub mod ops;
pub mod pdf_export;
pub mod rpc;

pub use color::{default_cmyk_palette, hex_to_rgba, lerp_rgba, rgba_to_hex, CmykColor, Swatch};
pub use command::{EditorCommand, EditorEngine};
pub use effects::{
    apply_envelope_quad, apply_shaping, fit_text_to_path, generate_blend, generate_contour,
    generate_extrude, PathGlyph, ShapingMode,
};
pub use eps_export::export_eps_string;
pub use model::{
    BezierNode, DropShadow, EditablePath, EditorDocument, FountainFill, Guideline, NodeType,
    ObjectKind, ObjectStyle, SceneObject, Unit,
};
pub use ops::{
    align_selection, boolean_op, cycle_node_type, delete_node, distribute_selection,
    fit_freehand_stroke, insert_node_at_t, knife_split_path, move_node_anchor, move_node_handle,
    offset_path, reverse_path, rotate_path, scale_path, skew_path, snap_point, AlignMode,
    BooleanOp, HandleSide, SnapGuide,
};
pub use pdf_export::export_pdf_bytes;
pub use rpc::{EditorSession, PageSlot};

/// Embedded CorelDRAW-style Web Workbench HTML (zero external dependencies).
pub const EDITOR_WEB_HTML: &str = include_str!("../web/index.html");
/// Embedded CorelDRAW-style Web Workbench JS application.
pub const EDITOR_WEB_JS: &str = include_str!("../web/editor-app.js");

/// Extensible tool interface for building custom vertical CAD/design tools on top of `EditorEngine`.
pub trait EditorTool: Send + Sync {
    fn id(&self) -> &'static str;
    fn label(&self) -> &'static str;
    fn shortcut(&self) -> Option<char> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bezier_node_continuity_and_subdivision_work() {
        let mut path = EditablePath {
            nodes: vec![
                BezierNode {
                    anchor: [0.0, 0.0],
                    handle_in: [-20.0, 0.0],
                    handle_out: [20.0, 0.0],
                    node_type: NodeType::Symmetric,
                },
                BezierNode::corner(100.0, 0.0),
            ],
            closed: false,
        };
        assert!(move_node_handle(&mut path, 0, HandleSide::Out, [30.0, 10.0]));
        assert_eq!(path.nodes[0].handle_in, [-30.0, -10.0]);

        assert!(insert_node_at_t(&mut path, 0, 0.5));
        assert_eq!(path.nodes.len(), 3);
    }

    #[test]
    fn undo_redo_align_snap_boolean_and_exports_work() {
        let mut eng = EditorEngine::default();
        eng.execute(EditorCommand::AddObject(SceneObject {
            id: "r1".into(),
            name: "Rect 1".into(),
            kind: ObjectKind::Rect {
                x: 100.0,
                y: 100.0,
                w: 120.0,
                h: 80.0,
                radius: 0.0,
            },
            style: ObjectStyle::default(),
            visible: true,
            locked: false,
            group_id: None,
            powerclip_parent: None,
        }));
        eng.execute(EditorCommand::AddObject(SceneObject {
            id: "r2".into(),
            name: "Rect 2".into(),
            kind: ObjectKind::Rect {
                x: 160.0,
                y: 120.0,
                w: 120.0,
                h: 80.0,
                radius: 0.0,
            },
            style: ObjectStyle::default(),
            visible: true,
            locked: false,
            group_id: None,
            powerclip_parent: None,
        }));

        // Smart snap against r1 left edge (100.0)
        eng.doc.selection = vec!["r2".into()];
        let (snapped, guides) = snap_point(&eng.doc, 103.0, 102.0, None, 6.0);
        assert_eq!(snapped, [100.0, 100.0]);
        assert_eq!(guides.len(), 2);

        // Boolean intersect
        eng.doc.selection = vec!["r1".into(), "r2".into()];
        eng.execute(EditorCommand::ApplyBoolean {
            op: BooleanOp::Intersect,
            result_id: "inter".into(),
        });
        assert!(eng.doc.objects.contains_key("inter"));
        assert_eq!(eng.doc.objects["inter"].kind.bounds(), [160.0, 120.0, 220.0, 180.0]);

        // Undo & Redo
        assert!(eng.undo());
        assert!(eng.doc.objects.contains_key("r1"));
        assert!(eng.redo());
        assert!(eng.doc.objects.contains_key("inter"));

        // SVG & VectorFilm Project export
        let svg = eng.export_svg();
        assert!(svg.contains("<svg") && svg.contains("<path id=\"inter\""));
        let proj = eng.export_vectorfilm_project();
        assert_eq!(proj.symbols.len(), 1);
        assert_eq!(proj.shots[0].layers.len(), 1);
    }

    #[test]
    fn freehand_fit_and_offset_produce_valid_curves() {
        let pts = vec![[0.0, 0.0], [20.0, 15.0], [50.0, 5.0], [80.0, 25.0]];
        let curve = fit_freehand_stroke(&pts, false, 4.0);
        assert_eq!(curve.nodes.len(), 4);
        let expanded = offset_path(&curve, 5.0);
        assert_eq!(expanded.nodes.len(), 4);
    }

    #[test]
    fn coreldraw_effects_cmyk_pdf_and_rpc_session_work() {
        let cmyk = CmykColor::from_rgba([0, 160, 233, 255]);
        let back = cmyk.to_rgba(255);
        assert!(back[0] <= 2 && (back[1] as i32 - 160).abs() <= 2);

        let mut sess = EditorSession::default();
        let snap = sess.dispatch("get_state", &serde_json::json!({})).unwrap();
        assert_eq!(snap["objects"].as_array().unwrap().len(), 2);

        // Blend & Contour & Extrude & Multi-page via RPC
        sess.dispatch("select", &serde_json::json!({ "ids": ["obj_1", "obj_2"] })).unwrap();
        let blended = sess.dispatch("effect_blend", &serde_json::json!({ "steps": 4 })).unwrap();
        assert_eq!(blended["objects"].as_array().unwrap().len(), 6);

        let pdf = export_pdf_bytes(&sess.engine.doc, true);
        assert!(pdf.starts_with(b"%PDF-1.4"));
        assert!(String::from_utf8_lossy(&pdf).contains("%%EOF"));

        let p2 = sess.dispatch("add_page", &serde_json::json!({})).unwrap();
        assert_eq!(p2["pages"].as_array().unwrap().len(), 2);
        assert_eq!(p2["active_page"], 1);

        // Spiral, GraphPaper, Transforms, FountainFill, PowerClip, Knife, EPS, .vdraw save/load
        sess.dispatch("add_object", &serde_json::json!({ "kind": "spiral", "x": 100, "y": 100 })).unwrap();
        sess.dispatch("add_object", &serde_json::json!({ "kind": "graph_paper", "x": 260, "y": 100 })).unwrap();
        sess.dispatch("transform_selected", &serde_json::json!({ "action": "rotate", "value": 30.0 })).unwrap();
        sess.dispatch("set_fountain_fill", &serde_json::json!({ "kind": "linear" })).unwrap();
        sess.dispatch("toggle_drop_shadow", &serde_json::json!({})).unwrap();
        let eps = sess.dispatch("export_eps", &serde_json::json!({})).unwrap();
        assert!(eps["eps"].as_str().unwrap().starts_with("%!PS-Adobe-3.0 EPSF-3.0"));
        let saved = sess.dispatch("save_vdraw", &serde_json::json!({})).unwrap();
        assert_eq!(saved["vdraw"].as_array().unwrap().len(), 2);

        // True curve boolean (two overlapping circles -> curved contour > 8 nodes, NOT a 4-point rect!)
        let c1 = ObjectKind::Ellipse { cx: 100.0, cy: 100.0, rx: 50.0, ry: 50.0 }.to_editable_path();
        let c2 = ObjectKind::Ellipse { cx: 140.0, cy: 100.0, rx: 50.0, ry: 50.0 }.to_editable_path();
        let u = boolean_op(&c1, &c2, BooleanOp::Union);
        let inter = boolean_op(&c1, &c2, BooleanOp::Intersect);
        assert!(u.nodes.len() > 16, "circle union must preserve curved contour, got {}", u.nodes.len());
        assert!(inter.nodes.len() > 8, "circle intersect must preserve lens contour, got {}", inter.nodes.len());

        // SVG import & set_bounds & freehand
        let imp = sess.dispatch("import_svg", &serde_json::json!({
            "svg": "<svg><path d=\"M 10 10 L 110 10 L 110 90 L 10 90 Z\"/></svg>"
        })).unwrap();
        assert!(!imp["selection"].as_array().unwrap().is_empty());
        let resized = sess.dispatch("set_bounds", &serde_json::json!({ "x": 20.0, "y": 30.0, "w": 200.0, "h": 150.0 })).unwrap();
        let sel_id = resized["selection"][0].as_str().unwrap();
        let obj = resized["objects"].as_array().unwrap().iter().find(|o| o["id"] == sel_id).unwrap();
        assert!((obj["bounds"][2].as_f64().unwrap() - 220.0).abs() < 0.5);

        // Illustrator mode core commands: Offset Path, Clipping Mask, Pathfinder Unite/MinusFront
        let off = sess.dispatch("ai_offset_path", &serde_json::json!({ "delta": 12.0 })).unwrap();
        assert!(off["objects"].as_array().unwrap().len() >= 2);
        let ids: Vec<String> = off["objects"].as_array().unwrap().iter().take(2).map(|o| o["id"].as_str().unwrap().to_string()).collect();
        sess.dispatch("select", &serde_json::json!({ "ids": ids })).unwrap();
        let pf = sess.dispatch("ai_pathfinder", &serde_json::json!({ "mode": "unite" })).unwrap();
        assert!(!pf["selection"].as_array().unwrap().is_empty());
    }
}
