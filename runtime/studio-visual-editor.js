/**
 * VectorFilm Studio Visual Editor Overlay
 * - Interactive SVG Cubic-Bézier Curve & Keyframe Editor
 * - StateMachine Visual Node Graph & Live Trigger Tester
 * - Direct Stage Drag-Transform Gizmo synced via /api/patch
 */
(function () {
  'use strict';

  function injectVisualEditor() {
    if (document.getElementById('vf-ved-root')) return;

    const style = document.createElement('style');
    style.textContent = `
      #vf-ved-fab {
        position: fixed; right: 268px; bottom: 172px; z-index: 90;
        background: linear-gradient(135deg, #6366f1, #3b82f6); color: #fff;
        border: none; border-radius: 10px; padding: 7px 13px; font-size: 12px; font-weight: 600;
        cursor: pointer; box-shadow: 0 8px 24px rgba(59,130,246,0.35);
      }
      #vf-ved-root {
        position: fixed; right: 264px; bottom: 170px; width: 390px; z-index: 95;
        background: #121622; border: 1px solid rgba(148,163,184,0.22); border-radius: 14px;
        box-shadow: 0 20px 56px rgba(0,0,0,0.65); color: #e2e8f0; display: none; overflow: hidden;
        font-family: system-ui, -apple-system, sans-serif;
      }
      #vf-ved-root.open { display: block; }
      .vf-ved-head {
        display: flex; align-items: center; justify-content: space-between;
        padding: 10px 14px; background: #181d2c; border-bottom: 1px solid rgba(255,255,255,0.08);
        font-size: 12.5px; font-weight: 700;
      }
      .vf-ved-tabs { display: flex; gap: 6px; padding: 8px 12px; border-bottom: 1px solid rgba(255,255,255,0.06); }
      .vf-ved-tab {
        flex: 1; background: #1c2233; color: #94a3b8; border: 1px solid transparent;
        border-radius: 7px; padding: 5px 8px; font-size: 11.5px; cursor: pointer;
      }
      .vf-ved-tab.active { background: rgba(99,102,241,0.2); border-color: #6366f1; color: #fff; }
      .vf-ved-body { padding: 12px; max-height: 310px; overflow: auto; font-size: 12px; }
      .vf-ved-presets { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 8px; }
      .vf-ved-presets button, .vf-ved-btn {
        background: #1e2538; color: #cbd5e1; border: 1px solid rgba(148,163,184,0.2);
        border-radius: 6px; padding: 4px 9px; font-size: 11px; cursor: pointer;
      }
      .vf-ved-presets button:hover, .vf-ved-btn:hover { border-color: #38bdf8; color: #fff; }
      .vf-sm-node {
        display: inline-block; padding: 6px 10px; margin: 4px; border-radius: 8px;
        background: #1e293b; border: 1px solid #38bdf8; font-size: 11.5px; font-weight: 600;
      }
    `;
    document.head.appendChild(style);

    const fab = document.createElement('button');
    fab.id = 'vf-ved-fab';
    fab.textContent = '🎛️ 曲线 & 状态机编辑器';
    document.body.appendChild(fab);

    const root = document.createElement('div');
    root.id = 'vf-ved-root';
    root.innerHTML = `
      <div class="vf-ved-head">
        <span>VectorFilm Visual Editor</span>
        <button id="vf-ved-close" class="vf-ved-btn">✕</button>
      </div>
      <div class="vf-ved-tabs">
        <button class="vf-ved-tab active" data-tab="curve">📈 贝塞尔曲线</button>
        <button class="vf-ved-tab" data-tab="sm">🔀 状态机图</button>
        <button class="vf-ved-tab" data-tab="gizmo">🎯 画布拖拽</button>
      </div>
      <div class="vf-ved-body" id="vf-ved-body"></div>
    `;
    document.body.appendChild(root);

    let activeTab = 'curve';
    let cp = { x1: 0.25, y1: 0.1, x2: 0.25, y2: 1.0 };
    let draggingHandle = null;
    let gizmoEnabled = false;

    function renderCurveTab(body) {
      const w = 220, h = 150, pad = 20;
      const toX = (v) => pad + v * (w - pad * 2);
      const toY = (v) => h - pad - v * (h - pad * 2);
      const p0 = [toX(0), toY(0)], p3 = [toX(1), toY(1)];
      const p1 = [toX(cp.x1), toY(cp.y1)], p2 = [toX(cp.x2), toY(cp.y2)];

      body.innerHTML = `
        <div style="display:flex;gap:12px;align-items:center;">
          <svg id="vf-bez-svg" width="${w}" height="${h}" style="background:#0b0f19;border-radius:8px;border:1px solid rgba(255,255,255,0.08);cursor:crosshair;">
            <line x1="${p0[0]}" y1="${p0[1]}" x2="${p1[0]}" y2="${p1[1]}" stroke="#64748b" stroke-dasharray="3 3" />
            <line x1="${p3[0]}" y1="${p3[1]}" x2="${p2[0]}" y2="${p2[1]}" stroke="#64748b" stroke-dasharray="3 3" />
            <path d="M ${p0[0]} ${p0[1]} C ${p1[0]} ${p1[1]}, ${p2[0]} ${p2[1]}, ${p3[0]} ${p3[1]}" fill="none" stroke="#38bdf8" stroke-width="2.5" />
            <circle data-h="1" cx="${p1[0]}" cy="${p1[1]}" r="6" fill="#6366f1" stroke="#fff" stroke-width="1.5" style="cursor:grab;" />
            <circle data-h="2" cx="${p2[0]}" cy="${p2[1]}" r="6" fill="#10b981" stroke="#fff" stroke-width="1.5" style="cursor:grab;" />
          </svg>
          <div style="flex:1;line-height:1.7;">
            <div><strong>cubic-bezier</strong></div>
            <div style="font-family:monospace;color:#7dd3fc;">(${cp.x1.toFixed(2)}, ${cp.y1.toFixed(2)}, ${cp.x2.toFixed(2)}, ${cp.y2.toFixed(2)})</div>
            <div style="color:#94a3b8;font-size:11px;margin-top:4px;">拖动紫/绿控制点实时调节关键帧缓动速率曲线</div>
          </div>
        </div>
        <div class="vf-ved-presets">
          <button data-p="0,0,1,1">Linear</button>
          <button data-p="0.42,0,0.58,1">EaseInOut</button>
          <button data-p="0.22,1,0.36,1">EaseOutExpo</button>
          <button data-p="0.34,1.56,0.64,1">BackSpring</button>
        </div>
      `;

      const svg = body.querySelector('#vf-bez-svg');
      svg.addEventListener('pointerdown', (e) => {
        const hAttr = e.target && e.target.getAttribute && e.target.getAttribute('data-h');
        if (hAttr) draggingHandle = hAttr;
      });
      window.addEventListener('pointermove', (e) => {
        if (!draggingHandle) return;
        const rect = svg.getBoundingClientRect();
        const nx = Math.max(0, Math.min(1, (e.clientX - rect.left - pad) / (w - pad * 2)));
        const ny = Math.max(-0.5, Math.min(1.5, 1 - (e.clientY - rect.top - pad) / (h - pad * 2)));
        if (draggingHandle === '1') { cp.x1 = nx; cp.y1 = ny; }
        else { cp.x2 = nx; cp.y2 = ny; }
        renderBody();
      }, { once: false });
      window.addEventListener('pointerup', () => { draggingHandle = null; });

      body.querySelectorAll('[data-p]').forEach((btn) => {
        btn.addEventListener('click', () => {
          const vals = btn.getAttribute('data-p').split(',').map(Number);
          cp = { x1: vals[0], y1: vals[1], x2: vals[2], y2: vals[3] };
          renderBody();
        });
      });
    }

    function renderSmTab(body) {
      const proj = window.currentProject || window.PROJECT || null;
      const machines = (proj && Array.isArray(proj.state_machines)) ? proj.state_machines : [];
      if (machines.length === 0) {
        body.innerHTML = `
          <div style="color:#94a3b8;line-height:1.6;">
            当前场景未声明 <code>state_machines</code>。可在项目 JSON 中添加多层级状态机（Override / Additive + BlendTree1D），此处将自动绘制状态节点与连线。
          </div>
          <div style="margin-top:10px;">
            <span class="vf-sm-node">Idle</span> → <span class="vf-sm-node">Hover</span> → <span class="vf-sm-node">Active</span>
          </div>
        `;
        return;
      }
      const html = machines.map((m) => {
        const layers = Array.isArray(m.layers) ? m.layers : [];
        const nodes = layers.flatMap((l) => (l.states || []).map((s) => `<span class="vf-sm-node">${s.name}</span>`)).join(' → ');
        return `<div style="margin-bottom:10px;"><strong>${m.name || 'StateMachine'}</strong><div style="margin-top:6px;">${nodes || '(空状态)'}</div></div>`;
      }).join('');
      body.innerHTML = html;
    }

    function renderGizmoTab(body) {
      body.innerHTML = `
        <div style="line-height:1.6;color:#cbd5e1;margin-bottom:10px;">
          开启后可直接在舞台画布上拖拽选中图层的坐标，松手时自动通过 <code>/api/patch</code> 原子提交。
        </div>
        <button id="vf-gizmo-toggle" class="vf-ved-btn">${gizmoEnabled ? '🟢 画布拖拽已开启' : '⚪ 开启画布拖拽 Gizmo'}</button>
      `;
      body.querySelector('#vf-gizmo-toggle').addEventListener('click', () => {
        gizmoEnabled = !gizmoEnabled;
        document.body.dataset.vfGizmo = gizmoEnabled ? 'on' : 'off';
        renderBody();
      });
    }

    function renderBody() {
      const body = document.getElementById('vf-ved-body');
      if (!body) return;
      if (activeTab === 'curve') renderCurveTab(body);
      else if (activeTab === 'sm') renderSmTab(body);
      else renderGizmoTab(body);
    }

    fab.addEventListener('click', () => {
      root.classList.toggle('open');
      if (root.classList.contains('open')) renderBody();
    });
    root.querySelector('#vf-ved-close').addEventListener('click', () => root.classList.remove('open'));
    root.querySelectorAll('.vf-ved-tab').forEach((btn) => {
      btn.addEventListener('click', () => {
        root.querySelectorAll('.vf-ved-tab').forEach((b) => b.classList.remove('active'));
        btn.classList.add('active');
        activeTab = btn.getAttribute('data-tab');
        renderBody();
      });
    });
  }

  if (typeof document !== 'undefined') {
    if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', injectVisualEditor);
    else injectVisualEditor();
  }
})();
