#!/usr/bin/env node
/**
 * VectorFilm Commercial Motion-Graphics & Storybook Visual Kit
 * (`packs/motion-graphics-kit/storybook-mg.mjs`)
 *
 * Route A: 100% Pure-Vector, Kurzgesagt / Cartoon-Saloon inspired Motion Graphics Kit.
 *   - Unified geometric art direction (NO mismatched DiceBear/capsule Franken-puppets!)
 *   - Multi-layer 2.5D parallax stages with atmospheric lighting, god rays & particles
 *   - Hero Macro Insert compositions (visual storytelling > talking puppets!)
 *   - Clean stylized storybook characters with cohesive proportions & zero-bug expressions
 */

const solid = (c) => ({ kind: "solid", color: c });
const linGrad = (x0, y0, x1, y1, c0, c1) => ({ kind: "linear_gradient", start: [x0, y0], end: [x1, y1], color_start: c0, color_end: c1 });
const radGrad = (cx, cy, r, c0, c1) => ({ kind: "radial_gradient", center: [cx, cy], radius: r, color_inner: c0, color_outer: c1 });
const shade = (c, f) => [Math.max(0, Math.min(255, Math.round(c[0] * f))), Math.max(0, Math.min(255, Math.round(c[1] * f))), Math.max(0, Math.min(255, Math.round(c[2] * f))), c[3] ?? 255];

function particleLayer(id, { rate = 16, lifetime = 4.2, spread = [880, 480], velocity = [0, 38], jitter = [18, 14], color = [255, 255, 255, 210], pos = [640, 280], z = 20, seed = 42 } = {}) {
  return {
    id,
    particles: { seed, rate, lifetime, spread, velocity, velocity_jitter: jitter, gravity: [0, 0], color, scale_range: [0.55, 1.35] },
    transform: { position: pos, scale: [1, 1], rotation: 0, opacity: 1, z },
  };
}

function vecLayer(id, d, fill, z, opts = {}) {
  return {
    id,
    vector_shape: {
      d,
      ...(fill ? { fill } : {}),
      ...(opts.stroke ? { stroke: opts.stroke } : {}),
    },
    cel_shade: false,
    ...(opts.blend_mode ? { blend_mode: opts.blend_mode } : {}),
    transform: {
      position: opts.pos || [0, 0],
      scale: opts.scale || [1, 1],
      rotation: opts.rot || 0,
      opacity: opts.opacity ?? 1,
      z,
    },
  };
}

