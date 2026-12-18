use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use thiserror::Error;
use vectorfilm_ai::patch::{apply_patch_atomic, PatchOp, ScenePatch};
use vectorfilm_ai::svg_gen::{generate_svg_from_prompt, save_generated_svg};
use vectorfilm_core::{Animated, Asset, Camera, Project, Transition, TransitionKind};
use vectorfilm_render::{RenderError, VectorRenderer};

#[derive(Debug, Error)]
pub enum ViewerError {
    #[error("render error: {0}")]
    Render(#[from] RenderError),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

const VIEWER_HTML: &str = r#"<!doctype html>
<html lang="zh-CN">
<head>
  <meta charset="utf-8" />
  <title>VectorFilm Studio</title>
  <style>
    :root {
      color-scheme: dark;
      font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", "Microsoft YaHei", sans-serif;
      --bg: #0b0d12;
      --surface: #12151d;
      --surface-2: #181c26;
      --border: rgba(255, 255, 255, 0.08);
      --border-hover: rgba(255, 255, 255, 0.18);
      --accent: #3b82f6;
      --text: #f1f5f9;
      --muted: #8b95a7;
    }
    * { box-sizing: border-box; user-select: none; }
    body {
      margin: 0;
      background: var(--bg);
      color: var(--text);
      display: grid;
      grid-template-rows: 48px 1fr 140px;
      grid-template-columns: 244px 1fr 252px;
      height: 100vh;
      overflow: hidden;
    }

    header {
      grid-column: 1 / -1;
      display: flex;
      align-items: center;
      justify-content: space-between;
      padding: 0 20px;
      background: var(--surface);
      border-bottom: 1px solid var(--border);
    }
    .brand { display: flex; align-items: center; gap: 10px; font-weight: 600; font-size: 14px; }
    .proj-select {
      background: var(--surface-2); color: var(--text); border: 1px solid var(--border);
      padding: 5px 10px; border-radius: 8px; font-size: 12px; font-weight: 500; outline: none; cursor: pointer;
    }
    .proj-select:hover, .proj-select:focus { border-color: var(--accent); }
    .logo {
      width: 20px; height: 20px; border-radius: 6px;
      background: linear-gradient(135deg, #3b82f6, #6366f1);
      display: flex; align-items: center; justify-content: center;
      font-size: 11px; font-weight: 800; color: #fff;
    }
    .proj-meta { font-size: 12px; color: var(--muted); }
    .header-actions { display: flex; align-items: center; gap: 8px; }
    .clip.active-shot { outline: 2px solid #facc15; filter: brightness(1.22); }
    .btn {
      background: var(--surface-2); color: var(--text); border: 1px solid var(--border);
      padding: 6px 12px; border-radius: 8px; cursor: pointer; font-size: 12px; font-weight: 500;
      display: inline-flex; align-items: center; gap: 6px; transition: all 0.15s ease;
    }
    .btn:hover { background: #202634; border-color: var(--border-hover); }
    .btn:disabled { opacity: 0.4; cursor: default; }
    .btn.primary { background: var(--accent); border-color: transparent; color: #fff; }
    .btn.primary:hover { background: #2563eb; }
    .btn.icon { width: 32px; height: 32px; padding: 0; justify-content: center; border-radius: 8px; }
    .btn.active { background: rgba(59, 130, 246, 0.16); border-color: rgba(59, 130, 246, 0.5); color: #93c5fd; }

    /* Left: Asset Library */
    .assets-panel {
      background: var(--surface);
      border-right: 1px solid var(--border);
      display: flex;
      flex-direction: column;
      min-height: 0;
    }
    .panel-title {
      padding: 12px 14px; font-size: 12px; font-weight: 600; color: var(--muted);
      display: flex; justify-content: space-between; align-items: center;
    }
    .search-wrap { padding: 0 12px 10px; display: flex; flex-direction: column; gap: 6px; }
    input[type=text] {
      width: 100%; background: var(--bg); border: 1px solid var(--border); color: var(--text);
      padding: 7px 10px; border-radius: 8px; font-size: 12px; outline: none; user-select: text;
    }
    input[type=text]:focus { border-color: var(--accent); }
    .asset-grid {
      flex: 1; overflow: auto; padding: 0 12px 12px;
      display: grid; grid-template-columns: repeat(2, 1fr); gap: 8px; align-content: start;
    }
    .asset-card {
      background: var(--surface-2); border: 1px solid var(--border); border-radius: 10px;
      padding: 8px; cursor: pointer; transition: all 0.15s ease;
      display: flex; flex-direction: column; gap: 6px;
    }
    .asset-card:hover { border-color: var(--accent); transform: translateY(-1px); }
    .checker {
      background-color: #141821;
      background-image: linear-gradient(45deg, #1b202c 25%, transparent 25%),
        linear-gradient(-45deg, #1b202c 25%, transparent 25%),
        linear-gradient(45deg, transparent 75%, #1b202c 75%),
        linear-gradient(-45deg, transparent 75%, #1b202c 75%);
      background-size: 12px 12px;
      background-position: 0 0, 0 6px, 6px -6px, -6px 0;
    }
    .asset-thumb {
      width: 100%; height: 72px; border-radius: 6px;
      display: flex; align-items: center; justify-content: center; padding: 6px; overflow: hidden;
    }
    .asset-thumb img { max-width: 100%; max-height: 100%; object-fit: contain; }
    .asset-name { font-size: 12px; font-weight: 500; text-align: center; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }

    /* Center: Monitor */
    .monitor {
      display: flex; flex-direction: column; align-items: center; justify-content: center;
      padding: 18px 24px 12px; gap: 12px; min-width: 0; min-height: 0;
      background: radial-gradient(circle at center, #121622 0%, #090b10 100%);
    }
    .stage-frame {
      flex: 1; min-height: 0; max-width: 100%;
      display: flex; align-items: center; justify-content: center; gap: 10px;
      border-radius: 10px; overflow: hidden;
      box-shadow: 0 20px 50px rgba(0, 0, 0, 0.55);
      border: 1px solid var(--border);
    }
    #stage, #stagePrev { max-width: 100%; max-height: 100%; object-fit: contain; display: block; }
    .compare-mode #stage, .compare-mode #stagePrev { max-width: 49%; }
    #stagePrev.hidden { display: none; }
    .transport {
      display: flex; align-items: center; gap: 8px;
      background: var(--surface); border: 1px solid var(--border);
      padding: 6px 12px; border-radius: 12px;
    }
    .timecode {
      font-variant-numeric: tabular-nums; font-size: 12px; color: var(--muted);
      padding: 0 8px; min-width: 102px; text-align: center;
    }

    /* Right: Scene & AI Director */
    .inspector-panel {
      background: var(--surface);
      border-left: 1px solid var(--border);
      display: flex;
      flex-direction: column;
      min-height: 0;
    }
    .ai-box {
      padding: 0 12px 10px; display: flex; flex-direction: column; gap: 6px;
      border-bottom: 1px solid var(--border);
    }
    .ai-row { display: flex; gap: 6px; }
    .ai-status { font-size: 11px; color: #93c5fd; min-height: 14px; }
    .inspector-body { flex: 1; overflow: auto; padding: 10px 12px 12px; display: flex; flex-direction: column; gap: 8px; }
    .info-card {
      background: var(--surface-2); border: 1px solid var(--border); border-radius: 10px; padding: 10px 12px;
    }
    .info-card-title { font-size: 12px; font-weight: 600; margin-bottom: 6px; display: flex; justify-content: space-between; }
    .info-row { display: flex; justify-content: space-between; font-size: 11.5px; color: var(--muted); margin-top: 4px; }
    .info-row span:last-child { color: var(--text); font-variant-numeric: tabular-nums; }

    /* Bottom: Minimal Timeline */
    .timeline {
      grid-column: 1 / -1;
      background: var(--surface);
      border-top: 1px solid var(--border);
      display: flex;
      flex-direction: column;
      padding: 8px 20px 12px;
      gap: 6px;
      min-height: 0;
    }
    .ruler {
      height: 22px; position: relative; cursor: ew-resize;
      border-bottom: 1px solid var(--border);
    }
    .tick {
      position: absolute; top: 0; bottom: 0; border-left: 1px solid rgba(255,255,255,0.1);
      font-size: 10px; color: var(--muted); padding-left: 5px; line-height: 20px; pointer-events: none;
    }
    .tracks {
      flex: 1; position: relative; display: flex; flex-direction: column; gap: 6px; overflow-y: auto; padding-top: 4px;
    }
    .lane {
      height: 30px; background: var(--bg); border-radius: 6px; position: relative; overflow: hidden;
      border: 1px solid var(--border);
    }
    .clip {
      position: absolute; top: 3px; bottom: 3px; border-radius: 4px; padding: 0 10px;
      display: flex; align-items: center; justify-content: space-between;
      font-size: 11px; font-weight: 500; color: #fff; cursor: pointer;
      background: rgba(59, 130, 246, 0.35); border: 1px solid rgba(59, 130, 246, 0.6);
      overflow: hidden; white-space: nowrap;
    }
    .clip.alt { background: rgba(139, 92, 246, 0.32); border-color: rgba(139, 92, 246, 0.6); }
    .clip:hover { filter: brightness(1.18); }
    .playhead {
      position: absolute; top: 0; bottom: 0; width: 2px; background: #ef4444;
      pointer-events: none; z-index: 10;
    }
    .playhead-knob {
      position: absolute; top: -2px; left: -5px; width: 12px; height: 12px;
      background: #ef4444; border-radius: 50%;
    }

    /* Asset Lightbox Modal */
    .modal-backdrop {
      position: fixed; inset: 0; background: rgba(0, 0, 0, 0.72); backdrop-filter: blur(6px);
      display: none; align-items: center; justify-content: center; z-index: 50; padding: 24px;
    }
    .modal-backdrop.open { display: flex; }
    .modal {
      background: var(--surface); border: 1px solid var(--border-hover); border-radius: 14px;
      width: 520px; max-width: 100%; overflow: hidden; box-shadow: 0 24px 64px rgba(0,0,0,0.65);
    }
    .modal-header {
      padding: 14px 18px; border-bottom: 1px solid var(--border);
      display: flex; justify-content: space-between; align-items: center;
    }
    .modal-stage {
      height: 340px; display: flex; align-items: center; justify-content: center; padding: 24px;
    }
    .modal-stage img { max-width: 100%; max-height: 100%; object-fit: contain; }
    .modal-footer {
      padding: 12px 18px; border-top: 1px solid var(--border);
      display: flex; justify-content: space-between; font-size: 12px; color: var(--muted);
    }
    .export-body {
      padding: 18px 20px; display: flex; flex-direction: column; gap: 14px;
    }
    .form-grid {
      display: grid; grid-template-columns: 1fr 1fr; gap: 12px;
    }
    .field {
      display: flex; flex-direction: column; gap: 6px; font-size: 12px; color: var(--muted);
    }
    .field select, .field input[type="text"] {
      height: 32px; background: #0d1016; border: 1px solid var(--border);
      border-radius: 6px; color: var(--text); padding: 0 10px; font-size: 12px; outline: none;
    }
    .field select:focus, .field input[type="text"]:focus { border-color: var(--accent); }
    .checkbox-row {
      display: flex; align-items: center; gap: 8px; font-size: 12px; color: var(--text);
      padding-top: 2px;
    }
    .ffmpeg-banner {
      padding: 9px 12px; border-radius: 7px; font-size: 12px; line-height: 1.5;
      background: rgba(245, 158, 11, 0.12); border: 1px solid rgba(245, 158, 11, 0.35); color: #fde68a;
    }
    .ffmpeg-banner.ok {
      background: rgba(34, 197, 94, 0.12); border-color: rgba(34, 197, 94, 0.35); color: #86efac;
    }
    .exp-progress {
      display: none; flex-direction: column; gap: 6px;
    }
    .exp-progress.show { display: flex; }
    .exp-bar-bg {
      height: 7px; border-radius: 4px; background: #0d1016; overflow: hidden; border: 1px solid var(--border);
    }
    .exp-bar-fill {
      height: 100%; width: 0%; background: linear-gradient(90deg, #3b82f6, #38bdf8); transition: width 0.12s;
    }
  </style>
</head>
<body>
  <header>
    <div class="brand">
      <div class="logo">V</div>
      <span>VectorFilm</span>
      <select id="projectSelect" class="proj-select" title="切换工程项目"></select>
      <span id="projTitle" class="proj-meta">加载中...</span>
    </div>
    <div class="header-actions">
      <button id="debugBonesBtn" class="btn" title="切换 2D 骨骼调试线框">骨骼视图</button>
      <button id="exportFrameBtn" class="btn">导出当前帧</button>
      <button id="exportFilmBtn" class="btn primary">导出成片...</button>
    </div>
  </header>

  <aside class="assets-panel">
    <div class="panel-title">
      <span>素材库</span>
      <span id="assetCount">0</span>
    </div>
    <div class="search-wrap">
      <input id="assetSearch" type="text" placeholder="搜索素材..." />
    </div>
    <div id="assetGrid" class="asset-grid"></div>
  </aside>

  <main class="monitor">
    <div id="stageFrame" class="stage-frame">
      <canvas id="stageCanvas" width="1280" height="720" style="width:100%;height:100%;object-fit:contain;display:none;"></canvas>
      <img id="stagePrev" class="hidden" alt="上一版" />
      <img id="stage" alt="作品预览" />
    </div>
    <div class="transport">
      <button id="startBtn" class="btn icon" title="回到开头">⏮</button>
      <button id="prevBtn" class="btn icon" title="后退 0.1s">◀</button>
      <button id="playBtn" class="btn primary" style="min-width:68px;justify-content:center;">播放</button>
      <button id="nextBtn" class="btn icon" title="前进 0.1s">▶</button>
      <button id="endBtn" class="btn icon" title="跳到结尾">⏭</button>
      <div id="timeLabel" class="timecode">0.00s / 0.00s</div>
      <button id="loopBtn" class="btn active">循环</button>
      <button id="speedBtn" class="btn">1.0x</button>
    </div>
  </main>

  <aside class="inspector-panel">
    <div class="panel-title">
      <span>当前画面</span>
      <span id="activeShotName" style="color:#93c5fd;">-</span>
    </div>
    <div id="inspectorBody" class="inspector-body"></div>
  </aside>

  <section class="timeline">
    <div id="timelineWrap" style="position:relative;flex:1;display:flex;flex-direction:column;gap:6px;">
      <div id="ruler" class="ruler"></div>
      <div class="tracks">
        <div id="shotsLane" class="lane"></div>
      </div>
      <div id="playhead" class="playhead" style="left:0%;"><div class="playhead-knob"></div></div>
    </div>
  </section>

  <!-- 导出成片设置弹窗 -->
  <div id="exportModal" class="modal-backdrop">
    <div class="modal" style="width: 520px;">
      <div class="modal-header">
        <span style="font-weight:600;font-size:14px;">导出成片设置</span>
        <button id="exportModalClose" class="btn">关闭</button>
      </div>
      <div class="export-body">
        <div class="field">
          <label for="expFormat">导出格式</label>
          <select id="expFormat">
            <option value="html">HTML5 矢量包（独立网页 · 60fps 超轻量）</option>
            <option value="mp4">MP4 视频</option>
            <option value="webm">WebM 视频</option>
            <option value="gif">GIF 动图</option>
            <option value="lottie">Lottie 矢量动效</option>
          </select>
        </div>
        <div class="form-grid">
          <div class="field">
            <label for="expRes">输出分辨率</label>
            <select id="expRes">
              <option value="orig">工程原始分辨率</option>
              <option value="1920x1080">1080p (1920×1080)</option>
              <option value="1280x720">720p (1280×720)</option>
              <option value="854x480">480p (854×480)</option>
            </select>
          </div>
          <div class="field">
            <label for="expFps">帧率 (FPS)</label>
            <select id="expFps">
              <option value="12">12 fps（轻量/GIF推荐）</option>
              <option value="24" selected>24 fps（电影标准）</option>
              <option value="30">30 fps（流畅视频）</option>
              <option value="60">60 fps（高帧率）</option>
            </select>
          </div>
        </div>
        <div class="form-grid" id="expVideoOpts">
          <div class="field">
            <label for="expBitrate">视频画质</label>
            <select id="expBitrate">
              <option value="8000000">高画质</option>
              <option value="4000000" selected>标准画质</option>
              <option value="2000000">轻量体积</option>
            </select>
          </div>
          <div class="field" style="justify-content:flex-end;">
            <label class="checkbox-row">
              <input id="expAudio" type="checkbox" checked />
              <span>包含配乐与人声音轨</span>
            </label>
          </div>
        </div>
        <div id="expProgress" class="exp-progress">
          <div style="display:flex;justify-content:space-between;font-size:12px;color:var(--muted);">
            <span id="expProgressText">准备导出...</span>
            <span id="expProgressPct">0%</span>
          </div>
          <div class="exp-bar-bg"><div id="expBarFill" class="exp-bar-fill"></div></div>
        </div>
      </div>
      <div class="modal-footer" style="align-items:center;">
        <span id="expHint" style="font-size:12px;color:var(--muted);">支持实时调整格式、分辨率与帧率</span>
        <div style="display:flex;gap:8px;">
          <button id="expCancelBtn" class="btn">取消</button>
          <button id="expStartBtn" class="btn primary">开始导出</button>
        </div>
      </div>
    </div>
  </div>

  <!-- 单独查看素材弹窗 -->
  <div id="assetModal" class="modal-backdrop">
    <div class="modal">
      <div class="modal-header">
        <span id="modalTitle" style="font-weight:600;font-size:14px;">素材预览</span>
        <button id="modalClose" class="btn">关闭</button>
      </div>
      <div class="modal-stage checker">
        <img id="modalImg" alt="素材大图" />
      </div>
      <div class="modal-footer">
        <span id="modalKind">-</span>
        <span id="modalPath">-</span>
      </div>
    </div>
  </div>

  <script>
    const stage = document.getElementById('stage');
    const stageCanvas = document.getElementById('stageCanvas');
    const sctx = stageCanvas.getContext('2d');
    const stagePrev = document.getElementById('stagePrev');
    const stageFrame = document.getElementById('stageFrame');
    const compareBtn = document.getElementById('compareBtn');
    const playBtn = document.getElementById('playBtn');
    const startBtn = document.getElementById('startBtn');
    const endBtn = document.getElementById('endBtn');
    const prevBtn = document.getElementById('prevBtn');
    const nextBtn = document.getElementById('nextBtn');
    const loopBtn = document.getElementById('loopBtn');
    const speedBtn = document.getElementById('speedBtn');
    const exportFrameBtn = document.getElementById('exportFrameBtn');
    const timeLabel = document.getElementById('timeLabel');
    const projectSelect = document.getElementById('projectSelect');
    const assetGrid = document.getElementById('assetGrid');
    const assetSearch = document.getElementById('assetSearch');
    const assetCount = document.getElementById('assetCount');
    const inspectorBody = document.getElementById('inspectorBody');
    const activeShotName = document.getElementById('activeShotName');
    const ruler = document.getElementById('ruler');
    const shotsLane = document.getElementById('shotsLane');
    const timelineWrap = document.getElementById('timelineWrap');
    const playhead = document.getElementById('playhead');
    const assetModal = document.getElementById('assetModal');
    const modalImg = document.getElementById('modalImg');
    const modalTitle = document.getElementById('modalTitle');
    const modalKind = document.getElementById('modalKind');
    const modalPath = document.getElementById('modalPath');
    const modalClose = document.getElementById('modalClose');

    let meta = { duration: 8, shots: [], assets: [], audio: [], canvas: { width: 1280, height: 720 } };
    let revision = 0;
    let currentTime = 0;
    let playing = false;
    let looping = true;
    let compareMode = false;
    let debugBones = false;
    const debugBonesBtn = document.getElementById('debugBonesBtn');
    debugBonesBtn.onclick = () => {
      debugBones = !debugBones;
      debugBonesBtn.style.borderColor = debugBones ? '#38bdf8' : '';
      debugBonesBtn.style.color = debugBones ? '#38bdf8' : '';
      renderAt(currentTime);
    };
    let audioPlayers = [];
    let speed = 1.0;
    let inFlight = false;
    let scrubbing = false;
    let lastTick = performance.now();

    function openAssetModal(asset) {
      modalTitle.textContent = asset.id;
      modalKind.textContent = `类型: ${asset.kind}`;
      modalPath.textContent = asset.source;
      modalImg.src = `/api/asset?id=${encodeURIComponent(asset.id)}&v=${Date.now()}`;
      assetModal.classList.add('open');
    }

    modalClose.onclick = () => assetModal.classList.remove('open');
    assetModal.onclick = (e) => { if (e.target === assetModal) assetModal.classList.remove('open'); };

    function renderAssets(filter = '') {
      const q = filter.trim().toLowerCase();
      const assets = (meta.assets || []).filter(a =>
        !q || a.id.toLowerCase().includes(q) || a.kind.toLowerCase().includes(q)
      );
      const symbols = (meta.symbols || []).filter(s =>
        !q || s.id.toLowerCase().includes(q)
      );
      assetCount.textContent = `${assets.length + symbols.length}`;
      assetGrid.innerHTML = '';
      for (const a of assets) {
        const card = document.createElement('div');
        card.className = 'asset-card';
        card.innerHTML = `
          <div class="asset-thumb checker">
            <img src="/api/asset?id=${encodeURIComponent(a.id)}" alt="${a.id}" />
          </div>
          <div class="asset-name">${a.id}</div>
        `;
        card.onclick = () => openAssetModal(a);
        assetGrid.appendChild(card);
      }
      for (const s of symbols) {
        const parts = (s.parts ? s.parts.length : 0) + (s.layers ? s.layers.length : 0);
        const card = document.createElement('div');
        card.className = 'asset-card';
        card.innerHTML = `
          <div class="asset-thumb" style="background:#0f172a;color:#38bdf8;font-size:11px;font-weight:600;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:2px;">
            <span>◆ 矢量元件</span>
            <span style="color:#94a3b8;font-weight:400;">${parts} 部件</span>
          </div>
          <div class="asset-name">${s.id}</div>
        `;
        assetGrid.appendChild(card);
      }
    }

    function buildTimeline() {
      ruler.innerHTML = '';
      const step = meta.duration <= 10 ? 1 : 2;
      for (let t = 0; t <= meta.duration; t += step) {
        const tick = document.createElement('div');
        tick.className = 'tick';
        tick.style.left = `${(t / meta.duration) * 100}%`;
        tick.textContent = `${t}s`;
        ruler.appendChild(tick);
      }
      shotsLane.innerHTML = '';
      meta.shots.forEach((s, idx) => {
        const clip = document.createElement('div');
        clip.className = `clip ${idx % 2 === 1 ? 'alt' : ''}`;
        clip.style.left = `${(s.start / meta.duration) * 100}%`;
        clip.style.width = `${(s.duration / meta.duration) * 100}%`;
        clip.innerHTML = `<span>${s.id}</span><span style="opacity:0.75">${s.duration}s</span>`;
        clip.onclick = (e) => { e.stopPropagation(); seekTo(s.start); };
        shotsLane.appendChild(clip);
      });
    }

    function updateInspector(evalJson) {
      activeShotName.textContent = evalJson.layers[0]?.shot_id || '-';
      inspectorBody.innerHTML = '';

      if (evalJson.camera) {
        const cam = document.createElement('div');
        cam.className = 'info-card';
        cam.innerHTML = `
          <div class="info-card-title"><span>摄像机</span><span style="color:#8b95a7;font-weight:400;">缩放 ${evalJson.camera.zoom.toFixed(2)}x</span></div>
          <div class="info-row"><span>位置</span><span>${evalJson.camera.position[0].toFixed(0)}, ${evalJson.camera.position[1].toFixed(0)}</span></div>
        `;
        inspectorBody.appendChild(cam);
      }

      for (const l of evalJson.layers) {
        const card = document.createElement('div');
        card.className = 'info-card';
        const label = l.text ? l.text.content : l.asset_id;
        card.innerHTML = `
          <div class="info-card-title"><span>${l.layer_id}</span><span style="color:#93c5fd;font-weight:400;">${label}</span></div>
          <div class="info-row"><span>位置</span><span>${l.transform.position[0].toFixed(0)}, ${l.transform.position[1].toFixed(0)}</span></div>
          <div class="info-row"><span>缩放 / 旋转</span><span>${l.transform.scale[0].toFixed(2)}x · ${l.transform.rotation.toFixed(0)}°</span></div>
          <div class="info-row"><span>不透明度</span><span>${Math.round(l.transform.opacity * 100)}%</span></div>
        `;
        inspectorBody.appendChild(card);
      }
    }

    function syncAudio(isPlaying, timeNow) {
      for (const item of audioPlayers) {
        const local = timeNow - item.start;
        if (isPlaying && local >= 0) {
          if (Math.abs(item.el.currentTime - local) > 0.25) item.el.currentTime = local;
          item.el.playbackRate = speed;
          if (item.el.paused) item.el.play().catch(() => {});
        } else if (!item.el.paused) {
          item.el.pause();
        }
      }
    }

    function applyProjectMeta(data) {
      meta = data.project;
      symMap = new Map((meta.symbols || []).map(s => [s.id, s]));
      path2dCache.clear();
      if (typeof data.revision === 'number') revision = data.revision;
      audioPlayers.forEach(p => p.el.pause());
      const tracks = meta.audio || [];
      const masterTrack = tracks.find(tr => tr.kind === 'master');
      const activeTracks = masterTrack ? [masterTrack] : tracks;
      audioPlayers = activeTracks.map(tr => {
        const el = new Audio(`/api/audio?id=${encodeURIComponent(tr.id)}`);
        el.preload = masterTrack ? 'metadata' : 'none';
        el.volume = Math.max(0, Math.min(1, tr.volume));
        return { start: tr.start || 0, el };
      });
      if (Array.isArray(data.projects)) {
        projectSelect.innerHTML = '';
        for (const p of data.projects) {
          const opt = document.createElement('option');
          opt.value = p.file;
          opt.textContent = `${p.name} (${p.shots} 镜头 · ${Number(p.duration || 0).toFixed(1)}s)`;
          if (p.file === data.active_file) opt.selected = true;
          projectSelect.appendChild(opt);
        }
      }
      document.getElementById('projTitle').textContent =
        `${meta.canvas.width}×${meta.canvas.height} · ${meta.duration.toFixed(1)}s`;
      renderAssets(assetSearch.value);
      buildTimeline();
      if (currentTime > meta.duration) currentTime = 0;
      renderAt(currentTime);
    }

    projectSelect.onchange = async () => {
      const file = projectSelect.value;
      if (!file) return;
      playing = false;
      playBtn.textContent = '播放';
      currentTime = 0;
      const res = await fetch('/api/switch_project', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ file })
      });
      const data = await res.json();
      if (data.ok) {
        applyProjectMeta(data);
      }
    };

    async function loadMeta() {
      const res = await fetch('/api/project');
      applyProjectMeta(await res.json());
    }

    setInterval(async () => {
      if (exportingNow) return;
      try {
        const res = await fetch('/api/version');
        const data = await res.json();
        if (typeof data.revision === 'number' && data.revision !== revision) {
          await loadMeta();
        }
      } catch (_) {}
    }, 1000);

    function seekTo(t) {
      playing = false;
      playBtn.textContent = '播放';
      currentTime = Math.max(0, Math.min(meta.duration, t));
      syncAudio(false, currentTime);
      renderAt(currentTime);
    }

    let symMap = new Map();
    const path2dCache = new Map();
    const svgPathCache = new Map();
    const SVG_NS = 'http://www.w3.org/2000/svg';

    function canUseFastVectorCanvas() {
      return meta && (!meta.assets || meta.assets.length === 0) && !debugBones && !compareMode;
    }
    function vfPath2D(d) {
      let p = path2dCache.get(d);
      if (!p) { p = new Path2D(d); path2dCache.set(d, p); }
      return p;
    }
    function vfRgba(c, mul = 1) {
      if (!c) return 'rgba(0,0,0,0)';
      return `rgba(${Math.round(c[0])},${Math.round(c[1])},${Math.round(c[2])},${(c[3] / 255) * mul})`;
    }
    function vfEase(e, u) {
      u = Math.max(0, Math.min(1, u));
      if (!e || e === 'linear') return u;
      if (e === 'step') return u < 1 ? 0 : 1;
      if (e === 'ease_in') return u * u * u;
      if (e === 'ease_out') return 1 - Math.pow(1 - u, 3);
      if (e === 'ease_in_out') return u < 0.5 ? 4 * u * u * u : 1 - Math.pow(-2 * u + 2, 3) / 2;
      return u;
    }
    function vfLerp(a, b, u) {
      if (Array.isArray(a)) return a.map((v, i) => v + (b[i] - v) * u);
      return a + (b - a) * u;
    }
    function vfKfT(k) { return Array.isArray(k) ? k[0] : k.time; }
    function vfKfV(k) { return Array.isArray(k) ? k[1] : k.value; }
    function vfKfE(k) { return Array.isArray(k) ? k[2] : k.easing; }
    function vfSample(anim, t, fb) {
      if (anim === undefined || anim === null) return fb;
      if (typeof anim === 'number' || Array.isArray(anim)) return anim;
      const kfs = anim.keyframes;
      if (!Array.isArray(kfs) || kfs.length === 0) return fb;
      if (t <= vfKfT(kfs[0])) return vfKfV(kfs[0]);
      const last = kfs[kfs.length - 1];
      if (t >= vfKfT(last)) return vfKfV(last);
      for (let i = 0; i < kfs.length - 1; i++) {
        const k0 = kfs[i], k1 = kfs[i + 1];
        const t0 = vfKfT(k0), t1 = vfKfT(k1);
        if (t >= t0 && t <= t1) {
          const u = vfEase(vfKfE(k0), (t - t0) / Math.max(1e-6, t1 - t0));
          return vfLerp(vfKfV(k0), vfKfV(k1), u);
        }
      }
      return vfKfV(last);
    }
    function vfTransform(tf, t) {
      const d = tf || {};
      return {
        position: vfSample(d.position, t, [0, 0]),
        scale: vfSample(d.scale, t, [1, 1]),
        rotation: vfSample(d.rotation, t, 0),
        rotation_x: vfSample(d.rotation_x, t, 0),
        rotation_y: vfSample(d.rotation_y, t, 0),
        opacity: vfSample(d.opacity, t, 1),
        z: vfSample(d.z, t, 0),
      };
    }
    function vfBlend(m) {
      if (m === 'add') return 'lighter';
      if (m === 'screen') return 'screen';
      if (m === 'multiply') return 'multiply';
      if (m === 'overlay') return 'overlay';
      return 'source-over';
    }
    function vfApply25D(ctx, tf, cam, screenSpace) {
      const W = meta.canvas.width, H = meta.canvas.height;
      const cx = W * 0.5, cy = H * 0.5;
      if (!screenSpace && cam) {
        const persp = cam.perspective > 10 ? cam.perspective : 0;
        const zRel = (tf.z || 0) - (cam.z || 0);
        const pScale = persp > 0 ? Math.max(0.12, persp / Math.max(80, persp - zRel)) : 1.0;
        ctx.translate(cx, cy);
        ctx.scale(cam.zoom * pScale, cam.zoom * pScale);
        if (cam.roll) ctx.rotate(-cam.roll * Math.PI / 180);
        ctx.translate(-cx - cam.position[0], -cy - cam.position[1]);
      }
      ctx.translate(tf.position[0], tf.position[1]);
      if (tf.rotation) ctx.rotate(tf.rotation * Math.PI / 180);
      const rx = Math.cos((tf.rotation_x || 0) * Math.PI / 180);
      const ry = Math.cos((tf.rotation_y || 0) * Math.PI / 180);
      ctx.scale(tf.scale[0] * ry, tf.scale[1] * rx);
    }
    function vfFilters(ctx, filters, t) {
      if (!filters || !filters.length) return;
      for (const fl of filters) {
        if (fl.kind === 'drop_shadow') {
          ctx.shadowOffsetX = fl.offset[0]; ctx.shadowOffsetY = fl.offset[1];
          ctx.shadowBlur = fl.blur; ctx.shadowColor = vfRgba(vfSample(fl.color, t, [0,0,0,180]), 1);
        } else if (fl.kind === 'glow') {
          ctx.shadowOffsetX = 0; ctx.shadowOffsetY = 0;
          ctx.shadowBlur = fl.blur * 1.25; ctx.shadowColor = vfRgba(vfSample(fl.color, t, [255,255,255,180]), Math.min(1, fl.strength || 1));
        } else if (fl.kind === 'blur' && fl.radius > 0.5) {
          ctx.filter = `blur(${fl.radius.toFixed(1)}px)`;
        }
      }
    }
    function vfFollowPath(fp, t) {
      if (!fp || !fp.d) return null;
      let el = svgPathCache.get(fp.d);
      if (!el) {
        el = document.createElementNS(SVG_NS, 'path');
        el.setAttribute('d', fp.d);
        svgPathCache.set(fp.d, el);
      }
      const total = el.getTotalLength();
      if (!total || !isFinite(total)) return null;
      const len = Math.max(0, Math.min(1, vfSample(fp.progress, t, 0))) * total;
      const pt = el.getPointAtLength(len);
      let angle = 0;
      if (fp.orient_to_path) {
        const p0 = el.getPointAtLength(Math.max(0, len - 1));
        const p1 = el.getPointAtLength(Math.min(total, len + 1));
        angle = Math.atan2(p1.y - p0.y, p1.x - p0.x) * 180 / Math.PI;
      }
      return { x: pt.x, y: pt.y, angle };
    }
    function vfDrawShape(ctx, vs, t, ovColor) {
      let d = vs.d;
      if ((!d || !d.length) && Array.isArray(vs.path_keyframes) && vs.path_keyframes.length) {
        let chosen = vs.path_keyframes[0].d;
        for (const pk of vs.path_keyframes) { if (t >= pk.time) chosen = pk.d; }
        d = chosen;
      }
      if (!d) return;
      const p2d = vfPath2D(d);
      if (vs.fill || ovColor) {
        if (ovColor) {
          ctx.fillStyle = vfRgba(ovColor, 1);
        } else if (vs.fill.kind === 'solid') {
          ctx.fillStyle = vfRgba(vfSample(vs.fill.color, t, [255,255,255,255]), 1);
        } else if (vs.fill.kind === 'linear_gradient') {
          const g = ctx.createLinearGradient(vs.fill.start[0], vs.fill.start[1], vs.fill.end[0], vs.fill.end[1]);
          if (vs.fill.stops && vs.fill.stops.length >= 2) {
            for (const s of vs.fill.stops) g.addColorStop(s.offset, vfRgba(vfSample(s.color, t, [255,255,255,255]), 1));
          } else {
            g.addColorStop(0, vfRgba(vfSample(vs.fill.color_start, t, [255,255,255,255]), 1));
            g.addColorStop(1, vfRgba(vfSample(vs.fill.color_end, t, [0,0,0,255]), 1));
          }
          ctx.fillStyle = g;
        } else if (vs.fill.kind === 'radial_gradient') {
          const g = ctx.createRadialGradient(vs.fill.center[0], vs.fill.center[1], 0, vs.fill.center[0], vs.fill.center[1], Math.max(1, vs.fill.radius));
          if (vs.fill.stops && vs.fill.stops.length >= 2) {
            for (const s of vs.fill.stops) g.addColorStop(s.offset, vfRgba(vfSample(s.color, t, [255,255,255,255]), 1));
          } else {
            g.addColorStop(0, vfRgba(vfSample(vs.fill.color_inner, t, [255,255,255,255]), 1));
            g.addColorStop(1, vfRgba(vfSample(vs.fill.color_outer, t, [0,0,0,255]), 1));
          }
          ctx.fillStyle = g;
        }
        const rule = ((d.match(/[Mm]/g) || []).length > 1) ? 'evenodd' : 'nonzero';
        ctx.fill(p2d, rule);
      }
      if (vs.stroke) {
        const w = vfSample(vs.stroke.width, t, 1);
        if (w > 0.05) {
          ctx.strokeStyle = vfRgba(vfSample(vs.stroke.color, t, [255,255,255,255]), 1);
          ctx.lineWidth = w; ctx.lineCap = 'round'; ctx.lineJoin = 'round';
          ctx.stroke(p2d);
        }
      }
    }
    function vfResolveTf(layer, localT, byId, cache) {
      if (cache.has(layer.id)) return cache.get(layer.id);
      const tf = vfTransform(layer.transform, localT);
      if (layer.follow_path) {
        const fp = vfFollowPath(layer.follow_path, localT);
        if (fp) {
          tf.position = [fp.x, fp.y];
          if (layer.follow_path.orient_to_path) tf.rotation += fp.angle;
        }
      }
      if (layer.parent && byId.has(layer.parent)) {
        const p = vfResolveTf(byId.get(layer.parent), localT, byId, cache);
        const rad = (p.rotation || 0) * Math.PI / 180;
        const c = Math.cos(rad), s = Math.sin(rad);
        const sx = tf.position[0] * p.scale[0], sy = tf.position[1] * p.scale[1];
        tf.position = [p.position[0] + sx * c - sy * s, p.position[1] + sx * s + sy * c];
        tf.scale = [tf.scale[0] * p.scale[0], tf.scale[1] * p.scale[1]];
        tf.rotation += p.rotation;
        tf.opacity *= p.opacity;
        tf.z += p.z;
      }
      cache.set(layer.id, tf);
      return tf;
    }
    function vfDrawSymbol(ctx, inst, localT, depth) {
      if (depth > 4) return;
      const sym = symMap.get(inst.symbol);
      if (!sym) return;
      const dur = Math.max(0.05, sym.duration || 1.0);
      let st = localT * (inst.speed ?? 1.0) + (inst.time_offset || 0);
      if (inst.play_mode === 'single_frame' && inst.frame_time != null) st = inst.frame_time;
      else if (inst.play_mode === 'play_once') st = Math.max(0, Math.min(dur, st));
      else st = ((st % dur) + dur) % dur;

      const ov = inst.color_overrides || {};
      const items = [];
      let seq = 0;
      if (Array.isArray(sym.parts)) {
        for (const part of sym.parts) items.push({ kind: 'part', part, z: 0, seq: seq++ });
      }
      if (Array.isArray(sym.layers) && sym.layers.length) {
        const sById = new Map(sym.layers.map(l => [l.id, l]));
        const sCache = new Map();
        for (const l of sym.layers) {
          if (l.is_mask) continue;
          if (l.visibility && (st < l.visibility.from || st > l.visibility.to)) continue;
          const tf = vfResolveTf(l, st, sById, sCache);
          if (tf.opacity <= 0.002) continue;
          items.push({ kind: 'layer', l, tf, z: tf.z || 0, seq: seq++ });
        }
      }
      items.sort((a, b) => (a.z - b.z) || (a.seq - b.seq));
      for (const it of items) {
        if (it.kind === 'part') {
          ctx.save();
          if (it.part.offset) ctx.translate(it.part.offset[0], it.part.offset[1]);
          vfDrawShape(ctx, it.part.shape, st, ov[it.part.id]);
          ctx.restore();
        } else {
          const l = it.l, tf = it.tf;
          ctx.save();
          ctx.globalAlpha *= Math.max(0, Math.min(1, tf.opacity));
          if (l.blend_mode && l.blend_mode !== 'normal') ctx.globalCompositeOperation = vfBlend(l.blend_mode);
          ctx.translate(tf.position[0], tf.position[1]);
          if (tf.rotation) ctx.rotate(tf.rotation * Math.PI / 180);
          ctx.scale(tf.scale[0], tf.scale[1]);
          vfFilters(ctx, l.filters, st);
          if (l.vector_shape) vfDrawShape(ctx, l.vector_shape, st, ov[l.id]);
          if (l.symbol_instance) vfDrawSymbol(ctx, l.symbol_instance, st, depth + 1);
          ctx.restore();
        }
      }
    }
    function vfDrawParticles(ctx, l, localT) {
      const em = l.particles;
      if (!em || em.rate <= 0 || em.lifetime <= 0) return;
      const total = Math.min(64, Math.max(1, Math.floor(em.rate * em.lifetime)));
      const seed = em.seed || 1;
      for (let i = 0; i < total; i++) {
        const h1 = Math.sin(seed * 12.9898 + i * 78.233) * 43758.5453;
        const h2 = Math.sin(seed * 39.346 + i * 11.135) * 24634.6345;
        const h3 = Math.sin(seed * 93.989 + i * 67.345) * 19283.4821;
        const r1 = h1 - Math.floor(h1), r2 = h2 - Math.floor(h2), r3 = h3 - Math.floor(h3);
        const age = ((localT + r1 * em.lifetime) % em.lifetime);
        const lifeU = age / em.lifetime;
        const px = (r2 - 0.5) * (em.spread?.[0] || 0) + ((em.velocity?.[0] || 0) + (r3 - 0.5) * (em.velocity_jitter?.[0] || 0)) * age + 0.5 * (em.gravity?.[0] || 0) * age * age;
        const py = (r3 - 0.5) * (em.spread?.[1] || 0) + ((em.velocity?.[1] || 0) + (r2 - 0.5) * (em.velocity_jitter?.[1] || 0)) * age + 0.5 * (em.gravity?.[1] || 0) * age * age;
        const sc = (em.scale_range?.[0] || 0.5) + r1 * ((em.scale_range?.[1] || 1.0) - (em.scale_range?.[0] || 0.5));
        const fade = Math.sin(lifeU * Math.PI);
        if (fade <= 0.02) continue;
        ctx.save();
        ctx.globalAlpha *= fade;
        ctx.translate(px, py);
        ctx.scale(sc, sc);
        if (l.vector_shape) vfDrawShape(ctx, l.vector_shape, localT, null);
        ctx.restore();
      }
    }
    function vfWrapLines(ctx, text, maxW) {
      if (!maxW || maxW <= 0) return text.split('\n');
      const out = [];
      for (const para of text.split('\n')) {
        let line = '';
        for (const ch of para) {
          const test = line + ch;
          if (line.length > 0 && ctx.measureText(test).width > maxW) { out.push(line); line = ch; }
          else line = test;
        }
        if (line.length > 0 || para.length === 0) out.push(line);
      }
      return out;
    }
    function drawFastVectorFrame(t) {
      if (!meta || !meta.shots || !meta.shots.length) return;
      const W = meta.canvas.width, H = meta.canvas.height;
      if (stageCanvas.width !== W || stageCanvas.height !== H) {
        stageCanvas.width = W; stageCanvas.height = H;
      }
      let shot = meta.shots[meta.shots.length - 1];
      for (const s of meta.shots) {
        if (t >= s.start && t <= s.start + s.duration) { shot = s; break; }
      }
      const localT = Math.max(0, Math.min(shot.duration, t - shot.start));
      const bg = shot.background || meta.canvas.background || [12, 14, 24, 255];
      const camRaw = shot.camera || {};
      const cam = {
        position: vfSample(camRaw.position, localT, [0, 0]),
        zoom: vfSample(camRaw.zoom, localT, 1),
        roll: vfSample(camRaw.roll, localT, 0),
        z: vfSample(camRaw.z, localT, 0),
        perspective: camRaw.perspective || 0,
      };
      let shotFade = 1.0, activeTr = null;
      if (shot.transition_in && shot.transition_in.duration > 0 && localT < shot.transition_in.duration) {
        const p = Math.max(0, Math.min(1, localT / shot.transition_in.duration));
        if (shot.transition_in.kind === 'fade') shotFade *= p;
        else activeTr = { kind: shot.transition_in.kind, progress: p };
      }
      if (shot.transition_out && shot.transition_out.duration > 0 && localT > shot.duration - shot.transition_out.duration) {
        const p = Math.max(0, Math.min(1, (shot.duration - localT) / shot.transition_out.duration));
        if (shot.transition_out.kind === 'fade') shotFade *= p;
        else activeTr = { kind: shot.transition_out.kind, progress: p };
      }

      const ctx = sctx;
      ctx.save();
      ctx.globalCompositeOperation = 'source-over';
      ctx.globalAlpha = 1;
      ctx.fillStyle = vfRgba(bg, 1);
      ctx.fillRect(0, 0, W, H);

      const byId = new Map(shot.layers.map(l => [l.id, l]));
      const tfCache = new Map();
      const visible = [];
      for (let idx = 0; idx < shot.layers.length; idx++) {
        const l = shot.layers[idx];
        if (l.is_mask) continue;
        if (l.visibility && (localT < l.visibility.from || localT > l.visibility.to)) continue;
        const tf = vfResolveTf(l, localT, byId, tfCache);
        if (tf.opacity * shotFade <= 0.002) continue;
        visible.push({ l, tf, idx });
      }
      visible.sort((a, b) => (a.l.screen_space === b.l.screen_space) ? ((a.tf.z - b.tf.z) || (a.idx - b.idx)) : (a.l.screen_space ? 1 : -1));

      for (const { l, tf } of visible) {
        ctx.save();
        ctx.globalAlpha = Math.max(0, Math.min(1, tf.opacity * shotFade));
        ctx.globalCompositeOperation = vfBlend(l.blend_mode);
        if (l.masked_by && byId.has(l.masked_by)) {
          const ml = byId.get(l.masked_by);
          if (ml && ml.vector_shape && ml.vector_shape.d) {
            const mtf = vfResolveTf(ml, localT, byId, tfCache);
            vfApply25D(ctx, mtf, cam, ml.screen_space);
            ctx.clip(vfPath2D(ml.vector_shape.d), 'evenodd');
            ctx.setTransform(1, 0, 0, 1, 0, 0);
          }
        }
        vfApply25D(ctx, tf, cam, l.screen_space);
        if (l.clip_mask_d) ctx.clip(vfPath2D(l.clip_mask_d), 'evenodd');
        vfFilters(ctx, l.filters, localT);

        if (l.particles) {
          vfDrawParticles(ctx, l, localT);
        } else if (l.vector_shape) {
          vfDrawShape(ctx, l.vector_shape, localT, null);
        } else if (l.symbol_instance) {
          vfDrawSymbol(ctx, l.symbol_instance, localT, 0);
        } else if (l.text) {
          const tx = l.text;
          ctx.font = `${tx.font_size}px ${tx.font_family || '"Microsoft YaHei", system-ui, sans-serif'}`;
          ctx.textAlign = tx.align === 'center' ? 'center' : (tx.align === 'right' ? 'right' : 'left');
          ctx.textBaseline = l.anchor === 'center' ? 'middle' : 'top';
          const lines = vfWrapLines(ctx, tx.content || '', tx.max_width || 0);
          const lh = tx.font_size * (tx.line_height || 1.3);
          const startY = l.anchor === 'center' ? -((lines.length - 1) * lh) * 0.5 : 0;
          lines.forEach((line, li) => {
            const y = startY + li * lh;
            if (tx.stroke_color && tx.stroke_width > 0.1) {
              ctx.strokeStyle = vfRgba(tx.stroke_color, 1);
              ctx.lineWidth = tx.stroke_width; ctx.lineJoin = 'round';
              ctx.strokeText(line, 0, y);
            }
            ctx.fillStyle = vfRgba(tx.color, 1);
            ctx.fillText(line, 0, y);
          });
        }
        ctx.restore();
      }
      if (shot.post_process && shot.post_process.vignette > 0.01) {
        const vg = ctx.createRadialGradient(W*0.5, H*0.5, Math.min(W,H)*0.28, W*0.5, H*0.5, Math.hypot(W,H)*0.56);
        vg.addColorStop(0, 'rgba(0,0,0,0)');
        vg.addColorStop(1, `rgba(0,0,0,${Math.min(0.85, shot.post_process.vignette * 1.15)})`);
        ctx.fillStyle = vg; ctx.fillRect(0, 0, W, H);
      }
      if (activeTr && activeTr.progress < 0.999) {
        const p = activeTr.progress;
        if (activeTr.kind === 'flash_cut') {
          ctx.fillStyle = `rgba(255,255,255,${1 - p})`; ctx.fillRect(0, 0, W, H);
        } else if (activeTr.kind === 'iris_circle') {
          const maxR = Math.hypot(W*0.5, H*0.5) + 4;
          ctx.fillStyle = '#06080e'; ctx.beginPath(); ctx.rect(0, 0, W, H);
          ctx.arc(W*0.5, H*0.5, maxR * p, 0, Math.PI * 2, true); ctx.fill('evenodd');
        } else if (activeTr.kind === 'wipe_left') {
          ctx.fillStyle = '#06080e'; ctx.fillRect(W * p, 0, W * (1 - p), H);
        } else if (activeTr.kind === 'wipe_right') {
          ctx.fillStyle = '#06080e'; ctx.fillRect(0, 0, W * (1 - p), H);
        }
      }
      ctx.restore();
      activeShotName.textContent = shot.id;
    }

    async function renderAt(t) {
      playhead.style.left = `${(t / meta.duration) * 100}%`;
      timeLabel.textContent = `${t.toFixed(2)}s / ${meta.duration.toFixed(2)}s`;
      if (canUseFastVectorCanvas()) {
        stageCanvas.style.display = 'block';
        stage.style.display = 'none';
        drawFastVectorFrame(t);
        if (!playing && !inFlight) {
          inFlight = true;
          fetch(`/api/evaluate?t=${t.toFixed(3)}`)
            .then(r => r.json())
            .then(updateInspector)
            .catch(() => {})
            .finally(() => { inFlight = false; });
        }
        return;
      }
      stageCanvas.style.display = 'none';
      stage.style.display = 'block';
      if (inFlight) return;
      inFlight = true;
      try {
        const dbg = debugBones ? '&debug=1' : '';
        const pv = playing ? '&preview=1' : '';
        const reqs = [
          fetch(`/api/frame?t=${t.toFixed(3)}${dbg}${pv}`),
          playing ? Promise.resolve(null) : fetch(`/api/evaluate?t=${t.toFixed(3)}`)
        ];
        if (compareMode) reqs.push(fetch(`/api/frame?t=${t.toFixed(3)}&ver=prev${pv}`));
        const resps = await Promise.all(reqs);
        const blob = await resps[0].blob();
        const url = URL.createObjectURL(blob);
        if (stage.dataset.url) URL.revokeObjectURL(stage.dataset.url);
        stage.dataset.url = url;
        stage.src = url;
        if (resps[1]) updateInspector(await resps[1].json());
        if (compareMode && resps[2] && resps[2].ok) {
          const pblob = await resps[2].blob();
          const purl = URL.createObjectURL(pblob);
          if (stagePrev.dataset.url) URL.revokeObjectURL(stagePrev.dataset.url);
          stagePrev.dataset.url = purl;
          stagePrev.src = purl;
        }
      } finally {
        inFlight = false;
      }
    }

    function scrubFromMouse(e) {
      const rect = timelineWrap.getBoundingClientRect();
      const ratio = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
      seekTo(ratio * meta.duration);
    }

    ruler.addEventListener('mousedown', (e) => { scrubbing = true; scrubFromMouse(e); });
    window.addEventListener('mousemove', (e) => { if (scrubbing) scrubFromMouse(e); });
    window.addEventListener('mouseup', () => { scrubbing = false; });

    function loop(now) {
      if (playing) {
        const dt = ((now - lastTick) / 1000) * speed;
        currentTime += dt;
        if (currentTime > meta.duration) {
          if (looping) currentTime = 0;
          else { currentTime = meta.duration; playing = false; playBtn.textContent = '播放'; }
        }
        renderAt(currentTime);
      }
      lastTick = now;
      requestAnimationFrame(loop);
    }

    assetSearch.oninput = (e) => renderAssets(e.target.value);
    playBtn.onclick = () => {
      playing = !playing;
      playBtn.textContent = playing ? '暂停' : '播放';
      lastTick = performance.now();
      syncAudio(playing, currentTime);
    };
    startBtn.onclick = () => seekTo(0);
    endBtn.onclick = () => seekTo(meta.duration);
    prevBtn.onclick = () => seekTo(currentTime - 0.1);
    nextBtn.onclick = () => seekTo(currentTime + 0.1);
    loopBtn.onclick = () => { looping = !looping; loopBtn.classList.toggle('active', looping); };
    speedBtn.onclick = () => { speed = speed === 1.0 ? 2.0 : speed === 2.0 ? 0.5 : 1.0; speedBtn.textContent = `${speed.toFixed(1)}x`; };
    exportFrameBtn.onclick = () => {
      const a = document.createElement('a');
      a.href = `/api/frame?t=${currentTime.toFixed(3)}`;
      a.download = `${meta.project}_${currentTime.toFixed(2)}s.png`;
      a.click();
    };
    const exportFilmBtn = document.getElementById('exportFilmBtn');
    const exportModal = document.getElementById('exportModal');
    const exportModalClose = document.getElementById('exportModalClose');
    const expCancelBtn = document.getElementById('expCancelBtn');
    const expStartBtn = document.getElementById('expStartBtn');
    const expFormat = document.getElementById('expFormat');
    const expRes = document.getElementById('expRes');
    const expFps = document.getElementById('expFps');
    const expBitrate = document.getElementById('expBitrate');
    const expAudio = document.getElementById('expAudio');
    const expVideoOpts = document.getElementById('expVideoOpts');
    const expProgress = document.getElementById('expProgress');
    const expProgressText = document.getElementById('expProgressText');
    const expProgressPct = document.getElementById('expProgressPct');
    const expBarFill = document.getElementById('expBarFill');
    const expHint = document.getElementById('expHint');
    let serverHasFfmpeg = false;
    let exportAbort = false;
    let exportingNow = false;

    async function refreshCapabilities() {
      try {
        const res = await fetch('/api/capabilities');
        const cap = await res.json();
        serverHasFfmpeg = !!cap.ffmpeg;
      } catch (_) {}
    }

    function updateExportModalFields() {
      const fmt = expFormat.value;
      const isVideo = (fmt === 'mp4' || fmt === 'webm');
      expVideoOpts.style.display = isVideo ? 'grid' : 'none';
      if (fmt === 'gif') { expFps.value = '12'; expHint.textContent = '适合动图分享，建议 12 fps'; }
      else if (fmt === 'html') expHint.textContent = '单文件 60fps 矢量网页，体积小、打开即播';
      else if (fmt === 'mp4') expHint.textContent = '通用高清视频格式，支持音画同步导出';
      else if (fmt === 'webm') expHint.textContent = '轻量化网页视频格式';
      else if (fmt === 'lottie') expHint.textContent = '标准 Lottie 矢量动效文件';
    }
    expFormat.onchange = updateExportModalFields;

    exportFilmBtn.onclick = async () => {
      exportAbort = false;
      expProgress.classList.remove('show');
      exportModal.classList.add('open');
      await refreshCapabilities();
      updateExportModalFields();
    };
    function closeExportModal() {
      if (exportingNow) {
        exportAbort = true;
        fetch('/api/export_cancel', { method: 'POST' }).catch(() => {});
        return;
      }
      exportModal.classList.remove('open');
    }
    exportModalClose.onclick = closeExportModal;
    expCancelBtn.onclick = closeExportModal;
    exportModal.onclick = (e) => { if (e.target === exportModal && !exportingNow) exportModal.classList.remove('open'); };

    function setExpProgress(pct, msg) {
      expProgress.classList.add('show');
      const clamped = Math.max(0, Math.min(100, Math.round(pct)));
      expBarFill.style.width = `${clamped}%`;
      expProgressPct.textContent = `${clamped}%`;
      expProgressText.textContent = msg;
    }

    function downloadBlob(blob, filename) {
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = filename;
      a.click();
      setTimeout(() => URL.revokeObjectURL(url), 4000);
    }

    function concatU8(arrs) {
      let total = 0;
      for (const a of arrs) total += a.byteLength;
      const out = new Uint8Array(total);
      let off = 0;
      for (const a of arrs) { out.set(a, off); off += a.byteLength; }
      return out;
    }
    function u32be(v) { const b = new Uint8Array(4); new DataView(b.buffer).setUint32(0, v >>> 0, false); return b; }
    function u16be(v) { const b = new Uint8Array(2); new DataView(b.buffer).setUint16(0, v & 0xffff, false); return b; }
    function strBytes(s) { return new Uint8Array([...s].map(c => c.charCodeAt(0))); }
    function mp4Box(type, ...parts) {
      const body = concatU8(parts);
      return concatU8([u32be(8 + body.byteLength), strBytes(type), body]);
    }
    function mp4FullBox(type, ver, flags, ...parts) {
      const vf = new Uint8Array([ver & 0xff, (flags >> 16) & 0xff, (flags >> 8) & 0xff, flags & 0xff]);
      return mp4Box(type, vf, ...parts);
    }
    function buildEsdsBox(asc) {
      const decSpecific = concatU8([new Uint8Array([0x05, asc.byteLength]), asc]);
      const decConfig = concatU8([
        new Uint8Array([0x04, 13 + decSpecific.byteLength, 0x40, 0x15, 0, 0, 0]),
        u32be(192000), u32be(128000), decSpecific
      ]);
      const slConfig = new Uint8Array([0x06, 0x01, 0x02]);
      const esDesc = concatU8([new Uint8Array([0x03, 3 + decConfig.byteLength + slConfig.byteLength, 0, 2, 0]), decConfig, slConfig]);
      return mp4FullBox('esds', 0, 0, esDesc);
    }
    function muxMp4(width, height, fps, vSamples, avcC, aSamples, aSampleRate, aChannels, aAsc) {
      const vTimescale = 90000;
      const mvhdScale = 1000;
      const frameDur = Math.round(vTimescale / fps);
      const totalVUnits = vSamples.reduce((s, x) => s + (x.dur || frameDur), 0);
      const durMs = Math.max(1, Math.round((totalVUnits / vTimescale) * mvhdScale));

      const ftyp = mp4Box('ftyp', strBytes('isom'), u32be(512), strBytes('isomiso2avc1mp41'));
      const vData = concatU8(vSamples.map(s => s.data));
      const hasAudio = aSamples && aSamples.length > 0 && aAsc && aAsc.byteLength > 0;
      const aData = hasAudio ? concatU8(aSamples.map(s => s.data)) : new Uint8Array(0);
      const mdat = mp4Box('mdat', vData, aData);
      const vOffset = ftyp.byteLength + 8;
      const aOffset = vOffset + vData.byteLength;

      const identityMatrix = concatU8([
        u32be(0x00010000), u32be(0), u32be(0),
        u32be(0), u32be(0x00010000), u32be(0),
        u32be(0), u32be(0), u32be(0x40000000)
      ]);
      const mvhd = mp4FullBox('mvhd', 0, 0,
        u32be(0), u32be(0), u32be(mvhdScale), u32be(durMs),
        u32be(0x00010000), u16be(0x0100), new Uint8Array(10),
        identityMatrix, new Uint8Array(24), u32be(hasAudio ? 3 : 2)
      );

      // Video track
      const vTkhd = mp4FullBox('tkhd', 0, 3,
        u32be(0), u32be(0), u32be(1), u32be(0), u32be(durMs),
        new Uint8Array(8), u16be(0), u16be(0), u16be(0), u16be(0),
        identityMatrix, u32be(width << 16), u32be(height << 16)
      );
      const vMdhd = mp4FullBox('mdhd', 0, 0,
        u32be(0), u32be(0), u32be(vTimescale), u32be(totalVUnits), u16be(0x55c4), u16be(0)
      );
      const vHdlr = mp4FullBox('hdlr', 0, 0, u32be(0), strBytes('vide'), new Uint8Array(12), strBytes('VideoHandler\0'));
      const vmhd = mp4FullBox('vmhd', 0, 1, new Uint8Array(8));
      const dinf = mp4Box('dinf', mp4FullBox('dref', 0, 0, u32be(1), mp4FullBox('url ', 0, 1)));
      const avc1 = mp4Box('avc1',
        new Uint8Array(6), u16be(1), new Uint8Array(16), u16be(width), u16be(height),
        u32be(0x00480000), u32be(0x00480000), u32be(0), u16be(1),
        new Uint8Array(32), u16be(0x0018), u16be(0xffff),
        mp4Box('avcC', avcC)
      );
      const vStsd = mp4FullBox('stsd', 0, 0, u32be(1), avc1);
      const vSttsParts = [u32be(vSamples.length)];
      const vStszParts = [u32be(0), u32be(vSamples.length)];
      const keyIdxs = [];
      vSamples.forEach((s, idx) => {
        vSttsParts.push(u32be(1), u32be(s.dur || frameDur));
        vStszParts.push(u32be(s.data.byteLength));
        if (s.key) keyIdxs.push(idx + 1);
      });
      const vStts = mp4FullBox('stts', 0, 0, ...vSttsParts);
      const vStss = mp4FullBox('stss', 0, 0, u32be(keyIdxs.length), ...keyIdxs.map(u32be));
      const vStsc = mp4FullBox('stsc', 0, 0, u32be(1), u32be(1), u32be(vSamples.length), u32be(1));
      const vStsz = mp4FullBox('stsz', 0, 0, ...vStszParts);
      const vStco = mp4FullBox('stco', 0, 0, u32be(1), u32be(vOffset));
      const vTrak = mp4Box('trak', vTkhd, mp4Box('mdia', vMdhd, vHdlr, mp4Box('minf', vmhd, dinf, mp4Box('stbl', vStsd, vStts, vStss, vStsc, vStsz, vStco))));

      const moovParts = [mvhd, vTrak];
      if (hasAudio) {
        const totalAUnits = aSamples.reduce((s, x) => s + x.dur, 0);
        const aDurMs = Math.max(1, Math.round((totalAUnits / aSampleRate) * mvhdScale));
        const aTkhd = mp4FullBox('tkhd', 0, 3,
          u32be(0), u32be(0), u32be(2), u32be(0), u32be(aDurMs),
          new Uint8Array(8), u16be(0), u16be(0), u16be(0x0100), u16be(0),
          identityMatrix, u32be(0), u32be(0)
        );
        const aMdhd = mp4FullBox('mdhd', 0, 0,
          u32be(0), u32be(0), u32be(aSampleRate), u32be(totalAUnits), u16be(0x55c4), u16be(0)
        );
        const aHdlr = mp4FullBox('hdlr', 0, 0, u32be(0), strBytes('soun'), new Uint8Array(12), strBytes('SoundHandler\0'));
        const smhd = mp4FullBox('smhd', 0, 0, new Uint8Array(4));
        const mp4a = mp4Box('mp4a',
          new Uint8Array(6), u16be(1), new Uint8Array(8),
          u16be(aChannels), u16be(16), u16be(0), u16be(0), u32be(aSampleRate << 16),
          buildEsdsBox(aAsc)
        );
        const aStsd = mp4FullBox('stsd', 0, 0, u32be(1), mp4a);
        const aSttsParts = [u32be(aSamples.length)];
        const aStszParts = [u32be(0), u32be(aSamples.length)];
        for (const s of aSamples) {
          aSttsParts.push(u32be(1), u32be(s.dur));
          aStszParts.push(u32be(s.data.byteLength));
        }
        const aStts = mp4FullBox('stts', 0, 0, ...aSttsParts);
        const aStsc = mp4FullBox('stsc', 0, 0, u32be(1), u32be(1), u32be(aSamples.length), u32be(1));
        const aStsz = mp4FullBox('stsz', 0, 0, ...aStszParts);
        const aStco = mp4FullBox('stco', 0, 0, u32be(1), u32be(aOffset));
        const aTrak = mp4Box('trak', aTkhd, mp4Box('mdia', aMdhd, aHdlr, mp4Box('minf', smhd, dinf, mp4Box('stbl', aStsd, aStts, aStsc, aStsz, aStco))));
        moovParts.push(aTrak);
      }

      const moov = mp4Box('moov', ...moovParts);
      return new Blob([ftyp, mdat, moov], { type: 'video/mp4' });
    }

    async function exportMp4WebCodecs(rawW, rawH, fps, bitrate, withAudio) {
      const width = rawW & ~1;
      const height = rawH & ~1;
      const codecs = ['avc1.640028', 'avc1.4d0028', 'avc1.420028', 'avc1.42001f'];
      let chosen = null;
      for (const codec of codecs) {
        const cfg = { codec, width, height, bitrate, framerate: fps, avc: { format: 'avc' } };
        const sup = await VideoEncoder.isConfigSupported(cfg).catch(() => null);
        if (sup && sup.supported) { chosen = cfg; break; }
      }
      if (!chosen) return false;

      const vSamples = [];
      let avcC = null;
      const frameDurUs = Math.round(1000000 / fps);
      const frameDur90k = Math.round(90000 / fps);
      const venc = new VideoEncoder({
        output: (chunk, metaInfo) => {
          if (!avcC && metaInfo && metaInfo.decoderConfig && metaInfo.decoderConfig.description) {
            const desc = metaInfo.decoderConfig.description;
            avcC = desc instanceof Uint8Array ? desc.slice() : new Uint8Array(desc);
          }
          const data = new Uint8Array(chunk.byteLength);
          chunk.copyTo(data);
          vSamples.push({ data, key: chunk.type === 'key', dur: frameDur90k });
        },
        error: (e) => { throw e; }
      });
      venc.configure(chosen);

      const off = document.createElement('canvas');
      off.width = width;
      off.height = height;
      const octx = off.getContext('2d');
      const totalFrames = Math.max(1, Math.round(meta.duration * fps));
      for (let i = 0; i < totalFrames; i++) {
        if (exportAbort) { venc.close(); throw new Error('已取消导出'); }
        const t = Math.min(meta.duration, i / fps);
        const r = await fetch(`/api/frame?t=${t.toFixed(3)}`);
        if (!r.ok) throw new Error('渲染帧失败');
        const bmp = await createImageBitmap(await r.blob());
        octx.clearRect(0, 0, width, height);
        octx.drawImage(bmp, 0, 0, width, height);
        bmp.close();
        const vf = new VideoFrame(off, { timestamp: i * frameDurUs, duration: frameDurUs });
        venc.encode(vf, { keyFrame: i % Math.max(12, Math.round(fps * 2)) === 0 });
        vf.close();
        while (venc.encodeQueueSize > 6) await new Promise(res => setTimeout(res, 8));
        setExpProgress(((i + 1) / totalFrames) * 86, `正在渲染并编码第 ${i + 1} / ${totalFrames} 帧...`);
        await new Promise(res => setTimeout(res, 0));
      }
      await venc.flush();
      venc.close();
      if (!avcC || vSamples.length === 0) throw new Error('WebCodecs 未生成有效 H.264 数据');

      // Optional hardware AAC audio encoding from master/bgm track
      const aSamples = [];
      let aSampleRate = 48000, aChannels = 2, aAsc = null;
      if (withAudio && typeof AudioEncoder !== 'undefined' && Array.isArray(meta.audio) && meta.audio.length > 0) {
        try {
          setExpProgress(90, '正在编码 AAC 音轨并混入 MP4...');
          const tr = meta.audio.find(x => x.kind === 'master') || meta.audio[0];
          const aRes = await fetch(`/api/audio?id=${encodeURIComponent(tr.id)}`);
          if (aRes.ok) {
            const actx = new (window.AudioContext || window.webkitAudioContext)();
            const abuf = await actx.decodeAudioData(await aRes.arrayBuffer());
            aSampleRate = abuf.sampleRate;
            aChannels = Math.min(2, abuf.numberOfChannels);
            const aCfg = { codec: 'mp4a.40.2', sampleRate: aSampleRate, numberOfChannels: aChannels, bitrate: 128000 };
            const aSup = await AudioEncoder.isConfigSupported(aCfg).catch(() => null);
            if (aSup && aSup.supported) {
              const aenc = new AudioEncoder({
                output: (chunk, metaInfo) => {
                  if (!aAsc && metaInfo && metaInfo.decoderConfig && metaInfo.decoderConfig.description) {
                    const desc = metaInfo.decoderConfig.description;
                    aAsc = desc instanceof Uint8Array ? desc.slice() : new Uint8Array(desc);
                  }
                  const data = new Uint8Array(chunk.byteLength);
                  chunk.copyTo(data);
                  aSamples.push({ data, dur: 1024 });
                },
                error: () => {}
              });
              aenc.configure(aCfg);
              const maxFrames = Math.min(abuf.length, Math.round(meta.duration * aSampleRate));
              const step = 1024;
              let chunkIdx = 0;
              for (let offF = 0; offF < maxFrames; offF += step) {
                if (exportAbort) { aenc.close(); actx.close(); throw new Error('已取消导出'); }
                const n = Math.min(step, maxFrames - offF);
                const planar = new Float32Array(n * aChannels);
                for (let ch = 0; ch < aChannels; ch++) {
                  planar.set(abuf.getChannelData(ch).subarray(offF, offF + n), ch * n);
                }
                const ad = new AudioData({
                  format: 'f32-planar',
                  sampleRate: aSampleRate,
                  numberOfFrames: n,
                  numberOfChannels: aChannels,
                  timestamp: Math.round((offF / aSampleRate) * 1000000),
                  data: planar
                });
                aenc.encode(ad);
                ad.close();
                if ((++chunkIdx) % 24 === 0) {
                  while (aenc.encodeQueueSize > 16) await new Promise(r => setTimeout(r, 4));
                  await new Promise(r => setTimeout(r, 0));
                }
              }
              await aenc.flush();
              aenc.close();
            }
            actx.close();
          }
        } catch (_) {}
      }

      setExpProgress(96, '正在封装标准 MP4 容器...');
      const blob = muxMp4(width, height, fps, vSamples, avcC, aSamples, aSampleRate, aChannels, aAsc);
      downloadBlob(blob, `${meta.project}.mp4`);
      return true;
    }

    async function exportVideoInBrowser(targetFmt, width, height, fps, bitrate) {
      const candidates = targetFmt === 'mp4'
        ? ['video/mp4;codecs=avc1.42E01E', 'video/mp4;codecs=avc1', 'video/mp4', 'video/webm;codecs=vp9', 'video/webm']
        : ['video/webm;codecs=vp9', 'video/webm;codecs=vp8', 'video/webm'];
      const mimeType = candidates.find(m => window.MediaRecorder && MediaRecorder.isTypeSupported(m));
      if (!mimeType) throw new Error('当前浏览器不支持原生 MediaRecorder 视频编码，请安装 FFmpeg 或导出 HTML5 矢量包');
      const actualExt = mimeType.startsWith('video/mp4') ? 'mp4' : 'webm';

      const off = document.createElement('canvas');
      off.width = width;
      off.height = height;
      const octx = off.getContext('2d');
      const stream = off.captureStream(fps);
      const chunks = [];
      const rec = new MediaRecorder(stream, { mimeType, videoBitsPerSecond: bitrate });
      rec.ondataavailable = (e) => { if (e.data && e.data.size > 0) chunks.push(e.data); };
      const donePromise = new Promise(resolve => { rec.onstop = () => resolve(new Blob(chunks, { type: mimeType })); });

      rec.start();
      const totalFrames = Math.max(1, Math.round(meta.duration * fps));
      const frameMs = Math.max(10, Math.round(1000 / fps));
      for (let i = 0; i < totalFrames; i++) {
        if (exportAbort) { rec.stop(); throw new Error('已取消导出'); }
        const t = Math.min(meta.duration, i / fps);
        const r = await fetch(`/api/frame?t=${t.toFixed(3)}`);
        if (!r.ok) throw new Error('渲染帧失败');
        const bmp = await createImageBitmap(await r.blob());
        octx.clearRect(0, 0, width, height);
        octx.drawImage(bmp, 0, 0, width, height);
        bmp.close();
        setExpProgress(((i + 1) / totalFrames) * 100, `浏览器原生编码第 ${i + 1} / ${totalFrames} 帧 (${actualExt.toUpperCase()})...`);
        await new Promise(res => setTimeout(res, frameMs));
      }
      rec.stop();
      const blob = await donePromise;
      downloadBlob(blob, `${meta.project}.${actualExt}`);
      if (targetFmt === 'mp4' && actualExt !== 'mp4') {
        expHint.textContent = '浏览器已自动降级封装为 WebM（如需标准 H.264 MP4 可安装 FFmpeg）';
      }
    }

    expStartBtn.onclick = async () => {
      const fmt = expFormat.value || 'html';
      const fps = parseInt(expFps.value, 10) || 24;
      const bitrate = parseInt(expBitrate.value, 10) || 4000000;
      const includeAudio = expAudio.checked ? '1' : '0';
      let reqW = meta.canvas.width, reqH = meta.canvas.height;
      let resParams = '';
      if (expRes.value && expRes.value !== 'orig') {
        const parts = expRes.value.split('x');
        reqW = parseInt(parts[0], 10) || reqW;
        reqH = parseInt(parts[1], 10) || reqH;
        resParams = `&w=${reqW}&h=${reqH}`;
      }

      playing = false;
      playBtn.textContent = '播放';
      syncAudio(false, currentTime);
      exportingNow = true;
      exportAbort = false;
      expStartBtn.disabled = true;
      expStartBtn.textContent = '导出中...';
      try {
        if (fmt === 'mp4' && !serverHasFfmpeg && typeof VideoEncoder !== 'undefined') {
          setExpProgress(2, '正在准备导出 MP4...');
          const ok = await exportMp4WebCodecs(reqW, reqH, fps, bitrate, expAudio.checked);
          if (ok) {
            setExpProgress(100, '导出完成，已开始下载！');
          } else {
            await exportVideoInBrowser(fmt, reqW, reqH, fps, bitrate);
            setExpProgress(100, '导出完成，已开始下载！');
          }
        } else if (fmt === 'webm' || (fmt === 'mp4' && !serverHasFfmpeg)) {
          setExpProgress(2, '正在准备导出视频...');
          await exportVideoInBrowser(fmt, reqW, reqH, fps, bitrate);
          setExpProgress(100, '导出完成，已开始下载！');
        } else {
          setExpProgress(2, `正在准备导出 ${fmt.toUpperCase()}...`);
          const startUrl = `/api/export_start?format=${encodeURIComponent(fmt)}&fps=${fps}&audio=${includeAudio}${resParams}`;
          const startRes = await fetch(startUrl, { method: 'POST' });
          if (!startRes.ok) throw new Error(await startRes.text());
          const startData = await startRes.json();
          if (!startData.ok) throw new Error(startData.error || '无法启动导出任务');
          while (true) {
            if (exportAbort) {
              await fetch('/api/export_cancel', { method: 'POST' }).catch(() => {});
              throw new Error('已取消导出');
            }
            await new Promise(res => setTimeout(res, 250));
            const stRes = await fetch('/api/export_status');
            if (!stRes.ok) throw new Error('读取导出进度失败');
            const st = await stRes.json();
            setExpProgress(st.progress || 0, st.message || '正在渲染...');
            if (st.state === 'done') {
              const dlRes = await fetch('/api/export_download');
              if (!dlRes.ok) throw new Error('下载导出文件失败');
              const blob = await dlRes.blob();
              downloadBlob(blob, st.filename || `${meta.project}.${fmt === 'lottie' ? 'lottie.json' : fmt}`);
              setExpProgress(100, '导出完成，已开始下载！');
              break;
            } else if (st.state === 'cancelled') {
              throw new Error('已取消导出');
            } else if (st.state === 'error') {
              throw new Error(st.message || '导出失败');
            }
          }
        }
      } catch (e) {
        if (e.message !== '已取消导出') alert('导出失败: ' + e.message);
        setExpProgress(0, e.message);
      } finally {
        exportingNow = false;
        expStartBtn.disabled = false;
        expStartBtn.textContent = '开始导出';
      }
    };
    window.addEventListener('keydown', (e) => {
      if (e.code === 'Escape') { assetModal.classList.remove('open'); if (!exportingNow) exportModal.classList.remove('open'); }
      if (document.activeElement === assetSearch) return;
      if (e.code === 'Space') { e.preventDefault(); playBtn.click(); }
      if (e.code === 'ArrowLeft') { e.preventDefault(); prevBtn.click(); }
      if (e.code === 'ArrowRight') { e.preventDefault(); nextBtn.click(); }
    });

    loadMeta();
    requestAnimationFrame(loop);
  </script>
</body>
</html>
"#;

pub fn serve_preview<R: VectorRenderer + ?Sized>(
    project: &Project,
    project_file: Option<&Path>,
    base_dir: &Path,
    renderer: &mut R,
    port: u16,
    override_size: Option<(u32, u32)>,
) -> Result<(), ViewerError> {
    let addr = format!("127.0.0.1:{port}");
    let listener = TcpListener::bind(&addr)?;
    println!("VectorFilm Studio preview listening at http://{addr}");
    println!("Press Ctrl+C to stop.");

    let mut live_project = project.clone();
    let mut active_file: Option<PathBuf> = project_file.map(|p| p.to_path_buf());
    let mut undo_stack: Vec<Project> = Vec::new();
    let mut revision: u64 = 1;
    let mut last_stamp = compute_watch_stamp(active_file.as_deref(), &live_project, base_dir);

    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let new_stamp = compute_watch_stamp(active_file.as_deref(), &live_project, base_dir);
                if new_stamp != last_stamp {
                    if let Some(pf) = active_file.as_deref() {
                        if let Ok(text) = fs::read_to_string(pf) {
                            if let Ok(parsed) = serde_json::from_str::<Project>(&text) {
                                if parsed.validate().is_ok() {
                                    live_project = parsed;
                                }
                            }
                        }
                    }
                    renderer.clear_cache();
                    revision = revision.wrapping_add(1);
                    last_stamp = compute_watch_stamp(active_file.as_deref(), &live_project, base_dir);
                }

                if let Err(err) = handle_client(
                    stream,
                    &mut live_project,
                    &mut active_file,
                    &mut undo_stack,
                    &mut revision,
                    base_dir,
                    renderer,
                    override_size,
                ) {
                    eprintln!("viewer request error: {err}");
                }
            }
            Err(err) => eprintln!("viewer accept error: {err}"),
        }
    }
    Ok(())
}

fn discover_projects(base_dir: &Path) -> Vec<serde_json::Value> {
    let Ok(entries) = fs::read_dir(base_dir) else {
        return Vec::new();
    };
    let mut list = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) == Some("json") {
            if let Ok(text) = fs::read_to_string(&p) {
                if let Ok(proj) = serde_json::from_str::<Project>(&text) {
                    if proj.validate().is_ok() {
                        if let Some(fname) = p.file_name().and_then(|n| n.to_str()) {
                            list.push((
                                fname.to_string(),
                                serde_json::json!({
                                    "file": fname,
                                    "name": proj.project,
                                    "shots": proj.shots.len(),
                                    "duration": proj.duration
                                }),
                            ));
                        }
                    }
                }
            }
        }
    }
    list.sort_by(|a, b| a.0.cmp(&b.0));
    list.into_iter().map(|(_, v)| v).collect()
}

fn file_mtime_nanos(path: &Path) -> u128 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

fn compute_watch_stamp(project_file: Option<&Path>, project: &Project, base_dir: &Path) -> u128 {
    let mut stamp = project_file.map(file_mtime_nanos).unwrap_or(0);
    for asset in &project.assets {
        stamp = stamp.wrapping_add(file_mtime_nanos(&base_dir.join(&asset.source)));
    }
    stamp
}

fn handle_client<R: VectorRenderer + ?Sized>(
    mut stream: TcpStream,
    project: &mut Project,
    active_file: &mut Option<PathBuf>,
    undo_stack: &mut Vec<Project>,
    revision: &mut u64,
    base_dir: &Path,
    renderer: &mut R,
    override_size: Option<(u32, u32)>,
) -> Result<(), ViewerError> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line)? == 0 {
        return Ok(());
    }
    let parts: Vec<&str> = request_line.split_whitespace().collect();
    let method = parts.first().copied().unwrap_or("GET");
    let path = parts.get(1).copied().unwrap_or("/");

    let mut content_len: usize = 0;
    loop {
        let mut header_line = String::new();
        if reader.read_line(&mut header_line)? == 0 || header_line.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = header_line.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                content_len = v.trim().parse().unwrap_or(0);
            }
        }
    }
    let mut body_bytes = vec![0u8; content_len];
    if content_len > 0 {
        reader.read_exact(&mut body_bytes)?;
    }

    if path == "/" {
        write_response(
            &mut stream,
            "200 OK",
            "text/html; charset=utf-8",
            VIEWER_HTML.as_bytes(),
        )?;
    } else if path == "/api/capabilities" {
        let ff = detect_ffmpeg_binary();
        let payload = serde_json::json!({
            "ffmpeg": ff.is_some(),
            "ffmpeg_path": ff,
        });
        let json = serde_json::to_vec(&payload).unwrap_or_else(|_| b"{}".to_vec());
        write_response(&mut stream, "200 OK", "application/json", &json)?;
    } else if method == "POST" && path == "/api/install_ffmpeg" {
        let resp = start_ffmpeg_install_async();
        let json = serde_json::to_vec(&resp).unwrap_or_else(|_| b"{}".to_vec());
        write_response(&mut stream, "200 OK", "application/json", &json)?;
    } else if path == "/api/install_ffmpeg_status" {
        let resp = get_ffmpeg_install_status();
        let json = serde_json::to_vec(&resp).unwrap_or_else(|_| b"{}".to_vec());
        write_response(&mut stream, "200 OK", "application/json", &json)?;
    } else if method == "POST" && path.starts_with("/api/export_start") {
        let query = path.split_once('?').map(|(_, q)| q).unwrap_or("");
        let resp = start_async_export_job(project, base_dir, query, override_size);
        let json = serde_json::to_vec(&resp).unwrap_or_else(|_| b"{}".to_vec());
        write_response(&mut stream, "200 OK", "application/json", &json)?;
    } else if path == "/api/export_status" {
        let resp = get_async_export_status();
        let json = serde_json::to_vec(&resp).unwrap_or_else(|_| b"{}".to_vec());
        write_response(&mut stream, "200 OK", "application/json", &json)?;
    } else if method == "POST" && path == "/api/export_cancel" {
        cancel_async_export_job();
        write_response(&mut stream, "200 OK", "application/json", br#"{"ok":true}"#)?;
    } else if path == "/api/export_download" {
        match take_async_export_file() {
            Some((mime, bytes)) => {
                write_response(&mut stream, "200 OK", &mime, &bytes)?;
            }
            None => {
                write_response(&mut stream, "404 Not Found", "text/plain", b"export file not ready")?;
            }
        }
    } else if path.starts_with("/api/export") {
        let query = path.split_once('?').map(|(_, q)| q).unwrap_or("");
        let fmt = parse_query_param(query, "format").unwrap_or_else(|| "mp4".to_string());
        let fps: f32 = parse_query_param(query, "fps")
            .and_then(|s| s.parse::<f32>().ok())
            .map(|v| v.clamp(1.0, 60.0))
            .unwrap_or(if fmt == "gif" { 12.0 } else { 24.0 });
        let req_size = match (
            parse_query_param(query, "w").and_then(|s| s.parse::<u32>().ok()),
            parse_query_param(query, "h").and_then(|s| s.parse::<u32>().ok()),
        ) {
            (Some(w), Some(h)) if w >= 160 && h >= 90 => Some((w.min(3840), h.min(2160))),
            _ => override_size,
        };
        let include_audio = parse_query_param(query, "audio").as_deref() != Some("0");
        let custom_ffmpeg = parse_query_param(query, "ffmpeg")
            .filter(|s| !s.trim().is_empty())
            .or_else(detect_ffmpeg_binary);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let (ext, mime) = match fmt.as_str() {
            "gif" => ("gif", "image/gif"),
            "lottie" => ("lottie.json", "application/json"),
            "html" => ("html", "text/html; charset=utf-8"),
            _ => ("mp4", "video/mp4"),
        };
        let tmp_path = std::env::temp_dir().join(format!("vectorfilm_studio_{stamp}.{ext}"));
        let export_res = match fmt.as_str() {
            "gif" => vectorfilm_export::export_gif(project, renderer, fps, &tmp_path, req_size)
                .map_err(|e| e.to_string()),
            "lottie" => vectorfilm_export::export_lottie(project, fps, &tmp_path)
                .map_err(|e| e.to_string()),
            "html" => vectorfilm_export::export_web_bundle(project, base_dir, fps, &tmp_path)
                .map_err(|e| e.to_string()),
            _ => vectorfilm_export::export_video_ffmpeg(
                project,
                renderer,
                fps,
                &tmp_path,
                req_size,
                custom_ffmpeg.as_deref().map(Path::new),
                if include_audio { Some(base_dir) } else { None },
            )
            .map_err(|e| e.to_string()),
        };
        match export_res.and_then(|_| fs::read(&tmp_path).map_err(|e| e.to_string())) {
            Ok(bytes) => {
                let _ = fs::remove_file(&tmp_path);
                write_response(&mut stream, "200 OK", mime, &bytes)?;
            }
            Err(err) => {
                let _ = fs::remove_file(&tmp_path);
                write_response(&mut stream, "500 Internal Server Error", "text/plain", err.as_bytes())?;
            }
        }
    } else if path == "/api/version" {
        let payload = serde_json::json!({ "revision": *revision });
        let json = serde_json::to_vec(&payload).unwrap_or_else(|_| b"{}".to_vec());
        write_response(&mut stream, "200 OK", "application/json", &json)?;
    } else if path == "/api/project" {
        let active_name = active_file
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("");
        let payload = serde_json::json!({
            "backend": renderer.backend_name(),
            "revision": *revision,
            "can_undo": !undo_stack.is_empty(),
            "active_file": active_name,
            "projects": discover_projects(base_dir),
            "project": project
        });
        let json = serde_json::to_vec(&payload).unwrap_or_else(|_| b"{}".to_vec());
        write_response(&mut stream, "200 OK", "application/json", &json)?;
    } else if method == "POST" && path == "/api/switch_project" {
        let val: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap_or_default();
        let fname = val["file"].as_str().unwrap_or("");
        let target = base_dir.join(Path::new(fname).file_name().unwrap_or_default());
        let resp = if let Ok(text) = fs::read_to_string(&target) {
            if let Ok(parsed) = serde_json::from_str::<Project>(&text) {
                if parsed.validate().is_ok() {
                    *project = parsed;
                    *active_file = Some(target);
                    undo_stack.clear();
                    renderer.clear_cache();
                    *revision = revision.wrapping_add(1);
                    serde_json::json!({
                        "ok": true,
                        "backend": renderer.backend_name(),
                        "revision": *revision,
                        "can_undo": false,
                        "active_file": fname,
                        "projects": discover_projects(base_dir),
                        "project": project
                    })
                } else {
                    serde_json::json!({ "ok": false, "error": "project validation failed" })
                }
            } else {
                serde_json::json!({ "ok": false, "error": "failed to parse project json" })
            }
        } else {
            serde_json::json!({ "ok": false, "error": "project file not found" })
        };
        let json = serde_json::to_vec(&resp).unwrap_or_else(|_| b"{}".to_vec());
        write_response(&mut stream, "200 OK", "application/json", &json)?;
    } else if method == "POST" && path == "/api/generate_asset" {
        let val: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap_or_default();
        let prompt = val["prompt"].as_str().unwrap_or("prop").trim();
        let id = format!("gen-{}", project.assets.len() + 1);
        let generated = generate_svg_from_prompt(prompt, &id);
        let rel_path = format!("assets/{id}.svg");
        let _ = save_generated_svg(&generated, &base_dir.join(&rel_path));
        undo_stack.push(project.clone());
        let asset = Asset {
            id: generated.id,
            kind: generated.kind,
            source: rel_path,
        };
        project.assets.push(asset.clone());
        let payload = serde_json::json!({
            "ok": true,
            "can_undo": !undo_stack.is_empty(),
            "created_asset": asset,
            "project": project
        });
        let json = serde_json::to_vec(&payload).unwrap_or_else(|_| b"{}".to_vec());
        write_response(&mut stream, "200 OK", "application/json", &json)?;
    } else if method == "POST" && path == "/api/ai_edit" {
        let val: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap_or_default();
        let prompt = val["prompt"].as_str().unwrap_or("");
        let time = val["time"].as_f64().unwrap_or(0.0) as f32;
        let resp = apply_natural_language_edit(project, undo_stack, prompt, time);
        let json = serde_json::to_vec(&resp).unwrap_or_else(|_| b"{}".to_vec());
        write_response(&mut stream, "200 OK", "application/json", &json)?;
    } else if method == "POST" && path == "/api/undo" {
        let resp = if let Some(prev) = undo_stack.pop() {
            *project = prev;
            serde_json::json!({
                "ok": true,
                "can_undo": !undo_stack.is_empty(),
                "project": project
            })
        } else {
            serde_json::json!({ "ok": false, "can_undo": false })
        };
        let json = serde_json::to_vec(&resp).unwrap_or_else(|_| b"{}".to_vec());
        write_response(&mut stream, "200 OK", "application/json", &json)?;
    } else if let Some(query) = path.strip_prefix("/api/asset") {
        if let Some(asset_id) = parse_query_param(query, "id") {
            if let Some(asset) = project.assets.iter().find(|a| a.id == asset_id) {
                let asset_path: PathBuf = base_dir.join(&asset.source);
                if let Ok(bytes) = fs::read(&asset_path) {
                    let mime = match asset_path.extension().and_then(|e| e.to_str()) {
                        Some(ext) if ext.eq_ignore_ascii_case("png") => "image/png",
                        Some(ext) if ext.eq_ignore_ascii_case("webp") => "image/webp",
                        Some(ext) if ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("jpeg") => "image/jpeg",
                        _ => "image/svg+xml",
                    };
                    write_response(&mut stream, "200 OK", mime, &bytes)?;
                    return Ok(());
                }
            }
        }
        write_response(&mut stream, "404 Not Found", "text/plain", b"asset not found")?;
    } else if let Some(query) = path.strip_prefix("/api/evaluate") {
        let t = parse_query_param(query, "t")
            .and_then(|v| v.parse::<f32>().ok())
            .filter(|v| v.is_finite())
            .unwrap_or(0.0);
        let scene = project.evaluate_at(t);
        let json = serde_json::to_vec(&scene).unwrap_or_else(|_| b"{}".to_vec());
        write_response(&mut stream, "200 OK", "application/json", &json)?;
    } else if let Some(query) = path.strip_prefix("/api/audio") {
        if let Some(track_id) = parse_query_param(query, "id") {
            if let Some(track) = project.audio.iter().find(|a| a.id == track_id) {
                let audio_path = base_dir.join(&track.source);
                if let Ok(bytes) = fs::read(&audio_path) {
                    let mime = match audio_path.extension().and_then(|e| e.to_str()) {
                        Some("mp3") => "audio/mpeg",
                        Some("ogg") => "audio/ogg",
                        _ => "audio/wav",
                    };
                    write_response(&mut stream, "200 OK", mime, &bytes)?;
                    return Ok(());
                }
            }
        }
        write_response(&mut stream, "404 Not Found", "text/plain", b"audio not found")?;
    } else if let Some(query) = path.strip_prefix("/api/frame") {
        let t = parse_query_param(query, "t")
            .and_then(|v| v.parse::<f32>().ok())
            .filter(|v| v.is_finite())
            .unwrap_or(0.0);
        let ver = parse_query_param(query, "ver");
        let target_proj = if ver.as_deref() == Some("prev") {
            undo_stack.last().unwrap_or(project)
        } else {
            project
        };
        let debug_bones = parse_query_param(query, "debug").as_deref() == Some("1");
        let is_preview_play = parse_query_param(query, "preview").as_deref() == Some("1");
        let frame_size = if is_preview_play {
            Some((
                (target_proj.canvas.width / 2).max(320),
                (target_proj.canvas.height / 2).max(180),
            ))
        } else {
            override_size
        };
        let png = if debug_bones {
            let scene = target_proj.evaluate_at(t);
            let mut pm = renderer.render_scene(&scene, frame_size)?;
            vectorfilm_render::draw_debug_bones_overlay(&mut pm, &scene);
            pm.encode_png()
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?
        } else {
            renderer.render_frame_to_png_bytes(target_proj, t, frame_size)?
        };
        write_response(&mut stream, "200 OK", "image/png", &png)?;
    } else {
        write_response(&mut stream, "404 Not Found", "text/plain", b"not found")?;
    }
    Ok(())
}

fn apply_natural_language_edit(
    project: &mut Project,
    undo_stack: &mut Vec<Project>,
    prompt: &str,
    time: f32,
) -> serde_json::Value {
    let active_shot = project
        .shots
        .iter()
        .rev()
        .find(|s| time >= s.start && time <= s.start + s.duration + f32::EPSILON)
        .or_else(|| project.shots.first())
        .map(|s| s.id.clone());

    let Some(shot_id) = active_shot else {
        return serde_json::json!({ "ok": false, "error": "没有可修改的镜头" });
    };

    let mut ops = Vec::new();
    let lower = prompt.to_lowercase();
    if prompt.contains("放大") || prompt.contains("推进") || lower.contains("zoom in") {
        ops.push(PatchOp::UpdateCamera {
            shot_id: shot_id.clone(),
            camera: Camera {
                position: Animated::Static([0.0, 0.0]),
                zoom: Animated::Static(1.35),
                ..Default::default()
            },
        });
    } else if prompt.contains("拉远") || prompt.contains("缩小") || lower.contains("zoom out") {
        ops.push(PatchOp::UpdateCamera {
            shot_id: shot_id.clone(),
            camera: Camera {
                position: Animated::Static([0.0, 0.0]),
                zoom: Animated::Static(0.85),
                ..Default::default()
            },
        });
    } else if prompt.contains("夜") || lower.contains("night") {
        ops.push(PatchOp::SetShotBackground {
            shot_id: shot_id.clone(),
            background: Some([15, 23, 42, 255]),
        });
    } else if prompt.contains("白") || prompt.contains("晴") || lower.contains("day") {
        ops.push(PatchOp::SetShotBackground {
            shot_id: shot_id.clone(),
            background: Some([224, 242, 254, 255]),
        });
    } else if prompt.contains("淡入") || prompt.contains("淡出") || lower.contains("fade") {
        ops.push(PatchOp::SetShotTransitions {
            shot_id: shot_id.clone(),
            transition_in: Some(Transition {
                kind: TransitionKind::Fade,
                duration: 0.8,
            }),
            transition_out: Some(Transition {
                kind: TransitionKind::Fade,
                duration: 0.8,
            }),
        });
    } else {
        return serde_json::json!({
            "ok": false,
            "error": "试试: 放大镜头 / 拉远镜头 / 夜晚背景 / 白天背景 / 淡入淡出"
        });
    }

    let snapshot = project.clone();
    let patch = ScenePatch {
        description: prompt.to_string(),
        operations: ops,
    };
    match apply_patch_atomic(project, &patch) {
        Ok(summary) => {
            undo_stack.push(snapshot);
            serde_json::json!({
                "ok": true,
                "message": summary.join(", "),
                "can_undo": true,
                "project": project
            })
        }
        Err(e) => serde_json::json!({ "ok": false, "error": e.to_string() }),
    }
}

struct AsyncExportState {
    state: String,
    progress: u32,
    message: String,
    file_path: Option<PathBuf>,
    mime: String,
    filename: String,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

fn async_export_lock() -> &'static std::sync::Mutex<AsyncExportState> {
    static CELL: std::sync::OnceLock<std::sync::Mutex<AsyncExportState>> =
        std::sync::OnceLock::new();
    CELL.get_or_init(|| {
        std::sync::Mutex::new(AsyncExportState {
            state: "idle".to_string(),
            progress: 0,
            message: String::new(),
            file_path: None,
            mime: "application/octet-stream".to_string(),
            filename: String::new(),
            cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        })
    })
}

fn set_export_state(state: &str, progress: u32, message: impl Into<String>) {
    if let Ok(mut g) = async_export_lock().lock() {
        g.state = state.to_string();
        g.progress = progress.min(100);
        g.message = message.into();
    }
}

fn get_async_export_status() -> serde_json::Value {
    if let Ok(g) = async_export_lock().lock() {
        serde_json::json!({
            "state": g.state,
            "progress": g.progress,
            "message": g.message,
            "filename": g.filename,
        })
    } else {
        serde_json::json!({ "state": "idle", "progress": 0, "message": "" })
    }
}

fn cancel_async_export_job() {
    if let Ok(mut g) = async_export_lock().lock() {
        g.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        if g.state == "running" {
            g.state = "cancelled".to_string();
            g.message = "已取消导出".to_string();
        }
    }
}

fn take_async_export_file() -> Option<(String, Vec<u8>)> {
    let (path, mime) = {
        let mut g = async_export_lock().lock().ok()?;
        let p = g.file_path.take()?;
        (p, g.mime.clone())
    };
    let bytes = fs::read(&path).ok()?;
    let _ = fs::remove_file(&path);
    Some((mime, bytes))
}

fn start_async_export_job(
    project: &Project,
    base_dir: &Path,
    query: &str,
    override_size: Option<(u32, u32)>,
) -> serde_json::Value {
    let fmt = parse_query_param(query, "format").unwrap_or_else(|| "mp4".to_string());
    let fps: f32 = parse_query_param(query, "fps")
        .and_then(|s| s.parse::<f32>().ok())
        .map(|v| v.clamp(1.0, 60.0))
        .unwrap_or(if fmt == "gif" { 12.0 } else { 24.0 });
    let req_size = match (
        parse_query_param(query, "w").and_then(|s| s.parse::<u32>().ok()),
        parse_query_param(query, "h").and_then(|s| s.parse::<u32>().ok()),
    ) {
        (Some(w), Some(h)) if w >= 160 && h >= 90 => Some((w.min(3840), h.min(2160))),
        _ => override_size,
    };
    let include_audio = parse_query_param(query, "audio").as_deref() != Some("0");
    let custom_ffmpeg = parse_query_param(query, "ffmpeg")
        .filter(|s| !s.trim().is_empty())
        .or_else(detect_ffmpeg_binary);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let (ext, mime) = match fmt.as_str() {
        "gif" => ("gif", "image/gif"),
        "lottie" => ("lottie.json", "application/json"),
        "html" => ("html", "text/html; charset=utf-8"),
        _ => ("mp4", "video/mp4"),
    };
    let tmp_path = std::env::temp_dir().join(format!("vectorfilm_studio_async_{stamp}.{ext}"));
    let filename = format!("{}.{ext}", project.project);
    let cancel_flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    if let Ok(mut g) = async_export_lock().lock() {
        g.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        if let Some(old) = g.file_path.take() {
            let _ = fs::remove_file(old);
        }
        g.state = "running".to_string();
        g.progress = 2;
        g.message = format!("正在启动 {} 导出任务...", fmt.to_uppercase());
        g.mime = mime.to_string();
        g.filename = filename;
        g.cancel = cancel_flag.clone();
    }

    let proj_clone = project.clone();
    let base_clone = base_dir.to_path_buf();
    let fmt_clone = fmt.clone();
    std::thread::spawn(move || {
        let mut cpu_renderer = vectorfilm_render::ResvgRenderer::new(&base_clone);
        let res = match fmt_clone.as_str() {
            "gif" => {
                set_export_state("running", 12, "正在渲染 GIF 动图帧...");
                vectorfilm_export::export_gif(&proj_clone, &mut cpu_renderer, fps, &tmp_path, req_size)
                    .map_err(|e| e.to_string())
            }
            "lottie" => {
                set_export_state("running", 35, "正在导出 Lottie 矢量 JSON...");
                vectorfilm_export::export_lottie(&proj_clone, fps, &tmp_path)
                    .map_err(|e| e.to_string())
            }
            "html" => {
                set_export_state("running", 35, "正在打包 60fps 纯矢量 HTML5...");
                vectorfilm_export::export_web_bundle(&proj_clone, &base_clone, fps, &tmp_path)
                    .map_err(|e| e.to_string())
            }
            _ => {
                let flag = cancel_flag.clone();
                vectorfilm_export::export_video_ffmpeg_with_progress(
                    &proj_clone,
                    &mut cpu_renderer,
                    fps,
                    &tmp_path,
                    req_size,
                    custom_ffmpeg.as_deref().map(Path::new),
                    if include_audio { Some(base_clone.as_path()) } else { None },
                    move |cur, total| {
                        if flag.load(std::sync::atomic::Ordering::Relaxed) {
                            return false;
                        }
                        let pct = ((cur as f32 / total.max(1) as f32) * 94.0).round() as u32;
                        let msg = if cur >= total {
                            "正在封装 MP4 视频与音轨...".to_string()
                        } else {
                            format!("正在渲染并编码第 {cur} / {total} 帧...")
                        };
                        set_export_state("running", pct.max(2), msg);
                        true
                    },
                )
                .map_err(|e| e.to_string())
            }
        };

        if cancel_flag.load(std::sync::atomic::Ordering::Relaxed) {
            let _ = fs::remove_file(&tmp_path);
            set_export_state("cancelled", 0, "已取消导出");
            return;
        }
        match res {
            Ok(_) => {
                if let Ok(mut g) = async_export_lock().lock() {
                    g.file_path = Some(tmp_path);
                    g.state = "done".to_string();
                    g.progress = 100;
                    g.message = "导出完成，准备下载...".to_string();
                }
            }
            Err(e) => {
                let _ = fs::remove_file(&tmp_path);
                set_export_state("error", 0, e);
            }
        }
    });

    serde_json::json!({ "ok": true, "state": "running" })
}

fn local_portable_ffmpeg_path() -> Option<PathBuf> {
    std::env::var("USERPROFILE")
        .ok()
        .map(|p| PathBuf::from(p).join(".vectorfilm").join("bin").join("ffmpeg.exe"))
}

fn detect_ffmpeg_binary() -> Option<String> {
    if let Some(portable) = local_portable_ffmpeg_path() {
        if portable.exists() {
            return Some(portable.to_string_lossy().to_string());
        }
    }
    if std::process::Command::new("ffmpeg")
        .arg("-version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
    {
        return Some("ffmpeg".to_string());
    }
    let mut candidates: Vec<PathBuf> = vec![
        PathBuf::from(r"C:\ffmpeg\bin\ffmpeg.exe"),
        PathBuf::from(r"C:\Program Files\ffmpeg\bin\ffmpeg.exe"),
    ];
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        candidates.push(PathBuf::from(&local).join(r"Microsoft\WinGet\Links\ffmpeg.exe"));
        let pkgs = PathBuf::from(&local).join(r"Microsoft\WinGet\Packages");
        if let Ok(entries) = fs::read_dir(&pkgs) {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().to_ascii_lowercase();
                if name.contains("ffmpeg") {
                    if let Ok(sub) = fs::read_dir(e.path()) {
                        for s in sub.flatten() {
                            candidates.push(s.path().join("bin").join("ffmpeg.exe"));
                        }
                    }
                    candidates.push(e.path().join("bin").join("ffmpeg.exe"));
                }
            }
        }
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        candidates.push(PathBuf::from(&profile).join(r"scoop\shims\ffmpeg.exe"));
    }
    for c in candidates {
        if c.exists() {
            return Some(c.to_string_lossy().to_string());
        }
    }
    None
}

#[derive(Clone)]
struct FfmpegInstallState {
    state: String,
    progress: u32,
    message: String,
    ffmpeg_path: Option<String>,
}

fn ffmpeg_install_lock() -> &'static std::sync::Mutex<FfmpegInstallState> {
    static CELL: std::sync::OnceLock<std::sync::Mutex<FfmpegInstallState>> =
        std::sync::OnceLock::new();
    CELL.get_or_init(|| {
        std::sync::Mutex::new(FfmpegInstallState {
            state: "idle".to_string(),
            progress: 0,
            message: String::new(),
            ffmpeg_path: None,
        })
    })
}

fn set_install_state(state: &str, progress: u32, message: impl Into<String>, path: Option<String>) {
    if let Ok(mut g) = ffmpeg_install_lock().lock() {
        g.state = state.to_string();
        g.progress = progress;
        g.message = message.into();
        if path.is_some() {
            g.ffmpeg_path = path;
        }
    }
}

fn get_ffmpeg_install_status() -> serde_json::Value {
    if let Ok(g) = ffmpeg_install_lock().lock() {
        serde_json::json!({
            "state": g.state,
            "progress": g.progress,
            "message": g.message,
            "ffmpeg_path": g.ffmpeg_path,
        })
    } else {
        serde_json::json!({ "state": "idle", "progress": 0, "message": "" })
    }
}

fn start_ffmpeg_install_async() -> serde_json::Value {
    if let Some(existing) = detect_ffmpeg_binary() {
        set_install_state("done", 100, format!("已就绪：{existing}"), Some(existing.clone()));
        return serde_json::json!({ "ok": true, "state": "done", "ffmpeg_path": existing });
    }
    if let Ok(g) = ffmpeg_install_lock().lock() {
        if g.state == "running" {
            return serde_json::json!({ "ok": true, "state": "running" });
        }
    }
    set_install_state("running", 8, "正在准备绿色版 FFmpeg 目录（免确认、免管理员权限）...", None);
    std::thread::spawn(|| {
        let Some(target_exe) = local_portable_ffmpeg_path() else {
            set_install_state("error", 0, "无法读取用户主目录 USERPROFILE", None);
            return;
        };
        let bin_dir = target_exe.parent().unwrap_or_else(|| Path::new("."));
        if let Err(e) = fs::create_dir_all(bin_dir) {
            set_install_state("error", 0, format!("创建目录失败: {e}"), None);
            return;
        }
        let zip_path = bin_dir.join("ffmpeg_portable.zip");
        let extract_dir = bin_dir.join("_extract");
        let _ = fs::remove_file(&zip_path);
        let _ = fs::remove_dir_all(&extract_dir);

        let urls = [
            "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip",
            "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip",
        ];
        let mut downloaded = false;
        for (idx, url) in urls.iter().enumerate() {
            set_install_state(
                "running",
                22 + (idx as u32 * 10),
                format!("正在高速下载绿色版 FFmpeg（源 {}/{}）...", idx + 1, urls.len()),
                None,
            );
            let status = std::process::Command::new("curl.exe")
                .args([
                    "-fSL",
                    "--connect-timeout",
                    "15",
                    "--max-time",
                    "180",
                    "-o",
                    &zip_path.to_string_lossy(),
                    url,
                ])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
            if status.map(|s| s.success()).unwrap_or(false)
                && fs::metadata(&zip_path).map(|m| m.len() > 5_000_000).unwrap_or(false)
            {
                downloaded = true;
                break;
            }
        }
        if !downloaded {
            set_install_state(
                "error",
                0,
                "下载 FFmpeg 压缩包超时，请检查网络或直接使用内置 WebCodecs 硬件加速导出 MP4。",
                None,
            );
            return;
        }

        set_install_state("running", 78, "下载完成，正在自动解压 ffmpeg.exe...", None);
        let ps_cmd = format!(
            "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force; $exe = Get-ChildItem -Path '{}' -Filter 'ffmpeg.exe' -Recurse | Select-Object -First 1; if ($exe) {{ Copy-Item -LiteralPath $exe.FullName -Destination '{}' -Force }}",
            zip_path.display(),
            extract_dir.display(),
            extract_dir.display(),
            target_exe.display()
        );
        let _ = std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &ps_cmd])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        let _ = fs::remove_file(&zip_path);
        let _ = fs::remove_dir_all(&extract_dir);

        if target_exe.exists() {
            let p = target_exe.to_string_lossy().to_string();
            set_install_state("done", 100, format!("FFmpeg 安装完成！({p})"), Some(p));
        } else {
            set_install_state("error", 0, "解压未找到 ffmpeg.exe，请重试或使用 WebCodecs 导出。", None);
        }
    });
    serde_json::json!({ "ok": true, "state": "running" })
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(b) = u8::from_str_radix(hex, 16) {
                    out.push(b);
                    i += 3;
                    continue;
                }
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn parse_query_param(query: &str, key: &str) -> Option<String> {
    let q = query.strip_prefix('?').unwrap_or(query);
    for pair in q.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key {
                return Some(percent_decode(v));
            }
        }
    }
    None
}

fn write_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
) -> std::io::Result<()> {
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}
