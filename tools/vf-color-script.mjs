#!/usr/bin/env node
/**
 * VectorFilm Cinema Color Script & Palette Remapper (`tools/vf-color-script.mjs`)
 *
 * Harmonizes heterogeneous pure-vector SVG / Lottie / Symbol layers into ONE unified
 * film-grade Color Script (shadow tint, midtone grading, key-light highlight warmth)
 * so external open-source SVG assets and custom stages look painted by one Art Director!
 *
 * Usage (CLI):
 *   node tools/vf-color-script.mjs <scene.json> --mood winter_midnight [--strength 0.35] [--out graded.json]
 *
 * Usage (Module):
 *   import { COLOR_SCRIPTS, remapRgba, applyColorScriptToLayers } from "./vf-color-script.mjs";
 */

import fs from "node:fs";
import path from "node:path";

export const COLOR_SCRIPTS = {
  winter_midnight:  { skyTop: [12, 22, 52, 255], skyBot: [64, 90, 148, 255], shadow: [18, 28, 62], mid: [72, 102, 158], highlight: [238, 246, 255], accent: [224, 52, 72] },
  royal_gothic:     { skyTop: [24, 10, 44, 255], skyBot: [62, 26, 98, 255],  shadow: [20, 8, 36],  mid: [78, 38, 118],  highlight: [248, 214, 112], accent: [98, 242, 208] },
  dark_forest:      { skyTop: [8, 18, 36, 255],  skyBot: [26, 52, 72, 255],  shadow: [10, 22, 34], mid: [34, 68, 78],   highlight: [198, 232, 248], accent: [232, 64, 78] },
  warm_hearth:      { skyTop: [78, 46, 26, 255], skyBot: [148, 92, 48, 255], shadow: [48, 26, 16], mid: [152, 96, 54],  highlight: [255, 232, 162], accent: [216, 78, 52] },
  toxic_emerald:    { skyTop: [14, 8, 22, 255],  skyBot: [48, 20, 42, 255],  shadow: [12, 8, 20],  mid: [42, 84, 56],   highlight: [142, 255, 156], accent: [236, 44, 64] },
  starlight_serene: { skyTop: [10, 18, 46, 255], skyBot: [62, 82, 138, 255], shadow: [16, 24, 58], mid: [78, 102, 156], highlight: [232, 244, 255], accent: [255, 238, 178] },
  dawn_rosegold:    { skyTop: [84, 62, 122, 255], skyBot: [252, 176, 124, 255], shadow: [62, 42, 84], mid: [186, 118, 124], highlight: [255, 242, 198], accent: [238, 92, 104] },
  wedding_sunlit:   { skyTop: [255, 240, 204, 255], skyBot: [244, 194, 136, 255], shadow: [132, 98, 72], mid: [236, 202, 154], highlight: [255, 252, 238], accent: [216, 54, 78] },
  cyberpunk_neon:   { skyTop: [10, 8, 28, 255],  skyBot: [42, 14, 72, 255],  shadow: [12, 10, 32], mid: [52, 28, 96],   highlight: [92, 244, 255],  accent: [255, 48, 148] },
};

export function remapRgba(rgba, moodName, strength = 0.28) {
  if (!Array.isArray(rgba) || rgba.length < 3) return rgba;
  const cs = typeof moodName === "string" ? (COLOR_SCRIPTS[moodName] || COLOR_SCRIPTS.winter_midnight) : moodName;
  if (!cs || strength <= 0) return rgba;
  const s = Math.max(0, Math.min(0.85, strength));
  const [r, g, b, a = 255] = rgba;
  const lum = (0.299 * r + 0.587 * g + 0.114 * b) / 255;
  // 3-stop split-tone grading (shadow -> mid -> highlight) preserving original luminance contrast
  const target = lum < 0.45
    ? cs.shadow.map((v, i) => v + (cs.mid[i] - v) * (lum / 0.45))
    : cs.mid.map((v, i) => v + (cs.highlight[i] - v) * ((lum - 0.45) / 0.55));
  return [
    Math.max(0, Math.min(255, Math.round(r * (1 - s) + target[0] * s))),
    Math.max(0, Math.min(255, Math.round(g * (1 - s) + target[1] * s))),
    Math.max(0, Math.min(255, Math.round(b * (1 - s) + target[2] * s))),
    a,
  ];
}

export function applyColorScriptToLayers(layers, moodName, strength = 0.24) {
  if (!Array.isArray(layers) || !COLOR_SCRIPTS[moodName]) return layers;
  for (const l of layers) {
    if (!l || l.screen_space) continue;
    const vs = l.vector_shape;
    if (!vs) continue;
    if (vs.fill) {
      if (vs.fill.kind === "solid" && Array.isArray(vs.fill.color)) {
        vs.fill.color = remapRgba(vs.fill.color, moodName, strength);
      } else if (vs.fill.kind === "linear_gradient") {
        if (Array.isArray(vs.fill.color_start)) vs.fill.color_start = remapRgba(vs.fill.color_start, moodName, strength);
        if (Array.isArray(vs.fill.color_end)) vs.fill.color_end = remapRgba(vs.fill.color_end, moodName, strength);
      } else if (vs.fill.kind === "radial_gradient") {
        if (Array.isArray(vs.fill.color_inner)) vs.fill.color_inner = remapRgba(vs.fill.color_inner, moodName, strength * 0.7);
        if (Array.isArray(vs.fill.color_outer)) vs.fill.color_outer = remapRgba(vs.fill.color_outer, moodName, strength * 0.7);
      }
    }
    if (vs.stroke && Array.isArray(vs.stroke.color)) {
      vs.stroke.color = remapRgba(vs.stroke.color, moodName, strength * 0.6);
    }
  }
  return layers;
}

// Standalone CLI mode
const isMain = process.argv[1] && path.resolve(process.argv[1]) === path.resolve(new URL(import.meta.url).pathname.replace(/^\/([A-Z]:)/i, "$1"));
if (isMain) {
  const args = process.argv.slice(2);
  if (!args.length || args.includes("--help")) {
    console.log("Usage: node tools/vf-color-script.mjs <scene.json> --mood <mood> [--strength 0.25] [--out <out.json>]");
    console.log("Moods:", Object.keys(COLOR_SCRIPTS).join(", "));
    process.exit(0);
  }
  const inPath = path.resolve(args[0]);
  const getArg = (f, d) => { const i = args.indexOf(f); return i >= 0 && args[i + 1] ? args[i + 1] : d; };
  const mood = getArg("--mood", "winter_midnight");
  const strength = parseFloat(getArg("--strength", "0.25"));
  const outPath = path.resolve(getArg("--out", inPath));
  const doc = JSON.parse(fs.readFileSync(inPath, "utf8"));
  for (const sh of doc.shots || []) applyColorScriptToLayers(sh.layers, sh.color_script || mood, strength);
  fs.writeFileSync(outPath, JSON.stringify(doc, null, 2), "utf8");
  console.log(`[vf-color-script] Graded ${(doc.shots || []).length} shots with '${mood}' (strength=${strength}) -> ${outPath}`);
}
