#!/usr/bin/env node
/**
 * VectorFilm Batch/Chapter Film Stitcher (`vf-batch-stitch.mjs`)
 *
 * Stitches multiple high-craft per-scene / per-act batch `.json` scenes into one
 * seamless full-length VectorFilm project (re-indexing shot & audio start times,
 * deduplicating symbols & animations, and running `vf-qa --strict-core`).
 *
 * Usage:
 *   node tools/vf-batch-stitch.mjs batches/act01.json batches/act02.json ... --out examples/full-film.json
 */

import fs from "node:fs";
import path from "node:path";
import { auditVectorFilmAsset } from "./vf-qa.mjs";

const args = process.argv.slice(2);
const outIdx = args.indexOf("--out");
if (!args.length || outIdx < 0 || !args[outIdx + 1]) {
  console.log("Usage: node tools/vf-batch-stitch.mjs <batch1.json> [batch2.json ...] --out <merged.json>");
  process.exit(0);
}
const outPath = path.resolve(args[outIdx + 1]);
const inputs = args.filter((a, i) => i !== outIdx && i !== outIdx + 1 && !a.startsWith("-")).map((p) => path.resolve(p));

const symMap = new Map();
const animations = {};
const shots = [];
const audio = [];
let cursor = 0;
let canvas = { width: 1280, height: 720, background: [14, 18, 30, 255] };
let styleProfile = { stroke_scale: 1, force_ink: false, default_cel_shade: false, grain: 0.04, bloom: 0.16 };

for (let bi = 0; bi < inputs.length; bi++) {
  const doc = JSON.parse(fs.readFileSync(inputs[bi], "utf8"));
  if (bi === 0 && doc.canvas) canvas = doc.canvas;
  if (bi === 0 && doc.style_profile) styleProfile = doc.style_profile;
  for (const s of doc.symbols || []) {
    if (s && s.id && !symMap.has(s.id)) symMap.set(s.id, s);
  }
  Object.assign(animations, doc.animations || {});

  const batchOffset = cursor;
  for (const sh of doc.shots || []) {
    const copy = structuredClone(sh);
    copy.id = `b${bi + 1}_${sh.id}`;
    copy.start = Number((batchOffset + (sh.start || 0)).toFixed(2));
    shots.push(copy);
  }
  for (const tr of doc.audio || []) {
    const copy = structuredClone(tr);
    copy.id = `b${bi + 1}_${tr.id}`;
    copy.start = Number((batchOffset + (tr.start || 0)).toFixed(2));
    audio.push(copy);
  }
  cursor += Number(doc.duration || 0);
}

const merged = {
  schema: "vectorfilm.scene/v0",
  project: path.basename(outPath, ".json"),
  duration: Number(cursor.toFixed(2)),
  canvas,
  assets: [],
  audio,
  style_profile: styleProfile,
  animations,
  symbols: [...symMap.values()],
  shots,
};

fs.mkdirSync(path.dirname(outPath), { recursive: true });
fs.writeFileSync(outPath, JSON.stringify(merged, null, 2), "utf8");
const qa = auditVectorFilmAsset(merged, { strictCore: true });
console.log(`[vf-batch-stitch] Stitched ${inputs.length} batches (${shots.length} shots, ${merged.duration}s) -> ${outPath} | QA: ${qa.ok ? "PASS" : "FAIL"} (${qa.score}/100)`);
if (!qa.ok) process.exit(1);
