#!/usr/bin/env node
/**
 * VectorFilm Spine/Live2D-Style Sprite-Bone Rig Builder
 *
 * Assembles high-res transparent painted PNG parts (or a single Sprite Atlas PNG
 * with `crop: [sx, sy, sw, sh]`) onto Standard Rig v1 hierarchical bones
 * (`root -> hip -> spine -> chest -> neck -> head -> face_anchor`), enabling
 * 60fps commercial-grade illustration quality with breathing, head turn/nod,
 * secondary prop sway, and full H5/MP4 export parity.
 *
 * Usage:
 *   node tools/vf-sprite-rig.mjs --demo examples/spine-live2d-showcase.json
 */

import fs from "node:fs";
import path from "node:path";

export function buildSpriteCharacterSymbol({ id, parts, skeleton, defaultRigParams = {}, lipSyncSpeaker = null }) {
  return {
    id,
    duration: 4,
    ...(lipSyncSpeaker ? { lip_sync_speaker: lipSyncSpeaker } : {}),
    skeleton: skeleton || {
      standard: "vectorfilm.rig/v1",
      auto_breath: true,
      bones: [
        { id: "root", parent: null, x: 0, y: 0, rot: 0, len: 20 },
        { id: "hip", parent: "root", x: 0, y: -60, rot: 0, len: 30 },
        { id: "spine", parent: "hip", x: 0, y: -55, rot: 0, len: 30 },
        { id: "chest", parent: "spine", x: 0, y: -55, rot: 0, len: 32 },
        { id: "neck", parent: "chest", x: 0, y: -42, rot: 0, len: 18 },
        { id: "head", parent: "neck", x: 0, y: -22, rot: 0, len: 45 },
        { id: "face_anchor", parent: "head", x: 0, y: -32, rot: 0, len: 16 },
        { id: "arm_r", parent: "chest", x: 56, y: -12, rot: 0, len: 54 },
      ],
    },
    default_rig_params: {
      head_yaw: 0,
      head_pitch: 0,
      eye_open_l: 1,
      eye_open_r: 1,
      mouth_open: 0,
      mouth_smile: 0.3,
      auto_blink: 1,
      ...defaultRigParams,
    },
    layers: parts.map((p, idx) => ({
      id: p.id,
      visibility: { from: 0, to: 4 },
      ...(p.bone_bind ? { bone_bind: p.bone_bind } : {}),
      ...(p.face_bind ? { face_bind: p.face_bind } : {}),
      ...(p.image ? { image: p.image } : {}),
      ...(p.vector_shape ? { vector_shape: p.vector_shape } : {}),
      cel_shade: false,
      transform: {
        position: p.position || [0, 0],
        scale: p.scale || [1, 1],
        rotation: p.rotation ?? 0,
        opacity: p.opacity ?? 1,
        z: p.z ?? idx,
        ...(p.pivot ? { pivot: p.pivot } : {}),
      },
    })),
  };
}

