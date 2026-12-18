// 5-Stage × 20-Shot Commercial Cinema Featurette: 《白雪公主 · 片场多机位完整电影版》 (56.6s)
// Demonstrates VectorFilm Stage + Multi-Camera architecture:
//   - 5 shared physical Stages (zero redundant scene duplication!)
//   - 20 continuous cinema shots (WIDE / MCU / CU / ECU / INSERT / POV / OTS)
//   - Show-Don't-Tell visual storytelling, Match Cuts (blood -> ribbon -> poison apple), & J-Cut audio bridges!

import fs from "node:fs";
import path from "node:path";

const W = 1280;
const H = 720;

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
const stroke = (color, width, ink = false) => ({ color, width, ink });
const kf = (list) => ({ keyframes: list });

function shapeLayer(id, d, fill, opts = {}) {
  return {
    id,
    parent: opts.parent || null,
    screen_space: !!opts.screen_space,
    blend_mode: opts.blend_mode || "normal",
    is_mask: !!opts.is_mask,
    masked_by: opts.masked_by || null,
    cel_shade: opts.cel_shade ?? false,
    slot: opts.slot,
    slot_variant: opts.slot_variant,
    rig_bind: opts.rig_bind,
    follow_spring: opts.follow_spring,
    visibility: opts.visibility || null,
    vector_shape: {
      d,
      fill: fill || null,
      stroke: opts.stroke || null,
      deforms: opts.deforms || [],
      path_keyframes: opts.path_keyframes || [],
    },
    transform: {
      position: opts.pos || [0, 0],
      scale: opts.scale || [1, 1],
      rotation: opts.rot || 0,
      opacity: opts.opacity ?? 1,
      z: opts.z ?? 0,
    },
  };
}

function symLayer(id, symbol, opts = {}) {
  return {
    id,
    parent: opts.parent || null,
    screen_space: !!opts.screen_space,
    blend_mode: opts.blend_mode || "normal",
    visibility: opts.visibility || null,
    symbol_instance: {
      symbol,
      speed: opts.speed ?? 1,
      time_offset: opts.time_offset ?? 0,
      play_mode: opts.play_mode || "loop",
      slots: opts.slots || {},
      rig_params: opts.rig_params || {},
      color_overrides: opts.color_overrides || {},
    },
    transform: {
      position: opts.pos || [0, 0],
      scale: opts.scale || [1, 1],
      rotation: opts.rot || 0,
      opacity: opts.opacity ?? 1,
      z: opts.z ?? 0,
    },
  };
}

function subtitle(id, text, dur) {
  if (!text) return [];
  return [
    {
      id,
      screen_space: true,
      anchor: "center",
      text: {
        content: text,
        font_size: 24,
        font_family: '"Songti SC", "Noto Serif SC", "Microsoft YaHei", Georgia, serif',
        color: [246, 241, 230, 245],
        stroke_color: [10, 10, 16, 235],
        stroke_width: 3.0,
        align: "center",
        max_width: 1020,
        line_height: 1.4,
      },
      transform: {
        position: [W / 2, H - 36],
        scale: [1, 1],
        rotation: 0,
        opacity: kf([[0.15, 0], [0.45, 1], [Math.max(0.6, dur - 0.35), 1], [dur, 0]]),
        z: 950,
      },
    },
  ];
}

function letterbox() {
  return [
    shapeLayer("lb_t", `M 0,0 L ${W},0 L ${W},62 L 0,62 Z`, solid([8, 9, 13, 255]), { screen_space: true, z: 900 }),
    shapeLayer("lb_b", `M 0,${H - 72} L ${W},${H - 72} L ${W},${H} L 0,${H} Z`, solid([8, 9, 13, 255]), { screen_space: true, z: 900 }),
    shapeLayer("lb_lt", `M 42,62 L ${W - 42},62`, null, { screen_space: true, stroke: stroke([218, 188, 128, 60], 1), z: 905 }),
    shapeLayer("lb_lb", `M 42,${H - 72} L ${W - 42},${H - 72}`, null, { screen_space: true, stroke: stroke([218, 188, 128, 60], 1), z: 905 }),
  ];
}

// Load our verified commercial symbols from packs/vfpack_fairy_royalty.vfpack.json
const fairyPack = JSON.parse(fs.readFileSync("c:/Users/imjzq/Projects/vectorfilm/packs/vfpack_fairy_royalty.vfpack.json", "utf8"));
const symbols = structuredClone(fairyPack.symbols);

// Upgrade snow_white_hero with eyes slot ("open" / "closed"), bird slot ("shown" / "hidden"),
// and cleanly masked, symmetrically centered iris/pupil/sclera so eyes never protrude or misalign!
const swSym = symbols.find((s) => s.id === "snow_white_hero");
if (swSym) {
  swSym.default_slots = { eyes: "open", bird: "shown" };
  for (const l of swSym.layers) {
    if (l.id.startsWith("eye_l_") || l.id.startsWith("eye_r_")) {
      l.slot = "eyes";
      l.slot_variant = "open";
    }
    if (l.id === "eye_l_sclera" || l.id === "eye_r_sclera") {
      l.vector_shape.d = "M -20,0 C -13,-13 13,-13 20,0 C 13,11 -13,11 -20,0 Z";
    }
    if (l.id === "eye_l_iris" || l.id === "eye_r_iris") {
      l.vector_shape.d = "M -8.8,-1 A 8.8,9.0 0 1,0 8.8,-1 A 8.8,9.0 0 1,0 -8.8,-1 Z";
      l.masked_by = l.id.startsWith("eye_l") ? "eye_l_mask" : "eye_r_mask";
    }
    if (l.id === "eye_l_pupil" || l.id === "eye_r_pupil") {
      l.vector_shape.d = "M -4.2,-1 A 4.2,4.4 0 1,0 4.2,-1 A 4.2,4.4 0 1,0 -4.2,-1 Z";
      l.masked_by = l.id.startsWith("eye_l") ? "eye_l_mask" : "eye_r_mask";
    }
    if (l.id === "eye_l_hl" || l.id === "eye_r_hl") {
      l.vector_shape.d = "M -5.4,-4.5 A 2.6,2.6 0 1,0 -0.2,-4.5 A 2.6,2.6 0 1,0 -5.4,-4.5 Z M 2.0,2.2 A 1.3,1.3 0 1,0 4.6,2.2 A 1.3,1.3 0 1,0 2.0,2.2 Z";
      l.masked_by = l.id.startsWith("eye_l") ? "eye_l_mask" : "eye_r_mask";
    }
    if (l.id === "eye_l_lash" || l.id === "eye_r_lash") {
      l.vector_shape.d = "M -22,-1 C -14,-15 14,-15 22,-1 C 13,-10 -13,-10 -22,-1 Z";
    }
    if (l.id.startsWith("bird_")) {
      l.slot = "bird";
      l.slot_variant = "shown";
    }
  }
  swSym.layers.push(
    shapeLayer("eye_l_mask", "M -20,0 C -13,-13 13,-13 20,0 C 13,11 -13,11 -20,0 Z", solid([255, 255, 255, 255]), { parent: "eye_l_root", is_mask: true, z: 15 }),
    shapeLayer("eye_r_mask", "M -20,0 C -13,-13 13,-13 20,0 C 13,11 -13,11 -20,0 Z", solid([255, 255, 255, 255]), { parent: "eye_r_root", is_mask: true, z: 15 }),
    shapeLayer("eyes_closed_lashes", "M -54,-4 C -44,6 -24,6 -14,-4 M 14,-4 C 24,6 44,6 54,-4", null, {
      parent: "head_group",
      slot: "eyes",
      slot_variant: "closed",
      stroke: { color: [24, 18, 28, 250], width: 3.4, taper: { start: 0.2, peak: 1.3, end: 0.2 } },
      z: 19,
    })
  );
}

// Add new hero prop symbols: Half-Red/Half-Ivory Poison Apple & Faceted Crystal Glass Coffin
symbols.push({
  id: "poison_apple",
  duration: 2.0,
  parts: [],
  layers: [
    shapeLayer("apple_glow", "M -130,0 A 130,130 0 1,0 130,0 A 130,130 0 1,0 -130,0 Z", radGrad([0, 0], 130, [[0, [224, 34, 58, 110]], [1, [224, 34, 58, 0]]]), { blend_mode: "screen", z: 0 }),
    // Left ivory half + Right deadly crimson half
    shapeLayer("apple_ivory", "M 0,-66 C -52,-76 -84,-34 -78,18 C -72,66 -32,90 0,80 Z", radGrad([-24, -18], 96, [[0, [252, 246, 224, 255]], [0.7, [224, 212, 178, 255]], [1, [168, 154, 122, 255]]]), { stroke: stroke([78, 54, 42, 220], 2, true), z: 2 }),
    shapeLayer("apple_crimson", "M 0,-66 C 52,-76 84,-34 78,18 C 72,66 32,90 0,80 Z", radGrad([28, -22], 98, [[0, [246, 64, 78, 255]], [0.55, [186, 18, 36, 255]], [1, [98, 8, 22, 255]]]), { stroke: stroke([64, 12, 22, 230], 2, true), z: 3 }),
    shapeLayer("apple_sheen", "M 22,-44 C 42,-42 54,-22 50,-2 C 42,-16 32,-28 22,-44 Z", solid([255, 228, 232, 185]), { z: 4 }),
    shapeLayer("apple_stem", "M -3,-66 C -4,-88 6,-102 14,-108", null, { stroke: stroke([74, 46, 28, 255], 5, true), z: 5 }),
    shapeLayer("apple_leaf", "M 4,-88 C 24,-108 54,-102 58,-84 C 36,-76 16,-78 4,-88 Z", linGrad([4, -92], [58, -84], [[0, [86, 152, 74, 255]], [1, [38, 84, 44, 255]]]), { stroke: stroke([24, 52, 28, 220], 1.6), z: 5 }),
  ],
});

