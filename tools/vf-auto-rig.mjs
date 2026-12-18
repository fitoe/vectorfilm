#!/usr/bin/env node
/**
 * VectorFilm Standard Rig v1 Auto-Binder (Full-Body Hierarchy + 8-Param Face Rig + Lip-Sync)
 *
 * Inspects character symbols in any VectorFilm project JSON, computes accurate
 * geometric pivots from each SVG path, attaches a complete Standard Rig v1
 * hierarchical skeleton (`root -> hip -> spine -> chest -> neck -> head -> face_anchor`,
 * arms, legs), binds body layers (`bone_bind`) and facial layers (`face_bind`),
 * and wires voice Lip-Sync speakers on shot instances.
 *
 * Usage:
 *   node tools/vf-auto-rig.mjs <project.json>
 */

import fs from "node:fs";
import path from "node:path";

const target = process.argv[2];
if (!target) {
  console.log("Usage: node tools/vf-auto-rig.mjs <project.json>");
  process.exit(0);
}

const projectPath = path.resolve(target);
const project = JSON.parse(fs.readFileSync(projectPath, "utf8"));

function pathBBox(d) {
  if (!d || typeof d !== "string") return null;
  const nums = d.match(/-?\d+(?:\.\d+)?/g);
  if (!nums || nums.length < 4) return null;
  let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity;
  for (let i = 0; i + 1 < nums.length; i += 2) {
    const x = parseFloat(nums[i]);
    const y = parseFloat(nums[i + 1]);
    if (x < minX) minX = x;
    if (x > maxX) maxX = x;
    if (y < minY) minY = y;
    if (y > maxY) maxY = y;
  }
  if (!isFinite(minX)) return null;
  return { minX, maxX, minY, maxY, cx: (minX + maxX) * 0.5, cy: (minY + maxY) * 0.5, w: maxX - minX, h: maxY - minY };
}

function ensurePivot(layer) {
  if (!layer || !layer.vector_shape || !layer.vector_shape.d) return null;
  const bb = pathBBox(layer.vector_shape.d);
  if (!bb) return null;
  layer.transform = layer.transform || {};
  if (!layer.transform.pivot) {
    layer.transform.pivot = [Number(bb.cx.toFixed(1)), Number(bb.cy.toFixed(1))];
  }
  return bb;
}

function classifyFaceBind(id) {
  const s = id.toLowerCase();
  // Exclude body garments so "cape" never matches "cap"
  if (/(?:^|_)(cape|cloak|bodice|skirt|sash|collar|sleeve|arm|leg|boot|shadow|torso)/.test(s)) return null;
  if (s === "eye_l_mask") return "eye_l_mask";
  if (s === "eye_r_mask") return "eye_r_mask";
  if (s.includes("eye_l") && (s.includes("pupil") || s.includes("iris") || s.includes("hl"))) return "pupil_l";
  if (s.includes("eye_r") && (s.includes("pupil") || s.includes("iris") || s.includes("hl"))) return "pupil_r";
  if (s.includes("pup") || s.includes("iris")) return "pupil_l";
  if (s.includes("eye_l")) return "eye_l";
  if (s.includes("eye_r")) return "eye_r";
  if (s.includes("eye") || s.includes("lid")) return "eye_l";
  if (s.includes("brow_l")) return "brow_l";
  if (s.includes("brow_r")) return "brow_r";
  if (s.includes("brow")) return "brow_l";
  if (s.includes("mouth") || s.includes("lip")) return "mouth";
  if (s.includes("hair_back")) return "hair_back";
  if (s.includes("hair") || s.includes("headband") || s.includes("ribbon_bow") || s.includes("crown") || /(?:^|_)cap(?:$|_)/.test(s)) return "hair_front";
  if (s.includes("face") || s.includes("nose") || s.includes("blush") || s.includes("beard") || s.includes("features")) return "face_anchor";
  return null;
}

function classifyBoneBind(id, faceBind) {
  const s = id.toLowerCase();
  if (s.includes("cape") || s.includes("cloak")) return "chest";
  if (faceBind || s.includes("head") || s.includes("hair") || s.includes("hood") || s.includes("crown") || s.includes("spirit")) return "head";
  if (s.includes("neck") || s.includes("collar")) return "neck";
  if (s.includes("arm_l") || s.includes("sleeve_l")) return "arm_l";
  if (s.includes("arm_r") || s.includes("sleeve_r") || s.includes("arm") || s.includes("hand") || s.includes("forearm")) return "arm_r";
  if (s.includes("leg_b") || s.includes("boot")) return "leg_l";
  if (s.includes("leg_f")) return "leg_r";
  if (s.includes("bodice") || s.includes("body") || s.includes("torso") || s.includes("epaulette") || s.includes("sash")) return "chest";
  if (s.includes("skirt") || s.includes("waist") || s.includes("belt")) return "hip";
  return null;
}

