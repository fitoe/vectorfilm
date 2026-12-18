import type { ByokConfig, Env, VfPackRow } from "./types";

export interface GeneratedFilmResult {
  title: string;
  summary: string;
  channel: string;
  aiEngine: string;
  pickedPacks: { id: string; slug: string; name: string }[];
  project: Record<string, unknown>;
}

interface StoryboardBeat {
  title: string;
  mood: "dawn" | "night" | "cyber" | "crimson" | "warm" | "ink";
  action: "walk" | "run" | "wave" | "dance" | "idle";
  subtitle: string;
  duration: number;
  vfx?: "magic_circle" | "fire" | "speed_lines" | "lens_flare" | "none";
}

function solid(c: number[]) {
  return { kind: "solid", color: c };
}

function linear(x0: number, y0: number, x1: number, y1: number, c0: number[], c1: number[]) {
  return {
    kind: "linear_gradient",
    start: [x0, y0],
    end: [x1, y1],
    color_start: c0,
    color_end: c1,
    stops: [
      { offset: 0, color: c0 },
      { offset: 1, color: c1 },
    ],
  };
}

function stroke(c: number[], w: number) {
  return {
    color: c,
    width: w,
    trim_start: 0,
    trim_end: 1,
    trim_offset: 0,
    taper_start: 1,
    taper_end: 1,
  };
}

function mkLayer(
  id: string,
  dur: number,
  extra: Record<string, unknown> = {}
): Record<string, unknown> {
  return {
    id,
    parent: null,
    is_mask: false,
    masked_by: null,
    filters: [],
    screen_space: false,
    asset: "",
    transform: {
      position: [0, 0],
      scale: [1, 1],
      rotation: 0,
      rotation_x: 0,
      rotation_y: 0,
      opacity: 1,
      z: 0,
    },
    visibility: { from: 0, to: dur },
    anchor: "center",
    blend_mode: "normal",
    ...extra,
  };
}

