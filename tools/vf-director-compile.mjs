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

// 1b. Load external reusable Keyframe Motion Library (Framework content-engine separation)
const motionLibPath = path.resolve(script.motion_library || "packs/motions/humanoid-standard-v1.motion.json");
const motionLib = fs.existsSync(motionLibPath) ? JSON.parse(fs.readFileSync(motionLibPath, "utf8")) : { animations: {} };
const animations = motionLib.animations || {};

// 2. Build shared stages with explicit `ground_y` (Framework Grounding Contract, clear of subtitle safe-zone y=620..704)
const stageMap = new Map();
for (const st of script.stages || []) {
  const gy = Math.min(585, st.ground_y ?? 585);
  stageMap.set(st.id, {
    id: st.id,
    ground_y: gy,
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
          d: `M 0,${gy - 55} L 1280,${gy - 55} L 1280,720 L 0,720 Z`,
          fill: { kind: "solid", color: st.ground_color || [214, 204, 188, 255] },
        },
        transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: -10 },
      },
    ],
  });
}

// Helper: build commercial Pose-to-Pose Keyframe `motion_tracks` + crossfade choreography
function compileActorLayer(shotId, act, aIdx, groundY, dur) {
  let flipX = act.flip ? -1 : 1;
  const sc = act.scale ?? 1.15;
  const baseX = act.x ?? 640;
  const baseY = groundY + (act.ground_offset || 0);
  const action = act.action || (act.pose === "walk" ? "walk_across" : act.expression === "fear" ? "react_fear" : act.expression === "angry" ? "react_angry" : act.expression === "sleep" ? "sleep" : "talk");

  let posTrack = [baseX, baseY];
  const slots = { expression: act.expression || "neutral", prop: act.prop || "none" };
  const rigParams = { ...(act.rig_params || {}) };
  let motionTracks = [];
  const lookAt = act.look_at || { dir: action === "run_across" || action === "walk_across" ? "side" : "three_quarter", yaw: action === "run_across" ? 0.78 : 0.48, pitch: 0 };

  const calcStrideSpeed = (clipName, distPx, moveDur) => {
    const stride = (animations[clipName]?.stride_px || 150) * sc;
    const clipDur = animations[clipName]?.duration || 0.85;
    const cyclesNeeded = Math.abs(distPx) / Math.max(40, stride);
    return Number(Math.max(0.75, Math.min(1.65, (cyclesNeeded * clipDur) / Math.max(0.25, moveDur))).toFixed(2));
  };

  if (Array.isArray(act.cues) && act.cues.length > 0) {
    // X-Sheet Sub-Beat Cue Sequencer: turns dialogue-timed sub-beats into crossfaded clips + expression arcs + prop swaps!
    const exprKfs = [];
    const propKfs = [];
    const sorted = [...act.cues].map((c) => ({
      ...c,
      t: Number((c.at <= 1 && c.at > 0 ? c.at * dur : c.at).toFixed(2)),
    })).sort((a, b) => a.t - b.t);
    for (let ci = 0; ci < sorted.length; ci++) {
      const c = sorted[ci];
      const nextT = ci + 1 < sorted.length ? sorted[ci + 1].t : dur;
      if (c.expr) exprKfs.push([c.t, c.expr]);
      if (c.prop !== undefined) propKfs.push([c.t, c.prop]);
      if (c.clip) {
        motionTracks.push({
          clip: c.clip,
          from: c.t,
          to: Number(Math.min(dur, nextT + (ci + 1 < sorted.length ? 0.22 : 0)).toFixed(2)),
          speed: c.speed ?? 1.0,
          ...(c.loop !== undefined ? { loop: c.loop } : {}),
          blend_in: ci === 0 ? 0.14 : 0.24,
          blend_out: ci + 1 < sorted.length ? 0.24 : 0.1,
        });
      }
    }
    if (exprKfs.length) slots.expression = { keyframes: exprKfs };
    if (propKfs.length) slots.prop = { keyframes: propKfs };
    if (act.from_x !== undefined && act.to_x !== undefined) {
      flipX = act.to_x >= act.from_x ? 1 : -1;
      posTrack = { keyframes: [[0, [act.from_x, baseY]], [Number((act.arrive_t ?? dur).toFixed(2)), [act.to_x, baseY], "ease_out"], [dur, [act.to_x, baseY]]] };
    }
  } else if (act.motion_tracks) {
    motionTracks = act.motion_tracks;
  } else if (action === "enter_left" || action === "enter_right") {
    const startX = action === "enter_left" ? Math.max(90, baseX - 280) : Math.min(1190, baseX + 280);
    const arriveT = Number(Math.min(2.6, dur * 0.36).toFixed(2));
    flipX = baseX >= startX ? 1 : -1;
    posTrack = { keyframes: [[0, [startX, baseY]], [arriveT, [baseX, baseY], "ease_out"], [dur, [baseX, baseY]]] };
    const walkSpd = calcStrideSpeed("walk", baseX - startX, arriveT);
    const postClip = act.pose === "hold" ? "offer_item" : "talk_explain";
    motionTracks = [
      { clip: "walk", from: 0, to: Number((arriveT + 0.15).toFixed(2)), speed: walkSpd, blend_in: 0.12, blend_out: 0.25 },
      { clip: postClip, from: Number(Math.max(0, arriveT - 0.15).toFixed(2)), to: dur, speed: 1.0, blend_in: 0.28, blend_out: 0.15 },
    ];
    rigParams.head_yaw = { keyframes: [[0, 0.2], [arriveT, -0.18, "ease_in_out"], [dur * 0.72, 0.24, "ease_in_out"], [dur, 0]] };
  } else if (action === "run_across" || action === "walk_across") {
    const isRun = action === "run_across";
    const x0 = act.from_x ?? (flipX > 0 ? Math.max(120, baseX - 280) : Math.min(1160, baseX + 280));
    const x1 = act.to_x ?? (flipX > 0 ? Math.min(1160, baseX + 280) : Math.max(120, baseX - 280));
    flipX = x1 >= x0 ? 1 : -1;
    posTrack = { keyframes: [[0, [x0, baseY]], [dur, [x1, baseY], "linear"]] };
    const clipName = isRun ? "run" : "walk";
    const spd = calcStrideSpeed(clipName, x1 - x0, dur);
    motionTracks = [{ clip: clipName, from: 0, to: dur, speed: spd, blend_in: 0.12, blend_out: 0.12 }];
    rigParams.head_yaw = { keyframes: [[0, -0.25], [dur * 0.4, 0.28, "ease_in_out"], [dur * 0.75, -0.22, "ease_in_out"], [dur, 0.1]] };
  } else if (action === "dance_panic") {
    const collapseAt = Number((dur * 0.74).toFixed(2));
    posTrack = {
      keyframes: [
        [0, [baseX - 75, baseY]],
        [Number((dur * 0.24).toFixed(2)), [baseX + 85, baseY], "ease_in_out"],
        [Number((dur * 0.48).toFixed(2)), [baseX - 85, baseY], "ease_in_out"],
        [collapseAt, [baseX + 25, baseY], "ease_out"],
        [dur, [baseX + 25, baseY]],
      ],
    };
    motionTracks = [
      { clip: "dance_panic", from: 0, to: Number((collapseAt + 0.2).toFixed(2)), speed: 1.05, blend_in: 0.15, blend_out: 0.25 },
      { clip: "collapse", from: Number(Math.max(0, collapseAt - 0.1).toFixed(2)), to: dur, speed: 1.0, loop: false, blend_in: 0.25, blend_out: 0 },
    ];
  } else if (action === "wake") {
    const tWake = Number((dur * 0.34).toFixed(2));
    const tUp = Number((dur * 0.72).toFixed(2));
    slots.expression = { keyframes: [[0, "sleep"], [Number((dur * 0.44).toFixed(2)), "neutral"], [Number((dur * 0.68).toFixed(2)), "happy"], [dur, "happy"]] };
    motionTracks = [
      { clip: "sleep_lie", from: 0, to: Number((tWake + 0.25).toFixed(2)), speed: 1.0, blend_in: 0, blend_out: 0.25 },
      { clip: "wake_up", from: tWake, to: Number((tUp + 0.2).toFixed(2)), speed: 1.0, loop: false, blend_in: 0.25, blend_out: 0.25 },
      { clip: "talk_explain", from: Number((tUp - 0.15).toFixed(2)), to: dur, speed: 1.0, blend_in: 0.3, blend_out: 0.15 },
    ];
  } else if (action === "collapse") {
    const fallT = Number((dur * 0.42).toFixed(2));
    motionTracks = [
      { clip: "fear_recoil", from: 0, to: Number((fallT + 0.2).toFixed(2)), speed: 1.0, blend_in: 0.15, blend_out: 0.22 },
      { clip: "collapse", from: fallT, to: dur, speed: 1.0, loop: false, blend_in: 0.22, blend_out: 0 },
    ];
  } else if (action === "react_fear") {
    const stepT = Number(Math.min(1.2, dur * 0.28).toFixed(2));
    posTrack = { keyframes: [[0, [baseX, baseY]], [stepT, [baseX - flipX * 42, baseY], "ease_out"], [dur, [baseX - flipX * 42, baseY]]] };
    motionTracks = [
      { clip: "fear_recoil", from: 0, to: dur, speed: 1.0, blend_in: 0.18, blend_out: 0.15 },
    ];
    rigParams.head_yaw = { keyframes: [[0, -0.4], [dur * 0.35, 0.42, "ease_in_out"], [dur * 0.7, -0.35, "ease_in_out"], [dur, 0.2]] };
  } else if (action === "react_angry") {
    motionTracks = [{ clip: "angry_command", from: 0, to: dur, speed: 1.0, blend_in: 0.18, blend_out: 0.15 }];
    rigParams.head_yaw = { keyframes: [[0, 0.18], [dur * 0.4, -0.25, "ease_in_out"], [dur * 0.75, 0.28, "ease_in_out"], [dur, 0]] };
  } else if (action === "offer") {
    motionTracks = [{ clip: "offer_item", from: 0, to: dur, speed: 1.0, blend_in: 0.2, blend_out: 0.15 }];
  } else if (action === "propose") {
    motionTracks = [{ clip: "bow_propose", from: 0, to: dur, speed: 1.0, blend_in: 0.25, blend_out: 0.15 }];
  } else if (action === "sleep") {
    slots.expression = "sleep";
    motionTracks = [{ clip: "sleep_lie", from: 0, to: dur, speed: 1.0, blend_in: 0, blend_out: 0 }];
  } else if (action === "celebrate") {
    motionTracks = [{ clip: "celebrate", from: 0, to: dur, speed: 1.0, blend_in: 0.18, blend_out: 0.15 }];
  } else if (action === "idle") {
    motionTracks = [{ clip: "idle", from: 0, to: dur, speed: 1.0, blend_in: 0.2, blend_out: 0.15 }];
  } else {
    // Conversational `talk`: smooth crossfade between `talk_explain` / `offer_item` and `idle`
    const primaryClip = act.pose === "hold" ? "offer_item" : "talk_explain";
    const mid = Number((dur * 0.56).toFixed(2));
    motionTracks = [
      { clip: primaryClip, from: 0, to: Number((mid + 0.3).toFixed(2)), speed: 1.0, blend_in: 0.2, blend_out: 0.35 },
      { clip: "idle", from: Number((mid - 0.15).toFixed(2)), to: Number((dur * 0.8 + 0.2).toFixed(2)), speed: 1.0, blend_in: 0.35, blend_out: 0.35 },
      { clip: primaryClip, from: Number((dur * 0.76).toFixed(2)), to: dur, speed: 1.0, blend_in: 0.35, blend_out: 0.15 },
    ];
    rigParams.head_yaw = { keyframes: [[0, -0.2], [dur * 0.35, 0.26, "ease_in_out"], [dur * 0.7, -0.22, "ease_in_out"], [dur, 0.1]] };
  }

  return {
    id: `${shotId}_${act.id}_${aIdx}`,
    ground: true,
    ground_offset: act.ground_offset || 0,
    symbol_instance: {
      symbol: act.id,
      auto_lip_sync: action !== "sleep",
      lip_sync_speaker: act.speaker || (aIdx === 0 && action !== "sleep" ? "any" : undefined),
      slots,
      rig_params: rigParams,
      look_at: lookAt,
      motion_tracks: motionTracks,
    },
    transform: {
      position: posTrack,
      scale: [Number((sc * flipX).toFixed(3)), Number(sc.toFixed(3))],
      rotation: 0,
      opacity: 1,
      z: act.z ?? 10,
    },
  };
}