// ═════════════════════════════════════════════════════════════════════════════
// 1. UNIFIED STYLIZED STORYBOOK CHARACTERS (Cartoon Saloon / Kurzgesagt Style)
//    100% cohesive proportions, zero mismatched face offsets, zero joint cracks!
// ═════════════════════════════════════════════════════════════════════════════
export function buildStylizedCharacterSymbol(spec) {
  const skin = spec.skin || [252, 228, 214, 255];
  const hair = spec.hair || [26, 28, 42, 255];
  const primary = spec.primary || [44, 78, 152, 255];
  const primaryDark = shade(primary, 0.65);
  const secondary = spec.secondary || [244, 202, 88, 255];
  const secondaryDark = shade(secondary, 0.78);
  const accent = spec.accent || [214, 54, 70, 255];
  const ink = [22, 20, 32, 230];
  const white = [252, 250, 246, 255];
  const isGown = spec.archetype === "gown" || spec.archetype === "queen";
  const isSmall = spec.archetype === "dwarf";
  const H = isSmall ? 0.78 : 1.0;
  const f = (n) => Number((n * H).toFixed(1));
  const L = [];
  const add = (id, d, fill, z, extra = {}) => {
    L.push({
      id,
      ...(extra.bone ? { bone_bind: extra.bone } : {}),
      ...(extra.slot ? { slot: extra.slot, slot_variant: extra.slot_variant } : {}),
      vector_shape: { d, ...(fill ? { fill } : {}), ...(extra.stroke ? { stroke: extra.stroke } : {}) },
      cel_shade: false,
      transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z },
    });
  };

  // Soft contact shadow at y=0
  add("shadow", "M -58,-4 C -58,-14 58,-14 58,-4 C 58,6 -58,6 -58,-4 Z",
    radGrad(0, -4, 58, [12, 14, 24, 90], [12, 14, 24, 0]), 0);

  // Flowing back hair or cloak (rich motion-graphics silhouette!)
  if (spec.longHair) {
    add("hair_back",
      `M -42,${f(-268)} C -58,${f(-220)} -62,${f(-155)} -48,${f(-122)} C -18,${f(-110)} 18,${f(-110)} 46,${f(-126)} C 56,${f(-160)} 52,${f(-222)} 38,${f(-268)} Z`,
      linGrad(0, f(-270), 0, f(-120), hair, shade(hair, 0.72)), 1, { bone: "head" });
  }
  if (spec.cloak) {
    const cc = spec.cloakColor || primaryDark;
    add("cloak_back",
      `M -28,${f(-208)} C -64,${f(-140)} -82,${f(-58)} -88,${f(-8)} C -30,${f(4)} 30,${f(4)} 76,${f(-12)} C 62,${f(-72)} 48,${f(-146)} 26,${f(-208)} Z`,
      linGrad(0, f(-208), 0, f(-8), cc, shade(cc, 0.65)), 2, { bone: "cloak" });
  }

  // Clean stylized lower body with articulated stride legs (`leg_l`, `leg_r`) so running & marching stride naturally!
  if (isGown) {
    add("shoe_l", `M -24,${f(-20)} L -6,${f(-20)} L -4,${f(-2)} C -12,${f(2)} -24,${f(2)} -26,${f(-4)} Z`, solid(shade(accent, 0.85)), 4, { bone: "leg_l" });
    add("shoe_r", `M 6,${f(-20)} L 24,${f(-20)} L 28,${f(-4)} C 26,${f(2)} 10,${f(2)} 6,${f(-2)} Z`, solid(accent), 4, { bone: "leg_r" });
    add("skirt_base",
      `M -26,${f(-148)} C -58,${f(-98)} -76,${f(-36)} -80,${f(-12)} C -36,${f(-2)} 36,${f(-2)} 80,${f(-12)} C 76,${f(-36)} 58,${f(-98)} 26,${f(-148)} Z`,
      linGrad(0, f(-148), 0, f(-10), secondary, secondaryDark), 5, { bone: "hip" });
    add("skirt_highlight",
      `M -6,${f(-144)} C -18,${f(-92)} -24,${f(-38)} -22,${f(-10)} L 16,${f(-8)} C 18,${f(-40)} 14,${f(-94)} 8,${f(-144)} Z`,
      solid([255, 255, 255, 42]), 6, { bone: "hip" });
  } else {
    add("leg_l_shape", `M -22,${f(-112)} L -4,${f(-112)} L -6,${f(-8)} L -26,${f(-8)} Z`, solid(shade(secondary, 0.85)), 4, { bone: "leg_l" });
    add("boot_l_shape", `M -28,${f(-20)} L -4,${f(-20)} L -2,${f(-2)} C -12,${f(2)} -28,${f(2)} -30,${f(-4)} Z`, solid(shade(primaryDark, 0.85)), 5, { bone: "leg_l" });
    add("leg_r_shape", `M 4,${f(-112)} L 22,${f(-112)} L 26,${f(-8)} L 6,${f(-8)} Z`, linGrad(4, f(-112), 26, f(-8), secondary, secondaryDark), 6, { bone: "leg_r" });
    add("boot_r_shape", `M 4,${f(-20)} L 28,${f(-20)} L 34,${f(-4)} C 32,${f(2)} 10,${f(2)} 4,${f(-2)} Z`, solid(primaryDark), 7, { bone: "leg_r" });
  }

  // Stylized torso / bodice / tunic with warm rim shading
  add("torso_main",
    isGown
      ? `M -28,${f(-212)} C -12,${f(-204)} 12,${f(-204)} 28,${f(-212)} L 26,${f(-144)} C 10,${f(-136)} -10,${f(-136)} -26,${f(-144)} Z`
      : `M -34,${f(-212)} C -12,${f(-204)} 12,${f(-204)} 34,${f(-212)} L 28,${f(-106)} C 12,${f(-100)} -12,${f(-100)} -28,${f(-106)} Z`,
    linGrad(-30, f(-212), 30, f(-110), shade(primary, 1.15), primaryDark), 8, { bone: "torso" });

  // Sash / belt / collar accents
  add("sash",
    `M -28,${f(-148)} L 28,${f(-148)} L 27,${f(-136)} L -27,${f(-136)} Z`,
    solid(accent), 9, { bone: "torso" });
  if (isGown) {
    add("collar",
      `M -26,${f(-212)} C -44,${f(-236)} -32,${f(-254)} -12,${f(-242)} L -10,${f(-214)} Z M 26,${f(-212)} C 44,${f(-236)} 32,${f(-254)} 12,${f(-242)} L 10,${f(-214)} Z`,
      solid(white), 10, { bone: "torso" });
  }

  // Expressive stylized arms (clean single-arc motion-graphics arms, bound to arm_r for graceful gestures!)
  add("arm_l",
    `M -28,${f(-204)} C -46,${f(-182)} -48,${f(-146)} -38,${f(-124)} C -32,${f(-118)} -24,${f(-124)} -26,${f(-132)} C -34,${f(-152)} -32,${f(-178)} -20,${f(-196)} Z`,
    solid(shade(primary, 0.85)), 7, { bone: "torso" });
  add("arm_r",
    `M 24,${f(-204)} C 44,${f(-184)} 52,${f(-150)} 42,${f(-126)} C 36,${f(-120)} 28,${f(-124)} 30,${f(-134)} C 36,${f(-154)} 32,${f(-178)} 18,${f(-196)} Z`,
    solid(primary), 12, { bone: "arm_r" });
  add("hand_r",
    `M 30,${f(-126)} C 28,${f(-116)} 42,${f(-114)} 44,${f(-124)} C 45,${f(-130)} 32,${f(-132)} 30,${f(-126)} Z`,
    solid(skin), 13, { bone: "arm_r" });

  // Clean geometric 3/4 Head (ALL facial features anchored to ONE exact center (0, -258*H) -> ZERO DROPPED EYEBROWS EVER!)
  const hy = -258;
  add("neck", `M -10,${f(-228)} L 10,${f(-228)} L 12,${f(-206)} C 4,${f(-200)} -4,${f(-200)} -12,${f(-206)} Z`, solid(shade(skin, 0.9)), 11, { bone: "head" });
  add("head_shape",
    `M -36,${f(hy)} C -36,${f(hy - 44)} 36,${f(hy - 44)} 36,${f(hy)} C 36,${f(hy + 38)} 18,${f(hy + 44)} 4,${f(hy + 44)} C -18,${f(hy + 44)} -36,${f(hy + 34)} -36,${f(hy)} Z`,
    linGrad(-36, f(hy - 30), 36, f(hy + 40), skin, shade(skin, 0.92)), 15, { bone: "head" });
  // Ear (3/4 view: single clean ear on left/back side!)
  add("ear_back", `M -36,${f(hy - 4)} C -46,${f(hy - 6)} -46,${f(hy + 12)} -35,${f(hy + 10)} Z`, solid(shade(skin, 0.92)), 14, { bone: "head" });

  // Stylized Hair Cap & Bangs (cohesive with head_shape!)
  add("hair_top",
    `M -40,${f(hy - 2)} C -44,${f(hy - 48)} -16,${f(hy - 60)} 8,${f(hy - 56)} C 34,${f(hy - 52)} 42,${f(hy - 26)} 38,${f(hy - 8)} C 24,${f(hy - 26)} 2,${f(hy - 30)} -16,${f(hy - 22)} C -26,${f(hy - 18)} -32,${f(hy - 8)} -40,${f(hy - 2)} Z`,
    linGrad(-36, f(hy - 58), 36, f(hy - 10), shade(hair, 1.18), hair), 24, { bone: "head" });

  if (spec.hairRibbon) {
    add("hair_ribbon",
      `M -16,${f(hy - 50)} C -28,${f(hy - 64)} -8,${f(hy - 68)} 0,${f(hy - 54)} C 8,${f(hy - 68)} 28,${f(hy - 64)} 16,${f(hy - 50)} Z`,
      solid(accent), 26, { bone: "head" });
  }
  if (spec.crown) {
    add("crown",
      `M -22,${f(hy - 50)} L -26,${f(hy - 78)} L -8,${f(hy - 60)} L 2,${f(hy - 84)} L 12,${f(hy - 60)} L 28,${f(hy - 76)} L 24,${f(hy - 50)} Z`,
      linGrad(0, f(hy - 84), 0, f(hy - 50), [254, 226, 126, 255], [202, 148, 42, 255]), 26, { bone: "head" });
  }
  if (spec.beard) {
    add("beard",
      `M -28,${f(hy + 12)} C -32,${f(hy + 52)} -8,${f(hy + 66)} 4,${f(hy + 66)} C 18,${f(hy + 66)} 34,${f(hy + 50)} 30,${f(hy + 12)} C 16,${f(hy + 22)} -14,${f(hy + 22)} -28,${f(hy + 12)} Z`,
      solid(spec.beardColor || [236, 232, 224, 255]), 23, { bone: "head" });
  }
  if (spec.dwarfHat) {
    add("dwarf_hat",
      `M -42,${f(hy - 18)} C -36,${f(hy - 76)} 14,${f(hy - 94)} 48,${f(hy - 62)} C 24,${f(hy - 48)} 36,${f(hy - 32)} 40,${f(hy - 18)} Z`,
      linGrad(-30, f(hy - 88), 30, f(hy - 18), shade(accent, 1.12), shade(accent, 0.78)), 26, { bone: "head" });
  }

  // 3/4 Facial Features (Eyes shifted slightly right toward +X for natural 3/4 look: L=-4, R=+20, Mouth=+8)
  const ey = hy + 2;
  const by = hy - 13;
  const my = hy + 22;
  // Soft cheek blush
  add("cheek_l", `M -16,${f(ey + 11)} C -16,${f(ey + 7)} -6,${f(ey + 7)} -6,${f(ey + 11)} C -6,${f(ey + 15)} -16,${f(ey + 15)} -16,${f(ey + 11)} Z`, solid([238, 124, 134, 85]), 16, { bone: "head" });
  add("cheek_r", `M 22,${f(ey + 11)} C 22,${f(ey + 7)} 32,${f(ey + 7)} 32,${f(ey + 11)} C 32,${f(ey + 15)} 22,${f(ey + 15)} 22,${f(ey + 11)} Z`, solid([238, 124, 134, 85]), 16, { bone: "head" });

  // 5 Crystal-Clear, Zero-Glitch Expression Slots (STRICTLY anchored to ey/by/my!)
  // Neutral
  add("e_n_l", `M -10,${f(ey)} A 5.2,5.6 0 1 0 0.4,${f(ey)} A 5.2,5.6 0 1 0 -10,${f(ey)} Z`, solid(ink), 18, { bone: "head", slot: "expression", slot_variant: "neutral" });
  add("e_n_r", `M 14,${f(ey)} A 5.2,5.6 0 1 0 24.4,${f(ey)} A 5.2,5.6 0 1 0 14,${f(ey)} Z`, solid(ink), 18, { bone: "head", slot: "expression", slot_variant: "neutral" });
  add("e_n_hl", `M -7,${f(ey - 2)} A 1.8,1.8 0 1 0 -3.4,${f(ey - 2)} A 1.8,1.8 0 1 0 -7,${f(ey - 2)} Z M 17,${f(ey - 2)} A 1.8,1.8 0 1 0 20.6,${f(ey - 2)} A 1.8,1.8 0 1 0 17,${f(ey - 2)} Z`, solid(white), 19, { bone: "head", slot: "expression", slot_variant: "neutral" });
  add("b_n", `M -12,${f(by)} Q -5,${f(by - 4)} 2,${f(by)} M 12,${f(by)} Q 19,${f(by - 4)} 26,${f(by)}`, null, 20, { bone: "head", slot: "expression", slot_variant: "neutral", stroke: { color: hair, width: 2.6, ink: false } });
  // Happy
  add("e_h", `M -11,${f(ey + 1)} Q -5,${f(ey - 7)} 1,${f(ey + 1)} M 13,${f(ey + 1)} Q 19,${f(ey - 7)} 25,${f(ey + 1)}`, null, 18, { bone: "head", slot: "expression", slot_variant: "happy", stroke: { color: ink, width: 2.8, ink: false } });
  add("b_h", `M -12,${f(by - 2)} Q -5,${f(by - 6)} 2,${f(by - 2)} M 12,${f(by - 2)} Q 19,${f(by - 6)} 26,${f(by - 2)}`, null, 20, { bone: "head", slot: "expression", slot_variant: "happy", stroke: { color: hair, width: 2.5, ink: false } });
  // Angry
  add("e_a_l", `M -10,${f(ey + 1)} A 4.8,4.2 0 1 0 -0.4,${f(ey + 1)} A 4.8,4.2 0 1 0 -10,${f(ey + 1)} Z`, solid(ink), 18, { bone: "head", slot: "expression", slot_variant: "angry" });
  add("e_a_r", `M 14,${f(ey + 1)} A 4.8,4.2 0 1 0 23.6,${f(ey + 1)} A 4.8,4.2 0 1 0 14,${f(ey + 1)} Z`, solid(ink), 18, { bone: "head", slot: "expression", slot_variant: "angry" });
  add("b_a", `M -13,${f(by - 4)} L 4,${f(by + 4)} M 10,${f(by + 4)} L 27,${f(by - 4)}`, null, 20, { bone: "head", slot: "expression", slot_variant: "angry", stroke: { color: hair, width: 3.2, ink: false } });
  // Fear
  add("e_f_w", `M -12,${f(ey)} A 7,7.5 0 1 0 2,${f(ey)} A 7,7.5 0 1 0 -12,${f(ey)} Z M 12,${f(ey)} A 7,7.5 0 1 0 26,${f(ey)} A 7,7.5 0 1 0 12,${f(ey)} Z`, solid(white), 18, { bone: "head", slot: "expression", slot_variant: "fear", stroke: { color: ink, width: 1.8, ink: false } });
  add("e_f_p", `M -7.5,${f(ey)} A 2.5,2.5 0 1 0 -2.5,${f(ey)} A 2.5,2.5 0 1 0 -7.5,${f(ey)} Z M 16.5,${f(ey)} A 2.5,2.5 0 1 0 21.5,${f(ey)} A 2.5,2.5 0 1 0 16.5,${f(ey)} Z`, solid(ink), 19, { bone: "head", slot: "expression", slot_variant: "fear" });
  add("b_f", `M -13,${f(by + 2)} Q -5,${f(by - 5)} 2,${f(by - 7)} M 12,${f(by - 7)} Q 19,${f(by - 5)} 27,${f(by + 2)}`, null, 20, { bone: "head", slot: "expression", slot_variant: "fear", stroke: { color: hair, width: 2.5, ink: false } });
  // Sleep
  add("e_s", `M -11,${f(ey)} Q -5,${f(ey + 6)} 1,${f(ey)} M 13,${f(ey)} Q 19,${f(ey + 6)} 25,${f(ey)}`, null, 18, { bone: "head", slot: "expression", slot_variant: "sleep", stroke: { color: ink, width: 2.5, ink: false } });
  add("b_s", `M -11,${f(by)} Q -5,${f(by - 2)} 1,${f(by)} M 13,${f(by)} Q 19,${f(by - 2)} 25,${f(by)}`, null, 20, { bone: "head", slot: "expression", slot_variant: "sleep", stroke: { color: hair, width: 2.2, ink: false } });

  // Clean procedural mood-coupled mouth
  L.push({
    id: "mg_mouth",
    bone_bind: "head",
    procedural_mouth: {
      x: 7, y: f(my), width: 14,
      lip_color: spec.lipColor || [204, 68, 82, 255],
      inner_color: [94, 28, 42, 255],
      tongue_color: [226, 114, 126, 255],
      stroke_width: 2.2,
    },
    cel_shade: false,
    transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 22 },
  });

  // Hand Prop Slots locked cleanly to `arm_r`
  const addProp = (id, v, d, fill, z) => add(id, d, fill, z, { bone: "arm_r", slot: "prop", slot_variant: v });
  addProp("p_app_r", "apple", `M 42,${f(-136)} C 32,${f(-138)} 26,${f(-128)} 28,${f(-118)} C 30,${f(-110)} 38,${f(-108)} 42,${f(-111)} Z`, solid([218, 36, 48, 255]), 28);
  addProp("p_app_w", "apple", `M 42,${f(-136)} C 52,${f(-138)} 58,${f(-128)} 56,${f(-118)} C 54,${f(-110)} 46,${f(-108)} 42,${f(-111)} Z`, solid([250, 246, 234, 255]), 28);
  addProp("p_app_l", "apple", `M 42,${f(-136)} C 44,${f(-144)} 52,${f(-145)} 54,${f(-139)} Z`, solid([66, 160, 78, 255]), 29);
  addProp("p_swd", "sword", `M 38,${f(-130)} L 98,${f(-152)} L 106,${f(-144)} L 42,${f(-122)} Z`, linGrad(38, f(-152), 106, f(-122), [232, 238, 246, 255], [150, 164, 182, 255]), 28);
  addProp("p_bqt", "bouquet", `M 36,${f(-128)} C 32,${f(-144)} 56,${f(-144)} 52,${f(-128)} Z`, solid([230, 72, 98, 255]), 28);

  return {
    id: spec.id,
    duration: 4,
    auto_lip_sync: true,
    ...(spec.speaker ? { lip_sync_speaker: spec.speaker } : {}),
    default_slots: { expression: spec.defaultExpr || "neutral", prop: "none" },
    skeleton: {
      standard: "vectorfilm.mg-rig/v1",
      auto_breath: true,
      bones: [
        { id: "root",  parent: null,    x: 0,   y: 0,      rot: 0, len: 16 },
        { id: "hip",   parent: "root",  x: 0,   y: f(-116), rot: 0, len: 24 },
        { id: "leg_l", parent: "hip",   x: -14, y: 0,      rot: 0, len: f(110) },
        { id: "leg_r", parent: "hip",   x: 14,  y: 0,      rot: 0, len: f(110) },
        { id: "torso", parent: "hip",   x: 0,   y: f(-20), rot: 0, len: 70 },
        { id: "cloak", parent: "torso", x: 0,   y: f(-66), rot: 0, len: f(120) },
        { id: "head",  parent: "torso", x: 0,   y: f(-80), rot: 0, len: 40 },
        { id: "arm_r", parent: "torso", x: 24,  y: f(-64), rot: 0, len: 74 },
      ],
    },
    default_rig_params: { head_yaw: 0, head_pitch: 0, mouth_open: 0, auto_blink: 0 },
    layers: L,
  };
}

