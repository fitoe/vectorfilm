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

function capsulePath(x, yTop, yBot, rTop, rBot) {
  // Seamless tapered rounded-capsule centered at (x, yTop) -> (x, yBot) so joints NEVER crack at any angle!
  const f = (n) => Number(n.toFixed(1));
  return [
    `M ${f(x - rTop)},${f(yTop)}`,
    `A ${f(rTop)},${f(rTop)} 0 0 1 ${f(x + rTop)},${f(yTop)}`,
    `L ${f(x + rBot)},${f(yBot)}`,
    `A ${f(rBot)},${f(rBot)} 0 0 1 ${f(x - rBot)},${f(yBot)}`,
    `Z`,
  ].join(" ");
}

function buildArticulatedBodyLayers(spec) {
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
  const ink = (w = 1.9) => ({ color: P.ink, width: w, ink: false });
  const L = [];
  const add = (id, bone, vs, z) => {
    L.push({
      id,
      ...(bone ? { bone_bind: bone } : {}),
      vector_shape: vs,
      cel_shade: false,
      transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z },
    });
  };

  // 0. Ground contact shadow strictly at y=0 (Anchor: bottom_center!)
  add("ground_shadow", "root", {
    d: "M -62,-3 C -62,-13 62,-13 62,-3 C 62,7 -62,7 -62,-3 Z",
    fill: radGrad(0, -3, 62, [16, 18, 28, 74], [16, 18, 28, 0]),
  }, 0);

  // 1. Optional cloak behind body (bound to torso)
  if (body === "regal_cloak" || body === "tunic") {
    const capeC = body === "regal_cloak" ? P.primaryDark : P.accent;
    add("cape_back", "torso", {
      d: body === "regal_cloak"
        ? "M -24,-216 C -48,-156 -64,-78 -72,-12 C -26,-2 26,-2 72,-12 C 64,-78 48,-156 24,-216 Z"
        : "M -24,-214 C -40,-168 -48,-118 -50,-74 C -18,-66 18,-66 50,-74 C 48,-118 40,-168 24,-214 Z",
      fill: linGrad(0, -216, 0, -12, capeC, shade(capeC, 0.72)),
      stroke: ink(1.9),
    }, 1);
  }

  const sleeveC = (body === "tunic" || body === "modern" || body === "regal_cloak") ? P.primary : P.skin;
  const sleeveBackC = shade(sleeveC, 0.88);
  const skinBackC = shade(P.skin, 0.90);
  const legColor = (body === "gown" || body === "regal_cloak") ? shade(P.white, 0.94) : P.secondary;
  const legBackC = shade(legColor, 0.86);
  const shoeC = (body === "gown" || body === "regal_cloak") ? P.accent : P.primaryDark;
  const shoeBackC = shade(shoeC, 0.84);

  // 2..4. FAR/BACK ARM (Left: upper_arm_l -> forearm_l -> hand_l, z=2..4 behind torso!)
  add("upper_arm_l", "upper_arm_l", {
    d: capsulePath(-24, -210, -166, 9.5, 7.8),
    fill: solid(sleeveBackC), stroke: ink(1.7),
  }, 2);
  add("forearm_l", "forearm_l", {
    d: capsulePath(-24, -166, -126, 7.6, 5.8),
    fill: solid(body === "gown" ? skinBackC : sleeveBackC), stroke: ink(1.7),
  }, 3);
  add("hand_l", "hand_l", {
    d: "M -30,-127 C -32,-119 -28,-112 -22,-113 C -17,-113 -16,-119 -17,-123 C -15,-124 -15,-128 -19,-128 C -22,-130 -28,-130 -30,-127 Z",
    fill: solid(skinBackC), stroke: ink(1.4),
  }, 4);

  // 5..7. FAR/BACK LEG (Left: thigh_l -> shin_l -> foot_l, z=5..7)
  add("thigh_l", "thigh_l", {
    d: capsulePath(-13, -120, -64, 11.5, 9.0),
    fill: solid(legBackC), stroke: ink(1.8),
  }, 5);
  add("shin_l", "shin_l", {
    d: capsulePath(-13, -64, -8, 8.8, 6.8),
    fill: solid(body === "tunic" ? shoeBackC : legBackC), stroke: ink(1.8),
  }, 6);
  add("foot_l", "foot_l", {
    d: "M -21,-13 L -6,-13 C -2,-10 5,-8 6,-3 C 6,0 -20,1 -22,-2 C -23,-6 -22,-11 -21,-13 Z",
    fill: solid(shoeBackC), stroke: ink(1.7),
  }, 7);

  // 8..10. NEAR/FRONT LEG (Right: thigh_r -> shin_r -> foot_r, z=8..10)
  add("thigh_r", "thigh_r", {
    d: capsulePath(13, -120, -64, 11.5, 9.0),
    fill: linGrad(4, -120, 22, -64, legColor, shade(legColor, 0.88)), stroke: ink(1.8),
  }, 8);
  add("shin_r", "shin_r", {
    d: capsulePath(13, -64, -8, 8.8, 6.8),
    fill: solid(body === "tunic" ? shoeC : legColor), stroke: ink(1.8),
  }, 9);
  add("foot_r", "foot_r", {
    d: "M 5,-13 L 20,-13 C 24,-10 31,-8 32,-3 C 32,0 6,1 4,-2 C 3,-6 4,-11 5,-13 Z",
    fill: solid(shoeC), stroke: ink(1.7),
  }, 10);

  // 11..12. Articulated Gown Skirt (hems at y=-20 so articulated shoes stride visibly underneath!)
  if (body === "gown" || body === "regal_cloak") {
    add("skirt", "skirt", {
      d: body === "gown"
        ? "M -24,-146 C -48,-102 -64,-52 -68,-20 C -34,-12 34,-12 68,-20 C 64,-52 48,-102 24,-146 Z"
        : "M -22,-148 C -40,-102 -54,-52 -58,-20 C -26,-12 26,-12 58,-20 C 54,-52 40,-102 22,-148 Z",
      fill: linGrad(0, -148, 0, -16, P.secondary, P.secondaryDark), stroke: ink(2.0),
    }, 11);
    add("skirt_folds", "skirt", {
      d: "M -12,-140 C -24,-98 -34,-54 -38,-18 L -26,-16 C -22,-54 -12,-96 -4,-140 Z M 12,-140 C 24,-98 34,-54 38,-18 L 26,-16 C 22,-54 12,-96 4,-140 Z",
      fill: solid([P.secondaryDark[0], P.secondaryDark[1], P.secondaryDark[2], 115]),
    }, 12);
  }

  // 13..16. Torso / Bodice / Belt / Collar / Neck (bound to torso & neck)
  const torsoD = (body === "gown" || body === "regal_cloak")
    ? "M -27,-220 C -14,-210 14,-210 27,-220 L 24,-142 C 12,-135 -12,-135 -24,-142 Z"
    : "M -30,-220 C -14,-212 14,-212 30,-220 L 26,-116 C 12,-110 -12,-110 -26,-116 Z";
  add("bodice", "torso", { d: torsoD, fill: linGrad(0, -220, 0, -126, P.primary, P.primaryDark), stroke: ink(2.0) }, 13);

  if (body === "tunic" || body === "regal_cloak") {
    add("belt", "torso", {
      d: body === "tunic" ? "M -28,-146 L 28,-146 L 27,-134 L -27,-134 Z" : "M -25,-152 L 25,-152 L 24,-142 L -24,-142 Z",
      fill: solid(P.accent), stroke: ink(1.5),
    }, 14);
  }
  if (body === "gown" || body === "regal_cloak") {
    add("collar", "neck", {
      d: "M -24,-220 C -38,-240 -28,-258 -10,-248 L -8,-224 Z M 24,-220 C 38,-240 28,-258 10,-248 L 8,-224 Z",
      fill: solid(P.white), stroke: ink(1.7),
    }, 15);
  }
  add("neck", "neck", {
    d: "M -11,-244 L 11,-244 L 13,-214 C 4,-208 -4,-208 -13,-214 Z",
    fill: linGrad(0, -244, 0, -212, shade(P.skin, 0.9), P.skin), stroke: ink(1.4),
  }, 16);

  // 62..66. NEAR/FRONT ARM (Right: upper_arm_r -> forearm_r -> hand_r, z=62..66 in front of torso!)
  add("upper_arm_r", "upper_arm_r", {
    d: capsulePath(24, -210, -166, 9.5, 7.8),
    fill: solid(sleeveC), stroke: ink(1.8),
  }, 62);
  if (body === "gown") {
    add("sleeve_r", "upper_arm_r", {
      d: "M 16,-222 C 36,-226 44,-208 38,-190 C 30,-182 16,-186 14,-202 Z",
      fill: linGrad(42, -222, 16, -186, shade(P.primary, 1.18), P.primary), stroke: ink(1.9),
    }, 63);
    add("sleeve_r_slash", "upper_arm_r", {
      d: "M 30,-212 C 34,-204 30,-195 25,-197 C 22,-202 25,-209 30,-212 Z",
      fill: solid(P.accent),
    }, 64);
  }
  add("forearm_r", "forearm_r", {
    d: capsulePath(24, -166, -126, 7.6, 5.8),
    fill: solid(body === "gown" ? P.skin : sleeveC), stroke: ink(1.7),
  }, 65);
  add("hand_r", "hand_r", {
    d: "M 18,-127 C 16,-119 20,-112 26,-113 C 31,-113 32,-119 31,-123 C 33,-124 33,-128 29,-128 C 26,-130 20,-130 18,-127 Z",
    fill: solid(P.skin), stroke: ink(1.4),
  }, 66);

  // 67. Articulated Hand Prop Slots (`prop` slot locked directly to `hand_r` bone!)
  const addProp = (id, variant, vs, z) => {
    L.push({
      id,
      bone_bind: "hand_r",
      slot: "prop",
      slot_variant: variant,
      vector_shape: vs,
      cel_shade: false,
      transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z },
    });
  };
  // Half-red / half-white poisoned apple
  addProp("prop_apple_red", "apple", {
    d: "M 32,-128 C 22,-130 16,-120 18,-110 C 20,-101 28,-99 32,-102 Z",
    fill: solid([214, 38, 48, 255]), stroke: ink(1.5),
  }, 67);
  addProp("prop_apple_white", "apple", {
    d: "M 32,-128 C 42,-130 48,-120 46,-110 C 44,-101 36,-99 32,-102 Z",
    fill: solid([248, 244, 232, 255]), stroke: ink(1.5),
  }, 67);
  addProp("prop_apple_leaf", "apple", {
    d: "M 32,-128 C 33,-135 40,-137 43,-132 C 40,-128 35,-128 32,-128 Z",
    fill: solid([62, 148, 72, 255]), stroke: ink(1.2),
  }, 68);
  // Silk ribbon
  addProp("prop_ribbon", "ribbon", {
    d: "M 26,-120 C 38,-128 48,-112 58,-118 C 66,-122 70,-112 62,-106 C 50,-98 38,-112 26,-112 Z",
    fill: solid([216, 52, 82, 255]), stroke: ink(1.4),
  }, 67);
  // Poisoned golden comb
  addProp("prop_comb", "comb", {
    d: "M 24,-126 L 52,-126 L 52,-116 L 48,-116 L 48,-108 L 44,-108 L 44,-116 L 40,-116 L 40,-108 L 36,-108 L 36,-116 L 32,-116 L 32,-108 L 28,-108 L 28,-116 L 24,-116 Z",
    fill: solid([232, 188, 68, 255]), stroke: ink(1.4),
  }, 67);
  // Huntsman sword
  addProp("prop_sword_blade", "sword", {
    d: "M 26,-124 L 84,-138 L 94,-132 L 84,-126 L 26,-118 Z",
    fill: linGrad(26, -138, 94, -120, [228, 234, 242, 255], [156, 168, 184, 255]), stroke: ink(1.5),
  }, 67);
  addProp("prop_sword_hilt", "sword", {
    d: "M 22,-130 L 30,-130 L 30,-112 L 22,-112 Z",
    fill: solid([198, 152, 54, 255]), stroke: ink(1.4),
  }, 68);
  // Wedding bouquet
  addProp("prop_bouquet_wrap", "bouquet", {
    d: "M 24,-118 L 40,-134 L 48,-126 L 30,-110 Z",
    fill: solid([242, 236, 224, 255]), stroke: ink(1.3),
  }, 67);
  addProp("prop_bouquet_roses", "bouquet", {
    d: "M 36,-136 C 36,-144 48,-144 48,-136 C 54,-132 50,-122 42,-124 C 34,-122 30,-132 36,-136 Z",
    fill: solid([224, 68, 92, 255]), stroke: ink(1.3),
  }, 68);

  return L;
}

