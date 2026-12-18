#!/usr/bin/env node
/**
 * VectorFilm One-Way Audio-First Director Compiler (`vf-director-compile.mjs`)
 *
 * Compiles an ultra-compact Director Script JSON (~300–500 tokens!) into a
 * validated, zero-black-frame, auto-grounded, Audio-First VectorFilm Scene JSON:
 *   1. Loads reusable `.vfpack.json` actors from `packs/` (Anchor: bottom_center, 3-Slot Contract: pose / expression / mouth).
 *   2. Optionally synthesizes natural 1.0x voiceover + 15fps Lip-Sync envelopes first (Audio-First!),
 *      locking every shot's exact duration before generating any frame/layer.
 *   3. Auto-grounds every actor (`ground: true`) onto `stage.ground_y` and omits redundant `visibility`
 *      (core engine auto-spans 0..shot.duration -> zero black frames by construction!).
 *   4. Runs `vf-qa.mjs --strict-core` pre-flight gate before writing the final scene JSON.
 *
 * Usage:
 *   node tools/vf-director-compile.mjs <script.json> --out <scene.json> [--no-tts]
 */

import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { auditVectorFilmAsset } from "./vf-qa.mjs";

const args = process.argv.slice(2);
if (!args.length || args.includes("--help") || args.includes("-h")) {
  console.log("Usage: node tools/vf-director-compile.mjs <director-script.json> --out <scene.json> [--no-tts]");
  process.exit(0);
}

const scriptPath = path.resolve(args[0]);
const outIdx = args.indexOf("--out");
const noTts = args.includes("--no-tts");
const script = JSON.parse(fs.readFileSync(scriptPath, "utf8"));
const outPath = outIdx >= 0 && args[outIdx + 1]
  ? path.resolve(args[outIdx + 1])
  : path.resolve("examples", `${script.project || "compiled-story"}.json`);

// 1. Load all referenced .vfpack.json character symbols cleanly
const symbols = [];
const symIds = new Set();
for (const cast of script.cast || []) {
  const packPath = path.resolve(cast.pack);
  const pack = JSON.parse(fs.readFileSync(packPath, "utf8"));
  const sym = pack.symbol ? structuredClone(pack.symbol) : structuredClone((pack.symbols || [])[0]);
  if (!sym) throw new Error(`No symbol found in vfpack: ${cast.pack}`);
  sym.id = cast.id || sym.id;
  if (cast.speaker) sym.lip_sync_speaker = cast.speaker;
  sym.auto_lip_sync = true;
  if (!symIds.has(sym.id)) {
    symbols.push(sym);
    symIds.add(sym.id);
  }
}

// 2. Build shared stages with explicit `ground_y` (Framework Grounding Contract)
const stageMap = new Map();
for (const st of script.stages || []) {
  stageMap.set(st.id, {
    id: st.id,
    ground_y: st.ground_y ?? 610,
    background: st.background || [244, 240, 232, 255],
    layers: st.layers || [
      {
        id: `${st.id}_bg`,
        vector_shape: {
          d: "M 0,0 L 1280,0 L 1280,720 L 0,720 Z",
          fill: {
            kind: "linear_gradient",
            start: [640, 0], end: [640, 720],
            color_start: st.sky_top || [248, 244, 236, 255],
            color_end: st.sky_bottom || [230, 222, 208, 255],
          },
        },
        transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: -20 },
      },
      {
        id: `${st.id}_ground`,
        vector_shape: {
          d: `M 0,${(st.ground_y ?? 610) - 55} L 1280,${(st.ground_y ?? 610) - 55} L 1280,720 L 0,720 Z`,
          fill: { kind: "solid", color: st.ground_color || [214, 204, 188, 255] },
        },
        transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: -10 },
      },
    ],
  });
}