// Full-Body Procedural Running Snow White (graceful fairy-tale stride, stockings + slippers, natural arm swing!)
symbols.push({
  id: "snow_white_runner",
  duration: 2.0,
  parts: [],
  layers: [
    // Ground contact shadow
    shapeLayer("swr_sh", "M -44,126 A 44,9 0 1,0 44,126 A 44,9 0 1,0 -44,126 Z", radGrad([0, 126], 44, [[0, [6, 10, 20, 175]], [1, [6, 10, 20, 0]]]), { z: 0 }),
    // Torso root with gentle running bounce & subtle forward lean
    {
      id: "swr_torso",
      locomotion_bounce: { freq: 7.2, amp_y: 6.5, lean_deg: 7, sway_deg: 1.2 },
      vector_shape: { d: "M 0,0" },
      transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 3 },
    },
    // Back leg (2-Bone IK gait, white stocking + dark slipper tone, knee bends forward)
    {
      id: "swr_leg_b",
      parent: "swr_torso",
      vector_shape: {
        ik_skin: {
          root: [-4, 48],
          gait: { kind: "run", freq: 7.2, stride: 32, lift: 18, phase_offset: Math.PI, center_x: -4, ground_y: 122 },
          l1: 40, l2: 40, joint_type: "knee", facing: 1, width_root: 8, width_elbow: 6.5, width_end: 5.5,
        },
        fill: solid([192, 198, 214, 255]),
        stroke: stroke([32, 34, 48, 210], 1.5, true),
      },
      transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 1 },
    },
    // Front leg (2-Bone IK gait, white stocking, knee bends forward)
    {
      id: "swr_leg_f",
      parent: "swr_torso",
      vector_shape: {
        ik_skin: {
          root: [4, 48],
          gait: { kind: "run", freq: 7.2, stride: 32, lift: 18, phase_offset: 0, center_x: 4, ground_y: 122 },
          l1: 40, l2: 40, joint_type: "knee", facing: 1, width_root: 8.5, width_elbow: 6.8, width_end: 5.8,
        },
        fill: solid([232, 236, 244, 255]),
        stroke: stroke([32, 34, 48, 210], 1.5, true),
      },
      transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 2 },
    },
    // Streaming red ribbon trailing behind in wind (chain_skin!)
    {
      id: "swr_ribbon_trail",
      parent: "swr_torso",
      vector_shape: {
        chain_skin: { root: [-12, -88], segments: 5, seg_len: 17, base_angle_deg: 174, wave_amp_deg: 14, wave_freq: 5.5, wave_phase_step: 0.72, widths: [4.5, 6.5, 6.5, 5, 3, 1] },
        fill: solid([198, 36, 52, 245]),
      },
      transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 3 },
    },
    // Flowing golden skirt billowing gracefully backward
    shapeLayer("swr_skirt", "M -22,6 L 20,6 C 32,38 38,70 32,94 C 6,104 -28,102 -50,90 C -38,64 -28,34 -22,6 Z", linGrad([-40, 10], [34, 96], [[0, [242, 212, 126, 255]], [1, [172, 132, 52, 255]]]), { parent: "swr_torso", cel_shade: { rim: 0.85, shadow: 0.7 }, stroke: stroke([78, 54, 24, 210], 1.8, true), z: 4 }),
    shapeLayer("swr_bodice", "M -20,-42 L 20,-42 L 22,10 L -22,10 Z", linGrad([-20, -42], [20, 10], [[0, [44, 68, 124, 255]], [1, [18, 28, 58, 255]]]), { parent: "swr_torso", cel_shade: { rim: 0.9, shadow: 0.65 }, stroke: stroke([14, 20, 42, 220], 1.8, true), z: 5 }),
    shapeLayer("swr_collar", "M -14,-42 C -24,-56 -22,-70 -10,-74 C -8,-60 -4,-48 0,-40 Z", solid([248, 246, 242, 255]), { parent: "swr_torso", z: 6 }),
    shapeLayer("swr_head_hair", "M -24,-92 C -34,-72 -36,-46 -24,-34 C -4,-28 18,-34 24,-48 C 30,-70 22,-96 2,-98 C -12,-98 -20,-96 -24,-92 Z", solid([16, 18, 30, 255]), { parent: "swr_torso", z: 6 }),
    shapeLayer("swr_face", "M 2,-90 C 20,-88 26,-72 24,-54 C 22,-40 12,-34 2,-36 C -10,-38 -14,-52 -12,-68 C -10,-82 -4,-90 2,-90 Z", solid([248, 232, 222, 255]), { parent: "swr_torso", cel_shade: { rim: 0.85, shadow: 0.5 }, z: 7 }),
    shapeLayer("swr_eye", "M 10,-68 C 14,-72 19,-72 21,-67 C 18,-64 13,-64 10,-68 Z", solid([42, 26, 28, 255]), { parent: "swr_torso", z: 8 }),
    shapeLayer("swr_eye_hl", "M 15,-69 A 1.4,1.4 0 1,0 17.8,-69 A 1.4,1.4 0 1,0 15,-69 Z", solid([255, 255, 255, 245]), { parent: "swr_torso", z: 8 }),
    shapeLayer("swr_mouth", "M 14,-49 C 17,-51 20,-50 22,-48 C 19,-45 15,-45 14,-49 Z", solid([186, 36, 52, 245]), { parent: "swr_torso", z: 8 }),
    shapeLayer("swr_bow", "M -14,-94 C -4,-104 8,-102 14,-92 C 4,-88 -6,-88 -14,-94 Z", solid([198, 34, 48, 255]), { parent: "swr_torso", z: 8 }),
    // Natural swinging puff sleeve + bent running forearm
    shapeLayer("swr_arm_pivot", "M 0,0", null, {
      parent: "swr_torso",
      pos: [2, -34],
      rot: kf([[0, -24], [0.44, 28, "ease_in_out"], [0.87, -24, "ease_in_out"], [1.31, 28, "ease_in_out"], [1.74, -24, "ease_in_out"], [2.0, -10]]),
      z: 9,
    }),
    shapeLayer("swr_sleeve", "M -11,-8 C -14,6 -8,18 2,18 C 12,18 16,6 12,-8 Z", solid([38, 60, 114, 255]), { parent: "swr_arm_pivot", stroke: stroke([16, 24, 48, 220], 1.5, true), z: 9 }),
    shapeLayer("swr_forearm", "M -4,14 L 4,14 L 18,34 C 20,38 14,42 10,38 L -4,18 Z", solid([246, 228, 218, 255]), { parent: "swr_arm_pivot", stroke: stroke([112, 82, 76, 170], 1.3), z: 9 }),
  ],
});

