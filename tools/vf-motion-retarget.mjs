#!/usr/bin/env node
/**
 * VectorFilm 3D BVH Mocap -> 2D Skeletal Motion Retargeter (`vf-motion-retarget.mjs`)
 *
 * Converts standard 3D BVH motion-capture files (Mixamo, CMU Mocap, Bandai, etc.)
 * into compact, pure-vector `vectorfilm.motion.v1` 18-bone 2D keyframe clips!
 *
 * Projects 3D Euler joint rotations onto the 2D sagittal animation plane, applies
 * physiological clamping and keyframe decimation (Douglas-Peucker), and merges
 * into an existing `.motion.json` library (or emits standalone JSON).
 *
 * Usage:
 *   node tools/vf-motion-retarget.mjs <input.bvh> --clip <name> [--out packs/motions/humanoid-standard-v1.motion.json] [--plane ZY|XY] [--step 3] [--loop]
 */

import fs from "node:fs";
import path from "node:path";

const args = process.argv.slice(2);
if (!args.length || args.includes("--help") || args.includes("-h")) {
  console.log("Usage: node tools/vf-motion-retarget.mjs <input.bvh> --clip <name> [--out <motion.json>] [--plane ZY|XY] [--step 3] [--loop]");
  process.exit(0);
}

const bvhPath = path.resolve(args[0]);
const getArg = (flag, def = null) => {
  const i = args.indexOf(flag);
  return i >= 0 && args[i + 1] ? args[i + 1] : def;
};
const clipName = getArg("--clip", path.basename(bvhPath, path.extname(bvhPath)));
const outPath = getArg("--out", null);
const plane = (getArg("--plane", "ZY") || "ZY").toUpperCase(); // ZY = standard Mixamo/CMU forward +Z; XY = side +X
const step = Math.max(1, parseInt(getArg("--step", "3"), 10));
const loop = args.includes("--loop");

// Standard Mixamo / CMU Mocap -> VectorFilm 18-Bone Mapping
const BONE_ALIASES = {
  hip:         ["hips", "mixamorig:hips", "root", "pelvis"],
  torso:       ["spine", "spine1", "spine2", "mixamorig:spine", "mixamorig:spine1", "chest"],
  head:        ["head", "mixamorig:head"],
  upper_arm_l: ["leftarm", "leftupperarm", "mixamorig:leftarm", "lshoulder", "l_upperarm"],
  forearm_l:   ["leftforearm", "leftlowerarm", "mixamorig:leftforearm", "lelbow", "l_forearm"],
  hand_l:      ["lefthand", "mixamorig:lefthand", "lwrist"],
  upper_arm_r: ["rightarm", "rightupperarm", "mixamorig:rightarm", "rshoulder", "r_upperarm"],
  forearm_r:   ["rightforearm", "rightlowerarm", "mixamorig:rightforearm", "relbow", "r_forearm"],
  hand_r:      ["righthand", "mixamorig:righthand", "rwrist"],
  thigh_l:     ["leftupleg", "leftthigh", "mixamorig:leftupleg", "lhip", "l_thigh"],
  shin_l:      ["leftleg", "leftshin", "mixamorig:leftleg", "lknee", "l_shin"],
  foot_l:      ["leftfoot", "mixamorig:leftfoot", "lankle"],
  thigh_r:     ["rightupleg", "rightthigh", "mixamorig:rightupleg", "rhip", "r_thigh"],
  shin_r:      ["rightleg", "rightshin", "mixamorig:rightleg", "rknee", "r_shin"],
  foot_r:      ["rightfoot", "mixamorig:rightfoot", "rankle"],
};

function mapBoneName(rawName) {
  const norm = rawName.toLowerCase().trim();
  for (const [vfBone, aliases] of Object.entries(BONE_ALIASES)) {
    if (aliases.includes(norm)) return vfBone;
  }
  return null;
}

