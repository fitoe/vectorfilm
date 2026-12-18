#!/usr/bin/env node
/**
 * VectorFilm Batch 2 Commercial Pure-Vector Benchmark (`vf-build-batch2.mjs`)
 *
 * Act II (4 ultra-detailed pure-vector MG shots, ~22s):
 *   - s05_cottage_lantern   : Glowing warm storybook cottage in midnight pines + hearth smoke + god rays
 *   - s06_seven_dwarfs_march: 7 silhouetted dwarfs with glowing mining lanterns marching in staggered rhythm
 *   - s07_poison_apple_macro: Iconic half-crimson/half-ivory poisoned apple macro + emerald magic rings & ripples
 *   - s08_glass_coffin_stars: Starlit mountain summit crystal glass coffin + aurora + starlight god rays
 *
 * Output: `batches/snow-white-batch2.json`
 */

import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { auditVectorFilmAsset } from "./vf-qa.mjs";

const outPath = path.resolve("batches/snow-white-batch2.json");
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
    vector_shape: { d, ...(fill ? { fill } : {}), ...(opts.stroke ? { stroke: opts.stroke } : {}) },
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
      id: `${shotId}_sub_bg`, screen_space: true,
      vector_shape: { d: "M 130,636 Q 130,626 144,626 L 1136,626 Q 1150,626 1150,636 L 1150,694 Q 1150,704 1136,704 L 144,704 Q 130,704 130,694 Z", fill: solid([8, 10, 18, 184]) },
      transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 90 },
    },
    {
      id: `${shotId}_sub`, screen_space: true, anchor: "center",
      text: { content: text, font_size: 21, max_width: 980, line_height: 1.32, color: [255, 252, 245, 255], stroke_color: [8, 10, 18, 225], stroke_width: 3, align: "center" },
      transform: { position: [640, 665], scale: [1, 1], rotation: 0, opacity: 1, z: 95 },
    },
  ];
}

function pinePath(x, yBase, h, w) {
  const yTop = yBase - h;
  return `M ${x},${yTop} L ${x + w * 0.28},${yTop + h * 0.28} L ${x + w * 0.14},${yTop + h * 0.28} L ${x + w * 0.42},${yTop + h * 0.58} L ${x + w * 0.22},${yTop + h * 0.58} L ${x + w * 0.52},${yBase} L ${x - w * 0.52},${yBase} L ${x - w * 0.22},${yTop + h * 0.58} L ${x - w * 0.42},${yTop + h * 0.58} L ${x - w * 0.14},${yTop + h * 0.28} L ${x - w * 0.28},${yTop + h * 0.28} Z`;
}