// ═════════════════════════════════════════════════════════════════════════════
// 2. KURZGESAGT-GRADE MULTI-LAYER PARALLAX STAGES + PARTICLES
// ═════════════════════════════════════════════════════════════════════════════
export function buildParallaxStage(stageId) {
  if (stageId === "winter_window") {
    return {
      ground_y: 585,
      background: [26, 36, 58, 255],
      layers: [
        vecLayer("sky", "M 0,0 L 1280,0 L 1280,720 L 0,720 Z", linGrad(640, 0, 640, 720, [24, 38, 68, 255], [76, 108, 152, 255]), -30),
        vecLayer("moon_glow", "M 860,180 A 150,150 0 1 0 1160,180 A 150,150 0 1 0 860,180 Z", radGrad(1010, 180, 150, [255, 248, 224, 150], [255, 248, 224, 0]), -28),
        vecLayer("moon", "M 968,180 A 42,42 0 1 0 1052,180 A 42,42 0 1 0 968,180 Z", solid([255, 250, 232, 255]), -27),
        vecLayer("far_peaks", "M 0,430 L 240,260 L 490,390 L 780,220 L 1060,360 L 1280,250 L 1280,720 L 0,720 Z", linGrad(0, 220, 0, 560, [56, 78, 118, 255], [36, 52, 84, 255]), -24),
        vecLayer("snow_hill", "M 0,480 Q 340,420 680,475 T 1280,455 L 1280,720 L 0,720 Z", linGrad(0, 440, 0, 720, [238, 244, 252, 255], [198, 212, 232, 255]), -18),
        // Ebony palace window framing (iconic fairytale composition!)
        vecLayer("win_wall", "M 0,0 L 1280,0 L 1280,720 L 0,720 Z M 220,54 L 1060,54 L 1060,540 L 220,540 Z", linGrad(0, 0, 0, 720, [34, 26, 40, 255], [22, 18, 28, 255]), -8),
        vecLayer("win_sill", "M 190,536 L 1090,536 L 1090,584 L 190,584 Z", linGrad(0, 536, 0, 584, [58, 42, 62, 255], [30, 22, 36, 255]), -6),
        vecLayer("snow_sill", "M 224,540 Q 420,516 640,534 T 1056,532 L 1056,546 L 224,546 Z", solid([246, 250, 255, 255]), -5),
        particleLayer("snow_fx", { rate: 18, lifetime: 5.5, spread: [840, 460], velocity: [-14, 42], jitter: [16, 12], color: [255, 255, 255, 215], pos: [640, 260], z: -4, seed: 101 }),
      ],
    };
  }
  if (stageId === "palace_hall") {
    return {
      ground_y: 585,
      background: [28, 16, 46, 255],
      layers: [
        vecLayer("hall_bg", "M 0,0 L 1280,0 L 1280,720 L 0,720 Z", linGrad(640, 0, 640, 720, [44, 22, 72, 255], [18, 10, 32, 255]), -30),
        vecLayer("pillars", "M 80,0 L 150,0 L 150,580 L 80,580 Z M 1130,0 L 1200,0 L 1200,580 L 1130,580 Z", linGrad(0, 0, 0, 580, [68, 38, 102, 255], [30, 16, 48, 255]), -22),
        vecLayer("carpet", "M 0,530 L 1280,530 L 1280,720 L 0,720 Z", linGrad(640, 530, 640, 720, [118, 24, 48, 255], [58, 12, 28, 255]), -15),
        // Glowing Magic Mirror centerpiece
        vecLayer("mirror_aura", "M 640,260 A 210,250 0 1 0 1060,260 A 210,250 0 1 0 640,260 Z", radGrad(850, 260, 220, [92, 232, 198, 110], [92, 232, 198, 0]), -12),
        vecLayer("mirror_frame", "M 744,96 C 744,32 956,32 956,96 L 956,436 C 956,496 744,496 744,436 Z", linGrad(744, 40, 956, 480, [242, 198, 84, 255], [148, 98, 28, 255]), -10),
        vecLayer("mirror_glass", "M 764,108 C 764,58 936,58 936,108 L 936,424 C 936,472 764,472 764,424 Z", radGrad(850, 240, 190, [112, 244, 212, 235], [22, 62, 74, 255]), -9),
        particleLayer("mirror_motes", { rate: 12, lifetime: 3.8, spread: [220, 360], velocity: [0, -22], jitter: [16, 14], color: [142, 255, 224, 225], pos: [850, 270], z: -7, seed: 202 }),
      ],
    };
  }
  if (stageId === "dark_forest") {
    return {
      ground_y: 585,
      background: [12, 22, 34, 255],
      layers: [
        vecLayer("night_sky", "M 0,0 L 1280,0 L 1280,720 L 0,720 Z", linGrad(640, 0, 640, 720, [14, 28, 48, 255], [32, 58, 76, 255]), -30),
        vecLayer("forest_moon", "M 920,130 A 90,90 0 1 0 1100,130 A 90,90 0 1 0 920,130 Z", radGrad(1010, 130, 95, [214, 236, 255, 190], [214, 236, 255, 0]), -28),
        vecLayer("trees_far", "M 60,0 L 110,0 L 126,560 L 42,560 Z M 320,0 L 368,0 L 382,560 L 306,560 Z M 610,0 L 664,0 L 678,560 L 594,560 Z M 940,0 L 990,0 L 1004,560 L 926,560 Z M 1160,0 L 1220,0 L 1236,560 L 1144,560 Z", solid([18, 36, 52, 235]), -22),
        vecLayer("mist", "M 0,380 Q 340,340 640,390 T 1280,370 L 1280,620 L 0,620 Z", linGrad(0, 350, 0, 620, [120, 172, 196, 55], [16, 30, 44, 0]), -18),
        vecLayer("forest_floor", "M 0,530 L 1280,530 L 1280,720 L 0,720 Z", linGrad(0, 530, 0, 720, [24, 46, 48, 255], [10, 18, 24, 255]), -12),
        vecLayer("fg_branches", "M -20,0 L 46,0 L 62,720 L -20,720 Z M 1228,0 L 1300,0 L 1300,720 L 1212,720 Z", solid([8, 14, 22, 245]), 40),
        particleLayer("forest_motes", { rate: 14, lifetime: 4.5, spread: [1180, 440], velocity: [-22, -8], jitter: [20, 16], color: [164, 232, 255, 195], pos: [640, 300], z: 38, seed: 303 }),
      ],
    };
  }
  if (stageId === "cottage_interior") {
    return {
      ground_y: 585,
      background: [58, 38, 26, 255],
      layers: [
        vecLayer("wood_wall", "M 0,0 L 1280,0 L 1280,720 L 0,720 Z", linGrad(640, 0, 640, 720, [104, 68, 42, 255], [64, 40, 24, 255]), -30),
        vecLayer("warm_window", "M 480,96 L 800,96 L 800,320 L 480,320 Z", linGrad(640, 96, 640, 320, [255, 226, 152, 255], [244, 174, 88, 255]), -24),
        vecLayer("win_cross", "M 632,96 L 648,96 L 648,320 L 632,320 Z M 480,200 L 800,200 L 800,216 L 480,216 Z", solid([76, 48, 28, 255]), -22),
        vecLayer("sun_beam", "M 480,320 L 800,320 L 960,590 L 320,590 Z", linGrad(640, 320, 640, 590, [255, 234, 168, 68], [255, 234, 168, 0]), -18),
        vecLayer("wood_floor", "M 0,530 L 1280,530 L 1280,720 L 0,720 Z", linGrad(0, 530, 0, 720, [132, 88, 52, 255], [78, 50, 28, 255]), -12),
        vecLayer("table", "M 890,446 L 1180,446 L 1180,472 L 890,472 Z M 920,472 L 942,472 L 942,576 L 920,576 Z M 1130,472 L 1152,472 L 1152,576 L 1130,576 Z", solid([92, 56, 32, 255]), -10),
      ],
    };
  }
  if (stageId === "mountain_coffin") {
    return {
      ground_y: 585,
      background: [24, 34, 62, 255],
      layers: [
        vecLayer("star_sky", "M 0,0 L 1280,0 L 1280,720 L 0,720 Z", linGrad(640, 0, 640, 720, [20, 32, 66, 255], [78, 98, 148, 255]), -30),
        vecLayer("halo", "M 390,340 A 250,250 0 1 0 890,340 A 250,250 0 1 0 390,340 Z", radGrad(640, 340, 260, [218, 238, 255, 110], [218, 238, 255, 0]), -26),
        vecLayer("summit", "M 0,520 Q 340,440 640,468 T 1280,520 L 1280,720 L 0,720 Z", linGrad(0, 440, 0, 720, [94, 128, 108, 255], [42, 66, 56, 255]), -16),
        vecLayer("pedestal", "M 450,492 L 830,492 L 850,550 L 430,550 Z", linGrad(640, 492, 640, 550, [224, 228, 236, 255], [156, 166, 182, 255]), -10),
        vecLayer("glass_coffin", "M 468,408 L 812,408 L 830,492 L 450,492 Z", linGrad(468, 408, 812, 492, [210, 242, 255, 115], [148, 212, 248, 82]), 25, { stroke: { color: [232, 248, 255, 220], width: 2.4, ink: false } }),
        particleLayer("star_motes", { rate: 16, lifetime: 4.8, spread: [1080, 420], velocity: [0, -16], jitter: [14, 12], color: [255, 248, 210, 225], pos: [640, 240], z: 30, seed: 404 }),
      ],
    };
  }
  // wedding_hall
  return {
    ground_y: 585,
    background: [248, 234, 206, 255],
    layers: [
      vecLayer("gold_sky", "M 0,0 L 1280,0 L 1280,720 L 0,720 Z", linGrad(640, 0, 640, 720, [255, 240, 204, 255], [244, 196, 134, 255]), -30),
      vecLayer("sun_burst", "M 340,180 A 300,300 0 1 0 940,180 A 300,300 0 1 0 340,180 Z", radGrad(640, 180, 300, [255, 252, 232, 190], [255, 252, 232, 0]), -26),
      vecLayer("arch", "M 180,580 L 180,240 C 180,60 1100,60 1100,240 L 1100,580 L 1030,580 L 1030,250 C 1030,120 250,120 250,250 L 250,580 Z", linGrad(640, 60, 640, 580, [252, 242, 220, 255], [224, 196, 152, 255]), -20),
      vecLayer("marble", "M 0,530 L 1280,530 L 1280,720 L 0,720 Z", linGrad(640, 530, 640, 720, [248, 242, 232, 255], [218, 204, 184, 255]), -12),
      vecLayer("red_runner", "M 470,530 L 810,530 L 920,720 L 360,720 Z", linGrad(640, 530, 640, 720, [206, 48, 68, 255], [148, 24, 42, 255]), -10),
      particleLayer("petals", { rate: 18, lifetime: 5.2, spread: [1040, 480], velocity: [14, 36], jitter: [18, 14], color: [255, 192, 208, 230], pos: [640, 240], z: 32, seed: 505 }),
    ],
  };
}

