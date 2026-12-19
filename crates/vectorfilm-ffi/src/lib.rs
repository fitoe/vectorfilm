use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
#[cfg(feature = "plugin-swf")]
use std::slice;
use vectorfilm_core::interactive::eval_safe_expr;
use vectorfilm_core::state_machine::migrate_project_json;
use vectorfilm_core::Project;

fn into_c_string(s: String) -> *mut c_char {
    CString::new(s)
        .unwrap_or_else(|_| CString::new("{\"ok\":false,\"error\":\"interior nul byte\"}").unwrap())
        .into_raw()
}

unsafe fn from_c_str<'a>(ptr: *const c_char) -> Result<&'a str, String> {
    if ptr.is_null() {
        return Err("null pointer".to_string());
    }
    unsafe { CStr::from_ptr(ptr) }
        .to_str()
        .map_err(|e| format!("invalid utf-8: {e}"))
}

#[unsafe(no_mangle)]
pub extern "C" fn vf_version() -> *mut c_char {
    into_c_string(env!("CARGO_PKG_VERSION").to_string())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn vf_validate_project_json(project_json: *const c_char) -> *mut c_char {
    let text = match unsafe { from_c_str(project_json) } {
        Ok(s) => s,
        Err(e) => return into_c_string(serde_json::json!({ "ok": false, "error": e }).to_string()),
    };
    let project: Project = match serde_json::from_str(text) {
        Ok(p) => p,
        Err(e) => {
            return into_c_string(
                serde_json::json!({ "ok": false, "error": e.to_string() }).to_string(),
            )
        }
    };
    match project.validate() {
        Ok(()) => into_c_string(
            serde_json::json!({
                "ok": true,
                "project": project.project,
                "duration": project.duration,
                "shots": project.shots.len(),
                "symbols": project.symbols.len()
            })
            .to_string(),
        ),
        Err(errs) => {
            let list: Vec<String> = errs.into_iter().map(|e| e.to_string()).collect();
            into_c_string(serde_json::json!({ "ok": false, "errors": list }).to_string())
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn vf_evaluate_scene_json(
    project_json: *const c_char,
    time_sec: f32,
) -> *mut c_char {
    let text = match unsafe { from_c_str(project_json) } {
        Ok(s) => s,
        Err(e) => return into_c_string(serde_json::json!({ "ok": false, "error": e }).to_string()),
    };
    let project: Project = match serde_json::from_str(text) {
        Ok(p) => p,
        Err(e) => {
            return into_c_string(
                serde_json::json!({ "ok": false, "error": e.to_string() }).to_string(),
            )
        }
    };
    let frame = project.evaluate_at(time_sec);
    into_c_string(serde_json::to_string(&frame).unwrap_or_else(|e| {
        serde_json::json!({ "ok": false, "error": e.to_string() }).to_string()
    }))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn vf_migrate_project_json(project_json: *const c_char) -> *mut c_char {
    let text = match unsafe { from_c_str(project_json) } {
        Ok(s) => s,
        Err(e) => return into_c_string(serde_json::json!({ "ok": false, "error": e }).to_string()),
    };
    let val: serde_json::Value = match serde_json::from_str(text) {
        Ok(v) => v,
        Err(e) => {
            return into_c_string(
                serde_json::json!({ "ok": false, "error": e.to_string() }).to_string(),
            )
        }
    };
    match migrate_project_json(val) {
        Ok(out) => into_c_string(out.to_string()),
        Err(e) => into_c_string(serde_json::json!({ "ok": false, "error": e }).to_string()),
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn vf_import_swf_bytes(bytes: *const u8, len: usize) -> *mut c_char {
    #[cfg(feature = "plugin-swf")]
    {
        if bytes.is_null() || len == 0 {
            return into_c_string(
                serde_json::json!({ "ok": false, "error": "empty swf buffer" }).to_string(),
            );
        }
        let buf = unsafe { slice::from_raw_parts(bytes, len) };
        match vectorfilm_plugin_swf::import_swf_bytes(buf, "ffi_swf") {
            Ok((project, _summary)) => into_c_string(serde_json::to_string(&project).unwrap_or_else(
                |e| serde_json::json!({ "ok": false, "error": e.to_string() }).to_string(),
            )),
            Err(e) => into_c_string(serde_json::json!({ "ok": false, "error": e.to_string() }).to_string()),
        }
    }
    #[cfg(not(feature = "plugin-swf"))]
    {
        let _ = (bytes, len);
        into_c_string(
            serde_json::json!({ "ok": false, "error": "plugin-swf feature not enabled" }).to_string(),
        )
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn vf_eval_safe_expr(
    expr: *const c_char,
    vars_json: *const c_char,
) -> f64 {
    let Ok(expr_str) = (unsafe { from_c_str(expr) }) else {
        return f64::NAN;
    };
    let vars: HashMap<String, f64> = unsafe { from_c_str(vars_json) }
        .ok()
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_default();
    eval_safe_expr(expr_str, &vars).unwrap_or(f64::NAN)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn vf_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        let _ = unsafe { CString::from_raw(ptr) };
    }
}

/// Persistent native C-ABI runtime session for iOS (Swift), Android (JNI), macOS, and desktop hosts.
/// Parses the `Project` ONCE at creation time so 60/120fps `vf_session_evaluate` never re-parses JSON!
pub struct VfSession {
    project: Project,
    cur_time: f32,
    playing: bool,
    vars: HashMap<String, f64>,
    pointer_xy: [f32; 2],
    pointer_down: bool,
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn vf_session_create(project_json: *const c_char) -> *mut VfSession {
    let Ok(text) = (unsafe { from_c_str(project_json) }) else {
        return std::ptr::null_mut();
    };
    let Ok(project) = serde_json::from_str::<Project>(text) else {
        return std::ptr::null_mut();
    };
    Box::into_raw(Box::new(VfSession {
        project,
        cur_time: 0.0,
        playing: true,
        vars: HashMap::new(),
        pointer_xy: [0.0, 0.0],
        pointer_down: false,
    }))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn vf_session_destroy(session: *mut VfSession) {
    if !session.is_null() {
        let _ = unsafe { Box::from_raw(session) };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn vf_session_step(session: *mut VfSession, dt_sec: f32) -> *mut c_char {
    let Some(s) = (unsafe { session.as_mut() }) else {
        return into_c_string("{\"ok\":false,\"error\":\"null session\"}".to_string());
    };
    if s.playing && dt_sec.is_finite() && dt_sec > 0.0 {
        let dur = s.project.duration.max(0.01);
        s.cur_time = (s.cur_time + dt_sec) % dur;
    }
    let frame = s.project.evaluate_at(s.cur_time);
    into_c_string(serde_json::to_string(&frame).unwrap_or_else(|e| {
        serde_json::json!({ "ok": false, "error": e.to_string() }).to_string()
    }))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn vf_session_seek(session: *mut VfSession, time_sec: f32) {
    if let Some(s) = unsafe { session.as_mut() } {
        s.cur_time = time_sec.clamp(0.0, s.project.duration.max(0.0));
    }
}

/// Feeds touch / pointer input (`kind`: 0 = move, 1 = down, 2 = up) from iOS UIKit / SwiftUI / Android.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vf_session_pointer_event(
    session: *mut VfSession,
    kind: i32,
    x: f32,
    y: f32,
) {
    if let Some(s) = unsafe { session.as_mut() } {
        s.pointer_xy = [x, y];
        s.vars.insert("pointer_x".to_string(), x as f64);
        s.vars.insert("pointer_y".to_string(), y as f64);
        match kind {
            1 => {
                s.pointer_down = true;
                s.vars.insert("pointer_down".to_string(), 1.0);
            }
            2 => {
                s.pointer_down = false;
                s.vars.insert("pointer_down".to_string(), 0.0);
            }
            _ => {}
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn vf_session_set_var(
    session: *mut VfSession,
    name: *const c_char,
    value: f64,
) {
    let Some(s) = (unsafe { session.as_mut() }) else {
        return;
    };
    if let Ok(k) = unsafe { from_c_str(name) } {
        s.vars.insert(k.to_string(), value);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn vf_session_sample_mouth(
    session: *const VfSession,
    speaker: *const c_char,
) -> f32 {
    let Some(s) = (unsafe { session.as_ref() }) else {
        return 0.0;
    };
    let spk = unsafe { from_c_str(speaker) }.unwrap_or("any");
    s.project.sample_speaker_mouth(s.cur_time, spk).1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c_abi_validate_migrate_and_eval_expr_work() {
        let ver = vf_version();
        assert!(!ver.is_null());
        unsafe { vf_free_string(ver) };

        let expr = CString::new("score * 2 + 10").unwrap();
        let vars = CString::new(r#"{"score": 15}"#).unwrap();
        let res = unsafe { vf_eval_safe_expr(expr.as_ptr(), vars.as_ptr()) };
        assert!((res - 40.0).abs() < 1e-6);

        let proj = CString::new(r#"{"schema":"vectorfilm.scene/v0","project":"ffi-test","duration":2.0,"assets":[],"shots":[]}"#).unwrap();
        let migrated = unsafe { vf_migrate_project_json(proj.as_ptr()) };
        let s = unsafe { CStr::from_ptr(migrated) }.to_str().unwrap().to_string();
        unsafe { vf_free_string(migrated) };
        assert!(s.contains("vectorfilm.scene/v1"));

        // Verify stateful zero-reparse VfSession C ABI + touch pointer input
        let sess = unsafe { vf_session_create(proj.as_ptr()) };
        assert!(!sess.is_null());
        unsafe { vf_session_pointer_event(sess, 1, 320.0, 640.0) };
        let frame_ptr = unsafe { vf_session_step(sess, 0.5) };
        assert!(!frame_ptr.is_null());
        unsafe {
            vf_free_string(frame_ptr);
            vf_session_destroy(sess);
        }
    }
}