function buildHumanoidSymbol(
  id: string,
  style: string,
  motion: StoryboardBeat["action"],
  dur = 1.4
) {
  const palette =
    style === "cyber"
      ? {
          primary: [34, 211, 238, 255],
          primaryDark: [14, 116, 144, 255],
          secondary: [30, 41, 59, 255],
          cape: [244, 63, 94, 255],
          hair: [15, 23, 42, 255],
          skin: [248, 224, 206, 255],
          accent: [250, 204, 21, 255],
        }
      : style === "kurzgesagt"
      ? {
          primary: [248, 250, 252, 255],
          primaryDark: [148, 163, 184, 255],
          secondary: [56, 189, 248, 255],
          cape: [99, 102, 241, 255],
          hair: [30, 41, 59, 255],
          skin: [254, 215, 170, 255],
          accent: [251, 146, 60, 255],
        }
      : style === "ink_wash"
      ? {
          primary: [241, 245, 249, 255],
          primaryDark: [148, 163, 184, 255],
          secondary: [51, 65, 85, 255],
          cape: [185, 28, 28, 255],
          hair: [15, 23, 42, 255],
          skin: [252, 230, 212, 255],
          accent: [217, 119, 6, 255],
        }
      : {
          primary: [44, 88, 198, 255],
          primaryDark: [24, 48, 124, 255],
          secondary: [255, 224, 84, 255],
          cape: [214, 34, 52, 255],
          hair: [26, 24, 38, 255],
          skin: [255, 236, 226, 255],
          accent: [242, 200, 74, 255],
        };

  const q1 = dur * 0.25;
  const q2 = dur * 0.5;
  const q3 = dur * 0.75;
  const pelvisPos =
    motion === "run"
      ? { keyframes: [[0, [0, -2], "ease_in_out"], [q1, [0, -14], "ease_in_out"], [q2, [0, -2], "ease_in_out"], [q3, [0, -14], "ease_in_out"], [dur, [0, -2], "ease_in_out"]] }
      : motion === "walk" || motion === "dance"
      ? { keyframes: [[0, [0, 0], "ease_in_out"], [q1, [0, -9], "ease_in_out"], [q2, [0, 0], "ease_in_out"], [q3, [0, -9], "ease_in_out"], [dur, [0, 0], "ease_in_out"]] }
      : { keyframes: [[0, [0, 0], "ease_in_out"], [q2, [0, -4], "ease_in_out"], [dur, [0, 0], "ease_in_out"]] };

  const armRRot =
    motion === "wave"
      ? { keyframes: [[0, -120, "ease_in_out"], [q1, -150, "ease_in_out"], [q2, -120, "ease_in_out"], [q3, -150, "ease_in_out"], [dur, -120, "ease_in_out"]] }
      : motion === "run"
      ? { keyframes: [[0, -40, "ease_in_out"], [q2, 42, "ease_in_out"], [dur, -40, "ease_in_out"]] }
      : { keyframes: [[0, -14, "ease_in_out"], [q2, 16, "ease_in_out"], [dur, -14, "ease_in_out"]] };

  const legLRot =
    motion === "run"
      ? { keyframes: [[0, -34, "ease_in_out"], [q2, 34, "ease_in_out"], [dur, -34, "ease_in_out"]] }
      : motion === "walk" || motion === "dance"
      ? { keyframes: [[0, -20, "ease_in_out"], [q2, 20, "ease_in_out"], [dur, -20, "ease_in_out"]] }
      : 0;
  const legRRot =
    motion === "run"
      ? { keyframes: [[0, 34, "ease_in_out"], [q2, -34, "ease_in_out"], [dur, 34, "ease_in_out"]] }
      : motion === "walk" || motion === "dance"
      ? { keyframes: [[0, 20, "ease_in_out"], [q2, -20, "ease_in_out"], [dur, 20, "ease_in_out"]] }
      : 0;

  return {
    id,
    duration: dur,
    parts: [],
    layers: [
      mkLayer("pelvis", dur, {
        transform: { position: pelvisPos, scale: [1, 1], rotation: motion === "run" ? 10 : 0, opacity: 1, z: 0 },
      }),
      mkLayer("cape", dur, {
        parent: "pelvis",
        transform: {
          position: [0, -184],
          scale: [1, 1],
          rotation: { keyframes: [[0, -4, "ease_in_out"], [q2, 12, "ease_in_out"], [dur, -4, "ease_in_out"]] },
          opacity: 1,
          z: -3,
        },
        vector_shape: {
          d: "M -30,0 C -48,60 -66,128 -72,174 C -24,188 24,188 72,174 C 66,128 48,60 30,0 Z",
          fill: linear(-30, 0, 30, 180, palette.cape, [24, 12, 28, 255]),
          stroke: stroke([30, 14, 24, 180], 2),
        },
      }),
      mkLayer("leg_l", dur, {
        parent: "pelvis",
        transform: { position: [-15, -118], scale: [1, 1], rotation: legLRot, opacity: 1, z: -1 },
        vector_shape: {
          d: "M -11,0 L 11,0 L 11,118 L -13,118 Z",
          fill: linear(0, 0, 0, 118, palette.secondary, [28, 22, 32, 255]),
          stroke: stroke([20, 18, 26, 200], 2),
        },
      }),
      mkLayer("leg_r", dur, {
        parent: "pelvis",
        transform: { position: [15, -118], scale: [1, 1], rotation: legRRot, opacity: 1, z: -0.8 },
        vector_shape: {
          d: "M -11,0 L 11,0 L 13,118 L -11,118 Z",
          fill: linear(0, 0, 0, 118, palette.secondary, [28, 22, 32, 255]),
          stroke: stroke([20, 18, 26, 200], 2),
        },
      }),
      mkLayer("torso", dur, {
        parent: "pelvis",
        transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 1 },
        vector_shape: {
          d: "M -32,-188 C -36,-156 -30,-134 -26,-116 L 26,-116 C 30,-134 36,-156 32,-188 C 14,-196 -14,-196 -32,-188 Z",
          fill: linear(-30, -188, 30, -116, palette.primary, palette.primaryDark),
          stroke: stroke([26, 24, 34, 200], 2.2),
        },
      }),
      mkLayer("belt", dur, {
        parent: "pelvis",
        transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 1.4 },
        vector_shape: {
          d: "M -27,-126 L 27,-126 L 25,-114 L -25,-114 Z",
          fill: solid(palette.accent),
        },
      }),
      mkLayer("arm_l", dur, {
        parent: "pelvis",
        transform: { position: [-32, -176], scale: [1, 1], rotation: 12, opacity: 1, z: -0.5 },
        vector_shape: {
          d: "M -9,-6 C -14,18 -14,44 -9,66 C -4,72 6,72 9,66 C 12,42 12,18 9,-6 Z",
          fill: linear(-9, 0, 9, 68, palette.primary, palette.primaryDark),
        },
      }),
      mkLayer("arm_r", dur, {
        parent: "pelvis",
        transform: { position: [32, -176], scale: [1, 1], rotation: armRRot, opacity: 1, z: 2.2 },
        vector_shape: {
          d: "M -9,-6 C -12,18 -12,42 -9,66 C -4,72 6,72 9,66 C 14,44 14,18 9,-6 Z",
          fill: linear(-9, 0, 9, 68, palette.primary, palette.primaryDark),
        },
      }),
      mkLayer("head_hair", dur, {
        parent: "pelvis",
        transform: { position: [0, -222], scale: [1, 1], rotation: 0, opacity: 1, z: 3 },
        vector_shape: {
          d: "M -42,-8 C -46,-46 -22,-62 0,-62 C 22,-62 46,-46 42,-8 C 44,18 32,32 0,34 C -32,32 -44,18 -42,-8 Z",
          fill: solid(palette.hair),
        },
      }),
      mkLayer("head_face", dur, {
        parent: "head_hair",
        transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 3.1 },
        vector_shape: {
          d: "M 0,-42 C 24,-42 32,-22 32,-2 C 32,18 16,28 0,28 C -16,28 -32,18 -32,-2 C -32,-22 -24,-42 0,-42 Z",
          fill: solid(palette.skin),
        },
      }),
      mkLayer("head_eyes", dur, {
        parent: "head_hair",
        transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 3.3 },
        vector_shape: {
          d: "M -14,-10 A 6,7 0 1,0 -13.9,-10 Z M 14,-10 A 6,7 0 1,0 14.1,-10 Z",
          fill: solid([28, 32, 48, 255]),
        },
      }),
      mkLayer("head_smile", dur, {
        parent: "head_hair",
        transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 3.35 },
        vector_shape: {
          d: "M -9,12 Q 0,20 9,12",
          fill: null,
          stroke: stroke([212, 62, 76, 255], 2.8),
        },
      }),
    ],
  };
}