// ═════════════════════════════════════════════════════════════════════════════
// 3. HERO MACRO INSERT COMPOSITIONS (Pure-Vector Cinematic Visual Storytelling!)
// ═════════════════════════════════════════════════════════════════════════════
export function buildMacroInsertLayers(insertKind, dur) {
  const L = [];
  const t1 = Number((dur * 0.35).toFixed(2));
  const t2 = Number((dur * 0.65).toFixed(2));

  if (insertKind === "blood_on_snow") {
    L.push(vecLayer("bg_snow", "M 0,0 L 1280,0 L 1280,720 L 0,720 Z", radGrad(640, 360, 720, [252, 254, 255, 255], [202, 218, 238, 255]), -20));
    L.push(vecLayer("ebony_bar", "M 0,0 L 1280,0 L 1280,96 L 0,96 Z", solid([22, 18, 30, 255]), -10));
    // 3 glossy crimson drops falling & blooming on white snow!
    const drops = [[460, 340, 0.12], [640, 390, 0.38], [810, 330, 0.64]];
    drops.forEach(([x, y, frac], idx) => {
      const st = Number((dur * frac).toFixed(2));
      const ed = Number(Math.min(dur, st + 0.55).toFixed(2));
      L.push({
        id: `drop_fall_${idx}`,
        vector_shape: { d: "M 0,-26 C 14,-6 18,12 0,24 C -18,12 -14,-6 0,-26 Z", fill: radGrad(-4, -4, 24, [248, 66, 82, 255], [156, 16, 32, 255]) },
        transform: {
          position: { keyframes: [[0, [x, 70]], [st, [x, 70]], [ed, [x, y], "ease_in"], [dur, [x, y]]] },
          scale: { keyframes: [[0, [0.4, 0.4]], [st, [0.8, 1.3]], [ed, [1.5, 1.0], "ease_out"], [dur, [1.65, 1.1]]] },
          rotation: 0,
          opacity: { keyframes: [[0, 0], [st, 1], [dur, 1]] },
          z: 5 + idx,
        },
      });
    });
    return L;
  }

  if (insertKind === "magic_mirror_glow") {
    L.push(vecLayer("bg_dark", "M 0,0 L 1280,0 L 1280,720 L 0,720 Z", radGrad(640, 340, 640, [34, 18, 64, 255], [10, 6, 20, 255]), -20));
    L.push(vecLayer("frame_outer", "M 410,60 C 410,-10 870,-10 870,60 L 870,560 C 870,640 410,640 410,560 Z", linGrad(410, 40, 870, 600, [246, 206, 94, 255], [142, 92, 24, 255]), -10));
    L.push(vecLayer("glass_swirl", "M 444,86 C 444,32 836,32 836,86 L 836,536 C 836,594 444,594 444,536 Z", radGrad(640, 310, 270, [132, 255, 224, 255], [18, 56, 68, 255]), -8));
    // Pulsing mystical spirit face silhouette inside mirror
    L.push({
      id: "mirror_spirit",
      vector_shape: {
        d: "M 640,190 C 570,190 540,260 562,336 C 584,404 696,404 718,336 C 740,260 710,190 640,190 Z",
        fill: radGrad(640, 286, 120, [218, 255, 246, 175], [88, 224, 198, 0]),
      },
      transform: {
        position: [0, 0],
        scale: { keyframes: [[0, [0.92, 0.92]], [t1, [1.08, 1.08], "ease_in_out"], [t2, [0.96, 0.96], "ease_in_out"], [dur, [1.06, 1.06]]] },
        rotation: 0, opacity: 0.9, z: 2,
      },
    });
    L.push(particleLayer("spirit_sparks", { rate: 20, lifetime: 3.6, spread: [380, 460], velocity: [0, -28], jitter: [22, 18], color: [164, 255, 232, 235], pos: [640, 310], z: 6, seed: 606 }));
    return L;
  }

  if (insertKind === "poison_apple_macro") {
    L.push(vecLayer("bg_dramatic", "M 0,0 L 1280,0 L 1280,720 L 0,720 Z", radGrad(640, 320, 560, [52, 24, 38, 255], [14, 10, 18, 255]), -20));
    L.push(vecLayer("toxic_halo", "M 420,320 A 220,220 0 1 0 860,320 A 220,220 0 1 0 420,320 Z", radGrad(640, 320, 220, [98, 236, 118, 125], [98, 236, 118, 0]), -10));
    // Giant iconic half-crimson / half-ivory poisoned apple floating into close-up!
    const appleGroup = [
      vecLayer("app_red", "M 0,-118 C -96,-132 -148,-42 -128,54 C -108,136 -38,148 0,122 Z", linGrad(-130, -110, 0, 130, [242, 46, 62, 255], [146, 16, 30, 255]), 4),
      vecLayer("app_white", "M 0,-118 C 96,-132 148,-42 128,54 C 108,136 38,148 0,122 Z", linGrad(0, -110, 130, 130, [255, 252, 242, 255], [218, 208, 186, 255]), 4),
      vecLayer("app_shine", "M -84,-64 C -96,-28 -90,14 -72,34 C -64,12 -64,-28 -72,-64 Z", solid([255, 255, 255, 92]), 5),
      vecLayer("app_stem", "M -6,-116 C -4,-158 14,-176 26,-166 C 14,-152 8,-132 8,-116 Z", solid([92, 58, 34, 255]), 6),
      vecLayer("app_leaf", "M 10,-142 C 42,-176 92,-162 84,-132 C 58,-120 26,-126 10,-142 Z", linGrad(10, -166, 84, -126, [98, 198, 92, 255], [44, 116, 52, 255]), 6),
    ];
    for (const al of appleGroup) {
      al.transform.position = { keyframes: [[0, [640, 340]], [t1, [640, 316], "ease_in_out"], [dur, [640, 330], "ease_in_out"]] };
      al.transform.scale = { keyframes: [[0, [0.85, 0.85]], [t1, [1.08, 1.08], "ease_out"], [dur, [1.14, 1.14]]] };
      al.transform.rotation = { keyframes: [[0, -6], [t2, 5, "ease_in_out"], [dur, 2]] };
      L.push(al);
    }
    L.push(particleLayer("toxic_sparks", { rate: 16, lifetime: 3.6, spread: [420, 360], velocity: [0, -24], jitter: [20, 16], color: [132, 255, 148, 215], pos: [640, 310], z: 10, seed: 707 }));
    return L;
  }

  // forest_cottage_lantern (warm beacon in the dark woods!)
  L.push(vecLayer("bg_woods", "M 0,0 L 1280,0 L 1280,720 L 0,720 Z", linGrad(640, 0, 640, 720, [14, 24, 46, 255], [24, 44, 62, 255]), -20));
  L.push(vecLayer("warm_glow", "M 360,360 A 280,280 0 1 0 920,360 A 280,280 0 1 0 360,360 Z", radGrad(640, 360, 280, [255, 202, 98, 165], [255, 202, 98, 0]), -12));
  L.push(vecLayer("cottage_body", "M 490,340 L 790,340 L 790,540 L 490,540 Z", linGrad(640, 340, 640, 540, [138, 86, 52, 255], [88, 52, 32, 255]), -6));
  L.push(vecLayer("cottage_roof", "M 436,350 L 640,210 L 844,350 Z", linGrad(640, 210, 640, 350, [176, 62, 54, 255], [116, 36, 32, 255]), -4));
  L.push(vecLayer("cottage_win", "M 538,396 L 604,396 L 604,458 L 538,458 Z M 676,396 L 742,396 L 742,458 L 676,458 Z", solid([255, 234, 148, 255]), -2));
  L.push(vecLayer("cottage_door", "M 616,440 C 616,414 664,414 664,440 L 664,540 L 616,540 Z", solid([96, 56, 32, 255]), -2));
  L.push(vecLayer("ground_hill", "M 0,520 Q 340,480 640,518 T 1280,500 L 1280,720 L 0,720 Z", solid([20, 42, 42, 255]), -8));
  L.push(particleLayer("lantern_fireflies", { rate: 16, lifetime: 4.4, spread: [720, 360], velocity: [0, -18], jitter: [18, 14], color: [255, 224, 132, 230], pos: [640, 340], z: 8, seed: 808 }));
  return L;
}

