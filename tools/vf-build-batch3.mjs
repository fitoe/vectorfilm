#!/usr/bin/env node
/**
 * VectorFilm Batch 3 Commercial Pure-Vector Finale (`vf-build-batch3.mjs`)
 *
 * Act III (3 ultra-detailed pure-vector MG shots, ~18s):
 *   - s09_prince_awakening    : Rose-gold dawn over summit + sunrise god rays + Prince & Snow White awakening
 *   - s10_iron_shoes_inferno  : Dramatic crimson/gold silhouette + heat ripples + speed lines + rising embers
 *   - s11_royal_wedding_finale: Sunlit marble cathedral arches + golden sunburst + celebrating couple & dwarfs + rose petals
 *
 * Output: `batches/snow-white-batch3.json`
 */

import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { auditVectorFilmAsset } from "./vf-qa.mjs";

const outPath = path.resolve("batches/snow-white-batch3.json");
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

// ═════════════════════════════════════════════════════════════════════════════
// SHOT 9: ROSE-GOLD DAWN AWAKENING — Sunrise God Rays + Golden Ripple + Couple
// ═════════════════════════════════════════════════════════════════════════════
const s9Dur = 5.6;
const s9Layers = [
  layer("s9_sky", "M -200,-100 L 1480,-100 L 1480,820 L -200,820 Z", linGrad(640, 0, 640, 720, [92, 68, 128, 255], [252, 178, 126, 255]), -40, { parallax: 0.1 }),
  layer("s9_sun_halo", "M 360,290 A 280,280 0 1 0 920,290 A 280,280 0 1 0 360,290 Z",
    radGrad(640, 290, 280, [255, 248, 206, 225], [255, 198, 122, 0]), -34, { parallax: 0.2, ambient: { kind: "pulse", amp: 8, freq: 1.6 }, blend_mode: "screen" }),
  layer("s9_sun", "M 564,290 A 76,76 0 1 0 716,290 A 76,76 0 1 0 564,290 Z", solid([255, 252, 228, 255]), -32, { parallax: 0.2 }),
  { id: "s9_rays", god_rays: { origin: [640, 290], ray_count: 7, length: 900, angle_deg: 90, spread_deg: 110, color: [255, 236, 176, 85] }, transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: -26 } },
  layer("s9_far_mtn", "M -200,510 L 160,310 L 440,430 L 640,360 L 900,420 L 1160,290 L 1480,480 L 1480,740 L -200,740 Z",
    linGrad(0, 290, 0, 620, [132, 92, 134, 255], [68, 48, 86, 255]), -20, { parallax: 0.45 }),
  layer("s9_summit", "M -200,536 Q 320,468 640,492 T 1480,536 L 1480,760 L -200,760 Z",
    linGrad(0, 470, 0, 760, [68, 98, 82, 255], [28, 46, 44, 255]), -10, { parallax: 0.92 }),
  // Expanding Golden Awakening Ripple!
  { id: "s9_wake_ripple", fx: { kind: "ripple", x: 640, y: 370, rings: 3, max_radius: 260, delay: 0.6, period: 2.0, width: 4.0, aspect: 1.0, color: [255, 240, 172, 215] }, transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: -2 } },
  // Rim-lit Prince (left) & Awakened Snow White (right) facing each other in dawn glow!
  layer("s9_prince_cape", "M 480,354 C 414,398 378,484 366,544 C 418,548 468,530 502,510 Z",
    linGrad(366, 354, 502, 544, [196, 42, 62, 255], [122, 22, 38, 255]), 6,
    { parallax: 1.0, entrance: { kind: "slide_right", delay: 0.15, duration: 0.65, dist: 110 }, ambient: { kind: "sway", amp: 3.5, freq: 2.2 } }),
  layer("s9_prince", "M 510,308 A 28,28 0 1 0 566,308 A 28,28 0 1 0 510,308 Z M 498,342 L 566,342 L 578,546 L 542,546 L 534,458 L 518,546 L 484,546 Z",
    linGrad(484, 280, 578, 546, [48, 76, 134, 255], [24, 38, 76, 255]), 8,
    { parallax: 1.0, entrance: { kind: "slide_right", delay: 0.15, duration: 0.65, dist: 110 }, stroke: { color: [255, 238, 186, 195], width: 2.4, ink: false } }),
  layer("s9_sw", "M 694,316 A 27,27 0 1 0 748,316 A 27,27 0 1 0 694,316 Z M 694,350 L 748,350 L 798,546 L 644,546 Z",
    linGrad(644, 290, 798, 546, [52, 86, 168, 255], [248, 206, 94, 255]), 8,
    { parallax: 1.0, entrance: { kind: "pop_up", delay: 0.45, duration: 0.75, dist: 56 }, stroke: { color: [255, 242, 196, 200], width: 2.4, ink: false } }),
  { id: "s9_sparks", particles: { seed: 911, rate: 24, lifetime: 3.6, spread: [760, 420], velocity: [0, -34], velocity_jitter: [24, 18], gravity: [0, 0], color: [255, 242, 178, 235], size: 3.6, scale_range: [0.5, 1.5] }, transform: { position: [640, 360], scale: [1, 1], rotation: 0, opacity: 1, z: 16 } },
  ...subLayers("s9", "晨曦破晓，王子深情唤醒玻璃棺里的公主——毒苹果抖落，白雪公主苏醒过来！"),
];

