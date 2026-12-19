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

const UNIFIED_PLAYER_RUNTIME_JS: &str = include_str!("../../../runtime/vectorfilm-player.js");
const STUDIO_VISUAL_EDITOR_JS: &str = include_str!("../../../runtime/studio-visual-editor.js");
const STUDIO_PRO_TIMELINE_JS: &str = include_str!("../../../runtime/studio-pro-timeline.js");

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
      grid-template-rows: 48px 1fr 158px;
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
      position: relative;
      display: flex; flex-direction: column; align-items: center; justify-content: center;
      padding: 16px 24px 12px; gap: 12px; min-width: 0; min-height: 0;
      background: radial-gradient(circle at center, #121622 0%, #090b10 100%);
    }
    .monitor:fullscreen { padding: 18px 24px 20px; background: #05070b; }
    .stage-frame {
      position: relative;
      flex: 1; min-height: 0; width: 100%; max-width: 100%;
      display: flex; align-items: center; justify-content: center; gap: 10px;
      border-radius: 12px; overflow: hidden; cursor: pointer;
      background: #04060a;
      box-shadow: 0 22px 54px rgba(0, 0, 0, 0.58);
      border: 1px solid var(--border);
    }
    .stage-shot-pill {
      position: absolute; top: 12px; left: 12px; z-index: 6;
      padding: 4px 10px; border-radius: 999px;
      background: rgba(11, 13, 18, 0.72); border: 1px solid rgba(255, 255, 255, 0.12);
      backdrop-filter: blur(10px); -webkit-backdrop-filter: blur(10px);
      font-size: 11px; font-weight: 500; color: rgba(241, 245, 249, 0.9);
      pointer-events: none; transition: opacity 0.2s ease;
    }
    .stage-center-play {
      position: absolute; inset: 0; margin: auto; z-index: 7;
      width: 64px; height: 64px; border-radius: 50%;
      border: 1px solid rgba(255, 255, 255, 0.22);
      background: rgba(15, 19, 28, 0.68); color: #fff;
      backdrop-filter: blur(12px); -webkit-backdrop-filter: blur(12px);
      display: flex; align-items: center; justify-content: center;
      cursor: pointer; opacity: 0; transform: scale(0.92); pointer-events: none;
      transition: opacity 0.18s ease, transform 0.18s ease, background 0.15s ease;
      box-shadow: 0 12px 32px rgba(0, 0, 0, 0.48);
    }
    .stage-frame.paused .stage-center-play { opacity: 1; transform: scale(1); pointer-events: auto; }
    .stage-center-play:hover { background: rgba(59, 130, 246, 0.88); transform: scale(1.06); }
    .stage-center-play svg { width: 26px; height: 26px; margin-left: 3px; fill: currentColor; }
    #stage, #stagePrev { max-width: 100%; max-height: 100%; object-fit: contain; display: block; }
    .compare-mode #stage, .compare-mode #stagePrev { max-width: 49%; }
    #stagePrev.hidden { display: none; }
    .transport {
      display: flex; align-items: center; gap: 6px; flex-wrap: wrap; justify-content: center;
      background: rgba(18, 21, 29, 0.92); border: 1px solid rgba(255, 255, 255, 0.1);
      backdrop-filter: blur(12px); -webkit-backdrop-filter: blur(12px);
      padding: 6px 12px; border-radius: 14px;
      box-shadow: 0 10px 28px rgba(0, 0, 0, 0.35);
    }
    .transport-sep { width: 1px; height: 18px; background: rgba(255, 255, 255, 0.1); margin: 0 3px; }
    .btn.icon svg { width: 15px; height: 15px; display: block; }
    .btn.play-main {
      width: 38px; height: 34px; padding: 0; border-radius: 10px;
      justify-content: center;
    }
    .btn.play-main svg { width: 16px; height: 16px; display: block; }
    .btn.pill-sm {
      height: 32px; padding: 0 10px; border-radius: 8px;
      font-size: 11.5px; font-variant-numeric: tabular-nums;
    }
    .timecode {
      font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
      font-variant-numeric: tabular-nums; font-size: 12px; color: var(--muted);
      padding: 0 8px; min-width: 122px; text-align: center;
    }
    .timecode strong { color: var(--text); font-weight: 600; }
    .ruler-tip {
      position: absolute; bottom: calc(100% + 6px); transform: translateX(-50%);
      padding: 3px 8px; border-radius: 6px;
      background: rgba(11, 13, 18, 0.94); border: 1px solid rgba(255, 255, 255, 0.14);
      color: var(--text); font-size: 11px; white-space: nowrap;
      pointer-events: none; opacity: 0; transition: opacity 0.12s ease; z-index: 20;
      font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
    }
    .ruler-tip.show { opacity: 1; }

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
    .clip.audio-voice { background: rgba(217, 83, 52, 0.42); border-color: rgba(249, 115, 22, 0.72); }
    .clip.audio-bgm { background: rgba(16, 185, 129, 0.30); border-color: rgba(16, 185, 129, 0.62); }
    .clip.audio-sfx { background: rgba(14, 165, 233, 0.34); border-color: rgba(56, 189, 248, 0.68); }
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
      <button id="inspectorBtn" class="btn" title="单镜可视化微调面板">单镜微调</button>
      <button id="profilerBtn" class="btn" title="实时引擎 Profiler / 状态机 / 音频总线">性能面板</button>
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

  <main id="monitorEl" class="monitor">
    <div id="stageFrame" class="stage-frame paused">
      <div id="stageShotPill" class="stage-shot-pill">准备就绪</div>
      <canvas id="stageCanvas" width="1280" height="720" style="width:100%;height:100%;object-fit:contain;display:none;"></canvas>
      <img id="stagePrev" class="hidden" alt="上一版" />
      <img id="stage" alt="作品预览" />
      <button id="stageCenterPlay" class="stage-center-play" aria-label="播放">
        <svg viewBox="0 0 24 24"><path d="M8 5.14v13.72a1 1 0 0 0 1.53.85l11-6.86a1 1 0 0 0 0-1.7l-11-6.86A1 1 0 0 0 8 5.14z"/></svg>
      </button>
    </div>
    <div class="transport">
      <button id="startBtn" class="btn icon" title="回到开头 (Home)">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M6 5v14"/><path d="M18 6l-8 6 8 6V6z" fill="currentColor" stroke="none"/></svg>
      </button>
      <button id="prevShotBtn" class="btn icon" title="上一镜头 ([)">
        <svg viewBox="0 0 24 24" fill="currentColor"><path d="M6 6h2v12H6zm3.5 6 8.5 6V6z"/></svg>
      </button>
      <button id="prevBtn" class="btn icon" title="后退 1s (← / Shift+← 单帧)">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="15 18 9 12 15 6"/></svg>
      </button>
      <button id="playBtn" class="btn primary play-main" title="播放 / 暂停 (Space)">
        <svg id="playIcon" viewBox="0 0 24 24" fill="currentColor"><path d="M8 5.14v13.72a1 1 0 0 0 1.53.85l11-6.86a1 1 0 0 0 0-1.7l-11-6.86A1 1 0 0 0 8 5.14z"/></svg>
      </button>
      <button id="nextBtn" class="btn icon" title="前进 1s (→ / Shift+→ 单帧)">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="9 18 15 12 9 6"/></svg>
      </button>
      <button id="nextShotBtn" class="btn icon" title="下一镜头 (])">
        <svg viewBox="0 0 24 24" fill="currentColor"><path d="M16 6h2v12h-2zM6 18l8.5-6L6 6z"/></svg>
      </button>
      <button id="endBtn" class="btn icon" title="跳到结尾 (End)">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M18 5v14"/><path d="M6 6l8 6-8 6V6z" fill="currentColor" stroke="none"/></svg>
      </button>
      <span class="transport-sep"></span>
      <div id="timeLabel" class="timecode"><strong>00:00.0</strong> / 00:00.0</div>
      <span class="transport-sep"></span>
      <button id="muteBtn" class="btn icon" title="静音 / 取消静音 (M)">
        <svg id="muteIcon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5" fill="currentColor" stroke="none"/><path d="M15.5 8.5a5 5 0 0 1 0 7"/><path d="M19 5a9.5 9.5 0 0 1 0 14"/></svg>
      </button>
      <button id="speedBtn" class="btn pill-sm" title="播放倍速">1x</button>
      <button id="loopBtn" class="btn icon active" title="循环播放 (L)">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="17 1 21 5 17 9"/><path d="M3 11V9a4 4 0 0 1 4-4h14"/><polyline points="7 23 3 19 7 15"/><path d="M21 13v2a4 4 0 0 1-4 4H3"/></svg>
      </button>
      <button id="fsBtn" class="btn icon" title="全屏预览 (F)">
        <svg id="fsIcon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="15 3 21 3 21 9"/><polyline points="9 21 3 21 3 15"/><line x1="21" y1="3" x2="14" y2="10"/><line x1="3" y1="21" x2="10" y2="14"/></svg>
      </button>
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
      <div id="rulerTip" class="ruler-tip">00:00.0</div>
      <div id="ruler" class="ruler"></div>
      <div class="tracks">
        <div id="shotsLane" class="lane"></div>
        <div id="audioLane" class="lane" style="height:24px;"></div>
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
            <option value="vf">VF 原生矢量包 (.vf · 类 SWF 超小二进制)</option>
            <option value="mp4">MP4 视频</option>
            <option value="webm">WebM 视频</option>
            <option value="gif">GIF 动图</option>
            <option value="lottie">Lottie 矢量动效</option>
            <option value="swf">SWF 矢量动画 (.swf · CWS 压缩)</option>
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
            <label for="expBitrate">视频画质（矢量极限压缩）</label>
            <select id="expBitrate">
              <option value="900000" data-qp="22">高画质（精细 · CRF 22）</option>
              <option value="480000" data-qp="27" selected>标准画质（推荐 · 极限压缩 CRF 27）</option>
              <option value="260000" data-qp="31">极轻体积（超高压缩 · CRF 31）</option>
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

  <!-- 单镜可视化微调面板 (WYSIWYG Inspector) -->
  <div id="inspectorDrawer" style="display:none;position:fixed;top:56px;right:16px;width:300px;background:#161b26;border:1px solid #2b3447;border-radius:12px;padding:14px;z-index:900;box-shadow:0 16px 40px rgba(0,0,0,0.55);font-size:12px;color:#e5e7eb;">
    <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:10px;">
      <strong style="font-size:13px;">单镜微调 <span id="inspShotId" style="color:#60a5fa;font-weight:500;">-</span></strong>
      <button id="inspCloseBtn" class="btn" style="padding:2px 8px;">关闭</button>
    </div>
    <div style="display:flex;flex-direction:column;gap:8px;">
      <label style="display:flex;flex-direction:column;gap:4px;">选择图层
        <select id="inspLayerSel" style="background:#0d1016;color:#e5e7eb;border:1px solid #2b3447;border-radius:6px;padding:5px;"></select>
      </label>
      <div style="display:grid;grid-template-columns:1fr 1fr;gap:8px;">
        <label>X 坐标 <input id="inspX" type="number" step="5" style="width:100%;background:#0d1016;color:#e5e7eb;border:1px solid #2b3447;border-radius:6px;padding:4px;" /></label>
        <label>Y 坐标 <input id="inspY" type="number" step="5" style="width:100%;background:#0d1016;color:#e5e7eb;border:1px solid #2b3447;border-radius:6px;padding:4px;" /></label>
      </div>
      <label>缩放 Scale <input id="inspScale" type="number" step="0.05" min="0.1" max="4" style="width:100%;background:#0d1016;color:#e5e7eb;border:1px solid #2b3447;border-radius:6px;padding:4px;" /></label>
      <div id="inspSymBox" style="display:none;grid-template-columns:1fr 1fr;gap:8px;">
        <label>表情
          <select id="inspExpr" style="width:100%;background:#0d1016;color:#e5e7eb;border:1px solid #2b3447;border-radius:6px;padding:4px;">
            <option value="neutral">neutral</option><option value="happy">happy</option><option value="angry">angry</option><option value="fear">fear</option><option value="sleep">sleep</option>
          </select>
        </label>
        <label>道具
          <select id="inspProp" style="width:100%;background:#0d1016;color:#e5e7eb;border:1px solid #2b3447;border-radius:6px;padding:4px;">
            <option value="none">none</option><option value="apple">apple</option><option value="sword">sword</option><option value="lantern">lantern</option><option value="ribbon">ribbon</option><option value="comb">comb</option><option value="bouquet">bouquet</option>
          </select>
        </label>
      </div>
      <label id="inspTextBox" style="display:none;flex-direction:column;gap:4px;">字幕文案
        <textarea id="inspText" rows="2" style="width:100%;background:#0d1016;color:#e5e7eb;border:1px solid #2b3447;border-radius:6px;padding:5px;resize:vertical;"></textarea>
      </label>
      <div style="display:flex;justify-content:space-between;align-items:center;margin-top:4px;">
        <span id="inspStatus" style="color:#86efac;font-size:11px;"></span>
        <button id="inspSaveBtn" class="btn primary">保存到工程</button>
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

  <script src="/runtime/vectorfilm-player.js"></script>
  <script>
    const stage = document.getElementById('stage');
    const stageCanvas = document.getElementById('stageCanvas');
    const sctx = stageCanvas.getContext('2d');
    const stagePrev = document.getElementById('stagePrev');
    const monitorEl = document.getElementById('monitorEl');
    const stageFrame = document.getElementById('stageFrame');
    const stageShotPill = document.getElementById('stageShotPill');
    const stageCenterPlay = document.getElementById('stageCenterPlay');
    const compareBtn = document.getElementById('compareBtn');
    const playBtn = document.getElementById('playBtn');
    const playIcon = document.getElementById('playIcon');
    const startBtn = document.getElementById('startBtn');
    const endBtn = document.getElementById('endBtn');
    const prevShotBtn = document.getElementById('prevShotBtn');
    const nextShotBtn = document.getElementById('nextShotBtn');
    const prevBtn = document.getElementById('prevBtn');
    const nextBtn = document.getElementById('nextBtn');
    const muteBtn = document.getElementById('muteBtn');
    const muteIcon = document.getElementById('muteIcon');
    const loopBtn = document.getElementById('loopBtn');
    const speedBtn = document.getElementById('speedBtn');
    const fsBtn = document.getElementById('fsBtn');
    const fsIcon = document.getElementById('fsIcon');
    const exportFrameBtn = document.getElementById('exportFrameBtn');
    const inspectorBtn = document.getElementById('inspectorBtn');
    const inspectorDrawer = document.getElementById('inspectorDrawer');
    const inspCloseBtn = document.getElementById('inspCloseBtn');
    const inspShotId = document.getElementById('inspShotId');
    const inspLayerSel = document.getElementById('inspLayerSel');
    const inspX = document.getElementById('inspX');
    const inspY = document.getElementById('inspY');
    const inspScale = document.getElementById('inspScale');
    const inspSymBox = document.getElementById('inspSymBox');
    const inspExpr = document.getElementById('inspExpr');
    const inspProp = document.getElementById('inspProp');
    const inspTextBox = document.getElementById('inspTextBox');
    const inspText = document.getElementById('inspText');
    const inspStatus = document.getElementById('inspStatus');
    const inspSaveBtn = document.getElementById('inspSaveBtn');

    function getActiveShotForInspector() {
      const p = vfPlayer?.project || currentProject;
      if (!p || !Array.isArray(p.shots) || !p.shots.length) return null;
      const t = vfPlayer ? vfPlayer.curTime : 0;
      return p.shots.find((s) => t >= s.start && t <= s.start + s.duration) || p.shots[0];
    }
    function refreshInspector() {
      const sh = getActiveShotForInspector();
      if (!sh) return;
      inspShotId.textContent = sh.id || '-';
      const prevId = inspLayerSel.value;
      inspLayerSel.innerHTML = '';
      for (const l of sh.layers || []) {
        const opt = document.createElement('option');
        opt.value = l.id;
        opt.textContent = (l.symbol_instance ? '🎭 ' : l.text ? '💬 ' : '🔷 ') + l.id;
        inspLayerSel.appendChild(opt);
      }
      if ([...inspLayerSel.options].some((o) => o.value === prevId)) inspLayerSel.value = prevId;
      loadInspectorLayer();
    }
    function loadInspectorLayer() {
      const sh = getActiveShotForInspector();
      const l = (sh?.layers || []).find((x) => x.id === inspLayerSel.value);
      if (!l) return;
      const pos = Array.isArray(l.transform?.position) ? l.transform.position : (l.transform?.position?.keyframes?.[0]?.[1] || [0, 0]);
      const sc = Array.isArray(l.transform?.scale) ? l.transform.scale : [1, 1];
      inspX.value = Math.round(pos[0] || 0);
      inspY.value = Math.round(pos[1] || 0);
      inspScale.value = Math.abs(sc[1] || sc[0] || 1).toFixed(2);
      if (l.symbol_instance) {
        inspSymBox.style.display = 'grid';
        inspExpr.value = typeof l.symbol_instance.slots?.expression === 'string' ? l.symbol_instance.slots.expression : 'neutral';
        inspProp.value = typeof l.symbol_instance.slots?.prop === 'string' ? l.symbol_instance.slots.prop : 'none';
      } else { inspSymBox.style.display = 'none'; }
      if (l.text) {
        inspTextBox.style.display = 'flex';
        inspText.value = l.text.content || '';
      } else { inspTextBox.style.display = 'none'; }
    }
    function applyInspectorEdit() {
      const sh = getActiveShotForInspector();
      const l = (sh?.layers || []).find((x) => x.id === inspLayerSel.value);
      if (!l) return;
      l.transform = l.transform || { position: [0, 0], scale: [1, 1], rotation: 0, opacity: 1, z: 0 };
      const nx = parseFloat(inspX.value) || 0, ny = parseFloat(inspY.value) || 0;
      l.transform.position = [nx, ny];
      const signX = (Array.isArray(l.transform.scale) && l.transform.scale[0] < 0) ? -1 : 1;
      const ns = Math.max(0.1, parseFloat(inspScale.value) || 1);
      l.transform.scale = [Number((ns * signX).toFixed(3)), Number(ns.toFixed(3))];
      if (l.symbol_instance) {
        l.symbol_instance.slots = l.symbol_instance.slots || {};
        l.symbol_instance.slots.expression = inspExpr.value;
        l.symbol_instance.slots.prop = inspProp.value;
      }
      if (l.text) l.text.content = inspText.value;
      inspStatus.textContent = '已实时预览（未保存）';
      if (vfPlayer) vfPlayer.drawAt(vfPlayer.curTime);
    }
    inspectorBtn.addEventListener('click', () => {
      const show = inspectorDrawer.style.display === 'none';
      inspectorDrawer.style.display = show ? 'block' : 'none';
      if (show) refreshInspector();
    });
    inspCloseBtn.addEventListener('click', () => { inspectorDrawer.style.display = 'none'; });
    inspLayerSel.addEventListener('change', loadInspectorLayer);
    [inspX, inspY, inspScale, inspExpr, inspProp, inspText].forEach((el) => el.addEventListener('input', applyInspectorEdit));
    inspSaveBtn.addEventListener('click', async () => {
      const p = vfPlayer?.project || currentProject;
      if (!p) return;
      inspStatus.textContent = '保存中...';
      try {
        const res = await fetch('/api/save_project', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(p) });
        const d = await res.json();
        inspStatus.textContent = d.ok ? '✓ 已保存到本地工程' : ('失败: ' + (d.error || 'unknown'));
      } catch (e) { inspStatus.textContent = '保存出错'; }
    });
    const timeLabel = document.getElementById('timeLabel');
    const projectSelect = document.getElementById('projectSelect');
    const assetGrid = document.getElementById('assetGrid');
    const assetSearch = document.getElementById('assetSearch');
    const assetCount = document.getElementById('assetCount');
    const inspectorBody = document.getElementById('inspectorBody');
    const activeShotName = document.getElementById('activeShotName');
    const ruler = document.getElementById('ruler');
    const rulerTip = document.getElementById('rulerTip');
    const shotsLane = document.getElementById('shotsLane');
    const audioLane = document.getElementById('audioLane');
    const timelineWrap = document.getElementById('timelineWrap');
    const playhead = document.getElementById('playhead');
    const assetModal = document.getElementById('assetModal');
    const modalImg = document.getElementById('modalImg');
    const modalTitle = document.getElementById('modalTitle');
    const modalKind = document.getElementById('modalKind');
    const modalPath = document.getElementById('modalPath');
    const modalClose = document.getElementById('modalClose');

    const SVG_PLAY = '<path d="M8 5.14v13.72a1 1 0 0 0 1.53.85l11-6.86a1 1 0 0 0 0-1.7l-11-6.86A1 1 0 0 0 8 5.14z"/>';
    const SVG_PAUSE = '<rect x="6" y="4.5" width="4.2" height="15" rx="1.2"/><rect x="13.8" y="4.5" width="4.2" height="15" rx="1.2"/>';
    const SVG_VOL_ON = '<polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5" fill="currentColor" stroke="none"/><path d="M15.5 8.5a5 5 0 0 1 0 7"/><path d="M19 5a9.5 9.5 0 0 1 0 14"/>';
    const SVG_VOL_OFF = '<polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5" fill="currentColor" stroke="none"/><line x1="22" y1="9" x2="16" y2="15"/><line x1="16" y1="9" x2="22" y2="15"/>';
    const SVG_FS_ENTER = '<polyline points="15 3 21 3 21 9"/><polyline points="9 21 3 21 3 15"/><line x1="21" y1="3" x2="14" y2="10"/><line x1="3" y1="21" x2="10" y2="14"/>';
    const SVG_FS_EXIT = '<polyline points="4 14 10 14 10 20"/><polyline points="20 10 14 10 14 4"/><line x1="14" y1="10" x2="21" y2="3"/><line x1="3" y1="21" x2="10" y2="14"/>';

    function fmtTime(sec) {
      const s = Math.max(0, Number(sec) || 0);
      const m = Math.floor(s / 60);
      const r = s - m * 60;
      return `${String(m).padStart(2, '0')}:${r < 10 ? '0' : ''}${r.toFixed(1)}`;
    }

    let meta = { duration: 8, shots: [], assets: [], audio: [], canvas: { width: 1280, height: 720 } };
    let revision = 0;
    let currentTime = 0;
    let playing = false;
    let looping = true;
    let muted = false;
    let compareMode = false;
    let debugBones = false;
    const debugBonesBtn = document.getElementById('debugBonesBtn');
    debugBonesBtn.onclick = () => {
      debugBones = !debugBones;
      debugBonesBtn.classList.toggle('active', debugBones);
      if (unifiedPlayer && typeof unifiedPlayer.setDebugRig === 'function') {
        unifiedPlayer.setDebugRig(debugBones);
      }
      renderAt(currentTime);
    };
    let audioPlayers = [];
    const SPEEDS = [1, 1.25, 1.5, 2, 0.5];
    let speedIdx = 0;
    let speed = 1.0;
    let inFlight = false;
    let scrubbing = false;
    let lastTick = performance.now();

    function setPlayingUI(isPlaying) {
      playing = isPlaying;
      playIcon.innerHTML = playing ? SVG_PAUSE : SVG_PLAY;
      stageFrame.classList.toggle('paused', !playing);
    }

    function updateActiveShotUI(t) {
      const shots = meta.shots || [];
      if (!shots.length) { stageShotPill.textContent = '准备就绪'; return; }
      let activeIdx = 0;
      for (let i = 0; i < shots.length; i++) {
        if (t >= (shots[i].start || 0) - 0.001) activeIdx = i;
      }
      const s = shots[activeIdx];
      stageShotPill.textContent = `镜头 ${activeIdx + 1} / ${shots.length} · ${s.id}`;
      activeShotName.textContent = s.id;
      const clips = shotsLane.querySelectorAll('.clip');
      clips.forEach((c, idx) => c.classList.toggle('active-shot', idx === activeIdx));
    }

    function stepShot(delta) {
      const shots = meta.shots || [];
      if (!shots.length) return;
      let idx = 0;
      for (let i = 0; i < shots.length; i++) {
        if (currentTime >= (shots[i].start || 0) - 0.001) idx = i;
      }
      let nextIdx = idx + delta;
      if (delta < 0 && currentTime - (shots[idx].start || 0) > 0.35) nextIdx = idx;
      nextIdx = Math.max(0, Math.min(shots.length - 1, nextIdx));
      seekTo(shots[nextIdx].start || 0);
    }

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
      if (audioLane) {
        audioLane.innerHTML = '';
        const tracks = meta.audio || [];
        if (!tracks.length) {
          audioLane.innerHTML = '<div style="font-size:10.5px;color:var(--muted);line-height:22px;padding:0 10px;">音频轨：暂无音轨</div>';
        } else {
          for (const tr of tracks) {
            const clip = document.createElement('div');
            const kind = tr.kind || 'sfx';
            const cls = kind === 'voice' ? 'audio-voice' : kind === 'bgm' ? 'audio-bgm' : 'audio-sfx';
            const dur = tr.duration || (kind === 'bgm' ? Math.max(1, meta.duration - (tr.start || 0)) : 2.5);
            clip.className = `clip ${cls}`;
            clip.style.left = `${((tr.start || 0) / meta.duration) * 100}%`;
            clip.style.width = `${Math.min(100, (dur / meta.duration) * 100)}%`;
            clip.title = `${tr.label || tr.id} (${kind})`;
            clip.innerHTML = `<span>${tr.label || tr.id}</span>`;
            clip.onclick = (e) => { e.stopPropagation(); seekTo(tr.start || 0); };
            audioLane.appendChild(clip);
          }
        }
      }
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
      let voiceActive = false;
      for (const item of audioPlayers) {
        if (item.kind !== 'voice') continue;
        const effRate = Math.max(0.5, Math.min(2.0, item.rate || 1));
        const local = timeNow - item.start;
        const naturalDur = isFinite(item.el.duration) && item.el.duration > 0 ? (item.el.duration / effRate) : (item.duration || 999);
        const maxDur = Math.max(item.duration || 0, naturalDur);
        if (local >= -0.05 && local <= maxDur + 0.15) { voiceActive = true; break; }
      }
      for (const item of audioPlayers) {
        item.el.muted = muted;
        const effRate = Math.max(0.5, Math.min(2.0, item.rate || 1));
        const local = timeNow - item.start;
        const naturalDur = isFinite(item.el.duration) && item.el.duration > 0 ? (item.el.duration / effRate) : (item.duration || 999);
        const maxDur = item.loop ? meta.duration : Math.max(item.duration || 0, naturalDur);
        if (isPlaying && local >= 0 && local < maxDur && !muted) {
          let vol = item.baseVolume;
          if (item.fadeIn > 0 && local < item.fadeIn) vol *= Math.max(0, local / item.fadeIn);
          if (item.fadeOut > 0 && maxDur - local < item.fadeOut) vol *= Math.max(0, (maxDur - local) / item.fadeOut);
          if (item.kind === 'bgm' && voiceActive) vol *= 0.28;
          item.el.volume = Math.max(0, Math.min(1, vol));
          const mediaPos = local * effRate;
          const targetT = (item.loop && isFinite(item.el.duration) && item.el.duration > 0.2)
            ? (mediaPos % item.el.duration) : mediaPos;
          const driftTol = item.el.paused ? 0.08 : 0.45;
          if (Math.abs(item.el.currentTime - targetT) > driftTol) {
            try { item.el.currentTime = targetT; } catch (_) {}
          }
          item.el.playbackRate = Math.max(0.5, Math.min(2.0, speed * effRate));
          if (item.el.paused && !item.el.ended) item.el.play().catch(() => {});
        } else if (!item.el.paused) {
          item.el.pause();
        }
      }
    }

    function applyProjectMeta(data) {
      meta = data.project;
      if (meta?.canvas?.width && meta?.canvas?.height && stageCanvas) {
        stageCanvas.width = meta.canvas.width;
        stageCanvas.height = meta.canvas.height;
      }
      if (unifiedPlayer) { unifiedPlayer.load(meta, 0); unifiedPlayer.pause(); }
      if (typeof data.revision === 'number') revision = data.revision;
      audioPlayers.forEach(p => p.el.pause());
      const tracks = meta.audio || [];
      const masterTrack = tracks.find(tr => tr.kind === 'master');
      const activeTracks = masterTrack ? [masterTrack] : tracks;
      audioPlayers = activeTracks.map(tr => {
        const el = new Audio(`/api/audio?id=${encodeURIComponent(tr.id)}`);
        el.preload = 'auto';
        el.loop = !!tr.loop;
        const baseVolume = Math.max(0, Math.min(1, tr.volume ?? 1.0));
        el.volume = baseVolume;
        return {
          id: tr.id,
          kind: tr.kind || 'sfx',
          start: tr.start || 0,
          duration: tr.duration || 0,
          fadeIn: tr.fade_in || 0,
          fadeOut: tr.fade_out || 0,
          loop: !!tr.loop,
          rate: tr.rate || 1,
          baseVolume,
          el
        };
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
      setPlayingUI(false);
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
      setPlayingUI(false);
      currentTime = Math.max(0, Math.min(meta.duration, t));
      syncAudio(false, currentTime);
      renderAt(currentTime);
    }

    let unifiedPlayer = null;
    function canUseFastVectorCanvas() {
      return meta && (!meta.assets || meta.assets.length === 0) && !compareMode;
    }
    function drawFastVectorFrame(t) {
      if (!meta || !meta.shots || !meta.shots.length) return;
      if (!unifiedPlayer) {
        unifiedPlayer = new VectorFilmPlayer(stageCanvas, (_t, _dur, shotId) => {
          if (shotId) activeShotName.textContent = shotId;
        });
        unifiedPlayer.setMuted(true);
        if (typeof unifiedPlayer.setDebugRig === 'function') unifiedPlayer.setDebugRig(debugBones);
        unifiedPlayer.load(meta, t);
        unifiedPlayer.pause();
      } else {
        unifiedPlayer.drawAt(t);
      }
    }

    async function renderAt(t) {
      const dur = Math.max(0.001, meta.duration || 1);
      playhead.style.left = `${(t / dur) * 100}%`;
      timeLabel.innerHTML = `<strong>${fmtTime(t)}</strong> / ${fmtTime(meta.duration)}`;
      updateActiveShotUI(t);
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

    function updateRulerTip(e) {
      const rect = timelineWrap.getBoundingClientRect();
      const ratio = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
      const t = ratio * (meta.duration || 0);
      const shots = meta.shots || [];
      let label = fmtTime(t);
      for (const s of shots) {
        if (t >= (s.start || 0) && t <= (s.start || 0) + (s.duration || 0)) {
          label = `${fmtTime(t)} · ${s.id}`;
          break;
        }
      }
      rulerTip.textContent = label;
      rulerTip.style.left = `${Math.max(40, Math.min(rect.width - 40, e.clientX - rect.left))}px`;
      rulerTip.classList.add('show');
    }

    ruler.addEventListener('mousedown', (e) => { scrubbing = true; scrubFromMouse(e); });
    ruler.addEventListener('mousemove', updateRulerTip);
    ruler.addEventListener('mouseleave', () => { if (!scrubbing) rulerTip.classList.remove('show'); });
    window.addEventListener('mousemove', (e) => { if (scrubbing) { scrubFromMouse(e); updateRulerTip(e); } });
    window.addEventListener('mouseup', () => { scrubbing = false; rulerTip.classList.remove('show'); });

    function loop(now) {
      if (playing) {
        const dt = ((now - lastTick) / 1000) * speed;
        currentTime += dt;
        if (currentTime > meta.duration) {
          if (looping) currentTime = 0;
          else { currentTime = meta.duration; setPlayingUI(false); syncAudio(false, currentTime); }
        }
        syncAudio(playing, currentTime);
        renderAt(currentTime);
      }
      lastTick = now;
      requestAnimationFrame(loop);
    }

    function togglePlay() {
      if (!playing && currentTime >= meta.duration - 0.02) currentTime = 0;
      setPlayingUI(!playing);
      lastTick = performance.now();
      syncAudio(playing, currentTime);
    }

    function toggleMute() {
      muted = !muted;
      muteIcon.innerHTML = muted ? SVG_VOL_OFF : SVG_VOL_ON;
      muteBtn.classList.toggle('active', muted);
      syncAudio(playing, currentTime);
    }

    function toggleFullscreen() {
      if (!document.fullscreenElement) monitorEl.requestFullscreen?.().catch(() => {});
      else document.exitFullscreen?.().catch(() => {});
    }

    document.addEventListener('fullscreenchange', () => {
      fsIcon.innerHTML = document.fullscreenElement ? SVG_FS_EXIT : SVG_FS_ENTER;
      fsBtn.classList.toggle('active', !!document.fullscreenElement);
    });

    assetSearch.oninput = (e) => renderAssets(e.target.value);
    playBtn.onclick = togglePlay;
    stageCenterPlay.onclick = (e) => { e.stopPropagation(); togglePlay(); };
    stageFrame.onclick = togglePlay;
    stageFrame.ondblclick = toggleFullscreen;
    startBtn.onclick = () => seekTo(0);
    endBtn.onclick = () => seekTo(meta.duration);
    prevShotBtn.onclick = () => stepShot(-1);
    nextShotBtn.onclick = () => stepShot(1);
    prevBtn.onclick = () => seekTo(currentTime - 1.0);
    nextBtn.onclick = () => seekTo(currentTime + 1.0);
    muteBtn.onclick = toggleMute;
    fsBtn.onclick = toggleFullscreen;
    loopBtn.onclick = () => { looping = !looping; loopBtn.classList.toggle('active', looping); };
    speedBtn.onclick = () => {
      speedIdx = (speedIdx + 1) % SPEEDS.length;
      speed = SPEEDS[speedIdx];
      speedBtn.textContent = `${speed}x`;
      syncAudio(playing, currentTime);
    };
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
      else if (fmt === 'vf') expHint.textContent = 'VF01 类 SWF 超小二进制包，配合 <vf-player src="demo.vf"> 一行嵌入网页';
      else if (fmt === 'mp4') expHint.textContent = '通用高清视频格式，支持音画同步导出';
      else if (fmt === 'webm') expHint.textContent = '轻量化网页视频格式';
      else if (fmt === 'lottie') expHint.textContent = '标准 Lottie 矢量动效文件';
      else if (fmt === 'swf') expHint.textContent = '标准 CWS 压缩 SWF v10 纯矢量动画文件';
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

      // Video track metadata (with BT.709 nclx colr box for accurate cross-platform colors)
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
      const colr = mp4Box('colr', strBytes('nclx'), u16be(1), u16be(1), u16be(1), new Uint8Array([0]));
      const avc1 = mp4Box('avc1',
        new Uint8Array(6), u16be(1), new Uint8Array(16), u16be(width), u16be(height),
        u32be(0x00480000), u32be(0x00480000), u32be(0), u16be(1),
        new Uint8Array(32), u16be(0x0018), u16be(0xffff),
        mp4Box('avcC', avcC), colr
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

      let aParts = null;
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
        aParts = { aTkhd, aMdhd, aHdlr, smhd, aStsd, aStts, aStsc, aStsz };
      }

      // FastStart two-pass layout: place moov before mdat for instant web streaming playback
      function buildMoov(vOff, aOff) {
        const vStco = mp4FullBox('stco', 0, 0, u32be(1), u32be(vOff));
        const vTrak = mp4Box('trak', vTkhd, mp4Box('mdia', vMdhd, vHdlr, mp4Box('minf', vmhd, dinf, mp4Box('stbl', vStsd, vStts, vStss, vStsc, vStsz, vStco))));
        const moovParts = [mvhd, vTrak];
        if (aParts) {
          const aStco = mp4FullBox('stco', 0, 0, u32be(1), u32be(aOff));
          const aTrak = mp4Box('trak', aParts.aTkhd, mp4Box('mdia', aParts.aMdhd, aParts.aHdlr, mp4Box('minf', aParts.smhd, dinf, mp4Box('stbl', aParts.aStsd, aParts.aStts, aParts.aStsc, aParts.aStsz, aStco))));
          moovParts.push(aTrak);
        }
        return mp4Box('moov', ...moovParts);
      }

      const probeMoov = buildMoov(0, 0);
      const vOffset = ftyp.byteLength + probeMoov.byteLength + 8;
      const aOffset = vOffset + vData.byteLength;
      const moov = buildMoov(vOffset, aOffset);
      return new Blob([ftyp, moov, mdat], { type: 'video/mp4' });
    }

    async function renderOfflineMasterAudio(duration, sampleRate = 48000) {
      const tracks = meta.audio || [];
      if (!tracks.length || typeof OfflineAudioContext === 'undefined') return null;
      const totalSamples = Math.max(1, Math.ceil(duration * sampleRate));
      const offline = new OfflineAudioContext(2, totalSamples, sampleRate);
      const bgmBus = offline.createGain();
      bgmBus.gain.setValueAtTime(1.0, 0);
      bgmBus.connect(offline.destination);

      const decoded = [];
      for (const tr of tracks) {
        try {
          const res = await fetch(`/api/audio?id=${encodeURIComponent(tr.id)}`);
          if (!res.ok) continue;
          const abuf = await offline.decodeAudioData(await res.arrayBuffer());
          decoded.push({ tr, abuf });
        } catch (_) {}
      }
      if (!decoded.length) return null;

      // Auto-duck BGM (-11.5dB) whenever any voice track is speaking
      const voiceSpans = [];
      for (const { tr, abuf } of decoded) {
        if ((tr.kind || '') === 'voice') {
          const st = Math.max(0, tr.start || 0);
          const dur = tr.duration > 0 ? Math.min(tr.duration, abuf.duration) : abuf.duration;
          voiceSpans.push([st, Math.min(duration, st + dur)]);
        }
      }
      voiceSpans.sort((a, b) => a[0] - b[0]);
      const merged = [];
      for (const sp of voiceSpans) {
        if (!merged.length || sp[0] > merged[merged.length - 1][1] + 0.35) merged.push([...sp]);
        else merged[merged.length - 1][1] = Math.max(merged[merged.length - 1][1], sp[1]);
      }
      for (const [st, en] of merged) {
        const duckIn = Math.max(0, st - 0.12);
        const duckOut = Math.min(duration, en + 0.28);
        bgmBus.gain.setValueAtTime(1.0, duckIn);
        bgmBus.gain.linearRampToValueAtTime(0.27, Math.min(duration, st + 0.06));
        bgmBus.gain.setValueAtTime(0.27, Math.min(duration, en));
        bgmBus.gain.linearRampToValueAtTime(1.0, duckOut);
      }

      for (const { tr, abuf } of decoded) {
        const src = offline.createBufferSource();
        src.buffer = abuf;
        src.loop = !!tr.loop;
        if (tr.rate && tr.rate > 0.25 && tr.rate < 4) src.playbackRate.value = tr.rate;
        if (tr.detune) src.detune.value = tr.detune;
        const g = offline.createGain();
        const baseVol = Math.max(0, Math.min(2, tr.volume ?? 1.0));
        const st = Math.max(0, tr.start || 0);
        const playDur = tr.duration > 0 ? tr.duration : (tr.loop ? Math.max(0.1, duration - st) : abuf.duration);
        const en = Math.min(duration, st + playDur);
        g.gain.setValueAtTime(tr.fade_in > 0 ? 0.0001 : baseVol, st);
        if (tr.fade_in > 0) g.gain.linearRampToValueAtTime(baseVol, Math.min(en, st + tr.fade_in));
        if (tr.fade_out > 0 && en - tr.fade_out > st) {
          g.gain.setValueAtTime(baseVol, en - tr.fade_out);
          g.gain.linearRampToValueAtTime(0.0001, en);
        }
        let head = src;
        if (tr.lowpass && tr.lowpass > 80) {
          const lp = offline.createBiquadFilter();
          lp.type = 'lowpass';
          lp.frequency.value = tr.lowpass;
          head.connect(lp);
          head = lp;
        }
        head.connect(g);
        const dest = (tr.kind === 'bgm') ? bgmBus : offline.destination;
        g.connect(dest);
        src.start(st, 0, Math.max(0.05, en - st));
      }
      return await offline.startRendering();
    }

    async function exportMp4WebCodecs(rawW, rawH, fps, bitrate, withAudio, qp = 27) {
      const width = rawW & ~1;
      const height = rawH & ~1;
      // Scale fallback VBR bitrate proportionally to pixel area relative to 720p
      const areaScale = Math.max(0.35, Math.min(1.8, (width * height) / (1280 * 720)));
      const scaledBitrate = Math.round(bitrate * areaScale);
      const codecs = ['avc1.640028', 'avc1.4d0028', 'avc1.420028', 'avc1.42001f'];
      let chosen = null;
      let useQuantizer = false;
      for (const codec of codecs) {
        const qpCfg = { codec, width, height, framerate: fps, bitrateMode: 'quantizer', latencyMode: 'quality', avc: { format: 'avc' } };
        const supQp = await VideoEncoder.isConfigSupported(qpCfg).catch(() => null);
        if (supQp && supQp.supported) { chosen = qpCfg; useQuantizer = true; break; }
      }
      if (!chosen) {
        for (const codec of codecs) {
          const qualityCfg = { codec, width, height, bitrate: scaledBitrate, framerate: fps, bitrateMode: 'variable', latencyMode: 'quality', avc: { format: 'avc' } };
          const supQ = await VideoEncoder.isConfigSupported(qualityCfg).catch(() => null);
          if (supQ && supQ.supported) { chosen = qualityCfg; break; }
          const basicCfg = { codec, width, height, bitrate: scaledBitrate, framerate: fps, avc: { format: 'avc' } };
          const supB = await VideoEncoder.isConfigSupported(basicCfg).catch(() => null);
          if (supB && supB.supported) { chosen = basicCfg; break; }
        }
      }
      if (!chosen) return null;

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
      const useUnifiedVec = canUseFastVectorCanvas() && typeof VectorFilmPlayer !== 'undefined';
      let vecCanvas = null, vecPlayer = null;
      if (useUnifiedVec) {
        vecCanvas = document.createElement('canvas');
        vecCanvas.width = meta.canvas?.width || width;
        vecCanvas.height = meta.canvas?.height || height;
        vecPlayer = new VectorFilmPlayer(vecCanvas);
        vecPlayer.setMuted(true);
        vecPlayer.load(meta, 0);
        vecPlayer.pause();
        if (typeof vecPlayer.waitForImages === 'function') await vecPlayer.waitForImages();
      }
      const zeroCopyVec = !!(vecPlayer && vecCanvas.width === width && vecCanvas.height === height);

      // Shot-aware keyframes: force I-frame at every shot cut, relax intra-shot GOP to 8s
      const shotKeyFrames = new Set([0]);
      for (const s of (meta.shots || [])) {
        shotKeyFrames.add(Math.max(0, Math.round((s.start || 0) * fps)));
      }
      const maxGop = Math.max(48, Math.round(fps * 8));
      let framesSinceKey = maxGop;

      // VFR duplicate-frame detector (64x36 thumbnail diff) — merges static frames to 0 bytes
      const diffW = 64, diffH = 36;
      const diffCanvas = document.createElement('canvas');
      diffCanvas.width = diffW;
      diffCanvas.height = diffH;
      const diffCtx = diffCanvas.getContext('2d', { willReadFrequently: true });
      let prevThumb = null;
      const sampleDurs = [];
      let mergedStaticFrames = 0;

      const totalFrames = Math.max(1, Math.round(meta.duration * fps));
      for (let i = 0; i < totalFrames; i++) {
        if (exportAbort) { if (vecPlayer) vecPlayer.destroy(); venc.close(); throw new Error('已取消导出'); }
        const t = Math.min(meta.duration, i / fps);
        let srcCanvas = off;
        if (vecPlayer) {
          vecPlayer.drawAt(t);
          if (zeroCopyVec) {
            srcCanvas = vecCanvas;
          } else {
            octx.clearRect(0, 0, width, height);
            octx.drawImage(vecCanvas, 0, 0, width, height);
          }
        } else {
          octx.clearRect(0, 0, width, height);
          const r = await fetch(`/api/frame?t=${t.toFixed(3)}`);
          if (!r.ok) throw new Error('渲染帧失败');
          const bmp = await createImageBitmap(await r.blob());
          octx.drawImage(bmp, 0, 0, width, height);
          bmp.close();
        }
        diffCtx.clearRect(0, 0, diffW, diffH);
        diffCtx.drawImage(srcCanvas, 0, 0, diffW, diffH);
        const curThumb = diffCtx.getImageData(0, 0, diffW, diffH).data;
        let isStaticDup = false;
        if (prevThumb && !shotKeyFrames.has(i) && sampleDurs.length > 0 && framesSinceKey < maxGop) {
          let changed = 0;
          const maxAllowed = Math.floor(diffW * diffH * 0.003);
          for (let p = 0; p < curThumb.length; p += 4) {
            if (Math.abs(curThumb[p] - prevThumb[p]) > 3 ||
                Math.abs(curThumb[p + 1] - prevThumb[p + 1]) > 3 ||
                Math.abs(curThumb[p + 2] - prevThumb[p + 2]) > 3) {
              if (++changed > maxAllowed) break;
            }
          }
          if (changed <= maxAllowed) isStaticDup = true;
        }
        if (isStaticDup) {
          sampleDurs[sampleDurs.length - 1] += frameDur90k;
          mergedStaticFrames++;
        } else {
          prevThumb = new Uint8ClampedArray(curThumb);
          sampleDurs.push(frameDur90k);
          const isKey = shotKeyFrames.has(i) || framesSinceKey >= maxGop;
          framesSinceKey = isKey ? 1 : (framesSinceKey + 1);
          const vf = new VideoFrame(srcCanvas, { timestamp: i * frameDurUs, duration: frameDurUs });
          const encOpts = useQuantizer ? { keyFrame: isKey, avc: { quantizer: qp } } : { keyFrame: isKey };
          venc.encode(vf, encOpts);
          vf.close();
          while (venc.encodeQueueSize > 6) await new Promise(res => setTimeout(res, 8));
        }
        setExpProgress(((i + 1) / totalFrames) * 84, `正在渲染并编码第 ${i + 1} / ${totalFrames} 帧...`);
        await new Promise(res => setTimeout(res, 0));
      }
      if (vecPlayer) vecPlayer.destroy();
      await venc.flush();
      venc.close();
      if (!avcC || vSamples.length === 0) throw new Error('WebCodecs 未生成有效 H.264 数据');
      for (let k = 0; k < vSamples.length && k < sampleDurs.length; k++) {
        vSamples[k].dur = sampleDurs[k];
      }

      // Multi-track offline mix (Voice + Auto-Ducked BGM + SFX) -> 192kbps AAC
      const aSamples = [];
      let aSampleRate = 48000, aChannels = 2, aAsc = null;
      if (withAudio && typeof AudioEncoder !== 'undefined' && Array.isArray(meta.audio) && meta.audio.length > 0) {
        try {
          setExpProgress(88, '正在离线混音（配音 + BGM闪避 + 音效）并编码 AAC...');
          const abuf = await renderOfflineMasterAudio(meta.duration, 48000);
          if (abuf) {
            aSampleRate = abuf.sampleRate;
            aChannels = Math.min(2, abuf.numberOfChannels);
            const aCfg = { codec: 'mp4a.40.2', sampleRate: aSampleRate, numberOfChannels: aChannels, bitrate: 64000 };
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
                if (exportAbort) { aenc.close(); throw new Error('已取消导出'); }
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
          }
        } catch (_) {}
      }

      setExpProgress(96, '正在封装 FastStart 标准 MP4 容器...');
      const blob = muxMp4(width, height, fps, vSamples, avcC, aSamples, aSampleRate, aChannels, aAsc);
      downloadBlob(blob, `${meta.project}.mp4`);
      const vfrTag = mergedStaticFrames > 0 ? ` · VFR 合并 ${mergedStaticFrames} 静止帧` : '';
      return { sizeBytes: blob.size, mode: (useQuantizer ? `QP ${qp}` : `${(scaledBitrate / 1e3).toFixed(0)}kbps VBR`) + vfrTag };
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
      const bitrate = parseInt(expBitrate.value, 10) || 480000;
      const qp = parseInt(expBitrate.selectedOptions?.[0]?.dataset?.qp || '27', 10) || 27;
      const includeAudio = expAudio.checked ? '1' : '0';
      let reqW = meta.canvas.width, reqH = meta.canvas.height;
      let resParams = '';
      if (expRes.value && expRes.value !== 'orig') {
        const parts = expRes.value.split('x');
        reqW = parseInt(parts[0], 10) || reqW;
        reqH = parseInt(parts[1], 10) || reqH;
        resParams = `&w=${reqW}&h=${reqH}`;
      }

      setPlayingUI(false);
      syncAudio(false, currentTime);
      exportingNow = true;
      exportAbort = false;
      expStartBtn.disabled = true;
      expStartBtn.textContent = '导出中...';
      try {
        if (fmt === 'mp4' && !serverHasFfmpeg && typeof VideoEncoder !== 'undefined') {
          setExpProgress(2, '正在准备导出 MP4...');
          const res = await exportMp4WebCodecs(reqW, reqH, fps, bitrate, expAudio.checked, qp);
          if (res) {
            const mb = (res.sizeBytes / (1024 * 1024)).toFixed(2);
            setExpProgress(100, `导出完成（${mb} MB · ${res.mode}），已开始下载！`);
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
      const tag = document.activeElement?.tagName;
      if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return;
      if (e.code === 'Space') { e.preventDefault(); togglePlay(); }
      else if (e.code === 'ArrowLeft') { e.preventDefault(); seekTo(currentTime - (e.shiftKey ? (1 / 24) : 1.0)); }
      else if (e.code === 'ArrowRight') { e.preventDefault(); seekTo(currentTime + (e.shiftKey ? (1 / 24) : 1.0)); }
      else if (e.key === '[') { e.preventDefault(); stepShot(-1); }
      else if (e.key === ']') { e.preventDefault(); stepShot(1); }
      else if (e.key === 'm' || e.key === 'M') { e.preventDefault(); toggleMute(); }
      else if (e.key === 'l' || e.key === 'L') { e.preventDefault(); loopBtn.click(); }
      else if (e.key === 'f' || e.key === 'F') { e.preventDefault(); toggleFullscreen(); }
      else if (e.code === 'Home') { e.preventDefault(); seekTo(0); }
      else if (e.code === 'End') { e.preventDefault(); seekTo(meta.duration); }
    });

    loadMeta();
    requestAnimationFrame(loop);

    // Engine Live Profiler, State Machine Monitor & WebAudio Multi-Bus HUD
    (function initProfilerHud() {
      const btn = document.getElementById('profilerBtn');
      if (!btn) return;
      const hud = document.createElement('div');
      hud.id = 'vfProfilerHud';
      hud.style.cssText = 'display:none;position:fixed;top:56px;right:14px;width:290px;background:rgba(13,17,28,0.95);border:1px solid rgba(99,102,241,0.45);border-radius:12px;padding:12px 14px;z-index:120;color:#e2e8f0;font-size:12px;box-shadow:0 16px 40px rgba(0,0,0,0.6);backdrop-filter:blur(10px);';
      hud.innerHTML = `
        <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:8px;font-weight:700;color:#93c5fd;">
          <span>⚡ Engine Profiler &amp; Mixer</span>
          <button id="profClose" style="background:none;border:none;color:#94a3b8;cursor:pointer;font-size:14px;">✕</button>
        </div>
        <div id="profMetrics" style="display:grid;grid-template-columns:1fr 1fr;gap:6px;margin-bottom:10px;font-family:Consolas,monospace;"></div>
        <div style="margin-bottom:8px;border-top:1px solid rgba(148,163,184,0.16);padding-top:8px;">
          <div style="color:#94a3b8;margin-bottom:4px;">WebAudio 分轨总线 (BGM / SFX / Voice)</div>
          <label style="display:flex;align-items:center;gap:6px;margin-bottom:4px;"><span style="width:42px;">BGM</span><input id="busBgm" type="range" min="0" max="1.5" step="0.05" value="1" style="flex:1;"></label>
          <label style="display:flex;align-items:center;gap:6px;margin-bottom:4px;"><span style="width:42px;">SFX</span><input id="busSfx" type="range" min="0" max="1.5" step="0.05" value="1" style="flex:1;"></label>
          <label style="display:flex;align-items:center;gap:6px;"><span style="width:42px;">Voice</span><input id="busVoice" type="range" min="0" max="1.5" step="0.05" value="1" style="flex:1;"></label>
        </div>
        <div style="border-top:1px solid rgba(148,163,184,0.16);padding-top:8px;">
          <div style="color:#94a3b8;margin-bottom:4px;">StateMachine / VF-Action 变量</div>
          <pre id="profVars" style="margin:0;max-height:110px;overflow:auto;background:#070a12;padding:6px;border-radius:6px;font-size:11px;color:#a5b4fc;">{}</pre>
        </div>
      `;
      document.body.appendChild(hud);
      let open = false;
      const toggle = () => {
        open = !open;
        hud.style.display = open ? 'block' : 'none';
        btn.classList.toggle('active', open);
      };
      btn.onclick = toggle;
      hud.querySelector('#profClose').onclick = toggle;
      const bindBus = (id, bus) => {
        hud.querySelector(id).oninput = (e) => {
          if (typeof vfPlayer !== 'undefined' && vfPlayer && vfPlayer.setBusVolume) {
            vfPlayer.setBusVolume(bus, Number(e.target.value));
          }
        };
      };
      bindBus('#busBgm', 'bgm');
      bindBus('#busSfx', 'sfx');
      bindBus('#busVoice', 'voice');
      setInterval(() => {
        if (!open) return;
        const stats = (typeof vfPlayer !== 'undefined' && vfPlayer && vfPlayer.getProfilerStats)
          ? vfPlayer.getProfilerStats()
          : { fps: 0, frameMs: 0, activeLayers: 0, activeState: {}, vars: {} };
        hud.querySelector('#profMetrics').innerHTML =
          `<div>FPS: <b style="color:#34d399">${stats.fps}</b></div>` +
          `<div>Frame: <b>${stats.frameMs}ms</b></div>` +
          `<div>Layers: <b>${stats.activeLayers}</b></div>` +
          `<div>States: <b>${Object.keys(stats.activeState || {}).length}</b></div>`;
        hud.querySelector('#profVars').textContent = JSON.stringify({
          states: stats.activeState,
          vars: stats.vars,
        }, null, 2);
      }, 250);
    })();
    window.__vfStudio = {
      getPlayer: () => (typeof vfPlayer !== 'undefined' ? vfPlayer : null),
      getProject: () => (typeof vfPlayer !== 'undefined' && vfPlayer?.project) ? vfPlayer.project : (typeof meta !== 'undefined' ? meta : null),
      getTime: () => (typeof currentTime !== 'undefined' ? currentTime : (vfPlayer?.curTime || 0)),
      seek: (t) => { if (typeof seekTo === 'function') seekTo(t); else if (vfPlayer) vfPlayer.seek(t); },
    };
  </script>
  <script src="/runtime/studio-visual-editor.js"></script>
  <script src="/runtime/studio-pro-timeline.js"></script>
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

fn resolve_productions_root(base_dir: &Path) -> Option<PathBuf> {
    let fname = base_dir.file_name().and_then(|n| n.to_str());
    if fname == Some("05-master") {
        base_dir.parent().and_then(|p| p.parent()).map(|p| p.to_path_buf())
    } else if base_dir
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        == Some("outputs")
    {
        base_dir.parent().map(|p| p.to_path_buf())
    } else {
        None
    }
}

fn discover_projects(base_dir: &Path) -> Vec<serde_json::Value> {
    let mut list = Vec::new();
    if let Some(root) = resolve_productions_root(base_dir) {
        if let Ok(prods) = fs::read_dir(&root) {
            for prod in prods.flatten() {
                let p = prod.path();
                if p.is_dir() {
                    let master_dir = p.join("05-master");
                    if master_dir.is_dir() {
                        scan_dir_projects(base_dir, &master_dir, &mut list);
                    } else {
                        scan_dir_projects(base_dir, &p, &mut list);
                    }
                }
            }
        }
    } else {
        scan_dir_projects(base_dir, base_dir, &mut list);
    }
    list.sort_by(|a, b| a.0.cmp(&b.0));
    list.into_iter().map(|(_, v)| v).collect()
}

fn project_key_for_path(base_dir: &Path, path: &Path) -> String {
    if let Some(root) = resolve_productions_root(base_dir) {
        if let Ok(rel) = path.strip_prefix(&root) {
            return rel.to_string_lossy().replace('\\', "/");
        }
    }
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_string()
}

fn scan_dir_projects(base_dir: &Path, dir: &Path, list: &mut Vec<(String, serde_json::Value)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) == Some("json") {
            if let Ok(text) = fs::read_to_string(&p) {
                if let Ok(proj) = serde_json::from_str::<Project>(&text) {
                    if proj.validate().is_ok() {
                        let key = project_key_for_path(base_dir, &p);
                        list.push((
                            key.clone(),
                            serde_json::json!({
                                "file": key,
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
    let safe_len = content_len.min(64 * 1024 * 1024);
    let mut body_bytes = vec![0u8; safe_len];
    if safe_len > 0 {
        reader.read_exact(&mut body_bytes)?;
    }

    if path == "/" {
        write_response(
            &mut stream,
            "200 OK",
            "text/html; charset=utf-8",
            VIEWER_HTML.as_bytes(),
        )?;
    } else if path == "/runtime/vectorfilm-player.js" {
        write_response(&mut stream, "200 OK", "application/javascript; charset=utf-8", UNIFIED_PLAYER_RUNTIME_JS.as_bytes())?;
    } else if path == "/runtime/studio-visual-editor.js" {
        write_response(&mut stream, "200 OK", "application/javascript; charset=utf-8", STUDIO_VISUAL_EDITOR_JS.as_bytes())?;
    } else if path == "/runtime/studio-pro-timeline.js" {
        write_response(&mut stream, "200 OK", "application/javascript; charset=utf-8", STUDIO_PRO_TIMELINE_JS.as_bytes())?;
    } else if path.starts_with("/api/file?") {
        let query = path.split_once('?').map(|(_, q)| q).unwrap_or("");
        let rel_raw = parse_query_param(query, "path").unwrap_or_default();
        let rel = percent_decode(&rel_raw);
        if rel.is_empty() || rel.contains("..") || rel.starts_with('/') || rel.starts_with('\\') || rel.contains(':') {
            write_response(&mut stream, "400 Bad Request", "text/plain", b"invalid path")?;
        } else {
            let candidate = base_dir.join(&rel);
            let target = if candidate.exists() { candidate } else { PathBuf::from(&rel) };
            match fs::read(&target) {
                Ok(bytes) => {
                    let mime = match target.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
                        "png" => "image/png",
                        "webp" => "image/webp",
                        "jpg" | "jpeg" => "image/jpeg",
                        "svg" => "image/svg+xml",
                        "gif" => "image/gif",
                        _ => "application/octet-stream",
                    };
                    write_response(&mut stream, "200 OK", mime, &bytes)?;
                }
                Err(_) => write_response(&mut stream, "404 Not Found", "text/plain", b"file not found")?,
            }
        }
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
        let raw_val = load_lossless_project_json(active_file.as_deref(), project);
        let resp = start_async_export_job(project, raw_val, base_dir, query, override_size);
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
            "swf" => ("swf", "application/x-shockwave-flash"),
            "vf" => ("vf", "application/octet-stream"),
            "html" => ("html", "text/html; charset=utf-8"),
            _ => ("mp4", "video/mp4"),
        };
        let tmp_path = std::env::temp_dir().join(format!("vectorfilm_studio_{stamp}.{ext}"));
        let export_res = match fmt.as_str() {
            "gif" => vectorfilm_export::export_gif(project, renderer, fps, &tmp_path, req_size)
                .map_err(|e| e.to_string()),
            "lottie" => vectorfilm_export::export_lottie(project, fps, &tmp_path)
                .map_err(|e| e.to_string()),
            "swf" => {
                #[cfg(feature = "plugin-swf")]
                {
                    vectorfilm_plugin_swf::export_swf(project, fps, &tmp_path)
                        .map(|s| s.frames)
                        .map_err(|e| e.to_string())
                }
                #[cfg(not(feature = "plugin-swf"))]
                {
                    Err("SWF plugin is not enabled (rebuild with --features plugin-swf)".to_string())
                }
            }
            "vf" => {
                let raw_val = load_lossless_project_json(active_file.as_deref(), project);
                vectorfilm_export::export_vf(&raw_val, base_dir, fps, &tmp_path)
                    .map(|s| s.frames)
                    .map_err(|e| e.to_string())
            }
            "html" => {
                let raw_val = load_lossless_project_json(active_file.as_deref(), project);
                vectorfilm_export::export_web_bundle_json(&raw_val, base_dir, fps, &tmp_path)
                    .map_err(|e| e.to_string())
            }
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
            .map(|p| project_key_for_path(base_dir, p))
            .unwrap_or_default();
        let raw_val = load_lossless_project_json(active_file.as_deref(), project);
        let payload = serde_json::json!({
            "backend": renderer.backend_name(),
            "revision": *revision,
            "can_undo": !undo_stack.is_empty(),
            "active_file": active_name,
            "projects": discover_projects(base_dir),
            "project": raw_val
        });
        let json = serde_json::to_vec(&payload).unwrap_or_else(|_| b"{}".to_vec());
        write_response(&mut stream, "200 OK", "application/json", &json)?;
    } else if method == "POST" && path == "/api/switch_project" {
        let val: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap_or_default();
        let fname = val["file"].as_str().unwrap_or("");
        let target = if let Some(root) = resolve_productions_root(base_dir) {
            if !fname.contains("..") && fname.contains('/') {
                root.join(fname)
            } else {
                base_dir.join(Path::new(fname).file_name().unwrap_or_default())
            }
        } else {
            base_dir.join(Path::new(fname).file_name().unwrap_or_default())
        };
        let resp = if let Ok(text) = fs::read_to_string(&target) {
            if let Ok(parsed) = serde_json::from_str::<Project>(&text) {
                if parsed.validate().is_ok() {
                    let raw_val: serde_json::Value = serde_json::from_str(&text)
                        .unwrap_or_else(|_| serde_json::to_value(&parsed).unwrap_or_default());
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
                        "project": raw_val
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
    } else if method == "POST" && path == "/api/save_project" {
        let resp = if let Some(ref target_path) = *active_file {
            if let Ok(parsed) = serde_json::from_slice::<Project>(&body_bytes) {
                if parsed.validate().is_ok() {
                    let bak_path = target_path.with_extension("json.bak");
                    if !bak_path.exists() {
                        let _ = fs::copy(target_path, &bak_path);
                    }
                    let pretty = serde_json::from_slice::<serde_json::Value>(&body_bytes)
                        .ok()
                        .and_then(|v| serde_json::to_string_pretty(&v).ok())
                        .unwrap_or_else(|| String::from_utf8_lossy(&body_bytes).to_string());
                    if fs::write(target_path, pretty).is_ok() {
                        *project = parsed;
                        renderer.clear_cache();
                        *revision = revision.wrapping_add(1);
                        serde_json::json!({ "ok": true, "revision": *revision })
                    } else {
                        serde_json::json!({ "ok": false, "error": "failed to write project file" })
                    }
                } else {
                    serde_json::json!({ "ok": false, "error": "project validation failed" })
                }
            } else {
                serde_json::json!({ "ok": false, "error": "invalid project json" })
            }
        } else {
            serde_json::json!({ "ok": false, "error": "no active project file" })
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
                let active_dir = active_file.as_deref().and_then(|p| p.parent()).unwrap_or(base_dir);
                let audio_path = active_dir.join(&track.source);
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

fn load_lossless_project_json(active_file: Option<&Path>, fallback: &Project) -> serde_json::Value {
    if let Some(p) = active_file {
        if let Ok(text) = fs::read_to_string(p) {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) {
                return val;
            }
        }
    }
    serde_json::to_value(fallback).unwrap_or_default()
}

fn start_async_export_job(
    project: &Project,
    raw_project: serde_json::Value,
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
        "swf" => ("swf", "application/x-shockwave-flash"),
        "vf" => ("vf", "application/octet-stream"),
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
    let raw_clone = raw_project;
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
            "swf" => {
                #[cfg(feature = "plugin-swf")]
                {
                    set_export_state("running", 35, "正在编码 CWS 压缩 SWF 矢量动画...");
                    vectorfilm_plugin_swf::export_swf(&proj_clone, fps, &tmp_path)
                        .map(|s| s.frames)
                        .map_err(|e| e.to_string())
                }
                #[cfg(not(feature = "plugin-swf"))]
                {
                    Err("SWF plugin is not enabled (rebuild with --features plugin-swf)".to_string())
                }
            }
            "vf" => {
                set_export_state("running", 35, "正在打包 VF01 原生二进制矢量包...");
                vectorfilm_export::export_vf(&raw_clone, &base_clone, fps, &tmp_path)
                    .map(|s| s.frames)
                    .map_err(|e| e.to_string())
            }
            "html" => {
                set_export_state("running", 35, "正在打包 60fps 纯矢量 HTML5...");
                vectorfilm_export::export_web_bundle_json(&raw_clone, &base_clone, fps, &tmp_path)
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
