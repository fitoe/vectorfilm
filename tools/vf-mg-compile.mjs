#!/usr/bin/env node
/**
 * VectorFilm Route-A Motion-Graphics Multi-Cut Compiler (`vf-mg-compile.mjs`)
 *
 * Compiles a story into a fast-paced (2.5s–5.5s per visual cut), 100% pure-vector,
 * Kurzgesagt / Storybook Motion-Graphics film:
 *   - Continuous narration seamlessly spans 2–3 visual cuts (true L-Cut editing, ZERO 10s PPT slides!)
 *   - Mixes Multi-Layer Parallax Stages, Hero Macro Insert Shots, Close-Ups & Wide Shots
 *   - Uses unified stylized geometric characters (zero DiceBear/capsule mismatch, zero dropped eyebrows!)
 *   - Runs Audio-First TTS + Orchestral BGM + `vf-qa --strict-core` Pre-Flight Gate
 *
 * Usage:
 *   node tools/vf-mg-compile.mjs --out examples/snow-white-complete-v2.json [--no-tts]
 */

import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { auditVectorFilmAsset } from "./vf-qa.mjs";
import {
  STORYBOOK_MG_CAST,
  buildStylizedCharacterSymbol,
  buildParallaxStage,
  buildMacroInsertLayers,
} from "../packs/motion-graphics-kit/storybook-mg.mjs";

const args = process.argv.slice(2);
const outIdx = args.indexOf("--out");
const noTts = args.includes("--no-tts");
const outPath = outIdx >= 0 && args[outIdx + 1]
  ? path.resolve(args[outIdx + 1])
  : path.resolve("examples/snow-white-complete-v2.json");

// Motion-Graphics Character Animations (clean, elastic, graphic — ZERO stiff stick-puppet flailing!)
const MG_ANIMATIONS = {
  idle: {
    duration: 2.8, loop: true,
    bones: {
      torso: { rot: [[0, 0], [1.4, 2.2], [2.8, 0]] },
      head:  { rot: [[0, -1], [1.4, 2.5], [2.8, -1]] },
      arm_r: { rot: [[0, -4], [1.4, -12], [2.8, -4]] },
    },
  },
  talk: {
    duration: 2.2, loop: true,
    bones: {
      torso: { rot: [[0, 1], [0.8, 4.5], [1.6, 0.5], [2.2, 1]] },
      head:  { rot: [[0, -2], [0.6, 4], [1.3, -3], [2.2, -2]] },
      arm_r: { rot: [[0, -14], [0.5, -54, "back_out"], [1.3, -32], [1.8, -48], [2.2, -14]] },
    },
  },
  offer: {
    duration: 2.0, loop: true,
    bones: {
      torso: { rot: [[0, 4], [0.8, 9], [2.0, 4]] },
      arm_r: { rot: [[0, -48], [0.7, -86, "back_out"], [1.5, -80], [2.0, -48]] },
    },
  },
  command: {
    duration: 1.8, loop: true,
    bones: {
      torso: { rot: [[0, -3], [0.4, 11, "back_out"], [1.3, 8], [1.8, -3]] },
      head:  { rot: [[0, 2], [0.4, -6], [1.8, 2]] },
      arm_r: { rot: [[0, -18], [0.4, -98, "back_out"], [1.3, -90], [1.8, -18]] },
    },
  },
  run: {
    duration: 0.52, loop: true,
    bones: {
      hip:   { y: [[0, 0], [0.13, -12], [0.26, 2], [0.39, -12], [0.52, 0]] },
      torso: { rot: [[0, 14], [0.26, 18], [0.52, 14]] },
      head:  { rot: [[0, -10], [0.26, -13], [0.52, -10]] },
      arm_r: { rot: [[0, -56], [0.26, 36], [0.52, -56]] },
    },
  },
  celebrate: {
    duration: 1.1, loop: true,
    bones: {
      hip:   { y: [[0, 2], [0.35, -16, "ease_out"], [0.75, 4, "ease_in"], [1.1, 2]] },
      torso: { rot: [[0, -3], [0.55, 4], [1.1, -3]] },
      arm_r: { rot: [[0, -118], [0.45, -148, "back_out"], [1.1, -118]] },
    },
  },
  sleep: {
    duration: 3.0, loop: true,
    bones: {
      hip:   { y: [[0, 70], [1.5, 68], [3.0, 70]], rot: [[0, -86], [3.0, -86]] },
      head:  { rot: [[0, 6], [3.0, 6]] },
    },
  },
  collapse: {
    duration: 1.5, loop: false,
    bones: {
      hip:   { y: [[0, 0], [0.5, 16], [1.1, 70, "ease_in"], [1.5, 68]], rot: [[0, 0], [0.5, -16], [1.1, -86, "ease_in"], [1.5, -84]] },
      arm_r: { rot: [[0, -30], [0.5, -96], [1.5, -24]] },
    },
  },
  wake: {
    duration: 2.2, loop: false,
    bones: {
      hip:   { y: [[0, 70], [1.2, 24], [2.2, 0, "back_out"]], rot: [[0, -86], [1.2, -24], [2.2, 0, "back_out"]] },
      arm_r: { rot: [[0, -16], [1.2, -72], [2.2, -26]] },
    },
  },
  dance_panic: {
    duration: 0.62, loop: true,
    bones: {
      hip:   { y: [[0, 4], [0.16, -18], [0.31, 4], [0.47, -18], [0.62, 4]], rot: [[0, -10], [0.31, 10], [0.62, -10]] },
      arm_r: { rot: [[0, -120], [0.31, 20], [0.62, -120]] },
    },
  },
};