export const STORYBOOK_MG_CAST = [
  { id: "mother_queen", speaker: "mother", archetype: "gown", crown: true, longHair: true, skin: [252, 228, 214, 255], hair: [62, 38, 32, 255], primary: [112, 56, 94, 255], secondary: [236, 216, 194, 255], accent: [204, 58, 76, 255] },
  { id: "snow_white",   speaker: "snow_white", archetype: "gown", longHair: true, hairRibbon: true, skin: [254, 236, 226, 255], hair: [24, 26, 40, 255], primary: [44, 78, 156, 255], secondary: [246, 202, 88, 255], accent: [218, 48, 66, 255] },
  { id: "evil_queen",   speaker: "queen", archetype: "queen", crown: true, cloak: true, longHair: true, defaultExpr: "angry", skin: [248, 228, 220, 255], hair: [22, 18, 34, 255], primary: [66, 30, 98, 255], secondary: [44, 22, 68, 255], accent: [216, 166, 52, 255], cloakColor: [32, 14, 52, 255] },
  { id: "huntsman",     speaker: "huntsman", archetype: "tunic", cloak: true, skin: [236, 198, 170, 255], hair: [76, 52, 34, 255], primary: [52, 96, 68, 255], secondary: [92, 68, 48, 255], accent: [162, 92, 44, 255], cloakColor: [38, 66, 46, 255] },
  { id: "dwarf",        speaker: "dwarf", archetype: "dwarf", beard: true, dwarfHat: true, skin: [244, 208, 182, 255], hair: [148, 86, 48, 255], primary: [62, 108, 78, 255], secondary: [108, 74, 46, 255], accent: [208, 128, 42, 255] },
  { id: "peddler",      speaker: "queen", archetype: "queen", cloak: true, defaultExpr: "angry", skin: [222, 198, 178, 255], hair: [120, 120, 132, 255], primary: [58, 54, 68, 255], secondary: [44, 40, 52, 255], accent: [146, 58, 48, 255], cloakColor: [36, 32, 42, 255] },
  { id: "prince",       speaker: "prince", archetype: "tunic", cloak: true, skin: [246, 214, 194, 255], hair: [88, 58, 38, 255], primary: [42, 72, 126, 255], secondary: [78, 92, 118, 255], accent: [204, 56, 68, 255], cloakColor: [186, 42, 58, 255] },
];