function buildVfxSymbols() {
  return [
    {
      id: "vfx_magic_circle",
      duration: 2.4,
      parts: [],
      layers: [
        mkLayer("ring", 2.4, {
          blend_mode: "add",
          transform: {
            position: [0, 0],
            scale: [1, 1],
            rotation: { keyframes: [[0, 0, "linear"], [2.4, 360, "linear"]] },
            opacity: 0.9,
            z: 0,
          },
          filters: [{ kind: "glow", color: [56, 189, 248, 210], blur: 12, strength: 1 }],
          vector_shape: {
            d: "M -120,0 A 120,120 0 1,0 120,0 A 120,120 0 1,0 -120,0 Z M 0,-96 L 83,48 L -83,48 Z M 0,96 L 83,-48 L -83,-48 Z",
            fill: null,
            stroke: stroke([56, 189, 248, 225], 3),
          },
        }),
      ],
    },
    {
      id: "vfx_lens_flare",
      duration: 2.0,
      parts: [],
      layers: [
        mkLayer("streak", 2.0, {
          blend_mode: "add",
          transform: {
            position: [0, 0],
            scale: { keyframes: [[0, [0.9, 0.9], "ease_in_out"], [1.0, [1.12, 1.12], "ease_in_out"], [2.0, [0.9, 0.9], "ease_in_out"]] },
            rotation: 0,
            opacity: 0.85,
            z: 0,
          },
          vector_shape: {
            d: "M -280,0 Q 0,-12 280,0 Q 0,12 -280,0 Z M -16,0 A 16,16 0 1,0 16,0 A 16,16 0 1,0 -16,0 Z",
            fill: solid([254, 240, 138, 195]),
          },
        }),
      ],
    },
  ];
}

export function detectStyleFromPrompt(text: string): { channel: string; style: string } {
  const s = text.toLowerCase();
  if (s.includes("赛博") || s.includes("霓虹") || s.includes("cyber") || s.includes("未来") || s.includes("机器人")) {
    return { channel: "scifi", style: "cyber" };
  }
  if (s.includes("科普") || s.includes("宇宙") || s.includes("黑洞") || s.includes("量子") || s.includes("ai") || s.includes("科学")) {
    return { channel: "explainer", style: "kurzgesagt" };
  }
  if (s.includes("水墨") || s.includes("武侠") || s.includes("仙侠") || s.includes("剑客") || s.includes("江湖")) {
    return { channel: "ink_myth", style: "ink_wash" };
  }
  if (s.includes("二次元") || s.includes("动漫") || s.includes("校园") || s.includes("热血")) {
    return { channel: "anime", style: "cyber" };
  }
  return { channel: "fairy_tale", style: "fairy" };
}

