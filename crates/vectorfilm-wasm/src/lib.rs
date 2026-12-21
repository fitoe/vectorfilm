use std::cell::RefCell;
use std::collections::HashMap;
use std::slice;
use vectorfilm_core::state_machine::migrate_project_json;
use vectorfilm_core::Project;

thread_local! {
    static LAST_RESULT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static SESSIONS: RefCell<HashMap<u32, Project>> = RefCell::new(HashMap::new());
    static NEXT_SESSION_ID: RefCell<u32> = const { RefCell::new(1) };
}

fn store_result(bytes: Vec<u8>) -> *const u8 {
    LAST_RESULT.with(|cell| {
        let mut guard = cell.borrow_mut();
        *guard = bytes;
        guard.as_ptr()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn vf_wasm_last_len() -> usize {
    LAST_RESULT.with(|cell| cell.borrow().len())
}

#[unsafe(no_mangle)]
pub extern "C" fn vf_wasm_alloc(len: usize) -> *mut u8 {
    let mut buf = Vec::<u8>::with_capacity(len);
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn vf_wasm_dealloc(ptr: *mut u8, len: usize) {
    if !ptr.is_null() {
        let _ = unsafe { Vec::from_raw_parts(ptr, 0, len) };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn vf_wasm_evaluate(ptr: *const u8, len: usize, time_sec: f32) -> *const u8 {
    let input = unsafe { slice::from_raw_parts(ptr, len) };
    let out = match std::str::from_utf8(input)
        .ok()
        .and_then(|s| serde_json::from_str::<Project>(s).ok())
    {
        Some(project) => serde_json::to_vec(&project.evaluate_at(time_sec))
            .unwrap_or_else(|e| format!("{{\"error\":\"{e}\"}}").into_bytes()),
        None => b"{\"error\":\"invalid project json\"}".to_vec(),
    };
    store_result(out)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn vf_wasm_migrate(ptr: *const u8, len: usize) -> *const u8 {
    let input = unsafe { slice::from_raw_parts(ptr, len) };
    let out = match std::str::from_utf8(input)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
        .and_then(|v| migrate_project_json(v).ok())
    {
        Some(v) => serde_json::to_vec(&v).unwrap_or_default(),
        None => b"{\"error\":\"migration failed\"}".to_vec(),
    };
    store_result(out)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn vf_wasm_build_gpu_frame(
    ptr: *const u8,
    len: usize,
    time_sec: f32,
) -> *const u8 {
    let input = unsafe { slice::from_raw_parts(ptr, len) };
    let out = match std::str::from_utf8(input)
        .ok()
        .and_then(|s| serde_json::from_str::<Project>(s).ok())
    {
        Some(project) => {
            let scene = project.evaluate_at(time_sec);
            let bg = project.canvas.background;
            let draw_calls: Vec<serde_json::Value> = scene
                .layers
                .iter()
                .map(|l| {
                    serde_json::json!({
                        "id": l.layer_id,
                        "x": l.transform.position[0],
                        "y": l.transform.position[1],
                        "scale": l.transform.scale,
                        "rotation": l.transform.rotation,
                        "opacity": l.transform.opacity,
                        "z": l.transform.z,
                        "blend": format!("{:?}", l.blend_mode),
                    })
                })
                .collect();
            serde_json::to_vec(&serde_json::json!({
                "backend": "webgpu",
                "msaa": 4,
                "width": project.canvas.width,
                "height": project.canvas.height,
                "clearColor": [
                    bg[0] as f32 / 255.0,
                    bg[1] as f32 / 255.0,
                    bg[2] as f32 / 255.0,
                    bg[3] as f32 / 255.0
                ],
                "drawCalls": draw_calls
            }))
            .unwrap_or_default()
        }
        None => b"{\"error\":\"invalid project json\"}".to_vec(),
    };
    store_result(out)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn vf_wasm_import_swf(ptr: *const u8, len: usize) -> *const u8 {
    #[cfg(feature = "plugin-swf")]
    let out = {
        let input = unsafe { slice::from_raw_parts(ptr, len) };
        match vectorfilm_plugin_swf::import_swf_bytes(input, "wasm_swf") {
            Ok((proj, _)) => serde_json::to_vec(&proj).unwrap_or_default(),
            Err(e) => serde_json::json!({ "error": e.to_string() })
                .to_string()
                .into_bytes(),
        }
    };
    #[cfg(not(feature = "plugin-swf"))]
    let out = {
        let _ = (ptr, len);
        b"{\"error\":\"plugin-swf feature not enabled\"}".to_vec()
    };
    store_result(out)
}

/// Parses a `Project` JSON once and caches it in WASM memory, returning a non-zero `session_id`
/// (`0` on parse error) for zero-reparse 60fps `vf_wasm_session_evaluate` calls!
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vf_wasm_session_create(ptr: *const u8, len: usize) -> u32 {
    if ptr.is_null() || len == 0 {
        return 0;
    }
    let input = unsafe { slice::from_raw_parts(ptr, len) };
    let Some(project) = std::str::from_utf8(input)
        .ok()
        .and_then(|s| serde_json::from_str::<Project>(s).ok())
    else {
        return 0;
    };
    let id = NEXT_SESSION_ID.with(|c| {
        let mut g = c.borrow_mut();
        let cur = *g;
        *g = g.wrapping_add(1).max(1);
        cur
    });
    SESSIONS.with(|map| {
        map.borrow_mut().insert(id, project);
    });
    id
}

#[unsafe(no_mangle)]
pub extern "C" fn vf_wasm_session_evaluate(session_id: u32, time_sec: f32) -> *const u8 {
    let out = SESSIONS.with(|map| {
        let guard = map.borrow();
        match guard.get(&session_id) {
            Some(project) => serde_json::to_vec(&project.evaluate_at(time_sec))
                .unwrap_or_else(|e| format!("{{\"error\":\"{e}\"}}").into_bytes()),
            None => b"{\"error\":\"unknown wasm session\"}".to_vec(),
        }
    });
    store_result(out)
}

#[unsafe(no_mangle)]
pub extern "C" fn vf_wasm_session_free(session_id: u32) {
    SESSIONS.with(|map| {
        map.borrow_mut().remove(&session_id);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wasm_linear_memory_migrate_works() {
        let src = br#"{"schema":"vectorfilm.scene/v0","project":"wasm-demo","duration":1.0}"#;
        let ptr = unsafe { vf_wasm_migrate(src.as_ptr(), src.len()) };
        let len = vf_wasm_last_len();
        let bytes = unsafe { slice::from_raw_parts(ptr, len) };
        let s = std::str::from_utf8(bytes).unwrap();
        assert!(s.contains("vectorfilm.scene/v1"));

        let sid = unsafe { vf_wasm_session_create(bytes.as_ptr(), bytes.len()) };
        assert!(sid > 0);
        let fptr = vf_wasm_session_evaluate(sid, 0.25);
        let flen = vf_wasm_last_len();
        let fstr = std::str::from_utf8(unsafe { slice::from_raw_parts(fptr, flen) }).unwrap();
        assert!(fstr.contains("\"layers\""));
        vf_wasm_session_free(sid);
    }

    #[test]
    fn wasm_gpu_frame_builder_emits_webgpu_draw_list() {
        let proj = Project {
            schema: "vectorfilm.scene/v1".to_string(),
            project: "gpu-demo".to_string(),
            duration: 2.0,
            canvas: vectorfilm_core::Canvas {
                width: 640,
                height: 360,
                background: [15, 23, 42, 255],
            },
            assets: Vec::new(),
            audio: Vec::new(),
            symbols: Vec::new(),
            glyph_fonts: std::collections::HashMap::new(),
            state_machines: Vec::new(),
            data_bindings: Vec::new(),
            tracks: Vec::new(),
            shots: Vec::new(),
        };
        let bytes = serde_json::to_vec(&proj).unwrap();
        let ptr = unsafe { vf_wasm_build_gpu_frame(bytes.as_ptr(), bytes.len(), 0.5) };
        let len = vf_wasm_last_len();
        let out = std::str::from_utf8(unsafe { slice::from_raw_parts(ptr, len) }).unwrap();
        assert!(out.contains("\"backend\":\"webgpu\""));
        assert!(out.contains("\"msaa\":4"));
    }
}
