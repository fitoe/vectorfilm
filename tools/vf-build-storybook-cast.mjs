#!/usr/bin/env node
/**
 * VectorFilm Storybook Cast Builder (Framework v1 Compliant)
 *
 * Builds 7 unified 100% pure-vector `.vfpack.json` character packs strictly
 * adhering to Framework v1:
 *   - Anchor: `bottom_center` (feet strictly at y=0 for zero-float `ground: true`)
 *   - 3-Slot Actor Contract:
 *       * `pose`:       stand | gesture | walk | sleep  (clean coordinated arms + natural hands, zero sausage IK!)
 *       * `expression`: neutral | happy | angry | fear | sleep (5 distinct hand-drawn DiceBear eye+brow expressions!)
 *       * `mouth`:      idle | speak | gasp (3 hand-drawn Viseme mouths driven by 15fps voice Lip-Sync!)
 *   - Full Standard Rig v1 skeleton for subtle breathing & rigid head sway.
 *
 * Usage:
 *   node tools/vf-build-storybook-cast.mjs [--force]
 */

import fs from "node:fs";
import path from "node:path";

const OUT_DIR = path.resolve("packs/storybook-cast");
fs.mkdirSync(OUT_DIR, { recursive: true });
const force = process.argv.includes("--force");

function hexRgba(hex, a = 255) {
  if (!hex || hex === "none" || hex === "transparent") return null;
  const h = hex.trim();
  const m6 = h.match(/^#([0-9a-f]{6})$/i);
  if (m6) { const n = parseInt(m6[1], 16); return [(n >> 16) & 255, (n >> 8) & 255, n & 255, Math.round(a)]; }
  const m3 = h.match(/^#([0-9a-f]{3})$/i);
  if (m3) { const [r, g, b] = m3[1].split("").map((c) => parseInt(c + c, 16)); return [r, g, b, Math.round(a)]; }
  return null;
}
function shade(c, f) { return [Math.max(0, Math.min(255, Math.round(c[0] * f))), Math.max(0, Math.min(255, Math.round(c[1] * f))), Math.max(0, Math.min(255, Math.round(c[2] * f))), c[3] ?? 255]; }
function solid(c) { return { kind: "solid", color: c }; }
function linGrad(x0, y0, x1, y1, c0, c1) { return { kind: "linear_gradient", start: [x0, y0], end: [x1, y1], color_start: c0, color_end: c1 }; }
function radGrad(cx, cy, r, c0, c1) { return { kind: "radial_gradient", center: [cx, cy], radius: r, color_inner: c0, color_outer: c1 }; }

function parseAttrs(s) {
  const out = {};
  const re = /([a-zA-Z_:][\w:.-]*)\s*=\s*"([^"]*)"/g;
  let m; while ((m = re.exec(s))) out[m[1]] = m[2];
  return out;
}
function parseTranslate(tf) {
  if (!tf) return [0, 0];
  const m = tf.match(/translate\(\s*([-\d.]+)(?:[\s,]+([-\d.]+))?\s*\)/i);
  return m ? [parseFloat(m[1]) || 0, parseFloat(m[2]) || 0] : [0, 0];
}

