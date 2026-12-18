#!/usr/bin/env node
/**
 * VectorFilm Pro Pure-Vector Character Importer v2
 * (DiceBear Multi-Style + Hand-Drawn Viseme Mouth Slots + 2-Bone IK Arms + Physics Capes + Offline .vfpack Cache)
 *
 * Imports professionally illustrated 100% pure-vector Figma SVG characters from
 * DiceBear (Adventurer / Lorelei / Micah), extracts semantic facial layers with
 * exact absolute+relative SVG bounding-box pivots, builds 3 hand-drawn Viseme
 * mouth slots (`idle` / `speak` / `gasp`) driven automatically by voice Lip-Sync,
 * attaches 2-Bone IK articulated arms (`ik_skin`) and multi-bone physics capes
 * (`chain_skin`), and caches every character locally as `packs/pro-vector-cast/<id>.vfpack.json`.
 *
 * Usage:
 *   node tools/vf-import-dicebear.mjs --showcase examples/pro-vector-cast-showcase.json
 *   node tools/vf-import-dicebear.mjs --upgrade-snow-white examples/snow-white-20shot-cinema.json
 */

import fs from "node:fs";
import path from "node:path";

const PACK_DIR = path.resolve("packs/pro-vector-cast");
fs.mkdirSync(PACK_DIR, { recursive: true });

function hexRgba(hex, a = 255) {
  if (!hex || hex === "none" || hex === "transparent") return null;
  const h = hex.trim();
  const m6 = h.match(/^#([0-9a-f]{6})$/i);
  if (m6) {
    const n = parseInt(m6[1], 16);
    return [(n >> 16) & 255, (n >> 8) & 255, n & 255, Math.round(a)];
  }
  const m3 = h.match(/^#([0-9a-f]{3})$/i);
  if (m3) {
    const [r, g, b] = m3[1].split("").map((c) => parseInt(c + c, 16));
    return [r, g, b, Math.round(a)];
  }
  return null;
}

function shade(c, f) {
  return [
    Math.max(0, Math.min(255, Math.round(c[0] * f))),
    Math.max(0, Math.min(255, Math.round(c[1] * f))),
    Math.max(0, Math.min(255, Math.round(c[2] * f))),
    c[3] ?? 255,
  ];
}

function solid(c) { return { kind: "solid", color: c }; }
function linGrad(x0, y0, x1, y1, c0, c1) {
  return { kind: "linear_gradient", start: [x0, y0], end: [x1, y1], color_start: c0, color_end: c1 };
}
function radGrad(cx, cy, r, c0, c1) {
  return { kind: "radial_gradient", center: [cx, cy], radius: r, color_inner: c0, color_outer: c1 };
}

function parseAttrs(s) {
  const out = {};
  const re = /([a-zA-Z_:][\w:.-]*)\s*=\s*"([^"]*)"/g;
  let m;
  while ((m = re.exec(s))) out[m[1]] = m[2];
  return out;
}

function parseTranslate(tf) {
  if (!tf) return [0, 0];
  const m = tf.match(/translate\(\s*([-\d.]+)(?:[\s,]+([-\d.]+))?\s*\)/i);
  return m ? [parseFloat(m[1]) || 0, parseFloat(m[2]) || 0] : [0, 0];
}

