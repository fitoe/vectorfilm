#!/usr/bin/env node
/**
 * VectorFilm Batch 1 Commercial Pure-Vector Benchmark Slice (`vf-build-batch1-benchmark.mjs`)
 *
 * Vertical Slice (4 ultra-detailed shots, ~19s) showcasing Route-A 100% Pure-Vector
 * Commercial Motion Graphics with all 6 Engine MG Primitives:
 *   1. True 2.5D Multi-Layer Parallax (`parallax: 0.15 .. 1.65`)
 *   2. Cinema Shot Transitions (`fade`, `iris`, `wipe_left`, `dissolve`)
 *   3. Staggered Elastic Entrances (`pop_up`, `slide_left`, `slide_right`, `scale_in`)
 *   4. Living Ambient Environment (`drift`, `sway`, `pulse`, `flicker`, `float`)
 *   5. Event Visual FX (`ripple`, `magic_rings`, `speed_lines`, `god_rays`, `spotlight`)
 *   6. Optical Depth-of-Field Bokeh (`focus_z` + `aperture`) + Weather & Particles
 *
 * Output: `batches/snow-white-batch1.json` (ready to preview or stitch with future batches!)
 */

import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { auditVectorFilmAsset } from "./vf-qa.mjs";

const outPath = path.resolve("batches/snow-white-batch1.json");
const solid = (c) => ({ kind: "solid", color: c });
const linGrad = (x0, y0, x1, y1, c0, c1) => ({ kind: "linear_gradient", start: [x0, y0], end: [x1, y1], color_start: c0, color_end: c1 });
const radGrad = (cx, cy, r, c0, c1) => ({ kind: "radial_gradient", center: [cx, cy], radius: r, color_inner: c0, color_outer: c1 });

function layer(id, d, fill, z, opts = {}) {
  return {
    id,
    ...(opts.screen_space ? { screen_space: true } : {}),
    ...(opts.parallax !== undefined ? { parallax: opts.parallax } : {}),
    ...(opts.entrance ? { entrance: opts.entrance } : {}),
    ...(opts.ambient ? { ambient: opts.ambient } : {}),
    ...(opts.blend_mode ? { blend_mode: opts.blend_mode } : {}),
    vector_shape: {
      d,
      ...(fill ? { fill } : {}),
      ...(opts.stroke ? { stroke: opts.stroke } : {}),
    },
    cel_shade: false,
    transform: {
      position: opts.pos || [0, 0],
      pivot: opts.pivot || [0, 0],
      scale: opts.scale || [1, 1],
      rotation: opts.rot || 0,
      opacity: opts.opacity ?? 1,
      z,
    },
  };
}

function subLayers(shotId, text) {
  return [
    {
      id: `${shotId}_sub_bg`,
      screen_space: true,
      vector_shape: {
        d: "M 130,636 Q 130,626 144,626 L 1136,626 Q 1150,626 1150,636 L 1150,694 Q 1150,704 1136,704 L 144,704 Q 130,704 130,694 Z",
        fill: solid([8, 10, 18, 182]),
      },
      transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 90 },
    },
    {
      id: `${shotId}_sub`,
      screen_space: true,
      anchor: "center",
      text: {
        content: text,
        font_size: 21,
        max_width: 980,
        line_height: 1.32,
        color: [255, 252, 245, 255],
        stroke_color: [8, 10, 18, 225],
        stroke_width: 3,
        align: "center",
      },
      transform: { position: [640, 665], scale: [1, 1], rotation: 0, opacity: 1, z: 95 },
    },
  ];
}