// ═════════════════════════════════════════════════════════════════════════════
// SHOT 5: WARM COTTAGE BEACON IN MIDNIGHT WOODS — Parallax + Smoke + God Rays
// ═════════════════════════════════════════════════════════════════════════════
const s5Dur = 5.2;
const s5Layers = [
  layer("s5_sky", "M -200,-100 L 1480,-100 L 1480,820 L -200,820 Z", linGrad(640, 0, 640, 720, [14, 24, 48, 255], [32, 54, 78, 255]), -40, { parallax: 0.08 }),
  layer("s5_moon", "M 200,115 A 40,40 0 1 0 280,115 A 40,40 0 1 0 200,115 Z", solid([246, 250, 232, 235]), -36, { parallax: 0.18 }),
  layer("s5_trees_far", [90, 260, 440, 860, 1040, 1210].map((x, i) => pinePath(x, 540, 260 + (i % 2) * 50, 128)).join(" "), solid([16, 32, 48, 245]), -26, { parallax: 0.45 }),
  // Warm golden hearth aura spilling out from the cottage
  layer("s5_cottage_aura", "M 350,390 A 290,260 0 1 0 930,390 A 290,260 0 1 0 350,390 Z",
    radGrad(640, 390, 290, [255, 198, 92, 165], [255, 152, 48, 0]), -18, { parallax: 0.95, ambient: { kind: "pulse", amp: 6, freq: 1.8 }, blend_mode: "screen" }),
  // Rising chimney smoke particles!
  { id: "s5_smoke", particles: { seed: 511, rate: 10, lifetime: 3.6, spread: [28, 16], velocity: [18, -56], velocity_jitter: [14, 10], gravity: [0, 0], color: [216, 224, 240, 125], size: 11, scale_range: [0.6, 2.2] }, transform: { position: [748, 206], scale: [1, 1], rotation: 0, opacity: 1, z: -14 } },
  // Detailed Timber Storybook Cottage
  layer("s5_chimney", "M 728,208 L 768,208 L 774,310 L 722,310 Z", solid([92, 54, 42, 255]), -12, { parallax: 0.96 }),
  layer("s5_body", "M 472,342 L 808,342 L 808,546 L 472,546 Z", linGrad(640, 342, 640, 546, [152, 98, 58, 255], [96, 58, 34, 255]), -10, { parallax: 0.96, entrance: { kind: "fade_up", delay: 0.08, duration: 0.55, dist: 18 } }),
  layer("s5_timbers", "M 472,342 L 808,342 L 808,354 L 472,354 Z M 472,444 L 808,444 L 808,454 L 472,454 Z M 634,342 L 646,342 L 646,546 L 634,546 Z", solid([74, 44, 26, 255]), -9, { parallax: 0.96 }),
  layer("s5_roof", "M 412,354 L 640,192 L 868,354 L 844,368 L 640,224 L 436,368 Z", linGrad(640, 192, 640, 368, [188, 66, 54, 255], [116, 36, 30, 255]), -8, { parallax: 0.96 }),
  layer("s5_roof_fill", "M 436,354 L 640,214 L 844,354 Z", linGrad(640, 214, 640, 354, [164, 54, 46, 255], [108, 34, 28, 255]), -9, { parallax: 0.96 }),
  // Glowing Warm Windows (ambient flicker!)
  layer("s5_wins", "M 518,386 L 592,386 L 592,454 L 518,454 Z M 688,386 L 762,386 L 762,454 L 688,454 Z",
    radGrad(640, 420, 140, [255, 246, 178, 255], [255, 196, 86, 255]), -7, { parallax: 0.96, ambient: { kind: "flicker", freq: 1.7 } }),
  layer("s5_door", "M 612,444 C 612,412 668,412 668,444 L 668,546 L 612,546 Z", linGrad(640, 412, 640, 546, [118, 68, 36, 255], [68, 38, 20, 255]), -7, { parallax: 0.96 }),
  // Rolling mossy meadow + golden garden path
  layer("s5_hill", "M -200,524 Q 320,486 640,522 T 1480,504 L 1480,760 L -200,760 Z", linGrad(0, 490, 0, 760, [26, 54, 48, 255], [12, 24, 26, 255]), -5, { parallax: 1.0 }),
  layer("s5_path", "M 616,544 C 600,590 540,620 460,720 L 660,720 C 668,620 666,580 664,544 Z", linGrad(640, 544, 560, 720, [224, 184, 112, 165], [116, 92, 64, 95]), -4, { parallax: 1.0 }),
  // Foreground framing dark pine silhouettes (parallax 1.45!)
  layer("s5_fg_trees", `${pinePath(70, 680, 420, 190)} ${pinePath(1220, 680, 440, 200)}`, solid([8, 16, 24, 248]), 20, { parallax: 1.45 }),
  { id: "s5_fireflies", particles: { seed: 522, rate: 18, lifetime: 4.0, spread: [920, 380], velocity: [0, -16], velocity_jitter: [22, 16], gravity: [0, 0], color: [255, 226, 132, 230], size: 3.4, scale_range: [0.5, 1.5] }, transform: { position: [640, 360], scale: [1, 1], rotation: 0, opacity: 1, z: 16 } },
  { id: "s5_vignette", screen_space: true, fx: { kind: "spotlight", x: 640, y: 380, radius: 520, color: [6, 10, 20, 165] }, transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 40 } },
  ...subLayers("s5", "密林深处，一间亮着暖光的小木屋映入眼帘，疲惫的白雪公主终于找到归宿。"),
];

