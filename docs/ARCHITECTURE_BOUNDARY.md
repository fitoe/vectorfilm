# VectorFilm Architecture Boundary: Core Engine vs External Plugins

VectorFilm is designed as an **unopinionated, general-purpose 2D vector animation engine** (analogous to FFmpeg + Rive / Blender). It does not assume any fixed genre (character stories, explainers, kinetic typography, motion graphics, physics visualizations, or abstract art) and does not couple to any specific AI model.

## 1. Core Engine (Neutral, Minimal, Reusable)
Located in `crates/` and `runtime/vectorfilm-player.js`:
- **Open Contracts**:
  - `vectorfilm.scene/v1`: `canvas`, `style_profile`, `symbols`, `stages` (shared physical sets), `shots` (multi-camera + `overrides`), `audio`, `sound_cues`.
  - `vectorfilm.vfpack/v1`: self-contained pure-vector symbol/asset bundles with optional slots, rig params, and bone/cloth primitives.
- **Deterministic Runtime & Physics**:
  - 60fps pure-vector Canvas2D renderer (`runtime/vectorfilm-player.js`), embedded directly into Rust HTML5 exports (`crates/vectorfilm-export`).
  - Nested symbols & masks, Bezier path morphing, 2.5D camera + Auto-DoF + procedural shake, slot swapping & `rig_bind`, 2-Bone IK (`ik_skin` + procedural walk/run `gait`), multi-bone cloth/hair wave (`chain_skin`), deterministic `follow_spring`, tapered ink strokes, `scene_light` auto cel-shading, `style_profile` normalization, bloom/grain post-process, and Web Audio multi-track sync + auto-ducking + voice-driven lip-sync + `exportVideo()`.
- **Core Validation (Unopinionated)**:
  - Only verifies technical validity (valid schema, no dangling `stage` / `symbol` / `masked_by` / `parent` / `override` references). Never rejects artistic minimalism or genre choices.

## 2. External Plugins & Content Pipelines (Pluggable, Replaceable)
Everything related to **content creation, AI models, art style generation, and aesthetic QA** lives *outside* the engine core and interacts strictly via JSON contracts and CLI/MCP interfaces:
- **Asset Importers / Generators** (e.g. `tools/svg-to-vfpack.mjs`, image-to-vector tracers, third-party `.vfpack` stores, or any future AI art model).
- **Genre Directors / Storyboarders** (e.g. story scripts, explainer generators, motion-graphics templates — easily swapped as foundation models improve).
- **Optional Aesthetic QA Plugins** (e.g. `tools/vf-qa.mjs` without `--strict-core`, or VLM visual critics that inspect rendered contact sheets and emit JSON patches).
- **Creator Community / Web Platform** (`web-platform/`): consumes the exact same `runtime/vectorfilm-player.js` and `.vfpack` / `scene.json` formats.

## 3. Standard Integration Contract
Any external tool or AI pipeline integrates with VectorFilm in 4 clean steps:
1. Produce or import `.vfpack` assets (via SVG, vectorization, or procedural builders).
2. Compose a `scene.json` referencing `symbols`, `stages`, and `shots`.
3. Run hard technical validation (`node tools/vf-qa.mjs <file> --strict-core`), plus optional external aesthetic QA plugins if desired.
4. Preview at 60fps, render frames, or export standalone HTML5 / audio-synced MP4/WebM using the unified runtime.