// Helper: 6-pointed crystalline snowflake SVG path centered at (0,0)
function snowflakePath(r = 32) {
  const pts = [];
  for (let i = 0; i < 6; i++) {
    const a = (i * Math.PI) / 3;
    const x2 = Math.cos(a) * r, y2 = Math.sin(a) * r;
    const xm = Math.cos(a) * r * 0.62, ym = Math.sin(a) * r * 0.62;
    const a1 = a + 0.55, a2 = a - 0.55;
    pts.push(`M 0,0 L ${x2.toFixed(1)},${y2.toFixed(1)}`);
    pts.push(`M ${xm.toFixed(1)},${ym.toFixed(1)} L ${(xm + Math.cos(a1) * r * 0.28).toFixed(1)},${(ym + Math.sin(a1) * r * 0.28).toFixed(1)}`);
    pts.push(`M ${xm.toFixed(1)},${ym.toFixed(1)} L ${(xm + Math.cos(a2) * r * 0.28).toFixed(1)},${(ym + Math.sin(a2) * r * 0.28).toFixed(1)}`);
  }
  return pts.join(" ");
}

// Helper: jagged pine tree silhouette path centered at base (x, yBase)
function pinePath(x, yBase, h, w) {
  const yTop = yBase - h;
  return [
    `M ${x},${yTop}`,
    `L ${x + w * 0.28},${yTop + h * 0.28} L ${x + w * 0.14},${yTop + h * 0.28}`,
    `L ${x + w * 0.42},${yTop + h * 0.58} L ${x + w * 0.22},${yTop + h * 0.58}`,
    `L ${x + w * 0.52},${yBase} L ${x - w * 0.52},${yBase}`,
    `L ${x - w * 0.22},${yTop + h * 0.58} L ${x - w * 0.42},${yTop + h * 0.58}`,
    `L ${x - w * 0.14},${yTop + h * 0.28} L ${x - w * 0.28},${yTop + h * 0.28} Z`,
  ].join(" ");
}