function buildStudioFaceLayers(spec) {
  // Hand-crafted, zero-glitch, Live2D-style 2.5D pure-vector facial features aligned to DiceBear head!
  // Eyes center: L=(-17, -293), R=(11, -293); Nose: (-3, -281); Mouth: (-3, -267)
  const hairCol = hexRgba(`#${spec.hairColor || "181c28"}`);
  const irisCol = hexRgba(spec.eyeColor || "#2A3D66");
  const inkCol = [26, 24, 34, 240];
  const white = [255, 254, 252, 255];
  const blushCol = [238, 128, 134, 118];
  const lipCol = hexRgba(spec.lipColor || "#C84B58");
  const F = [];
  const addF = (id, faceBind, vs, z, extra = {}) => {
    F.push({
      id,
      bone_bind: "head",
      ...(faceBind ? { face_bind: faceBind } : {}),
      ...(extra.slot ? { slot: extra.slot, slot_variant: extra.slot_variant } : {}),
      vector_shape: vs,
      cel_shade: false,
      transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z },
    });
  };

  // Subtle 3/4 nose bridge (turns naturally with head_yaw!)
  addF("face_nose", "face_anchor", {
    d: "M -3,-287 C 1,-283 1,-279 -4,-278",
    stroke: { color: [148, 104, 92, 165], width: 1.7, ink: false },
  }, 30);

  // Soft cheek blush (visible on happy & neutral for warm characters)
  const addBlush = (variant) => {
    addF(`blush_l_${variant}`, "face_anchor", {
      d: "M -28,-278 C -28,-282 -18,-282 -18,-278 C -18,-274 -28,-274 -28,-278 Z",
      fill: solid(blushCol),
    }, 25, { slot: "expression", slot_variant: variant });
    addF(`blush_r_${variant}`, "face_anchor", {
      d: "M 12,-278 C 12,-282 22,-282 22,-278 C 22,-274 12,-274 12,-278 Z",
      fill: solid(blushCol),
    }, 25, { slot: "expression", slot_variant: variant });
  };
  addBlush("happy");

  // Helper: full anime/storybook eye (sclera + iris + pupil + twin catchlights + upper lash)
  const addOpenEye = (variant, side, cx, cy, rx, ry, irisR, lashMode = "normal") => {
    const fbEye = side === "l" ? "eye_l" : "eye_r";
    const fbPupil = side === "l" ? "pupil_l" : "pupil_r";
    const f = (n) => Number(n.toFixed(1));
    // Sclera
    addF(`eye_sclera_${side}_${variant}`, fbEye, {
      d: `M ${f(cx - rx)},${f(cy)} C ${f(cx - rx)},${f(cy - ry * 1.25)} ${f(cx + rx)},${f(cy - ry * 1.25)} ${f(cx + rx)},${f(cy)} C ${f(cx + rx)},${f(cy + ry * 1.1)} ${f(cx - rx)},${f(cy + ry * 1.1)} ${f(cx - rx)},${f(cy)} Z`,
      fill: solid(white),
      stroke: { color: inkCol, width: 1.5, ink: false },
    }, 26, { slot: "expression", slot_variant: variant });
    // Iris
    addF(`eye_iris_${side}_${variant}`, fbPupil, {
      d: `M ${f(cx - irisR)},${f(cy)} A ${f(irisR)},${f(irisR)} 0 1 0 ${f(cx + irisR)},${f(cy)} A ${f(irisR)},${f(irisR)} 0 1 0 ${f(cx - irisR)},${f(cy)} Z`,
      fill: solid(irisCol),
    }, 27, { slot: "expression", slot_variant: variant });
    // Pupil
    const pr = irisR * 0.54;
    addF(`eye_pupil_${side}_${variant}`, fbPupil, {
      d: `M ${f(cx - pr)},${f(cy)} A ${f(pr)},${f(pr)} 0 1 0 ${f(cx + pr)},${f(cy)} A ${f(pr)},${f(pr)} 0 1 0 ${f(cx - pr)},${f(cy)} Z`,
      fill: solid(inkCol),
    }, 28, { slot: "expression", slot_variant: variant });
    // Twin catchlights
    addF(`eye_hl_${side}_${variant}`, fbPupil, {
      d: `M ${f(cx + irisR * 0.35 - 1.6)},${f(cy - irisR * 0.35)} A 1.6,1.6 0 1 0 ${f(cx + irisR * 0.35 + 1.6)},${f(cy - irisR * 0.35)} A 1.6,1.6 0 1 0 ${f(cx + irisR * 0.35 - 1.6)},${f(cy - irisR * 0.35)} Z`,
      fill: solid(white),
    }, 29, { slot: "expression", slot_variant: variant });
    // Upper lash
    const lashD = lashMode === "angry"
      ? (side === "l" ? `M ${f(cx - rx - 1)},${f(cy - ry * 0.9)} L ${f(cx + rx + 1)},${f(cy - ry * 0.1)}` : `M ${f(cx - rx - 1)},${f(cy - ry * 0.1)} L ${f(cx + rx + 1)},${f(cy - ry * 0.9)}`)
      : `M ${f(cx - rx - 1)},${f(cy - ry * 0.15)} C ${f(cx - rx * 0.4)},${f(cy - ry * 1.25)} ${f(cx + rx * 0.4)},${f(cy - ry * 1.25)} ${f(cx + rx + 1)},${f(cy - ry * 0.15)}`;
    addF(`eye_lash_${side}_${variant}`, fbEye, {
      d: lashD,
      stroke: { color: inkCol, width: 2.3, ink: false },
    }, 30, { slot: "expression", slot_variant: variant });
  };

  // 1. NEUTRAL: bright clear eyes + relaxed curved brows
  addOpenEye("neutral", "l", -17, -293, 6.8, 6.2, 4.2);
  addOpenEye("neutral", "r", 11, -293, 6.8, 6.2, 4.2);
  addF("brow_l_neutral", "brow_l", { d: "M -24,-305 Q -17,-309 -10,-305", stroke: { color: hairCol, width: 2.4, ink: false } }, 31, { slot: "expression", slot_variant: "neutral" });
  addF("brow_r_neutral", "brow_r", { d: "M 4,-305 Q 11,-309 18,-305", stroke: { color: hairCol, width: 2.4, ink: false } }, 31, { slot: "expression", slot_variant: "neutral" });

  // 2. HAPPY: warm joyful upward-crescent smiling eyes (ZERO black bars!) + arched happy brows
  addF("eye_l_happy", "eye_l", { d: "M -23,-292 Q -17,-301 -11,-292", stroke: { color: inkCol, width: 2.7, ink: false } }, 28, { slot: "expression", slot_variant: "happy" });
  addF("eye_r_happy", "eye_r", { d: "M 5,-292 Q 11,-301 17,-292", stroke: { color: inkCol, width: 2.7, ink: false } }, 28, { slot: "expression", slot_variant: "happy" });
  addF("brow_l_happy", "brow_l", { d: "M -24,-306 Q -17,-311 -10,-306", stroke: { color: hairCol, width: 2.3, ink: false } }, 31, { slot: "expression", slot_variant: "happy" });
  addF("brow_r_happy", "brow_r", { d: "M 4,-306 Q 11,-311 18,-306", stroke: { color: hairCol, width: 2.3, ink: false } }, 31, { slot: "expression", slot_variant: "happy" });

  // 3. ANGRY: intense narrowed eyes + sharp downward V-furrowed brows
  addOpenEye("angry", "l", -17, -292, 6.6, 4.6, 3.6, "angry");
  addOpenEye("angry", "r", 11, -292, 6.6, 4.6, 3.6, "angry");
  addF("brow_l_angry", "brow_l", { d: "M -25,-308 L -9,-300", stroke: { color: hairCol, width: 3.0, ink: false } }, 31, { slot: "expression", slot_variant: "angry" });
  addF("brow_r_angry", "brow_r", { d: "M 3,-300 L 19,-308", stroke: { color: hairCol, width: 3.0, ink: false } }, 31, { slot: "expression", slot_variant: "angry" });

  // 4. FEAR: wide startled eyes with small contracted pupils + worried upturned brows
  addOpenEye("fear", "l", -17, -293, 7.6, 7.8, 2.8);
  addOpenEye("fear", "r", 11, -293, 7.6, 7.8, 2.8);
  addF("brow_l_fear", "brow_l", { d: "M -25,-303 Q -17,-309 -10,-311", stroke: { color: hairCol, width: 2.4, ink: false } }, 31, { slot: "expression", slot_variant: "fear" });
  addF("brow_r_fear", "brow_r", { d: "M 4,-311 Q 11,-309 19,-303", stroke: { color: hairCol, width: 2.4, ink: false } }, 31, { slot: "expression", slot_variant: "fear" });

  // 5. SLEEP: peaceful gentle downward-curved closed eyelids + soft brows
  addF("eye_l_sleep", "eye_l", { d: "M -23,-294 Q -17,-287 -11,-294", stroke: { color: inkCol, width: 2.4, ink: false } }, 28, { slot: "expression", slot_variant: "sleep" });
  addF("eye_r_sleep", "eye_r", { d: "M 5,-294 Q 11,-287 17,-294", stroke: { color: inkCol, width: 2.4, ink: false } }, 28, { slot: "expression", slot_variant: "sleep" });
  addF("brow_l_sleep", "brow_l", { d: "M -23,-304 Q -17,-307 -11,-304", stroke: { color: hairCol, width: 2.1, ink: false } }, 31, { slot: "expression", slot_variant: "sleep" });
  addF("brow_r_sleep", "brow_r", { d: "M 5,-304 Q 11,-307 17,-304", stroke: { color: hairCol, width: 2.1, ink: false } }, 31, { slot: "expression", slot_variant: "sleep" });

  // Mood-coupled 15fps Lip-Sync Procedural Cubic-Bezier Mouth (ZERO smiling during angry/fear/sleep!)
  F.push({
    id: "studio_mouth",
    bone_bind: "head",
    face_bind: "mouth",
    procedural_mouth: {
      x: -3, y: -268, width: 14,
      lip_color: lipCol,
      inner_color: [96, 28, 40, 255],
      tongue_color: [224, 114, 124, 255],
      stroke_width: 2.1,
    },
    cel_shade: false,
    transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 36 },
  });

  return F;
}