// ═════════════════════════════════════════════════════════════════════════════
// SHOT 10: IRON SHOES INFERNO — Crimson Silhouette + Heat Ripples + Speed Lines
// ═════════════════════════════════════════════════════════════════════════════
const s10Dur = 5.6;
const s10Layers = [
  layer("s10_bg", "M -200,-100 L 1480,-100 L 1480,820 L -200,820 Z", radGrad(640, 460, 680, [118, 22, 34, 255], [16, 6, 18, 255]), -36),
  layer("s10_heat_glow", "M 320,520 A 320,160 0 1 0 960,520 A 320,160 0 1 0 320,520 Z",
    radGrad(640, 520, 310, [255, 112, 36, 195], [255, 42, 24, 0]), -20, { ambient: { kind: "flicker", freq: 2.4 }, blend_mode: "screen" }),
  { id: "s10_speed", screen_space: true, fx: { kind: "speed_lines", count: 24, color: [255, 148, 86, 170] }, transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: -12 } },
  // Concentric Red-Hot Iron-Shoes Floor Ripples!
  { id: "s10_heat_ripple", fx: { kind: "ripple", x: 640, y: 546, rings: 4, max_radius: 260, delay: 0.1, period: 1.4, width: 4.2, aspect: 0.34, color: [255, 136, 48, 230] }, transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: -6 } },
  layer("s10_floor", "M -200,540 L 1480,540 L 1480,760 L -200,760 Z", linGrad(0, 540, 0, 760, [52, 14, 20, 255], [16, 6, 10, 255]), -10),
  // Dramatic Crowned Evil Queen Silhouette Dancing Frantically!
  layer("s10_queen_sil",
    "M -24,-266 L -28,-298 L -10,-278 L 0,-306 L 10,-278 L 28,-298 L 24,-266 C 34,-250 32,-226 18,-216 L 78,-146 L 62,-132 L 24,-166 L 66,-16 L 22,-14 L 4,-86 L -18,-14 L -66,-16 L -24,-166 L -62,-132 L -78,-146 L -18,-216 C -32,-226 -34,-250 -24,-266 Z",
    solid([18, 6, 22, 255]), 10, {
      pos: { keyframes: [[0, [560, 548]], [1.4, [720, 548], "ease_in_out"], [2.8, [540, 548], "ease_in_out"], [4.2, [700, 548], "ease_in_out"], [s10Dur, [640, 578], "ease_in"]] },
      pivot: [0, -140],
      rot: { keyframes: [[0, -12], [1.4, 14, "ease_in_out"], [2.8, -16, "ease_in_out"], [4.2, 16, "ease_in_out"], [s10Dur, 82, "ease_in"]] },
      stroke: { color: [255, 132, 54, 215], width: 2.8, ink: false },
      ambient: { kind: "float", amp: 14, freq: 10.5 },
    }),
  { id: "s10_embers", particles: { seed: 1022, rate: 28, lifetime: 2.8, spread: [680, 140], velocity: [0, -110], velocity_jitter: [48, 36], gravity: [0, 0], color: [255, 168, 56, 235], size: 4.0, scale_range: [0.5, 1.5] }, transform: { position: [640, 530], scale: [1, 1], rotation: 0, opacity: 1, z: 18 } },
  { id: "s10_vignette", screen_space: true, fx: { kind: "spotlight", x: 640, y: 380, radius: 500, color: [10, 2, 8, 190] }, transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 40 } },
  ...subLayers("s10", "狠毒的王后被迫穿上烧红的铁鞋，在烈焰与惊恐中一直跳舞直到倒下。"),
];