// ═════════════════════════════════════════════════════════════════════════════
// SHOT 1: WINTER PALACE WINDOW — 5-Layer 2.5D Parallax + Aurora + Castle + Snow
// ═════════════════════════════════════════════════════════════════════════════
const s1Dur = 4.8;
const s1Layers = [
  layer("s1_sky", "M -200,-100 L 1480,-100 L 1480,820 L -200,820 Z", linGrad(640, 0, 640, 720, [14, 24, 54, 255], [68, 92, 148, 255]), -40, { parallax: 0.05 }),
  // Glowing Aurora Ribbon drifting across the winter sky
  layer("s1_aurora", "M -120,160 Q 260,60 640,140 T 1420,110 L 1420,270 Q 1000,190 640,250 T -120,240 Z",
    linGrad(0, 80, 1280, 260, [92, 224, 212, 58], [164, 126, 242, 48]), -36, { parallax: 0.14, ambient: { kind: "drift", amp: 14 }, blend_mode: "screen" }),
  // Full moon + soft concentric glow
  layer("s1_moon_halo", "M 770,155 A 175,175 0 1 0 1120,155 A 175,175 0 1 0 770,155 Z",
    radGrad(945, 155, 175, [255, 248, 220, 165], [255, 248, 220, 0]), -34, { parallax: 0.18, ambient: { kind: "pulse", amp: 5, freq: 1.3 } }),
  layer("s1_moon", "M 897,155 A 48,48 0 1 0 993,155 A 48,48 0 1 0 897,155 Z", solid([255, 252, 236, 255]), -33, { parallax: 0.18 }),
  // Distant alpine peaks (parallax 0.28)
  layer("s1_peaks_far", "M -140,460 L 140,250 L 380,380 L 660,210 L 940,350 L 1220,230 L 1440,420 L 1440,720 L -140,720 Z",
    linGrad(0, 210, 0, 560, [62, 86, 138, 255], [32, 46, 82, 255]), -28, { parallax: 0.28 }),
  layer("s1_peaks_snow", "M 140,250 L 210,300 L 165,294 L 140,320 L 106,292 Z M 660,210 L 745,274 L 690,268 L 656,298 L 608,264 Z M 1220,230 L 1292,292 L 1244,284 L 1212,312 L 1172,276 Z",
    solid([228, 238, 255, 185]), -27, { parallax: 0.28 }),
  // Fairytale Gothic Castle Silhouette on snowy ridge (parallax 0.44 + staggered pop-in!)
  layer("s1_castle", "M 420,450 L 420,330 L 444,268 L 468,330 L 468,364 L 512,364 L 512,296 L 542,226 L 572,296 L 572,356 L 616,356 L 616,314 L 642,258 L 668,314 L 668,450 Z",
    linGrad(540, 226, 540, 450, [36, 48, 86, 255], [22, 30, 58, 255]), -22, { parallax: 0.44, entrance: { kind: "fade_up", delay: 0.15, duration: 0.8, dist: 24 } }),
  layer("s1_castle_lights", "M 438,342 L 450,342 L 450,362 L 438,362 Z M 534,312 L 550,312 L 550,338 L 534,338 Z M 636,334 L 648,334 L 648,354 L 636,354 Z",
    solid([255, 224, 134, 240]), -21, { parallax: 0.44, ambient: { kind: "flicker", freq: 1.6 } }),
  // Midground rolling snow hills & swaying pine groves (parallax 0.68)
  layer("s1_hill_mid", "M -160,510 Q 240,420 640,478 T 1440,460 L 1440,720 L -160,720 Z",
    linGrad(0, 430, 0, 720, [226, 236, 252, 255], [166, 186, 218, 255]), -16, { parallax: 0.68 }),
  layer("s1_pine_1", pinePath(240, 520, 175, 92), solid([24, 42, 68, 240]), -14, { parallax: 0.72, pivot: [240, 520], ambient: { kind: "sway", amp: 2.2, freq: 1.1 } }),
  layer("s1_pine_2", pinePath(330, 535, 145, 76), solid([30, 52, 82, 235]), -13, { parallax: 0.75, pivot: [330, 535], ambient: { kind: "sway", amp: 2.6, freq: 1.3, phase: 1.1 } }),
  layer("s1_pine_3", pinePath(970, 525, 185, 98), solid([24, 42, 68, 240]), -14, { parallax: 0.72, pivot: [970, 525], ambient: { kind: "sway", amp: 2.4, freq: 1.0, phase: 2.0 } }),
  // Volumetric Moonlight God Rays streaming through the window!
  { id: "s1_god_rays", god_rays: { origin: [940, 130], ray_count: 6, length: 920, angle_deg: 132, spread_deg: 36, color: [224, 240, 255, 68] }, transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: -6 } },
  // Foreground Ornate Gothic Ebony Window Arch (parallax 1.25 — rich depth framing!)
  layer("s1_window_wall", "M -240,-120 L 1520,-120 L 1520,840 L -240,840 Z M 230,540 L 230,240 C 230,68 1050,68 1050,240 L 1050,540 Z",
    linGrad(0, 0, 0, 720, [26, 20, 34, 255], [14, 10, 20, 255]), 12, { parallax: 1.25 }),
  layer("s1_window_trim", "M 230,540 L 230,240 C 230,68 1050,68 1050,240 L 1050,540 Z", null, 14,
    { parallax: 1.25, stroke: { color: [198, 156, 72, 190], width: 5, ink: false } }),
  layer("s1_sill_snow", "M 220,536 Q 430,508 640,530 T 1060,528 L 1060,554 L 220,554 Z", solid([244, 248, 255, 255]), 16, { parallax: 1.25 }),
  // Live layered snowfall weather + soft spotlight vignette
  { id: "s1_snow", weather: { kind: "snow", intensity: 0.72, wind: -54, color: [248, 252, 255, 215] }, transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 22 } },
  { id: "s1_vignette", screen_space: true, fx: { kind: "spotlight", x: 640, y: 310, radius: 520, color: [8, 10, 22, 165] }, transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 40 } },
  ...subLayers("s1", "从前，凛冬皇宫的乌木窗前，王后正凝望漫天飞雪缝制冬衣。"),
];

