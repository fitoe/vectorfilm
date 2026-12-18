#!/usr/bin/env node
/**
 * VectorFilm Pure-Vector SVG Ecosystem Importer (`vf-import-svg-pack.mjs`)
 *
 * Imports any external designer-crafted `.svg` (Figma, Illustrator, OpenPeeps,
 * Undraw, Storyset, Freepik, Lucide, etc.) into a reusable `vectorfilm.vfpack/v1`
 * symbol with normalized scale & anchor (`bottom_center` or `center`).
 *
 * Usage:
 *   node tools/vf-import-svg-pack.mjs <input.svg> --id <symbol_id> [--width 320] [--anchor bottom_center|center] [--out packs/svg/<id>.vfpack.json]
 */

import fs from "node:fs";
import path from "node:path";

const args = process.argv.slice(2);
if (!args.length || args.includes("--help") || args.includes("-h")) {
  console.log("Usage: node tools/vf-import-svg-pack.mjs <input.svg> --id <id> [--width 320] [--anchor bottom_center|center] [--out <file.vfpack.json>]");
  process.exit(0);
}

const svgPath = path.resolve(args[0]);
const getArg = (flag, def = null) => { const i = args.indexOf(flag); return i >= 0 && args[i + 1] ? args[i + 1] : def; };
const id = getArg("--id", path.basename(svgPath, path.extname(svgPath)).replace(/[^\w-]/g, "_"));
const targetWidth = parseFloat(getArg("--width", "320"));
const anchor = getArg("--anchor", "bottom_center");
const outPath = path.resolve(getArg("--out", `packs/svg/${id}.vfpack.json`));

function hexToRgba(hex, op = 1) {
  if (!hex || hex === "none" || hex === "transparent") return null;
  const h = hex.trim();
  const m6 = h.match(/^#([0-9a-f]{6})$/i);
  if (m6) { const n = parseInt(m6[1], 16); return [(n >> 16) & 255, (n >> 8) & 255, n & 255, Math.round(op * 255)]; }
  const m3 = h.match(/^#([0-9a-f]{3})$/i);
  if (m3) { const [r, g, b] = m3[1].split("").map((c) => parseInt(c + c, 16)); return [r, g, b, Math.round(op * 255)]; }
  const mRgb = h.match(/^rgba?\(\s*([\d.]+)\s*,\s*([\d.]+)\s*,\s*([\d.]+)(?:\s*,\s*([\d.]+))?\s*\)$/i);
  if (mRgb) return [Math.round(+mRgb[1]), Math.round(+mRgb[2]), Math.round(+mRgb[3]), Math.round((mRgb[4] !== undefined ? +mRgb[4] : 1) * op * 255)];
  return null;
}

function parseAttrs(s) {
  const out = {};
  const re = /([a-zA-Z_:][\w:.-]*)\s*=\s*"([^"]*)"/g;
  let m;
  while ((m = re.exec(s))) out[m[1]] = m[2];
  if (out.style) {
    for (const part of out.style.split(";")) {
      const [k, v] = part.split(":").map((x) => x && x.trim());
      if (k && v && !out[k]) out[k] = v;
    }
  }
  return out;
}

function shapeToPath(tag, a) {
  if (tag === "path") return a.d || null;
  if (tag === "rect") {
    const x = +a.x || 0, y = +a.y || 0, w = +a.width || 0, h = +a.height || 0;
    if (w <= 0 || h <= 0) return null;
    return `M ${x},${y} L ${x + w},${y} L ${x + w},${y + h} L ${x},${y + h} Z`;
  }
  if (tag === "circle") {
    const cx = +a.cx || 0, cy = +a.cy || 0, r = +a.r || 0;
    if (r <= 0) return null;
    return `M ${cx - r},${cy} A ${r},${r} 0 1 0 ${cx + r},${cy} A ${r},${r} 0 1 0 ${cx - r},${cy} Z`;
  }
  if (tag === "ellipse") {
    const cx = +a.cx || 0, cy = +a.cy || 0, rx = +a.rx || 0, ry = +a.ry || 0;
    if (rx <= 0 || ry <= 0) return null;
    return `M ${cx - rx},${cy} A ${rx},${ry} 0 1 0 ${cx + rx},${cy} A ${rx},${ry} 0 1 0 ${cx - rx},${cy} Z`;
  }
  if (tag === "polygon" || tag === "polyline") {
    const pts = (a.points || "").trim().split(/[\s,]+/).map(Number);
    if (pts.length < 4) return null;
    let d = `M ${pts[0]},${pts[1]}`;
    for (let i = 2; i + 1 < pts.length; i += 2) d += ` L ${pts[i]},${pts[i + 1]}`;
    return tag === "polygon" ? `${d} Z` : d;
  }
  return null;
}

const svgText = fs.readFileSync(svgPath, "utf8");
const vbM = svgText.match(/viewBox\s*=\s*"([^"]+)"/i);
const vb = vbM ? vbM[1].trim().split(/[\s,]+/).map(Number) : [0, 0, 512, 512];
const [vbX, vbY, vbW, vbH] = [vb[0] || 0, vb[1] || 0, vb[2] || 512, vb[3] || 512];
const sc = targetWidth / vbW;
const offX = -vbX - vbW * 0.5;
const offY = anchor === "center" ? (-vbY - vbH * 0.5) : (-vbY - vbH);

const clean = svgText.replace(/<defs[\s\S]*?<\/defs>/gi, "").replace(/<mask[\s\S]*?<\/mask>/gi, "");
const re = /<(path|rect|circle|ellipse|polygon|polyline)\b([^>]*?)\/?>/gi;
const layers = [];
let m, idx = 0;
while ((m = re.exec(clean))) {
  const tag = m[1].toLowerCase();
  const a = parseAttrs(m[2]);
  const d = shapeToPath(tag, a);
  if (!d) continue;
  const fillCol = hexToRgba(a.fill, a["fill-opacity"] !== undefined ? +a["fill-opacity"] : 1);
  const strokeCol = hexToRgba(a.stroke, a["stroke-opacity"] !== undefined ? +a["stroke-opacity"] : 1);
  if (!fillCol && !strokeCol) continue;
  layers.push({
    id: `${id}_p${idx}`,
    vector_shape: {
      d,
      ...(fillCol ? { fill: { kind: "solid", color: fillCol } } : {}),
      ...(strokeCol ? { stroke: { color: strokeCol, width: parseFloat(a["stroke-width"] || "2"), ink: false } } : {}),
    },
    cel_shade: false,
    transform: {
      position: [Number((offX * sc).toFixed(2)), Number((offY * sc).toFixed(2))],
      scale: [Number(sc.toFixed(4)), Number(sc.toFixed(4))],
      rotation: 0,
      opacity: a.opacity !== undefined ? +a.opacity : 1,
      z: idx++,
    },
  });
}

const pack = {
  schema: "vectorfilm.vfpack/v1",
  id,
  name: id,
  anchor,
  source_svg: path.basename(svgPath),
  symbol: { id, duration: 4, layers },
};

fs.mkdirSync(path.dirname(outPath), { recursive: true });
fs.writeFileSync(outPath, JSON.stringify(pack, null, 2), "utf8");
console.log(`[vf-import-svg-pack] Imported ${layers.length} pure-vector layers -> ${outPath}`);
