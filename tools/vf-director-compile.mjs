#!/usr/bin/env node
/**
 * VectorFilm One-Way Audio-First Director Compiler v2 (`vf-director-compile.mjs`)
 *
 * Framework-level compiler that turns a compact Director Script JSON into a
 * LIVELY, 60fps animated, zero-black-frame, auto-grounded, Audio-First Scene JSON:
 *   1. Auto-Animation Engine: every actor gets real motion automatically from
 *      semantic `action` tags (`talk`, `enter_left`, `enter_right`, `run_across`,
 *      `react_fear`, `react_angry`, `wake`, `celebrate`, `dance_panic`) — driving
 *      blocking travel, locomotion bounce, periodic pose swaps (`stand <-> gesture`),
 *      conversational head nods/turns, expression arcs, and 15fps voice Lip-Sync!
 *   2. Auto-Cinematography Engine: every shot gets smooth camera moves (`push_in`,
 *      `pull_out`, `focus_speaker`, `track_action`, `tension_shake`) — zero frozen slides!
 *   3. Cinema Auto-Wrapped Subtitles: `max_width: 1020` + centered 2-line wrap +
 *      translucent dark cinema pill bar (zero off-screen text overflow!).
 *   4. Mandatory `vf-qa --strict-core` Pre-Flight Gate.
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
    ground_y: st.ground_y ?? 615,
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
          d: `M 0,${(st.ground_y ?? 615) - 55} L 1280,${(st.ground_y ?? 615) - 55} L 1280,720 L 0,720 Z`,
          fill: { kind: "solid", color: st.ground_color || [214, 204, 188, 255] },
        },
        transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: -10 },
      },
    ],
  });
}

// Helper: build rich procedural motion & acting tracks for an actor based on semantic `action`
function compileActorLayer(shotId, act, aIdx, groundY, dur) {
  const flipX = act.flip ? -1 : 1;
  const sc = act.scale ?? 1.15;
  const baseX = act.x ?? 640;
  const baseY = groundY + (act.ground_offset || 0);
  const action = act.action || (act.pose === "walk" ? "walk_across" : act.expression === "fear" ? "react_fear" : act.expression === "angry" ? "react_angry" : act.expression === "sleep" ? "sleep" : "talk");

  let posTrack = [baseX, baseY];
  let rotTrack = 0;
  let locomotion = null;
  let useGround = true;

  const slots = {};
  const basePose = act.pose || "stand";
  const baseExpr = act.expression || "neutral";
  slots.pose = basePose;
  slots.expression = baseExpr;

  const rigParams = { ...(act.rig_params || {}) };

  if (action === "enter_left" || action === "enter_right") {
    const startX = action === "enter_left" ? Math.max(80, baseX - 280) : Math.min(1200, baseX + 280);
    const arriveT = Math.min(2.4, dur * 0.35);
    posTrack = { keyframes: [[0, [startX, baseY]], [arriveT, [baseX, baseY], "ease_out"], [dur, [baseX, baseY]]] };
    slots.pose = { keyframes: [[0, "walk"], [arriveT, basePose], [arriveT + 1.8, "gesture"], [dur, basePose]] };
    locomotion = { freq: 7.2, amp_y: 8, lean_deg: action === "enter_left" ? 4 : -4, sway_deg: 1.4 };
    useGround = false; // locomotion_bounce drives Y smoothly from baseY
    rigParams.head_yaw = { keyframes: [[0, 0.25], [arriveT, -0.2, "ease_in_out"], [dur * 0.7, 0.3, "ease_in_out"], [dur, 0]] };
  } else if (action === "run_across" || action === "walk_across") {
    const isRun = action === "run_across";
    const x0 = act.from_x ?? (flipX > 0 ? Math.max(140, baseX - 260) : Math.min(1140, baseX + 260));
    const x1 = act.to_x ?? (flipX > 0 ? Math.min(1140, baseX + 260) : Math.max(140, baseX - 260));
    posTrack = { keyframes: [[0, [x0, baseY]], [dur, [x1, baseY], "ease_in_out"]] };
    slots.pose = { keyframes: [[0, "walk"], [dur * 0.33, "gesture"], [dur * 0.66, "walk"], [dur, "walk"]] };
    locomotion = { freq: isRun ? 9.5 : 6.4, amp_y: isRun ? 14 : 8, lean_deg: (x1 >= x0 ? 1 : -1) * (isRun ? 8 : 3.5), sway_deg: isRun ? 2.4 : 1.2 };
    useGround = false;
    rigParams.head_yaw = { keyframes: [[0, -0.35], [dur * 0.35, 0.4, "ease_in_out"], [dur * 0.7, -0.35, "ease_in_out"], [dur, 0.2]] };
  } else if (action === "dance_panic") {
    posTrack = {
      keyframes: [
        [0, [baseX - 90, baseY]], [dur * 0.2, [baseX + 95, baseY], "ease_in_out"],
        [dur * 0.4, [baseX - 110, baseY], "ease_in_out"], [dur * 0.65, [baseX + 100, baseY], "ease_in_out"],
        [dur * 0.85, [baseX, baseY + 18], "ease_in"], [dur, [baseX, baseY + 34], "ease_out"],
      ],
    };
    rotTrack = { keyframes: [[0, -8], [dur * 0.25, 10], [dur * 0.5, -12], [dur * 0.75, 12], [dur, 68, "ease_in"]] };
    slots.pose = { keyframes: [[0, "walk"], [dur * 0.25, "gesture"], [dur * 0.5, "walk"], [dur * 0.75, "gesture"], [dur, "stand"]] };
    locomotion = { freq: 11.5, amp_y: 16, lean_deg: 0, sway_deg: 3.5 };
    useGround = false;
  } else if (action === "wake") {
    slots.expression = { keyframes: [[0, "sleep"], [dur * 0.45, "neutral"], [dur * 0.68, "happy"], [dur, "happy"]] };
    slots.pose = { keyframes: [[0, "stand"], [dur * 0.55, "hold"], [dur * 0.78, "gesture"], [dur, "happy" ? "gesture" : "stand"]] };
    rigParams.head_pitch = { keyframes: [[0, 0.35], [dur * 0.45, 0.25], [dur * 0.75, -0.15, "ease_out"], [dur, 0]] };
    rigParams.head_yaw = { keyframes: [[0, 0], [dur * 0.55, -0.3, "ease_in_out"], [dur, 0.2, "ease_in_out"]] };
  } else if (action === "react_fear") {
    posTrack = { keyframes: [[0, [baseX, baseY]], [dur * 0.4, [baseX - 18, baseY], "ease_in_out"], [dur * 0.75, [baseX + 12, baseY], "ease_in_out"], [dur, [baseX, baseY]]] };
    rotTrack = { keyframes: [[0, 0], [dur * 0.25, -2.5], [dur * 0.5, 2.5], [dur * 0.75, -2.0], [dur, 0]] };
    slots.pose = { keyframes: [[0, "hold"], [dur * 0.45, "gesture"], [dur * 0.8, "hold"]] };
    rigParams.head_yaw = { keyframes: [[0, -0.55], [dur * 0.3, 0.55, "ease_in_out"], [dur * 0.65, -0.5, "ease_in_out"], [dur, 0.35]] };
  } else if (action === "react_angry") {
    posTrack = { keyframes: [[0, [baseX, baseY]], [dur * 0.35, [baseX + (flipX * 26), baseY], "ease_out"], [dur, [baseX + (flipX * 18), baseY]]] };
    rotTrack = { keyframes: [[0, 0], [dur * 0.3, flipX * 3.5, "ease_out"], [dur * 0.65, flipX * 1.5], [dur, 0]] };
    slots.pose = { keyframes: [[0, "stand"], [dur * 0.22, "gesture"], [dur * 0.6, "hold"], [dur * 0.8, "gesture"]] };
    rigParams.head_yaw = { keyframes: [[0, 0.2], [dur * 0.35, -0.35, "ease_in_out"], [dur * 0.7, 0.4, "ease_in_out"], [dur, 0]] };
    rigParams.head_pitch = { keyframes: [[0, 0], [dur * 0.3, -0.25], [dur * 0.6, 0.2], [dur, 0]] };
  } else if (action === "sleep") {
    slots.expression = "sleep";
    slots.pose = "stand";
    rigParams.head_pitch = 0.25;
  } else {
    // Conversational `talk` / `celebrate`: lively pose alternation, head nods, subtle weight shift!
    posTrack = { keyframes: [[0, [baseX, baseY]], [dur * 0.5, [baseX + 12 * flipX, baseY], "ease_in_out"], [dur, [baseX, baseY], "ease_in_out"]] };
    slots.pose = { keyframes: [[0, basePose], [dur * 0.25, "gesture"], [dur * 0.55, "hold"], [dur * 0.78, "gesture"], [dur, basePose]] };
    rigParams.head_yaw = { keyframes: [[0, -0.28], [dur * 0.33, 0.35, "ease_in_out"], [dur * 0.68, -0.3, "ease_in_out"], [dur, 0.15]] };
    rigParams.head_pitch = { keyframes: [[0, 0], [dur * 0.2, 0.18], [dur * 0.42, -0.14], [dur * 0.68, 0.16], [dur, 0]] };
    if (action === "celebrate") {
      locomotion = { freq: 5.5, amp_y: 7, lean_deg: 0, sway_deg: 2.0 };
      useGround = false;
    }
  }

  return {
    id: `${shotId}_${act.id}_${aIdx}`,
    ...(useGround ? { ground: true, ground_offset: act.ground_offset || 0 } : {}),
    ...(locomotion ? { locomotion_bounce: locomotion } : {}),
    symbol_instance: {
      symbol: act.id,
      auto_lip_sync: action !== "sleep",
      lip_sync_speaker: act.speaker || (aIdx === 0 && action !== "sleep" ? "any" : undefined),
      slots,
      rig_params: rigParams,
    },
    transform: {
      position: posTrack,
      scale: [Number((sc * flipX).toFixed(3)), Number(sc.toFixed(3))],
      rotation: rotTrack,
      opacity: 1,
      z: act.z ?? 10,
    },
  };
}

// Helper: automatic living cinematic camera motion per shot (zero frozen PowerPoint frames!)
function compileAutoCamera(beat, dur, idx) {
  if (beat.camera) return beat.camera;
  const lead = (beat.actors || [])[0];
  const focusX = lead ? Math.max(-90, Math.min(90, ((lead.x ?? 640) - 640) * 0.22)) : 0;
  const mood = beat.camera_style || (
    (beat.actors || []).some((a) => a.action === "react_angry" || a.action === "dance_panic") ? "tension" :
    (beat.actors || []).some((a) => a.action === "run_across" || a.action === "walk_across") ? "track" :
    idx === (script.beats || []).length - 1 ? "pull_out" :
    idx % 2 === 0 ? "push_in" : "pan_focus"
  );

  if (mood === "tension") {
    return {
      position: { keyframes: [[0, [0, 0]], [dur * 0.55, [focusX, -22], "ease_out"], [dur, [focusX * 1.15, -28], "ease_in_out"]] },
      zoom: { keyframes: [[0, 1.02], [dur * 0.6, 1.18, "ease_out"], [dur, 1.24, "ease_in_out"]] },
      shake: { amp: 3.2, freq: 14 },
    };
  }
  if (mood === "track") {
    return {
      position: { keyframes: [[0, [-36, -6]], [dur, [36, -12], "ease_in_out"]] },
      zoom: { keyframes: [[0, 1.06], [dur * 0.5, 1.12, "ease_in_out"], [dur, 1.08, "ease_in_out"]] },
    };
  }
  if (mood === "pull_out") {
    return {
      position: { keyframes: [[0, [0, -24]], [dur, [0, 0], "ease_out"]] },
      zoom: { keyframes: [[0, 1.2], [dur, 1.0, "ease_out"]] },
    };
  }
  if (mood === "pan_focus") {
    return {
      position: { keyframes: [[0, [-focusX * 0.5, 0]], [dur, [focusX, -18], "ease_in_out"]] },
      zoom: { keyframes: [[0, 1.0], [dur, 1.13, "ease_in_out"]] },
    };
  }
  // Default `push_in`
  return {
    position: { keyframes: [[0, [0, 0]], [dur, [focusX * 0.7, -16], "ease_in_out"]] },
    zoom: { keyframes: [[0, 1.0], [dur, 1.12, "ease_in_out"]] },
  };
}

// 3. Compile beats into Shots (zero hardcoded `visibility`, auto-animated actors, living camera, wrapped subtitles)
const shots = [];
let cursor = 0;
for (let i = 0; i < (script.beats || []).length; i++) {
  const beat = script.beats[i];
  const st = stageMap.get(beat.stage) || [...stageMap.values()][0];
  const dur = Number(beat.duration || Math.max(3.2, ((beat.text || "").length * 0.24) + 1.0));
  const shotId = beat.id || `s${String(i + 1).padStart(2, "0")}_${beat.stage || "scene"}`;
  const groundY = st ? st.ground_y : 615;

  const layers = (st ? st.layers : []).map((l) => ({ ...structuredClone(l), id: `${shotId}__${l.id}` }));
  for (let aIdx = 0; aIdx < (beat.actors || []).length; aIdx++) {
    layers.push(compileActorLayer(shotId, beat.actors[aIdx], aIdx, groundY, dur));
  }

  // Cinema-grade auto-wrapped subtitle with translucent dark backdrop pill (NEVER overflows or clips!)
  if (beat.text) {
    layers.push({
      id: `${shotId}_sub_bg`,
      screen_space: true,
      vector_shape: {
        d: "M 110,606 Q 110,596 124,596 L 1156,596 Q 1170,596 1170,606 L 1170,694 Q 1170,704 1156,704 L 124,704 Q 110,704 110,694 Z",
        fill: { kind: "solid", color: [10, 12, 20, 172] },
      },
      transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 55 },
    });
    layers.push({
      id: `${shotId}_sub`,
      screen_space: true,
      anchor: "center",
      text: {
        content: beat.text,
        font_size: 23,
        max_width: 1010,
        line_height: 1.38,
        color: [255, 252, 245, 255],
        stroke_color: [12, 14, 22, 220],
        stroke_width: 3,
        align: "center",
      },
      transform: { position: [640, 650], scale: [1, 1], rotation: 0, opacity: 1, z: 60 },
    });
  }

  shots.push({
    id: shotId,
    start: Number(cursor.toFixed(2)),
    duration: Number(dur.toFixed(2)),
    ground_y: groundY,
    camera: compileAutoCamera(beat, dur, i),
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

// 4. Optional Audio-First voice + BGM synthesis pass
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
console.log(`[vf-director-compile] Compiled lively scene -> ${outPath}`);