// ═════════════════════════════════════════════════════════════════════════════
// SHOT 2: MACRO INSERT — Three Crimson Drops Blooming with Concentric Ripples
// ═════════════════════════════════════════════════════════════════════════════
const s2Dur = 4.6;
const s2Layers = [
  layer("s2_snow_bg", "M -120,-80 L 1400,-80 L 1400,800 L -120,800 Z", radGrad(640, 340, 740, [252, 254, 255, 255], [186, 206, 234, 255]), -30),
  layer("s2_ebony_top", "M -120,-80 L 1400,-80 L 1400,88 L -120,88 Z", linGrad(0, 0, 0, 88, [20, 16, 28, 255], [38, 28, 48, 255]), -10),
  // 5 ornate crystalline hexagonal snowflakes rotating softly across the snowfield
  ...[
    [220, 220, 44, 0.05], [1040, 200, 52, 0.18], [320, 480, 36, 0.3], [960, 460, 46, 0.42], [640, 180, 32, 0.55],
  ].map(([x, y, r, del], i) => layer(`s2_flake_${i}`, snowflakePath(r), null, -15 + i, {
    pos: [x, y],
    stroke: { color: [164, 194, 232, 155], width: 2.2, ink: false },
    entrance: { kind: "scale_in", delay: del, duration: 0.55 },
    ambient: { kind: "sway", amp: 14, freq: 0.7 + i * 0.1, phase: i },
  })),
  // Gleaming golden needle entering from top-right with crimson thread
  layer("s2_needle", "M 640,126 L 980,44 L 986,58 L 644,132 Z", linGrad(640, 126, 980, 44, [255, 238, 164, 255], [184, 132, 38, 255]), 12,
    { entrance: { kind: "slide_left", delay: 0.1, duration: 0.6, dist: 180 }, ambient: { kind: "float", amp: 3.5, freq: 2.2 } }),
  layer("s2_thread", "M 940,56 C 1060,96 1040,192 1260,210", null, 11,
    { stroke: { color: [204, 34, 52, 230], width: 3.5, ink: false }, entrance: { kind: "slide_left", delay: 0.1, duration: 0.6, dist: 180 } }),
  // 3 Glossy Crimson Droplets + Expanding Concentric Ripple FX!
  ...[
    [430, 350, 0.45], [640, 410, 1.35], [845, 340, 2.25],
  ].flatMap(([x, y, st], idx) => {
    const ed = Number((st + 0.52).toFixed(2));
    return [
      {
        id: `s2_ripple_${idx}`,
        fx: { kind: "ripple", x, y, rings: 3, max_radius: 135, delay: ed, period: 1.9, width: 3.6, aspect: 0.56, color: [216, 36, 56, 220] },
        transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 4 + idx },
      },
      {
        id: `s2_drop_${idx}`,
        vector_shape: {
          d: "M 0,-28 C 16,-8 22,12 0,24 C -22,12 -16,-8 0,-28 Z",
          fill: radGrad(-5, -4, 26, [252, 68, 86, 255], [148, 14, 30, 255]),
        },
        transform: {
          position: { keyframes: [[0, [x, 120]], [st, [x, 120]], [ed, [x, y], "ease_in"], [s2Dur, [x, y]]] },
          scale: { keyframes: [[0, [0.3, 0.3]], [st, [0.75, 1.35]], [ed, [1.65, 0.95], "ease_out"], [s2Dur, [1.85, 1.05]]] },
          rotation: 0,
          opacity: { keyframes: [[0, 0], [st, 1], [s2Dur, 1]] },
          z: 8 + idx,
        },
      },
      layer(`s2_drop_hl_${idx}`, "M -6,-4 A 4,6 0 1 0 2,-4 A 4,6 0 1 0 -6,-4 Z", solid([255, 232, 236, 200]), 12 + idx, {
        pos: [x, y], entrance: { kind: "scale_in", delay: ed, duration: 0.25 },
      }),
    ];
  }),
  { id: "s2_vignette", screen_space: true, fx: { kind: "spotlight", x: 640, y: 360, radius: 560, color: [24, 34, 58, 120] }, transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 40 } },
  ...subLayers("s2", "三滴鲜血坠落白雪，绽开殷红涟漪——她许愿生下白雪公主。"),
];