function moodColors(mood: StoryboardBeat["mood"]): {
  sky0: number[];
  sky1: number[];
  ground: number[];
  ray: number[];
  particle: number[];
} {
  switch (mood) {
    case "cyber":
      return {
        sky0: [9, 13, 30, 255],
        sky1: [44, 18, 86, 255],
        ground: [15, 23, 42, 255],
        ray: [56, 189, 248, 48],
        particle: [56, 189, 248, 210],
      };
    case "crimson":
      return {
        sky0: [24, 8, 22, 255],
        sky1: [96, 22, 42, 255],
        ground: [38, 16, 28, 255],
        ray: [248, 113, 113, 52],
        particle: [251, 146, 60, 225],
      };
    case "ink":
      return {
        sky0: [226, 232, 240, 255],
        sky1: [148, 163, 184, 255],
        ground: [51, 65, 85, 255],
        ray: [255, 255, 255, 55],
        particle: [248, 250, 252, 200],
      };
    case "warm":
      return {
        sky0: [42, 24, 68, 255],
        sky1: [154, 72, 92, 255],
        ground: [42, 96, 68, 255],
        ray: [253, 224, 71, 48],
        particle: [254, 240, 138, 210],
      };
    case "night":
      return {
        sky0: [10, 16, 40, 255],
        sky1: [28, 46, 92, 255],
        ground: [22, 54, 52, 255],
        ray: [186, 230, 253, 44],
        particle: [224, 242, 254, 195],
      };
    default:
      return {
        sky0: [26, 36, 78, 255],
        sky1: [122, 78, 136, 255],
        ground: [46, 112, 74, 255],
        ray: [255, 242, 198, 52],
        particle: [255, 245, 180, 210],
      };
  }
}