export const STORYBOOK_MG_ANIMATIONS = {
  idle: { duration: 2.8, loop: true, bones: { torso: { rot: [[0, 0], [1.4, 2.2], [2.8, 0]] }, head: { rot: [[0, -1], [1.4, 2.5], [2.8, -1]] }, arm_r: { rot: [[0, -4], [1.4, -12], [2.8, -4]] } } },
  talk: { duration: 2.2, loop: true, bones: { torso: { rot: [[0, 1], [0.8, 4.5], [1.6, 0.5], [2.2, 1]] }, head: { rot: [[0, -2], [0.6, 4], [1.3, -3], [2.2, -2]] }, arm_r: { rot: [[0, -14], [0.5, -54, "back_out"], [1.3, -32], [1.8, -48], [2.2, -14]] } } },
  offer: { duration: 2.0, loop: true, bones: { torso: { rot: [[0, 4], [0.8, 9], [2.0, 4]] }, arm_r: { rot: [[0, -48], [0.7, -86, "back_out"], [1.5, -80], [2.0, -48]] } } },
  command: { duration: 1.8, loop: true, bones: { torso: { rot: [[0, -3], [0.4, 11, "back_out"], [1.3, 8], [1.8, -3]] }, head: { rot: [[0, 2], [0.4, -6], [1.8, 2]] }, arm_r: { rot: [[0, -18], [0.4, -98, "back_out"], [1.3, -90], [1.8, -18]] } } },
  run: { duration: 0.52, loop: true, bones: { hip: { y: [[0, 0], [0.13, -12], [0.26, 2], [0.39, -12], [0.52, 0]] }, torso: { rot: [[0, 14], [0.26, 18], [0.52, 14]] }, cloak: { rot: [[0, 18], [0.26, 28], [0.52, 18]] }, head: { rot: [[0, -10], [0.26, -13], [0.52, -10]] }, arm_r: { rot: [[0, -56], [0.26, 36], [0.52, -56]] }, leg_r: { rot: [[0, -34], [0.26, 34], [0.52, -34]] }, leg_l: { rot: [[0, 34], [0.26, -34], [0.52, 34]] } } },
  march: { duration: 0.68, loop: true, bones: { hip: { y: [[0, 0], [0.17, -9], [0.34, 1], [0.51, -9], [0.68, 0]] }, torso: { rot: [[0, 6], [0.34, 10], [0.68, 6]] }, cloak: { rot: [[0, 8], [0.34, 15], [0.68, 8]] }, arm_r: { rot: [[0, -42], [0.34, -20], [0.68, -42]] }, leg_r: { rot: [[0, -24], [0.34, 24], [0.68, -24]] }, leg_l: { rot: [[0, 24], [0.34, -24], [0.68, 24]] } } },
  celebrate: { duration: 1.1, loop: true, bones: { hip: { y: [[0, 2], [0.35, -16, "ease_out"], [0.75, 4, "ease_in"], [1.1, 2]] }, torso: { rot: [[0, -3], [0.55, 4], [1.1, -3]] }, cloak: { rot: [[0, 6], [0.55, 16], [1.1, 6]] }, arm_r: { rot: [[0, -118], [0.45, -148, "back_out"], [1.1, -118]] }, leg_r: { rot: [[0, -8], [0.35, -16], [1.1, -8]] }, leg_l: { rot: [[0, 8], [0.35, 16], [1.1, 8]] } } },
  sleep: { duration: 3.0, loop: true, bones: { hip: { y: [[0, 64], [1.5, 62], [3.0, 64]], rot: [[0, -86], [3.0, -86]] }, head: { rot: [[0, 6], [3.0, 6]] } } },
  wake: { duration: 2.4, loop: false, bones: { hip: { y: [[0, 64], [1.2, 22], [2.4, 0, "back_out"]], rot: [[0, -86], [1.2, -22], [2.4, 0, "back_out"]] }, arm_r: { rot: [[0, -16], [1.2, -74], [2.4, -26]] } } },
  dance_panic: { duration: 0.62, loop: true, bones: { hip: { y: [[0, 4], [0.16, -18], [0.31, 4], [0.47, -18], [0.62, 4]], rot: [[0, -10], [0.31, 10], [0.62, -10]] }, cloak: { rot: [[0, -18], [0.31, 22], [0.62, -18]] }, arm_r: { rot: [[0, -120], [0.31, 20], [0.62, -120]] }, leg_r: { rot: [[0, -38], [0.31, 28], [0.62, -38]] }, leg_l: { rot: [[0, 28], [0.31, -38], [0.62, 28]] } } },
};