// ═════════════════════════════════════════════════════════════════════════════
// SHOT 3: ORNATE MAGIC MIRROR AWAKENING — Arcane Rings, Flickering Sconces & Queen Silhouette
// ═════════════════════════════════════════════════════════════════════════════
const s3Dur = 4.8;
const s3Layers = [
  layer("s3_hall_bg", "M -180,-80 L 1460,-80 L 1460,800 L -180,800 Z", radGrad(760, 300, 680, [56, 24, 92, 255], [14, 6, 26, 255]), -36, { parallax: 0.2 }),
  // Vaulted Gothic Pillars
  layer("s3_pillars", "M 60,-40 L 142,-40 L 142,640 L 60,640 Z M 1138,-40 L 1220,-40 L 1220,640 L 1138,640 Z",
    linGrad(0, 0, 0, 640, [74, 36, 112, 255], [24, 10, 40, 255]), -24, { parallax: 0.65 }),
  // Twin Flickering Golden Palace Sconces
  layer("s3_flame_l", "M 170,220 A 95,95 0 1 0 360,220 A 95,95 0 1 0 170,220 Z",
    radGrad(265, 220, 95, [255, 198, 92, 160], [255, 148, 42, 0]), -20, { parallax: 0.72, ambient: { kind: "flicker", freq: 1.9 }, blend_mode: "screen" }),
  layer("s3_flame_r", "M 970,220 A 95,95 0 1 0 1160,220 A 95,95 0 1 0 970,220 Z",
    radGrad(1065, 220, 95, [255, 198, 92, 160], [255, 148, 42, 0]), -20, { parallax: 0.72, ambient: { kind: "flicker", freq: 2.3, phase: 1.4 }, blend_mode: "screen" }),
  layer("s3_carpet", "M -120,546 L 1400,546 L 1400,740 L -120,740 Z", linGrad(640, 546, 640, 740, [118, 22, 48, 255], [42, 8, 20, 255]), -16, { parallax: 0.9 }),
  // Ornate Baroque Magic Mirror + Rotating Arcane Rings FX!
  layer("s3_mirror_aura", "M 490,295 A 280,290 0 1 0 1050,295 A 280,290 0 1 0 490,295 Z",
    radGrad(770, 295, 285, [82, 248, 208, 135], [82, 248, 208, 0]), -12, { parallax: 0.95, ambient: { kind: "pulse", amp: 7, freq: 1.8 }, blend_mode: "screen" }),
  { id: "s3_magic_rings", fx: { kind: "magic_rings", x: 770, y: 295, radius: 195, color: [128, 255, 224, 210] }, transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: -10 } },
  layer("s3_mirror_frame", "M 612,84 C 612,10 928,10 928,84 L 928,488 C 928,556 612,556 612,488 Z",
    linGrad(612, 30, 928, 530, [252, 214, 102, 255], [142, 92, 24, 255]), -6, { parallax: 0.96, entrance: { kind: "scale_in", delay: 0.08, duration: 0.55 } }),
  layer("s3_mirror_crown", "M 720,38 L 742,4 L 770,26 L 798,4 L 820,38 Z", solid([254, 224, 118, 255]), -5, { parallax: 0.96 }),
  layer("s3_mirror_glass", "M 642,104 C 642,50 898,50 898,104 L 898,468 C 898,522 642,522 642,468 Z",
    radGrad(770, 274, 220, [138, 255, 228, 245], [16, 54, 68, 255]), -4, { parallax: 0.96 }),
  layer("s3_spirit_face", "M 770,178 C 718,178 696,238 712,302 C 728,360 812,360 828,302 C 844,238 822,178 770,178 Z",
    radGrad(770, 266, 98, [224, 255, 248, 195], [76, 224, 196, 0]), -2, { parallax: 0.96, ambient: { kind: "float", amp: 7, freq: 2.1 } }),
  layer("s3_spirit_eyes", "M 734,254 Q 748,244 760,254 Q 748,262 734,254 Z M 780,254 Q 792,244 806,254 Q 792,262 780,254 Z",
    solid([255, 255, 255, 235]), -1, { parallax: 0.96, ambient: { kind: "pulse", amp: 6, freq: 2.5 } }),
  { id: "s3_sparks", particles: { seed: 333, rate: 22, lifetime: 3.4, spread: [240, 360], velocity: [0, -34], velocity_jitter: [22, 16], gravity: [0, 0], color: [152, 255, 230, 235], size: 3.4, scale_range: [0.5, 1.4] }, transform: { position: [770, 300], scale: [1, 1], rotation: 0, opacity: 1, z: 2 } },
  // Dramatic Rim-Lit Silhouette of Evil Queen in Left Foreground (parallax 1.24!)
  layer("s3_queen_sil", "M 210,630 L 252,374 L 222,350 C 206,304 268,266 302,298 L 328,256 L 340,282 L 358,248 L 368,284 L 386,258 L 384,306 C 402,326 394,362 372,380 L 448,630 Z",
    linGrad(210, 250, 430, 620, [26, 12, 42, 255], [14, 6, 24, 255]), 18,
    { parallax: 1.24, entrance: { kind: "slide_right", delay: 0.2, duration: 0.7, dist: 120 }, stroke: { color: [118, 248, 218, 175], width: 2.8, ink: false }, ambient: { kind: "float", amp: 3, freq: 1.4 } }),
  { id: "s3_vignette", screen_space: true, fx: { kind: "spotlight", x: 740, y: 310, radius: 540, color: [8, 4, 18, 180] }, transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 40 } },
  ...subLayers("s3", "新王后凝视翡翠魔镜：「魔镜啊魔镜，谁是世上最美的女人？」"),
];