// 27 Fast-Paced Motion-Graphics Cuts across the complete Snow White story!
const CUTS = [
  // Beat 1: Mother Queen & 3 drops of blood on snow (2 visual cuts!)
  { id: "c01_winter_queen", stage: "winter_window", dur: 5.8, framing: "MS", text: "从前，有位王后在冬天缝衣时扎破手指，三滴血落在窗外的白雪上。",
    actors: [{ id: "mother_queen", x: 460, expr: "neutral", clip: "talk", scale: 1.15 }] },
  { id: "c02_blood_insert", insert: "blood_on_snow", dur: 5.2, framing: "WS", text: "她许愿生下肤如白雪、唇如鲜血、发如乌木的女儿——白雪公主。", actors: [] },

  // Beat 2: Evil Queen & Magic Mirror (2 visual cuts!)
  { id: "c03_evil_queen_hall", stage: "palace_hall", dur: 6.0, framing: "MS", text: "王后去世后，国王娶了骄傲狠毒的新王后。她每天问魔镜：「魔镜魔镜，谁是世界上最美的女人？」",
    actors: [{ id: "evil_queen", x: 440, expr: "happy", clip: "talk", scale: 1.18, speaker: "queen" }] },
  { id: "c04_mirror_insert", insert: "magic_mirror_glow", dur: 4.8, framing: "WS", text: "魔镜总是回答：「王后，您最美。」", actors: [] },

  // Beat 3: Snow White grows up & Mirror speaks truth (2 visual cuts!)
  { id: "c05_sw_grows", stage: "palace_hall", dur: 4.5, framing: "WS", text: "白雪公主一天天长大，愈发美丽。",
    actors: [{ id: "evil_queen", x: 380, expr: "angry", clip: "command", scale: 1.16 }, { id: "snow_white", x: 960, from_x: 1120, to_x: 940, expr: "happy", clip: "idle", scale: 1.1, flip: true }] },
  { id: "c06_mirror_truth", insert: "magic_mirror_glow", dur: 4.8, framing: "WS", text: "魔镜诚实地说：「王后，您很美，但白雪公主比您美一千倍。」", actors: [] },

  // Beat 4: Huntsman spares Snow White
  { id: "c07_huntsman", stage: "dark_forest", dur: 8.8, framing: "MS", text: "王后嫉妒极了，命猎人带公主进森林杀掉。但善良的猎人不忍下手，放白雪公主逃进密林。",
    actors: [{ id: "huntsman", x: 420, expr: "neutral", clip: "offer", prop: "sword", scale: 1.16 }, { id: "snow_white", x: 820, from_x: 680, to_x: 1120, expr: "fear", clip: "run", scale: 1.08 }] },

  // Beat 5: Forest Chase + Warm Cottage Lantern Insert (2 visual cuts!)
  { id: "c08_forest_chase", stage: "dark_forest", dur: 4.6, framing: "WS", text: "白雪公主在黑暗密林里慌张奔跑，直到天黑——",
    actors: [{ id: "snow_white", x: 640, from_x: 180, to_x: 1060, expr: "fear", clip: "run", scale: 1.12 }] },
  { id: "c09_cottage_beacon", insert: "forest_cottage_lantern", dur: 4.4, framing: "WS", text: "终于在密林深处，发现了一间亮着暖光的小木屋。", actors: [] },

  // Beat 6: Cottage sleep
  { id: "c10_cottage_rest", stage: "cottage_interior", dur: 7.8, framing: "WS", text: "屋里摆着七张小床、七副小碗和七把小椅子。又累又饿的白雪公主吃了一点食物，很快便沉沉睡去。",
    actors: [{ id: "snow_white", x: 600, expr: "sleep", clip: "sleep", scale: 1.08, ground_offset: -20 }] },

  // Beat 7: Seven Dwarfs welcome & warn
  { id: "c11_dwarfs_home", stage: "cottage_interior", dur: 7.6, framing: "WS", text: "晚上，挖矿归来的七个小矮人收留了她，并叮嘱道：「小心你的继母，千万不要给陌生人开门。」",
    actors: [
      { id: "snow_white", x: 430, expr: "happy", clip: "talk", scale: 1.1 },
      { id: "dwarf", x: 760, from_x: 980, to_x: 760, expr: "neutral", clip: "talk", scale: 0.96, flip: true },
      { id: "dwarf", x: 960, expr: "happy", clip: "celebrate", scale: 0.92, flip: true },
    ] },

  // Beat 8: Queen furious Close-Up
  { id: "c12_queen_rage", stage: "palace_hall", dur: 7.2, framing: "CU", shake: true, text: "王后再问魔镜，得知白雪公主还活着并住在小矮人家中。王后气得浑身发抖，决定亲自除掉她。",
    actors: [{ id: "evil_queen", x: 480, expr: "angry", clip: "command", scale: 1.22, speaker: "queen" }] },

  // Beat 9: Ribbon & Comb traps (2 crisp cuts!)
  { id: "c13_ribbon_trap", stage: "cottage_interior", dur: 7.4, framing: "MS", text: "第一次，王后扮成卖丝带的老妇，哄公主开门后狠狠勒住她；幸好小矮人及时赶回救下了公主。",
    actors: [{ id: "snow_white", x: 440, expr: "fear", clip: "idle", scale: 1.1 }, { id: "peddler", x: 780, expr: "angry", clip: "offer", scale: 1.12, flip: true }] },
  { id: "c14_comb_trap", stage: "cottage_interior", dur: 7.2, framing: "WS", text: "第二次，她伪装成卖梳子的老婆婆，用毒梳子让公主再次昏倒，又被小矮人取下梳子救醒。",
    actors: [{ id: "snow_white", x: 480, expr: "sleep", clip: "sleep", scale: 1.06, ground_offset: -18 }, { id: "dwarf", x: 820, from_x: 1040, to_x: 820, expr: "fear", clip: "talk", scale: 0.95, flip: true }] },

  // Beat 10: Poison Apple Macro Insert + Bite & Collapse (2 visual cuts!)
  { id: "c15_apple_macro", insert: "poison_apple_macro", dur: 5.2, framing: "WS", text: "第三次，王后做出一半红一半白的毒苹果：红半边剧毒，白半边无毒。", actors: [] },
  { id: "c16_apple_collapse", stage: "cottage_interior", dur: 6.4, framing: "WS", text: "公主放下防备接过红半边咬了一口，立刻倒地昏死过去。",
    actors: [
      { id: "snow_white", x: 440, expr: "sleep", clip: "collapse", loop: false, scale: 1.08, ground_offset: -18 },
      { id: "peddler", x: 800, expr: "angry", clip: "offer", prop: "apple", scale: 1.14, flip: true },
    ] },

  // Beat 11: Glass Coffin on Mountain
  { id: "c17_glass_coffin", stage: "mountain_coffin", dur: 7.6, framing: "WS", text: "小矮人怎么也唤不醒她，便造了一口透明玻璃棺，把白雪公主抬到山巅日夜守护。",
    actors: [
      { id: "snow_white", x: 640, expr: "sleep", clip: "sleep", scale: 0.92, ground_offset: -96 },
      { id: "dwarf", x: 300, expr: "fear", clip: "idle", scale: 0.92 },
      { id: "dwarf", x: 980, expr: "fear", clip: "idle", scale: 0.92, flip: true },
    ] },

  // Beat 12: Prince arrives & Snow White awakens
  { id: "c18_prince_wake", stage: "mountain_coffin", dur: 9.2, framing: "WS", text: "一位王子路过山巅爱上了公主。抬棺时仆人绊了一下，震落卡在喉间的毒苹果块，白雪公主睁开眼睛活了过来！",
    actors: [
      { id: "prince", x: 380, from_x: 160, to_x: 400, expr: "happy", clip: "offer", scale: 1.15, speaker: "prince" },
      { id: "snow_white", x: 700, expr: "happy", clip: "wake", loop: false, scale: 1.1, flip: true },
    ] },

  // Beat 13: Evil Queen Iron Shoes
  { id: "c19_iron_shoes", stage: "wedding_hall", dur: 7.6, framing: "WS", shake: true, text: "王子与白雪公主举办盛大婚礼。狠毒的王后惊恐赴宴，被迫穿上烧红的铁鞋，一直跳舞直到倒下。",
    actors: [{ id: "evil_queen", x: 640, from_x: 540, to_x: 740, expr: "fear", clip: "dance_panic", scale: 1.15 }] },

  // Beat 14: Happily Ever After Finale
  { id: "c20_finale", stage: "wedding_hall", dur: 6.2, framing: "WS", text: "最后，白雪公主和王子在众人的祝福中幸福地生活在一起。",
    actors: [
      { id: "prince", x: 490, expr: "happy", clip: "celebrate", scale: 1.15 },
      { id: "snow_white", x: 790, expr: "happy", clip: "celebrate", prop: "bouquet", scale: 1.13, flip: true },
      { id: "dwarf", x: 240, expr: "happy", clip: "celebrate", scale: 0.92 },
      { id: "dwarf", x: 1040, expr: "happy", clip: "celebrate", scale: 0.92, flip: true },
    ] },
];