function pathBBox(d) {
  const tokens = d.match(/[a-zA-Z]|[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?/g);
  if (!tokens) return null;
  let i = 0, cmd = "", cx = 0, cy = 0, sx = 0, sy = 0;
  let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity;
  const rec = (x, y) => {
    if (!isFinite(x) || !isFinite(y)) return;
    if (x < minX) minX = x; if (x > maxX) maxX = x;
    if (y < minY) minY = y; if (y > maxY) maxY = y;
  };
  const nextNum = () => parseFloat(tokens[i++]);
  const isNum = () => i < tokens.length && !/^[a-zA-Z]$/.test(tokens[i]);
  while (i < tokens.length) {
    if (/^[a-zA-Z]$/.test(tokens[i])) cmd = tokens[i++];
    if (cmd === "M" || cmd === "m") {
      let first = true;
      while (isNum()) {
        const x = nextNum(), y = nextNum();
        cx = cmd === "m" ? cx + x : x;
        cy = cmd === "m" ? cy + y : y;
        if (first) { sx = cx; sy = cy; first = false; }
        rec(cx, cy);
      }
      cmd = cmd === "m" ? "l" : "L";
    } else if (cmd === "L" || cmd === "l" || cmd === "T" || cmd === "t") {
      while (isNum()) {
        const x = nextNum(), y = nextNum();
        cx = (cmd === "l" || cmd === "t") ? cx + x : x;
        cy = (cmd === "l" || cmd === "t") ? cy + y : y;
        rec(cx, cy);
      }
    } else if (cmd === "H" || cmd === "h") {
      while (isNum()) { cx = cmd === "h" ? cx + nextNum() : nextNum(); rec(cx, cy); }
    } else if (cmd === "V" || cmd === "v") {
      while (isNum()) { cy = cmd === "v" ? cy + nextNum() : nextNum(); rec(cx, cy); }
    } else if (cmd === "C" || cmd === "c") {
      while (isNum()) {
        const x1 = nextNum(), y1 = nextNum(), x2 = nextNum(), y2 = nextNum(), x = nextNum(), y = nextNum();
        const ox = cmd === "c" ? cx : 0, oy = cmd === "c" ? cy : 0;
        rec(ox + x1, oy + y1); rec(ox + x2, oy + y2);
        cx = ox + x; cy = oy + y; rec(cx, cy);
      }
    } else if (cmd === "S" || cmd === "s" || cmd === "Q" || cmd === "q") {
      while (isNum()) {
        const x1 = nextNum(), y1 = nextNum(), x = nextNum(), y = nextNum();
        const rel = cmd === "s" || cmd === "q";
        const ox = rel ? cx : 0, oy = rel ? cy : 0;
        rec(ox + x1, oy + y1);
        cx = ox + x; cy = oy + y; rec(cx, cy);
      }
    } else if (cmd === "A" || cmd === "a") {
      while (isNum()) {
        nextNum(); nextNum(); nextNum(); nextNum(); nextNum();
        const x = nextNum(), y = nextNum();
        cx = cmd === "a" ? cx + x : x;
        cy = cmd === "a" ? cy + y : y;
        rec(cx, cy);
      }
    } else if (cmd === "Z" || cmd === "z") {
      cx = sx; cy = sy;
    } else {
      i++;
    }
  }
  return isFinite(minX) ? { minX, maxX, minY, maxY, cx: (minX + maxX) * 0.5, cy: (minY + maxY) * 0.5 } : null;
}

function extractRawPaths(svgText) {
  const vbM = svgText.match(/viewBox\s*=\s*"([^"]+)"/i);
  const vb = vbM ? vbM[1].trim().split(/[\s,]+/).map(Number) : [0, 0, 762, 762];
  const vbW = vb[2] || 762;
  const vbH = vb[3] || 762;
  const clean = svgText
    .replace(/<metadata[\s\S]*?<\/metadata>/gi, "")
    .replace(/<mask[\s\S]*?<\/mask>/gi, "");

  const tokenRe = /<(\/?)(g|path)\b([^>]*?)(\/?)>/gi;
  const stack = [{ tx: 0, ty: 0, fill: null, groupIdx: 0 }];
  let topGroupCounter = 0;
  const rawPaths = [];
  let m;
  while ((m = tokenRe.exec(clean))) {
    const isClose = m[1] === "/";
    const tag = m[2].toLowerCase();
    const attrs = parseAttrs(m[3]);
    const selfClose = m[4] === "/";
    if (tag === "g") {
      if (isClose) {
        if (stack.length > 1) stack.pop();
      } else {
        const top = stack[stack.length - 1];
        const [dx, dy] = parseTranslate(attrs.transform);
        let gIdx = top.groupIdx;
        if (stack.length === 2) { topGroupCounter++; gIdx = topGroupCounter; }
        const entry = { tx: top.tx + dx, ty: top.ty + dy, fill: attrs.fill || top.fill, groupIdx: gIdx };
        if (!selfClose) stack.push(entry);
      }
    } else if (tag === "path" && !isClose && attrs.d) {
      const top = stack[stack.length - 1];
      const fillStr = attrs.fill || top.fill;
      const fillOp = attrs["fill-opacity"] !== undefined ? parseFloat(attrs["fill-opacity"]) : 1;
      const fillCol = hexRgba(fillStr, fillOp * 255);
      const strokeCol = hexRgba(attrs.stroke, (attrs["stroke-opacity"] !== undefined ? parseFloat(attrs["stroke-opacity"]) : 1) * 255);
      if (!fillCol && !strokeCol) continue;
      rawPaths.push({
        d: attrs.d,
        tx: top.tx,
        ty: top.ty,
        groupIdx: top.groupIdx,
        fill: fillCol ? solid(fillCol) : null,
        stroke: strokeCol ? { color: strokeCol, width: parseFloat(attrs["stroke-width"] || "2"), ink: false } : null,
      });
    }
  }
  return { vbW, vbH, rawPaths };
}