// CLI Demo Builder: creates a 12s live HD Spine/Live2D showcase using existing HD painted PNG assets
if (process.argv.includes("--demo")) {
  const outIdx = process.argv.indexOf("--demo");
  const outPath = path.resolve(process.argv[outIdx + 1] || "examples/spine-live2d-showcase.json");

  const swHdSymbol = buildSpriteCharacterSymbol({
    id: "snow_white_spine_hd",
    lipSyncSpeaker: "narrator",
    parts: [
      {
        id: "ground_shadow",
        bone_bind: "root",
        vector_shape: {
          d: "M -95,-4 C -95,-18 95,-18 95,-4 C 95,12 -95,12 -95,-4 Z",
          fill: { kind: "radial_gradient", center: [0, -4], radius: 95, color_inner: [8, 12, 22, 130], color_outer: [8, 12, 22, 0] },
        },
        z: 1,
      },
      {
        id: "torso_hd",
        bone_bind: "chest",
        image: { source: "assets/sw_torso_hd.png", width: 222, height: 256, anchor: [0.5, 0.92] },
        position: [0, 0],
        z: 5,
      },
      {
        id: "head_hd",
        bone_bind: "head",
        face_bind: "face_anchor",
        image: { source: "assets/sw_head_hd.png", width: 232, height: 236, anchor: [0.5, 0.86] },
        position: [0, -206],
        z: 8,
      },
      {
        id: "apple_prop_hd",
        bone_bind: "arm_r",
        image: { source: "assets/apple_hd.png", width: 78, height: 96, anchor: [0.5, 0.5] },
        position: [92, -134],
        z: 12,
      },
    ],
  });

  const proj = {
    schema: "vectorfilm.scene/v0",
    project: "spine-live2d-showcase",
    duration: 12,
    canvas: { width: 1280, height: 720, background: [10, 14, 24, 255] },
    assets: [],
    audio: [
      {
        id: "bgm_score",
        label: "交响配乐",
        kind: "bgm",
        source: "audio/snow-white-20shot-cinema/bgm_score.mp3",
        start: 0,
        duration: 12,
        volume: 0.42,
        fade_in: 1.0,
        fade_out: 1.8,
      },
    ],
    style_profile: { stroke_scale: 1, force_ink: false, default_cel_shade: false, grain: 0.04, bloom: 0.14 },
    symbols: [swHdSymbol],
    shots: [
      {
        id: "s01_spine_forest_wide",
        start: 0,
        duration: 6,
        camera: {
          position: { keyframes: [[0, [0, 0]], [6, [18, -12], "ease_in_out"]] },
          zoom: { keyframes: [[0, 1.0], [6, 1.08, "ease_in_out"]] },
        },
        post_process: { vignette: 0.32, bloom: 0.14 },
        layers: [
          {
            id: "bg_forest_hd",
            visibility: { from: 0, to: 6 },
            image: { source: "assets/bg_enchanted_forest.png", width: 1420, height: 800, anchor: [0.5, 0.5] },
            transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: -20 },
          },
          {
            id: "god_rays",
            visibility: { from: 0, to: 6 },
            god_rays: { origin: [-280, -380], count: 5, spread: 0.55, length: 950, width: 85, color: [255, 232, 175, 42] },
            transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: -8 },
          },
          {
            id: "sw_spine_actor",
            visibility: { from: 0, to: 6 },
            symbol_instance: {
              symbol: "snow_white_spine_hd",
              rig_params: {
                head_yaw: { keyframes: [[0, -0.35], [2.4, 0.4, "ease_in_out"], [4.8, -0.15, "ease_in_out"], [6, 0.2]] },
                head_pitch: { keyframes: [[0, 0.1], [3, -0.25, "ease_in_out"], [6, 0.05]] },
                bone_arm_r_rot: { keyframes: [[0, -8], [2, 10, "ease_in_out"], [4, -6, "ease_in_out"], [6, 8]] },
              },
            },
            transform: { position: [0, 290], scale: [1.18, 1.18], rotation: 0, opacity: 1, z: 10 },
          },
          {
            id: "petals",
            visibility: { from: 0, to: 6 },
            weather: { kind: "snow", intensity: 0.45, wind: -45, color: [255, 230, 220, 175] },
            transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 25 },
          },
          {
            id: "sub_01",
            visibility: { from: 0, to: 6 },
            screen_space: true,
            text: { content: "Spine / Live2D 路线：原画级高清透明部件直绑 Standard Rig v1 骨骼", font_size: 24, color: [255, 250, 240, 255], stroke_color: [10, 12, 20, 220], stroke_width: 4, align: "center" },
            transform: { position: [640, 668], scale: [1, 1], rotation: 0, opacity: 1, z: 60 },
          },
        ],
      },
      {
        id: "s02_spine_closeup",
        start: 6,
        duration: 6,
        camera: {
          position: { keyframes: [[0, [0, -105]], [6, [12, -118], "ease_in_out"]] },
          zoom: { keyframes: [[0, 1.55], [6, 1.72, "ease_in_out"]] },
        },
        post_process: { vignette: 0.36, bloom: 0.18 },
        layers: [
          {
            id: "bg_forest_hd_cu",
            visibility: { from: 0, to: 6 },
            image: { source: "assets/bg_enchanted_forest.png", width: 1420, height: 800, anchor: [0.5, 0.5] },
            transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: -20 },
          },
          {
            id: "sw_spine_actor_cu",
            visibility: { from: 0, to: 6 },
            symbol_instance: {
              symbol: "snow_white_spine_hd",
              rig_params: {
                head_yaw: { keyframes: [[0, 0.3], [3, -0.45, "ease_in_out"], [6, 0.25, "ease_in_out"]] },
                head_pitch: { keyframes: [[0, -0.15], [3, 0.25, "ease_in_out"], [6, -0.1]] },
                bone_arm_r_rot: { keyframes: [[0, 14], [3, -12, "ease_in_out"], [6, 10]] },
              },
            },
            transform: { position: [0, 290], scale: [1.18, 1.18], rotation: 0, opacity: 1, z: 10 },
          },
          {
            id: "petals_cu",
            visibility: { from: 0, to: 6 },
            weather: { kind: "snow", intensity: 0.55, wind: -55, color: [255, 232, 224, 190] },
            transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 25 },
          },
          {
            id: "sub_02",
            visibility: { from: 0, to: 6 },
            screen_space: true,
            text: { content: "支持单张 Sprite Atlas 拼版裁切 (crop) · 60fps 预览 · 独立 H5 / MP4 一键导出", font_size: 24, color: [255, 250, 240, 255], stroke_color: [10, 12, 20, 220], stroke_width: 4, align: "center" },
            transform: { position: [640, 668], scale: [1, 1], rotation: 0, opacity: 1, z: 60 },
          },
        ],
      },
    ],
  };

  fs.writeFileSync(outPath, JSON.stringify(proj, null, 2), "utf8");
  console.log(`[vf-sprite-rig] Generated HD Spine/Live2D showcase -> ${outPath}`);
}
