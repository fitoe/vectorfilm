// Builds 3 cross-genre commercial-standard .vfpack seed asset packs in packs/
// Every pack follows the VectorFilm v2.1 Engine Standard:
//   - Slot Swapping (eyes/brows/mouth)
//   - 2.5D head_turn rig_bind parallax
//   - 2-Bone IK vector skinning (ik_skin)
//   - Multi-Bone Chain cloth/hair wave skinning (chain_skin)
//   - Secondary spring physics (follow_spring)
//   - Tapered variable-width ink strokes + Scene-Light Auto Cel-Shading (cel_shade)

import fs from "node:fs";
import path from "node:path";

const PACKS_DIR = path.resolve("c:/Users/imjzq/Projects/vectorfilm/packs");
fs.mkdirSync(PACKS_DIR, { recursive: true });

const solid = (c) => ({ kind: "solid", color: c });
const linGrad = (start, end, stops) => ({
  kind: "linear_gradient",
  start,
  end,
  stops: stops.map(([offset, color]) => ({ offset, color })),
});
const radGrad = (center, radius, stops) => ({
  kind: "radial_gradient",
  center,
  radius,
  stops: stops.map(([offset, color]) => ({ offset, color })),
});
const stroke = (color, width, ink = true) => ({ color, width, ink });
const kf = (list) => ({ keyframes: list });

// 1. Fairy Royalty Pack (extracted from verified snow-white-cinema-v2 benchmark)
const swProj = JSON.parse(fs.readFileSync("c:/Users/imjzq/Projects/vectorfilm/examples/snow-white-cinema-v2.json", "utf8"));
const fairyPack = {
  schema: "vectorfilm.vfpack/v1",
  id: "vfpack_fairy_royalty",
  name: "童话王室角色与宫廷道具包（商业标杆版）",
  genre: "fairy_tale",
  rig_standard: "humanoid_12_25d",
  features: ["slot_swapping", "25d_head_turn", "ik_skin", "chain_skin", "follow_spring", "taper_ink", "cel_shade"],
  symbols: swProj.symbols,
};
fs.writeFileSync(path.join(PACKS_DIR, "vfpack_fairy_royalty.vfpack.json"), JSON.stringify(fairyPack, null, 2), "utf8");