// ═════════════════════════════════════════════════════════════════════════════
// SHOT 11: ROYAL WEDDING FINALE — Sunlit Marble Cathedral + Rose Petals
// ═════════════════════════════════════════════════════════════════════════════
const s11Dur = 6.2;
const s11Layers = [
  layer("s11_sky", "M -200,-100 L 1480,-100 L 1480,820 L -200,820 Z", linGrad(640, 0, 640, 720, [255, 242, 206, 255], [244, 194, 138, 255]), -40, { parallax: 0.1 }),
  layer("s11_sunburst", "M 320,190 A 320,320 0 1 0 960,190 A 320,320 0 1 0 320,190 Z",
    radGrad(640, 190, 320, [255, 254, 236, 220], [255, 224, 148, 0]), -34, { parallax: 0.2, ambient: { kind: "pulse", amp: 6, freq: 1.5 }, blend_mode: "screen" }),
  { id: "s11_rays", god_rays: { origin: [640, 140], ray_count: 8, length: 920, angle_deg: 90, spread_deg: 96, color: [255, 246, 206, 78] }, transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: -28 } },
  // Grand Classical Marble Cathedral Arches (2 parallax planes!)
  layer("s11_arch_far", "M 140,560 L 140,220 C 140,40 1140,40 1140,220 L 1140,560 L 1068,560 L 1068,236 C 1068,112 212,112 212,236 L 212,560 Z",
    linGrad(640, 40, 640, 560, [252, 242, 222, 255], [220, 192, 148, 255]), -18, { parallax: 0.58 }),
  layer("s11_marble_floor", "M -200,536 L 1480,536 L 1480,760 L -200,760 Z", linGrad(640, 536, 640, 760, [250, 244, 234, 255], [216, 200, 178, 255]), -12, { parallax: 1.0 }),
  layer("s11_red_carpet", "M 476,536 L 804,536 L 940,740 L 340,740 Z", linGrad(640, 536, 640, 740, [212, 46, 68, 255], [142, 22, 42, 255]), -10, { parallax: 1.0 }),
  // Royal Couple & Cheering Dwarfs in Crisp Staggered Pop-Up Entrance!
  layer("s11_prince", "M 516,320 A 26,26 0 1 0 568,320 A 26,26 0 1 0 516,320 Z M 504,352 L 572,352 L 584,548 L 548,548 L 538,464 L 524,548 L 492,548 Z",
    linGrad(492, 294, 584, 548, [46, 78, 142, 255], [24, 42, 86, 255]), 8,
    { parallax: 1.0, entrance: { kind: "pop_up", delay: 0.12, duration: 0.6, dist: 40 }, ambient: { kind: "float", amp: 4, freq: 3.2 } }),
  layer("s11_sw", "M 702,326 A 26,26 0 1 0 754,326 A 26,26 0 1 0 702,326 Z M 700,358 L 756,358 L 812,548 L 644,548 Z",
    linGrad(644, 300, 812, 548, [255, 252, 246, 255], [248, 212, 114, 255]), 8,
    { parallax: 1.0, entrance: { kind: "pop_up", delay: 0.22, duration: 0.6, dist: 40 }, ambient: { kind: "float", amp: 4, freq: 3.2, phase: 0.6 }, stroke: { color: [212, 168, 72, 175], width: 2.2, ink: false } }),
  layer("s11_heart", "M 640,268 C 640,248 612,244 612,266 C 612,286 640,302 640,308 C 640,302 668,286 668,266 C 668,244 640,248 640,268 Z",
    solid([236, 72, 98, 235]), 12,
    { parallax: 1.0, entrance: { kind: "scale_in", delay: 0.55, duration: 0.55 }, ambient: { kind: "pulse", amp: 10, freq: 2.6 } }),
  // Cheering Dwarfs flanking left & right
  ...[270, 355, 925, 1010].map((dx, i) => layer(`s11_dwarf_${i}`,
    `M ${dx - 18},412 C ${dx - 12},382 ${dx + 14},382 ${dx + 22},412 L ${dx + 26},548 L ${dx - 24},548 Z`,
    solid(i % 2 === 0 ? [58, 108, 78, 255] : [188, 112, 46, 255]), 6,
    { parallax: 1.0, entrance: { kind: "pop_up", delay: 0.3 + i * 0.08, duration: 0.5, dist: 34 }, ambient: { kind: "float", amp: 7, freq: 5.5, phase: i * 0.9 } })),
  // Fluttering Rose Petals Weather (`snow` particle mode tinted rose-pink for Rust+JS schema parity!)
  { id: "s11_petals", weather: { kind: "snow", intensity: 0.78, wind: 42, color: [255, 168, 192, 225] }, transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 24 } },
  ...subLayers("s11", "从此，白雪公主和王子在众人的祝福中幸福地生活在一起。"),
];