function buildHeadLayersFromSvgs(svgIdle, svgSpeak, svgGasp, { targetWidth = 162, headOriginY = -286, dur = 10 } = {}) {
  const { vbW, vbH, rawPaths } = extractRawPaths(svgIdle);
  const sc = targetWidth / vbW;

  const groupCenter = new Map();
  for (const gIdx of [1, 2, 3]) {
    const grpPaths = rawPaths.filter((q) => q.groupIdx === gIdx);
    let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity;
    for (const q of grpPaths) {
      const bb = pathBBox(q.d);
      if (!bb) continue;
      if (bb.minX < minX) minX = bb.minX; if (bb.maxX > maxX) maxX = bb.maxX;
      if (bb.minY < minY) minY = bb.minY; if (bb.maxY > maxY) maxY = bb.maxY;
    }
    if (isFinite(minX)) groupCenter.set(gIdx, [(minX + maxX) * 0.5, (minY + maxY) * 0.5]);
  }

  const maxGroup = rawPaths.reduce((mx, p) => Math.max(mx, p.groupIdx), 0);
  const layers = [];

  const emitPathLayer = (p, id, z, { faceBind = null, pivot = null, slot = null, slotVariant = null } = {}) => {
    const baseX = (-vbW * 0.5 + p.tx) * sc;
    const baseY = headOriginY + (-vbH * 0.52 + p.ty) * sc;
    const px = pivot ? pivot[0] : 0;
    const py = pivot ? pivot[1] : 0;
    const posX = baseX - px * (1 - sc);
    const posY = baseY - py * (1 - sc);
    layers.push({
      id,
      visibility: { from: 0, to: dur },
      bone_bind: "head",
      ...(faceBind ? { face_bind: faceBind } : {}),
      ...(slot ? { slot, slot_variant: slotVariant } : {}),
      vector_shape: {
        d: p.d,
        ...(p.fill ? { fill: p.fill } : {}),
        ...(p.stroke ? { stroke: p.stroke } : {}),
      },
      cel_shade: false,
      transform: {
        position: [Number(posX.toFixed(2)), Number(posY.toFixed(2))],
        scale: [Number(sc.toFixed(4)), Number(sc.toFixed(4))],
        rotation: 0,
        opacity: 1,
        z,
        ...(pivot ? { pivot: [Number(px.toFixed(1)), Number(py.toFixed(1))] } : {}),
      },
    });
  };

  rawPaths.forEach((p, idx) => {
    if (p.groupIdx === 1) {
      emitPathLayer(p, `pro_eye_${idx}`, 20 + idx, { faceBind: "eye_l", pivot: groupCenter.get(1) });
    } else if (p.groupIdx === 2) {
      emitPathLayer(p, `pro_brow_${idx}`, 20 + idx, { faceBind: "brow_l", pivot: groupCenter.get(2) });
    } else if (p.groupIdx === 3) {
      // Idle mouth slot (zero scale distortion!)
      emitPathLayer(p, `pro_mouth_idle_${idx}`, 32 + idx, { faceBind: "face_anchor", slot: "mouth", slotVariant: "idle" });
    } else if (p.groupIdx >= 4 && p.groupIdx === maxGroup) {
      emitPathLayer(p, `pro_hair_${idx}`, 40 + idx, { faceBind: "hair_front" });
    } else {
      emitPathLayer(p, `pro_head_${p.groupIdx}_${idx}`, 16 + idx);
    }
  });

  // Extract hand-drawn Viseme mouth slots ("speak" & "gasp") from companion SVGs!
  for (const [variantName, svgText] of [["speak", svgSpeak], ["gasp", svgGasp]]) {
    if (!svgText) continue;
    const { rawPaths: vPaths } = extractRawPaths(svgText);
    vPaths.filter((p) => p.groupIdx === 3).forEach((p, idx) => {
      emitPathLayer(p, `pro_mouth_${variantName}_${idx}`, 32 + idx, {
        faceBind: "face_anchor",
        slot: "mouth",
        slotVariant: variantName,
      });
    });
  }

  return layers;
}