// 3. Compile beats into Shots (zero hardcoded `visibility`, auto-grounded actors, 3-Slot acting)
const shots = [];
let cursor = 0;
for (let i = 0; i < (script.beats || []).length; i++) {
  const beat = script.beats[i];
  const st = stageMap.get(beat.stage) || [...stageMap.values()][0];
  const dur = Number(beat.duration || Math.max(2.6, ((beat.text || "").length * 0.24) + 0.9));
  const shotId = beat.id || `s${String(i + 1).padStart(2, "0")}_${beat.stage || "scene"}`;

  const layers = (st ? st.layers : []).map((l) => ({ ...structuredClone(l), id: `${shotId}__${l.id}` }));
  for (let aIdx = 0; aIdx < (beat.actors || []).length; aIdx++) {
    const act = beat.actors[aIdx];
    const flipX = act.flip ? -1 : 1;
    const sc = act.scale ?? 1.15;
    const slots = {};
    if (act.pose) slots.pose = act.pose;
    if (act.expression) slots.expression = act.expression;
    layers.push({
      id: `${shotId}_${act.id}_${aIdx}`,
      ground: true,
      ground_offset: act.ground_offset || 0,
      symbol_instance: {
        symbol: act.id,
        auto_lip_sync: true,
        ...(act.speaker ? { lip_sync_speaker: act.speaker } : {}),
        ...(Object.keys(slots).length ? { slots } : {}),
        ...(act.rig_params ? { rig_params: act.rig_params } : {}),
      },
      transform: {
        position: [act.x ?? 640, st ? st.ground_y : 610],
        scale: [Number((sc * flipX).toFixed(3)), Number(sc.toFixed(3))],
        rotation: 0,
        opacity: 1,
        z: act.z ?? 10,
      },
    });
  }

  if (beat.text) {
    layers.push({
      id: `${shotId}_sub`,
      screen_space: true,
      text: {
        content: beat.text,
        font_size: 26,
        color: [255, 252, 245, 255],
        stroke_color: [18, 20, 28, 220],
        stroke_width: 4,
        align: "center",
      },
      transform: { position: [640, 668], scale: [1, 1], rotation: 0, opacity: 1, z: 60 },
    });
  }

  shots.push({
    id: shotId,
    start: Number(cursor.toFixed(2)),
    duration: Number(dur.toFixed(2)),
    ground_y: st ? st.ground_y : 610,
    camera: beat.camera || { position: [0, 0], zoom: 1.0 },
    layers,
  });
  cursor += dur;
}

const scene = {
  schema: "vectorfilm.scene/v0",
  project: script.project || "compiled-story",
  duration: Number(cursor.toFixed(2)),
  canvas: script.canvas || { width: 1280, height: 720, background: [246, 242, 234, 255] },
  assets: [],
  audio: [],
  style_profile: script.style_profile || { stroke_scale: 1, force_ink: false, default_cel_shade: false, grain: 0, bloom: 0 },
  symbols,
  shots,
};

fs.mkdirSync(path.dirname(outPath), { recursive: true });
fs.writeFileSync(outPath, JSON.stringify(scene, null, 2), "utf8");

// 4. Optional Audio-First voice + BGM synthesis pass (automatically calibrates durations & extracts 15fps Lip-Sync envelopes!)
if (!noTts && fs.existsSync(path.resolve("tools/vf-audio-pipeline.mjs"))) {
  execFileSync("node", [path.resolve("tools/vf-audio-pipeline.mjs"), outPath], { stdio: "inherit" });
}

// 5. Mandatory Framework Pre-Flight QA Gate!
const finalDoc = JSON.parse(fs.readFileSync(outPath, "utf8"));
const qa = auditVectorFilmAsset(finalDoc, { strictCore: true });
console.log(`[vf-director-compile] QA Gate: ${qa.ok ? "PASS" : "FAIL"} (${qa.score}/100, errors=${qa.errors}, warnings=${qa.warnings})`);
if (!qa.ok) {
  for (const it of qa.issues) console.error(`  [${it.severity}] ${it.code} @ ${it.target}: ${it.message}`);
  process.exit(1);
}
console.log(`[vf-director-compile] Compiled ready-to-play scene -> ${outPath}`);