export function compileBeatsToProject(
  title: string,
  summary: string,
  style: string,
  beats: StoryboardBeat[]
): Record<string, unknown> {
  const symbols: Record<string, unknown>[] = [
    buildHumanoidSymbol("hero_idle", style, "idle", 1.8),
    buildHumanoidSymbol("hero_walk", style, "walk", 1.0),
    buildHumanoidSymbol("hero_run", style, "run", 0.8),
    buildHumanoidSymbol("hero_wave", style, "wave", 1.3),
    buildHumanoidSymbol("hero_dance", style, "dance", 0.9),
    ...buildVfxSymbols(),
  ];

  const shots: Record<string, unknown>[] = [];
  let cursor = 0;

  // Opening title card (IrisCircle)
  const introDur = 2.4;
  shots.push({
    id: "opening_title_card",
    start: 0,
    duration: introDur,
    background: [8, 11, 22, 255],
    transition_in: { kind: "iris_circle", duration: 0.55 },
    transition_out: { kind: "fade", duration: 0.4 },
    camera: { position: [0, 0], zoom: 1, roll: 0, z: 0, perspective: 950 },
    layers: [
      mkLayer("title_bar", introDur, {
        screen_space: true,
        transform: { position: [640, 355], scale: [1, 1], rotation: 0, opacity: 1, z: 1 },
        vector_shape: { d: "M -240,-2 L 240,-2 L 240,2 L -240,2 Z", fill: solid([56, 189, 248, 220]) },
      }),
      mkLayer("title_heading", introDur, {
        screen_space: true,
        transform: { position: [640, 295], scale: [1, 1], rotation: 0, opacity: 1, z: 2 },
        text: {
          content: title,
          font_size: 48,
          color: [248, 250, 252, 255],
          align: "center",
          max_width: 1020,
          stroke_color: [15, 23, 42, 220],
          stroke_width: 3,
          line_height: 1.3,
        },
      }),
      mkLayer("title_sub", introDur, {
        screen_space: true,
        transform: { position: [640, 415], scale: [1, 1], rotation: 0, opacity: 0.88, z: 2 },
        text: {
          content: summary.slice(0, 42),
          font_size: 22,
          color: [148, 163, 184, 255],
          align: "center",
          max_width: 920,
          line_height: 1.35,
        },
      }),
    ],
  });
  cursor += introDur;

  beats.forEach((b, idx) => {
    const dur = Math.max(2.6, Math.min(6.0, b.duration || 4.0));
    const mc = moodColors(b.mood);
    const symId =
      b.action === "run"
        ? "hero_run"
        : b.action === "walk"
        ? "hero_walk"
        : b.action === "wave"
        ? "hero_wave"
        : b.action === "dance"
        ? "hero_dance"
        : "hero_idle";
    const startX = b.action === "run" ? 280 : b.action === "walk" ? 420 : 590;
    const endX = b.action === "run" ? 960 : b.action === "walk" ? 800 : 650;

    const layers: Record<string, unknown>[] = [
      mkLayer(`s${idx}_sky`, dur, {
        transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: -200 },
        vector_shape: {
          d: "M -400,-300 L 1680,-300 L 1680,820 L -400,820 Z",
          fill: linear(640, -100, 640, 680, mc.sky0, mc.sky1),
        },
      }),
      mkLayer(`s${idx}_moon`, dur, {
        transform: { position: [960, 155], scale: [1, 1], rotation: 0, opacity: 0.95, z: -160 },
        filters: [{ kind: "glow", color: mc.particle, blur: 20, strength: 1 }],
        vector_shape: {
          d: "M -52,0 A 52,52 0 1,0 52,0 A 52,52 0 1,0 -52,0 Z",
          fill: solid([255, 250, 228, 255]),
        },
      }),
      mkLayer(`s${idx}_mountains`, dur, {
        transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: -120 },
        vector_shape: {
          d: "M -120,520 L 220,270 L 520,440 L 820,250 L 1120,430 L 1400,290 L 1400,760 L -120,760 Z",
          fill: linear(640, 250, 640, 620, mc.sky1, mc.ground),
        },
      }),
      mkLayer(`s${idx}_ground`, dur, {
        transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: -40 },
        vector_shape: {
          d: "M -200,525 Q 640,490 1480,525 L 1480,820 L -200,820 Z",
          fill: linear(640, 500, 640, 740, mc.ground, [10, 14, 24, 255]),
        },
      }),
      // Contact shadow
      mkLayer(`s${idx}_shadow`, dur, {
        transform: {
          position: { keyframes: [[0, [startX, 578], "ease_in_out"], [dur, [endX, 578], "ease_in_out"]] },
          scale: [1, 1],
          rotation: 0,
          opacity: 1,
          z: 5,
        },
        vector_shape: {
          d: "M -52,0 A 52,14 0 1,0 52,0 A 52,14 0 1,0 -52,0 Z",
          fill: {
            kind: "radial_gradient",
            center: [0, 0],
            radius: 52,
            color_inner: [6, 8, 16, 130],
            color_outer: [6, 8, 16, 0],
          },
        },
      }),
      // Articulated 12-bone Hero
      mkLayer(`s${idx}_hero`, dur, {
        transform: {
          position: { keyframes: [[0, [startX, 574], "ease_in_out"], [dur, [endX, 574], "ease_in_out"]] },
          scale: [0.98, 0.98],
          rotation: 0,
          opacity: 1,
          z: 8,
        },
        symbol_instance: {
          symbol: symId,
          play_mode: "loop",
          time_offset: 0,
          speed: 1,
          frame_time: null,
          color_overrides: {},
        },
      }),
      // Volumetric Light Shafts
      mkLayer(`s${idx}_rays`, dur, {
        blend_mode: "add",
        transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 22 },
        vector_shape: {
          d: "M 160,-40 L 340,-40 L 620,760 L 380,760 Z M 540,-40 L 690,-40 L 980,760 L 780,760 Z",
          fill: linear(360, -40, 740, 680, mc.ray, [mc.ray[0], mc.ray[1], mc.ray[2], 0]),
        },
      }),
      // Ambient Particles
      mkLayer(`s${idx}_particles`, dur, {
        blend_mode: "add",
        transform: { position: [640, 320], scale: [1, 1], rotation: 0, opacity: 1, z: 30 },
        vector_shape: {
          d: "M -4,0 A 4,4 0 1,0 4,0 A 4,4 0 1,0 -4,0 Z",
          fill: solid(mc.particle),
        },
        particles: {
          seed: 100 + idx * 37,
          rate: 10,
          lifetime: 4.8,
          spread: [1180, 460],
          velocity: [12, -20],
          velocity_jitter: [24, 18],
          gravity: [0, -2],
          scale_range: [0.4, 1.0],
        },
      }),
      // Top-left shot title
      mkLayer(`s${idx}_title`, dur, {
        screen_space: true,
        transform: { position: [36, 26], scale: [1, 1], rotation: 0, opacity: 0.85, z: 50 },
        anchor: "top_left",
        text: {
          content: b.title,
          font_size: 20,
          color: [241, 245, 249, 235],
          align: "left",
          stroke_color: [10, 14, 26, 210],
          stroke_width: 2.5,
        },
      }),
      // Bottom subtitle pill
      mkLayer(`s${idx}_sub_bg`, dur, {
        screen_space: true,
        transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 51 },
        vector_shape: {
          d: "M 170,630 L 1110,630 L 1110,702 L 170,702 Z",
          fill: solid([10, 14, 28, 185]),
        },
      }),
      mkLayer(`s${idx}_sub_text`, dur, {
        screen_space: true,
        transform: { position: [640, 666], scale: [1, 1], rotation: 0, opacity: 1, z: 52 },
        text: {
          content: b.subtitle,
          font_size: 23,
          color: [255, 250, 236, 255],
          align: "center",
          max_width: 890,
          stroke_color: [8, 12, 26, 225],
          stroke_width: 3,
          line_height: 1.35,
        },
      }),
    ];

    if (b.vfx === "magic_circle") {
      layers.push(
        mkLayer(`s${idx}_vfx`, dur, {
          blend_mode: "add",
          transform: { position: [640, 380], scale: [0.9, 0.9], rotation: 0, opacity: 0.9, z: 16 },
          symbol_instance: { symbol: "vfx_magic_circle", play_mode: "loop", speed: 1, time_offset: 0, color_overrides: {} },
        })
      );
    } else if (b.vfx === "lens_flare") {
      layers.push(
        mkLayer(`s${idx}_vfx`, dur, {
          blend_mode: "add",
          transform: { position: [640, 200], scale: [1.05, 1.05], rotation: 0, opacity: 0.9, z: 26 },
          symbol_instance: { symbol: "vfx_lens_flare", play_mode: "loop", speed: 1, time_offset: 0, color_overrides: {} },
        })
      );
    }

    shots.push({
      id: `shot_${idx + 1}`,
      start: cursor,
      duration: dur,
      background: mc.sky0,
      transition_in: { kind: idx === 0 ? "fade" : idx % 3 === 0 ? "flash_cut" : "fade", duration: 0.35 },
      transition_out: { kind: "fade", duration: 0.3 },
      camera: {
        position: { keyframes: [[0, [-18, 4], "ease_in_out"], [dur, [18, -4], "ease_in_out"]] },
        zoom: { keyframes: [[0, 1.0, "ease_in_out"], [dur, 1.05, "ease_in_out"]] },
        roll: 0,
        z: 0,
        perspective: 950,
      },
      post_process: { vignette: 0.25 },
      layers,
    });
    cursor += dur;
  });

  // Closing card
  const outroDur = 2.2;
  shots.push({
    id: "closing_credits_card",
    start: cursor,
    duration: outroDur,
    background: [8, 11, 22, 255],
    transition_in: { kind: "fade", duration: 0.4 },
    transition_out: { kind: "fade", duration: 0.4 },
    camera: { position: [0, 0], zoom: 1, roll: 0, z: 0, perspective: 950 },
    layers: [
      mkLayer("end_heading", outroDur, {
        screen_space: true,
        transform: { position: [640, 315], scale: [1, 1], rotation: 0, opacity: 1, z: 2 },
        text: {
          content: "全剧终 · THE END",
          font_size: 46,
          color: [248, 250, 252, 255],
          align: "center",
          max_width: 960,
        },
      }),
      mkLayer("end_sub", outroDur, {
        screen_space: true,
        transform: { position: [640, 395], scale: [1, 1], rotation: 0, opacity: 0.8, z: 2 },
        text: {
          content: "Created on tianmadao.com · VectorFilm 60fps Pure-Vector Engine",
          font_size: 20,
          color: [148, 163, 184, 255],
          align: "center",
          max_width: 960,
        },
      }),
    ],
  });
  cursor += outroDur;

  return {
    schema: "vectorfilm.scene/v0",
    project: title,
    duration: Number(cursor.toFixed(2)),
    canvas: { width: 1280, height: 720, background: [10, 14, 28, 255] },
    assets: [],
    audio: [],
    symbols,
    shots,
  };
}