function extractRawPaths(svgText) {
  const vbM = svgText.match(/viewBox\s*=\s*"([^"]+)"/i);
  const vb = vbM ? vbM[1].trim().split(/[\s,]+/).map(Number) : [0, 0, 762, 762];
  const vbW = vb[2] || 762, vbH = vb[3] || 762;
  const clean = svgText.replace(/<metadata[\s\S]*?<\/metadata>/gi, "").replace(/<mask[\s\S]*?<\/mask>/gi, "");
  const tokenRe = /<(\/?)(g|path)\b([^>]*?)(\/?)>/gi;
  const stack = [{ tx: 0, ty: 0, fill: null, groupIdx: 0 }];
  let topGroupCounter = 0;
  const rawPaths = [];
  let m;
  while ((m = tokenRe.exec(clean))) {
    const isClose = m[1] === "/", tag = m[2].toLowerCase(), attrs = parseAttrs(m[3]), selfClose = m[4] === "/";
    if (tag === "g") {
      if (isClose) { if (stack.length > 1) stack.pop(); }
      else {
        const top = stack[stack.length - 1];
        const [dx, dy] = parseTranslate(attrs.transform);
        let gIdx = top.groupIdx;
        if (stack.length === 2) { topGroupCounter++; gIdx = topGroupCounter; }
        if (!selfClose) stack.push({ tx: top.tx + dx, ty: top.ty + dy, fill: attrs.fill || top.fill, groupIdx: gIdx });
      }
    } else if (tag === "path" && !isClose && attrs.d) {
      const top = stack[stack.length - 1];
      const fillStr = attrs.fill || top.fill;
      const fillOp = attrs["fill-opacity"] !== undefined ? parseFloat(attrs["fill-opacity"]) : 1;
      const fillCol = hexRgba(fillStr, fillOp * 255);
      const strokeCol = hexRgba(attrs.stroke, (attrs["stroke-opacity"] !== undefined ? parseFloat(attrs["stroke-opacity"]) : 1) * 255);
      if (!fillCol && !strokeCol) continue;
      rawPaths.push({
        d: attrs.d, tx: top.tx, ty: top.ty, groupIdx: top.groupIdx,
        fill: fillCol ? solid(fillCol) : null,
        stroke: strokeCol ? { color: strokeCol, width: parseFloat(attrs["stroke-width"] || "2"), ink: false } : null,
      });
    }
  }
  return { vbW, vbH, rawPaths };
}

async function fetchAdventurer(spec, { eyes, eyebrows, mouth, features = null }) {
  const qs = new URLSearchParams({
    seed: spec.seed || spec.id,
    skinColor: spec.skinColor || "fce4d6",
    hairColor: spec.hairColor || "181c28",
    hair: spec.hair || "long04",
    eyes,
    eyebrows,
    mouth,
    featuresProbability: features ? "100" : "0",
    ...(features ? { features } : {}),
  });
  const res = await fetch(`https://api.dicebear.com/9.x/adventurer/svg?${qs.toString()}`);
  if (!res.ok) throw new Error(`DiceBear HTTP ${res.status} for ${spec.id}`);
  return await res.text();
}

// 5 unmistakable hand-drawn facial expression presets (eyes + brows)
const EXPRESSION_MAP = {
  neutral: { eyes: "variant01", eyebrows: "variant02" },
  happy:   { eyes: "variant05", eyebrows: "variant01" },
  angry:   { eyes: "variant12", eyebrows: "variant09" },
  fear:    { eyes: "variant19", eyebrows: "variant13" },
  sleep:   { eyes: "variant10", eyebrows: "variant06" },
};

