#!/usr/bin/env node
/**
 * VectorFilm Cinema 3-Shot Montage & Shot-Grammar Compiler (`tools/vf-montage-compile.mjs`)
 *
 * Foundational, content-agnostic AI Director compiler that turns a compact Montage Script
 * into a multi-cut commercial pure-vector film:
 *   - Cinema Shot Grammar:
 *       * `montage: "three_shot"`   -> WS Establishing -> MS Action -> CU Reaction Close-Up
 *       * `montage: "reverse_shot"` -> Automatic Shot / Reverse-Shot alternating between dialogue speakers
 *       * `montage: "single"`       -> Single camera shot with living 2.5D motion
 *   - Parametric High-Detail Scenery (`vf-scenery-gen.mjs`) + Color Script Grading (`vf-color-script.mjs`)
 *   - Automatic Foley SFX (`sfx_cues`), Ambience (`ambience`), Transition Whooshes & 8-Viseme Lip-Sync
 *   - Mandatory `vf-qa --strict-core` Pre-Flight Gate
 *
 * Usage:
 *   node tools/vf-montage-compile.mjs <montage-script.json> --out <scene.json> [--no-tts]
 */

import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { auditVectorFilmAsset } from "./vf-qa.mjs";
import { generateSceneryPreset } from "./vf-scenery-gen.mjs";
import { applyColorScriptToLayers } from "./vf-color-script.mjs";

const args = process.argv.slice(2);
if (!args.length || args.includes("--help") || args.includes("-h")) {
  console.log("Usage: node tools/vf-montage-compile.mjs <montage-script.json> --out <scene.json> [--no-tts]");
  process.exit(0);
}

const scriptPath = path.resolve(args[0]);
const outIdx = args.indexOf("--out");
const noTts = args.includes("--no-tts");
const script = JSON.parse(fs.readFileSync(scriptPath, "utf8").replace(/^\uFEFF/, ""));
const outPath = outIdx >= 0 && args[outIdx + 1]
  ? path.resolve(args[outIdx + 1])
  : path.resolve(`${script.project || "montage-film"}.json`);

// 1. Load external reusable character symbols (.vfpack.json)
const symbols = [];
const symIds = new Set();
for (const c of script.cast || []) {
  const pack = JSON.parse(fs.readFileSync(path.resolve(c.pack), "utf8"));
  const sym = pack.symbol ? structuredClone(pack.symbol) : structuredClone((pack.symbols || [])[0]);
  if (!sym) throw new Error(`No symbol in pack: ${c.pack}`);
  sym.id = c.id || sym.id;
  if (c.speaker) sym.lip_sync_speaker = c.speaker;
  sym.auto_lip_sync = true;
  if (!symIds.has(sym.id)) { symbols.push(sym); symIds.add(sym.id); }
}

const motionLibPath = script.motion_library ? path.resolve(script.motion_library) : path.resolve("packs/motions/humanoid-standard-v1.motion.json");
const animations = fs.existsSync(motionLibPath) ? (JSON.parse(fs.readFileSync(motionLibPath, "utf8")).animations || {}) : {};

function buildCameraForFraming(framing, focusX, dur, shake = false) {
  const fx = Math.max(-180, Math.min(180, (focusX - 640) * 0.5));
  if (framing === "CU") {
    return {
      position: { keyframes: [[0, [fx * 0.9, -102]], [dur, [fx * 1.05, -114], "ease_in_out"]] },
      zoom: { keyframes: [[0, 1.46], [dur, 1.62, "ease_in_out"]] },
      ...(shake ? { shake: { intensity: 2.5, freq: 14 } } : {}),
    };
  }
  if (framing === "MS") {
    return {
      position: { keyframes: [[0, [fx * 0.45, -42]], [dur, [fx * 0.72, -54], "ease_in_out"]] },
      zoom: { keyframes: [[0, 1.18], [dur, 1.3, "ease_in_out"]] },
    };
  }
  return {
    position: { keyframes: [[0, [-40, 6]], [dur, [45, -14], "ease_in_out"]] },
    zoom: { keyframes: [[0, 1.0], [dur, 1.12, "ease_in_out"]] },
    ...(shake ? { shake: { intensity: 2.8, freq: 14 } } : {}),
  };
}