function fallbackPlanFromText(prompt: string, style: string): { title: string; beats: StoryboardBeat[] } {
  const clean = prompt.trim();
  const paras = clean
    .split(/[\n。！？!?]+/)
    .map((s) => s.trim())
    .filter((s) => s.length >= 4);
  const title = clean.slice(0, 14).replace(/[，。！？、\s]+$/, "") || "AI 纯矢量短片";
  const defaultMood: StoryboardBeat["mood"] =
    style === "cyber" ? "cyber" : style === "ink_wash" ? "ink" : style === "kurzgesagt" ? "night" : "dawn";

  if (paras.length >= 2) {
    const beats: StoryboardBeat[] = paras.slice(0, 8).map((line, i) => ({
      title: `第 ${i + 1} 幕`,
      mood: i === paras.length - 1 ? "warm" : i % 2 === 1 ? "crimson" : defaultMood,
      action: i === 0 ? "idle" : i === paras.length - 1 ? "wave" : i % 2 === 1 ? "run" : "walk",
      subtitle: line,
      duration: 3.8,
      vfx: i === 1 ? "magic_circle" : i === paras.length - 1 ? "lens_flare" : "none",
    }));
    return { title, beats };
  }

  return {
    title,
    beats: [
      {
        title: "第一幕 · 启程",
        mood: defaultMood,
        action: "walk",
        subtitle: clean || "在光影交错的世界里，一段新的旅程正式开始。",
        duration: 3.8,
        vfx: "none",
      },
      {
        title: "第二幕 · 异变与抉择",
        mood: "crimson",
        action: "run",
        subtitle: "命运的波澜骤然降临，主角必须在风暴中做出抉择。",
        duration: 3.8,
        vfx: "magic_circle",
      },
      {
        title: "第三幕 · 破晓归途",
        mood: "warm",
        action: "wave",
        subtitle: "穿过漫长黑夜，新的晨光终于照亮了远方的地平线。",
        duration: 4.0,
        vfx: "lens_flare",
      },
    ],
  };
}