function buildBodyWithIkAndPhysics(spec, dur = 10) {
  const body = spec.body || "gown";
  const P = {
    skin: hexRgba(spec.skinColor ? `#${spec.skinColor}` : "#FDE6D8"),
    primary: hexRgba(spec.primary || "#2D4F9B"),
    primaryDark: hexRgba(spec.primaryDark || "#1B3166"),
    secondary: hexRgba(spec.secondary || "#F6CA59"),
    secondaryDark: hexRgba(spec.secondaryDark || "#D79E28"),
    accent: hexRgba(spec.accent || "#D63646"),
    white: [250, 248, 244, 255],
    ink: [24, 24, 34, 235],
  };
  const ink = (w = 2.0) => ({ color: P.ink, width: w, ink: false });
  const L = [];
  let z = 0;
  const add = (id, bone, vs, extra = {}) => {
    L.push({
      id,
      visibility: { from: 0, to: dur },
      ...(bone ? { bone_bind: bone } : {}),
      vector_shape: vs,
      cel_shade: false,
      transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: z++, ...(extra.tf || {}) },
    });
  };

  // Ground shadow
  add("ground_shadow", "root", {
    d: "M -62,-4 C -62,-14 62,-14 62,-4 C 62,8 -62,8 -62,-4 Z",
    fill: radGrad(0, -4, 62, [16, 18, 28, 70], [16, 18, 28, 0]),
  });

  // Multi-Bone Physics Cape (`chain_skin`) for Queen & Prince!
  if (body === "regal_cloak" || body === "tunic") {
    const capeC = body === "regal_cloak" ? P.primaryDark : P.accent;
    add("cape_physics", "chest", {
      d: "M 0,0",
      chain_skin: {
        root: [0, -216],
        segments: 6,
        seg_len: body === "regal_cloak" ? 34 : 28,
        base_angle_deg: 90,
        wave_amp_deg: body === "regal_cloak" ? 7.5 : 10,
        wave_freq: 2.1,
        wave_phase_step: 0.65,
        stiffness: 0.9,
        widths: body === "regal_cloak" ? [44, 62, 84, 96] : [36, 48, 62, 66],
      },
      fill: linGrad(0, -216, 0, -10, capeC, shade(capeC, 0.72)),
      stroke: ink(2.0),
    });
  }

  // Lower body: gown skirt or legs+boots
  if (body === "gown" || body === "regal_cloak") {
    add("shoes", "hip", {
      d: "M -28,-10 C -34,2 -14,4 -10,-6 Z M 10,-6 C 14,4 34,2 28,-10 Z",
      fill: solid(P.accent), stroke: ink(1.8),
    });
    add("skirt", "hip", {
      d: body === "gown"
        ? "M -26,-168 C -56,-116 -76,-46 -84,-10 C -40,4 40,4 84,-10 C 76,-46 56,-116 26,-168 Z"
        : "M -24,-172 C -46,-114 -62,-44 -68,-8 C -30,4 30,4 68,-8 C 62,-44 46,-114 24,-172 Z",
      fill: linGrad(0, -170, 0, -6, P.secondary, P.secondaryDark),
      stroke: ink(2.1),
    });
    add("skirt_folds", "hip", {
      d: "M -14,-162 C -28,-112 -42,-48 -48,-6 L -32,-4 C -26,-48 -14,-110 -4,-162 Z M 14,-162 C 28,-112 42,-48 48,-6 L 32,-4 C 26,-48 14,-110 4,-162 Z",
      fill: solid([P.secondaryDark[0], P.secondaryDark[1], P.secondaryDark[2], 125]),
    });
  } else {
    add("leg_l", "leg_l", {
      d: "M -22,-126 L -6,-126 L -8,-18 L -24,-18 Z",
      fill: linGrad(-14, -126, -14, -18, P.secondary, P.secondaryDark), stroke: ink(2.0),
    });
    add("leg_r", "leg_r", {
      d: "M 6,-126 L 22,-126 L 24,-18 L 8,-18 Z",
      fill: linGrad(14, -126, 14, -18, P.secondary, P.secondaryDark), stroke: ink(2.0),
    });
    add("boot_l", "leg_l", {
      d: "M -26,-24 L -6,-24 L -4,-4 C -10,2 -28,2 -30,-6 Z",
      fill: solid(P.primaryDark), stroke: ink(1.9),
    });
    add("boot_r", "leg_r", {
      d: "M 6,-24 L 26,-24 L 30,-6 C 28,2 10,2 4,-4 Z",
      fill: solid(P.primaryDark), stroke: ink(1.9),
    });
  }

  // 2-Bone IK Articulated Arms (`ik_skin` with real elbow bend!)
  const armC = (body === "tunic" || body === "modern") ? P.primary : P.skin;
  const defaultLeftTarget = spec.armLeftTarget || {
    keyframes: [[0, [-44, -134]], [2.5, [-50, -144], "ease_in_out"], [5, [-44, -134], "ease_in_out"], [7.5, [-48, -142], "ease_in_out"], [10, [-44, -134]]],
  };
  const defaultRightTarget = spec.armRightTarget || {
    keyframes: [[0, [44, -134]], [2, [58, -158], "ease_in_out"], [4, [44, -134], "ease_in_out"], [7, [54, -152], "ease_in_out"], [10, [44, -134]]],
  };

  add("arm_l_ik", "chest", {
    d: "M 0,0",
    ik_skin: {
      root: [-28, -214],
      target: defaultLeftTarget,
      l1: 44,
      l2: 42,
      bend_dir: -1,
      width_root: 11,
      width_mid: 8.5,
      width_tip: 6.5,
      hand_color: P.skin,
      hand_radius: 8.5,
    },
    fill: solid(armC),
    stroke: ink(1.8),
  });
  add("arm_r_ik", "chest", {
    d: "M 0,0",
    ik_skin: {
      root: [28, -214],
      target: defaultRightTarget,
      l1: 44,
      l2: 42,
      bend_dir: 1,
      width_root: 11,
      width_mid: 8.5,
      width_tip: 6.5,
      hand_color: P.skin,
      hand_radius: 8.5,
    },
    fill: solid(armC),
    stroke: ink(1.8),
  });

  if (body === "gown") {
    add("sleeve_l", "chest", {
      d: "M -24,-226 C -46,-232 -56,-212 -48,-192 C -40,-182 -24,-186 -20,-202 Z",
      fill: linGrad(-52, -226, -22, -188, shade(P.primary, 1.18), P.primary), stroke: ink(2.0),
    });
    add("sleeve_l_slash", "chest", {
      d: "M -40,-216 C -44,-206 -40,-196 -34,-198 C -30,-204 -34,-212 -40,-216 Z",
      fill: solid(P.accent),
    });
    add("sleeve_r", "chest", {
      d: "M 24,-226 C 46,-232 56,-212 48,-192 C 40,-182 24,-186 20,-202 Z",
      fill: linGrad(52, -226, 22, -188, shade(P.primary, 1.18), P.primary), stroke: ink(2.0),
    });
    add("sleeve_r_slash", "chest", {
      d: "M 40,-216 C 44,-206 40,-196 34,-198 C 30,-204 34,-212 40,-216 Z",
      fill: solid(P.accent),
    });
  }

  const torsoD = (body === "gown" || body === "regal_cloak")
    ? "M -28,-226 C -14,-216 14,-216 28,-226 L 26,-168 C 12,-160 -12,-160 -26,-168 Z"
    : "M -32,-224 C -14,-216 14,-216 32,-224 L 28,-122 C 12,-116 -12,-116 -28,-122 Z";
  add("bodice", "chest", {
    d: torsoD, fill: linGrad(0, -226, 0, -135, P.primary, P.primaryDark), stroke: ink(2.1),
  });

  if (body === "tunic" || body === "regal_cloak") {
    add("belt", "chest", {
      d: body === "tunic" ? "M -30,-156 L 30,-156 L 29,-144 L -29,-144 Z" : "M -26,-174 L 26,-174 L 25,-164 L -25,-164 Z",
      fill: solid(P.accent), stroke: ink(1.5),
    });
  }
  if (body === "gown" || body === "regal_cloak") {
    add("collar", "neck", {
      d: "M -26,-226 C -42,-248 -32,-268 -12,-258 L -10,-230 Z M 26,-226 C 42,-248 32,-268 12,-258 L 10,-230 Z",
      fill: solid(P.white), stroke: ink(1.8),
    });
  }
  add("neck", "neck", {
    d: "M -12,-250 L 12,-250 L 14,-220 C 5,-214 -5,-214 -14,-220 Z",
    fill: linGrad(0, -250, 0, -218, shade(P.skin, 0.9), P.skin), stroke: ink(1.4),
  });
  return L;
}