// Illustration-Grade Dwarf Friend Symbol (>= 10 layers, warm lantern, rosy cheeks, belt buckle)
symbols.push({
  id: "dwarf_friend",
  duration: 2.0,
  parts: [],
  layers: [
    shapeLayer("dw_shadow", "M -34,94 A 34,8 0 1,0 34,94 A 34,8 0 1,0 -34,94 Z", radGrad([0, 94], 34, [[0, [14, 10, 8, 160]], [1, [14, 10, 8, 0]]]), { z: 0 }),
    shapeLayer("dw_boots", "M -24,82 L -6,82 L -4,96 L -28,96 Z M 6,82 L 24,82 L 28,96 L 4,96 Z", solid([42, 28, 20, 255]), { z: 1 }),
    shapeLayer("dw_body", "M -28,0 C -34,34 -30,72 -24,86 L 24,86 C 30,72 34,34 28,0 Z", linGrad([-28, 0], [28, 86], [[0, [142, 88, 52, 255]], [1, [74, 44, 26, 255]]]), { cel_shade: { rim: 0.8, shadow: 0.7 }, stroke: stroke([36, 22, 14, 220], 2, true), z: 2 }),
    shapeLayer("dw_belt", "M -30,42 L 30,42 L 30,52 L -30,52 Z", solid([46, 30, 20, 255]), { z: 3 }),
    shapeLayer("dw_buckle", "M -7,40 L 7,40 L 7,54 L -7,54 Z", solid([228, 186, 92, 255]), { stroke: stroke([98, 66, 24, 220], 1.5), z: 3 }),
    shapeLayer("dw_face", "M -22,-22 A 22,20 0 1,0 22,-22 A 22,20 0 1,0 -22,-22 Z", radGrad([-4, -26], 24, [[0, [252, 226, 208, 255]], [1, [224, 182, 162, 255]]]), { z: 4 }),
    shapeLayer("dw_blush", "M -18,-16 A 6,4 0 1,0 -6,-16 A 6,4 0 1,0 -18,-16 Z M 6,-16 A 6,4 0 1,0 18,-16 A 6,4 0 1,0 6,-16 Z", solid([236, 126, 122, 105]), { z: 4 }),
    shapeLayer("dw_beard", "M -24,-12 C -26,18 -12,44 0,48 C 12,44 26,18 24,-12 C 12,-4 -12,-4 -24,-12 Z", linGrad([0, -12], [0, 48], [[0, [248, 246, 242, 255]], [1, [196, 192, 188, 255]]]), { stroke: stroke([124, 118, 114, 180], 1.5, true), z: 5 }),
    shapeLayer("dw_nose", "M -6,-17 A 6,5 0 1,0 6,-17 A 6,5 0 1,0 -6,-17 Z", solid([232, 168, 148, 255]), { z: 6 }),
    shapeLayer("dw_brows", "M -16,-31 Q -10,-35 -4,-31 M 4,-31 Q 10,-35 16,-31", null, { stroke: stroke([238, 234, 230, 255], 3.2), z: 6 }),
    shapeLayer("dw_cap", "M -28,-32 C -24,-68 -4,-96 14,-98 C 18,-76 26,-52 28,-32 C 10,-26 -10,-26 -28,-32 Z", linGrad([-24, -96], [24, -30], [[0, [188, 54, 46, 255]], [1, [118, 26, 24, 255]]]), { cel_shade: { rim: 0.85, shadow: 0.6 }, stroke: stroke([54, 16, 18, 220], 1.8, true), z: 6 }),
    shapeLayer("dw_eyes", "M -13,-24 Q -9,-28 -5,-24 M 5,-24 Q 9,-28 13,-24", null, { stroke: stroke([28, 20, 22, 250], 2.4), z: 7 }),
    shapeLayer("dw_mouth", "M -6,-6 Q 0,-1 6,-6", null, { stroke: stroke([142, 54, 52, 220], 2), z: 7 }),
  ],
});

// Illustration-Grade Royal Prince Symbol (>= 12 layers, full sculpted face, eyes, brows, smile, layered brown hair, gold epaulettes & 6-bone wave cape!)
symbols.push({
  id: "prince_hero",
  duration: 3.0,
  parts: [],
  layers: [
    {
      id: "pr_cape",
      cel_shade: { rim: 0.9, shadow: 0.7 },
      vector_shape: {
        chain_skin: { root: [-26, -86], segments: 6, seg_len: 36, base_angle_deg: 108, wave_amp_deg: 14, wave_freq: 2.2, wave_phase_step: 0.72, widths: [18, 28, 36, 40, 38, 30, 12] },
        fill: linGrad([-110, -88], [-10, 140], [[0, [44, 78, 156, 255]], [1, [18, 34, 78, 255]]]),
        stroke: stroke([14, 22, 48, 225], 1.8, true),
      },
      transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 1 },
    },
    shapeLayer("pr_body", "M -36,-88 C -18,-96 18,-96 36,-88 L 30,96 C 12,102 -12,102 -30,96 Z", linGrad([-36, -90], [36, 96], [[0, [246, 244, 236, 255]], [0.55, [212, 218, 228, 255]], [1, [54, 62, 84, 255]]]), { cel_shade: { rim: 0.9, shadow: 0.65 }, stroke: stroke([28, 32, 46, 225], 2, true), z: 3 }),
    shapeLayer("pr_collar", "M -18,-96 L 18,-96 L 22,-76 C 8,-70 -8,-70 -22,-76 Z", solid([32, 54, 112, 255]), { stroke: stroke([226, 186, 92, 240], 2), z: 4 }),
    shapeLayer("pr_epaulettes", "M -44,-90 C -34,-98 -20,-96 -16,-84 C -28,-80 -38,-82 -44,-90 Z M 44,-90 C 34,-98 20,-96 16,-84 C 28,-80 38,-82 44,-90 Z", solid([232, 192, 96, 255]), { stroke: stroke([112, 78, 26, 220], 1.5), z: 4 }),
    shapeLayer("pr_sash", "M -34,-84 L 30,22 L 16,32 L -36,-64 Z", linGrad([-34, -84], [30, 26], [[0, [244, 206, 114, 255]], [1, [168, 122, 42, 255]]]), { z: 4 }),
    shapeLayer("pr_neck", "M -10,-112 L 10,-112 L 12,-88 L -12,-88 Z", solid([224, 194, 178, 255]), { z: 4 }),
    shapeLayer("pr_head", "M 2,-166 C 24,-164 32,-146 30,-126 C 28,-108 16,-98 2,-96 C -14,-98 -24,-112 -24,-132 C -24,-152 -14,-166 2,-166 Z", radGrad([6, -138], 38, [[0, [252, 234, 220, 255]], [0.7, [242, 216, 200, 255]], [1, [208, 176, 162, 255]]]), { cel_shade: { rim: 0.9, shadow: 0.55 }, stroke: stroke([112, 82, 72, 185], 1.6, true), z: 5 }),
    shapeLayer("pr_brows", "M -6,-142 C 0,-146 8,-146 12,-142 M 18,-142 C 22,-145 26,-144 29,-141", null, { stroke: stroke([44, 30, 24, 240], 2.2), z: 6 }),
    shapeLayer("pr_eyes", "M -3,-133 C 1,-137 8,-137 11,-133 C 8,-129 1,-129 -3,-133 Z M 18,-133 C 21,-137 26,-137 28,-133 C 26,-129 21,-129 18,-133 Z", solid([252, 250, 248, 255]), { z: 6 }),
    shapeLayer("pr_pupils", "M 2,-133 A 3.4,3.6 0 1,0 8.8,-133 A 3.4,3.6 0 1,0 2,-133 Z M 20,-133 A 3.0,3.4 0 1,0 26,-133 A 3.0,3.4 0 1,0 20,-133 Z", solid([38, 68, 118, 255]), { z: 7 }),
    shapeLayer("pr_eye_hl", "M 3,-135 A 1.3,1.3 0 1,0 5.6,-135 A 1.3,1.3 0 1,0 3,-135 Z M 21,-135 A 1.2,1.2 0 1,0 23.4,-135 A 1.2,1.2 0 1,0 21,-135 Z", solid([255, 255, 255, 245]), { z: 7 }),
    shapeLayer("pr_nose", "M 15,-128 C 18,-122 19,-118 14,-116", null, { stroke: stroke([164, 124, 112, 180], 1.5), z: 7 }),
    shapeLayer("pr_mouth", "M 6,-108 C 11,-105 17,-106 20,-109", null, { stroke: stroke([158, 78, 76, 225], 2.0), z: 7 }),
    shapeLayer("pr_hair", "M -28,-132 C -34,-164 -10,-184 12,-180 C 32,-176 36,-156 30,-142 C 20,-156 4,-160 -12,-150 C -18,-138 -20,-124 -22,-114 C -28,-118 -30,-124 -28,-132 Z", linGrad([-28, -180], [32, -132], [[0, [74, 52, 40, 255]], [0.6, [48, 32, 26, 255]], [1, [30, 20, 18, 255]]]), { stroke: stroke([22, 14, 14, 225], 1.6, true), z: 8 }),
    shapeLayer("pr_hair_hl", "M -14,-166 C 0,-174 14,-172 22,-162 C 12,-164 -2,-164 -14,-166 Z", solid([148, 112, 86, 130]), { blend_mode: "screen", z: 9 }),
  ],
});