// ═════════════════════════════════════════════════════════════════════════════
// SHOT 4: MIDNIGHT FOREST PARALLAX CHASE — 3 Depth Planes + Speed Lines + Silhouette
// ═════════════════════════════════════════════════════════════════════════════
const s4Dur = 4.6;
const s4Layers = [
  layer("s4_sky", "M -240,-100 L 1560,-100 L 1560,820 L -240,820 Z", linGrad(640, 0, 640, 720, [10, 20, 42, 255], [26, 52, 74, 255]), -40, { parallax: 0.08 }),
  layer("s4_moon_halo", "M 780,120 A 150,150 0 1 0 1080,120 A 150,150 0 1 0 780,120 Z",
    radGrad(930, 120, 150, [206, 236, 255, 175], [206, 236, 255, 0]), -36, { parallax: 0.16 }),
  layer("s4_moon", "M 886,120 A 44,44 0 1 0 974,120 A 44,44 0 1 0 886,120 Z", solid([238, 248, 255, 255]), -35, { parallax: 0.16 }),
  // Far forest ridge drifting slowly (parallax 0.42)
  layer("s4_trees_far", [120, 320, 520, 740, 960, 1180, 1400].map((x, i) => pinePath(x, 540, 260 + (i % 3) * 45, 120)).join(" "),
    solid([18, 38, 56, 240]), -24, { parallax: 0.42, ambient: { kind: "drift", amp: -28 } }),
  layer("s4_mist", "M -240,390 Q 320,330 680,390 T 1560,360 L 1560,640 L -240,640 Z",
    linGrad(0, 340, 0, 640, [128, 186, 212, 72], [12, 24, 38, 0]), -16, { parallax: 0.7, ambient: { kind: "drift", amp: -55 } }),
  // Midground pines (parallax 0.85)
  layer("s4_trees_mid", [80, 390, 710, 1040, 1360, 1680].map((x, i) => pinePath(x, 595, 340 + (i % 2) * 60, 148)).join(" "),
    solid([12, 26, 38, 250]), -12, { parallax: 0.85, ambient: { kind: "drift", amp: -95 } }),
  layer("s4_floor", "M -240,548 L 1560,548 L 1560,760 L -240,760 Z", linGrad(0, 548, 0, 760, [20, 42, 44, 255], [8, 14, 22, 255]), -8, { parallax: 1.0 }),
  // High-Energy Anime Speed Lines FX!
  { id: "s4_speed_lines", screen_space: true, fx: { kind: "speed_lines", count: 26, color: [196, 232, 255, 195] }, transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 4 } },
  // Iconic Stylized Silhouette of Snow White Sprinting (clean motion-graphics silhouette + streaming crimson cape!)
  layer("s4_sw_cape", "M -18,-192 C -78,-182 -128,-146 -156,-110 C -106,-106 -62,-124 -16,-142 Z",
    linGrad(-156, -150, -16, -150, [164, 24, 42, 255], [224, 48, 68, 255]), 10, {
      pos: { keyframes: [[0, [340, 565]], [s4Dur, [900, 565], "ease_in_out"]] },
      ambient: { kind: "sway", amp: 6, freq: 9.5 },
    }),
  layer("s4_sw_body", "M -6,-236 A 26,26 0 1 0 46,-236 A 26,26 0 1 0 -6,-236 Z M 8,-206 C 36,-198 48,-156 38,-112 L 82,-22 L 18,-14 L -38,-46 L -14,-118 C -24,-158 -16,-196 8,-206 Z",
    linGrad(0, -260, 40, -10, [48, 86, 168, 255], [244, 198, 84, 255]), 12, {
      pos: { keyframes: [[0, [340, 565]], [s4Dur, [900, 565], "ease_in_out"]] },
      stroke: { color: [212, 238, 255, 165], width: 2.2, ink: false },
      ambient: { kind: "float", amp: 9, freq: 11.5 },
    }),
  layer("s4_sw_ribbon", "M -2,-256 C -22,-272 -42,-260 -52,-248 C -30,-244 -14,-248 -2,-256 Z", solid([224, 48, 68, 255]), 13, {
    pos: { keyframes: [[0, [340, 565]], [s4Dur, [900, 565], "ease_in_out"]] },
    ambient: { kind: "float", amp: 9, freq: 11.5 },
  }),
  // Foreground Dark Tree Trunks Whipping Past with Optical Depth-of-Field Bokeh (z=36, parallax 1.65!)
  layer("s4_fg_trunks", "M 180,-80 L 246,-80 L 270,780 L 154,780 Z M 860,-80 L 940,-80 L 968,780 L 832,780 Z M 1520,-80 L 1600,-80 L 1628,780 L 1492,780 Z",
    solid([6, 10, 18, 250]), 36, { parallax: 1.65, ambient: { kind: "drift", amp: -260 } }),
  { id: "s4_fireflies", particles: { seed: 444, rate: 20, lifetime: 3.2, spread: [1280, 460], velocity: [-160, -14], velocity_jitter: [45, 22], gravity: [0, 0], color: [168, 236, 255, 220], size: 3.2, scale_range: [0.6, 1.5] }, transform: { position: [640, 320], scale: [1, 1], rotation: 0, opacity: 1, z: 24 } },
  { id: "s4_vignette", screen_space: true, fx: { kind: "spotlight", x: 640, y: 340, radius: 520, color: [4, 8, 16, 175] }, transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 40 } },
  ...subLayers("s4", "暗夜密林中，白雪公主披着红斗篷在迷雾与树影间拼命奔逃！"),
];