function buildSubtitleLayers(shotId, text) {
  if (!text) return [];
  return [
    {
      id: `${shotId}_sub_bg`, screen_space: true,
      vector_shape: { d: "M 124,634 Q 124,624 138,624 L 1142,624 Q 1156,624 1156,634 L 1156,694 Q 1156,704 1142,704 L 138,704 Q 124,704 124,694 Z", fill: { kind: "solid", color: [8, 10, 18, 184] } },
      transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 90 },
    },
    {
      id: `${shotId}_sub`, screen_space: true, anchor: "center",
      text: { content: text, font_size: 21, max_width: 990, line_height: 1.32, color: [255, 252, 245, 255], stroke_color: [8, 10, 18, 225], stroke_width: 3, align: "center" },
      transform: { position: [640, 664], scale: [1, 1], rotation: 0, opacity: 1, z: 95 },
    },
  ];
}

function compileActors(shotId, actors, groundY, dur) {
  return (actors || []).map((a, idx) => {
    const sc = a.scale ?? 1.08;
    const flipX = a.flip ? -1 : 1;
    const y = groundY + (a.ground_offset || 0);
    return {
      id: `${shotId}_${a.id}_${idx}`,
      ground: true,
      ground_offset: a.ground_offset || 0,
      symbol_instance: {
        symbol: a.id,
        auto_lip_sync: (a.expr || "neutral") !== "sleep",
        ...(a.speaker ? { lip_sync_speaker: a.speaker } : {}),
        slots: { expression: a.expr || "neutral", prop: a.prop || "none" },
        ...(a.clip ? { motion_tracks: [{ clip: a.clip, from: 0, to: dur, speed: 1.0, blend_in: 0.14, blend_out: 0.12 }] } : {}),
      },
      transform: { position: [a.x ?? 640, y], scale: [Number((sc * flipX).toFixed(3)), Number(sc.toFixed(3))], rotation: 0, opacity: 1, z: 12 + idx },
    };
  });
}

// 2. Expand Beats into Cinema Montage Shots
const shots = [];
let cursor = 0;