// Disguised Old Witch Peddler Symbol (for Stage 4 poison apple offer!)
symbols.push({
  id: "witch_peddler",
  duration: 3.0,
  parts: [],
  layers: [
    shapeLayer("wt_cloak", "M -58,-82 C -74,10 -84,96 -74,158 L 62,158 C 58,86 52,4 42,-82 Z", linGrad([-70, -80], [60, 158], [[0, [46, 34, 42, 255]], [1, [20, 14, 22, 255]]]), { cel_shade: { rim: 0.8, shadow: 0.8 }, stroke: stroke([14, 10, 16, 230], 2, true), z: 2 }),
    shapeLayer("wt_hood", "M -48,-96 C -54,-146 -18,-172 16,-164 C 46,-156 54,-120 42,-78 C 14,-70 -24,-72 -48,-96 Z", solid([32, 24, 34, 255]), { stroke: stroke([14, 10, 16, 230], 2, true), z: 4 }),
    shapeLayer("wt_face", "M -28,-132 C -34,-110 -24,-88 -4,-84 C 14,-86 24,-104 20,-128 C 12,-146 -18,-148 -28,-132 Z", solid([198, 178, 164, 255]), { z: 5 }),
    shapeLayer("wt_brows", "M -22,-124 L -6,-116 M 2,-116 L 14,-124", null, { stroke: stroke([42, 34, 38, 240], 2.5), z: 6 }),
    shapeLayer("wt_eyes", "M -18,-115 C -14,-119 -8,-118 -6,-114 C -10,-112 -15,-112 -18,-115 Z M 2,-114 C 5,-118 11,-118 14,-114 C 11,-112 5,-112 2,-114 Z", solid([242, 232, 168, 255]), { z: 6 }),
    shapeLayer("wt_pupils", "M -13,-115 A 2.2,2.2 0 1,0 -8.6,-115 A 2.2,2.2 0 1,0 -13,-115 Z M 6,-115 A 2.2,2.2 0 1,0 10.4,-115 A 2.2,2.2 0 1,0 6,-115 Z", solid([26, 18, 22, 255]), { z: 7 }),
    shapeLayer("wt_nose", "M -4,-112 C -14,-104 -12,-96 -2,-98", null, { stroke: stroke([124, 102, 92, 220], 2), z: 7 }),
    shapeLayer("wt_mouth", "M -14,-90 C -6,-86 4,-86 10,-91", null, { stroke: stroke([98, 42, 48, 235], 2.2), z: 7 }),
    shapeLayer("wt_arm", "M -36,-42 C -74,-34 -106,-16 -132,-4 L -126,12 C -96,4 -64,-8 -32,-12 Z", solid([36, 26, 36, 255]), { stroke: stroke([14, 10, 16, 220], 1.8, true), z: 8 }),
    shapeLayer("wt_hand", "M -130,-4 C -144,-6 -154,2 -148,12 C -138,16 -128,12 -124,6 Z", solid([198, 178, 164, 255]), { z: 9 }),
  ],
});