async function fetchDiceBearVariant(spec, mouthVariant) {
  const style = spec.style || "adventurer";
  const qs = new URLSearchParams({
    seed: spec.seed || spec.id,
    skinColor: spec.skinColor || "fce4d6",
    hairColor: spec.hairColor || "181c28",
    hair: spec.hair || "long04",
    eyes: spec.eyes || "variant01",
    eyebrows: spec.eyebrows || "variant02",
    mouth: mouthVariant,
    featuresProbability: spec.features ? "100" : "0",
    ...(spec.features ? { features: spec.features } : {}),
  });
  const url = `https://api.dicebear.com/9.x/${style}/svg?${qs.toString()}`;
  const res = await fetch(url);
  if (!res.ok) throw new Error(`DiceBear fetch failed (${res.status}) for ${spec.id} (${mouthVariant})`);
  return await res.text();
}

export async function buildProCharacter(spec, { forceFetch = false } = {}) {
  const packFile = path.join(PACK_DIR, `${spec.id}.vfpack.json`);
  if (!forceFetch && fs.existsSync(packFile)) {
    const cached = JSON.parse(fs.readFileSync(packFile, "utf8"));
    if (cached && cached.symbol && cached.symbol.auto_lip_sync) {
      return cached.symbol;
    }
  }

  const mouths = spec.mouths || { idle: "variant02", speak: "variant01", gasp: "variant26" };
  const [svgIdle, svgSpeak, svgGasp] = await Promise.all([
    fetchDiceBearVariant(spec, mouths.idle),
    fetchDiceBearVariant(spec, mouths.speak),
    fetchDiceBearVariant(spec, mouths.gasp),
  ]);

  const dur = spec.duration || 10;
  const bodyLayers = spec.headOnly ? [] : buildBodyWithIkAndPhysics(spec, dur);
  const headLayers = buildHeadLayersFromSvgs(svgIdle, svgSpeak, svgGasp, {
    targetWidth: spec.headWidth || 162,
    headOriginY: spec.headOriginY ?? -286,
    dur,
  });

  if (spec.crown) {
    const cy = (spec.headOriginY ?? -286) - 50;
    headLayers.push({
      id: "royal_crown",
      visibility: { from: 0, to: dur },
      bone_bind: "head",
      face_bind: "hair_front",
      vector_shape: {
        d: `M -24,${cy} L -28,${cy - 28} L -10,${cy - 10} L 0,${cy - 36} L 10,${cy - 10} L 28,${cy - 28} L 24,${cy} Z`,
        fill: linGrad(0, cy - 36, 0, cy, [252, 224, 128, 255], [198, 146, 42, 255]),
        stroke: { color: [24, 24, 34, 235], width: 1.8, ink: false },
      },
      cel_shade: false,
      transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 60 },
    });
  }

  const yOff = Number(spec.yOffset || 0);
  const scaleAll = Number(spec.bodyScale || 1.0);
  const allLayers = [...bodyLayers, ...headLayers];
  if (yOff !== 0 || scaleAll !== 1.0) {
    for (const l of allLayers) {
      if (l.transform && Array.isArray(l.transform.position)) {
        l.transform.position = [
          Number((l.transform.position[0] * scaleAll).toFixed(2)),
          Number((l.transform.position[1] * scaleAll + yOff).toFixed(2)),
        ];
      }
      if (scaleAll !== 1.0 && l.transform && Array.isArray(l.transform.scale)) {
        l.transform.scale = [
          Number((l.transform.scale[0] * scaleAll).toFixed(4)),
          Number((l.transform.scale[1] * scaleAll).toFixed(4)),
        ];
      }
    }
  }

  const baseBones = [
    { id: "root", parent: null, x: 0, y: yOff, rot: 0, len: 18 },
    { id: "hip", parent: "root", x: 0, y: -126 * scaleAll, rot: 0, len: 24 },
    { id: "spine", parent: "hip", x: 0, y: -40 * scaleAll, rot: 0, len: 24 },
    { id: "chest", parent: "spine", x: 0, y: -40 * scaleAll, rot: 0, len: 24 },
    { id: "neck", parent: "chest", x: 0, y: -30 * scaleAll, rot: 0, len: 16 },
    { id: "head", parent: "neck", x: 0, y: -22 * scaleAll, rot: 0, len: 36 },
    { id: "arm_l", parent: "chest", x: -30 * scaleAll, y: -10 * scaleAll, rot: 0, len: 52 },
    { id: "arm_r", parent: "chest", x: 30 * scaleAll, y: -10 * scaleAll, rot: 0, len: 52 },
    { id: "leg_l", parent: "hip", x: -14 * scaleAll, y: 0, rot: 0, len: 64 },
    { id: "leg_r", parent: "hip", x: 14 * scaleAll, y: 0, rot: 0, len: 64 },
  ];

  const symbol = {
    id: spec.id,
    duration: dur,
    auto_lip_sync: true,
    ...(spec.lip_sync_speaker ? { lip_sync_speaker: spec.lip_sync_speaker } : {}),
    default_slots: { mouth: "idle" },
    skeleton: {
      standard: "vectorfilm.rig/v1",
      auto_breath: true,
      bones: baseBones,
    },
    default_rig_params: {
      head_yaw: 0,
      head_pitch: 0,
      eye_open_l: 1,
      eye_open_r: 1,
      brow_mood: spec.brow_mood ?? 0,
      mouth_open: 0,
      mouth_smile: 0,
      auto_blink: 1,
    },
    layers: allLayers,
  };

  // Cache offline .vfpack.json for zero-network future reuse
  fs.writeFileSync(packFile, JSON.stringify({
    schema: "vectorfilm.vfpack/v1",
    id: spec.id,
    source_style: `dicebear/${spec.style || "adventurer"}`,
    license: "CC BY 4.0 (Lisa Wischofsky / DiceBear)",
    symbol,
  }, null, 2), "utf8");

  return symbol;
}