const shots = [
  {
    id: "s01_winter_palace", start: 0, duration: s1Dur, ground_y: 585, background: [14, 24, 54, 255],
    transition_in: { kind: "fade", duration: 0.6 },
    camera: { position: { keyframes: [[0, [-60, 12]], [s1Dur, [68, -18], "ease_in_out"]] }, zoom: { keyframes: [[0, 1.0], [s1Dur, 1.14, "ease_in_out"]] } },
    layers: s1Layers,
  },
  {
    id: "s02_three_drops_ripple", start: s1Dur, duration: s2Dur, ground_y: 585, background: [236, 244, 254, 255],
    transition_in: { kind: "iris_circle", duration: 0.55 },
    camera: { position: { keyframes: [[0, [0, -10]], [s2Dur, [0, 12], "ease_in_out"]] }, zoom: { keyframes: [[0, 1.0], [s2Dur, 1.12, "ease_in_out"]] } },
    layers: s2Layers,
  },
  {
    id: "s03_mirror_awakening", start: s1Dur + s2Dur, duration: s3Dur, ground_y: 585, background: [20, 10, 36, 255],
    transition_in: { kind: "wipe_left", duration: 0.5 },
    camera: { position: { keyframes: [[0, [-40, 8]], [s3Dur, [56, -16], "ease_in_out"]] }, zoom: { keyframes: [[0, 1.02], [s3Dur, 1.16, "ease_in_out"]] } },
    layers: s3Layers,
  },
  {
    id: "s04_forest_chase_parallax", start: s1Dur + s2Dur + s3Dur, duration: s4Dur, ground_y: 585, background: [10, 20, 42, 255],
    transition_in: { kind: "fade", duration: 0.45 },
    camera: {
      position: { keyframes: [[0, [-80, 0]], [s4Dur, [95, -10], "ease_in_out"]] },
      zoom: { keyframes: [[0, 1.04], [s4Dur, 1.14, "ease_in_out"]] },
      focus_z: 12, aperture: 0.14,
      shake: { intensity: 2.2, freq: 14 },
    },
    layers: s4Layers,
  },
];

