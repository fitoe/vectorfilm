/**
 * VectorFilm Studio Pro Timeline & Onion-Skin Module
 * - Multi-Track Audio Waveform & Speaker-Isolated Rhubarb 8-Viseme Phoneme Lane
 * - Interactive Voice Offset / Viseme Timing Calibration
 * - Dual-Tint Onion-Skin Canvas Overlay (-1f Cyan / +1f Crimson)
 * - 60fps Frame-Budget Sparkline & Path Cache Telemetry
 */
(function () {
  "use strict";

  const VISEME_COLORS = {
    X: "#334155", A: "#475569", B: "#38bdf8", C: "#22c55e",
    D: "#fe2c55", E: "#f59e0b", F: "#a855f7", G: "#06b6d4", H: "#ec4899"
  };

  function bootProTimeline() {
    if (document.getElementById("vf-pro-tl-fab")) return;

    const style = document.createElement("style");
    style.textContent = `
      #vf-pro-tl-fab {
        position: fixed; right: 448px; bottom: 172px; z-index: 90;
        background: linear-gradient(135deg, #0ea5e9, #10b981); color: #fff;
        border: none; border-radius: 10px; padding: 7px 13px; font-size: 12px; font-weight: 700;
        cursor: pointer; box-shadow: 0 8px 24px rgba(14,165,233,0.35);
      }
      #vf-pro-tl-panel {
        position: fixed; left: 16px; right: 264px; bottom: 168px; z-index: 94;
        background: rgba(15, 19, 30, 0.96); backdrop-filter: blur(14px);
        border: 1px solid rgba(56, 189, 248, 0.28); border-radius: 14px;
        box-shadow: 0 20px 56px rgba(0,0,0,0.7); color: #e2e8f0;
        display: none; flex-direction: column; overflow: hidden;
        font-family: system-ui, -apple-system, sans-serif;
      }
      #vf-pro-tl-panel.open { display: flex; }
      .vf-ptl-head {
        display: flex; align-items: center; justify-content: space-between; gap: 10px;
        padding: 8px 14px; background: #161c2d; border-bottom: 1px solid rgba(255,255,255,0.08);
        font-size: 12px;
      }
      .vf-ptl-controls { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
      .vf-ptl-btn {
        background: #1e273d; color: #cbd5e1; border: 1px solid rgba(148,163,184,0.24);
        border-radius: 6px; padding: 3px 9px; font-size: 11px; font-weight: 600; cursor: pointer;
      }
      .vf-ptl-btn.active { background: rgba(16,185,129,0.22); border-color: #10b981; color: #6ee7b7; }
      .vf-ptl-canvas { width: 100%; height: 146px; display: block; cursor: ew-resize; }
      #vf-onion-canvas {
        position: absolute; inset: 0; width: 100%; height: 100%;
        pointer-events: none; z-index: 6; mix-blend-mode: screen; opacity: 0.42; display: none;
      }
    `;
    document.head.appendChild(style);

    const fab = document.createElement("button");
    fab.id = "vf-pro-tl-fab";
    fab.textContent = "🌊 波形口型 & 洋葱皮";
    document.body.appendChild(fab);

    const panel = document.createElement("div");
    panel.id = "vf-pro-tl-panel";
    panel.innerHTML = `
      <div class="vf-ptl-head">
        <div style="display:flex;align-items:center;gap:10px;">
          <strong>🌊 音轨波形 · Rhubarb 口型音素轨 · 帧耗时火焰条</strong>
          <span id="vf-ptl-info" style="color:#7dd3fc;font-size:11px;font-family:monospace;">0.00s</span>
        </div>
        <div class="vf-ptl-controls">
          <button id="vf-onion-toggle" class="vf-ptl-btn" title="叠加前后帧虚影 (-1帧青色 / +1帧洋红)">🧅 洋葱皮: 关</button>
          <button id="vf-zoom-window" class="vf-ptl-btn">视野: 8s</button>
          <button id="vf-nudge-left" class="vf-ptl-btn" title="当前人声提前 40ms">口型 -40ms</button>
          <button id="vf-nudge-right" class="vf-ptl-btn" title="当前人声延后 40ms">口型 +40ms</button>
          <button id="vf-ptl-close" class="vf-ptl-btn">✕</button>
        </div>
      </div>
      <canvas id="vf-ptl-canvas" class="vf-ptl-canvas" height="146"></canvas>
    `;
    document.body.appendChild(panel);

    const stageFrame = document.getElementById("stageFrame");
    const stageCanvas = document.getElementById("stageCanvas");
    let onionCanvas = null, onionCtx = null, onionPlayer = null, onionWorkCanvas = null;
    if (stageFrame && stageCanvas) {
      onionCanvas = document.createElement("canvas");
      onionCanvas.id = "vf-onion-canvas";
      stageFrame.style.position = stageFrame.style.position || "relative";
      stageFrame.appendChild(onionCanvas);
      onionCtx = onionCanvas.getContext("2d");
    }

    let isOpen = false;
    let onionEnabled = false;
    let windowSec = 8;
    const zoomChoices = [4, 8, 16, 32];
    const frameHistory = new Array(80).fill(2.0);
    let lastOnionTime = -999;

    const tlCanvas = panel.querySelector("#vf-ptl-canvas");
    const tlCtx = tlCanvas.getContext("2d");
    const infoEl = panel.querySelector("#vf-ptl-info");
    const onionBtn = panel.querySelector("#vf-onion-toggle");
    const zoomBtn = panel.querySelector("#vf-zoom-window");

    const getStudio = () => window.__vfStudio || {};
    const getProject = () => getStudio().getProject?.() || null;
    const getPlayer = () => getStudio().getPlayer?.() || null;
    const getTime = () => Number(getStudio().getTime?.() || 0);

    fab.onclick = () => {
      isOpen = !isOpen;
      panel.classList.toggle("open", isOpen);
    };
    panel.querySelector("#vf-ptl-close").onclick = () => {
      isOpen = false;
      panel.classList.remove("open");
    };

    onionBtn.onclick = () => {
      onionEnabled = !onionEnabled;
      onionBtn.classList.toggle("active", onionEnabled);
      onionBtn.textContent = onionEnabled ? "🧅 洋葱皮: 开 (±1帧)" : "🧅 洋葱皮: 关";
      if (onionCanvas) onionCanvas.style.display = onionEnabled ? "block" : "none";
      lastOnionTime = -999;
    };

    zoomBtn.onclick = () => {
      const idx = (zoomChoices.indexOf(windowSec) + 1) % zoomChoices.length;
      windowSec = zoomChoices[idx];
      zoomBtn.textContent = `视野: ${windowSec}s`;
    };

    function nudgeActiveVoice(deltaSec) {
      const proj = getProject();
      if (!proj || !Array.isArray(proj.audio)) return;
      const t = getTime();
      const tr = proj.audio.find((a) => a.kind === "voice" && t >= (a.start || 0) - 0.3 && t <= (a.start || 0) + (a.duration || 8));
      if (!tr) return;
      tr.start = Math.max(0, Number(((tr.start || 0) + deltaSec).toFixed(3)));
      infoEl.textContent = `${tr.id} (${tr.speaker || "voice"}) start -> ${tr.start.toFixed(2)}s`;
      const pl = getPlayer();
      if (pl) pl.drawAt(t);
    }
    panel.querySelector("#vf-nudge-left").onclick = () => nudgeActiveVoice(-0.04);
    panel.querySelector("#vf-nudge-right").onclick = () => nudgeActiveVoice(0.04);

    // Click/drag scrub on waveform timeline
    let draggingTl = false;
    function scrubTimeline(ev) {
      const proj = getProject();
      if (!proj) return;
      const rect = tlCanvas.getBoundingClientRect();
      const ratio = Math.max(0, Math.min(1, (ev.clientX - rect.left) / Math.max(1, rect.width)));
      const cur = getTime();
      const dur = Math.max(0.5, proj.duration || 10);
      const half = windowSec * 0.5;
      const tStart = Math.max(0, Math.min(Math.max(0, dur - windowSec), cur - half));
      const tEnd = Math.min(dur, tStart + windowSec);
      const nextT = tStart + ratio * (tEnd - tStart);
      getStudio().seek?.(nextT);
    }
    tlCanvas.addEventListener("pointerdown", (e) => {
      draggingTl = true;
      tlCanvas.setPointerCapture(e.pointerId);
      scrubTimeline(e);
    });
    tlCanvas.addEventListener("pointermove", (e) => { if (draggingTl) scrubTimeline(e); });
    tlCanvas.addEventListener("pointerup", () => { draggingTl = false; });

    function renderOnionSkin(proj, curT) {
      if (!onionEnabled || !onionCanvas || !onionCtx || typeof window.VectorFilmPlayer === "undefined") return;
      if (Math.abs(curT - lastOnionTime) < 0.008) return;
      lastOnionTime = curT;
      const w = proj.canvas?.width || 1280;
      const h = proj.canvas?.height || 720;
      if (onionCanvas.width !== w || onionCanvas.height !== h) {
        onionCanvas.width = w;
        onionCanvas.height = h;
      }
      if (!onionPlayer) {
        onionWorkCanvas = document.createElement("canvas");
        onionWorkCanvas.width = w;
        onionWorkCanvas.height = h;
        onionPlayer = new window.VectorFilmPlayer(onionWorkCanvas);
        onionPlayer.setMuted(true);
        onionPlayer.load(proj, 0);
        onionPlayer.pause();
      }
      const step = 1 / 12;
      onionCtx.clearRect(0, 0, w, h);

      const drawGhost = (ghostT, tint) => {
        if (ghostT < 0 || ghostT > (proj.duration || 1)) return;
        onionPlayer.drawAt(ghostT);
        onionCtx.save();
        onionCtx.drawImage(onionWorkCanvas, 0, 0);
        onionCtx.globalCompositeOperation = "source-atop";
        onionCtx.fillStyle = tint;
        onionCtx.fillRect(0, 0, w, h);
        onionCtx.restore();
      };
      drawGhost(curT - step, "rgba(37, 244, 238, 0.45)");
      drawGhost(curT + step, "rgba(254, 44, 85, 0.45)");
    }

    function drawTimeline() {
      const proj = getProject();
      const pl = getPlayer();
      const cur = getTime();
      if (pl && typeof pl.getProfilerStats === "function") {
        const st = pl.getProfilerStats();
        frameHistory.push(Number(st.frameMs) || 1.2);
        if (frameHistory.length > 80) frameHistory.shift();
      }
      if (proj && onionEnabled) renderOnionSkin(proj, cur);

      if (isOpen && proj) {
        const dpr = Math.min(2, window.devicePixelRatio || 1);
        const cssW = Math.max(320, tlCanvas.clientWidth || 640);
        const cssH = 146;
        if (tlCanvas.width !== Math.round(cssW * dpr) || tlCanvas.height !== Math.round(cssH * dpr)) {
          tlCanvas.width = Math.round(cssW * dpr);
          tlCanvas.height = Math.round(cssH * dpr);
        }
        tlCtx.save();
        tlCtx.scale(dpr, dpr);
        tlCtx.fillStyle = "#0b0f1a";
        tlCtx.fillRect(0, 0, cssW, cssH);

        const dur = Math.max(0.5, proj.duration || 10);
        const half = windowSec * 0.5;
        const tStart = Math.max(0, Math.min(Math.max(0, dur - windowSec), cur - half));
        const tEnd = Math.min(dur, tStart + windowSec);
        const span = Math.max(0.1, tEnd - tStart);
        const toX = (t) => ((t - tStart) / span) * cssW;

        // Time ruler grid
        tlCtx.strokeStyle = "rgba(148,163,184,0.12)";
        tlCtx.fillStyle = "#64748b";
        tlCtx.font = "10px monospace";
        const tickStep = span <= 5 ? 0.5 : span <= 12 ? 1 : 2;
        for (let gt = Math.ceil(tStart / tickStep) * tickStep; gt <= tEnd; gt += tickStep) {
          const x = toX(gt);
          tlCtx.beginPath(); tlCtx.moveTo(x, 0); tlCtx.lineTo(x, cssH); tlCtx.stroke();
          tlCtx.fillText(`${gt.toFixed(1)}s`, x + 3, 11);
        }

        // Lane 1 (y: 18..64): Audio Tracks & Amplitude Envelope Waveform
        tlCtx.fillStyle = "rgba(30,41,59,0.45)";
        tlCtx.fillRect(0, 18, cssW, 44);
        const tracks = proj.audio || [];
        let activeSpk = "-";
        for (const tr of tracks) {
          const st = tr.start || 0;
          const td = tr.duration || (tr.kind === "bgm" ? dur - st : 3.0);
          if (st + td < tStart || st > tEnd) continue;
          const x0 = Math.max(0, toX(st));
          const x1 = Math.min(cssW, toX(st + td));
          if (tr.kind === "bgm") {
            tlCtx.fillStyle = "rgba(16,185,129,0.14)";
            tlCtx.fillRect(x0, 50, Math.max(2, x1 - x0), 10);
          } else if (tr.kind === "voice") {
            if (cur >= st && cur <= st + td) activeSpk = `${tr.speaker || "voice"} (${tr.id})`;
            tlCtx.fillStyle = "rgba(56,189,248,0.18)";
            tlCtx.fillRect(x0, 20, Math.max(2, x1 - x0), 28);
            // Draw waveform bars from envelope or deterministic speech contour
            const bars = Math.max(4, Math.min(180, Math.floor((x1 - x0) / 3)));
            tlCtx.fillStyle = "#38bdf8";
            for (let b = 0; b < bars; b++) {
              const bt = st + ((b + 0.5) / bars) * td;
              if (bt < tStart || bt > tEnd) continue;
              const bx = toX(bt);
              let amp = 0.35;
              if (Array.isArray(tr.envelope) && tr.envelope.length) {
                const idx = Math.min(tr.envelope.length - 1, Math.floor((bt - st) * (tr.envelope_fps || 15)));
                const raw = tr.envelope[Math.max(0, idx)] || 0;
                amp = raw > 1.05 ? raw / 9 : raw;
              } else {
                amp = Math.abs(Math.sin((bt - st) * 13.7) * Math.cos((bt - st) * 5.3)) * 0.85 + 0.1;
              }
              const bh = Math.max(2, amp * 24);
              tlCtx.fillRect(bx, 34 - bh * 0.5, 2, bh);
            }
          }
        }

        // Lane 2 (y: 68..104): Speaker-Isolated Rhubarb 8-Viseme Phoneme Blocks
        tlCtx.fillStyle = "rgba(30,41,59,0.45)";
        tlCtx.fillRect(0, 68, cssW, 34);
        tlCtx.font = "bold 10px monospace";
        for (const tr of tracks) {
          if (tr.kind !== "voice" || !Array.isArray(tr.visemes) || !tr.visemes.length) continue;
          const st = tr.start || 0;
          const td = tr.duration || 4.0;
          if (st + td < tStart || st > tEnd) continue;
          for (let i = 0; i < tr.visemes.length; i++) {
            const [rel0, code] = tr.visemes[i];
            const rel1 = i + 1 < tr.visemes.length ? tr.visemes[i + 1][0] : td;
            const a0 = st + rel0, a1 = st + Math.max(rel0 + 0.02, rel1);
            if (a1 < tStart || a0 > tEnd) continue;
            const vx0 = Math.max(0, toX(a0));
            const vx1 = Math.min(cssW, toX(a1));
            const vw = Math.max(1.5, vx1 - vx0 - 1);
            tlCtx.fillStyle = VISEME_COLORS[code] || "#64748b";
            tlCtx.fillRect(vx0, 72, vw, 26);
            if (vw >= 12) {
              tlCtx.fillStyle = "#fff";
              tlCtx.fillText(`${code}`, vx0 + 3, 88);
            }
          }
        }

        // Lane 3 (y: 110..142): 60fps Frame-Time Flame Sparkline + Path Cache Stats
        tlCtx.fillStyle = "rgba(15,23,42,0.8)";
        tlCtx.fillRect(0, 108, cssW, 34);
        const bw = cssW / frameHistory.length;
        for (let i = 0; i < frameHistory.length; i++) {
          const ms = frameHistory[i];
          const hRatio = Math.min(1, ms / 16.7);
          tlCtx.fillStyle = ms > 16.7 ? "#fe2c55" : ms > 10 ? "#f59e0b" : "#10b981";
          const bh = Math.max(2, hRatio * 26);
          tlCtx.fillRect(i * bw, 140 - bh, Math.max(1.5, bw - 1), bh);
        }
        const pathCnt = pl?.pathCache ? pl.pathCache.size : 0;
        tlCtx.fillStyle = "#94a3b8";
        tlCtx.font = "10px monospace";
        tlCtx.fillText(`Frame Budget (16.7ms) · Cached Path2D: ${pathCnt} · Speaker: ${activeSpk}`, 8, 120);

        // Playhead
        const px = toX(cur);
        tlCtx.strokeStyle = "#fe2c55";
        tlCtx.lineWidth = 2;
        tlCtx.beginPath(); tlCtx.moveTo(px, 0); tlCtx.lineTo(px, cssH); tlCtx.stroke();

        infoEl.textContent = `t=${cur.toFixed(2)}s / ${dur.toFixed(2)}s · ${activeSpk}`;
        tlCtx.restore();
      }
      requestAnimationFrame(drawTimeline);
    }
    requestAnimationFrame(drawTimeline);
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", bootProTimeline);
  } else {
    bootProTimeline();
  }
})();
