#ifndef VECTORFILM_FFI_H
#define VECTORFILM_FFI_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/** Returns engine version string (caller must free via vf_free_string). */
char *vf_version(void);

/** Validate a VectorFilm JSON project; returns JSON `{ "ok": true }` or `{ "ok": false, "errors": [...] }`. */
char *vf_validate_project_json(const char *project_json);

/** Deterministically evaluate a VectorFilm scene at `time_sec`; returns evaluated frame JSON. */
char *vf_evaluate_scene_json(const char *project_json, float time_sec);

/** Losslessly migrate a v0/legacy VectorFilm JSON project to v1. */
char *vf_migrate_project_json(const char *project_json);

/** Import raw SWF bytes (FWS/CWS/ZWS) into a VectorFilm scene JSON string. */
char *vf_import_swf_bytes(const uint8_t *bytes, size_t len);

/** Evaluate a zero-eval VF-Action safe expression against a JSON variables map. */
double vf_eval_safe_expr(const char *expr, const char *vars_json);

/** Free any string returned by vf_* functions. */
void vf_free_string(char *ptr);

#ifdef __cplusplus
}
#endif

#endif /* VECTORFILM_FFI_H */