function isCharacterSymbol(sym) {
  const id = (sym.id || "").toLowerCase();
  if (id.includes("candle") || id.includes("apple")) return false;
  const ids = (sym.layers || []).map((l) => (l.id || "").toLowerCase());
  return ids.some((x) => x.includes("face") || x.includes("eye") || x.includes("mouth") || x.includes("head"));
}

let riggedCount = 0;
for (const sym of project.symbols || []) {
  if (!isCharacterSymbol(sym)) continue;
  const layers = sym.layers || [];

  // Compute aggregate bounding box to place Standard Rig v1 bones accurately
  let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity;
  let headY = null, headX = 0;
  for (const l of layers) {
    const bb = l.vector_shape?.d ? pathBBox(l.vector_shape.d) : null;
    if (!bb) continue;
    if (bb.minX < minX) minX = bb.minX;
    if (bb.maxX > maxX) maxX = bb.maxX;
    if (bb.minY < minY) minY = bb.minY;
    if (bb.maxY > maxY) maxY = bb.maxY;
    const lid = (l.id || "").toLowerCase();
    if ((lid.includes("face") || lid.includes("spirit_face")) && headY === null) {
      headX = bb.cx;
      headY = bb.cy;
    }
  }
  if (!isFinite(minX)) { minX = -60; maxX = 60; minY = -120; maxY = 120; }
  const cx = (minX + maxX) * 0.5;
  const h = Math.max(80, maxY - minY);
  const w = Math.max(40, maxX - minX);
  const hx = headY !== null ? headX : cx;
  const hy = headY !== null ? headY : (minY + h * 0.24);
  const hipY = Math.min(maxY - h * 0.25, hy + h * 0.34);
  const chestY = (hy + hipY) * 0.5;
  const neckY = hy + Math.min(28, h * 0.11);

  // Build Standard Rig v1 Hierarchical Skeleton (Spine + Live2D/Rive hybrid)
  const isMirror = (sym.id || "").toLowerCase().includes("mirror");
  sym.skeleton = {
    standard: "vectorfilm.rig/v1",
    auto_breath: !isMirror,
    bones: isMirror
      ? [
          { id: "root", parent: null, x: Number(cx.toFixed(1)), y: Number(maxY.toFixed(1)), rot: 0, len: 24 },
          { id: "head", parent: "root", x: 0, y: Number((hy - maxY).toFixed(1)), rot: 0, len: 32 },
          { id: "face_anchor", parent: "head", x: 0, y: 0, rot: 0, len: 16 },
        ]
      : [
          { id: "root", parent: null, x: Number(cx.toFixed(1)), y: Number(maxY.toFixed(1)), rot: 0, len: 18 },
          { id: "hip", parent: "root", x: 0, y: Number((hipY - maxY).toFixed(1)), rot: 0, len: 24 },
          { id: "spine", parent: "hip", x: 0, y: Number(((chestY - hipY) * 0.5).toFixed(1)), rot: 0, len: 22 },
          { id: "chest", parent: "spine", x: 0, y: Number(((chestY - hipY) * 0.5).toFixed(1)), rot: 0, len: 24 },
          { id: "neck", parent: "chest", x: Number((hx - cx).toFixed(1)), y: Number((neckY - chestY).toFixed(1)), rot: 0, len: 14 },
          { id: "head", parent: "neck", x: 0, y: Number((hy - neckY).toFixed(1)), rot: 0, len: 30 },
          { id: "face_anchor", parent: "head", x: 0, y: 0, rot: 0, len: 14 },
          { id: "arm_l", parent: "chest", x: Number((-w * 0.24).toFixed(1)), y: 6, rot: 0, len: Number((h * 0.22).toFixed(1)) },
          { id: "arm_r", parent: "chest", x: Number((w * 0.24).toFixed(1)), y: 6, rot: 0, len: Number((h * 0.22).toFixed(1)) },
          { id: "leg_l", parent: "hip", x: Number((-w * 0.11).toFixed(1)), y: 8, rot: 0, len: Number((h * 0.28).toFixed(1)) },
          { id: "leg_r", parent: "hip", x: Number((w * 0.11).toFixed(1)), y: 8, rot: 0, len: Number((h * 0.28).toFixed(1)) },
        ],
  };

  sym.default_rig_params = {
    head_yaw: 0,
    head_pitch: 0,
    eye_open_l: 1,
    eye_open_r: 1,
    gaze_x: 0,
    gaze_y: 0,
    brow_mood: 0,
    mouth_open: 0,
    mouth_smile: (sym.id || "").includes("queen") || (sym.id || "").includes("witch") ? -0.25 : 0.25,
    auto_blink: isMirror ? 0 : 1,
    ...(sym.default_rig_params || {}),
  };

  // Bind Lip-Sync speaker on speaking characters
  const sid = (sym.id || "").toLowerCase();
  if (sid.includes("queen")) sym.lip_sync_speaker = "queen";
  else if (sid.includes("mirror")) sym.lip_sync_speaker = "mirror";
  else if (sid.includes("snow_white_hero")) sym.lip_sync_speaker = "mother";

  // Bind every layer cleanly to its skeleton bone + face_bind with accurate geometric pivot
  for (const l of layers) {
    const lid = (l.id || "").toLowerCase();
    const hasParent = !!l.parent;
    const fb = classifyFaceBind(lid);
    if (fb) {
      l.face_bind = fb;
      ensurePivot(l);
    } else {
      delete l.face_bind;
    }
    if (!hasParent) {
      const bb = classifyBoneBind(lid, fb);
      if (bb) l.bone_bind = bb;
      else delete l.bone_bind;
    } else {
      delete l.bone_bind;
    }
    // Anatomical shoulder socket & running arm angle calibration for runner symbol
    if (sym.id === "snow_white_runner" && lid === "swr_arm_pivot") {
      l.transform = l.transform || {};
      l.transform.position = [-2, -20];
      l.transform.rotation = {
        keyframes: [
          [0, -6],
          [0.44, 34, "ease_in_out"],
          [0.87, -6, "ease_in_out"],
          [1.31, 34, "ease_in_out"],
          [1.74, -6, "ease_in_out"],
          [2, 6],
        ],
      };
    }
  }
  riggedCount++;
}

