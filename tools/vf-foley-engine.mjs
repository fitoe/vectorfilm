#!/usr/bin/env node
/**
 * VectorFilm Universal Offline Foley SFX & Ambience Synth Engine (`tools/vf-foley-engine.mjs`)
 *
 * 100% local, zero third-party services, content-agnostic procedural cinema sound design:
 *   - Foley SFX: `whoosh`, `magic_chime`, `footstep_snow`, `bite_crunch`, `thud_collapse`,
 *                `sword_unsheathe`, `door_creak`, `bell_wedding`, `flame_whoosh`
 *   - Ambience:  `wind_snow`, `forest_night`, `hearth_fire`, `palace_hall`
 */

import fs from "node:fs";
import { execFileSync } from "node:child_process";

function writeWavStereo(filePath, sampleRate, left, right) {
  const n = left.length;
  const buf = Buffer.alloc(44 + n * 4);
  buf.write("RIFF", 0);
  buf.writeUInt32LE(36 + n * 4, 4);
  buf.write("WAVE", 8);
  buf.write("fmt ", 12);
  buf.writeUInt32LE(16, 16);
  buf.writeUInt16LE(1, 20);
  buf.writeUInt16LE(2, 22);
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

function encodeWavToMp3(wavPath, mp3Path, bitrate = "96k") {
  execFileSync("ffmpeg", ["-y", "-v", "error", "-i", wavPath, "-b:a", bitrate, mp3Path], { stdio: "pipe" });
  try { fs.unlinkSync(wavPath); } catch {}
}

function seededRand(seed = 1337) {
  let s = seed >>> 0;
  return () => {
    s = (s * 1664525 + 1013904223) >>> 0;
    return (s / 4294967296) * 2 - 1;
  };
}

export function synthesizeFoleySfx(kind, outMp3) {
  const durations = {
    whoosh: 0.48, magic_chime: 1.5, footstep_snow: 0.35, bite_crunch: 0.32,
    thud_collapse: 0.55, sword_unsheathe: 0.78, door_creak: 0.82, bell_wedding: 2.2, flame_whoosh: 1.05,
  };
  const dur = durations[kind] || 0.6;
  if (fs.existsSync(outMp3) && fs.statSync(outMp3).size > 256) return dur;

  const sr = 24000;
  const n = Math.floor(sr * dur);
  const L = new Float32Array(n);
  const R = new Float32Array(n);
  const rand = seededRand(kind.split("").reduce((a, c) => a * 31 + c.charCodeAt(0), 7));
  let lp = 0, lp2 = 0;

  for (let i = 0; i < n; i++) {
    const t = i / sr;
    const u = t / dur;
    let sL = 0, sR = 0;

    if (kind === "whoosh") {
      const env = Math.sin(u * Math.PI) * Math.pow(1 - u * 0.4, 1.2);
      const cut = 0.04 + Math.sin(u * Math.PI) * 0.32;
      lp += (rand() - lp) * cut;
      const v = lp * env * 0.72;
      sL = v * (1 - u * 0.35);
      sR = v * (0.65 + u * 0.35);
    } else if (kind === "magic_chime") {
      const notes = [880, 1174.66, 1318.51, 1760, 2093];
      for (let k = 0; k < notes.length; k++) {
        const dt = t - k * 0.11;
        if (dt > 0) {
          const env = Math.exp(-dt * 3.4) * Math.min(1, dt * 60);
          const v = (Math.sin(2 * Math.PI * notes[k] * dt) * 0.65 + Math.sin(2 * Math.PI * notes[k] * 2.01 * dt) * 0.25) * env * 0.22;
          sL += v * (k % 2 === 0 ? 0.9 : 0.6);
          sR += v * (k % 2 === 0 ? 0.6 : 0.9);
        }
      }
    } else if (kind === "bite_crunch" || kind === "footstep_snow") {
      const env = Math.exp(-t * (kind === "bite_crunch" ? 14 : 11)) * (0.5 + 0.5 * Math.sin(t * 72));
      const raw = rand();
      lp += (raw - lp) * (kind === "bite_crunch" ? 0.45 : 0.22);
      const hp = raw - lp * 0.6;
      sL = sR = hp * env * 0.68;
    } else if (kind === "thud_collapse") {
      const env = Math.exp(-t * 7.5);
      const freq = 92 * Math.exp(-t * 5.2) + 32;
      lp += (rand() - lp) * 0.12;
      const v = (Math.sin(2 * Math.PI * freq * t) * 0.75 + lp * 0.45) * env * 0.8;
      sL = sR = v;
    } else if (kind === "sword_unsheathe") {
      const env = Math.sin(u * Math.PI) * Math.exp(-t * 1.4);
      const ring = Math.sin(2 * Math.PI * (2420 + u * 680) * t) * 0.35 + Math.sin(2 * Math.PI * 3810 * t) * 0.22;
      const scrape = rand() * 0.28;
      sL = (ring + scrape) * env * 0.55;
      sR = (ring * 0.85 + scrape) * env * 0.55;
    } else if (kind === "door_creak") {
      const env = Math.sin(u * Math.PI);
      const f = 220 + Math.sin(u * Math.PI * 2.5) * 95;
      const v = Math.sin(2 * Math.PI * f * t + Math.sin(2 * Math.PI * 18 * t) * 2.2) * env * 0.36;
      sL = sR = v;
    } else if (kind === "bell_wedding") {
      const freqs = [523.25, 659.25, 783.99, 1046.5];
      for (let k = 0; k < freqs.length; k++) {
        const dt = t - k * 0.28;
        if (dt > 0) {
          const env = Math.exp(-dt * 1.8) * Math.min(1, dt * 80);
          const v = (Math.sin(2 * Math.PI * freqs[k] * dt) * 0.6 + Math.sin(2 * Math.PI * freqs[k] * 2.756 * dt) * 0.22) * env * 0.24;
          sL += v * 0.85;
          sR += v * 0.85;
        }
      }
    } else if (kind === "flame_whoosh") {
      const env = Math.sin(u * Math.PI);
      lp += (rand() - lp) * 0.09;
      lp2 += (lp - lp2) * 0.14;
      const v = lp2 * env * 1.45;
      sL = v;
      sR = v * 0.92;
    }
    L[i] = Math.max(-0.95, Math.min(0.95, sL));
    R[i] = Math.max(-0.95, Math.min(0.95, sR));
  }

  const wavPath = outMp3.replace(/\.mp3$/i, ".wav");
  writeWavStereo(wavPath, sr, L, R);
  encodeWavToMp3(wavPath, outMp3, "96k");
  return dur;
}

export function synthesizeAmbience(kind, durSec, outMp3) {
  const dur = Math.max(1.5, Number(durSec || 5));
  if (fs.existsSync(outMp3) && fs.statSync(outMp3).size > 512) return dur;
  const sr = 24000;
  const n = Math.floor(sr * dur);
  const L = new Float32Array(n);
  const R = new Float32Array(n);
  const rand = seededRand(kind.length * 997 + Math.round(dur * 10));
  let lpL = 0, lpR = 0;

  for (let i = 0; i < n; i++) {
    const t = i / sr;
    const fade = Math.min(1, t / 0.4) * Math.min(1, (dur - t) / 0.5);
    const nL = rand(), nR = rand();
    let vL = 0, vR = 0;

    if (kind === "wind_snow") {
      const gust = 0.025 + 0.045 * (0.5 + 0.5 * Math.sin(t * 0.9));
      lpL += (nL - lpL) * gust;
      lpR += (nR - lpR) * gust;
      vL = lpL * 0.65;
      vR = lpR * 0.65;
    } else if (kind === "forest_night") {
      lpL += (nL - lpL) * 0.03;
      lpR += (nR - lpR) * 0.03;
      const chirpGate = Math.sin(t * 3.2) > 0.65 ? Math.sin(t * 48) * 0.5 + 0.5 : 0;
      const cricket = Math.sin(2 * Math.PI * 4120 * t) * chirpGate * 0.055;
      vL = lpL * 0.35 + cricket;
      vR = lpR * 0.35 + cricket * 0.7;
    } else if (kind === "hearth_fire") {
      lpL += (nL - lpL) * 0.05;
      lpR += (nR - lpR) * 0.05;
      const crackle = Math.abs(nL) > 0.985 ? nL * 0.38 : 0;
      vL = lpL * 0.55 + crackle;
      vR = lpR * 0.55 + crackle * 0.8;
    } else {
      // palace_hall subtle ethereal resonant air
      lpL += (nL - lpL) * 0.02;
      const drone = Math.sin(2 * Math.PI * 110 * t) * 0.06 + Math.sin(2 * Math.PI * 165 * t) * 0.04;
      vL = lpL * 0.25 + drone;
      vR = lpL * 0.25 + drone * 0.95;
    }
    L[i] = Math.max(-0.8, Math.min(0.8, vL * fade));
    R[i] = Math.max(-0.8, Math.min(0.8, vR * fade));
  }

  const wavPath = outMp3.replace(/\.mp3$/i, ".wav");
  writeWavStereo(wavPath, sr, L, R);
  encodeWavToMp3(wavPath, outMp3, "64k");
  return dur;
}