// Helper: X-Sheet Shot-Scale Cinematography (CU / MS / WS + emotional framing)
function compileAutoCamera(beat, dur, idx) {
  if (beat.camera) return beat.camera;
  const lead = (beat.actors || [])[0];
  const framing = beat.framing || null;
  const focusX = lead ? Math.max(-160, Math.min(160, ((lead.x ?? 640) - 640) * 0.45)) : 0;

  if (framing === "CU") {
    // Emotional Close-Up on head & upper torso!
    return {
      position: { keyframes: [[0, [focusX * 0.85, -108]], [dur, [focusX * 1.0, -118], "ease_in_out"]] },
      zoom: { keyframes: [[0, 1.46], [dur, 1.62, "ease_in_out"]] },
      ...(beat.camera_style === "tension" ? { shake: { amp: 2.5, freq: 14 } } : {}),
    };
  }
  if (framing === "MS") {
    // Medium Shot: waist-up dialogue & hand gestures
    return {
      position: { keyframes: [[0, [focusX * 0.4, -52]], [dur, [focusX * 0.72, -64], "ease_in_out"]] },
      zoom: { keyframes: [[0, 1.22], [dur, 1.34, "ease_in_out"]] },
    };
  }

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

  // Cinema-grade auto-wrapped subtitle in lower safe-zone (y=622..708, zero overlap with actors at ground_y=585!)
  if (beat.text) {
    layers.push({
      id: `${shotId}_sub_bg`,
      screen_space: true,
      vector_shape: {
        d: "M 110,632 Q 110,622 124,622 L 1156,622 Q 1170,622 1170,632 L 1170,698 Q 1170,708 1156,708 L 124,708 Q 110,708 110,698 Z",
        fill: { kind: "solid", color: [10, 12, 20, 178] },
      },
      transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 55 },
    });
    layers.push({
      id: `${shotId}_sub`,
      screen_space: true,
      anchor: "center",
      text: {
        content: beat.text,
        font_size: 21,
        max_width: 1010,
        line_height: 1.32,
        color: [255, 252, 245, 255],
        stroke_color: [12, 14, 22, 220],
        stroke_width: 3,
        align: "center",
      },
      transform: { position: [640, 665], scale: [1, 1], rotation: 0, opacity: 1, z: 60 },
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
  animations,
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