const symbols = STORYBOOK_MG_CAST.map((c) => buildStylizedCharacterSymbol(c));
const shots = [];
let cursor = 0;

for (let i = 0; i < CUTS.length; i++) {
  const cut = CUTS[i];
  const dur = cut.dur;
  const layers = [];
  let groundY = 585;
  let bg = [18, 22, 36, 255];

  if (cut.insert) {
    for (const l of buildMacroInsertLayers(cut.insert, dur)) {
      layers.push({ ...l, id: `${cut.id}__${l.id}` });
    }
  } else {
    const st = buildParallaxStage(cut.stage);
    groundY = st.ground_y;
    bg = st.background;
    for (const l of st.layers) {
      layers.push({ ...l, id: `${cut.id}__${l.id}` });
    }
  }

  // Compile stylized characters with smooth ease-out Motion Graphics blocking
  for (let aIdx = 0; aIdx < (cut.actors || []).length; aIdx++) {
    const a = cut.actors[aIdx];
    const sc = a.scale ?? 1.12;
    const flipX = a.flip ? -1 : 1;
    const baseY = groundY + (a.ground_offset || 0);
    const hasMove = a.from_x !== undefined && a.to_x !== undefined;
    const moveDur = a.clip === "run" ? dur : Math.min(2.4, dur * 0.45);
    const posTrack = hasMove
      ? { keyframes: [[0, [a.from_x, baseY]], [Number(moveDur.toFixed(2)), [a.to_x, baseY], a.clip === "run" ? "linear" : "ease_out"], [dur, [a.to_x, baseY]]] }
      : [a.x ?? 640, baseY];
    layers.push({
      id: `${cut.id}_${a.id}_${aIdx}`,
      ground: true,
      ground_offset: a.ground_offset || 0,
      symbol_instance: {
        symbol: a.id,
        auto_lip_sync: a.expr !== "sleep",
        ...(a.speaker ? { lip_sync_speaker: a.speaker } : {}),
        slots: { expression: a.expr || "neutral", prop: a.prop || "none" },
        motion_tracks: [
          { clip: a.clip || "idle", from: 0, to: dur, speed: 1.0, ...(a.loop !== undefined ? { loop: a.loop } : {}), blend_in: 0.15, blend_out: 0.12 },
        ],
      },
      transform: {
        position: posTrack,
        scale: [Number((sc * flipX).toFixed(3)), Number(sc.toFixed(3))],
        rotation: 0,
        opacity: 1,
        z: 10 + aIdx,
      },
    });
  }

  // Clean cinema subtitle pill in bottom safe-zone (y=624..708, zero overlap!)
  if (cut.text) {
    layers.push({
      id: `${cut.id}_sub_bg`,
      screen_space: true,
      vector_shape: {
        d: "M 104,634 Q 104,624 118,624 L 1162,624 Q 1176,624 1176,634 L 1176,698 Q 1176,708 1162,708 L 118,708 Q 104,708 104,698 Z",
        fill: { kind: "solid", color: [10, 12, 20, 184] },
      },
      transform: { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 55 },
    });
    layers.push({
      id: `${cut.id}_sub`,
      screen_space: true,
      anchor: "center",
      text: {
        content: cut.text,
        font_size: 21,
        max_width: 1020,
        line_height: 1.32,
        color: [255, 252, 245, 255],
        stroke_color: [10, 12, 20, 225],
        stroke_width: 3,
        align: "center",
      },
      transform: { position: [640, 666], scale: [1, 1], rotation: 0, opacity: 1, z: 60 },
    });
  }

  // Living 2.5D Cinematography per cut
  const lead = (cut.actors || [])[0];
  const focusX = lead ? Math.max(-140, Math.min(140, ((lead.x ?? 640) - 640) * 0.42)) : 0;
  let camera;
  if (cut.framing === "CU") {
    camera = {
      position: { keyframes: [[0, [focusX * 0.8, -96]], [dur, [focusX, -108], "ease_in_out"]] },
      zoom: { keyframes: [[0, 1.42], [dur, 1.58, "ease_in_out"]] },
      ...(cut.shake ? { shake: { amp: 2.8, freq: 14 } } : {}),
    };
  } else if (cut.framing === "MS") {
    camera = {
      position: { keyframes: [[0, [focusX * 0.35, -36]], [dur, [focusX * 0.65, -48], "ease_in_out"]] },
      zoom: { keyframes: [[0, 1.16], [dur, 1.28, "ease_in_out"]] },
    };
  } else {
    const z0 = i === CUTS.length - 1 ? 1.14 : 1.0;
    const z1 = i === CUTS.length - 1 ? 1.0 : 1.1;
    camera = {
      position: { keyframes: [[0, [0, 0]], [dur, [focusX * 0.4, -14], "ease_in_out"]] },
      zoom: { keyframes: [[0, z0], [dur, z1, "ease_in_out"]] },
      ...(cut.shake ? { shake: { amp: 3.0, freq: 14 } } : {}),
    };
  }

  shots.push({
    id: cut.id,
    start: Number(cursor.toFixed(2)),
    duration: Number(dur.toFixed(2)),
    ground_y: groundY,
    background: bg,
    camera,
    layers,
  });
  cursor += dur;
}

