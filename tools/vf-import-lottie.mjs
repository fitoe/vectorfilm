#!/usr/bin/env node
/**
 * VectorFilm Native Lottie (Bodymovin JSON) -> Pure-Vector Symbol Importer
 * (`tools/vf-import-lottie.mjs`)
 *
 * Converts standard Lottie `.json` pure-vector animations (Shape Layers, Bezier Paths,
 * Ellipses, Rectangles, Fills, Strokes, Groups, Keyframed Transforms, Parenting, Visibility)
 * directly into native `vectorfilm.vfpack/v1` symbols — ZERO runtime bloat, 60fps Canvas2D,
 * standalone H5, WebCodecs MP4, and Rust `validate` compatible!
 *
 * Usage:
 *   node tools/vf-import-lottie.mjs <anim.json> --id <symbol_id> [--width 320] [--anchor center|bottom_center] [--out packs/lottie/<id>.vfpack.json]
 */

import fs from "node:fs";
import path from "node:path";

const args = process.argv.slice(2);
if (!args.length || args.includes("--help") || args.includes("-h")) {
  console.log("Usage: node tools/vf-import-lottie.mjs <lottie.json> --id <id> [--width 320] [--anchor center|bottom_center] [--out <file.vfpack.json>]");
  process.exit(0);
}

const inPath = path.resolve(args[0]);
const getArg = (flag, def = null) => { const i = args.indexOf(flag); return i >= 0 && args[i + 1] ? args[i + 1] : def; };
const id = getArg("--id", path.basename(inPath, path.extname(inPath)).replace(/[^\w-]/g, "_"));
const targetWidth = parseFloat(getArg("--width", "320"));
const anchor = getArg("--anchor", "center");
const outPath = path.resolve(getArg("--out", `packs/lottie/${id}.vfpack.json`));

const lottie = JSON.parse(fs.readFileSync(inPath, "utf8"));
const fr = Number(lottie.fr || 30);
const ip = Number(lottie.ip || 0);
const op = Number(lottie.op || fr * 2);
const duration = Number(Math.max(0.1, (op - ip) / fr).toFixed(3));
const W = Number(lottie.w || 512);
const H = Number(lottie.h || 512);
const scNorm = targetWidth / Math.max(1, W);

const fNum = (n) => Number((Number(n) || 0).toFixed(2));

function lottieColorToRgba(cProp, oProp) {
  let c = [1, 1, 1, 1];
  if (cProp) {
    const k = cProp.a === 1 && Array.isArray(cProp.k) ? (cProp.k[0]?.s || cProp.k[0]) : cProp.k;
    if (Array.isArray(k)) c = k;
  }
  let opPct = 100;
  if (oProp) {
    const k = oProp.a === 1 && Array.isArray(oProp.k) ? (oProp.k[0]?.s?.[0] ?? 100) : (Array.isArray(oProp.k) ? oProp.k[0] : oProp.k);
    if (typeof k === "number") opPct = k;
  }
  const scale255 = (c[0] <= 1 && c[1] <= 1 && c[2] <= 1) ? 255 : 1;
  const a = Math.max(0, Math.min(255, Math.round((c[3] ?? 1) * (opPct / 100) * 255)));
  return [
    Math.max(0, Math.min(255, Math.round((c[0] || 0) * scale255))),
    Math.max(0, Math.min(255, Math.round((c[1] || 0) * scale255))),
    Math.max(0, Math.min(255, Math.round((c[2] || 0) * scale255))),
    a,
  ];
}

function lottieBezierToSvgD(sh) {
  if (!sh || !Array.isArray(sh.v) || !sh.v.length) return null;
  const v = sh.v, iT = sh.i || [], oT = sh.o || [];
  let d = `M ${fNum(v[0][0])},${fNum(v[0][1])}`;
  const n = v.length;
  for (let k = 1; k < n; k++) {
    const p0 = v[k - 1], p1 = v[k];
    const c1 = oT[k - 1] || [0, 0], c2 = iT[k] || [0, 0];
    d += ` C ${fNum(p0[0] + c1[0])},${fNum(p0[1] + c1[1])} ${fNum(p1[0] + c2[0])},${fNum(p1[1] + c2[1])} ${fNum(p1[0])},${fNum(p1[1])}`;
  }
  if (sh.c && n > 1) {
    const p0 = v[n - 1], p1 = v[0];
    const c1 = oT[n - 1] || [0, 0], c2 = iT[0] || [0, 0];
    d += ` C ${fNum(p0[0] + c1[0])},${fNum(p0[1] + c1[1])} ${fNum(p1[0] + c2[0])},${fNum(p1[1] + c2[1])} ${fNum(p1[0])},${fNum(p1[1])} Z`;
  }
  return d;
}

