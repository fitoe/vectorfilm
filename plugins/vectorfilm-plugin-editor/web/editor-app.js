(function () {
  'use strict';

  const canvas = document.getElementById('stage');
  const ctx = canvas.getContext('2d');
  const layerList = document.getElementById('layerList');
  const objCount = document.getElementById('objCount');
  const propInfo = document.getElementById('propInfo');
  const statusTool = document.getElementById('statusTool');
  const statusCoord = document.getElementById('statusCoord');
  const fillInput = document.getElementById('fillColor');
  const strokeInput = document.getElementById('strokeColor');
  const strokeWidthInput = document.getElementById('strokeWidth');

  const RULER = 22;
  let tool = 'select';
  let zoom = 1.0;
  let panX = 120;
  let panY = 80;
  let nextId = 1;
  let objects = [];
  let selectedIds = [];
  let undoStack = [];
  let redoStack = [];
  let snapGuides = [];

  let dragState = null;
  let penDraft = null;
  let freehandPts = null;

  function pushHistory() {
    undoStack.push(JSON.stringify(objects));
    if (undoStack.length > 100) undoStack.shift();
    redoStack = [];
  }

  function worldToScreen(wx, wy) {
    return [RULER + panX + wx * zoom, RULER + panY + wy * zoom];
  }
  function screenToWorld(sx, sy) {
    return [(sx - RULER - panX) / zoom, (sy - RULER - panY) / zoom];
  }

  function makeRectNodes(x, y, w, h) {
    return [
      { a: [x, y], i: [x, y], o: [x, y] },
      { a: [x + w, y], i: [x + w, y], o: [x + w, y] },
      { a: [x + w, y + h], i: [x + w, y + h], o: [x + w, y + h] },
      { a: [x, y + h], i: [x, y + h], o: [x, y + h] }
    ];
  }

  function makeEllipseNodes(cx, cy, rx, ry) {
    const kx = rx * 0.5522848;
    const ky = ry * 0.5522848;
    return [
      { a: [cx + rx, cy], i: [cx + rx, cy - ky], o: [cx + rx, cy + ky] },
      { a: [cx, cy + ry], i: [cx + kx, cy + ry], o: [cx - kx, cy + ry] },
      { a: [cx - rx, cy], i: [cx - rx, cy + ky], o: [cx - rx, cy - ky] },
      { a: [cx, cy - ry], i: [cx - kx, cy - ry], o: [cx + kx, cy - ry] }
    ];
  }

  function makeStarNodes(cx, cy, r, pts) {
    const out = [];
    const total = pts * 2;
    for (let k = 0; k < total; k++) {
      const ang = -Math.PI / 2 + (k * Math.PI * 2) / total;
      const rad = k % 2 === 1 ? r * 0.45 : r;
      const p = [cx + Math.cos(ang) * rad, cy + Math.sin(ang) * rad];
      out.push({ a: p, i: p.slice(), o: p.slice() });
    }
    return out;
  }

  function getBounds(obj) {
    let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
    if (obj.type === 'text') {
      return [obj.x, obj.y - obj.fontSize, obj.x + obj.content.length * obj.fontSize * 0.65, obj.y];
    }
    for (const n of obj.nodes) {
      x0 = Math.min(x0, n.a[0]); y0 = Math.min(y0, n.a[1]);
      x1 = Math.max(x1, n.a[0]); y1 = Math.max(y1, n.a[1]);
    }
    return isFinite(x0) ? [x0, y0, x1, y1] : [0, 0, 0, 0];
  }

  function translateObj(obj, dx, dy) {
    if (obj.type === 'text') { obj.x += dx; obj.y += dy; return; }
    for (const n of obj.nodes) {
      n.a[0] += dx; n.a[1] += dy;
      n.i[0] += dx; n.i[1] += dy;
      n.o[0] += dx; n.o[1] += dy;
    }
  }

  function smartSnap(wx, wy, excludeIds) {
    let bx = wx, by = wy, dx = 8 / zoom, dy = 8 / zoom;
    let gx = null, gy = null;
    for (const obj of objects) {
      if (excludeIds.includes(obj.id)) continue;
      const [x0, y0, x1, y1] = getBounds(obj);
      const cx = (x0 + x1) / 2, cy = (y0 + y1) / 2;
      for (const c of [x0, cx, x1]) {
        if (Math.abs(c - wx) < dx) { dx = Math.abs(c - wx); bx = c; gx = c; }
      }
      for (const c of [y0, cy, y1]) {
        if (Math.abs(c - wy) < dy) { dy = Math.abs(c - wy); by = c; gy = c; }
      }
    }
    snapGuides = [];
    if (gx !== null) snapGuides.push({ v: true, c: gx });
    if (gy !== null) snapGuides.push({ v: false, c: gy });
    return [bx, by];
  }

  function nodesToSvgD(nodes, closed) {
    if (!nodes.length) return '';
    let d = `M ${nodes[0].a[0].toFixed(2)} ${nodes[0].a[1].toFixed(2)}`;
    const count = closed ? nodes.length : nodes.length - 1;
    for (let k = 0; k < count; k++) {
      const a = nodes[k], b = nodes[(k + 1) % nodes.length];
      d += ` C ${a.o[0].toFixed(2)} ${a.o[1].toFixed(2)}, ${b.i[0].toFixed(2)} ${b.i[1].toFixed(2)}, ${b.a[0].toFixed(2)} ${b.a[1].toFixed(2)}`;
    }
    return closed ? `${d} Z` : d;
  }

  function drawPathObj(obj) {
    if (obj.type === 'text') {
      ctx.fillStyle = obj.fill;
      ctx.font = `600 ${obj.fontSize}px system-ui, sans-serif`;
      ctx.fillText(obj.content, obj.x, obj.y);
      return;
    }
    if (!obj.nodes.length) return;
    ctx.beginPath();
    ctx.moveTo(obj.nodes[0].a[0], obj.nodes[0].a[1]);
    const count = obj.closed ? obj.nodes.length : obj.nodes.length - 1;
    for (let k = 0; k < count; k++) {
      const a = obj.nodes[k], b = obj.nodes[(k + 1) % obj.nodes.length];
      ctx.bezierCurveTo(a.o[0], a.o[1], b.i[0], b.i[1], b.a[0], b.a[1]);
    }
    if (obj.closed) ctx.closePath();
    if (obj.fill && obj.fill !== 'none') { ctx.fillStyle = obj.fill; ctx.fill(); }
    if (obj.stroke && obj.strokeWidth > 0) {
      ctx.strokeStyle = obj.stroke; ctx.lineWidth = obj.strokeWidth; ctx.stroke();
    }
  }

  function renderRulers(w, h) {
    ctx.fillStyle = '#151a24';
    ctx.fillRect(0, 0, w, RULER);
    ctx.fillRect(0, 0, RULER, h);
    ctx.strokeStyle = 'rgba(148,163,184,0.28)';
    ctx.fillStyle = '#94a3b8';
    ctx.font = '10px monospace';
    const step = zoom < 0.5 ? 200 : zoom > 2 ? 25 : 50;
    const startX = Math.floor(-panX / zoom / step) * step;
    for (let wx = startX; wx < (w - panX) / zoom; wx += step) {
      const sx = RULER + panX + wx * zoom;
      if (sx < RULER) continue;
      ctx.beginPath(); ctx.moveTo(sx, 12); ctx.lineTo(sx, RULER); ctx.stroke();
      ctx.fillText(String(wx), sx + 2, 10);
    }
    const startY = Math.floor(-panY / zoom / step) * step;
    for (let wy = startY; wy < (h - panY) / zoom; wy += step) {
      const sy = RULER + panY + wy * zoom;
      if (sy < RULER) continue;
      ctx.beginPath(); ctx.moveTo(12, sy); ctx.lineTo(RULER, sy); ctx.stroke();
    }
    ctx.fillStyle = '#1e2534';
    ctx.fillRect(0, 0, RULER, RULER);
  }

  function render() {
    const rect = canvas.parentElement.getBoundingClientRect();
    const dpr = window.devicePixelRatio || 1;
    if (canvas.width !== Math.round(rect.width * dpr) || canvas.height !== Math.round(rect.height * dpr)) {
      canvas.width = Math.round(rect.width * dpr);
      canvas.height = Math.round(rect.height * dpr);
    }
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.fillStyle = '#0b0e15';
    ctx.fillRect(0, 0, rect.width, rect.height);

    ctx.save();
    ctx.beginPath();
    ctx.rect(RULER, RULER, rect.width - RULER, rect.height - RULER);
    ctx.clip();
    ctx.translate(RULER + panX, RULER + panY);
    ctx.scale(zoom, zoom);

    // Artboard page
    ctx.fillStyle = '#111622';
    ctx.fillRect(0, 0, 960, 540);
    ctx.strokeStyle = 'rgba(148,163,184,0.22)';
    ctx.lineWidth = 1 / zoom;
    ctx.strokeRect(0, 0, 960, 540);

    // Subtle grid
    ctx.strokeStyle = 'rgba(148,163,184,0.06)';
    for (let gx = 40; gx < 960; gx += 40) {
      ctx.beginPath(); ctx.moveTo(gx, 0); ctx.lineTo(gx, 540); ctx.stroke();
    }
    for (let gy = 40; gy < 540; gy += 40) {
      ctx.beginPath(); ctx.moveTo(0, gy); ctx.lineTo(960, gy); ctx.stroke();
    }

    for (const obj of objects) {
      if (!obj.visible) continue;
      drawPathObj(obj);
    }

    if (penDraft) drawPathObj(penDraft);

    // Selection bounds & Bezier node handles
    for (const id of selectedIds) {
      const obj = objects.find((o) => o.id === id);
      if (!obj) continue;
      const [x0, y0, x1, y1] = getBounds(obj);
      ctx.strokeStyle = '#38bdf8';
      ctx.lineWidth = 1.2 / zoom;
      ctx.setLineDash([4 / zoom, 3 / zoom]);
      ctx.strokeRect(x0, y0, x1 - x0, y1 - y0);
      ctx.setLineDash([]);

      if (tool === 'node' && obj.type === 'path') {
        const r = 4.5 / zoom;
        for (const n of obj.nodes) {
          ctx.strokeStyle = '#64748b';
          ctx.lineWidth = 1 / zoom;
          ctx.beginPath();
          ctx.moveTo(n.i[0], n.i[1]); ctx.lineTo(n.a[0], n.a[1]); ctx.lineTo(n.o[0], n.o[1]);
          ctx.stroke();
          ctx.fillStyle = '#10b981';
          ctx.beginPath(); ctx.arc(n.i[0], n.i[1], r * 0.8, 0, Math.PI * 2); ctx.fill();
          ctx.beginPath(); ctx.arc(n.o[0], n.o[1], r * 0.8, 0, Math.PI * 2); ctx.fill();
          ctx.fillStyle = '#fff';
          ctx.strokeStyle = '#3b82f6';
          ctx.fillRect(n.a[0] - r, n.a[1] - r, r * 2, r * 2);
          ctx.strokeRect(n.a[0] - r, n.a[1] - r, r * 2, r * 2);
        }
      }
    }

    // Smart snapping guides
    ctx.strokeStyle = '#f43f5e';
    ctx.lineWidth = 1 / zoom;
    for (const g of snapGuides) {
      ctx.beginPath();
      if (g.v) { ctx.moveTo(g.c, -1000); ctx.lineTo(g.c, 2000); }
      else { ctx.moveTo(-1000, g.c); ctx.lineTo(2000, g.c); }
      ctx.stroke();
    }

    ctx.restore();
    renderRulers(rect.width, rect.height);
  }

  function syncSidebar() {
    objCount.textContent = String(objects.length);
    layerList.innerHTML = '';
    for (let i = objects.length - 1; i >= 0; i--) {
      const obj = objects[i];
      const el = document.createElement('div');
      el.className = 'layer-item' + (selectedIds.includes(obj.id) ? ' sel' : '');
      el.innerHTML = `<span>${obj.name}</span><span style="color:#64748b">${obj.type}</span>`;
      el.onclick = () => { selectedIds = [obj.id]; syncSidebar(); render(); };
      layerList.appendChild(el);
    }
    if (selectedIds.length === 1) {
      const obj = objects.find((o) => o.id === selectedIds[0]);
      if (obj) {
        const [x0, y0, x1, y1] = getBounds(obj);
        propInfo.textContent = `${obj.name} | X:${x0.toFixed(1)} Y:${y0.toFixed(1)} W:${(x1 - x0).toFixed(1)} H:${(y1 - y0).toFixed(1)}`;
      }
    } else {
      propInfo.textContent = `已选中 ${selectedIds.length} 个对象`;
    }
  }

  function setTool(next) {
    tool = next;
    penDraft = null;
    document.querySelectorAll('.tool-btn').forEach((b) => {
      b.classList.toggle('active', b.dataset.tool === next);
    });
    statusTool.textContent = `工具: ${next}`;
    render();
  }

  document.querySelectorAll('.tool-btn').forEach((b) => {
    b.addEventListener('click', () => setTool(b.dataset.tool));
  });

  canvas.addEventListener('wheel', (e) => {
    e.preventDefault();
    const r = canvas.getBoundingClientRect();
    const sx = e.clientX - r.left, sy = e.clientY - r.top;
    const [wx, wy] = screenToWorld(sx, sy);
    const factor = e.deltaY < 0 ? 1.12 : 0.89;
    zoom = Math.max(0.15, Math.min(8.0, zoom * factor));
    panX = sx - RULER - wx * zoom;
    panY = sy - RULER - wy * zoom;
    statusCoord.textContent = `X: ${wx.toFixed(1)}  Y: ${wy.toFixed(1)}  |  缩放: ${Math.round(zoom * 100)}%`;
    render();
  }, { passive: false });

  canvas.addEventListener('pointerdown', (e) => {
    const r = canvas.getBoundingClientRect();
    const sx = e.clientX - r.left, sy = e.clientY - r.top;
    const [wx, wy] = screenToWorld(sx, sy);

    if (tool === 'pan' || e.button === 1) {
      dragState = { mode: 'pan', sx, sy, ox: panX, oy: panY };
      return;
    }

    if (tool === 'node' && selectedIds.length === 1) {
      const obj = objects.find((o) => o.id === selectedIds[0]);
      if (obj && obj.type === 'path') {
        const hitR = 9 / zoom;
        for (let idx = 0; idx < obj.nodes.length; idx++) {
          const n = obj.nodes[idx];
          if (Math.hypot(n.a[0] - wx, n.a[1] - wy) < hitR) {
            pushHistory();
            dragState = { mode: 'node-a', obj, idx };
            return;
          }
          if (Math.hypot(n.i[0] - wx, n.i[1] - wy) < hitR) {
            pushHistory();
            dragState = { mode: 'node-i', obj, idx };
            return;
          }
          if (Math.hypot(n.o[0] - wx, n.o[1] - wy) < hitR) {
            pushHistory();
            dragState = { mode: 'node-o', obj, idx };
            return;
          }
        }
      }
    }

    if (tool === 'select') {
      let hit = null;
      for (let i = objects.length - 1; i >= 0; i--) {
        const [x0, y0, x1, y1] = getBounds(objects[i]);
        if (wx >= x0 - 4 && wx <= x1 + 4 && wy >= y0 - 4 && wy <= y1 + 4) { hit = objects[i]; break; }
      }
      if (hit) {
        if (e.shiftKey) {
          if (!selectedIds.includes(hit.id)) selectedIds.push(hit.id);
        } else if (!selectedIds.includes(hit.id)) {
          selectedIds = [hit.id];
        }
        pushHistory();
        dragState = { mode: 'move', lx: wx, ly: wy };
      } else {
        selectedIds = [];
      }
      syncSidebar();
      render();
      return;
    }

    if (tool === 'pen') {
      if (!penDraft) {
        penDraft = {
          id: `path_${nextId++}`, name: `曲线 ${nextId - 1}`, type: 'path', closed: false,
          fill: 'none', stroke: strokeInput.value, strokeWidth: Number(strokeWidthInput.value) || 2,
          visible: true, nodes: []
        };
      }
      penDraft.nodes.push({ a: [wx, wy], i: [wx, wy], o: [wx, wy] });
      dragState = { mode: 'pen-handle', idx: penDraft.nodes.length - 1 };
      render();
      return;
    }

    if (tool === 'text') {
      const content = window.prompt('输入矢量文字:', 'VectorFilm Draw');
      if (content) {
        pushHistory();
        const id = `text_${nextId++}`;
        objects.push({ id, name: content.slice(0, 10), type: 'text', x: wx, y: wy, content, fontSize: 34, fill: fillInput.value, stroke: 'none', strokeWidth: 0, visible: true });
        selectedIds = [id];
        syncSidebar(); render();
      }
      return;
    }

    if (tool === 'freehand') {
      pushHistory();
      freehandPts = [[wx, wy]];
      dragState = { mode: 'freehand' };
      return;
    }

    if (tool === 'rect' || tool === 'ellipse' || tool === 'star') {
      pushHistory();
      const id = `${tool}_${nextId++}`;
      const obj = {
        id, name: `${tool.toUpperCase()} ${nextId - 1}`, type: 'path', closed: true,
        fill: fillInput.value, stroke: strokeInput.value, strokeWidth: Number(strokeWidthInput.value) || 2,
        visible: true, nodes: makeRectNodes(wx, wy, 1, 1)
      };
      objects.push(obj);
      selectedIds = [id];
      dragState = { mode: 'draw', kind: tool, obj, ox: wx, oy: wy };
      syncSidebar(); render();
    }
  });

  canvas.addEventListener('pointermove', (e) => {
    const r = canvas.getBoundingClientRect();
    const sx = e.clientX - r.left, sy = e.clientY - r.top;
    const [wx, wy] = screenToWorld(sx, sy);
    statusCoord.textContent = `X: ${wx.toFixed(1)}  Y: ${wy.toFixed(1)}  |  缩放: ${Math.round(zoom * 100)}%`;
    if (!dragState) return;

    if (dragState.mode === 'pan') {
      panX = dragState.ox + (sx - dragState.sx);
      panY = dragState.oy + (sy - dragState.sy);
      render();
    } else if (dragState.mode === 'move') {
      const [snx, sny] = smartSnap(wx, wy, selectedIds);
      const dx = snx - dragState.lx, dy = sny - dragState.ly;
      dragState.lx = snx; dragState.ly = sny;
      for (const id of selectedIds) {
        const obj = objects.find((o) => o.id === id);
        if (obj) translateObj(obj, dx, dy);
      }
      syncSidebar(); render();
    } else if (dragState.mode === 'draw') {
      const { kind, obj, ox, oy } = dragState;
      const x = Math.min(ox, wx), y = Math.min(oy, wy);
      const w = Math.max(2, Math.abs(wx - ox)), h = Math.max(2, Math.abs(wy - oy));
      if (kind === 'rect') obj.nodes = makeRectNodes(x, y, w, h);
      else if (kind === 'ellipse') obj.nodes = makeEllipseNodes(x + w / 2, y + h / 2, w / 2, h / 2);
      else if (kind === 'star') obj.nodes = makeStarNodes(ox, oy, Math.hypot(wx - ox, wy - oy), 5);
      syncSidebar(); render();
    } else if (dragState.mode === 'node-a') {
      const n = dragState.obj.nodes[dragState.idx];
      const dx = wx - n.a[0], dy = wy - n.a[1];
      n.a = [wx, wy]; n.i[0] += dx; n.i[1] += dy; n.o[0] += dx; n.o[1] += dy;
      render();
    } else if (dragState.mode === 'node-i') {
      dragState.obj.nodes[dragState.idx].i = [wx, wy]; render();
    } else if (dragState.mode === 'node-o') {
      dragState.obj.nodes[dragState.idx].o = [wx, wy]; render();
    } else if (dragState.mode === 'pen-handle' && penDraft) {
      const n = penDraft.nodes[dragState.idx];
      n.o = [wx, wy];
      n.i = [2 * n.a[0] - wx, 2 * n.a[1] - wy];
      render();
    } else if (dragState.mode === 'freehand' && freehandPts) {
      const last = freehandPts[freehandPts.length - 1];
      if (Math.hypot(wx - last[0], wy - last[1]) > 6 / zoom) freehandPts.push([wx, wy]);
    }
  });

  window.addEventListener('pointerup', () => {
    if (dragState && dragState.mode === 'freehand' && freehandPts && freehandPts.length >= 2) {
      const nodes = freehandPts.map((p, idx, arr) => {
        const prev = arr[Math.max(0, idx - 1)], next = arr[Math.min(arr.length - 1, idx + 1)];
        const tx = (next[0] - prev[0]) / 6, ty = (next[1] - prev[1]) / 6;
        return { a: p, i: [p[0] - tx, p[1] - ty], o: [p[0] + tx, p[1] + ty] };
      });
      const id = `free_${nextId++}`;
      objects.push({
        id, name: `手绘 ${nextId - 1}`, type: 'path', closed: false,
        fill: 'none', stroke: strokeInput.value, strokeWidth: Number(strokeWidthInput.value) || 2,
        visible: true, nodes
      });
      selectedIds = [id];
      freehandPts = null;
      syncSidebar();
    }
    dragState = null;
    snapGuides = [];
    render();
  });

  window.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && penDraft && penDraft.nodes.length >= 2) {
      pushHistory();
      objects.push(penDraft);
      selectedIds = [penDraft.id];
      penDraft = null;
      syncSidebar(); render();
    } else if (e.key === 'Delete' || e.key === 'Backspace') {
      document.getElementById('btnDelete').click();
    } else if (e.ctrlKey && e.key.toLowerCase() === 'z') {
      document.getElementById('btnUndo').click();
    } else if (e.ctrlKey && e.key.toLowerCase() === 'y') {
      document.getElementById('btnRedo').click();
    } else if (!e.ctrlKey && !e.metaKey) {
      const map = { v: 'select', a: 'node', p: 'pen', r: 'rect', o: 'ellipse', s: 'star', f: 'freehand', t: 'text', h: 'pan' };
      if (map[e.key.toLowerCase()]) setTool(map[e.key.toLowerCase()]);
    }
  });

  document.getElementById('btnUndo').onclick = () => {
    if (!undoStack.length) return;
    redoStack.push(JSON.stringify(objects));
    objects = JSON.parse(undoStack.pop());
    selectedIds = [];
    syncSidebar(); render();
  };
  document.getElementById('btnRedo').onclick = () => {
    if (!redoStack.length) return;
    undoStack.push(JSON.stringify(objects));
    objects = JSON.parse(redoStack.pop());
    selectedIds = [];
    syncSidebar(); render();
  };
  document.getElementById('btnDelete').onclick = () => {
    if (!selectedIds.length) return;
    pushHistory();
    objects = objects.filter((o) => !selectedIds.includes(o.id));
    selectedIds = [];
    syncSidebar(); render();
  };
  document.getElementById('btnAlignL').onclick = () => {
    if (selectedIds.length < 2) return;
    pushHistory();
    const sel = objects.filter((o) => selectedIds.includes(o.id));
    const minX = Math.min(...sel.map((o) => getBounds(o)[0]));
    sel.forEach((o) => translateObj(o, minX - getBounds(o)[0], 0));
    render();
  };
  document.getElementById('btnWeld').onclick = () => {
    if (selectedIds.length < 2) return;
    pushHistory();
    const sel = objects.filter((o) => selectedIds.includes(o.id));
    const b = sel.map(getBounds);
    const x0 = Math.min(...b.map((v) => v[0])), y0 = Math.min(...b.map((v) => v[1]));
    const x1 = Math.max(...b.map((v) => v[2])), y1 = Math.max(...b.map((v) => v[3]));
    objects = objects.filter((o) => !selectedIds.includes(o.id));
    const id = `weld_${nextId++}`;
    objects.push({
      id, name: `焊接图形 ${nextId - 1}`, type: 'path', closed: true,
      fill: sel[0].fill, stroke: sel[0].stroke, strokeWidth: sel[0].strokeWidth,
      visible: true, nodes: makeRectNodes(x0, y0, x1 - x0, y1 - y0)
    });
    selectedIds = [id];
    syncSidebar(); render();
  };
  document.getElementById('btnToCurve').onclick = () => { setTool('node'); };

  function updateSelectedStyle() {
    if (!selectedIds.length) return;
    pushHistory();
    for (const id of selectedIds) {
      const o = objects.find((x) => x.id === id);
      if (o) {
        o.fill = fillInput.value;
        o.stroke = strokeInput.value;
        o.strokeWidth = Number(strokeWidthInput.value) || 0;
      }
    }
    render();
  }
  fillInput.addEventListener('input', updateSelectedStyle);
  strokeInput.addEventListener('input', updateSelectedStyle);
  strokeWidthInput.addEventListener('input', updateSelectedStyle);

  function downloadFile(filename, text, mime) {
    const a = document.createElement('a');
    a.href = URL.createObjectURL(new Blob([text], { type: mime }));
    a.download = filename;
    a.click();
  }

  document.getElementById('btnExportSvg').onclick = () => {
    const body = objects.filter((o) => o.visible).map((o) => {
      if (o.type === 'text') {
        return `  <text x="${o.x.toFixed(1)}" y="${o.y.toFixed(1)}" font-size="${o.fontSize}" fill="${o.fill}">${o.content}</text>`;
      }
      return `  <path d="${nodesToSvgD(o.nodes, o.closed)}" fill="${o.fill}" stroke="${o.stroke}" stroke-width="${o.strokeWidth}" />`;
    }).join('\n');
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="960" height="540" viewBox="0 0 960 540">\n${body}\n</svg>\n`;
    downloadFile('design.svg', svg, 'image/svg+xml');
  };

  document.getElementById('btnExportVf').onclick = () => {
    const symbols = [];
    const layers = [];
    for (const o of objects.filter((x) => x.visible)) {
      if (o.type === 'path') {
        const symId = `sym_${o.id}`;
        symbols.push({
          id: symId, duration: 5.0,
          parts: [{ id: `p_${o.id}`, offset: [0, 0], shape: { d: nodesToSvgD(o.nodes, o.closed) } }],
          layers: []
        });
        layers.push({ id: o.id, symbol_instance: { symbol: symId } });
      }
    }
    const vf = {
      schema: 'vectorfilm.scene/v1', project: 'VectorFilmDrawExport', duration: 5.0,
      canvas: { width: 960, height: 540, background: [15, 23, 42, 255] },
      symbols, shots: [{ id: 'artboard_1', start: 0, duration: 5.0, layers }]
    };
    downloadFile('design.vectorfilm.json', JSON.stringify(vf, null, 2), 'application/json');
  };

  // Seed starter artwork so the canvas looks alive immediately
  objects.push({
    id: `rect_${nextId++}`, name: '示例卡片', type: 'path', closed: true,
    fill: '#3b82f6', stroke: '#93c5fd', strokeWidth: 2, visible: true,
    nodes: makeRectNodes(180, 130, 260, 170)
  });
  objects.push({
    id: `star_${nextId++}`, name: '矢量徽章', type: 'path', closed: true,
    fill: '#f59e0b', stroke: '#fef08a', strokeWidth: 2, visible: true,
    nodes: makeStarNodes(580, 220, 92, 5)
  });
  selectedIds = [objects[1].id];
  syncSidebar();
  window.addEventListener('resize', render);
  render();
})();