// ============================================================================
// 5 SHARED PHYSICAL STAGES (Zero scene duplication across 20 shots!)
// ============================================================================
const stages = {
  // STAGE 1: Winter Gothic Window
  stage_winter_window: {
    id: "stage_winter_window",
    name: "第一场 · 冬夜雪窗",
    background: [14, 16, 26, 255],
    post_process: { vignette: 0.36, grain: 0.08, bloom: 0.15 },
    layers: [
      shapeLayer("w_sky", `M 0,0 L ${W},0 L ${W},${H} L 0,${H} Z`, linGrad([0, 0], [0, H], [[0, [24, 34, 62, 255]], [0.5, [68, 92, 134, 255]], [0.85, [164, 184, 212, 255]], [1, [202, 214, 228, 255]]]), { z: 0 }),
      shapeLayer("w_moon_g", "M 680,205 A 150,150 0 1,0 980,205 A 150,150 0 1,0 680,205 Z", radGrad([830, 205], 150, [[0, [244, 248, 255, 165]], [0.38, [186, 212, 244, 65]], [1, [156, 186, 226, 0]]]), { blend_mode: "screen", z: 1 }),
      shapeLayer("w_moon", "M 798,205 A 32,32 0 1,0 862,205 A 32,32 0 1,0 798,205 Z", solid([248, 250, 255, 245]), { z: 2 }),
      shapeLayer("w_mnt", "M 120,540 L 320,320 L 520,425 L 740,275 L 960,400 L 1160,305 L 1280,540 Z", linGrad([0, 275], [0, 540], [[0, [94, 118, 158, 235]], [1, [148, 170, 202, 255]]]), { z: 3 }),
      shapeLayer("w_pines", "M 260,536 L 296,445 L 274,445 L 310,378 L 292,378 L 324,326 L 356,378 L 338,378 L 374,445 L 352,445 L 388,536 Z M 850,536 L 882,452 L 864,452 L 898,388 L 882,388 L 912,336 L 942,388 L 926,388 L 960,452 L 942,452 L 974,536 Z", linGrad([0, 326], [0, 536], [[0, [42, 58, 90, 255]], [1, [22, 32, 54, 255]]]), { z: 4 }),
      { id: "w_snow", weather: { kind: "snow", intensity: 0.72, wind: -28, color: [242, 248, 255, 210] }, transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 5 } },
      shapeLayer("w_mullions", "M 340,120 L 940,560 M 460,100 L 980,476 M 580,100 L 980,380 M 280,180 L 820,580 M 940,120 L 340,560 M 820,100 L 300,476 M 700,100 L 300,380 M 1000,180 L 460,580", null, { stroke: stroke([36, 42, 62, 130], 2.2), z: 6 }),
      shapeLayer("w_wall", `M 0,0 L ${W},0 L ${W},${H} L 0,${H} Z M 316,544 L 316,314 C 316,214 456,144 640,132 C 824,144 964,214 964,314 L 964,544 Z`, linGrad([0, 0], [W, 0], [[0, [14, 14, 22, 255]], [0.25, [28, 26, 38, 255]], [0.5, [22, 22, 34, 255]], [0.75, [28, 26, 38, 255]], [1, [14, 14, 22, 255]]]), { z: 10 }),
      shapeLayer("w_arch_rim", "M 316,544 L 316,314 C 316,214 456,144 640,132 C 824,144 964,214 964,314 L 964,544", null, { stroke: stroke([156, 182, 218, 120], 3.5), z: 11 }),
      shapeLayer("w_sill", "M 288,544 C 360,502 486,492 640,504 C 794,490 914,502 992,544 C 910,564 370,564 288,544 Z", linGrad([0, 492], [0, 564], [[0, [252, 254, 255, 255]], [0.6, [226, 236, 248, 255]], [1, [166, 186, 214, 255]]]), { z: 13 }),
    ],
  },

  // STAGE 2: Gothic Mirror Hall (reused across ALL 5 palace shots!)
  stage_mirror_hall: {
    id: "stage_mirror_hall",
    name: "第二场 · 魔镜大殿",
    background: [14, 13, 24, 255],
    scene_light: { angle_deg: -15, rim_color: [110, 245, 206, 130], shadow_color: [28, 12, 34, 95], rim_width: 4.0, shadow_offset: 8 },
    post_process: { vignette: 0.42, grain: 0.08, bloom: 0.18 },
    layers: [
      shapeLayer("h_bg", `M 0,0 L ${W},0 L ${W},${H} L 0,${H} Z`, linGrad([0, 0], [0, H], [[0, [14, 13, 24, 255]], [0.52, [28, 25, 44, 255]], [0.74, [20, 22, 36, 255]], [1, [10, 12, 20, 255]]]), { z: 0 }),
      shapeLayer("h_arches", "M 170,550 L 170,220 C 170,130 240,86 300,72 C 360,86 430,130 430,220 L 430,550 Z M 850,550 L 850,220 C 850,130 920,86 980,72 C 1040,86 1110,130 1110,220 L 1110,550 Z", linGrad([0, 72], [0, 550], [[0, [16, 18, 32, 255]], [1, [10, 12, 22, 255]]]), { stroke: stroke([56, 52, 78, 120], 2), z: 1 }),
      shapeLayer("h_floor", `M 0,536 L ${W},536 L ${W},${H} L 0,${H} Z`, linGrad([0, 536], [0, H], [[0, [26, 28, 42, 255]], [1, [10, 12, 20, 255]]]), { z: 2 }),
      shapeLayer("h_ref", "M 600,536 L 940,536 L 1060,690 L 480,690 Z", linGrad([770, 536], [770, 690], [[0, [68, 220, 182, 76]], [1, [34, 118, 108, 0]]]), { blend_mode: "screen", z: 3 }),
      symLayer("h_candle_l", "gothic_candle", { pos: [216, 330], scale: [0.95, 0.95], z: 5 }),
      symLayer("h_candle_r", "gothic_candle", { pos: [1082, 330], scale: [0.95, 0.95], time_offset: 0.9, z: 5 }),
      symLayer("h_mirror", "magic_mirror", { pos: [776, 326], scale: [0.84, 0.84], z: 8 }),
      symLayer("h_queen_full", "evil_queen_royal", { pos: [444, 396], scale: [0.96, 0.96], z: 12 }),
      symLayer("h_queen_cu", "evil_queen_closeup", { pos: [560, 420], opacity: 0, z: 15 }),
      shapeLayer("h_fg_l", "M -20,0 L 96,0 L 76,720 L -20,720 Z", solid([9, 9, 15, 255]), { z: 20 }),
      shapeLayer("h_fg_r", `M ${W + 20},0 L ${W - 88},0 L ${W - 68},720 L ${W + 20},720 Z`, solid([9, 9, 15, 255]), { z: 20 }),
    ],
  },

  // STAGE 3: Moonlit Dark Forest (reused across ALL 4 forest escape shots!)
  stage_dark_forest: {
    id: "stage_dark_forest",
    name: "第三场 · 暗夜森林",
    background: [12, 18, 32, 255],
    scene_light: { angle_deg: 235, rim_color: [164, 206, 255, 130], shadow_color: [10, 14, 28, 110], rim_width: 3.5, shadow_offset: 8 },
    post_process: { vignette: 0.48, grain: 0.09, bloom: 0.16 },
    layers: [
      shapeLayer("df_sky", `M 0,0 L ${W},0 L ${W},${H} L 0,${H} Z`, linGrad([0, 0], [0, H], [[0, [10, 16, 32, 255]], [0.55, [22, 36, 58, 255]], [1, [14, 22, 36, 255]]]), { z: 0 }),
      shapeLayer("df_moon", "M 220,165 A 42,42 0 1,0 304,165 A 42,42 0 1,0 220,165 Z", solid([236, 244, 255, 235]), { z: 1 }),
      shapeLayer("df_moon_g", "M 100,165 A 160,160 0 1,0 420,165 A 160,160 0 1,0 100,165 Z", radGrad([260, 165], 160, [[0, [186, 216, 255, 95]], [1, [142, 178, 235, 0]]]), { blend_mode: "screen", z: 1 }),
      shapeLayer("df_trunks_far", "M 140,720 L 165,0 L 210,0 L 200,720 Z M 460,720 L 485,0 L 520,0 L 512,720 Z M 780,720 L 800,0 L 845,0 L 838,720 Z M 1040,720 L 1065,0 L 1110,0 L 1100,720 Z", solid([14, 22, 38, 225]), { z: 3 }),
      shapeLayer("df_ground", "M 0,530 C 320,492 960,502 1280,536 L 1280,720 L 0,720 Z", linGrad([0, 492], [0, 720], [[0, [24, 38, 52, 255]], [1, [10, 14, 24, 255]]]), { z: 5 }),
      // Distant warm cottage lantern glow on far right (discovered in Shot 11!)
      shapeLayer("df_cottage_sil", "M 1010,492 L 1075,436 L 1140,492 L 1134,548 L 1016,548 Z", solid([26, 22, 32, 255]), { z: 6 }),
      shapeLayer("df_cottage_win", "M 1058,498 L 1092,498 L 1092,526 L 1058,526 Z", solid([255, 214, 124, 255]), { z: 7 }),
      shapeLayer("df_cottage_halo", "M 935,512 A 140,140 0 1,0 1215,512 A 140,140 0 1,0 935,512 Z", radGrad([1075, 512], 140, [[0, [255, 198, 96, 125]], [1, [255, 168, 62, 0]]]), { blend_mode: "screen", z: 7 }),
      symLayer("df_sw", "snow_white_hero", { pos: [420, 455], scale: [0.56, 0.56], opacity: 0, z: 10 }),
      symLayer("df_runner", "snow_white_runner", { pos: [420, 465], scale: [1.0, 1.0], z: 10 }),
      { id: "df_mist", particles: { rate: 8, lifetime: 4.0, seed: 42, spread: [1200, 260], velocity: [-45, -8], velocity_jitter: [18, 8], scale_range: [0.8, 1.8] }, vector_shape: { d: "M -36,0 A 36,14 0 1,0 36,0 A 36,14 0 1,0 -36,0 Z", fill: solid([164, 196, 238, 34]) }, blend_mode: "screen", transform: { position: [640, 560], scale: [1, 1], rotation: 0, opacity: 1, z: 12 } },
      // Foreground dark branches (auto-blurred by DoF!)
      shapeLayer("df_fg_l", "M -20,0 L 145,0 L 105,720 L -20,720 Z", solid([8, 11, 20, 245]), { z: 20 }),
      shapeLayer("df_fg_r", `M ${W + 20},0 L ${W - 110},0 L ${W - 75},720 L ${W + 20},720 Z`, solid([8, 11, 20, 245]), { z: 20 }),
    ],
  },

  // STAGE 4: Warm Forest Cottage & Poison Apple
  stage_cottage_apple: {
    id: "stage_cottage_apple",
    name: "第四场 · 木屋与毒苹果",
    background: [32, 22, 18, 255],
    scene_light: { angle_deg: 20, rim_color: [255, 206, 134, 130], shadow_color: [28, 14, 18, 100], rim_width: 3.5, shadow_offset: 7 },
    post_process: { vignette: 0.4, grain: 0.08, bloom: 0.18 },
    layers: [
      shapeLayer("c_wall", `M 0,0 L ${W},0 L ${W},${H} L 0,${H} Z`, linGrad([0, 0], [0, H], [[0, [52, 34, 24, 255]], [0.65, [34, 22, 16, 255]], [1, [20, 12, 10, 255]]]), { z: 0 }),
      // Warm sunlit cottage window
      shapeLayer("c_win", "M 180,140 L 420,140 L 420,390 L 180,390 Z", linGrad([180, 140], [420, 390], [[0, [252, 232, 178, 240]], [1, [168, 186, 134, 235]]]), { stroke: stroke([72, 46, 28, 255], 12), z: 2 }),
      shapeLayer("c_win_bars", "M 300,140 L 300,390 M 180,265 L 420,265", null, { stroke: stroke([72, 46, 28, 255], 8), z: 3 }),
      // Wooden table foreground
      shapeLayer("c_table", `M 0,500 L ${W},500 L ${W},${H} L 0,${H} Z`, linGrad([0, 500], [0, H], [[0, [96, 62, 38, 255]], [1, [48, 30, 18, 255]]]), { stroke: stroke([142, 96, 62, 140], 2), z: 6 }),
      symLayer("c_sw", "snow_white_hero", { pos: [520, 390], scale: [0.85, 0.85], z: 8 }),
      symLayer("c_dw1", "dwarf_friend", { pos: [280, 455], scale: [0.82, 0.82], z: 9 }),
      symLayer("c_dw2", "dwarf_friend", { pos: [920, 458], scale: [0.84, 0.84], color_overrides: { dw_cap: [56, 128, 92, 255] }, z: 9 }),
      symLayer("c_dw3", "dwarf_friend", { pos: [1040, 462], scale: [0.78, 0.78], color_overrides: { dw_cap: [62, 92, 158, 255] }, z: 9 }),
      symLayer("c_witch", "witch_peddler", { pos: [920, 442], scale: [1.02, 1.02], opacity: 0, z: 10 }),
      symLayer("c_apple", "poison_apple", { pos: [760, 442], scale: [0.68, 0.68], z: 12 }),
    ],
  },

  // STAGE 5: Mountain Dawn Glass Coffin & Awakening Finale
  stage_glass_coffin: {
    id: "stage_glass_coffin",
    name: "第五场 · 玻璃棺与破晓",
    background: [34, 52, 66, 255],
    scene_light: { angle_deg: 45, rim_color: [255, 238, 186, 150], shadow_color: [24, 38, 52, 85], rim_width: 4.0, shadow_offset: 7 },
    post_process: { vignette: 0.28, grain: 0.07, bloom: 0.2 },
    layers: [
      shapeLayer("g_sky", `M 0,0 L ${W},0 L ${W},${H} L 0,${H} Z`, linGrad([0, 0], [W, H], [[0, [36, 56, 74, 255]], [0.42, [82, 118, 108, 255]], [0.78, [202, 184, 128, 255]], [1, [242, 214, 156, 255]]]), { z: 0 }),
      shapeLayer("g_sun_halo", "M 340,260 A 320,320 0 1,0 980,260 A 320,320 0 1,0 340,260 Z", radGrad([660, 260], 320, [[0, [255, 248, 218, 215]], [0.45, [244, 214, 142, 92]], [1, [244, 214, 142, 0]]]), { blend_mode: "screen", z: 1 }),
      { id: "g_rays", god_rays: { origin: [820, -40], ray_count: 6, length: 940, spread_deg: 56, angle_deg: 108, color: [255, 242, 192, 76] }, transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 3 } },
      shapeLayer("g_trunks", "M 100,720 L 140,0 L 204,0 L 188,720 Z M 1080,720 L 1110,0 L 1182,0 L 1170,720 Z", linGrad([0, 0], [0, H], [[0, [34, 56, 56, 155]], [1, [20, 36, 40, 210]]]), { z: 4 }),
      // Wide crystal glass coffin resting on stone bier (fully encloses reclining Snow White!)
      shapeLayer("g_bier", "M 320,518 L 990,518 L 1036,640 L 274,640 Z", linGrad([0, 518], [0, 640], [[0, [132, 142, 148, 255]], [1, [62, 70, 78, 255]]]), { stroke: stroke([198, 210, 216, 120], 2), z: 6 }),
      shapeLayer("g_pillow", "M 420,478 C 460,442 540,442 560,478 L 560,514 L 420,514 Z", solid([238, 234, 246, 225]), { z: 8 }),
      symLayer("g_sw", "snow_white_hero", { pos: [640, 388], scale: [1.02, 1.02], slots: { eyes: "closed", bird: "hidden" }, z: 10 }),
      symLayer("g_prince", "prince_hero", { pos: [265, 488], scale: [1.08, 1.08], opacity: 0, z: 11 }),
      shapeLayer("g_coffin_glass", "M 366,348 L 948,348 L 992,516 L 322,516 Z", linGrad([366, 348], [948, 516], [[0, [218, 246, 255, 64]], [0.5, [255, 255, 255, 24]], [1, [176, 224, 242, 68]]]), { blend_mode: "screen", stroke: stroke([232, 250, 255, 195], 3), z: 12 }),
      { id: "g_petals", particles: { rate: 11, lifetime: 4.0, seed: 2026, spread: [1100, 520], velocity: [-26, 22], velocity_jitter: [16, 14], scale_range: [0.45, 1.15] }, vector_shape: { d: "M -6,0 C -2,-5 4,-4 6,0 C 2,5 -4,4 -6,0 Z", fill: solid([255, 244, 212, 190]) }, blend_mode: "screen", transform: { position: [640, 280], scale: [1, 1], rotation: 0, opacity: 0.9, z: 15 } },
      shapeLayer("g_fg_l", "M 0,460 C 86,470 154,530 194,650 L 0,650 Z", solid([18, 34, 34, 215]), { z: 18 }),
      shapeLayer("g_fg_r", `M ${W},440 C ${W - 92},465 ${W - 156},538 ${W - 188},650 L ${W},650 Z`, solid([18, 34, 34, 215]), { z: 18 }),
    ],
  },
};