// ═════════════════════════════════════════════════════════════════════════════
// SHOT 6: SEVEN DWARFS LANTERN MARCH — Iconic Silhouettes + Glowing Lanterns
// ═════════════════════════════════════════════════════════════════════════════
const s6Dur = 5.4;
const dwarfPositions = [180, 310, 440, 570, 700, 830, 960];
const s6Layers = [
  layer("s6_sky", "M -200,-100 L 1480,-100 L 1480,820 L -200,820 Z", linGrad(640, 0, 640, 720, [24, 28, 62, 255], [96, 72, 108, 255]), -40, { parallax: 0.1 }),
  layer("s6_sunset_moon", "M 740,210 A 135,135 0 1 0 1010,210 A 135,135 0 1 0 740,210 Z",
    radGrad(875, 210, 135, [255, 224, 156, 195], [255, 164, 92, 0]), -36, { parallax: 0.2 }),
  layer("s6_far_ridge", "M -200,450 Q 220,310 620,400 T 1480,350 L 1480,740 L -200,740 Z", linGrad(0, 310, 0, 620, [48, 42, 78, 255], [26, 24, 48, 255]), -24, { parallax: 0.42 }),
  layer("s6_mid_ridge", "M -200,520 Q 340,460 680,500 T 1480,480 L 1480,740 L -200,740 Z", solid([22, 26, 44, 255]), -12, { parallax: 0.9 }),
  // 7 Silhouetted Dwarfs with Pointed Hats, Pickaxes & Glowing Golden Lanterns marching right!
  ...dwarfPositions.flatMap((dx, idx) => {
    const bobPhase = idx * 0.85;
    const xStart = dx - 90;
    const xEnd = dx + 130;
    const yBase = 524 + (idx % 2) * 8;
    const posKfs = { keyframes: [[0, [xStart, yBase]], [s6Dur, [xEnd, yBase], "linear"]] };
    return [
      // Lantern glow halo
      layer(`s6_d_glow_${idx}`, "M 34,-74 A 46,46 0 1 0 126,-74 A 46,46 0 1 0 34,-74 Z",
        radGrad(80, -74, 46, [255, 218, 108, 175], [255, 162, 48, 0]), 8,
        { pos: posKfs, ambient: { kind: "float", amp: 6, freq: 7.5, phase: bobPhase }, blend_mode: "screen" }),
      // Dwarf silhouette (pointed hat + beard + coat + pickaxe over shoulder)
      layer(`s6_d_body_${idx}`,
        "M -28,-132 C -20,-168 18,-178 44,-154 C 24,-146 32,-132 28,-120 C 36,-106 32,-88 18,-82 L 32,-16 L 12,-14 L 4,-42 L -8,-14 L -28,-16 L -22,-82 C -34,-94 -34,-116 -28,-132 Z M -54,-144 L 8,-102 L 4,-94 L -58,-136 Z",
        solid([18, 20, 34, 255]), 10,
        { pos: posKfs, ambient: { kind: "float", amp: 6, freq: 7.5, phase: bobPhase }, stroke: { color: [255, 214, 128, 130], width: 1.8, ink: false } }),
      // Golden lantern bulb held forward
      layer(`s6_d_lamp_${idx}`, "M 72,-82 L 88,-82 L 86,-64 L 74,-64 Z", solid([255, 242, 168, 255]), 12,
        { pos: posKfs, ambient: { kind: "float", amp: 6, freq: 7.5, phase: bobPhase } }),
    ];
  }),
  layer("s6_fg_grass", "M -200,564 Q 320,536 640,568 T 1480,552 L 1480,760 L -200,760 Z", solid([10, 12, 22, 255]), 22, { parallax: 1.38 }),
  { id: "s6_fireflies", particles: { seed: 633, rate: 16, lifetime: 3.8, spread: [1200, 360], velocity: [24, -18], velocity_jitter: [18, 14], gravity: [0, 0], color: [255, 218, 128, 215], size: 3.2, scale_range: [0.5, 1.4] }, transform: { position: [640, 360], scale: [1, 1], rotation: 0, opacity: 1, z: 24 } },
  ...subLayers("s6", "夜幕降临，七个挖矿归来的小矮人提着矿灯列队归家，热情收留了她。"),
];