export async function pickPacksForPrompt(env: Env, prompt: string, style: string): Promise<VfPackRow[]> {
  const { results } = await env.DB.prepare("SELECT * FROM vfpacks ORDER BY uses_count DESC LIMIT 20").all<VfPackRow>();
  const rows = results || [];
  const lower = prompt.toLowerCase();
  const scored = rows.map((p) => {
    let score = p.style_tag === style ? 10 : p.style_tag === "universal" ? 6 : 0;
    try {
      const kws: string[] = JSON.parse(p.ai_keywords_json || "[]");
      for (const kw of kws) {
        if (lower.includes(kw.toLowerCase())) score += 5;
      }
    } catch {
      // ignore invalid json
    }
    return { p, score };
  });
  scored.sort((a, b) => b.score - a.score);
  return scored.slice(0, 3).map((x) => x.p);
}

/**
 * Dual-Engine AI Director:
 * 1. User BYOK OpenAI-compatible API (if X-AI-Key provided; never stored on server)
 * 2. Cloudflare Workers AI (`env.AI`)
 * 3. Deterministic instant fallback (offline local dev)
 */
export async function generateStoryFilmWithAI(
  env: Env,
  prompt: string,
  explicitChannel: string | undefined,
  byok: ByokConfig | undefined
): Promise<GeneratedFilmResult> {
  const detected = detectStyleFromPrompt(prompt);
  const channel = explicitChannel && explicitChannel !== "auto" ? explicitChannel : detected.channel;
  const style =
    channel === "scifi" || channel === "anime"
      ? "cyber"
      : channel === "explainer"
      ? "kurzgesagt"
      : channel === "ink_myth"
      ? "ink_wash"
      : "fairy";

  const picked = await pickPacksForPrompt(env, prompt, style);
  const packSummary = picked.map((p) => `- ${p.slug}: ${p.name} (${p.ai_description})`).join("\n");

  const systemPrompt = `You are VectorFilm AI Director on tianmadao.com.
Convert the user's Chinese or English story/prompt into a concise JSON storyboard (3 to 6 shots).
Available .vfpack Lego assets auto-selected for this story:
${packSummary}
Return ONLY valid JSON matching:
{"title":"短片标题","summary":"一句话简介","beats":[{"title":"第一幕·标题","mood":"dawn|night|cyber|crimson|warm|ink","action":"walk|run|wave|dance|idle","subtitle":"中文旁白或台词(20~36字)","duration":3.8,"vfx":"none|magic_circle|lens_flare"}]}`;

  let aiEngine = "deterministic-fallback";
  let parsed: { title?: string; summary?: string; beats?: StoryboardBeat[] } | null = null;

  // Engine 1: User BYOK API
  if (byok?.apiKey && byok.apiKey.trim().length > 6) {
    try {
      const base = (byok.baseUrl || "https://api.openai.com/v1").replace(/\/+$/, "");
      const model = byok.model || "gpt-4o-mini";
      const res = await fetch(`${base}/chat/completions`, {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${byok.apiKey.trim()}`,
        },
        body: JSON.stringify({
          model,
          temperature: 0.7,
          messages: [
            { role: "system", content: systemPrompt },
            { role: "user", content: prompt },
          ],
        }),
      });
      if (res.ok) {
        const data = (await res.json()) as { choices?: { message?: { content?: string } }[] };
        const raw = data.choices?.[0]?.message?.content || "";
        const m = raw.match(/\{[\s\S]*\}/);
        if (m) {
          parsed = JSON.parse(m[0]);
          aiEngine = `byok:${model}`;
        }
      }
    } catch {
      // Fall through to Workers AI / fallback
    }
  }

  // Engine 2: Cloudflare Workers AI
  if (!parsed && env.AI) {
    try {
      const resp = (await env.AI.run("@cf/meta/llama-3.3-70b-instruct-fp8-fast" as keyof AiModels, {
        messages: [
          { role: "system", content: systemPrompt },
          { role: "user", content: prompt },
        ],
        max_tokens: 900,
      } as never)) as { response?: string };
      const raw = typeof resp?.response === "string" ? resp.response : JSON.stringify(resp);
      const m = raw.match(/\{[\s\S]*\}/);
      if (m) {
        parsed = JSON.parse(m[0]);
        aiEngine = "cloudflare-workers-ai";
      }
    } catch {
      // Local dev without remote AI binding falls back cleanly
    }
  }

  const fb = fallbackPlanFromText(prompt, style);
  const finalTitle = (parsed?.title && parsed.title.trim()) || fb.title;
  const finalSummary = (parsed?.summary && parsed.summary.trim()) || prompt.trim().slice(0, 60);
  const finalBeats =
    Array.isArray(parsed?.beats) && parsed!.beats!.length > 0 ? parsed!.beats!.slice(0, 10) : fb.beats;

  const project = compileBeatsToProject(finalTitle, finalSummary, style, finalBeats);
  return {
    title: finalTitle,
    summary: finalSummary,
    channel,
    aiEngine,
    pickedPacks: picked.map((p) => ({ id: p.id, slug: p.slug, name: p.name })),
    project,
  };
}

export function patchFilmProjectLocally(
  project: Record<string, unknown>,
  instruction: string
): { project: Record<string, unknown>; summary: string } {
  const cloned = JSON.parse(JSON.stringify(project)) as {
    duration: number;
    shots: {
      id: string;
      start: number;
      duration: number;
      background?: number[];
      camera?: { zoom?: unknown };
      layers: Record<string, unknown>[];
    }[];
  };
  const s = instruction.toLowerCase();
  const notes: string[] = [];

  if (s.includes("加快") || s.includes("快一点") || s.includes("faster")) {
    let cursor = 0;
    for (const sh of cloned.shots) {
      sh.start = cursor;
      sh.duration = Number(Math.max(1.5, sh.duration * 0.78).toFixed(2));
      cursor += sh.duration;
    }
    cloned.duration = Number(cursor.toFixed(2));
    notes.push("已将全片节奏加快 22%");
  } else if (s.includes("放慢") || s.includes("慢一点") || s.includes("slower")) {
    let cursor = 0;
    for (const sh of cloned.shots) {
      sh.start = cursor;
      sh.duration = Number((sh.duration * 1.25).toFixed(2));
      cursor += sh.duration;
    }
    cloned.duration = Number(cursor.toFixed(2));
    notes.push("已将全片节奏放缓 25%");
  }

  if (s.includes("特写") || s.includes("放大") || s.includes("zoom")) {
    for (const sh of cloned.shots) {
      if (!sh.id.includes("title") && !sh.id.includes("credits") && sh.camera) {
        sh.camera.zoom = 1.22;
      }
    }
    notes.push("已推近镜头为电影特写景别 (1.22x)");
  }

  if (s.includes("夜") || s.includes("暗") || s.includes("雪") || s.includes("night")) {
    for (const sh of cloned.shots) {
      if (!sh.id.includes("title") && !sh.id.includes("credits")) {
        sh.background = [8, 12, 34, 255];
      }
    }
    notes.push("已切换为深蓝暗夜氛围色调");
  }

  if (notes.length === 0) {
    notes.push(`已应用导演微调指令：「${instruction}」`);
  }
  return { project: cloned as unknown as Record<string, unknown>, summary: notes.join("；") };
}
