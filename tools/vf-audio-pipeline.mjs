#!/usr/bin/env node
/**
 * VectorFilm Pluggable Audio Pipeline (Voiceover + Cinematic BGM + Foley SFX)
 *
 * Keeps the Core Engine content-agnostic: reads any VectorFilm project JSON,
 * generates multi-character neural TTS voiceover (Edge-TTS, zero-API-key default),
 * synthesizes an emotional multi-section orchestral BGM bed + key Foley SFX,
 * encodes compact MP3 stems via FFmpeg, and writes standard `project.audio[]`.
 *
 * Usage:
 *   node tools/vf-audio-pipeline.mjs <project.json> [--out-dir <dir>] [--skip-tts]
 */

import fs from "node:fs";
import path from "node:path";
import { execFileSync, spawnSync } from "node:child_process";
import { synthesizeFoleySfx, synthesizeAmbience } from "./vf-foley-engine.mjs";

const args = process.argv.slice(2);
if (!args.length || args.includes("--help") || args.includes("-h")) {
  console.log("Usage: node tools/vf-audio-pipeline.mjs <project.json> [--out-dir <dir>] [--skip-tts]");
  process.exit(0);
}

const projectPath = path.resolve(args[0]);
const skipTts = args.includes("--skip-tts");
const outDirIdx = args.indexOf("--out-dir");
const projectDir = path.dirname(projectPath);
const project = JSON.parse(fs.readFileSync(projectPath, "utf8"));
const slug = (project.project || path.basename(projectPath, ".json")).replace(/[^a-zA-Z0-9_-]+/g, "-");
const outDir = outDirIdx >= 0 && args[outDirIdx + 1]
  ? path.resolve(args[outDirIdx + 1])
  : path.join(projectDir, "audio", slug);

fs.mkdirSync(outDir, { recursive: true });

// ── 1. Speaker Casting & Voiceover Extraction ────────────────────────────────
const VOICE_CAST = {
  narrator:   { voice: "zh-CN-XiaoxiaoNeural", rate: "+6%", pitch: "+0Hz", volume: 1.0, fx: {} },
  mother:     { voice: "zh-CN-XiaoyiNeural",   rate: "+2%", pitch: "+1Hz", volume: 1.0, fx: {} },
  snow_white: { voice: "zh-CN-XiaoyiNeural",   rate: "+2%", pitch: "+4Hz", volume: 1.0, fx: {} },
  queen:      { voice: "zh-CN-XiaoxiaoNeural", rate: "+4%", pitch: "-8Hz", volume: 1.0, fx: {} },
  peddler:    { voice: "zh-CN-XiaoxiaoNeural", rate: "-10%", pitch: "-14Hz", volume: 1.0, fx: { lowpass: 2400 } },
  mirror:     { voice: "zh-CN-YunjianNeural",  rate: "+2%", pitch: "-8Hz", volume: 1.0, fx: { echo: 0.32, echo_delay: 0.17, lowpass: 2600 } },
  prince:     { voice: "zh-CN-YunxiNeural",    rate: "+4%", pitch: "+0Hz", volume: 1.0, fx: {} },
  huntsman:   { voice: "zh-CN-YunyangNeural",  rate: "+0%", pitch: "-6Hz", volume: 1.0, fx: {} },
  dwarf:      { voice: "zh-CN-YunxiaNeural",   rate: "+6%", pitch: "+6Hz", volume: 1.0, fx: {} },
};

function inferSpeaker(shot, text) {
  const id = (shot.id || "").toLowerCase();
  if (shot.speaker && VOICE_CAST[shot.speaker]) return shot.speaker;
  if (id.includes("mirror") || text.includes("王后，您很美")) return "mirror";
  if (id.includes("queen") || id.includes("order") || text.includes("魔镜") || text.includes("带她进森林")) return "queen";
  if (id.includes("blood") || text.includes("愿我的女儿")) return "mother";
  if (id.includes("prince")) return "prince";
  return "narrator";
}