const refetch = process.argv.includes("--refetch");

async function buildStorybookPack(spec) {
  const packPath = path.join(OUT_DIR, `${spec.id}.vfpack.json`);
  if (!force && fs.existsSync(packPath)) {
    console.log(`[cast] Cached: ${spec.id}.vfpack.json`);
    return;
  }

  let headLayers = null;
  if (!refetch && fs.existsSync(packPath)) {
    try {
      const prev = JSON.parse(fs.readFileSync(packPath, "utf8"));
      // Keep ONLY clean pure-vector head silhouette, hair, and crown (replace buggy DiceBear expr/mouth with studio face rig!)
      const prevHead = (prev.symbol?.layers || []).filter((l) => l.bone_bind === "head" && !l.slot && !l.procedural_mouth && !l.id.startsWith("face_nose"));
      if (prevHead.length >= 2) {
        headLayers = [...prevHead, ...buildStudioFaceLayers(spec)];
        console.log(`[cast] Upgraded ${spec.id} (${prevHead.length} head/hair + studio face rig + 18-bone body + 5 props)`);
      }
    } catch {}
  }

  if (!headLayers) {
    console.log(`[cast] Fetching DiceBear vector head (5 expressions × 3 mouths): ${spec.id}...`);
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
    const headOriginY = spec.headOriginY ?? -284;
    const sc = targetWidth / vbW;
    const maxGroup = basePaths.reduce((mx, p) => Math.max(mx, p.groupIdx), 0);

    headLayers = [];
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

    basePaths.forEach((p, idx) => {
      if (p.groupIdx === 0) emitHead(p, `head_base_${idx}`, 18 + idx);
      else if (p.groupIdx >= 4 && p.groupIdx === maxGroup) emitHead(p, `hair_${idx}`, 45 + idx, { faceBind: "hair_front" });
    });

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
  }

  const bodyLayers = buildArticulatedBodyLayers(spec);
  const symbol = {
    id: spec.id,
    duration: 6,
    auto_lip_sync: true,
    ...(spec.speaker ? { lip_sync_speaker: spec.speaker } : {}),
    default_slots: { expression: spec.defaultExpr || "neutral", prop: "none" },
    skeleton: {
      standard: "vectorfilm.rig/v2-18bone",
      auto_breath: false,
      bones: [
        { id: "root",        parent: null,          x: 0,   y: 0,    rot: 0, len: 16 },
        { id: "hip",         parent: "root",        x: 0,   y: -124, rot: 0, len: 18 },
        { id: "torso",       parent: "hip",         x: 0,   y: -10,  rot: 0, len: 86 },
        { id: "neck",        parent: "torso",       x: 0,   y: -86,  rot: 0, len: 18 },
        { id: "head",        parent: "neck",        x: 0,   y: -18,  rot: 0, len: 42 },
        { id: "hair_back",   parent: "head",        x: 0,   y: -40,  rot: 0, len: 48 },
        { id: "upper_arm_l", parent: "torso",       x: -24, y: -76,  rot: 0, len: 44 },
        { id: "forearm_l",   parent: "upper_arm_l", x: 0,   y: 44,   rot: 0, len: 40 },
        { id: "hand_l",      parent: "forearm_l",   x: 0,   y: 40,   rot: 0, len: 16 },
        { id: "upper_arm_r", parent: "torso",       x: 24,  y: -76,  rot: 0, len: 44 },
        { id: "forearm_r",   parent: "upper_arm_r", x: 0,   y: 44,   rot: 0, len: 40 },
        { id: "hand_r",      parent: "forearm_r",   x: 0,   y: 40,   rot: 0, len: 16 },
        { id: "thigh_l",     parent: "hip",         x: -13, y: 4,    rot: 0, len: 56 },
        { id: "shin_l",      parent: "thigh_l",     x: 0,   y: 56,   rot: 0, len: 56 },
        { id: "foot_l",      parent: "shin_l",      x: 0,   y: 56,   rot: 0, len: 22 },
        { id: "thigh_r",     parent: "hip",         x: 13,  y: 4,    rot: 0, len: 56 },
        { id: "shin_r",      parent: "thigh_r",     x: 0,   y: 56,   rot: 0, len: 56 },
        { id: "foot_r",      parent: "shin_r",      x: 0,   y: 56,   rot: 0, len: 22 },
        { id: "skirt",       parent: "hip",         x: 0,   y: -16,  rot: 0, len: 120 },
      ],
    },
    default_rig_params: { head_yaw: 0.45, head_pitch: 0, mouth_open: 0, auto_blink: 1 },
    layers: [...bodyLayers, ...headLayers],
  };

  fs.writeFileSync(packPath, JSON.stringify({
    schema: "vectorfilm.vfpack/v1",
    id: spec.id,
    name: spec.name,
    anchor: "bottom_center",
    rig_standard: "vectorfilm.rig/v2-18bone",
    slot_contract: {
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