// ============================================================================
// 20 CONTINUOUS CINEMA SHOTS ACROSS THE 5 SHARED STAGES
// ============================================================================
let t = 0;
function addShot(spec) {
  const s = { ...spec, start: Number(t.toFixed(2)) };
  t += spec.duration;
  return s;
}

const shots = [
  // --- STAGE 1: WINTER WINDOW (3 shots) ---
  addShot({
    id: "s01_window_wide",
    label: "1-1 暴雪窗景 [WIDE]",
    stage: "stage_winter_window",
    duration: 3.0,
    camera: { position: kf([[0, [0, -8]], [3.0, [0, 10], "ease_in_out"]]), zoom: kf([[0, 0.96], [3.0, 1.06, "ease_in_out"]]), roll: 0, z: 0, perspective: 0 },
    transition_in: { kind: "fade", duration: 0.6 },
    extra_layers: [...letterbox(), ...subtitle("s01_sub", "深冬，雪落乌木窗。", 3.0)],
  }),
  addShot({
    id: "s02_blood_insert",
    label: "1-2 三滴红血 [INSERT]",
    stage: "stage_winter_window",
    duration: 3.0,
    camera: { position: kf([[0, [0, 145]], [3.0, [0, 162], "ease_in_out"]]), zoom: kf([[0, 2.05], [3.0, 2.28, "ease_in_out"]]), roll: 0, z: 0, perspective: 0 },
    extra_layers: [
      shapeLayer("s02_b1", "M -14,0 A 14,6.5 0 1,0 14,0 A 14,6.5 0 1,0 -14,0 Z", radGrad([-3, -2], 14, [[0, [238, 42, 60, 255]], [1, [118, 8, 22, 230]]]), { pos: [586, 524], scale: kf([[0.35, [0.05, 0.05]], [0.6, [1.12, 1.05], "back_out"], [0.9, [1, 1]]]), opacity: kf([[0.35, 0], [0.4, 1]]), z: 16 }),
      shapeLayer("s02_b2", "M -18,0 A 18,8 0 1,0 18,0 A 18,8 0 1,0 -18,0 Z", radGrad([-4, -2], 18, [[0, [242, 46, 62, 255]], [1, [120, 8, 24, 235]]]), { pos: [642, 518], scale: kf([[1.05, [0.05, 0.05]], [1.3, [1.14, 1.06], "back_out"], [1.6, [1, 1]]]), opacity: kf([[1.05, 0], [1.1, 1]]), z: 16 }),
      shapeLayer("s02_b3", "M -12,0 A 12,5.5 0 1,0 12,0 A 12,5.5 0 1,0 -12,0 Z", radGrad([-2, -1], 12, [[0, [236, 40, 58, 255]], [1, [112, 8, 20, 230]]]), { pos: [692, 526], scale: kf([[1.75, [0.05, 0.05]], [2.0, [1.12, 1.05], "back_out"], [2.3, [1, 1]]]), opacity: kf([[1.75, 0], [1.8, 1]]), z: 16 }),
      ...letterbox(),
      ...subtitle("s02_sub", "「愿我的女儿肤如白雪，唇如鲜血，发如乌木。」", 3.0),
    ],
  }),
  addShot({
    id: "s03_match_cut_sw",
    label: "1-3 红血匹配切公主 [CU]",
    stage: "stage_glass_coffin",
    duration: 2.8,
    camera: { position: kf([[0, [0, -34]], [2.8, [0, -18], "ease_in_out"]]), zoom: kf([[0, 1.24], [2.8, 1.12, "ease_in_out"]]), roll: 0, z: 0, perspective: 0, focus_z: 10, aperture: 0.35 },
    transition_in: { kind: "flash_cut", duration: 0.3 },
    transition_out: { kind: "fade", duration: 0.4 },
    overrides: {
      g_bier: { hidden: true },
      g_pillow: { hidden: true },
      g_coffin_glass: { hidden: true },
      g_sw: { symbol_instance: { slots: { eyes: "open", bird: "shown" } } },
    },
    extra_layers: [...letterbox(), ...subtitle("s03_sub", "白雪公主一天天长大，比晨光还要明艳。", 2.8)],
  }),

  // --- STAGE 2: MIRROR HALL (5 shots sharing ONE physical hall!) ---
  addShot({
    id: "s04_hall_master",
    label: "2-1 魔镜大殿全景 [WIDE]",
    stage: "stage_mirror_hall",
    duration: 3.0,
    camera: { position: kf([[0, [-18, 0]], [3.0, [14, -6], "ease_in_out"]]), zoom: kf([[0, 0.98], [3.0, 1.07, "ease_in_out"]]), roll: 0, z: 0, perspective: 0, focus_z: 10, aperture: 0.25 },
    transition_in: { kind: "fade", duration: 0.4 },
    overrides: {
      h_queen_full: { transform: { position: kf([[0, [368, 396]], [3.0, [444, 396], "ease_out"]]) } },
    },
    extra_layers: [...letterbox()],
  }),
  addShot({
    id: "s05_queen_asks",
    label: "2-2 王后傲慢问镜 [MCU]",
    stage: "stage_mirror_hall",
    duration: 3.2,
    camera: { position: kf([[0, [0, 0]], [3.2, [14, -6], "cubic_bezier(0.22,1,0.36,1)"]]), zoom: kf([[0, 1.02], [3.2, 1.09, "ease_in_out"]]), roll: 0, z: 0, perspective: 0, focus_z: 15, aperture: 0.32 },
    overrides: {
      h_queen_full: { hidden: true },
      h_mirror: { hidden: true },
      h_queen_cu: {
        transform: { opacity: 1, position: [560, 420] },
        symbol_instance: {
          auto_lip_sync: true,
          slots: { eyes: "proud", brows: "proud", mouth: "speak" },
          rig_params: { head_turn: kf([[0, 0.15], [1.6, 0.55, "cubic_bezier(0.22,1,0.36,1)"], [3.2, 0.35]]) },
        },
      },
    },
    extra_layers: [...letterbox(), ...subtitle("s05_sub", "「魔镜啊魔镜，谁是世上最美的女人？」", 3.2)],
  }),
  addShot({
    id: "s06_mirror_reverse",
    label: "2-3 魔镜反打宣判 [CU]",
    stage: "stage_mirror_hall",
    duration: 3.2,
    camera: { position: kf([[0, [136, -34]], [3.2, [136, -42], "ease_in_out"]]), zoom: kf([[0, 1.48], [3.2, 1.66, "ease_in_out"]]), roll: 0, z: 0, perspective: 0, focus_z: 8, aperture: 0.25 },
    overrides: { h_queen_full: { hidden: true } },
    extra_layers: [...letterbox(), ...subtitle("s06_sub", "「王后，您很美——可白雪公主比您美上一千倍。」", 3.2)],
  }),
  addShot({
    id: "s07_queen_shock",
    label: "2-4 嫉妒震惊快切 [ECU]",
    stage: "stage_mirror_hall",
    duration: 2.2,
    scene_light: { angle_deg: 210, rim_color: [255, 78, 96, 175], shadow_color: [22, 6, 18, 120], rim_width: 4.5, shadow_offset: 9 },
    post_process: { vignette: 0.56, grain: 0.11, bloom: 0.24 },
    camera: {
      position: kf([[0, [0, 0]], [2.2, [0, -14], "ease_in_out"]]),
      zoom: kf([[0, 1.08], [0.4, 1.22, "back_out"], [2.2, 1.26]]),
      roll: kf([[0, 0], [0.4, -2.0, "back_out"], [2.2, -2.6]]),
      shake: { intensity: kf([[0, 16], [0.55, 3.0, "ease_out"], [2.2, 0.8]]), freq: 24, roll_deg: 1.0 },
      z: 0, perspective: 0,
    },
    overrides: {
      h_queen_full: { hidden: true },
      h_mirror: { hidden: true },
      h_queen_cu: {
        transform: { opacity: 1, position: [640, 420] },
        symbol_instance: {
          slots: { eyes: "shock", brows: "rage", mouth: "gasp" },
          rig_params: { head_turn: kf([[0, 0.3], [0.4, -0.08, "back_out"], [2.2, -0.18]]) },
        },
      },
    },
    extra_layers: [
      shapeLayer("s07_red", `M 0,0 L ${W},0 L ${W},${H} L 0,${H} Z`, solid([198, 22, 44, 130]), { blend_mode: "screen", opacity: kf([[0, 0.9], [0.5, 0.25]]), z: 14 }),
      ...letterbox(),
    ],
  }),
  addShot({
    id: "s08_order_wide",
    label: "2-5 暗殿下令 [WIDE]",
    stage: "stage_mirror_hall",
    duration: 2.4,
    scene_light: { angle_deg: 210, rim_color: [242, 72, 92, 135], shadow_color: [18, 6, 16, 110], rim_width: 3.5, shadow_offset: 8 },
    camera: { position: kf([[0, [0, 0]], [2.4, [-12, 4], "ease_in_out"]]), zoom: kf([[0, 1.08], [2.4, 0.96, "ease_in_out"]]), roll: 0, z: 0, perspective: 0 },
    transition_out: { kind: "fade", duration: 0.4 },
    extra_layers: [...letterbox(), ...subtitle("s08_sub", "「带她进森林——永远不要再回来。」", 2.4)],
  }),

  // --- STAGE 3: DARK FOREST (4 shots sharing ONE moonlit forest!) ---
  addShot({
    id: "s09_forest_run",
    label: "3-1 月夜逃亡 [WIDE]",
    stage: "stage_dark_forest",
    duration: 2.8,
    camera: { position: kf([[0, [-60, 0]], [2.8, [60, 0], "ease_in_out"]]), zoom: 1.04, roll: 0, z: 0, perspective: 0, focus_z: 10, aperture: 0.3 },
    transition_in: { kind: "fade", duration: 0.4 },
    overrides: {
      df_runner: {
        transform: {
          position: kf([[0, [240, 462]], [2.8, [820, 462]]]),
        },
      },
    },
    extra_layers: [...letterbox(), ...subtitle("s09_sub", "猎人不忍下手，放她独自逃入黑暗深林。", 2.8)],
  }),
  addShot({
    id: "s10_forest_fear_cu",
    label: "3-2 惊恐回眸 [CU]",
    stage: "stage_dark_forest",
    duration: 2.4,
    camera: {
      position: kf([[0, [-60, 42]], [2.4, [-40, 36], "ease_in_out"]]),
      zoom: kf([[0, 1.9], [2.4, 2.08, "ease_in_out"]]),
      shake: { intensity: 3.2, freq: 14, roll_deg: 0.5 },
      roll: 0, z: 0, perspective: 0, focus_z: 10, aperture: 0.35,
    },
    overrides: {
      df_runner: { hidden: true },
      df_sw: { transform: { opacity: 1, position: [580, 442] } },
    },
    extra_layers: [...letterbox()],
  }),
  addShot({
    id: "s11_cottage_discover",
    label: "3-3 发现暖灯木屋 [POV]",
    stage: "stage_dark_forest",
    duration: 2.6,
    camera: { position: kf([[0, [220, 80]], [2.6, [380, 118], "cubic_bezier(0.22,1,0.36,1)"]]), zoom: kf([[0, 1.3], [2.6, 1.95, "ease_in_out"]]), roll: 0, z: 0, perspective: 0, focus_z: 7, aperture: 0.32 },
    overrides: { df_sw: { hidden: true }, df_runner: { hidden: true } },
    extra_layers: [...letterbox(), ...subtitle("s11_sub", "深林尽头，一扇点着暖灯的小木屋出现在眼前。", 2.6)],
  }),
  addShot({
    id: "s12_run_to_cottage",
    label: "3-4 奔向暖光 [WIDE]",
    stage: "stage_dark_forest",
    duration: 2.6,
    camera: { position: kf([[0, [80, 16]], [2.6, [180, 24], "ease_in_out"]]), zoom: kf([[0, 1.05], [2.6, 1.2, "ease_in_out"]]), roll: 0, z: 0, perspective: 0, focus_z: 10, aperture: 0.25 },
    transition_out: { kind: "fade", duration: 0.45 },
    overrides: {
      df_runner: { transform: { position: kf([[0, [620, 466]], [2.6, [950, 492], "ease_out"]]), scale: kf([[0, [0.92, 0.92]], [2.6, [0.58, 0.58]]]) } },
    },
    extra_layers: [...letterbox()],
  }),

  // --- STAGE 4: COTTAGE & POISON APPLE (4 shots sharing ONE cottage!) ---
  addShot({
    id: "s13_cottage_warm",
    label: "4-1 暖灯木屋 [WIDE]",
    stage: "stage_cottage_apple",
    duration: 2.8,
    camera: { position: kf([[0, [-14, 0]], [2.8, [14, 0], "ease_in_out"]]), zoom: kf([[0, 0.98], [2.8, 1.06, "ease_in_out"]]), roll: 0, z: 0, perspective: 0, focus_z: 8, aperture: 0.22 },
    transition_in: { kind: "fade", duration: 0.45 },
    overrides: { c_apple: { hidden: true } },
    extra_layers: [...letterbox(), ...subtitle("s13_sub", "七个小矮人收留了她，叮嘱她绝不可给陌生人开门。", 2.8)],
  }),
  addShot({
    id: "s14_apple_insert",
    label: "4-2 毒苹果极特写 [INSERT]",
    stage: "stage_cottage_apple",
    duration: 2.8,
    camera: { position: kf([[0, [118, 82]], [2.8, [120, 82], "ease_in_out"]]), zoom: kf([[0, 1.75], [2.8, 2.25, "cubic_bezier(0.22,1,0.36,1)"]]), roll: 0, z: 0, perspective: 0, focus_z: 12, aperture: 0.4 },
    overrides: {
      c_sw: { hidden: true },
      c_dw1: { hidden: true },
      c_dw2: { hidden: true },
      c_dw3: { hidden: true },
      c_witch: { transform: { opacity: 1, position: [918, 444] } },
    },
    extra_layers: [...letterbox(), ...subtitle("s14_sub", "直到伪装成农妇的王后，递出一枚半红半白的毒苹果。", 2.8)],
  }),
  addShot({
    id: "s15_apple_fall",
    label: "4-3 毒发落果 [ECU]",
    stage: "stage_cottage_apple",
    duration: 2.4,
    post_process: { vignette: 0.62, grain: 0.11, bloom: 0.14 },
    camera: {
      position: [120, 118],
      zoom: kf([[0, 1.9], [2.4, 2.15, "ease_out"]]),
      shake: { intensity: kf([[0, 12], [0.45, 2.0, "ease_out"], [2.4, 0]]), freq: 20, roll_deg: 0.7 },
      roll: 0, z: 0, perspective: 0, focus_z: 12, aperture: 0.35,
    },
    overrides: {
      c_sw: { hidden: true },
      c_dw1: { hidden: true },
      c_dw2: { hidden: true },
      c_dw3: { hidden: true },
      c_apple: {
        transform: {
          position: kf([[0, [760, 390]], [0.55, [760, 505], "bounce_out"], [2.4, [820, 512], "ease_out"]]),
          rotation: kf([[0, 0], [0.55, 42, "bounce_out"], [2.4, 118, "ease_out"]]),
        },
      },
    },
    extra_layers: [...letterbox(), ...subtitle("s15_sub", "红苹果刚一入口，公主便失去了呼吸。", 2.4)],
  }),
  addShot({
    id: "s16_sleep_pullout",
    label: "4-4 沉睡拉远 [WIDE]",
    stage: "stage_cottage_apple",
    duration: 3.0,
    post_process: { vignette: 0.58, grain: 0.09, bloom: 0.12 },
    camera: { position: kf([[0, [0, 0]], [3.0, [0, -10], "ease_in_out"]]), zoom: kf([[0, 1.1], [3.0, 0.94, "ease_in_out"]]), roll: 0, z: 0, perspective: 0 },
    transition_out: { kind: "fade", duration: 0.55 },
    overrides: {
      c_sw: { transform: { position: [520, 445], rotation: -12 }, symbol_instance: { slots: { eyes: "closed" } } },
    },
    extra_layers: [...letterbox()],
  }),

  // --- STAGE 5: MOUNTAIN GLASS COFFIN & DAWN AWAKENING (4 shots sharing ONE stage!) ---
  addShot({
    id: "s17_coffin_wide",
    label: "5-1 山巅玻璃棺 [WIDE]",
    stage: "stage_glass_coffin",
    duration: 3.2,
    camera: { position: kf([[0, [0, 10]], [3.2, [0, -8], "ease_in_out"]]), zoom: kf([[0, 0.95], [3.2, 1.06, "ease_in_out"]]), roll: 0, z: 0, perspective: 0, focus_z: 10, aperture: 0.25 },
    transition_in: { kind: "fade", duration: 0.6 },
    overrides: {
      g_sw: { transform: { position: [648, 444], scale: [0.46, 0.46], rotation: -88 }, symbol_instance: { slots: { eyes: "closed", bird: "hidden" } } },
      g_prince: { transform: { opacity: 1, position: kf([[0, [215, 492]], [3.2, [275, 492], "ease_out"]]) } },
    },
    extra_layers: [...letterbox(), ...subtitle("s17_sub", "小矮人舍不得将她埋入泥土，造了一口透明玻璃棺守在山巅。", 3.2)],
  }),
  addShot({
    id: "s18_coffin_cu",
    label: "5-2 棺中沉睡 [CU]",
    stage: "stage_glass_coffin",
    duration: 2.8,
    camera: { position: kf([[0, [0, -42]], [2.8, [0, -52], "ease_in_out"]]), zoom: kf([[0, 1.48], [2.8, 1.66, "ease_in_out"]]), roll: 0, z: 0, perspective: 0, focus_z: 10, aperture: 0.36 },
    overrides: {
      g_sw: { transform: { position: [640, 444], scale: [0.58, 0.58], rotation: -86 }, symbol_instance: { slots: { eyes: "closed", bird: "hidden" } } },
    },
    extra_layers: [...letterbox()],
  }),
  addShot({
    id: "s19_awakening_ecu",
    label: "5-3 震动落果·睁眼苏醒 [ECU]",
    stage: "stage_glass_coffin",
    duration: 3.0,
    camera: {
      position: [0, -56],
      zoom: kf([[0, 1.68], [3.0, 1.52, "ease_in_out"]]),
      shake: { intensity: kf([[0, 7], [0.45, 0, "ease_out"], [3.0, 0]]), freq: 18, roll_deg: 0.4 },
      roll: 0, z: 0, perspective: 0, focus_z: 10, aperture: 0.38,
    },
    overrides: {
      g_coffin_glass: { transform: { opacity: kf([[0, 0.9], [1.2, 0.15, "ease_out"]]) } },
      g_sw: {
        symbol_instance: {
          slots: { eyes: kf([[0, "closed"], [0.95, "open"]]) },
        },
      },
    },
    extra_layers: [...letterbox(), ...subtitle("s19_sub", "抬棺时的轻轻一震，卡在喉间的毒苹果落出——她慢慢睁开了双眼。", 3.0)],
  }),
  addShot({
    id: "s20_dawn_finale",
    label: "5-4 破晓重逢大结局 [WIDE]",
    stage: "stage_glass_coffin",
    duration: 3.8,
    camera: { position: kf([[0, [0, 10]], [3.8, [0, -10], "ease_in_out"]]), zoom: kf([[0, 1.0], [3.8, 1.09, "ease_in_out"]]), roll: 0, z: 0, perspective: 0, focus_z: 10, aperture: 0.36 },
    transition_in: { kind: "iris_circle", duration: 0.7 },
    transition_out: { kind: "fade", duration: 0.8 },
    overrides: {
      g_bier: { hidden: true },
      g_pillow: { hidden: true },
      g_coffin_glass: { hidden: true },
      g_sw: { transform: { position: [640, 388], scale: [1.06, 1.06] }, symbol_instance: { slots: { eyes: "open", bird: "shown" } } },
    },
    extra_layers: [...letterbox(), ...subtitle("s20_sub", "寒冬散去，白雪公主在晨光与祝福中迎来新生。", 3.8)],
  }),
];