const CAST_SPECS = {
  snow_white: {
    id: "pro_snow_white",
    seed: "SnowWhite",
    body: "gown",
    lip_sync_speaker: "mother",
    skinColor: "fce4d6",
    hairColor: "181c28",
    hair: "long04",
    eyes: "variant01",
    eyebrows: "variant02",
    mouths: { idle: "variant02", speak: "variant01", gasp: "variant26" },
    features: "blush",
    primary: "#2D4F9B", primaryDark: "#1B3166", secondary: "#F6CA59", secondaryDark: "#D79E28", accent: "#D63646",
    armRightTarget: { keyframes: [[0, [44, -138]], [1.5, [68, -192], "ease_in_out"], [3.0, [44, -138], "ease_in_out"], [10, [46, -142]]] },
  },
  queen: {
    id: "pro_queen",
    seed: "EvilQueen",
    body: "regal_cloak",
    crown: true,
    lip_sync_speaker: "queen",
    skinColor: "f9e2d8",
    hairColor: "141220",
    hair: "long12",
    eyes: "variant12",
    eyebrows: "variant09",
    mouths: { idle: "variant16", speak: "variant14", gasp: "variant28" },
    brow_mood: -0.4,
    primary: "#3E1E5C", primaryDark: "#201032", secondary: "#2C1844", secondaryDark: "#160B24", accent: "#C99A2E",
  },
  prince: {
    id: "pro_prince",
    seed: "RoyalPrince",
    body: "tunic",
    lip_sync_speaker: "prince",
    skinColor: "f5d6c3",
    hairColor: "563826",
    hair: "short04",
    eyes: "variant02",
    eyebrows: "variant05",
    mouths: { idle: "variant02", speak: "variant01", gasp: "variant26" },
    primary: "#294678", primaryDark: "#182A4D", secondary: "#4E5972", secondaryDark: "#2F374B", accent: "#C83844",
    armLeftTarget: { keyframes: [[0, [-44, -138]], [4, [-44, -138]], [5.5, [-66, -186], "ease_in_out"], [7, [-44, -138], "ease_in_out"]] },
  },
  creator: {
    id: "pro_creator",
    seed: "ModernHost",
    body: "modern",
    skinColor: "fbe0cf",
    hairColor: "6e3a28",
    hair: "long16",
    eyes: "variant05",
    eyebrows: "variant01",
    mouths: { idle: "variant02", speak: "variant22", gasp: "variant26" },
    features: "blush",
    primary: "#D95B3A", primaryDark: "#A63F24", secondary: "#2B3446", secondaryDark: "#1B212E", accent: "#F2C14E",
    armRightTarget: { keyframes: [[0, [44, -138]], [6, [44, -138]], [7.2, [68, -190], "ease_in_out"], [8.6, [44, -138], "ease_in_out"]] },
  },
};