// Pre-Flight Rig Consistency Linter: guarantee zero hair/head shear & zero cape misbinding
let rigWarnings = 0;
for (const sym of project.symbols || []) {
  if (!sym.skeleton) continue;
  for (const l of sym.layers || []) {
    const lid = (l.id || "").toLowerCase();
    if (!l.parent && lid.includes("hair") && l.bone_bind !== "head") {
      console.warn(`[rig-qa] WARN: ${sym.id}.${l.id} missing head bone_bind`);
      rigWarnings++;
    }
    if ((lid.includes("cape") || lid.includes("cloak")) && l.bone_bind === "head") {
      console.warn(`[rig-qa] WARN: ${sym.id}.${l.id} misbound to head`);
      rigWarnings++;
    }
  }
}
console.log(`[rig-qa] Pre-flight rig consistency check: ${rigWarnings} warnings.`);

// Enhance shot-level emotional acting & eye-open/close arcs for Snow White story
for (const shot of project.shots || []) {
  const sid = (shot.id || "").toLowerCase();
  for (const l of [...(shot.layers || []), ...(shot.extra_layers || [])]) {
    if (!l.symbol_instance) continue;
    const symId = (l.symbol_instance.symbol || "").toLowerCase();
    l.symbol_instance.rig_params = l.symbol_instance.rig_params || {};
    const rp = l.symbol_instance.rig_params;

    if (symId.includes("snow_white")) {
      if (sid.includes("forest") || sid.includes("fear")) {
        rp.brow_mood = 0.65;
        rp.mouth_smile = -0.6;
        rp.gaze_x = -0.5;
      } else if (sid.includes("sleep") || sid.includes("coffin")) {
        rp.eye_open = 0.05;
        rp.auto_blink = 0;
        rp.mouth_smile = 0.05;
      } else if (sid.includes("awakening")) {
        rp.auto_blink = 0;
        rp.eye_open = { keyframes: [{ time: 0, value: 0.05 }, { time: 1.4, value: 0.08 }, { time: 2.8, value: 1.0, easing: "ease_out" }] };
        rp.mouth_smile = { keyframes: [{ time: 0, value: 0.0 }, { time: 3.0, value: 0.75, easing: "ease_out" }] };
      } else if (sid.includes("dawn") || sid.includes("cottage_warm") || sid.includes("match_cut")) {
        rp.mouth_smile = 0.7;
        rp.brow_mood = 0.15;
      }
    } else if (symId.includes("queen")) {
      if (sid.includes("shock") || sid.includes("order")) {
        rp.brow_mood = -0.85;
        rp.mouth_smile = -0.7;
      } else if (sid.includes("asks")) {
        rp.brow_mood = -0.25;
        rp.gaze_x = 0.35;
      }
    }
  }
}

fs.writeFileSync(projectPath, JSON.stringify(project, null, 2), "utf8");
console.log(`[vf-auto-rig] Bound Standard Rig v1 (full-body skeleton + 8-param face rig + Lip-Sync) onto ${riggedCount} character symbols in ${path.basename(projectPath)}.`);