// Full Synchronized Cinema Soundtrack & Foley Cues (with J-Cut cross-stage audio bridges!)
const soundCues = [
  { time: 0.1, duration: 5.5, kind: "wind", gain: 0.12 },
  { time: 0.2, duration: 4.5, kind: "music_chord", notes: [220, 261.63, 329.63, 392], arp: true, gain: 0.15 },
  { time: 3.35, duration: 0.28, kind: "blood_drop", freq: 760, gain: 0.22 },
  { time: 4.05, duration: 0.28, kind: "blood_drop", freq: 680, gain: 0.24 },
  { time: 4.75, duration: 0.28, kind: "blood_drop", freq: 620, gain: 0.22 },
  { time: 6.0, duration: 2.8, kind: "music_chord", notes: [293.66, 369.99, 440, 587.33], arp: true, gain: 0.15 },
  { time: 9.0, duration: 5.0, kind: "music_chord", notes: [146.83, 220, 261.63, 329.63], arp: false, gain: 0.16 },
  { time: 15.1, duration: 3.2, kind: "magic_hum", notes: [185, 277.18, 369.99, 440], gain: 0.18 },
  { time: 18.25, duration: 2.4, kind: "dramatic_sting", notes: [73.42, 110, 155.56, 233.08], gain: 0.25 },
  // J-Cut: Forest wind starts 0.5s BEFORE cutting to Stage 3 (at 22.8s)!
  { time: 22.3, duration: 6.5, kind: "wind", gain: 0.16 },
  { time: 23.0, duration: 5.0, kind: "music_chord", notes: [130.81, 155.56, 196, 233.08], arp: false, gain: 0.15 },
  { time: 28.2, duration: 4.2, kind: "music_chord", notes: [261.63, 329.63, 392, 523.25], arp: true, gain: 0.14 },
  { time: 33.4, duration: 4.0, kind: "music_chord", notes: [293.66, 349.23, 440, 523.25], arp: true, gain: 0.14 },
  { time: 38.8, duration: 2.2, kind: "dramatic_sting", notes: [82.41, 123.47, 164.81], gain: 0.22 },
  { time: 44.5, duration: 5.5, kind: "music_chord", notes: [220, 277.18, 329.63, 440], arp: true, gain: 0.16 },
  { time: 50.8, duration: 1.0, kind: "iris_whoosh", gain: 0.16 },
  { time: 51.4, duration: 5.0, kind: "music_chord", notes: [293.66, 369.99, 440, 587.33, 739.99], arp: true, gain: 0.18 },
  { time: 53.6, duration: 0.6, kind: "bird_chirp", notes: [1880, 2360, 2120], gain: 0.14 },
];