const shots = [
  {
    id: "s09_prince_awakening", start: 0, duration: s9Dur, ground_y: 585, background: [92, 68, 128, 255],
    transition_in: { kind: "fade", duration: 0.55 },
    camera: { position: { keyframes: [[0, [0, 14]], [s9Dur, [0, -16], "ease_in_out"]] }, zoom: { keyframes: [[0, 1.02], [s9Dur, 1.14, "ease_in_out"]] } },
    layers: s9Layers,
  },
  {
    id: "s10_iron_shoes_inferno", start: s9Dur, duration: s10Dur, ground_y: 585, background: [34, 8, 18, 255],
    transition_in: { kind: "wipe_left", duration: 0.45 },
    camera: {
      position: { keyframes: [[0, [-20, 8]], [s10Dur, [24, -12], "ease_in_out"]] },
      zoom: { keyframes: [[0, 1.04], [s10Dur, 1.18, "ease_in_out"]] },
      shake: { intensity: 3.0, freq: 15 },
    },
    layers: s10Layers,
  },
  {
    id: "s11_royal_wedding_finale", start: s9Dur + s10Dur, duration: s11Dur, ground_y: 585, background: [255, 242, 206, 255],
    transition_in: { kind: "iris_circle", duration: 0.55 },
    camera: { position: { keyframes: [[0, [0, -24]], [s11Dur, [0, 0], "ease_out"]] }, zoom: { keyframes: [[0, 1.2], [s11Dur, 1.0, "ease_out"]] } },
    layers: s11Layers,
  },
];

const totalDur = Number((s9Dur + s10Dur + s11Dur).toFixed(2));
const scene = {
  schema: "vectorfilm.scene/v0",
  project: "snow-white-batch3",
  duration: totalDur,
  canvas: { width: 1280, height: 720, background: [248, 232, 198, 255] },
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
console.log(`[vf-batch3] QA Gate: ${qa.ok ? "PASS" : "FAIL"} (${qa.score}/100, errors=${qa.errors}, warnings=${qa.warnings})`);
if (!qa.ok) process.exit(1);