function staticVal(prop, def) {
  if (!prop) return def;
  if (prop.a === 1 && Array.isArray(prop.k)) return prop.k[0]?.s ?? def;
  return prop.k !== undefined ? prop.k : def;
}

function shapeItemToD(it) {
  if (it.ty === "sh") {
    const ks = staticVal(it.ks, null);
    return lottieBezierToSvgD(ks);
  }
  if (it.ty === "el") {
    const p = staticVal(it.p, [0, 0]);
    const s = staticVal(it.s, [40, 40]);
    const rx = (s[0] || 0) * 0.5, ry = (s[1] || 0) * 0.5;
    if (rx <= 0 || ry <= 0) return null;
    return `M ${fNum(p[0] - rx)},${fNum(p[1])} A ${fNum(rx)},${fNum(ry)} 0 1 0 ${fNum(p[0] + rx)},${fNum(p[1])} A ${fNum(rx)},${fNum(ry)} 0 1 0 ${fNum(p[0] - rx)},${fNum(p[1])} Z`;
  }
  if (it.ty === "rc") {
    const p = staticVal(it.p, [0, 0]);
    const s = staticVal(it.s, [40, 40]);
    const hw = (s[0] || 0) * 0.5, hh = (s[1] || 0) * 0.5;
    if (hw <= 0 || hh <= 0) return null;
    const x0 = p[0] - hw, y0 = p[1] - hh, x1 = p[0] + hw, y1 = p[1] + hh;
    return `M ${fNum(x0)},${fNum(y0)} L ${fNum(x1)},${fNum(y0)} L ${fNum(x1)},${fNum(y1)} L ${fNum(x0)},${fNum(y1)} Z`;
  }
  return null;
}

function mapEasing(kf) {
  if (!kf || kf.h === 1) return "linear";
  const ox = Array.isArray(kf.o?.x) ? kf.o.x[0] : kf.o?.x;
  const ix = Array.isArray(kf.i?.x) ? kf.i.x[0] : kf.i?.x;
  if (ox === undefined || ix === undefined) return "ease_in_out";
  if (ox < 0.25 && ix < 0.55) return "ease_out";
  if (ox > 0.55 && ix > 0.75) return "ease_in";
  return "ease_in_out";
}

function convertProp(prop, kind, defVal) {
  if (!prop || prop.k === undefined) return defVal;
  const transformVal = (v) => {
    if (kind === "vec2") return [fNum(v[0] ?? 0), fNum(v[1] ?? 0)];
    if (kind === "scale") return [Number(((v[0] ?? 100) / 100).toFixed(4)), Number(((v[1] ?? 100) / 100).toFixed(4))];
    if (kind === "opacity") return Number(Math.max(0, Math.min(1, (Array.isArray(v) ? v[0] : v) / 100)).toFixed(3));
    return fNum(Array.isArray(v) ? v[0] : v);
  };
  if (prop.a !== 1 || !Array.isArray(prop.k)) {
    return transformVal(prop.k);
  }
  const kfs = [];
  for (let i = 0; i < prop.k.length; i++) {
    const kf = prop.k[i];
    const t = Number(Math.max(0, ((kf.t ?? ip) - ip) / fr).toFixed(3));
    const s = kf.s !== undefined ? kf.s : (i > 0 ? prop.k[i - 1].e : defVal);
    if (s === undefined) continue;
    const val = transformVal(s);
    const ease = mapEasing(kf);
    kfs.push(ease === "linear" ? [t, val] : [t, val, ease]);
  }
  if (!kfs.length) return defVal;
  if (kfs.length === 1) return kfs[0][1];
  return { keyframes: kfs };
}

function collectShapes(items, out = []) {
  if (!Array.isArray(items)) return out;
  const paths = [];
  let fill = null;
  let stroke = null;
  for (const it of items) {
    if (!it || it.hd) continue;
    if (it.ty === "gr") {
      collectShapes(it.it || [], out);
    } else if (it.ty === "sh" || it.ty === "el" || it.ty === "rc") {
      const d = shapeItemToD(it);
      if (d) paths.push(d);
    } else if (it.ty === "fl") {
      fill = { kind: "solid", color: lottieColorToRgba(it.c, it.o) };
    } else if (it.ty === "st") {
      const sw = staticVal(it.w, 2);
      stroke = { color: lottieColorToRgba(it.c, it.o), width: Number((Array.isArray(sw) ? sw[0] : sw) || 2), ink: false };
    }
  }
  if (paths.length && (fill || stroke)) {
    out.push({ d: paths.join(" "), fill, stroke });
  }
  return out;
}