function buildPoseBodyLayers(spec) {
  const body = spec.body || "gown";
  const P = {
    skin: hexRgba(`#${spec.skinColor || "fce4d6"}`),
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
      ...(bone ? { bone_bind: bone } : {}),
      ...(extra.slot ? { slot: extra.slot, slot_variant: extra.slot_variant } : {}),
      vector_shape: vs,
      cel_shade: false,
      transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: extra.z ?? z++ },
    });
  };

  // Ground shadow strictly at y=0 (Anchor: bottom_center!)
  add("ground_shadow", "root", {
    d: "M -62,-3 C -62,-13 62,-13 62,-3 C 62,7 -62,7 -62,-3 Z",
    fill: radGrad(0, -3, 62, [16, 18, 28, 74], [16, 18, 28, 0]),
  });

  // Optional soft physics cape (behind body)
  if (body === "regal_cloak" || body === "tunic") {
    const capeC = body === "regal_cloak" ? P.primaryDark : P.accent;
    add("cape_chain", "chest", {
      d: "M 0,0",
      chain_skin: {
        root: [0, -214], segments: 5, seg_len: body === "regal_cloak" ? 38 : 30,
        base_angle_deg: 90, wave_amp_deg: 6.5, wave_freq: 1.9, wave_phase_step: 0.65, stiffness: 0.92,
        widths: body === "regal_cloak" ? [42, 60, 82, 92] : [36, 48, 60, 64],
      },
      fill: linGrad(0, -214, 0, -10, capeC, shade(capeC, 0.72)),
      stroke: ink(2.0),
    });
  }

  // Lower body (feet touch y=0!)
  if (body === "gown" || body === "regal_cloak") {
    add("shoes", "hip", {
      d: "M -26,-10 C -32,0 -14,2 -10,-6 Z M 10,-6 C 14,2 32,0 26,-10 Z",
      fill: solid(P.accent), stroke: ink(1.8),
    });
    add("skirt", "hip", {
      d: body === "gown"
        ? "M -26,-168 C -56,-116 -76,-46 -82,-8 C -40,4 40,4 82,-8 C 76,-46 56,-116 26,-168 Z"
        : "M -24,-172 C -46,-114 -62,-44 -68,-6 C -30,4 30,4 68,-6 C 62,-44 46,-114 24,-172 Z",
      fill: linGrad(0, -170, 0, -6, P.secondary, P.secondaryDark), stroke: ink(2.1),
    });
    add("skirt_folds", "hip", {
      d: "M -14,-162 C -28,-112 -42,-48 -46,-4 L -32,-2 C -26,-48 -14,-110 -4,-162 Z M 14,-162 C 28,-112 42,-48 46,-4 L 32,-2 C 26,-48 14,-110 4,-162 Z",
      fill: solid([P.secondaryDark[0], P.secondaryDark[1], P.secondaryDark[2], 125]),
    });
  } else {
    add("leg_l", "leg_l", { d: "M -22,-124 L -6,-124 L -8,-16 L -24,-16 Z", fill: linGrad(-14, -124, -14, -16, P.secondary, P.secondaryDark), stroke: ink(2.0) });
    add("leg_r", "leg_r", { d: "M 6,-124 L 22,-124 L 24,-16 L 8,-16 Z", fill: linGrad(14, -124, 14, -16, P.secondary, P.secondaryDark), stroke: ink(2.0) });
    add("boot_l", "leg_l", { d: "M -26,-22 L -6,-22 L -4,-2 C -10,2 -28,2 -30,-4 Z", fill: solid(P.primaryDark), stroke: ink(1.9) });
    add("boot_r", "leg_r", { d: "M 6,-22 L 26,-22 L 30,-4 C 28,2 10,2 4,-2 Z", fill: solid(P.primaryDark), stroke: ink(1.9) });
  }

  // ── CLEAN POSE SLOTS (`stand` | `gesture` | `walk` | `hold`) — Natural arms & hands, ZERO ugly tube IK! ──
  const sleeveC = (body === "tunic" || body === "modern" || body === "regal_cloak") ? P.primary : P.skin;
  const poseDefs = {
    stand: {
      armL: "M -32,-214 C -44,-184 -46,-152 -38,-126 C -34,-120 -26,-122 -28,-132 C -32,-152 -30,-180 -22,-206 Z",
      handL: "M -39,-126 C -44,-116 -32,-111 -27,-120 C -25,-126 -35,-131 -39,-126 Z",
      armR: "M 32,-214 C 44,-184 46,-152 38,-126 C 34,-120 26,-122 28,-132 C 32,-152 30,-180 22,-206 Z",
      handR: "M 39,-126 C 44,-116 32,-111 27,-120 C 25,-126 35,-131 39,-126 Z",
    },
    gesture: {
      armL: "M -32,-214 C -46,-184 -44,-154 -34,-130 C -30,-124 -22,-128 -25,-136 C -31,-156 -32,-182 -22,-206 Z",
      handL: "M -35,-130 C -40,-120 -28,-115 -23,-124 C -21,-130 -31,-135 -35,-130 Z",
      armR: "M 30,-212 C 48,-192 64,-176 74,-188 C 78,-194 70,-202 64,-196 C 56,-188 44,-200 24,-218 Z",
      handR: "M 74,-194 C 82,-200 88,-190 80,-182 C 74,-178 68,-188 74,-194 Z",
    },
    walk: {
      armL: "M -32,-214 C -50,-188 -58,-160 -52,-136 C -48,-130 -40,-134 -42,-142 C -46,-162 -38,-186 -22,-208 Z",
      handL: "M -53,-136 C -58,-126 -46,-122 -41,-130 C -39,-136 -49,-140 -53,-136 Z",
      armR: "M 32,-214 C 48,-188 56,-164 46,-142 C 42,-136 34,-140 37,-148 C 44,-166 36,-186 22,-208 Z",
      handR: "M 47,-142 C 52,-132 40,-128 35,-136 C 33,-142 43,-146 47,-142 Z",
    },
    hold: {
      armL: "M -32,-214 C -44,-184 -36,-158 -16,-152 C -10,-150 -8,-160 -14,-162 C -28,-166 -32,-186 -22,-208 Z",
      handL: "M -14,-158 C -6,-162 -2,-152 -10,-148 C -16,-146 -20,-154 -14,-158 Z",
      armR: "M 32,-214 C 44,-184 36,-158 16,-152 C 10,-150 8,-160 14,-162 C 28,-166 32,-186 22,-208 Z",
      handR: "M 14,-158 C 6,-162 2,-152 10,-148 C 16,-146 20,-154 14,-158 Z",
    },
  };

  for (const [poseName, pd] of Object.entries(poseDefs)) {
    const pz = 8;
    add(`arm_l_${poseName}`, "chest", { d: pd.armL, fill: solid(sleeveC), stroke: ink(1.8) }, { slot: "pose", slot_variant: poseName, z: pz });
    add(`hand_l_${poseName}`, "chest", { d: pd.handL, fill: solid(P.skin), stroke: ink(1.4) }, { slot: "pose", slot_variant: poseName, z: pz + 1 });
    add(`arm_r_${poseName}`, "chest", { d: pd.armR, fill: solid(sleeveC), stroke: ink(1.8) }, { slot: "pose", slot_variant: poseName, z: pz });
    add(`hand_r_${poseName}`, "chest", { d: pd.handR, fill: solid(P.skin), stroke: ink(1.4) }, { slot: "pose", slot_variant: poseName, z: pz + 1 });
  }
  z = 11;

  if (body === "gown") {
    add("sleeve_l", "chest", { d: "M -24,-226 C -46,-232 -56,-212 -48,-192 C -40,-182 -24,-186 -20,-202 Z", fill: linGrad(-52, -226, -22, -188, shade(P.primary, 1.18), P.primary), stroke: ink(2.0) });
    add("sleeve_l_slash", "chest", { d: "M -40,-216 C -44,-206 -40,-196 -34,-198 C -30,-204 -34,-212 -40,-216 Z", fill: solid(P.accent) });
    add("sleeve_r", "chest", { d: "M 24,-226 C 46,-232 56,-212 48,-192 C 40,-182 24,-186 20,-202 Z", fill: linGrad(52, -226, 22, -188, shade(P.primary, 1.18), P.primary), stroke: ink(2.0) });
    add("sleeve_r_slash", "chest", { d: "M 40,-216 C 44,-206 40,-196 34,-198 C 30,-204 34,-212 40,-216 Z", fill: solid(P.accent) });
  }

  const torsoD = (body === "gown" || body === "regal_cloak")
    ? "M -28,-226 C -14,-216 14,-216 28,-226 L 26,-168 C 12,-160 -12,-160 -26,-168 Z"
    : "M -32,-224 C -14,-216 14,-216 32,-224 L 28,-122 C 12,-116 -12,-116 -28,-122 Z";
  add("bodice", "chest", { d: torsoD, fill: linGrad(0, -226, 0, -135, P.primary, P.primaryDark), stroke: ink(2.1) });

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

