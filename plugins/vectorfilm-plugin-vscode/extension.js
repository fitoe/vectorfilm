'use strict';

const fs = require('fs');
const path = require('path');

function buildPreviewHtml(title, sceneJsonText) {
  const safeJson = JSON.stringify(sceneJsonText || '{}');
  return `<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <title>${title}</title>
  <style>
    body { margin: 0; background: #0b0f19; color: #e2e8f0; font-family: system-ui, sans-serif; display: flex; flex-direction: column; height: 100vh; }
    .toolbar { display: flex; align-items: center; gap: 10px; padding: 8px 14px; background: #111827; border-bottom: 1px solid #1f2937; font-size: 12px; }
    .toolbar button { background: #2563eb; color: #fff; border: none; border-radius: 6px; padding: 4px 10px; cursor: pointer; }
    .toolbar input[type=range] { flex: 1; }
    .stage { flex: 1; display: flex; align-items: center; justify-content: center; overflow: hidden; }
    canvas { background: #0f172a; box-shadow: 0 10px 30px rgba(0,0,0,0.45); max-width: 96%; max-height: 92%; }
  </style>
</head>
<body>
  <div class="toolbar">
    <strong>VectorFilm Preview</strong>
    <button id="toggle">Pause</button>
    <input id="scrubber" type="range" min="0" max="5" step="0.01" value="0" />
    <span id="timecode">0.00s</span>
  </div>
  <div class="stage"><canvas id="cv" width="960" height="540"></canvas></div>
  <script>
    const cv = document.getElementById('cv');
    const ctx = cv.getContext('2d');
    const toggleBtn = document.getElementById('toggle');
    const scrubber = document.getElementById('scrubber');
    const timecode = document.getElementById('timecode');
    let project = null;
    let playing = true;
    let t = 0;
    let last = performance.now();

    function loadText(txt) {
      try {
        project = JSON.parse(txt);
        cv.width = project.width || 960;
        cv.height = project.height || 540;
        const dur = (project.scenes && project.scenes[0] && project.scenes[0].duration) || 5;
        scrubber.max = String(dur);
      } catch (e) {
        project = null;
      }
    }

    function render(now) {
      const dt = Math.min(0.1, (now - last) / 1000);
      last = now;
      const dur = Number(scrubber.max) || 5;
      if (playing) {
        t = (t + dt) % dur;
        scrubber.value = t.toFixed(2);
      }
      timecode.textContent = t.toFixed(2) + 's';
      ctx.fillStyle = (project && project.background) || '#0f172a';
      ctx.fillRect(0, 0, cv.width, cv.height);
      if (project && Array.isArray(project.scenes) && project.scenes[0]) {
        const layers = project.scenes[0].layers || [];
        ctx.fillStyle = '#94a3b8';
        ctx.font = '14px monospace';
        ctx.fillText((project.title || 'VectorFilm') + ' — ' + layers.length + ' layers @ ' + t.toFixed(2) + 's', 16, 28);
      }
      requestAnimationFrame(render);
    }

    toggleBtn.addEventListener('click', () => {
      playing = !playing;
      toggleBtn.textContent = playing ? 'Pause' : 'Play';
    });
    scrubber.addEventListener('input', () => {
      t = Number(scrubber.value) || 0;
    });
    window.addEventListener('message', (ev) => {
      if (ev.data && ev.data.type === 'update') loadText(ev.data.text);
    });

    loadText(${safeJson});
    requestAnimationFrame(render);
  </script>
</body>
</html>`;
}

function activate(context) {
  const vscode = require('vscode');
  let activePanel = null;

  const openPreview = (uri) => {
    const editor = vscode.window.activeTextEditor;
    const targetUri = uri || (editor && editor.document.uri);
    if (!targetUri) {
      vscode.window.showWarningMessage('Open a VectorFilm .json or .vf file first.');
      return;
    }
    const filePath = targetUri.fsPath;
    const text = fs.existsSync(filePath) ? fs.readFileSync(filePath, 'utf8') : '{}';
    const title = `VectorFilm: ${path.basename(filePath)}`;

    if (!activePanel) {
      activePanel = vscode.window.createWebviewPanel(
        'vectorfilmPreview',
        title,
        vscode.ViewColumn.Beside,
        { enableScripts: true }
      );
      activePanel.onDidDispose(() => {
        activePanel = null;
      });
    } else {
      activePanel.title = title;
      activePanel.reveal(vscode.ViewColumn.Beside);
    }
    activePanel.webview.html = buildPreviewHtml(title, text);
  };

  context.subscriptions.push(
    vscode.commands.registerCommand('vectorfilm.preview', openPreview),
    vscode.workspace.onDidSaveTextDocument((doc) => {
      if (activePanel && (doc.fileName.endsWith('.json') || doc.fileName.endsWith('.vf'))) {
        activePanel.webview.postMessage({ type: 'update', text: doc.getText() });
      }
    })
  );
}

function deactivate() {}

module.exports = {
  activate,
  deactivate,
  buildPreviewHtml
};