export function getAllUnifiedSymbols() {
  return STORYBOOK_MG_CAST.map((c) => buildStylizedCharacterSymbol(c));
}

export function unifiedActorLayer(id, symbolId, {
  pos = [640, 585], scale = 1.0, flip = false, z = 12,
  expr = "neutral", prop = "none", clip = "idle", dur = 5.0, loop = undefined,
  phase = 0, parallax = undefined, entrance = undefined, speaker = undefined,
  ground = false, ground_offset = 0,
} = {}) {
  const sx = Number((scale * (flip ? -1 : 1)).toFixed(3));
  const sy = Number(scale.toFixed(3));
  return {
    id,
    ...(ground ? { ground: true, ground_offset } : {}),
    ...(parallax !== undefined ? { parallax } : {}),
    ...(entrance ? { entrance } : {}),
    symbol_instance: {
      symbol: symbolId,
      auto_lip_sync: expr !== "sleep",
      ...(speaker ? { lip_sync_speaker: speaker } : {}),
      slots: { expression: expr, prop },
      motion_tracks: [
        { clip, from: 0, to: dur, speed: 1.0, phase, ...(loop !== undefined ? { loop } : {}), blend_in: 0.14, blend_out: 0.12 },
      ],
    },
    transform: { position: pos, scale: [sx, sy], rotation: 0, opacity: 1, z },
  };
}