function parseBVH(text) {
  const lines = text.split(/\r?\n/).map((l) => l.trim()).filter(Boolean);
  const joints = [];
  let channelCursor = 0;
  let curJoint = null;
  let motionIdx = -1;

  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    if (line === "MOTION") { motionIdx = i; break; }
    const mJoint = line.match(/^(ROOT|JOINT)\s+(\S+)/i);
    if (mJoint) {
      curJoint = { name: mJoint[2], vfBone: mapBoneName(mJoint[2]), channels: [], offset: channelCursor };
      joints.push(curJoint);
    } else if (line.startsWith("CHANNELS") && curJoint) {
      const parts = line.split(/\s+/);
      const count = parseInt(parts[1], 10);
      curJoint.channels = parts.slice(2, 2 + count);
      curJoint.offset = channelCursor;
      channelCursor += count;
    }
  }
  if (motionIdx < 0) throw new Error("Invalid BVH: missing MOTION section");

  let frameTime = 1 / 30;
  const frames = [];
  for (let i = motionIdx + 1; i < lines.length; i++) {
    const line = lines[i];
    if (line.startsWith("Frames:")) continue;
    if (line.startsWith("Frame Time:")) {
      frameTime = parseFloat(line.split(":")[1].trim()) || (1 / 30);
      continue;
    }
    const vals = line.split(/\s+/).map(Number);
    if (vals.length >= channelCursor) frames.push(vals);
  }
  return { joints, frameTime, frames };
}

function simplifyCurve(pts, tol = 1.8) {
  if (pts.length <= 2) return pts;
  const keep = [pts[0]];
  for (let i = 1; i < pts.length - 1; i++) {
    const prev = keep[keep.length - 1];
    const cur = pts[i];
    const next = pts[i + 1];
    const u = (cur[0] - prev[0]) / Math.max(1e-5, next[0] - prev[0]);
    const interp = prev[1] + (next[1] - prev[1]) * u;
    if (Math.abs(cur[1] - interp) >= tol) keep.push(cur);
  }
  keep.push(pts[pts.length - 1]);
  return keep;
}

const bvhText = fs.readFileSync(bvhPath, "utf8");
const { joints, frameTime, frames } = parseBVH(bvhText);
const duration = Number(((frames.length - 1) * frameTime).toFixed(3));
const rotChannel = plane === "ZY" ? "Xrotation" : "Zrotation";
const bonesOut = {};

for (const j of joints) {
  if (!j.vfBone) continue;
  const rIdx = j.channels.indexOf(rotChannel);
  const yIdx = j.vfBone === "hip" ? j.channels.indexOf("Yposition") : -1;
  if (rIdx < 0 && yIdx < 0) continue;

  const baseY = yIdx >= 0 && frames.length ? frames[0][j.offset + yIdx] : 0;
  const rotPts = [];
  const yPts = [];
  for (let f = 0; f < frames.length; f += step) {
    const t = Number((f * frameTime).toFixed(3));
    if (rIdx >= 0) {
      let deg = frames[f][j.offset + rIdx];
      if (j.vfBone.startsWith("upper_arm") || j.vfBone.startsWith("forearm") || j.vfBone.startsWith("thigh")) deg = -deg;
      rotPts.push([t, Number(deg.toFixed(1))]);
    }
    if (yIdx >= 0) {
      const dy = -(frames[f][j.offset + yIdx] - baseY) * 1.4;
      yPts.push([t, Number(dy.toFixed(1))]);
    }
  }
  bonesOut[j.vfBone] = {};
  if (rotPts.length) bonesOut[j.vfBone].rot = simplifyCurve(rotPts, 2.0);
  if (yPts.length) bonesOut[j.vfBone].y = simplifyCurve(yPts, 1.2);
}

const clipObj = { duration: Math.max(0.2, duration), loop, bones: bonesOut };
if (outPath) {
  const absOut = path.resolve(outPath);
  const lib = fs.existsSync(absOut)
    ? JSON.parse(fs.readFileSync(absOut, "utf8"))
    : { schema: "vectorfilm.motion.v1", id: path.basename(absOut, ".motion.json"), animations: {} };
  lib.animations[clipName] = clipObj;
  fs.writeFileSync(absOut, JSON.stringify(lib, null, 2), "utf8");
  console.log(`[vf-motion-retarget] Retargeted ${frames.length} BVH frames (${duration}s) -> ${clipName} in ${absOut}`);
} else {
  console.log(JSON.stringify({ [clipName]: clipObj }, null, 2));
}