const project = {
  schema: "vectorfilm.scene/v1",
  project: "snow-white-featurette",
  title: "白雪公主 · 五大片场 20 镜头电影版",
  duration: Number(t.toFixed(2)),
  canvas: { width: W, height: H, background: [14, 16, 26, 255] },
  style_profile: {
    stroke_scale: 1.0,
    force_ink: true,
    default_cel_shade: { rim: 0.72, shadow: 0.52 },
    grain: 0.08,
    bloom: 0.16,
  },
  assets: [],
  audio: [
    { id: "v01", source: "/audio/v01_window.wav", start: 0.4, volume: 0.95, kind: "voice" },
    { id: "v02", source: "/audio/v02_queen_ask.wav", start: 11.9, volume: 0.95, kind: "voice", detune: -180, rate: 0.96 },
    { id: "v03", source: "/audio/v03_mirror.wav", start: 15.1, volume: 0.95, kind: "voice", detune: -340, lowpass: 1850, echo: 0.42, echo_delay: 0.18 },
    { id: "v04", source: "/audio/v04_order.wav", start: 20.5, volume: 0.95, kind: "voice", detune: -200, rate: 0.95 },
    { id: "v05", source: "/audio/v05_forest.wav", start: 23.0, volume: 0.95, kind: "voice" },
    { id: "v06", source: "/audio/v06_cottage.wav", start: 33.4, volume: 0.95, kind: "voice" },
    { id: "v07", source: "/audio/v07_apple.wav", start: 36.2, volume: 0.95, kind: "voice", detune: -240, lowpass: 2100 },
    { id: "v08", source: "/audio/v08_coffin.wav", start: 44.8, volume: 0.95, kind: "voice" },
    { id: "v09", source: "/audio/v09_awake.wav", start: 50.6, volume: 0.95, kind: "voice" },
  ],
  sound_cues: soundCues,
  symbols,
  stages,
  shots,
};

const outPath = path.resolve("c:/Users/imjzq/Projects/vectorfilm/examples/snow-white-featurette.json");
fs.writeFileSync(outPath, JSON.stringify(project, null, 2), "utf8");
const kb = (fs.statSync(outPath).size / 1024).toFixed(1);
console.log(`Generated ${outPath} (${kb} KB, ${Object.keys(stages).length} stages, ${shots.length} shots, ${soundCues.length} cues, ${project.duration}s)`);