// ═════════════════════════════════════════════════════════════════════════════
// SHOT 7: MACRO POISONED APPLE — Rotating Half-Red/Half-Ivory Apple + Toxic FX
// ═════════════════════════════════════════════════════════════════════════════
const s7Dur = 5.6;
const s7Layers = [
  layer("s7_bg", "M -120,-80 L 1400,-80 L 1400,800 L -120,800 Z", radGrad(640, 310, 620, [54, 18, 42, 255], [10, 6, 16, 255]), -36),
  layer("s7_toxic_aura", "M 360,310 A 280,280 0 1 0 920,310 A 280,280 0 1 0 360,310 Z",
    radGrad(640, 310, 280, [86, 242, 122, 145], [86, 242, 122, 0]), -20, { ambient: { kind: "pulse", amp: 8, freq: 2.0 }, blend_mode: "screen" }),
  // Rotating Arcane Toxic Rings + Expanding Poison Ripples!
  { id: "s7_rings", fx: { kind: "magic_rings", x: 640, y: 310, radius: 195, color: [108, 255, 142, 200] }, transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: -12 } },
  { id: "s7_ripple", fx: { kind: "ripple", x: 640, y: 310, rings: 3, max_radius: 250, delay: 0.4, period: 2.2, width: 3.4, aspect: 1.0, color: [112, 248, 138, 190] }, transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: -10 } },
  // Iconic Half-Crimson / Half-Ivory Poisoned Apple (staggered scale_in + gentle float & tilt!)
  layer("s7_app_red", "M 0,-118 C -98,-132 -150,-42 -130,54 C -110,136 -38,148 0,122 Z",
    linGrad(-130, -110, 0, 130, [246, 42, 62, 255], [138, 14, 28, 255]), 6,
    { pos: [640, 326], entrance: { kind: "scale_in", delay: 0.1, duration: 0.6 }, ambient: { kind: "float", amp: 10, freq: 1.8 } }),
  layer("s7_app_white", "M 0,-118 C 98,-132 150,-42 130,54 C 110,136 38,148 0,122 Z",
    linGrad(0, -110, 130, 130, [255, 252, 242, 255], [216, 206, 184, 255]), 6,
    { pos: [640, 326], entrance: { kind: "scale_in", delay: 0.1, duration: 0.6 }, ambient: { kind: "float", amp: 10, freq: 1.8 } }),
  layer("s7_app_shine", "M -84,-64 C -96,-28 -90,14 -72,34 C -64,12 -64,-28 -72,-64 Z", solid([255, 255, 255, 110]), 8,
    { pos: [640, 326], entrance: { kind: "scale_in", delay: 0.15, duration: 0.6 }, ambient: { kind: "float", amp: 10, freq: 1.8 } }),
  layer("s7_app_stem", "M -6,-116 C -4,-158 14,-176 26,-166 C 14,-152 8,-132 8,-116 Z", solid([92, 58, 34, 255]), 9,
    { pos: [640, 326], entrance: { kind: "scale_in", delay: 0.15, duration: 0.6 }, ambient: { kind: "float", amp: 10, freq: 1.8 } }),
  layer("s7_app_leaf", "M 10,-142 C 42,-176 92,-162 84,-132 C 58,-120 26,-126 10,-142 Z",
    linGrad(10, -166, 84, -126, [98, 212, 92, 255], [42, 118, 52, 255]), 9,
    { pos: [640, 326], entrance: { kind: "scale_in", delay: 0.2, duration: 0.6 }, ambient: { kind: "float", amp: 10, freq: 1.8 } }),
  { id: "s7_sparks", particles: { seed: 744, rate: 22, lifetime: 3.4, spread: [380, 340], velocity: [0, -36], velocity_jitter: [24, 18], gravity: [0, 0], color: [128, 255, 148, 225], size: 3.6, scale_range: [0.5, 1.5] }, transform: { position: [640, 310], scale: [1, 1], rotation: 0, opacity: 1, z: 14 } },
  { id: "s7_vignette", screen_space: true, fx: { kind: "spotlight", x: 640, y: 315, radius: 510, color: [6, 4, 12, 185] }, transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 40 } },
  ...subLayers("s7", "恶毒王后制出半红半白的剧毒苹果——公主咬下红半边，瞬间沉睡不醒。"),
];