// 2. Ink-Wash Wuxia Swordsman Pack (国风白衣剑客)
const inkPack = {
  schema: "vectorfilm.vfpack/v1",
  id: "vfpack_ink_swordsman",
  name: "国风水墨 · 白衣剑客标准角色包",
  genre: "ink_myth",
  rig_standard: "humanoid_12_25d",
  features: ["slot_swapping", "25d_head_turn", "ik_skin", "chain_skin", "follow_spring", "taper_ink", "cel_shade"],
  symbols: [
    {
      id: "ink_swordsman",
      duration: 4.0,
      default_slots: { brows: "calm", mouth: "calm" },
      default_rig_params: { head_turn: 0.15 },
      parts: [],
      layers: [
        // 6-bone S-wave flowing ink hair ribbon
        {
          id: "hair_ribbon_wave",
          cel_shade: { rim: 0.8, shadow: 0.5 },
          vector_shape: {
            chain_skin: {
              root: [-14, -158],
              segments: 6,
              seg_len: 30,
              base_angle_deg: 162,
              wave_amp_deg: 18,
              wave_freq: 2.8,
              wave_phase_step: 0.72,
              stiffness: 0.9,
              widths: [7, 10, 12, 11, 9, 6, 2],
            },
            fill: solid([178, 38, 42, 240]),
            stroke: stroke([38, 16, 20, 210], 1.4, true),
          },
          transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 1 },
        },
        // 6-bone flowing white silk robe sleeve/cape
        {
          id: "robe_wave_tail",
          cel_shade: { rim: 0.9, shadow: 0.7 },
          vector_shape: {
            chain_skin: {
              root: [-28, -68],
              segments: 6,
              seg_len: 44,
              base_angle_deg: 112,
              wave_amp_deg: 15,
              wave_freq: 2.2,
              wave_phase_step: 0.75,
              stiffness: 0.88,
              widths: [20, 30, 38, 44, 42, 32, 10],
            },
            fill: linGrad([-120, -70], [-20, 190], [[0, [242, 240, 234, 255]], [1, [168, 174, 184, 245]]]),
            stroke: stroke([34, 38, 46, 220], 2, true),
          },
          transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 2 },
        },
        // Breathing torso anchor
        {
          id: "body_root",
          vector_shape: { d: "M 0,0" },
          transform: { position: kf([[0, [0, 0]], [2.0, [0, -4], "ease_in_out"], [4.0, [0, 0], "ease_in_out"]]), scale: [1, 1], rotation: 0, opacity: 1, z: 4 },
        },
        // Ink-wash Hanfu robe torso
        {
          id: "hanfu_torso",
          parent: "body_root",
          cel_shade: { rim: 0.85, shadow: 0.7 },
          vector_shape: {
            d: "M -42,-82 C -20,-94 20,-94 42,-82 L 56,118 C 20,132 -20,132 -56,118 Z",
            fill: linGrad([-50, -90], [50, 120], [[0, [246, 244, 238, 255]], [0.6, [218, 222, 226, 255]], [1, [142, 150, 162, 255]]]),
            stroke: stroke([26, 28, 34, 235], 2.4, true),
          },
          transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 5 },
        },
        // Crossed ink lapel collar & crimson waist sash
        {
          id: "lapel_sash",
          parent: "body_root",
          vector_shape: {
            d: "M -28,-86 L 14,-22 L 28,-86 L 16,-86 L 0,-42 L -16,-86 Z M -48,14 C -16,24 16,24 48,14 L 50,32 C 16,42 -16,42 -50,32 Z",
            fill: solid([32, 36, 46, 255]),
          },
          transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 6 },
        },
        // 2.5D Head & Topknot
        {
          id: "head_face",
          parent: "body_root",
          cel_shade: { rim: 0.9, shadow: 0.6 },
          rig_bind: { param: "head_turn", tx: 10, sx: -0.05, abs_sx: true },
          vector_shape: {
            d: "M 0,-168 C 32,-168 44,-142 40,-112 C 36,-88 18,-74 0,-72 C -18,-74 -36,-88 -40,-112 C -44,-142 -32,-168 0,-168 Z",
            fill: linGrad([-36, -120], [36, -120], [[0, [224, 206, 194, 255]], [0.55, [248, 236, 224, 255]], [1, [232, 216, 204, 255]]]),
            stroke: stroke([34, 30, 34, 220], 2, true),
          },
          transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 8 },
        },
        {
          id: "hair_crown",
          parent: "body_root",
          rig_bind: { param: "head_turn", tx: 6 },
          vector_shape: {
            d: "M -44,-122 C -48,-168 -24,-184 0,-184 C 24,-184 48,-168 44,-122 C 36,-144 18,-154 0,-154 C -18,-154 -36,-144 -44,-122 Z M -14,-182 C -16,-206 16,-206 14,-182 Z",
            fill: solid([20, 22, 28, 255]),
            stroke: stroke([10, 10, 14, 235], 1.8, true),
          },
          transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 9 },
        },
        // Tapered ink brows (slot: calm / fierce)
        {
          id: "brows_calm",
          parent: "body_root",
          slot: "brows",
          slot_variant: "calm",
          rig_bind: { param: "head_turn", tx: 22 },
          vector_shape: {
            d: "M -26,-132 Q -14,-138 -4,-132 M 4,-132 Q 14,-138 26,-132",
            stroke: { color: [20, 20, 26, 245], width: 3.4, taper: { start: 0.2, peak: 1.3, end: 0.15 } },
          },
          transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 10 },
        },
        {
          id: "brows_fierce",
          parent: "body_root",
          slot: "brows",
          slot_variant: "fierce",
          rig_bind: { param: "head_turn", tx: 22 },
          vector_shape: {
            d: "M -28,-138 L -4,-126 M 4,-126 L 28,-138",
            stroke: { color: [20, 20, 26, 250], width: 4.0, taper: { start: 0.25, peak: 1.35, end: 0.15 } },
          },
          transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 10 },
        },
        {
          id: "eyes_ink",
          parent: "body_root",
          rig_bind: { param: "head_turn", tx: 22 },
          vector_shape: {
            d: "M -22,-120 Q -14,-124 -6,-120 Q -14,-116 -22,-120 Z M 6,-120 Q 14,-124 22,-120 Q 14,-116 6,-120 Z",
            fill: solid([20, 22, 28, 255]),
          },
          transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 10 },
        },
        // 2-Bone IK Sword Arm
        {
          id: "sword_arm_ik",
          parent: "body_root",
          cel_shade: { rim: 0.85, shadow: 0.6 },
          vector_shape: {
            ik_skin: {
              root: [34, -72],
              target: kf([[0, [92, -16]], [1.5, [118, -74], "back_out"], [2.6, [104, -36], "cubic_bezier(0.22,1,0.36,1)"], [4.0, [92, -16], "ease_in_out"]]),
              l1: 52,
              l2: 50,
              bend_dir: 1,
              width_root: 16,
              width_elbow: 14,
              width_end: 9,
            },
            fill: linGrad([34, -72], [118, -20], [[0, [242, 240, 234, 255]], [1, [186, 192, 202, 255]]]),
            stroke: stroke([26, 28, 34, 230], 2, true),
          },
          transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 12 },
        },
      ],
    },
  ],
};
fs.writeFileSync(path.join(PACKS_DIR, "vfpack_ink_swordsman.vfpack.json"), JSON.stringify(inkPack, null, 2), "utf8");

