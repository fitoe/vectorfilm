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
    }
}