// ═════════════════════════════════════════════════════════════════════════════
// SHOT 8: STARLIT MOUNTAIN GLASS COFFIN — Constellation Sky + Crystal Reflections
// ═════════════════════════════════════════════════════════════════════════════
const s8Dur = 5.4;
const s8Layers = [
  layer("s8_sky", "M -200,-100 L 1480,-100 L 1480,820 L -200,820 Z", linGrad(640, 0, 640, 720, [12, 20, 48, 255], [64, 84, 138, 255]), -40, { parallax: 0.08 }),
  layer("s8_aurora", "M -140,140 Q 280,50 640,126 T 1440,94 L 1440,224 Q 980,170 640,220 T -140,204 Z",
    linGrad(0, 60, 1280, 220, [132, 186, 255, 58], [212, 152, 248, 52]), -36, { parallax: 0.16, ambient: { kind: "drift", amp: 12 }, blend_mode: "screen" }),
  layer("s8_halo", "M 360,340 A 280,260 0 1 0 920,340 A 280,260 0 1 0 360,340 Z",
    radGrad(640, 340, 280, [212, 238, 255, 135], [212, 238, 255, 0]), -28, { parallax: 0.35, ambient: { kind: "pulse", amp: 6, freq: 1.5 }, blend_mode: "screen" }),
  { id: "s8_starlight", god_rays: { origin: [640, -60], ray_count: 6, length: 780, angle_deg: 90, spread_deg: 44, color: [216, 238, 255, 62] }, transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: -20 } },
  layer("s8_peaks", "M -200,520 L 160,320 L 420,440 L 640,380 L 880,430 L 1140,300 L 1480,500 L 1480,740 L -200,740 Z",
    linGrad(0, 300, 0, 640, [48, 66, 108, 255], [24, 34, 62, 255]), -18, { parallax: 0.48 }),
  layer("s8_summit", "M -200,530 Q 320,448 640,478 T 1480,530 L 1480,740 L -200,740 Z",
    linGrad(0, 450, 0, 740, [64, 96, 86, 255], [24, 42, 42, 255]), -12, { parallax: 0.92 }),
  // Stone pedestal + resting silhouette + Crystal Glass Coffin with luminous highlights!
  layer("s8_pedestal", "M 426,488 L 854,488 L 878,554 L 402,554 Z", linGrad(640, 488, 640, 554, [226, 232, 242, 255], [142, 152, 174, 255]), -4, { parallax: 1.0 }),
  layer("s8_sw_rest", "M 518,458 A 22,22 0 1 0 562,458 A 22,22 0 1 0 518,458 Z M 560,468 C 608,452 678,454 756,472 L 756,488 L 542,488 Z",
    linGrad(520, 444, 756, 488, [252, 234, 224, 255], [244, 202, 92, 255]), 2, { parallax: 1.0 }),
  layer("s8_coffin", "M 454,398 L 826,398 L 852,488 L 428,488 Z",
    linGrad(454, 398, 826, 488, [222, 246, 255, 130], [156, 214, 250, 78]), 8,
    { parallax: 1.0, stroke: { color: [240, 252, 255, 235], width: 2.6, ink: false } }),
  layer("s8_coffin_sheen", "M 508,402 L 568,402 L 528,484 L 468,484 Z M 692,402 L 732,402 L 692,484 L 652,484 Z", solid([255, 255, 255, 72]), 9, { parallax: 1.0 }),
  { id: "s8_stars", particles: { seed: 855, rate: 20, lifetime: 4.4, spread: [1160, 440], velocity: [0, -14], velocity_jitter: [14, 12], gravity: [0, 0], color: [255, 248, 212, 230], size: 3.2, scale_range: [0.5, 1.5] }, transform: { position: [640, 260], scale: [1, 1], rotation: 0, opacity: 1, z: 16 } },
  { id: "s8_vignette", screen_space: true, fx: { kind: "spotlight", x: 640, y: 380, radius: 540, color: [8, 12, 26, 155] }, transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 40 } },
  ...subLayers("s8", "小矮人们打造了一口透明玻璃棺，抬上星光笼罩的山巅日夜守护。"),
];