const rawLayers = Array.isArray(lottie.layers) ? lottie.layers : [];
const vfLayers = [];
// Root normalization wrapper so Lottie (0..W, 0..H) maps cleanly to VectorFilm anchor & targetWidth!
const offX = -W * 0.5 * scNorm;
const offY = (anchor === "center" ? -H * 0.5 : -H) * scNorm;
vfLayers.push({
  id: `${id}_root`,
  transform: {
    position: [fNum(offX), fNum(offY)],
    scale: [Number(scNorm.toFixed(4)), Number(scNorm.toFixed(4))],
    rotation: 0,
    opacity: 1,
    z: 0,
  },
});

const indToId = new Map();
rawLayers.forEach((l, idx) => {
  const lid = `${id}_L${l.ind ?? idx}`;
  indToId.set(l.ind ?? idx, lid);
});

rawLayers.forEach((l, idx) => {
  if (!l || l.hd) return;
  const lid = indToId.get(l.ind ?? idx);
  const parentId = l.parent !== undefined && indToId.has(l.parent) ? indToId.get(l.parent) : `${id}_root`;
  const ks = l.ks || {};
  const pos = convertProp(ks.p, "vec2", [0, 0]);
  const scale = convertProp(ks.s, "scale", [1, 1]);
  const rot = convertProp(ks.r, "scalar", 0);
  const opacity = convertProp(ks.o, "opacity", 1);
  const anc = staticVal(ks.a, [0, 0]);
  const zBase = (rawLayers.length - idx) * 10;
  const visFrom = Number(Math.max(0, ((l.ip ?? ip) - ip) / fr).toFixed(3));
  const visTo = Number(Math.max(visFrom + 0.01, ((l.op ?? op) - ip) / fr).toFixed(3));
  const needsVis = visFrom > 0.005 || visTo < duration - 0.005;

  // Parent group transform node for this Lottie layer
  vfLayers.push({
    id: lid,
    parent: parentId,
    ...(needsVis ? { visibility: { from: visFrom, to: visTo } } : {}),
    transform: {
      position: pos,
      pivot: [fNum(anc[0] || 0), fNum(anc[1] || 0)],
      scale,
      rotation: rot,
      opacity,
      z: zBase,
    },
  });

  if (l.ty === 4 && Array.isArray(l.shapes)) {
    const shapes = collectShapes(l.shapes, []);
    shapes.forEach((sh, si) => {
      vfLayers.push({
        id: `${lid}_s${si}`,
        parent: lid,
        vector_shape: {
          d: sh.d,
          ...(sh.fill ? { fill: sh.fill } : {}),
          ...(sh.stroke ? { stroke: sh.stroke } : {}),
        },
        cel_shade: false,
        transform: { position: [fNum(-(anc[0] || 0)), fNum(-(anc[1] || 0))], scale: [1, 1], rotation: 0, opacity: 1, z: zBase + si + 1 },
      });
    });
  } else if (l.ty === 1 && l.sc) {
    const sw = l.sw || W, sh = l.sh || H;
    const hex = l.sc.replace("#", "");
    const n = parseInt(hex, 16);
    const col = [(n >> 16) & 255, (n >> 8) & 255, n & 255, 255];
    vfLayers.push({
      id: `${lid}_solid`,
      parent: lid,
      vector_shape: { d: `M 0,0 L ${sw},0 L ${sw},${sh} L 0,${sh} Z`, fill: { kind: "solid", color: col } },
      cel_shade: false,
      transform: { position: [fNum(-(anc[0] || 0)), fNum(-(anc[1] || 0))], scale: [1, 1], rotation: 0, opacity: 1, z: zBase + 1 },
    });
  }
});

const pack = {
  schema: "vectorfilm.vfpack/v1",
  id,
  name: lottie.nm || id,
  anchor,
  source_format: "lottie/bodymovin",
  symbol: {
    id,
    duration,
    layers: vfLayers,
  },
};

fs.mkdirSync(path.dirname(outPath), { recursive: true });
fs.writeFileSync(outPath, JSON.stringify(pack, null, 2), "utf8");
console.log(`[vf-import-lottie] Converted Lottie "${lottie.nm || id}" (${duration}s @ ${fr}fps, ${vfLayers.length} pure-vector layers) -> ${outPath}`);
