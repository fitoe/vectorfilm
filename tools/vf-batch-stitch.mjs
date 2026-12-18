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
import { execFileSync } from "node:child_process";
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
    // Strip per-batch BGM so we generate ONE seamless full-film continuous BGM across all acts!
    if ((tr.kind || "") === "bgm") continue;
    const copy = structuredClone(tr);
    copy.id = `b${bi + 1}_${tr.id}`;
    copy.start = Number((batchOffset + (tr.start || 0)).toFixed(2));
    audio.push(copy);
  }
  cursor += Number(doc.duration || 0);
}

// Generate ONE seamless continuous orchestral BGM spanning the entire stitched film!
const totalDur = Number(cursor.toFixed(2));
const outDir = path.dirname(outPath);
const bgmRel = `audio/${path.basename(outPath, ".json")}/bgm_continuous.mp3`;
const bgmAbs = path.join(outDir, bgmRel);
fs.mkdirSync(path.dirname(bgmAbs), { recursive: true });
try {
  // Concatenate & crossfade per-batch BGM tracks seamlessly via FFmpeg `acrossfade` into ONE continuous score!
  const batchBgms = [];
  for (const inp of inputs) {
    const d = JSON.parse(fs.readFileSync(inp, "utf8"));
    const bgmTr = (d.audio || []).find((a) => a.kind === "bgm" && a.source);
    if (bgmTr) {
      const p = path.resolve(path.dirname(inp), bgmTr.source);
      if (fs.existsSync(p)) batchBgms.push(p);
    }
  }
  if (batchBgms.length === 1) {
    fs.copyFileSync(batchBgms[0], bgmAbs);
  } else if (batchBgms.length > 1) {
    const ffArgs = ["-y", "-v", "error"];
    for (const b of batchBgms) ffArgs.push("-i", b);
    let filter = "";
    let prev = "[0:a]";
    for (let i = 1; i < batchBgms.length; i++) {
      const outTag = i === batchBgms.length - 1 ? "[aout]" : `[a${i}]`;
      filter += `${prev}[${i}:a]acrossfade=d=1.6:c1=tri:c2=tri${outTag};`;
      prev = outTag;
    }
    ffArgs.push("-filter_complex", filter.replace(/;$/, ""), "-map", "[aout]", "-t", String((totalDur + 0.2).toFixed(2)), "-b:a", "96k", bgmAbs);
    execFileSync("ffmpeg", ffArgs, { stdio: "pipe" });
  }
  if (fs.existsSync(bgmAbs)) {
    audio.unshift({
      id: "bgm_continuous",
      label: "全片连续交响配乐",
      kind: "bgm",
      source: bgmRel,
      start: 0,
      duration: totalDur,
      volume: 0.42,
      fade_in: 1.0,
      fade_out: 2.2,
      loop: false,
    });
  }
} catch (err) {
  console.warn(`[vf-batch-stitch] Continuous BGM crossfade warning: ${err.message}`);
}

const merged = {
  schema: "vectorfilm.scene/v0",
  project: path.basename(outPath, ".json"),
  duration: totalDur,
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