async function buildStorybookPack(spec) {
  const packPath = path.join(OUT_DIR, `${spec.id}.vfpack.json`);
  if (!force && fs.existsSync(packPath)) {
    console.log(`[cast] Cached: ${spec.id}.vfpack.json`);
    return;
  }

  console.log(`[cast] Building 3-Slot pack (4 poses × 5 expressions × 3 mouths): ${spec.id}...`);
  const mouths = spec.mouths || { idle: "variant02", speak: "variant01", gasp: "variant26" };

  // Fetch base neutral + 4 extra expressions + 2 extra mouths
  const [svgNeutral, svgHappy, svgAngry, svgFear, svgSleep, svgSpeak, svgGasp] = await Promise.all([
    fetchAdventurer(spec, { ...EXPRESSION_MAP.neutral, mouth: mouths.idle, features: spec.features }),
    fetchAdventurer(spec, { ...EXPRESSION_MAP.happy, mouth: mouths.idle, features: "blush" }),
    fetchAdventurer(spec, { ...EXPRESSION_MAP.angry, mouth: mouths.idle }),
    fetchAdventurer(spec, { ...EXPRESSION_MAP.fear, mouth: mouths.idle }),
    fetchAdventurer(spec, { ...EXPRESSION_MAP.sleep, mouth: mouths.idle }),
    fetchAdventurer(spec, { ...EXPRESSION_MAP.neutral, mouth: mouths.speak }),
    fetchAdventurer(spec, { ...EXPRESSION_MAP.neutral, mouth: mouths.gasp }),
  ]);

  const { vbW, vbH, rawPaths: basePaths } = extractRawPaths(svgNeutral);
  const targetWidth = spec.headWidth || 164;
  const headOriginY = spec.headOriginY ?? -288;
  const sc = targetWidth / vbW;
  const maxGroup = basePaths.reduce((mx, p) => Math.max(mx, p.groupIdx), 0);

  const headLayers = [];
  const emitHead = (p, id, z, extra = {}) => {
    const posX = (-vbW * 0.5 + p.tx) * sc;
    const posY = headOriginY + (-vbH * 0.52 + p.ty) * sc;
    headLayers.push({
      id,
      bone_bind: "head",
      ...(extra.faceBind ? { face_bind: extra.faceBind } : {}),
      ...(extra.slot ? { slot: extra.slot, slot_variant: extra.slot_variant } : {}),
      vector_shape: { d: p.d, ...(p.fill ? { fill: p.fill } : {}), ...(p.stroke ? { stroke: p.stroke } : {}) },
      cel_shade: false,
      transform: { position: [Number(posX.toFixed(2)), Number(posY.toFixed(2))], scale: [Number(sc.toFixed(4)), Number(sc.toFixed(4))], rotation: 0, opacity: 1, z },
    });
  };

  // Base head (group 0) & hair (maxGroup)
  basePaths.forEach((p, idx) => {
    if (p.groupIdx === 0) emitHead(p, `head_base_${idx}`, 18 + idx);
    else if (p.groupIdx >= 4 && p.groupIdx === maxGroup) emitHead(p, `hair_${idx}`, 45 + idx, { faceBind: "hair_front" });
  });

  // 5 discrete hand-drawn Expression Slots (eyes + eyebrows + happy blush!)
  const exprSvgs = [["neutral", svgNeutral], ["happy", svgHappy], ["angry", svgAngry], ["fear", svgFear], ["sleep", svgSleep]];
  for (const [exprName, svgTxt] of exprSvgs) {
    const { rawPaths } = extractRawPaths(svgTxt);
    const eMax = rawPaths.reduce((mx, p) => Math.max(mx, p.groupIdx), 0);
    rawPaths.forEach((p, idx) => {
      if (p.groupIdx === 1 || p.groupIdx === 2 || (exprName === "happy" && p.groupIdx === 4 && p.groupIdx < eMax)) {
        emitHead(p, `expr_${exprName}_${p.groupIdx}_${idx}`, 26 + idx, { slot: "expression", slot_variant: exprName });
      }
    });
  }

  // 3 discrete hand-drawn Viseme Mouth Slots (idle / speak / gasp)
  const mouthSvgs = [["idle", svgNeutral], ["speak", svgSpeak], ["gasp", svgGasp]];
  for (const [mName, svgTxt] of mouthSvgs) {
    const { rawPaths } = extractRawPaths(svgTxt);
    rawPaths.filter((p) => p.groupIdx === 3).forEach((p, idx) => {
      emitHead(p, `mouth_${mName}_${idx}`, 36 + idx, { slot: "mouth", slot_variant: mName });
    });
  }

  if (spec.crown) {
    headLayers.push({
      id: "royal_crown",
      bone_bind: "head",
      face_bind: "hair_front",
      vector_shape: {
        d: "M -24,-338 L -28,-366 L -10,-348 L 0,-374 L 10,-348 L 28,-366 L 24,-338 Z",
        fill: linGrad(0, -374, 0, -338, [252, 224, 128, 255], [198, 146, 42, 255]),
        stroke: { color: [24, 24, 34, 235], width: 1.8, ink: false },
      },
      cel_shade: false,
      transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 60 },
    });
  }

  const bodyLayers = buildPoseBodyLayers(spec);
  const symbol = {
    id: spec.id,
    duration: 6,
    auto_lip_sync: true,
    ...(spec.speaker ? { lip_sync_speaker: spec.speaker } : {}),
    default_slots: { pose: "stand", expression: spec.defaultExpr || "neutral", mouth: "idle" },
    skeleton: {
      standard: "vectorfilm.rig/v1",
      auto_breath: true,
      bones: [
        { id: "root", parent: null, x: 0, y: 0, rot: 0, len: 18 },
        { id: "hip", parent: "root", x: 0, y: -126, rot: 0, len: 24 },
        { id: "spine", parent: "hip", x: 0, y: -40, rot: 0, len: 24 },
        { id: "chest", parent: "spine", x: 0, y: -40, rot: 0, len: 24 },
        { id: "neck", parent: "chest", x: 0, y: -30, rot: 0, len: 16 },
        { id: "head", parent: "neck", x: 0, y: -22, rot: 0, len: 36 },
        { id: "leg_l", parent: "hip", x: -14, y: 0, rot: 0, len: 64 },
        { id: "leg_r", parent: "hip", x: 14, y: 0, rot: 0, len: 64 },
      ],
    },
    default_rig_params: { head_yaw: 0, head_pitch: 0, mouth_open: 0, auto_blink: 0 },
    layers: [...bodyLayers, ...headLayers],
  };

  fs.writeFileSync(packPath, JSON.stringify({
    schema: "vectorfilm.vfpack/v1",
    id: spec.id,
    name: spec.name,
    anchor: "bottom_center",
    rig_standard: "vectorfilm.rig/v1",
    slot_contract: {
      pose: ["stand", "gesture", "walk", "hold"],
      expression: ["neutral", "happy", "angry", "fear", "sleep"],
      mouth: ["idle", "speak", "gasp"],
    },
    symbol,
  }, null, 2), "utf8");
}