for (let bi = 0; bi < (script.beats || []).length; bi++) {
  const beat = script.beats[bi];
  const stage = generateSceneryPreset(beat.scenery || "winter_kingdom", beat.mood || null, 100 + bi * 37);
  const groundY = stage.ground_y;
  const mode = beat.montage || (Array.isArray(beat.dialogue) && beat.dialogue.length >= 2 ? "reverse_shot" : "single");

  const pushCut = ({ cutId, dur, framing, focusX, text, dialogue, transitionIn, ambience, sfxCues }) => {
    const bgLayers = stage.layers.map((l) => ({ ...structuredClone(l), id: `${cutId}__${l.id}` }));
    const actorLayers = compileActors(cutId, beat.actors, groundY, dur);
    const allLayers = [...bgLayers, ...actorLayers];
    if (beat.mood) applyColorScriptToLayers(allLayers, beat.mood, 0.14);
    allLayers.push(...buildSubtitleLayers(cutId, text));
    shots.push({
      id: cutId,
      start: Number(cursor.toFixed(2)),
      duration: Number(dur.toFixed(2)),
      ground_y: groundY,
      background: stage.background,
      ...(transitionIn ? { transition_in: transitionIn } : {}),
      ...(ambience ? { ambience } : {}),
      ...(sfxCues ? { sfx_cues: sfxCues } : {}),
      ...(dialogue ? { dialogue } : {}),
      camera: buildCameraForFraming(framing, focusX, dur, !!beat.shake),
      layers: allLayers,
    });
    cursor += dur;
  };

  if (mode === "reverse_shot" && Array.isArray(beat.dialogue) && beat.dialogue.length >= 2) {
    // Shot / Reverse-Shot alternating per speaker!
    beat.dialogue.forEach((dl, di) => {
      const actor = (beat.actors || []).find((a) => a.speaker === dl.speaker || a.id === dl.speaker) || (beat.actors || [])[di % Math.max(1, (beat.actors || []).length)];
      const dur = Number(dl.duration || Math.max(2.6, (dl.text || "").length * 0.23 + 0.8));
      pushCut({
        cutId: `${beat.id || `b${bi + 1}`}_rs${di + 1}`,
        dur,
        framing: di === 0 ? "MS" : "CU",
        focusX: actor?.x ?? 640,
        text: dl.text,
        dialogue: [dl],
        transitionIn: di === 0 ? (beat.transition_in || { kind: "fade", duration: 0.4 }) : undefined,
        ambience: di === 0 ? beat.ambience : undefined,
        sfxCues: di === 0 ? beat.sfx_cues : undefined,
      });
    });
  } else if (mode === "three_shot") {
    // Cinema 3-Shot Grammar: WS Establishing -> MS Action -> CU Emotional Close-Up
    const total = Number(beat.duration || 6.6);
    const lead = (beat.actors || [])[0];
    const parts = [
      { suffix: "ws", frac: 0.28, framing: "WS", focusX: 640, text: beat.text || "", tr: beat.transition_in || { kind: "fade", duration: 0.45 } },
      { suffix: "ms", frac: 0.42, framing: "MS", focusX: lead?.x ?? 640, text: beat.text_mid || "", tr: undefined },
      { suffix: "cu", frac: 0.30, framing: "CU", focusX: lead?.x ?? 640, text: beat.text_end || "", tr: undefined },
    ];
    parts.forEach((p, pi) => {
      pushCut({
        cutId: `${beat.id || `b${bi + 1}`}_${p.suffix}`,
        dur: Number((total * p.frac).toFixed(2)),
        framing: p.framing,
        focusX: p.focusX,
        text: p.text,
        transitionIn: p.tr,
        ambience: pi === 0 ? beat.ambience : undefined,
        sfxCues: pi === 0 ? beat.sfx_cues : undefined,
      });
    });
  } else {
    const dur = Number(beat.duration || Math.max(3.6, ((beat.text || "").length * 0.24) + 1.0));
    const lead = (beat.actors || [])[0];
    pushCut({
      cutId: beat.id || `b${bi + 1}`,
      dur,
      framing: beat.framing || "WS",
      focusX: lead?.x ?? 640,
      text: beat.text || "",
      dialogue: beat.dialogue,
      transitionIn: beat.transition_in || { kind: "fade", duration: 0.45 },
      ambience: beat.ambience,
      sfxCues: beat.sfx_cues,
    });
  }
}

const scene = {
  schema: "vectorfilm.scene/v0",
  project: script.project || "montage-film",
  duration: Number(cursor.toFixed(2)),
  canvas: { width: 1280, height: 720, background: [14, 18, 32, 255] },
  assets: [],
  audio: [],
  style_profile: { stroke_scale: 1, force_ink: false, default_cel_shade: false, grain: 0.04, bloom: 0.16 },
  animations,
  symbols,
  shots,
};

fs.mkdirSync(path.dirname(outPath), { recursive: true });
fs.writeFileSync(outPath, JSON.stringify(scene, null, 2), "utf8");

if (!noTts && fs.existsSync(path.resolve("tools/vf-audio-pipeline.mjs"))) {
  execFileSync("node", [path.resolve("tools/vf-audio-pipeline.mjs"), outPath], { stdio: "inherit" });
}

const finalDoc = JSON.parse(fs.readFileSync(outPath, "utf8"));
const qa = auditVectorFilmAsset(finalDoc, { strictCore: true });
console.log(`[vf-montage-compile] QA Gate: ${qa.ok ? "PASS" : "FAIL"} (${qa.score}/100, errors=${qa.errors}, warnings=${qa.warnings})`);
if (!qa.ok) {
  for (const it of qa.issues) console.error(`  [${it.severity}] ${it.code} @ ${it.target}: ${it.message}`);
  process.exit(1);
}
console.log(`[vf-montage-compile] Compiled ${shots.length}-shot cinema montage -> ${outPath}`);