const totalDur = Number((s1Dur + s2Dur + s3Dur + s4Dur).toFixed(2));
const scene = {
  schema: "vectorfilm.scene/v0",
  project: "snow-white-batch1-benchmark",
  duration: totalDur,
  canvas: { width: 1280, height: 720, background: [14, 20, 42, 255] },
  assets: [],
  audio: [],
  style_profile: { stroke_scale: 1, force_ink: false, default_cel_shade: false, grain: 0.04, bloom: 0.16 },
  symbols: [],
  shots,
};

fs.mkdirSync(path.dirname(outPath), { recursive: true });
fs.writeFileSync(outPath, JSON.stringify(scene, null, 2), "utf8");

// Audio-First narration + orchestral BGM pass
if (fs.existsSync(path.resolve("tools/vf-audio-pipeline.mjs"))) {
  execFileSync("node", [path.resolve("tools/vf-audio-pipeline.mjs"), outPath], { stdio: "inherit" });
}

// Copy to examples/ too so it appears in Studio's project dropdown immediately!
const exPath = path.resolve("examples/snow-white-batch1-benchmark.json");
fs.copyFileSync(outPath, exPath);

const finalDoc = JSON.parse(fs.readFileSync(exPath, "utf8"));
const qa = auditVectorFilmAsset(finalDoc, { strictCore: true });
console.log(`[vf-batch1] QA Gate: ${qa.ok ? "PASS" : "FAIL"} (${qa.score}/100, errors=${qa.errors}, warnings=${qa.warnings})`);
if (!qa.ok) {
  for (const it of qa.issues) console.error(`  [${it.severity}] ${it.code} @ ${it.target}: ${it.message}`);
  process.exit(1);
}
console.log(`[vf-batch1] Benchmark Vertical Slice ready -> ${exPath}`);