const shots = [
  {
    id: "s05_cottage_lantern", start: 0, duration: s5Dur, ground_y: 585, background: [14, 24, 48, 255],
    transition_in: { kind: "iris_circle", duration: 0.5 },
    camera: { position: { keyframes: [[0, [-50, 8]], [s5Dur, [54, -14], "ease_in_out"]] }, zoom: { keyframes: [[0, 1.0], [s5Dur, 1.14, "ease_in_out"]] } },
    layers: s5Layers,
  },
  {
    id: "s06_seven_dwarfs_march", start: s5Dur, duration: s6Dur, ground_y: 585, background: [24, 28, 62, 255],
    transition_in: { kind: "wipe_left", duration: 0.45 },
    camera: { position: { keyframes: [[0, [-65, 0]], [s6Dur, [75, -10], "ease_in_out"]] }, zoom: { keyframes: [[0, 1.02], [s6Dur, 1.1, "ease_in_out"]] } },
    layers: s6Layers,
  },
  {
    id: "s07_poison_apple_macro", start: s5Dur + s6Dur, duration: s7Dur, ground_y: 585, background: [18, 8, 22, 255],
    transition_in: { kind: "iris_circle", duration: 0.5 },
    camera: { position: { keyframes: [[0, [0, 8]], [s7Dur, [0, -10], "ease_in_out"]] }, zoom: { keyframes: [[0, 1.0], [s7Dur, 1.15, "ease_in_out"]] } },
    layers: s7Layers,
  },
  {
    id: "s08_glass_coffin_stars", start: s5Dur + s6Dur + s7Dur, duration: s8Dur, ground_y: 585, background: [12, 20, 48, 255],
    transition_in: { kind: "fade", duration: 0.55 },
    camera: { position: { keyframes: [[0, [0, 12]], [s8Dur, [0, -18], "ease_in_out"]] }, zoom: { keyframes: [[0, 1.02], [s8Dur, 1.16, "ease_in_out"]] } },
    layers: s8Layers,
  },
];

const totalDur = Number((s5Dur + s6Dur + s7Dur + s8Dur).toFixed(2));
const scene = {
  schema: "vectorfilm.scene/v0",
  project: "snow-white-batch2",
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
if (fs.existsSync(path.resolve("tools/vf-audio-pipeline.mjs"))) {
  execFileSync("node", [path.resolve("tools/vf-audio-pipeline.mjs"), outPath], { stdio: "inherit" });
}
const finalDoc = JSON.parse(fs.readFileSync(outPath, "utf8"));
const qa = auditVectorFilmAsset(finalDoc, { strictCore: true });
console.log(`[vf-batch2] QA Gate: ${qa.ok ? "PASS" : "FAIL"} (${qa.score}/100, errors=${qa.errors}, warnings=${qa.warnings})`);
if (!qa.ok) process.exit(1);