const CAST = [
  { id: "mother_queen", name: "生母王后", speaker: "mother", body: "gown", crown: true, skinColor: "fce4d6", hairColor: "3a2620", hair: "long06", features: "blush", primary: "#6D3B5E", primaryDark: "#432139", secondary: "#EAD7C3", secondaryDark: "#C5AE96", accent: "#C93B4B" },
  { id: "snow_white", name: "白雪公主", speaker: "snow_white", body: "gown", skinColor: "fce6da", hairColor: "181c28", hair: "long04", features: "blush", primary: "#2D4F9B", primaryDark: "#1B3166", secondary: "#F6CA59", secondaryDark: "#D79E28", accent: "#D63646" },
  { id: "evil_queen", name: "恶毒王后", speaker: "queen", body: "regal_cloak", crown: true, defaultExpr: "angry", skinColor: "f9e2d8", hairColor: "141220", hair: "long12", mouths: { idle: "variant16", speak: "variant14", gasp: "variant28" }, primary: "#3E1E5C", primaryDark: "#201032", secondary: "#2C1844", secondaryDark: "#160B24", accent: "#C99A2E" },
  { id: "huntsman", name: "善良猎人", speaker: "huntsman", body: "tunic", skinColor: "ecc7ab", hairColor: "4a3423", hair: "short08", primary: "#355E44", primaryDark: "#1E3B29", secondary: "#5B4432", secondaryDark: "#38291E", accent: "#9E5A2B" },
  { id: "dwarf", name: "小矮人", speaker: "dwarf", body: "tunic", skinColor: "f3cfb6", hairColor: "9a5832", hair: "short12", primary: "#3D6B4F", primaryDark: "#244432", secondary: "#6E4A2E", secondaryDark: "#462E1B", accent: "#C98B2B" },
  { id: "peddler", name: "伪装老妇", speaker: "queen", body: "regal_cloak", defaultExpr: "angry", skinColor: "dbc5b2", hairColor: "6e6e78", hair: "long09", mouths: { idle: "variant16", speak: "variant14", gasp: "variant28" }, primary: "#3B3742", primaryDark: "#211E26", secondary: "#2E2A34", secondaryDark: "#1A171F", accent: "#8C3B30" },
  { id: "prince", name: "王子", speaker: "prince", body: "tunic", skinColor: "f5d6c3", hairColor: "563826", hair: "short04", primary: "#294678", primaryDark: "#182A4D", secondary: "#4E5972", secondaryDark: "#2F374B", accent: "#C83844" },
];

for (const c of CAST) {
  await buildStorybookPack(c);
}
console.log(`[cast] All ${CAST.length} unified 3-Slot .vfpack.json packs ready in ${OUT_DIR}`);