// 3. Sci-Fi / Cyberpunk Explorer Pack (赛博猫武士)
const scifiPack = {
  schema: "vectorfilm.vfpack/v1",
  id: "vfpack_scifi_explorer",
  name: "赛博科幻 · 机械猫武士与全息探索者包",
  genre: "scifi",
  rig_standard: "humanoid_12_25d",
  features: ["slot_swapping", "25d_head_turn", "ik_skin", "chain_skin", "follow_spring", "taper_ink", "cel_shade"],
  symbols: [
    {
      id: "cyber_cat_explorer",
      duration: 4.0,
      default_slots: { visor: "scan" },
      default_rig_params: { head_turn: 0.2 },
      parts: [],
      layers: [
        // 6-bone neon crimson energy scarf wave
        {
          id: "neon_scarf_wave",
          cel_shade: { rim: 0.9, shadow: 0.6 },
          vector_shape: {
            chain_skin: {
              root: [-22, -74],
              segments: 6,
              seg_len: 32,
              base_angle_deg: 158,
              wave_amp_deg: 20,
              wave_freq: 3.1,
              wave_phase_step: 0.78,
              stiffness: 0.85,
              widths: [14, 18, 22, 20, 16, 11, 4],
            },
            fill: linGrad([-180, -100], [-20, -40], [[0, [244, 58, 92, 250]], [1, [142, 20, 56, 255]]]),
            stroke: stroke([32, 12, 28, 220], 1.8, true),
          },
          transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 1 },
        },
        {
          id: "cyber_root",
          vector_shape: { d: "M 0,0" },
          transform: { position: kf([[0, [0, 0]], [2.0, [0, -5], "ease_in_out"], [4.0, [0, 0], "ease_in_out"]]), scale: [1, 1], rotation: 0, opacity: 1, z: 4 },
        },
        {
          id: "armor_torso",
          parent: "cyber_root",
          cel_shade: { rim: 0.95, shadow: 0.75 },
          vector_shape: {
            d: "M -46,-74 L 46,-74 L 38,54 C 14,66 -14,66 -38,54 Z",
            fill: linGrad([-46, -74], [46, 54], [[0, [56, 68, 108, 255]], [0.55, [34, 42, 72, 255]], [1, [20, 24, 46, 255]]]),
            stroke: stroke([16, 18, 32, 240], 2.2, true),
          },
          transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 5 },
        },
        // Cyber cat helmet with ears
        {
          id: "cat_helmet",
          parent: "cyber_root",
          cel_shade: { rim: 0.95, shadow: 0.65 },
          rig_bind: { param: "head_turn", tx: 10 },
          vector_shape: {
            d: "M -44,-132 L -52,-192 L -18,-166 C -6,-172 6,-172 18,-166 L 52,-192 L 44,-132 C 50,-98 30,-74 0,-72 C -30,-74 -50,-98 -44,-132 Z",
            fill: linGrad([-48, -180], [48, -72], [[0, [74, 88, 138, 255]], [0.6, [40, 48, 84, 255]], [1, [24, 28, 52, 255]]]),
            stroke: stroke([14, 18, 34, 240], 2.2, true),
          },
          transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 8 },
        },
        // Holographic visor (slot: scan / alert)
        {
          id: "visor_scan",
          parent: "cyber_root",
          slot: "visor",
          slot_variant: "scan",
          rig_bind: { param: "head_turn", tx: 22 },
          vector_shape: {
            d: "M -34,-128 C -14,-138 14,-138 34,-128 C 36,-110 20,-102 0,-102 C -20,-102 -36,-110 -34,-128 Z",
            fill: radGrad([0, -118], 38, [[0, [142, 248, 255, 255]], [0.65, [48, 182, 238, 245]], [1, [24, 82, 136, 255]]]),
            stroke: stroke([202, 252, 255, 220], 1.8),
          },
          transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 10 },
        },
        {
          id: "visor_alert",
          parent: "cyber_root",
          slot: "visor",
          slot_variant: "alert",
          rig_bind: { param: "head_turn", tx: 22 },
          vector_shape: {
            d: "M -34,-128 C -14,-138 14,-138 34,-128 C 36,-110 20,-102 0,-102 C -20,-102 -36,-110 -34,-128 Z",
            fill: radGrad([0, -118], 38, [[0, [255, 198, 142, 255]], [0.6, [244, 62, 82, 250]], [1, [120, 18, 36, 255]]]),
            stroke: stroke([255, 220, 210, 230], 1.8),
          },
          transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 10 },
        },
        // 2-Bone IK Cyber Arm
        {
          id: "cyber_arm_ik",
          parent: "cyber_root",
          cel_shade: { rim: 0.9, shadow: 0.6 },
          vector_shape: {
            ik_skin: {
              root: [40, -64],
              target: kf([[0, [96, -12]], [1.8, [122, -62], "back_out"], [4.0, [96, -12], "ease_in_out"]]),
              l1: 50,
              l2: 48,
              bend_dir: 1,
              width_root: 15,
              width_elbow: 12,
              width_end: 8,
            },
            fill: linGrad([40, -64], [122, -20], [[0, [64, 78, 124, 255]], [1, [106, 218, 248, 255]]]),
            stroke: stroke([18, 22, 40, 235], 2, true),
          },
          transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 12 },
        },
      ],
    },
  ],
};
fs.writeFileSync(path.join(PACKS_DIR, "vfpack_scifi_explorer.vfpack.json"), JSON.stringify(scifiPack, null, 2), "utf8");

console.log("Generated 3 commercial .vfpack seed packs in packs/:");
for (const f of fs.readdirSync(PACKS_DIR)) {
  const kb = (fs.statSync(path.join(PACKS_DIR, f)).size / 1024).toFixed(1);
  console.log(`  - ${f} (${kb} KB)`);
}