if (process.argv.includes("--showcase")) {
  const outIdx = process.argv.indexOf("--showcase");
  const outPath = path.resolve(process.argv[outIdx + 1] || "examples/pro-vector-cast-showcase.json");
  const forceFetch = process.argv.includes("--force");

  const symbols = [];
  for (const key of ["snow_white", "queen", "prince", "creator"]) {
    console.log(`[vf-import-dicebear] Building pro character (Viseme + IK + Physics): ${key}...`);
    symbols.push(await buildProCharacter(CAST_SPECS[key], { forceFetch }));
  }

  const proj = {
    schema: "vectorfilm.scene/v0",
    project: "pro-vector-cast-showcase",
    duration: 10,
    canvas: { width: 1280, height: 720, background: [246, 242, 234, 255] },
    assets: [],
    audio: [
      {
        id: "bgm_score",
        label: "交响配乐",
        kind: "bgm",
        source: "audio/snow-white-20shot-cinema/bgm_score.mp3",
        start: 0,
        duration: 10,
        volume: 0.34,
        fade_in: 0.8,
        fade_out: 1.4,
      },
    ],
    style_profile: { stroke_scale: 1, force_ink: false, default_cel_shade: false, grain: 0, bloom: 0 },
    symbols,
    shots: [
      {
        id: "s01_pro_cast",
        start: 0,
        duration: 10,
        camera: { position: [0, 0], zoom: 1.0 },
        layers: [
          {
            id: "bg_grad",
            visibility: { from: 0, to: 10 },
            vector_shape: {
              d: "M 0,0 L 1280,0 L 1280,720 L 0,720 Z",
              fill: linGrad(640, 0, 640, 720, [250, 246, 238, 255], [234, 226, 212, 255]),
            },
            transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: -20 },
          },
          {
            id: "floor_band",
            visibility: { from: 0, to: 10 },
            vector_shape: {
              d: "M 0,550 L 1280,550 L 1280,720 L 0,720 Z",
              fill: solid([224, 215, 200, 255]),
            },
            transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: -10 },
          },
          {
            id: "title_lbl",
            visibility: { from: 0, to: 10 },
            screen_space: true,
            text: { content: "专业纯矢量角色库 v2：手绘多口型 Viseme + 2-Bone IK 屈肘 + 披风物理链 + 离线 .vfpack", font_size: 20, color: [38, 36, 44, 255], align: "center" },
            transform: { position: [640, 44], scale: [1, 1], rotation: 0, opacity: 1, z: 50 },
          },
          {
            id: "actor_sw",
            visibility: { from: 0, to: 10 },
            symbol_instance: {
              symbol: "pro_snow_white",
              auto_lip_sync: true,
              rig_params: {
                head_yaw: { keyframes: [[0, -0.3], [3, 0.35, "ease_in_out"], [7, -0.25, "ease_in_out"], [10, 0.15]] },
                mouth_open: { keyframes: [[0.4, 0], [0.9, 0.35], [1.4, 0.65], [1.9, 0.25], [2.4, 0.6], [2.9, 0]] },
              },
            },
            transform: { position: [220, 615], scale: [1.22, 1.22], rotation: 0, opacity: 1, z: 10 },
          },
          {
            id: "actor_queen",
            visibility: { from: 0, to: 10 },
            symbol_instance: {
              symbol: "pro_queen",
              auto_lip_sync: true,
              rig_params: {
                head_yaw: { keyframes: [[0, 0.25], [4, -0.35, "ease_in_out"], [8, 0.25, "ease_in_out"], [10, 0]] },
                brow_mood: { keyframes: [[0, -0.2], [4, -0.8, "ease_in_out"], [8, -0.3, "ease_in_out"]] },
                mouth_open: { keyframes: [[3.2, 0], [3.6, 0.4], [4.1, 0.7], [4.6, 0.3], [5.1, 0.65], [5.6, 0]] },
              },
            },
            transform: { position: [500, 615], scale: [1.24, 1.24], rotation: 0, opacity: 1, z: 10 },
          },
          {
            id: "actor_prince",
            visibility: { from: 0, to: 10 },
            symbol_instance: {
              symbol: "pro_prince",
              auto_lip_sync: true,
              rig_params: {
                head_yaw: { keyframes: [[0, -0.2], [3.5, 0.35, "ease_in_out"], [7.5, -0.25, "ease_in_out"], [10, 0.1]] },
              },
            },
            transform: { position: [780, 615], scale: [1.24, 1.24], rotation: 0, opacity: 1, z: 10 },
          },
          {
            id: "actor_creator",
            visibility: { from: 0, to: 10 },
            symbol_instance: {
              symbol: "pro_creator",
              auto_lip_sync: true,
              rig_params: {
                head_yaw: { keyframes: [[0, 0.3], [3, -0.3, "ease_in_out"], [6.5, 0.35, "ease_in_out"], [10, 0]] },
                mouth_open: { keyframes: [[6.2, 0], [6.6, 0.35], [7.1, 0.7], [7.6, 0.25], [8.1, 0.6], [8.7, 0]] },
              },
            },
            transform: { position: [1060, 615], scale: [1.22, 1.22], rotation: 0, opacity: 1, z: 10 },
          },
        ],
      },
    ],
  };

  fs.writeFileSync(outPath, JSON.stringify(proj, null, 2), "utf8");
  console.log(`[vf-import-dicebear] Showcase written -> ${outPath} (offline packs in ${PACK_DIR})`);
}