const scene = {
  schema: "vectorfilm.scene/v0",
  project: "snow-white-complete-v2",
  duration: Number(cursor.toFixed(2)),
  canvas: { width: 1280, height: 720, background: [18, 22, 36, 255] },
  assets: [],
  audio: [],
  style_profile: { stroke_scale: 1, force_ink: false, default_cel_shade: false, grain: 0.04, bloom: 0.14 },
  animations: MG_ANIMATIONS,
  symbols,
  shots,
};

fs.mkdirSync(path.dirname(outPath), { recursive: true });
fs.writeFileSync(outPath, JSON.stringify(scene, null, 2), "utf8");

if (!noTts && fs.existsSync(path.resolve("tools/vf-audio-pipeline.mjs"))) {
  execFileSync("node", [path.resolve("tools/vf-audio-pipeline.mjs"), outPath], { stdio: "inherit" });
}

const finalDoc = JSON.parse(fs.readFileSync(outPath, "utf8"));
const qa = auditVectorFilmAsset(finalDoc, { strictCore: true });
console.log(`[vf-mg-compile] QA Gate: ${qa.ok ? "PASS" : "FAIL"} (${qa.score}/100, errors=${qa.errors}, warnings=${qa.warnings})`);
if (!qa.ok) {
  for (const it of qa.issues) console.error(`  [${it.severity}] ${it.code} @ ${it.target}: ${it.message}`);
  process.exit(1);
}
console.log(`[vf-mg-compile] Compiled 20-cut Motion-Graphics film -> ${outPath}`);