function cleanSpeechText(raw) {
  return String(raw || "")
    .replace(/[「」『』“”"《》]/g, "")
    .replace(/——/g, "，")
    .trim();
}

function extractShotLines(proj) {
  const lines = [];
  for (const shot of proj.shots || []) {
    const shotId = shot.id || `shot_${lines.length + 1}`;
    // 1. Multi-character dramatic dialogue array (`shot.dialogue: [{ speaker, text, delay?, audio_lead_sec? }]`)
    if (Array.isArray(shot.dialogue) && shot.dialogue.length > 0) {
      shot.dialogue.forEach((dl, di) => {
        const cleaned = cleanSpeechText(dl.text || "");
        if (!cleaned) return;
        lines.push({
          shotId,
          subIdx: di,
          start: Number(shot.start || 0),
          duration: Number(shot.duration || 3),
          delay: Number(dl.delay || 0),
          leadSec: Number(dl.audio_lead_sec || 0),
          text: cleaned,
          speaker: dl.speaker || inferSpeaker(shot, cleaned),
        });
      });
      continue;
    }
    // 2. Standard subtitle text extraction (single narrator/speaker line)
    const layers = [...(shot.layers || []), ...(shot.extra_layers || [])];
    const texts = layers
      .filter((l) => l && l.text && typeof l.text.content === "string" && l.text.content.trim().length > 0)
      .map((l) => l.text.content.trim());
    const combined = cleanSpeechText(texts.join(" "));
    if (!combined) continue;
    lines.push({
      shotId,
      subIdx: 0,
      start: Number(shot.start || 0),
      duration: Number(shot.duration || 3),
      delay: 0,
      leadSec: Number(shot.audio_lead_sec || 0),
      text: combined,
      speaker: inferSpeaker(shot, combined),
    });
  }
  return lines;
}

function probeDurationSec(filePath) {
  try {
    const out = execFileSync("ffprobe", [
      "-v", "error",
      "-show_entries", "format=duration",
      "-of", "default=noprint_wrappers=1:nokey=1",
      filePath,
    ], { encoding: "utf8" }).trim();
    const v = parseFloat(out);
    return Number.isFinite(v) && v > 0 ? v : 0;
  } catch {
    return 0;
  }
}

function synthesizeEdgeTts(text, voiceCfg, mp3OutPath) {
  if (fs.existsSync(mp3OutPath) && fs.statSync(mp3OutPath).size > 512) {
    return probeDurationSec(mp3OutPath);
  }
  const rawPath = mp3OutPath.replace(/\.mp3$/i, ".raw.mp3");
  execFileSync("python", [
    "-m", "edge_tts",
    `--voice=${voiceCfg.voice}`,
    `--rate=${voiceCfg.rate}`,
    `--pitch=${voiceCfg.pitch}`,
    `--text=${text}`,
    `--write-media=${rawPath}`,
  ], { stdio: "pipe" });

  // Trim leading/trailing silence & transcode to compact 48kbps mono MP3
  execFileSync("ffmpeg", [
    "-y", "-v", "error",
    "-i", rawPath,
    "-af", "silenceremove=start_periods=1:start_silence=0.05:start_threshold=-45dB,areverse,silenceremove=start_periods=1:start_silence=0.05:start_threshold=-45dB,areverse,loudnorm=I=-16:TP=-1.5:LRA=11",
    "-ac", "1", "-ar", "24000", "-b:a", "48k",
    mp3OutPath,
  ], { stdio: "pipe" });
  try { fs.unlinkSync(rawPath); } catch {}
  return probeDurationSec(mp3OutPath);
}

/** Extract 15fps RMS envelope + Rhubarb-standard 8-Viseme Phoneme Timeline (`A..H, X`) */
function extractRhubarbOrSpectralVisemes(mp3Path, envFps = 15) {
  const sr = 8000;
  let envelope = [];
  let visemes = [];
  // 1. Try official Rhubarb Lip Sync CLI if installed (`rhubarb` in PATH or `tools/bin/rhubarb.exe`)
  const rhubarbBin = fs.existsSync(path.resolve("tools/bin/rhubarb.exe")) ? path.resolve("tools/bin/rhubarb.exe") : "rhubarb";
  const hasRhubarb = spawnSync(rhubarbBin, ["--version"], { stdio: "ignore" }).status === 0;
  if (hasRhubarb) {
    const tmpWav = mp3Path.replace(/\.mp3$/i, ".rhubarb.wav");
    try {
      execFileSync("ffmpeg", ["-y", "-v", "error", "-i", mp3Path, "-ac", "1", "-ar", "16000", tmpWav], { stdio: "pipe" });
      const rawJson = execFileSync(rhubarbBin, ["-f", "json", "-q", tmpWav], { encoding: "utf8", maxBuffer: 8 * 1024 * 1024 });
      const parsed = JSON.parse(rawJson);
      if (Array.isArray(parsed.mouthCues)) {
        visemes = parsed.mouthCues.map((c) => [Number(c.start.toFixed(2)), c.value]);
      }
    } catch {}
    try { fs.unlinkSync(tmpWav); } catch {}
  }

  // 2. Extract 15fps RMS envelope (+ Spectral ZCR 8-Viseme Classifier fallback when rhubarb binary is absent)
  try {
    const pcm = execFileSync("ffmpeg", [
      "-v", "error", "-i", mp3Path, "-ac", "1", "-ar", String(sr), "-f", "s16le", "pipe:1",
    ], { maxBuffer: 16 * 1024 * 1024 });
    const samples = Math.floor(pcm.byteLength / 2);
    const step = Math.max(1, Math.floor(sr / envFps));
    const rawRms = [];
    const rawZcr = [];
    let maxRms = 0.01;
    for (let off = 0; off < samples; off += step) {
      const end = Math.min(samples, off + step);
      let sumSq = 0, zc = 0, prev = 0;
      for (let i = off; i < end; i++) {
        const s = pcm.readInt16LE(i * 2) / 32768;
        sumSq += s * s;
        if (i > off && ((s >= 0 && prev < 0) || (s < 0 && prev >= 0))) zc++;
        prev = s;
      }
      const len = Math.max(1, end - off);
      const rms = Math.sqrt(sumSq / len);
      rawRms.push(rms);
      rawZcr.push(zc / len);
      if (rms > maxRms) maxRms = rms;
    }
    envelope = rawRms.map((r) => {
      const norm = Math.pow(Math.min(1, r / (maxRms * 0.85)), 0.72);
      return norm < 0.08 ? 0 : Math.min(9, Math.round(norm * 9));
    });
    if (!visemes.length) {
      let lastCode = "";
      for (let i = 0; i < envelope.length; i++) {
        const e = envelope[i], zcr = rawZcr[i];
        let code = "X";
        if (e === 0) code = "X";
        else if (e <= 2) code = zcr > 0.24 ? "F" : "A";
        else if (e <= 4) code = zcr > 0.22 ? "B" : (zcr < 0.09 ? "H" : "C");
        else if (e <= 6) code = zcr < 0.10 ? "E" : "C";
        else code = zcr < 0.11 ? "E" : "D";
        if (code !== lastCode) {
          visemes.push([Number((i / envFps).toFixed(2)), code]);
          lastCode = code;
        }
      }
    }
  } catch {}
  return { envelope, visemes };
}

// ── 2. Procedural Multi-Section Orchestral BGM & Foley Synthesizer ───────────
function writeWavStereo(filePath, sampleRate, left, right) {
  const n = left.length;
  const buf = Buffer.alloc(44 + n * 4);
  buf.write("RIFF", 0);
  buf.writeUInt32LE(36 + n * 4, 4);
  buf.write("WAVE", 8);
  buf.write("fmt ", 12);
  buf.writeUInt32LE(16, 16);
  buf.writeUInt16LE(1, 20); // PCM
  buf.writeUInt16LE(2, 22); // stereo
  buf.writeUInt32LE(sampleRate, 24);
  buf.writeUInt32LE(sampleRate * 4, 28);
  buf.writeUInt16LE(4, 32);
  buf.writeUInt16LE(16, 34);
  buf.write("data", 36);
  buf.writeUInt32LE(n * 4, 40);
  for (let i = 0; i < n; i++) {
    const l = Math.max(-1, Math.min(1, left[i]));
    const r = Math.max(-1, Math.min(1, right[i]));
    buf.writeInt16LE(Math.round(l * 32767), 44 + i * 4);
    buf.writeInt16LE(Math.round(r * 32767), 44 + i * 4 + 2);
  }
  fs.writeFileSync(filePath, buf);
}

function midiToHz(m) {
  return 440 * Math.pow(2, (m - 69) / 12);
}

/**
 * Generates an emotional multi-section fairy-tale orchestral score:
 * warm strings pad + celesta/harp arpeggios + soft sub-bass,
 * smoothly shifting harmony across narrative acts.
 */
function synthesizeCinematicBgm(durationSec, mp3OutPath) {
  const sr = 24000;
  const total = Math.max(sr, Math.ceil(durationSec * sr));
  const L = new Float32Array(total);
  const R = new Float32Array(total);

  // Warm, consonant fairytale orchestral chord progressions (MIDI notes)
  const acts = [
    // Act 1 (0–25%): Regal Fairytale Palace — noble D minor / Bb major / C major / A minor
    { from: 0.00, to: 0.25, chords: [[50, 57, 62, 65, 69], [46, 53, 58, 62, 65], [48, 55, 60, 64, 67], [45, 52, 57, 60, 64]], tempo: 3.6, harp: 0.14, dark: 0.12 },
    // Act 2 (25–55%): Moonlit Forest — mysterious emotional A minor / F major / G major / E minor
    { from: 0.25, to: 0.55, chords: [[45, 52, 57, 60, 64], [41, 48, 53, 57, 60], [43, 50, 55, 59, 62], [40, 47, 52, 55, 59]], tempo: 3.4, harp: 0.16, dark: 0.22 },
    // Act 3 (55–75%): Warm Cottage Sanctuary — cozy F major / Bb major / C major / F major
    { from: 0.55, to: 0.75, chords: [[41, 48, 53, 57, 60], [46, 53, 58, 62, 65], [48, 55, 60, 64, 67], [41, 48, 53, 57, 65]], tempo: 3.6, harp: 0.20, dark: 0.00 },
    // Act 4 (75–88%): Dramatic Tension — solemn D minor / G minor / A minor / D minor
    { from: 0.75, to: 0.88, chords: [[50, 57, 62, 65, 69], [43, 50, 55, 58, 62], [45, 52, 57, 60, 64], [50, 57, 62, 65, 69]], tempo: 3.2, harp: 0.12, dark: 0.28 },
    // Act 5 (88–100%): Golden Dawn Finale — radiant G major / A major / D major resolution
    { from: 0.88, to: 1.01, chords: [[43, 50, 55, 59, 62], [45, 52, 57, 61, 64], [50, 57, 62, 66, 69], [50, 57, 62, 66, 74]], tempo: 3.6, harp: 0.22, dark: 0.00 },
  ];

  // Gentle sparse music-box / harp notes (soft attack, never choppy)
  const plucks = [];
  for (const act of acts) {
    const t0 = act.from * durationSec;
    const t1 = Math.min(durationSec, act.to * durationSec);
    const beat = act.tempo / 2; // calm 1.6s–1.8s spacing instead of rapid choppy notes
    let step = 0;
    for (let t = t0 + 0.35; t < t1 - 0.5; t += beat) {
      const chordIdx = Math.floor(((t - t0) / act.tempo)) % act.chords.length;
      const chord = act.chords[chordIdx];
      const note = chord[2 + (step % 3)] + 12;
      plucks.push({
        t,
        hz: midiToHz(note),
        amp: act.harp * (step % 2 === 0 ? 0.9 : 0.65),
        pan: ((step % 3) - 1) * 0.25,
        decay: 2.2,
      });
      step++;
    }
  }

  // True phase-accumulator orchestral string pad (ZERO FM-explosion or chord-change clicks!)
  const numVoices = 5;
  const curHz = new Float64Array(numVoices);
  const phaseL = new Float64Array(numVoices);
  const phaseR = new Float64Array(numVoices);
  let subPhase = 0;
  let curSubHz = midiToHz(acts[0].chords[0][0] - 12);
  let curDark = acts[0].dark;
  for (let k = 0; k < numVoices; k++) {
    curHz[k] = midiToHz(acts[0].chords[0][k]);
    phaseR[k] = k * 0.7;
  }

  const TWO_PI = 2 * Math.PI;
  const smoothRate = 1 / (sr * 0.32); // silky 320ms orchestral portamento/legato

  for (let i = 0; i < total; i++) {
    const t = i / sr;
    const frac = t / Math.max(0.01, durationSec);
    const act = acts.find((a) => frac >= a.from && frac < a.to) || acts[acts.length - 1];
    const localT = Math.max(0, t - act.from * durationSec);
    const cIdx = Math.floor(localT / act.tempo) % act.chords.length;
    const chord = act.chords[cIdx];

    // Gentle orchestral breathing swell + subtle true-phase vibrato (<= 0.15%)
    const swell = 0.84 + 0.16 * Math.sin(t * 0.42);
    const vib = Math.sin(t * 4.5) * 0.0014;
    curDark += (act.dark - curDark) * smoothRate;

    let padL = 0, padR = 0;
    for (let k = 0; k < numVoices; k++) {
      const targetHz = midiToHz(chord[k % chord.length]);
      curHz[k] += (targetHz - curHz[k]) * smoothRate;
      const fL = curHz[k] * (1 + vib + (k - 2) * 0.0006);
      const fR = curHz[k] * (1 - vib - (k - 2) * 0.0006);
      phaseL[k] = (phaseL[k] + (TWO_PI * fL) / sr) % TWO_PI;
      phaseR[k] = (phaseR[k] + (TWO_PI * fR) / sr) % TWO_PI;

      // Warm string timbre (fundamental + soft 2nd & 3rd harmonics)
      const wL = Math.sin(phaseL[k]) + 0.22 * Math.sin(phaseL[k] * 2) + 0.06 * Math.sin(phaseL[k] * 3);
      const wR = Math.sin(phaseR[k]) + 0.22 * Math.sin(phaseR[k] * 2) + 0.06 * Math.sin(phaseR[k] * 3);
      const weight = k === 0 ? 0.30 : 0.15;
      padL += wL * weight;
      padR += wR * weight;
    }

    // Warm cello/contrabass foundation (phase-accumulated, zero clicks)
    const targetSubHz = midiToHz(chord[0] - 12);
    curSubHz += (targetSubHz - curSubHz) * smoothRate;
    subPhase = (subPhase + (TWO_PI * curSubHz) / sr) % TWO_PI;
    const sub = Math.sin(subPhase) * (0.08 + curDark * 0.10);

    L[i] = (padL * 0.32 + sub) * swell;
    R[i] = (padR * 0.32 + sub) * swell;
  }

  // Mix soft warm celesta/harp notes with gentle attack & natural stereo spread
  for (const p of plucks) {
    const startIdx = Math.floor(p.t * sr);
    const len = Math.min(total - startIdx, Math.floor(p.decay * sr));
    const gainL = p.amp * (0.5 - p.pan * 0.35);
    const gainR = p.amp * (0.5 + p.pan * 0.35);
    let ph = 0;
    const stepPh = (TWO_PI * p.hz) / sr;
    for (let j = 0; j < len; j++) {
      const dt = j / sr;
      const env = Math.min(1, dt / 0.035) * Math.exp(-dt * 1.9);
      const s = (Math.sin(ph) + 0.18 * Math.sin(ph * 2) * Math.exp(-dt * 3.5)) * env;
      ph += stepPh;
      L[startIdx + j] += s * gainL;
      R[startIdx + j] += s * gainR;
    }
  }

  // Smooth master fade-in (1.6s) & fade-out (2.6s) + soft limiter
  const fiSamples = Math.min(total, Math.floor(1.6 * sr));
  const foSamples = Math.min(total, Math.floor(2.6 * sr));
  for (let i = 0; i < total; i++) {
    let g = 1.0;
    if (i < fiSamples) g *= i / fiSamples;
    if (i > total - foSamples) g *= (total - i) / foSamples;
    L[i] = Math.tanh(L[i] * g * 1.05);
    R[i] = Math.tanh(R[i] * g * 1.05);
  }

  const wavPath = mp3OutPath.replace(/\.mp3$/i, ".wav");
  writeWavStereo(wavPath, sr, L, R);
  execFileSync("ffmpeg", [
    "-y", "-v", "error",
    "-i", wavPath,
    "-af", "lowpass=f=4200,aecho=0.85:0.78:55|95:0.18|0.12",
    "-ac", "2", "-ar", "24000", "-b:a", "48k",
    mp3OutPath,
  ], { stdio: "pipe" });
  try { fs.unlinkSync(wavPath); } catch {}
  return probeDurationSec(mp3OutPath);
}

/** Synthesize subtle magical chime SFX */
function synthesizeChimeSfx(mp3OutPath) {
  const sr = 24000;
  const dur = 1.6;
  const total = Math.floor(sr * dur);
  const L = new Float32Array(total);
  const R = new Float32Array(total);
  const notes = [880, 1108.73, 1318.51, 1760, 2217.46];
  notes.forEach((hz, idx) => {
    const off = Math.floor(idx * 0.085 * sr);
    for (let i = off; i < total; i++) {
      const dt = (i - off) / sr;
      const env = Math.min(1, dt / 0.008) * Math.exp(-dt * 3.1);
      const s = Math.sin(2 * Math.PI * hz * dt) * env * 0.22;
      L[i] += s * (idx % 2 === 0 ? 0.85 : 0.45);
      R[i] += s * (idx % 2 === 0 ? 0.45 : 0.85);
    }
  });
  const wavPath = mp3OutPath.replace(/\.mp3$/i, ".wav");
  writeWavStereo(wavPath, sr, L, R);
  execFileSync("ffmpeg", ["-y", "-v", "error", "-i", wavPath, "-ac", "2", "-ar", "24000", "-b:a", "48k", mp3OutPath], { stdio: "pipe" });
  try { fs.unlinkSync(wavPath); } catch {}
  return probeDurationSec(mp3OutPath);
}

// ── 3. Run Pipeline (Audio-First: synthesize natural 1.0x voiceover first, calibrate shots, then score BGM) ──
const relFromProject = (absPath) => path.relative(projectDir, absPath).replace(/\\/g, "/");
const audioTracks = [];
const lines = extractShotLines(project);
const voiceByShotId = new Map();

console.log(`[vf-audio] Project: ${project.project} -> ${outDir}`);

// A) Generate natural 1.0x multi-character TTS voiceover first (Audio-First!)
if (!skipTts) {
  console.log(`[vf-audio] Synthesizing ${lines.length} natural-pace voiceover tracks via Edge-TTS...`);
  for (let idx = 0; idx < lines.length; idx++) {
    const line = lines[idx];
    const cast = VOICE_CAST[line.speaker] || VOICE_CAST.narrator;
    const fname = `vo_${String(idx + 1).padStart(2, "0")}_${line.shotId}.mp3`;
    const fpath = path.join(outDir, fname);
    try {
      const actualDur = synthesizeEdgeTts(line.text, cast, fpath);
      const { envelope, visemes } = extractRhubarbOrSpectralVisemes(fpath, 15);
      const arr = voiceByShotId.get(line.shotId) || [];
      arr.push({ idx, line, cast, fpath, actualDur, envelope, visemes });
      voiceByShotId.set(line.shotId, arr);
      console.log(`  [${idx + 1}/${lines.length}] ${line.speaker} (${actualDur.toFixed(2)}s, env=${envelope.length}, visemes=${visemes.length}, natural 1.0x): ${line.text}`);
    } catch (err) {
      console.warn(`  [warn] TTS failed for ${line.shotId}: ${err.message}`);
    }
  }
}

// B) Audio-First Timeline Calibration: give every spoken shot enough duration (+0.55s breath) so voice NEVER cuts off or rushes,
//    AND extend shot-spanning layer visibility / subtitle fade-out / camera keyframes to match the new shot duration (zero black frames!)
let cursor = 0;
const shotStartById = new Map();
for (const shot of project.shots || []) {
  const prevDur = Number(shot.duration || 2.5);
  shot.start = Number(cursor.toFixed(2));
  const turns = voiceByShotId.get(shot.id) || [];
  if (turns.length > 0) {
    const sumDur = turns.reduce((acc, v, ti) => acc + v.actualDur + (v.line.delay || 0) + (ti > 0 ? 0.25 : 0), 0);
    const needed = Number((sumDur + 0.55).toFixed(2));
    if (needed > prevDur) {
      shot.duration = needed;
    }
  }
  const newDur = Number(shot.duration || prevDur);
  for (const l of [...(shot.layers || []), ...(shot.extra_layers || [])]) {
    if (l.visibility && typeof l.visibility.to === "number") {
      if ((l.visibility.from || 0) <= 0.1 && l.visibility.to < newDur) {
        l.visibility.to = newDur;
      }
    }
    // Keep subtitle opacity fade-out aligned to the end of the calibrated shot
    if (l.text && l.transform?.opacity?.keyframes && Array.isArray(l.transform.opacity.keyframes)) {
      const kfs = l.transform.opacity.keyframes;
      if (kfs.length >= 4) {
        const last = kfs[kfs.length - 1];
        const prev = kfs[kfs.length - 2];
        const tKey = last.t !== undefined ? "t" : "time";
        if (typeof last[tKey] === "number" && last[tKey] < newDur - 0.15) {
          const fadeSpan = Math.max(0.25, (last[tKey] || 0) - (prev[tKey] || 0));
          last[tKey] = Number(Math.max(0.5, newDur - 0.08).toFixed(2));
          prev[tKey] = Number(Math.max(0.3, last[tKey] - fadeSpan).toFixed(2));
        }
      }
    }
  }
  shotStartById.set(shot.id, shot.start);
  cursor += newDur;
}
const totalDuration = Number((cursor + 0.01).toFixed(2));
project.duration = totalDuration;
console.log(`[vf-audio] Audio-First calibrated timeline: ${totalDuration}s across ${(project.shots || []).length} shots.`);

// C) Place multi-character voiceover tracks at calibrated shot starts (supports sequential dialogue & J-Cut `leadSec`!)
for (const [shotId, turns] of voiceByShotId.entries()) {
  const shotStart = shotStartById.get(shotId) ?? turns[0].line.start;
  let turnOffset = 0.18;
  for (const v of turns) {
    turnOffset += (v.line.delay || 0);
    const startSec = Math.max(0, shotStart + turnOffset - (v.line.leadSec || 0));
    audioTracks.push({
      id: `vo_${String(v.idx + 1).padStart(2, "0")}`,
      label: `${v.line.speaker === "narrator" ? "旁白" : v.line.speaker === "queen" ? "王后" : v.line.speaker === "mirror" ? "魔镜" : v.line.speaker}·${v.line.text.slice(0, 8)}`,
      kind: "voice",
      speaker: v.line.speaker,
      source: relFromProject(v.fpath),
      start: Number(startSec.toFixed(2)),
      duration: Number((v.actualDur + 0.08).toFixed(2)),
      volume: v.cast.volume,
      ...(v.envelope && v.envelope.length ? { envelope_fps: 15, envelope: v.envelope } : {}),
      ...(v.visemes && v.visemes.length ? { visemes: v.visemes } : {}),
      ...(v.cast.fx || {}),
    });
    turnOffset += v.actualDur + 0.25;
  }
}

// D) Generate full-length BGM score matched to the calibrated duration
const bgmPath = path.join(outDir, "bgm_score.mp3");
const bgmDur = synthesizeCinematicBgm(totalDuration, bgmPath);
audioTracks.unshift({
  id: "bgm_score",
  label: "交响配乐",
  kind: "bgm",
  source: relFromProject(bgmPath),
  start: 0,
  duration: Number(bgmDur.toFixed(2)) || totalDuration,
  volume: 0.42,
  fade_in: 1.0,
  fade_out: 2.2,
  loop: false,
});
console.log(`[vf-audio] BGM generated: ${path.basename(bgmPath)} (${bgmDur.toFixed(2)}s)`);

// E) Universal Offline Foley SFX & Ambience Engine (transition whooshes + declarative `sfx_cues` + `ambience` beds)
const whooshPath = path.join(outDir, "sfx_whoosh.mp3");
const whooshDur = synthesizeFoleySfx("whoosh", whooshPath);
const chimePath = path.join(outDir, "sfx_magic_chime.mp3");
const chimeDur = synthesizeFoleySfx("magic_chime", chimePath);

for (const shot of project.shots || []) {
  const sStart = Number(shot.start || 0);
  const sDur = Number(shot.duration || 3);
  const sid = (shot.id || "").toLowerCase();

  // Automatic cinema transition whoosh on kinetic transitions (`iris_circle`, `wipe_left`, `wipe_right`, `whip_pan`)
  const trKind = shot.transition_in?.kind;
  if (trKind === "iris_circle" || trKind === "wipe_left" || trKind === "wipe_right" || trKind === "whip_pan") {
    audioTracks.push({
      id: `sfx_tr_${shot.id}`,
      label: "转场拟音",
      kind: "sfx",
      source: relFromProject(whooshPath),
      start: Number(Math.max(0, sStart - 0.08).toFixed(2)),
      duration: Number(whooshDur.toFixed(2)),
      volume: 0.28,
    });
  }

  // Declarative per-shot Foley SFX cues (`shot.sfx_cues: [{ at, kind, volume? }]`)
  for (let ci = 0; ci < (shot.sfx_cues || []).length; ci++) {
    const cue = shot.sfx_cues[ci];
    if (!cue || !cue.kind) continue;
    const fPath = path.join(outDir, `sfx_${cue.kind}.mp3`);
    const fDur = synthesizeFoleySfx(cue.kind, fPath);
    audioTracks.push({
      id: `sfx_${shot.id}_${ci}_${cue.kind}`,
      label: `拟音·${cue.kind}`,
      kind: "sfx",
      source: relFromProject(fPath),
      start: Number(Math.max(0, sStart + (cue.at || 0)).toFixed(2)),
      duration: Number(fDur.toFixed(2)),
      volume: cue.volume ?? 0.42,
    });
  }

  // Declarative per-shot Ambience bed (`shot.ambience: "wind_snow" | "forest_night" | "hearth_fire" | "palace_hall"`)
  if (shot.ambience) {
    const ambPath = path.join(outDir, `amb_${shot.id}_${shot.ambience}.mp3`);
    const ambDur = synthesizeAmbience(shot.ambience, sDur, ambPath);
    audioTracks.push({
      id: `amb_${shot.id}`,
      label: `环境声·${shot.ambience}`,
      kind: "sfx",
      source: relFromProject(ambPath),
      start: Number(sStart.toFixed(2)),
      duration: Number(ambDur.toFixed(2)),
      volume: 0.22,
    });
  }

  if (sid.includes("mirror") || sid.includes("awakening") || sid.includes("dawn")) {
    audioTracks.push({
      id: `sfx_chime_${shot.id}`,
      label: "魔法音效",
      kind: "sfx",
      source: relFromProject(chimePath),
      start: Number(sStart.toFixed(2)),
      duration: Number(chimeDur.toFixed(2)) || 1.5,
      volume: 0.34,
    });
  }
}

project.audio = audioTracks;
fs.writeFileSync(projectPath, JSON.stringify(project, null, 2), "utf8");
console.log(`[vf-audio] Done! Wrote ${audioTracks.length} calibrated audio tracks into ${path.basename(projectPath)}.`);