// Upgrade ALL 7 character symbols in Snow White 20-shot cinema featurette with exact ground-line alignment & rich per-shot expressions!
if (process.argv.includes("--upgrade-snow-white")) {
  const idx = process.argv.indexOf("--upgrade-snow-white");
  const swPath = path.resolve(process.argv[idx + 1] || "examples/snow-white-20shot-cinema.json");
  const swProj = JSON.parse(fs.readFileSync(swPath, "utf8"));
  const forceFetch = process.argv.includes("--force");

  const [swSym, swRunSym, qSym, qCuSym, prSym, dwSym, wtSym] = await Promise.all([
    buildProCharacter({ ...CAST_SPECS.snow_white, id: "snow_white_hero", duration: 6, yOffset: 215 }, { forceFetch }),
    buildProCharacter({ ...CAST_SPECS.snow_white, id: "snow_white_runner", duration: 4, yOffset: 145, bodyScale: 0.88 }, { forceFetch }),
    buildProCharacter({ ...CAST_SPECS.queen, id: "evil_queen_royal", duration: 6, yOffset: 215 }, { forceFetch }),
    buildProCharacter({ ...CAST_SPECS.queen, id: "evil_queen_closeup", duration: 6, headWidth: 230, headOriginY: -40, headOnly: true }, { forceFetch }),
    buildProCharacter({ ...CAST_SPECS.prince, id: "prince_hero", duration: 6, yOffset: 125 }, { forceFetch }),
    buildProCharacter({
      id: "dwarf_friend", seed: "DwarfFriend", body: "tunic", duration: 6, yOffset: 145, bodyScale: 0.72,
      skinColor: "f3cfb6", hairColor: "9a5832", hair: "short12", eyes: "variant03", eyebrows: "variant04",
      mouths: { idle: "variant02", speak: "variant01", gasp: "variant26" },
      primary: "#3D6B4F", primaryDark: "#244432", secondary: "#6E4A2E", secondaryDark: "#462E1B", accent: "#C98B2B",
    }, { forceFetch }),
    buildProCharacter({
      id: "witch_peddler", seed: "OldPeddler", body: "regal_cloak", duration: 6, yOffset: 155,
      skinColor: "d9c4b0", hairColor: "6e6e78", hair: "long09", eyes: "variant14", eyebrows: "variant10",
      mouths: { idle: "variant16", speak: "variant14", gasp: "variant28" },
      brow_mood: -0.6,
      primary: "#38343E", primaryDark: "#1E1C24", secondary: "#2C2832", secondaryDark: "#18161E", accent: "#7A3A2E",
    }, { forceFetch }),
  ]);

  const replacements = new Map([
    ["snow_white_hero", swSym],
    ["snow_white_runner", swRunSym],
    ["evil_queen_royal", qSym],
    ["evil_queen_closeup", qCuSym],
    ["prince_hero", prSym],
    ["dwarf_friend", dwSym],
    ["witch_peddler", wtSym],
  ]);

  swProj.symbols = (swProj.symbols || []).map((s) => replacements.get(s.id) || s);

  // Wire rich per-shot facial expressions & Lip-Sync on all 20 shots
  for (const shot of swProj.shots || []) {
    const sid = (shot.id || "").toLowerCase();
    for (const l of [...(shot.layers || []), ...(shot.extra_layers || [])]) {
      if (!l.symbol_instance) continue;
      const symId = l.symbol_instance.symbol || "";
      l.symbol_instance.auto_lip_sync = true;
      l.symbol_instance.rig_params = l.symbol_instance.rig_params || {};
      const rp = l.symbol_instance.rig_params;
      if (symId === "evil_queen_closeup" || symId === "evil_queen_royal") {
        l.symbol_instance.lip_sync_speaker = "queen";
        if (sid.includes("shock")) { rp.brow_mood = -0.95; rp.mouth_open = 0.72; }
        else if (sid.includes("order")) { rp.brow_mood = -0.85; }
        else if (sid.includes("asks")) { rp.brow_mood = -0.25; rp.head_yaw = { keyframes: [[0, -0.2], [2, 0.3, "ease_in_out"], [3.5, 0]] }; }
      } else if (symId === "snow_white_hero") {
        if (sid.includes("sleep") || sid.includes("coffin")) {
          rp.eye_open = 0.06; rp.auto_blink = 0; rp.mouth_open = 0;
        } else if (sid.includes("awakening")) {
          rp.auto_blink = 0;
          rp.eye_open = { keyframes: [[0, 0.06], [1.6, 0.08], [3.2, 1.0, "ease_out"]] };
          rp.head_yaw = { keyframes: [[0, 0], [3.5, 0.25, "ease_out"]] };
        } else if (sid.includes("fear") || sid.includes("forest")) {
          rp.brow_mood = 0.7; rp.head_yaw = { keyframes: [[0, -0.4], [1.2, 0.4, "ease_in_out"], [2.4, -0.3]] };
        } else if (sid.includes("dawn") || sid.includes("cottage_warm")) {
          rp.brow_mood = 0.2; rp.head_yaw = { keyframes: [[0, -0.2], [2.5, 0.25, "ease_in_out"], [4.5, 0]] };
        }
      }
    }
  }

  fs.writeFileSync(swPath, JSON.stringify(swProj, null, 2), "utf8");
  console.log(`[vf-import-dicebear] Upgraded ALL ${replacements.size} cast symbols in ${path.basename(swPath)} with exact ground alignment, IK hands, and per-shot expressions!`);
}
