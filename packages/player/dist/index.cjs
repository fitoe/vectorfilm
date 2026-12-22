/*! @vectorfilm/player v0.4.0 | MIT OR Apache-2.0 | https://fitoe.github.io/vectorfilm/ */
// VectorFilm Unified 60fps Pure-Vector Engine Runtime (Single Source of Truth)
// Supports:
//  1. Nested Symbols, Masking (shot + symbol), 2.5D Camera, Particles, Weather, God Rays
//  2. Symbol Slot Swapping (slot / slot_variant) & 2.5D Rig Parameter State Machine (rig_params / rig_bind)
//  3. Secondary Spring Physics (follow_spring) & Commercial Easings (cubic_bezier, back_out, elastic_out, bounce_out, spring)
//  4. True Tapered Variable-Width Ink Brush (stroke.taper) & Scene-Light Auto Cel-Shading (scene_light + cel_shade)
//  5. Analytical 2-Bone IK Solver & Linear-Blend Vector Path Skinning (ik_chains / skin_bones)
//  6. Cinema Post-Process (Bloom, Vignette, 12fps Film Grain) & Web Audio Soundtrack/Foley Sync

(function (root) {
  const SVG_NS = "http://www.w3.org/2000/svg";

  // Zero-DOM Cross-Platform Adapter (Web Browser / WeChat Mini Program / iOS / Headless Worker)
  const PLATFORM = {
    createCanvas(w, h) {
      if (typeof document !== "undefined" && document.createElement) {
        const c = document.createElement("canvas");
        if (w) c.width = w;
        if (h) c.height = h;
        return c;
      }
      if (typeof OffscreenCanvas !== "undefined") return new OffscreenCanvas(w || 1, h || 1);
      if (typeof wx !== "undefined" && wx.createOffscreenCanvas) {
        return wx.createOffscreenCanvas({ type: "2d", width: w || 1, height: h || 1 });
      }
      return null;
    },
    createImage(hostCanvas) {
      if (hostCanvas && typeof hostCanvas.createImage === "function") return hostCanvas.createImage();
      if (typeof Image !== "undefined") return new Image();
      return null;
    },
    createPath2D(d, hostCanvas) {
      if (typeof Path2D !== "undefined") {
        return d ? new Path2D(d) : new Path2D();
      }
      if (hostCanvas && typeof hostCanvas.createPath2D === "function") {
        const p = hostCanvas.createPath2D();
        if (d) replaySvgPathCommands(p, d);
        return p;
      }
      return null;
    }
  };

  function replaySvgPathCommands(p, d) {
    if (!p || !d) return;
    const tokens = String(d).match(/[a-zA-Z]|[-+]?(?:\d+\.?\d*|\.\d+)(?:e[-+]?\d+)?/gi);
    if (!tokens) return;
    let i = 0, cmd = "", cx = 0, cy = 0, sx = 0, sy = 0;
    const num = () => parseFloat(tokens[i++] || "0");
    while (i < tokens.length) {
      if (/^[a-zA-Z]$/.test(tokens[i])) cmd = tokens[i++];
      switch (cmd) {
        case "M": cx = num(); cy = num(); sx = cx; sy = cy; p.moveTo(cx, cy); cmd = "L"; break;
        case "m": cx += num(); cy += num(); sx = cx; sy = cy; p.moveTo(cx, cy); cmd = "l"; break;
        case "L": cx = num(); cy = num(); p.lineTo(cx, cy); break;
        case "l": cx += num(); cy += num(); p.lineTo(cx, cy); break;
        case "H": cx = num(); p.lineTo(cx, cy); break;
        case "h": cx += num(); p.lineTo(cx, cy); break;
        case "V": cy = num(); p.lineTo(cx, cy); break;
        case "v": cy += num(); p.lineTo(cx, cy); break;
        case "C": { const x1 = num(), y1 = num(), x2 = num(), y2 = num(); cx = num(); cy = num(); p.bezierCurveTo(x1, y1, x2, y2, cx, cy); break; }
        case "c": { const x1 = cx + num(), y1 = cy + num(), x2 = cx + num(), y2 = cy + num(); cx += num(); cy += num(); p.bezierCurveTo(x1, y1, x2, y2, cx, cy); break; }
        case "Q": { const x1 = num(), y1 = num(); cx = num(); cy = num(); p.quadraticCurveTo(x1, y1, cx, cy); break; }
        case "q": { const x1 = cx + num(), y1 = cy + num(); cx += num(); cy += num(); p.quadraticCurveTo(x1, y1, cx, cy); break; }
        case "Z": case "z": cx = sx; cy = sy; p.closePath(); break;
        default: i++; break;
      }
    }
  }

  function solveCubicBezier(x1, y1, x2, y2, u) {
    if (u <= 0) return 0;
    if (u >= 1) return 1;
    let t = u;
    for (let i = 0; i < 6; i++) {
      const mt = 1 - t;
      const x = 3 * mt * mt * t * x1 + 3 * mt * t * t * x2 + t * t * t;
      const dx = 3 * mt * mt * x1 + 6 * mt * t * (x2 - x1) + 3 * t * t * (1 - x2);
      if (Math.abs(dx) < 1e-5) break;
      t = Math.max(0, Math.min(1, t - (x - u) / dx));
    }
    const mt = 1 - t;
    return 3 * mt * mt * t * y1 + 3 * mt * t * t * y2 + t * t * t;
  }

  class VectorFilmPlayer {
    constructor(canvas, onTimeUpdate) {
      this.canvas = canvas;
      this.ctx = canvas.getContext("2d");
      this.onTimeUpdate = onTimeUpdate || (() => {});
      this.project = null;
      this.symMap = new Map();
      this.sharedPackSymbols = new Map();
      this._streamState = null;
      this.pathCache = new Map();
      this.taperCache = new Map();
      this.svgPathCache = new Map();
      this.extentCache = new Map();
      this.boundsCache = new Map();
      this.symbolBitmapCache = new Map();
      this._symbolBoundsCache = new Map();
      this._symCompCanvas = null;
      this._ppCanvas = null;
      this.debugRig = false;
      this.grainCanvas = null;
      this.bloomCanvas = null;
      this.bloomCtx = null;
      this.audioCtx = null;
      this.masterGain = null;
      this.volume = 1.0;
      this.audioBuses = null; // { bgm: GainNode, sfx: GainNode, voice: GainNode }
      this.busVolumes = { bgm: 1.0, sfx: 1.0, voice: 1.0 };
      this.recordDest = null;
      this.muted = false;
      // State Machines, Data Binding & Live Profiler Telemetry
      this._stateMachines = [];
      this._hostData = {};
      this._textOverrides = new Map();
      this._prof = {
        fps: 60,
        frameMs: 0,
        drawCalls: 0,
        cacheHits: 0,
        cacheMisses: 0,
        activeLayers: 0,
        eventLog: [],
        _lastFrameTs: 0,
      };
      this.firedCues = new Set();
      this.activeNodes = [];
      this.audioBuffers = new Map();
      this.audioRawCache = new Map();
      this.imageCache = new Map();
      this.videoCache = new Map();
      this._pendingImages = [];
      this.audioTrackNodes = [];
      this.voiceAnalyser = null;
      this.voiceData = null;
      this.bgmGain = null;
      this.liveVoiceLevel = 0;
      this.curTime = 0;
      this.playing = false;
      this.playbackRate = 1.0;
      this.loop = true;
      this.lastTs = 0;
      this.rafId = null;
      this._curLight = null;
      // VF-Action Native Interactive Engine State (zero-eval, 60fps)
      this.vars = {};
      this.localVars = new Map(); // layerId -> { key: value }
      this.slotOverrides = new Map();
      this.visOverrides = new Map();
      this.propOverrides = new Map(); // layerId -> { x, y, dx, dy, scale_x, scale_y, rotation, opacity }
      this.velocities = new Map(); // layerId -> { vx, vy, gravity }
      this.activeTweens = []; // { layer, prop, from, to, elapsed, duration, easing }
      this.activeTimers = []; // { id?, rem, interval?, actions }
      this.spawnedLayers = []; // dynamic runtime instances with optional ttl
      this.pressedKeys = new Set();
      this._collideCooldowns = new Map();
      this._layerBoxes = new Map(); // layerId -> [x0, y0, x1, y1]
      this._dragState = null; // { layer, offsetX, offsetY }
      this._hitRegions = [];
      this._hoveredLayerId = null;
      this._pressedLayerId = null;
      this._lastShotId = null;
      this._activeShot = null;
      this._mcClock = 0;
      this._actionLastTs = 0;
      this._loadGen = 0;
      this._audioPending = new Set();
      this._tick = this._tick.bind(this);
      this._bindPointerEvents();
      this._bindKeyboardEvents();
    }

    _canvasPointFromEvent(ev) {
      if (!this.canvas || !this.canvas.getBoundingClientRect) return null;
      const rect = this.canvas.getBoundingClientRect();
      if (rect.width <= 0 || rect.height <= 0) return null;
      const cw = this.canvas.width || 1280, ch = this.canvas.height || 720;
      // Account for `object-fit: contain` letterboxing
      const scale = Math.min(rect.width / cw, rect.height / ch);
      const drawW = cw * scale, drawH = ch * scale;
      const offX = (rect.width - drawW) * 0.5, offY = (rect.height - drawH) * 0.5;
      const x = (ev.clientX - rect.left - offX) / scale;
      const y = (ev.clientY - rect.top - offY) / scale;
      if (x < 0 || y < 0 || x > cw || y > ch) return null;
      return [x, y];
    }

    _hitTestPoint(cx, cy) {
      const ctx = this.ctx;
      for (let i = this._hitRegions.length - 1; i >= 0; i--) {
        const hr = this._hitRegions[i];
        if (hr.path2d && hr.matrix) {
          ctx.save();
          ctx.setTransform(hr.matrix);
          const hit = ctx.isPointInPath(hr.path2d, cx, cy);
          ctx.restore();
          if (hit) return hr.layer;
        } else if (hr.bounds) {
          const [x0, y0, x1, y1] = hr.bounds;
          if (cx >= x0 && cx <= x1 && cy >= y0 && cy <= y1) return hr.layer;
        }
      }
      return null;
    }

    _setButtonState(layer, state) {
      if (!layer || !layer.symbol_instance) return;
      let ov = this.slotOverrides.get(layer.id);
      if (!ov) { ov = {}; this.slotOverrides.set(layer.id, ov); }
      ov.state = state;
      ov.button_state = state;
    }

    _parseSvgPathBounds(d) {
      if (!d || typeof d !== "string") return null;
      if (this.boundsCache && this.boundsCache.has(d)) return this.boundsCache.get(d);
      const tokens = d.match(/[a-zA-Z]|-?\d*\.?\d+(?:e[-+]?\d+)?/gi);
      if (!tokens || tokens.length < 3) return null;
      let i = 0, cmd = "", cx = 0, cy = 0, sx = 0, sy = 0;
      let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
      const push = (x, y) => {
        if (x < minX) minX = x; if (x > maxX) maxX = x;
        if (y < minY) minY = y; if (y > maxY) maxY = y;
      };
      const num = () => (i < tokens.length ? parseFloat(tokens[i++]) : 0);
      while (i < tokens.length) {
        if (/^[a-zA-Z]$/.test(tokens[i])) { cmd = tokens[i++]; }
        else if (!cmd) { i++; continue; }
        switch (cmd) {
          case "M": cx = num(); cy = num(); sx = cx; sy = cy; push(cx, cy); cmd = "L"; break;
          case "m": cx += num(); cy += num(); sx = cx; sy = cy; push(cx, cy); cmd = "l"; break;
          case "L": case "T": cx = num(); cy = num(); push(cx, cy); break;
          case "l": case "t": cx += num(); cy += num(); push(cx, cy); break;
          case "H": cx = num(); push(cx, cy); break;
          case "h": cx += num(); push(cx, cy); break;
          case "V": cy = num(); push(cx, cy); break;
          case "v": cy += num(); push(cx, cy); break;
          case "Q": case "S": { const x1 = num(), y1 = num(); cx = num(); cy = num(); push(x1, y1); push(cx, cy); break; }
          case "q": case "s": { const x1 = cx + num(), y1 = cy + num(); cx += num(); cy += num(); push(x1, y1); push(cx, cy); break; }
          case "C": { const x1 = num(), y1 = num(), x2 = num(), y2 = num(); cx = num(); cy = num(); push(x1, y1); push(x2, y2); push(cx, cy); break; }
          case "c": { const x1 = cx + num(), y1 = cy + num(), x2 = cx + num(), y2 = cy + num(); cx += num(); cy += num(); push(x1, y1); push(x2, y2); push(cx, cy); break; }
          case "A": { num(); num(); num(); num(); num(); cx = num(); cy = num(); push(cx, cy); break; }
          case "a": { num(); num(); num(); num(); num(); cx += num(); cy += num(); push(cx, cy); break; }
          case "Z": case "z": cx = sx; cy = sy; cmd = ""; break;
          default: i++; break;
        }
      }
      return isFinite(minX) ? [minX, minY, maxX, maxY] : null;
    }

    _getSymbolLocalBounds(symId, depth = 0) {
      if (!symId || depth > 8) return null;
      if (this._symbolBoundsCache.has(symId)) return this._symbolBoundsCache.get(symId);
      const sym = this.symMap.get(symId);
      if (!sym) return null;
      let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
      const merge = (b) => {
        if (!b) return;
        if (b[0] < minX) minX = b[0]; if (b[1] < minY) minY = b[1];
        if (b[2] > maxX) maxX = b[2]; if (b[3] > maxY) maxY = b[3];
      };
      for (const part of sym.parts || []) {
        const d = part?.shape?.d;
        const b = this._parseSvgPathBounds(d);
        if (b) {
          const ox = part.offset?.[0] || 0, oy = part.offset?.[1] || 0;
          merge([b[0] + ox, b[1] + oy, b[2] + ox, b[3] + oy]);
        }
      }
      for (const l of sym.layers || []) {
        if (l.is_mask) continue;
        let lb = null;
        if (l.vector_shape?.d) lb = this._parseSvgPathBounds(l.vector_shape.d);
        else if (l.symbol_instance?.symbol) lb = this._getSymbolLocalBounds(l.symbol_instance.symbol, depth + 1);
        if (!lb) continue;
        const pos = Array.isArray(l.transform?.position) ? l.transform.position : [0, 0];
        const sc = Array.isArray(l.transform?.scale) ? l.transform.scale : [1, 1];
        const x0 = pos[0] + lb[0] * sc[0], x1 = pos[0] + lb[2] * sc[0];
        const y0 = pos[1] + lb[1] * sc[1], y1 = pos[1] + lb[3] * sc[1];
        merge([Math.min(x0, x1), Math.min(y0, y1), Math.max(x0, x1), Math.max(y0, y1)]);
      }
      const res = isFinite(minX) ? [minX, minY, maxX, maxY] : null;
      this._symbolBoundsCache.set(symId, res);
      return res;
    }

    _ctxMatrix(ctx) {
      if (ctx && typeof ctx.getTransform === "function") return ctx.getTransform();
      return { a: 1, b: 0, c: 0, d: 1, e: 0, f: 0 };
    }

    _xfPoint(m, x, y) {
      if (m && typeof m.transformPoint === "function" && typeof DOMPoint !== "undefined") {
        return m.transformPoint(new DOMPoint(x, y));
      }
      const a = m?.a ?? 1, b = m?.b ?? 0, c = m?.c ?? 0, d = m?.d ?? 1, e = m?.e ?? 0, f = m?.f ?? 0;
      return { x: a * x + c * y + e, y: b * x + d * y + f };
    }

    _symbolScreenBounds(ctx, symId, pad = 4) {
      const m = this._ctxMatrix(ctx);
      const lb = this._getSymbolLocalBounds(symId);
      const x0 = (lb ? lb[0] : -24) - pad;
      const y0 = (lb ? lb[1] : -24) - pad;
      const x1 = (lb ? lb[2] : 24) + pad;
      const y1 = (lb ? lb[3] : 24) + pad;
      const pts = [
        this._xfPoint(m, x0, y0),
        this._xfPoint(m, x1, y0),
        this._xfPoint(m, x0, y1),
        this._xfPoint(m, x1, y1),
      ];
      return [
        Math.min(pts[0].x, pts[1].x, pts[2].x, pts[3].x),
        Math.min(pts[0].y, pts[1].y, pts[2].y, pts[3].y),
        Math.max(pts[0].x, pts[1].x, pts[2].x, pts[3].x),
        Math.max(pts[0].y, pts[1].y, pts[2].y, pts[3].y),
      ];
    }

    _getInteraction(layer) {
      return layer ? (layer.interaction || layer.interactive || null) : null;
    }

    _bindKeyboardEvents() {
      if (typeof window === "undefined" || typeof window.addEventListener !== "function") return;
      this._onKeyDown = (ev) => {
        if (!this.project || !this._activeShot) return;
        const tag = ev.target && ev.target.tagName ? ev.target.tagName.toLowerCase() : "";
        if (tag === "input" || tag === "textarea" || tag === "select") return;
        const key = String(ev.key || "");
        const firstPress = !this.pressedKeys.has(key);
        this.pressedKeys.add(key);
        const triggers = this._activeShot.on_key || [];
        for (const tr of triggers) {
          if (!tr || !tr.key) continue;
          const match = tr.key === "*" || tr.key.toLowerCase() === key.toLowerCase();
          if (match && (tr.event || "down") === "down" && firstPress) {
            if (["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", " "].includes(key)) ev.preventDefault();
            this.executeActions(tr.actions, { key });
          } else if (match && tr.event === "hold") {
            if (["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", " "].includes(key)) ev.preventDefault();
          }
        }
      };
      this._onKeyUp = (ev) => {
        const key = String(ev.key || "");
        this.pressedKeys.delete(key);
        if (!this.project || !this._activeShot) return;
        const triggers = this._activeShot.on_key || [];
        for (const tr of triggers) {
          if (!tr || !tr.key) continue;
          const match = tr.key === "*" || tr.key.toLowerCase() === key.toLowerCase();
          if (match && tr.event === "up") {
            this.executeActions(tr.actions, { key });
          }
        }
      };
      window.addEventListener("keydown", this._onKeyDown);
      window.addEventListener("keyup", this._onKeyUp);
    }

    _bindPointerEvents() {
      if (!this.canvas || typeof this.canvas.addEventListener !== "function") return;
      try { this.canvas.style.touchAction = "none"; } catch (_) {}
      const onMove = (ev) => {
        const pt = this._canvasPointFromEvent(ev);
        // Handle active drag-and-drop first (works identically on mouse + touch + pen!)
        if (this._dragState && pt) {
          const { layer, startPt, startPos } = this._dragState;
          let nx = startPos[0] + (pt[0] - startPt[0]);
          let ny = startPos[1] + (pt[1] - startPt[1]);
          const inter = this._getInteraction(layer);
          if (inter && Array.isArray(inter.drag_bounds) && inter.drag_bounds.length === 4) {
            const [bx0, by0, bx1, by1] = inter.drag_bounds;
            nx = Math.max(bx0, Math.min(bx1, nx));
            ny = Math.max(by0, Math.min(by1, ny));
          }
          let ov = this.propOverrides.get(layer.id);
          if (!ov) { ov = {}; this.propOverrides.set(layer.id, ov); }
          ov.x = nx;
          ov.y = ny;
          if (inter?.on_drag) this.executeActions(inter.on_drag, { x: nx, y: ny, selfId: layer.id });
          if (!this.playing) this.drawAt(this.curTime);
          return;
        }
        if (!this._hitRegions.length) return;
        const hit = pt ? this._hitTestPoint(pt[0], pt[1]) : null;
        const hitId = hit ? hit.id : null;
        if (hitId !== this._hoveredLayerId) {
          const prev = this._hitRegions.find((r) => r.layer.id === this._hoveredLayerId)?.layer;
          if (prev) {
            this._setButtonState(prev, "up");
            const pInter = this._getInteraction(prev);
            if (pInter?.on_hover_out) this.executeActions(pInter.on_hover_out, { selfId: prev.id });
          }
          this._hoveredLayerId = hitId;
          if (hit) {
            this._setButtonState(hit, this._pressedLayerId === hitId ? "down" : "over");
            const hInter = this._getInteraction(hit);
            if (hInter?.on_hover_in) this.executeActions(hInter.on_hover_in, { selfId: hit.id });
          }
          const hInter = this._getInteraction(hit);
          this.canvas.style.cursor = hit ? (hInter?.draggable ? "grab" : (hInter?.cursor || "pointer")) : "";
          if (!this.playing) this.drawAt(this.curTime);
        }
      };
      const onDown = (ev) => {
        if (!this._hitRegions.length) return;
        const pt = this._canvasPointFromEvent(ev);
        const hit = pt ? this._hitTestPoint(pt[0], pt[1]) : null;
        this._pressedLayerId = hit ? hit.id : null;
        if (hit) {
          this._setButtonState(hit, "down");
          const inter = this._getInteraction(hit);
          if (inter?.draggable && pt) {
            if (ev.pointerId !== undefined && this.canvas.setPointerCapture) {
              try { this.canvas.setPointerCapture(ev.pointerId); } catch (_) {}
            }
            const box = this._layerBoxes.get(hit.id);
            const ov = this.propOverrides.get(hit.id) || {};
            const basePos = box ? [(box[0] + box[2]) * 0.5, (box[1] + box[3]) * 0.5] : pt;
            const curX = ov.x !== undefined ? ov.x : (hit.transform?.position?.[0] ?? basePos[0]) + (ov.dx || 0);
            const curY = ov.y !== undefined ? ov.y : (hit.transform?.position?.[1] ?? basePos[1]) + (ov.dy || 0);
            this._dragState = { layer: hit, startPt: pt, startPos: [curX, curY] };
            this.canvas.style.cursor = "grabbing";
            if (inter.on_drag_start) this.executeActions(inter.on_drag_start, { x: curX, y: curY, selfId: hit.id });
          }
          if (inter?.on_press) this.executeActions(inter.on_press, { selfId: hit.id });
          if (!this.playing) this.drawAt(this.curTime);
        }
      };
      const onUp = (ev) => {
        if (ev.pointerId !== undefined && this.canvas.releasePointerCapture) {
          try { this.canvas.releasePointerCapture(ev.pointerId); } catch (_) {}
        }
        if (this._dragState) {
          const { layer } = this._dragState;
          const inter = this._getInteraction(layer);
          this._dragState = null;
          this.canvas.style.cursor = inter?.draggable ? "grab" : "";
          if (inter?.on_drag_end) this.executeActions(inter.on_drag_end, { selfId: layer.id });
          if (!this.playing) this.drawAt(this.curTime);
        }
        if (this._pressedLayerId) {
          const prev = this._hitRegions.find((r) => r.layer.id === this._pressedLayerId)?.layer;
          if (prev) {
            this._setButtonState(prev, this._hoveredLayerId === prev.id ? "over" : "up");
            const pInter = this._getInteraction(prev);
            if (pInter?.on_release) this.executeActions(pInter.on_release, { selfId: prev.id });
          }
          this._pressedLayerId = null;
          if (!this.playing) this.drawAt(this.curTime);
        }
      };
      // Pointer Events unify mouse, mobile touch & stylus cleanly
      this.canvas.addEventListener("pointermove", onMove);
      this.canvas.addEventListener("pointerdown", onDown);
      this.canvas.addEventListener("pointerup", onUp);
      this.canvas.addEventListener("pointercancel", onUp);
      this.canvas.addEventListener("click", (ev) => {
        if (!this._hitRegions.length) return;
        const pt = this._canvasPointFromEvent(ev);
        const hit = pt ? this._hitTestPoint(pt[0], pt[1]) : null;
        const inter = this._getInteraction(hit);
        if (hit && inter?.on_click) {
          ev.stopPropagation();
          this.executeActions(inter.on_click, { x: pt ? pt[0] : 0, y: pt ? pt[1] : 0, selfId: hit.id });
          if (!this.playing) this.drawAt(this.curTime);
        }
      });
    }

    // Zero-eval safe recursive-descent expression evaluator (exact parity with Rust `eval_safe_expr`)
    _evalExpr(expr, extraVars) {
      if (typeof expr === "number") return expr;
      const s = String(expr || "").trim();
      if (!s) return 0;
      const toks = [];
      let i = 0;
      while (i < s.length) {
        const ch = s[i];
        if (/\s/.test(ch)) { i++; continue; }
        if (/[0-9]/.test(ch) || (ch === "." && /[0-9]/.test(s[i + 1] || ""))) {
          let j = i + 1;
          while (j < s.length && /[0-9.]/.test(s[j])) j++;
          toks.push({ t: "n", v: parseFloat(s.slice(i, j)) || 0 });
          i = j;
        } else if (/[a-zA-Z_]/.test(ch)) {
          let j = i + 1;
          while (j < s.length && /[a-zA-Z0-9_]/.test(s[j])) j++;
          toks.push({ t: "id", v: s.slice(i, j) });
          i = j;
        } else if ("(),".includes(ch)) {
          toks.push({ t: ch, v: ch });
          i++;
        } else {
          const two = s.slice(i, i + 2);
          if (["==", "!=", "<=", ">=", "&&", "||"].includes(two)) {
            toks.push({ t: "op", v: two });
            i += 2;
          } else {
            toks.push({ t: "op", v: ch });
            i++;
          }
        }
      }
      let pos = 0;
      const peek = () => toks[pos];
      const getVar = (name) => {
        if (name === "true") return 1;
        if (name === "false") return 0;
        if (name === "t") return this.curTime || 0;
        if (extraVars && extraVars[name] !== undefined) return Number(extraVars[name]) || 0;
        return Number(this.vars[name] ?? 0) || 0;
      };
      const parseOr = () => {
        let v = parseAnd();
        while (peek()?.t === "op" && peek().v === "||") { pos++; const r = parseAnd(); v = (v !== 0 || r !== 0) ? 1 : 0; }
        return v;
      };
      const parseAnd = () => {
        let v = parseCmp();
        while (peek()?.t === "op" && peek().v === "&&") { pos++; const r = parseCmp(); v = (v !== 0 && r !== 0) ? 1 : 0; }
        return v;
      };
      const parseCmp = () => {
        let v = parseAdd();
        while (peek()?.t === "op" && ["==", "!=", "<", "<=", ">", ">="].includes(peek().v)) {
          const op = toks[pos++].v;
          const r = parseAdd();
          v = (op === "==" ? Math.abs(v - r) < 1e-6 : op === "!=" ? Math.abs(v - r) >= 1e-6 : op === "<" ? v < r : op === "<=" ? v <= r : op === ">" ? v > r : v >= r) ? 1 : 0;
        }
        return v;
      };
      const parseAdd = () => {
        let v = parseMul();
        while (peek()?.t === "op" && (peek().v === "+" || peek().v === "-")) {
          const op = toks[pos++].v;
          const r = parseMul();
          v = op === "+" ? v + r : v - r;
        }
        return v;
      };
      const parseMul = () => {
        let v = parseUnary();
        while (peek()?.t === "op" && ["*", "/", "%"].includes(peek().v)) {
          const op = toks[pos++].v;
          const r = parseUnary();
          v = op === "*" ? v * r : op === "/" ? (Math.abs(r) < 1e-9 ? 0 : v / r) : (Math.abs(r) < 1e-9 ? 0 : v % r);
        }
        return v;
      };
      const parseUnary = () => {
        if (peek()?.t === "op" && peek().v === "-") { pos++; return -parseUnary(); }
        if (peek()?.t === "op" && peek().v === "!") { pos++; return parseUnary() === 0 ? 1 : 0; }
        return parsePrimary();
      };
      const parsePrimary = () => {
        const tk = peek();
        if (!tk) return 0;
        if (tk.t === "n") { pos++; return tk.v; }
        if (tk.t === "(") { pos++; const v = parseOr(); if (peek()?.t === ")") pos++; return v; }
        if (tk.t === "id") {
          pos++;
          if (peek()?.t === "(") {
            pos++;
            const args = [];
            if (peek()?.t !== ")") {
              while (pos < toks.length) {
                args.push(parseOr());
                if (peek()?.t === ",") pos++;
                else break;
              }
            }
            if (peek()?.t === ")") pos++;
            const [a0 = 0, a1 = 0, a2 = 1] = args;
            if (tk.v === "clamp") return Math.max(a1, Math.min(a2, a0));
            if (tk.v === "min") return Math.min(a0, a1);
            if (tk.v === "max") return Math.max(a0, a1);
            if (tk.v === "abs") return Math.abs(a0);
            if (tk.v === "sin") return Math.sin(a0);
            if (tk.v === "cos") return Math.cos(a0);
            if (tk.v === "floor") return Math.floor(a0);
            if (tk.v === "round") return Math.round(a0);
            if (tk.v === "rand" || tk.v === "random") return a0 + Math.random() * (a1 - a0);
            return 0;
          }
          return getVar(tk.v);
        }
        pos++;
        return 0;
      };
      return parseOr();
    }

    _evalCondition(cond) {
      if (!cond || !cond.var) return true;
      const val = this.vars[cond.var];
      if (cond.eq !== undefined && val !== cond.eq) return false;
      if (cond.gt !== undefined && !(Number(val || 0) > cond.gt)) return false;
      if (cond.lt !== undefined && !(Number(val || 0) < cond.lt)) return false;
      return true;
    }

    _resolveShotTime(label, time) {
      if (typeof time === "number" && isFinite(time)) return time;
      if (label && this._compiledShots) {
        const s = this._compiledShots.find((sh) => sh.label === label || sh.id === label);
        if (s) return s.start || 0;
      }
      return null;
    }

    _getLiveProp(layerId, prop) {
      const ov = this.propOverrides.get(layerId);
      if (ov && ov[prop] !== undefined) return ov[prop];
      const sh = this._activeShot;
      const l = sh && (sh.layers.find((x) => x.id === layerId) || this.spawnedLayers.find((x) => x.id === layerId));
      const tf = l?.transform || {};
      if (prop === "x") return Array.isArray(tf.position) ? tf.position[0] : 0;
      if (prop === "y") return Array.isArray(tf.position) ? tf.position[1] : 0;
      if (prop === "scale_x") return Array.isArray(tf.scale) ? tf.scale[0] : 1;
      if (prop === "scale_y") return Array.isArray(tf.scale) ? tf.scale[1] : 1;
      if (prop === "rotation") return typeof tf.rotation === "number" ? tf.rotation : 0;
      if (prop === "opacity") return typeof tf.opacity === "number" ? tf.opacity : 1;
      return 0;
    }

    _resolveTargetLayer(target, extraVars) {
      if (target === "$self") return extraVars?.selfId || null;
      if (target === "$other") return extraVars?.otherId || null;
      return target || null;
    }

    emitEvent(eventName, payload) {
      this.executeActions([{ action: "emit", event: eventName, payload }]);
      if (!this.playing && this.project) this.drawAt(this.curTime);
    }

    executeActions(actions, extraVars) {
      if (!Array.isArray(actions) || !actions.length) return;
      for (const act of actions) {
        if (!act || !act.action) continue;
        if (act.if && !this._evalCondition(act.if)) continue;
        const k = act.action;
        const targetLayer = this._resolveTargetLayer(act.layer, extraVars);
        if (k === "play") this.play();
        else if (k === "stop") this.pause();
        else if (k === "toggle_play") this.toggle();
        else if (k === "next_frame") { this.pause(); this.seek(this.curTime + 1 / 24); }
        else if (k === "prev_frame") { this.pause(); this.seek(Math.max(0, this.curTime - 1 / 24)); }
        else if (k === "stop_sounds") this._stopAudio();
        else if (k === "set_speed" && typeof act.speed === "number") this.setPlaybackRate(act.speed);
        else if (k === "goto_and_play" || k === "goto_and_stop") {
          const t = this._resolveShotTime(act.label, act.time);
          if (t !== null) {
            if (this._drawing) {
              this.curTime = Math.max(0, Math.min(this.project?.duration || 1, t));
              if (k === "goto_and_stop") this.pause();
            } else {
              this._lastShotId = null;
              if (k === "goto_and_stop") { this.pause(); this.seek(t); }
              else { this.seek(t); this.play(); }
            }
          }
        } else if (k === "set_slot" && targetLayer && act.slot) {
          let ov = this.slotOverrides.get(targetLayer);
          if (!ov) { ov = {}; this.slotOverrides.set(targetLayer, ov); }
          ov[act.slot] = act.variant;
        } else if (k === "set_var" && act.name) {
          this.vars[act.name] = act.value;
        } else if (k === "add_var" && act.name) {
          this.vars[act.name] = Number(this.vars[act.name] || 0) + Number(act.delta || 0);
        } else if (k === "eval_var" && act.name && act.expr) {
          this.vars[act.name] = Math.round(this._evalExpr(act.expr, extraVars) * 1000) / 1000;
        } else if (k === "set_local_var" && targetLayer && act.name) {
          let lv = this.localVars.get(targetLayer);
          if (!lv) { lv = {}; this.localVars.set(targetLayer, lv); }
          lv[act.name] = act.value;
        } else if (k === "save_var" && act.name && typeof localStorage !== "undefined") {
          try {
            const sk = `vf_save:${this.project?.project || "default"}:${act.key || act.name}`;
            localStorage.setItem(sk, JSON.stringify(this.vars[act.name]));
          } catch (_) {}
        } else if (k === "load_var" && act.name && typeof localStorage !== "undefined") {
          try {
            const sk = `vf_save:${this.project?.project || "default"}:${act.key || act.name}`;
            const raw = localStorage.getItem(sk);
            this.vars[act.name] = raw !== null ? JSON.parse(raw) : (act.default ?? this.vars[act.name] ?? 0);
          } catch (_) {
            if (act.default !== undefined) this.vars[act.name] = act.default;
          }
        } else if (k === "set_visible" && targetLayer) {
          this.visOverrides.set(targetLayer, !!act.visible);
        } else if (k === "set_prop" && targetLayer && act.prop) {
          let ov = this.propOverrides.get(targetLayer);
          if (!ov) { ov = {}; this.propOverrides.set(targetLayer, ov); }
          const v = act.expr !== undefined && act.expr !== null ? this._evalExpr(act.expr, extraVars) : Number(act.value ?? 0);
          if (act.prop === "dx") ov.dx = (ov.dx || 0) + v;
          else if (act.prop === "dy") ov.dy = (ov.dy || 0) + v;
          else if (act.prop === "drot") ov.rotation = (ov.rotation ?? this._getLiveProp(targetLayer, "rotation")) + v;
          else ov[act.prop] = v;
        } else if (k === "set_velocity" && targetLayer) {
          this.velocities.set(targetLayer, {
            vx: Number(act.vx || 0),
            vy: Number(act.vy || 0),
            gravity: Number(act.gravity || 0),
          });
        } else if (k === "apply_impulse" && targetLayer) {
          const cur = this.velocities.get(targetLayer) || { vx: 0, vy: 0, gravity: 0 };
          cur.vx += Number(act.vx || 0);
          cur.vy += Number(act.vy || 0);
          this.velocities.set(targetLayer, cur);
        } else if (k === "tween_prop" && targetLayer && act.prop) {
          const from = this._getLiveProp(targetLayer, act.prop);
          const to = Number(act.to ?? from);
          const duration = Math.max(0.02, Number(act.duration ?? 0.35));
          this.activeTweens = this.activeTweens.filter((tw) => !(tw.layer === targetLayer && tw.prop === act.prop));
          this.activeTweens.push({ layer: targetLayer, prop: act.prop, from, to, elapsed: 0, duration, easing: act.easing || "ease_out" });
        } else if (k === "spawn" && act.symbol) {
          const id = act.id || `sp_${Date.now()}_${Math.floor(Math.random() * 999)}`;
          const x = typeof act.x === "string" ? this._evalExpr(act.x, extraVars) : Number(act.x ?? 0);
          const y = typeof act.y === "string" ? this._evalExpr(act.y, extraVars) : Number(act.y ?? 0);
          const sc = Number(act.scale ?? 1);
          this.spawnedLayers = this.spawnedLayers.filter((sp) => sp.id !== id);
          this.spawnedLayers.push({
            id,
            symbol_instance: { symbol: act.symbol, play_mode: "loop", speed: 1 },
            transform: { position: [x, y], scale: [sc, sc], rotation: 0, opacity: 1 },
            _ttl: typeof act.ttl === "number" && act.ttl > 0 ? act.ttl : null,
          });
        } else if (k === "destroy" && targetLayer) {
          const before = this.spawnedLayers.length;
          this.spawnedLayers = this.spawnedLayers.filter((sp) => sp.id !== targetLayer);
          this.velocities.delete(targetLayer);
          if (this.spawnedLayers.length === before) this.visOverrides.set(targetLayer, false);
        } else if (k === "emit" && act.event) {
          const listeners = (this._activeShot && this._activeShot.on_event) || [];
          for (const ls of listeners) {
            if (ls && ls.event === act.event) this.executeActions(ls.actions, extraVars);
          }
          // Bridge custom events outward to host webpage / <vf-player>
          if (this.canvas && typeof CustomEvent !== "undefined") {
            this.canvas.dispatchEvent(new CustomEvent("vf-event", {
              bubbles: true,
              composed: true,
              detail: { event: act.event, payload: act.payload ?? null, vars: { ...this.vars } },
            }));
          }
        } else if (k === "after" && Array.isArray(act.actions)) {
          this.activeTimers.push({ rem: Math.max(0.01, Number(act.delay || 0.1)), actions: act.actions });
        } else if (k === "every" && act.id && Array.isArray(act.actions)) {
          const iv = Math.max(0.05, Number(act.interval || 1.0));
          this.activeTimers = this.activeTimers.filter((tm) => tm.id !== act.id);
          this.activeTimers.push({ id: act.id, rem: iv, interval: iv, actions: act.actions });
        } else if (k === "cancel_timer" && act.id) {
          this.activeTimers = this.activeTimers.filter((tm) => tm.id !== act.id);
        } else if (k === "if") {
          const pass = act.expr ? this._evalExpr(act.expr, extraVars) !== 0 : this._evalCondition(act.condition);
          this.executeActions(pass ? act.then_actions : act.else_actions, extraVars);
        } else if (k === "play_sfx" && act.source) {
          this._ensureAudio();
          const url = this._resolveAudioUrl(act.source);
          if (url && this.audioCtx && !this.muted) {
            fetch(url).then((r) => r.arrayBuffer()).then((ab) => this.audioCtx.decodeAudioData(ab)).then((buf) => {
              const src = this.audioCtx.createBufferSource();
              const g = this.audioCtx.createGain();
              g.gain.value = act.volume ?? 0.75;
              src.buffer = buf;
              src.connect(g);
              g.connect(this.masterGain || this.audioCtx.destination);
              src.start();
            }).catch(() => {});
          }
        } else if (k === "open_url" && typeof act.url === "string" && /^https?:\/\//i.test(act.url)) {
          if (typeof window !== "undefined") window.open(act.url, "_blank", "noopener");
        }
      }
    }

    _stepActionEngine(dt) {
      if (!this.project || !this._activeShot || dt <= 0 || dt > 0.25) return false;
      let dirty = false;

      // 1. Keyboard hold triggers (60fps smooth character/object control)
      if (this.pressedKeys.size > 0 && Array.isArray(this._activeShot.on_key)) {
        for (const tr of this._activeShot.on_key) {
          if (tr && tr.event === "hold") {
            for (const pk of this.pressedKeys) {
              if (tr.key === "*" || tr.key.toLowerCase() === pk.toLowerCase()) {
                this.executeActions(tr.actions, { dt, key: pk });
                dirty = true;
              }
            }
          }
        }
      }

      // 2. Per-frame shot `on_tick` actions
      if (Array.isArray(this._activeShot.on_tick) && this._activeShot.on_tick.length) {
        this.executeActions(this._activeShot.on_tick, { dt });
        dirty = true;
      }

      // 3. Runtime `tween_prop` interpolation
      if (this.activeTweens.length) {
        const keep = [];
        for (const tw of this.activeTweens) {
          tw.elapsed += dt;
          const u = Math.max(0, Math.min(1, tw.elapsed / tw.duration));
          let e = u;
          if (tw.easing === "ease_out") e = 1 - Math.pow(1 - u, 3);
          else if (tw.easing === "ease_in_out") e = u < 0.5 ? 4 * u * u * u : 1 - Math.pow(-2 * u + 2, 3) / 2;
          else if (tw.easing === "back_out") { const c1 = 1.70158, c3 = c1 + 1; e = 1 + c3 * Math.pow(u - 1, 3) + c1 * Math.pow(u - 1, 2); }
          let ov = this.propOverrides.get(tw.layer);
          if (!ov) { ov = {}; this.propOverrides.set(tw.layer, ov); }
          ov[tw.prop] = tw.from + (tw.to - tw.from) * e;
          if (u < 1) keep.push(tw);
        }
        this.activeTweens = keep;
        dirty = true;
      }

      // 4. `after` & `every` timers
      if (this.activeTimers.length) {
        const keep = [];
        const ready = [];
        for (const tm of this.activeTimers) {
          tm.rem -= dt;
          if (tm.rem <= 0) {
            ready.push(tm.actions);
            if (tm.interval) {
              tm.rem = tm.interval;
              keep.push(tm);
            }
          } else {
            keep.push(tm);
          }
        }
        this.activeTimers = keep;
        for (const acts of ready) {
          this.executeActions(acts, { dt });
          dirty = true;
        }
      }

      // 4b. Physics velocity & gravity integration (`set_velocity` / `apply_impulse`)
      if (this.velocities.size > 0) {
        for (const [lid, vel] of this.velocities.entries()) {
          vel.vy += (vel.gravity || 0) * dt;
          let ov = this.propOverrides.get(lid);
          if (!ov) { ov = {}; this.propOverrides.set(lid, ov); }
          ov.dx = (ov.dx || 0) + vel.vx * dt;
          ov.dy = (ov.dy || 0) + vel.vy * dt;
          dirty = true;
        }
      }

      // 5. Dynamic spawned instances TTL expiration
      if (this.spawnedLayers.length) {
        const before = this.spawnedLayers.length;
        this.spawnedLayers = this.spawnedLayers.filter((sp) => {
          if (sp._ttl === null) return true;
          sp._ttl -= dt;
          return sp._ttl > 0;
        });
        if (this.spawnedLayers.length !== before) dirty = true;
      }

      // 6. AABB Collision detection (`on_collide`, supports wildcard `prefix*` + `$self`/`$other`)
      for (const [k, cd] of this._collideCooldowns.entries()) {
        if (cd - dt <= 0) this._collideCooldowns.delete(k);
        else this._collideCooldowns.set(k, cd - dt);
      }
      const allLayers = [...(this._activeShot.layers || []), ...this.spawnedLayers];
      for (const l of allLayers) {
        const inter = this._getInteraction(l);
        if (!inter || !Array.isArray(inter.on_collide) || !inter.on_collide.length) continue;
        const b1 = this._layerBoxes.get(l.id);
        if (!b1) continue;
        for (const col of inter.on_collide) {
          const isWild = typeof col.target === "string" && col.target.endsWith("*");
          const prefix = isWild ? col.target.slice(0, -1) : col.target;
          const targets = isWild
            ? Array.from(this._layerBoxes.keys()).filter((id) => id !== l.id && id.startsWith(prefix))
            : [col.target];
          for (const tid of targets) {
            const b2 = this._layerBoxes.get(tid);
            if (!b2) continue;
            const overlap = b1[0] <= b2[2] && b1[2] >= b2[0] && b1[1] <= b2[3] && b1[3] >= b2[1];
            if (overlap) {
              const key = `${l.id}->${tid}`;
              if (!this._collideCooldowns.has(key)) {
                this._collideCooldowns.set(key, col.cooldown ?? 0.35);
                this.executeActions(col.actions, { dt, selfId: l.id, otherId: tid });
                dirty = true;
              }
            }
          }
        }
      }

      return dirty;
    }

    _compileStages(project) {
      const stagesRaw = project.stages;
      const stageMap = new Map();
      if (Array.isArray(stagesRaw)) {
        for (const st of stagesRaw) if (st && st.id) stageMap.set(st.id, st);
      } else if (stagesRaw && typeof stagesRaw === "object") {
        for (const [k, st] of Object.entries(stagesRaw)) if (st) stageMap.set(k, st);
      }
      return (project.shots || []).map((shot) => {
        const st = shot.stage ? stageMap.get(shot.stage) : null;
        if (!st) return shot;
        const ovs = shot.overrides || {};
        const mergedLayers = [];
        for (const baseL of st.layers || []) {
          const ov = ovs[baseL.id];
          if (ov && ov.hidden) continue;
          if (!ov) {
            mergedLayers.push(baseL);
            continue;
          }
          const copy = {
            ...baseL,
            ...ov,
            transform: { ...(baseL.transform || {}), ...(ov.transform || {}) },
          };
          if (baseL.symbol_instance || ov.symbol_instance) {
            copy.symbol_instance = {
              ...(baseL.symbol_instance || {}),
              ...(ov.symbol_instance || {}),
              slots: { ...(baseL.symbol_instance?.slots || {}), ...(ov.symbol_instance?.slots || {}) },
              rig_params: { ...(baseL.symbol_instance?.rig_params || {}), ...(ov.symbol_instance?.rig_params || {}) },
            };
          }
          mergedLayers.push(copy);
        }
        const extras = [...(shot.layers || []), ...(shot.extra_layers || [])];
        return {
          ...shot,
          background: shot.background || st.background,
          ground_y: shot.ground_y ?? st.ground_y,
          scene_light: shot.scene_light || st.scene_light,
          post_process: { ...(st.post_process || {}), ...(shot.post_process || {}) },
          layers: [...mergedLayers, ...extras],
        };
      });
    }

    /**
     * Register a shared series `.vfpack` (`vectorfilm.vfpack/v2` or `v1`) so symbols persist across episodes
     * with zero re-downloading or memory duplication.
     */
    registerSharedPack(packDoc) {
      if (!packDoc || !Array.isArray(packDoc.symbols)) return 0;
      let added = 0;
      for (const sym of packDoc.symbols) {
        if (sym && sym.id) {
          this.sharedPackSymbols.set(sym.id, sym);
          if (this.symMap) this.symMap.set(sym.id, sym);
          added++;
        }
      }
      return added;
    }

    clearSharedPacks() {
      this.sharedPackSymbols.clear();
    }

    /**
     * HLS-style Sliding-Window Streaming Loader (`manifest.vf.json` / `vectorfilm.stream/v0`)
     * Starts playback from `chunk_000.json` in <0.3s and dynamically prefetches/evicts chunks for 60+ min films.
     */
    async loadStreamManifest(manifestOrUrl, opts = {}) {
      const baseUrl = String(opts.baseUrl || (typeof manifestOrUrl === "string" ? manifestOrUrl.replace(/[^/\\]+$/, "") : ""));
      const resolveUrl = (rel) => {
        if (!rel || /^https?:\/\/|^blob:|^data:/i.test(rel)) return rel;
        const cleanRel = String(rel).replace(/^\.\//, "");
        return baseUrl ? `${baseUrl.replace(/\/+$/, "")}/${cleanRel}` : cleanRel;
      };
      const fetchJson = opts.fetcher || (async (relPath) => {
        const res = await fetch(resolveUrl(relPath));
        if (!res.ok) throw new Error(`Stream fetch failed (${res.status}): ${relPath}`);
        return res.json();
      });

      const manifest = typeof manifestOrUrl === "string"
        ? await fetchJson(manifestOrUrl.startsWith(baseUrl) && baseUrl ? manifestOrUrl.slice(baseUrl.length) : manifestOrUrl)
        : manifestOrUrl;

      if (Array.isArray(opts.sharedPacks)) {
        for (const p of opts.sharedPacks) {
          const packObj = typeof p === "string" ? await fetchJson(p) : p;
          this.registerSharedPack(packObj);
        }
      } else if (Array.isArray(manifest.shared_packs)) {
        for (const sp of manifest.shared_packs) {
          if (sp?.source) {
            try {
              const packObj = await fetchJson(sp.source);
              this.registerSharedPack(packObj);
            } catch {}
          }
        }
      }

      const initialTime = Number(opts.initialTime || 0);
      const virtualProject = {
        schema: "vectorfilm.scene/v0",
        project: manifest.project || "stream",
        duration: manifest.duration || 1,
        canvas: manifest.canvas || { width: 1280, height: 720, background: [10, 14, 30, 255] },
        assets: manifest.assets || [],
        audio: [],
        symbols: [],
        shots: [],
      };

      this._streamState = {
        manifest,
        fetchJson,
        resolveUrl,
        windowBehind: Number(opts.windowBehind ?? 5.0),
        windowAhead: Number(opts.windowAhead ?? 20.0),
        loadedChunks: new Map(), // chunkId -> SceneChunk
        inFlightChunks: new Map(), // chunkId -> Promise
        inFlightSymbols: new Map(), // symId -> Promise
        loadedAudioIds: new Set(),
        lastWindowCheckT: -999,
      };

      this.load(virtualProject, initialTime, { keepStreamState: true });
      await this.prepareStreamWindow(initialTime);
      this.drawAt(this.curTime);
      return this._streamState;
    }

    async prepareStreamWindow(time) {
      const st = this._streamState;
      if (!st || !st.manifest) return null;
      const gen = this._loadGen;
      const minT = time - st.windowBehind;
      const maxT = time + st.windowAhead;
      const evictMinT = time - st.windowBehind * 3.0;
      const evictMaxT = time + st.windowAhead * 2.5;

      let mutated = false;
      for (const [cid, chunkObj] of st.loadedChunks.entries()) {
        const desc = chunkObj._desc;
        if (desc && (desc.end < evictMinT || desc.start > evictMaxT)) {
          st.loadedChunks.delete(cid);
          mutated = true;
        }
      }

      const neededDescs = (st.manifest.chunks || []).filter((c) => c.end >= minT && c.start <= maxT);
      const tasks = [];

      for (const desc of neededDescs) {
        for (const symId of desc.required_symbols || []) {
          if (this.symMap.has(symId) || this.sharedPackSymbols.has(symId)) continue;
          const symRel = st.manifest.symbol_files?.[symId];
          if (!symRel) continue;
          if (!st.inFlightSymbols.has(symId)) {
            const p = st.fetchJson(symRel).then((symDoc) => {
              st.inFlightSymbols.delete(symId);
              if (gen === this._loadGen && symDoc?.id) {
                this.symMap.set(symDoc.id, symDoc);
              }
            });
            st.inFlightSymbols.set(symId, p);
          }
          tasks.push(st.inFlightSymbols.get(symId));
        }

        if (!st.loadedChunks.has(desc.id)) {
          if (!st.inFlightChunks.has(desc.id)) {
            const p = st.fetchJson(desc.source).then((chunkDoc) => {
              st.inFlightChunks.delete(desc.id);
              if (gen !== this._loadGen) return;
              for (const lsym of chunkDoc.local_symbols || []) {
                if (lsym?.id) this.symMap.set(lsym.id, lsym);
              }
              chunkDoc._desc = desc;
              st.loadedChunks.set(desc.id, chunkDoc);
              const newAudio = [];
              for (const tr of desc.audio_tracks || []) {
                const aid = tr.id || `${tr.source}@${tr.start}`;
                if (!st.loadedAudioIds.has(aid)) {
                  st.loadedAudioIds.add(aid);
                  const resolvedTrack = { ...tr, source: st.resolveUrl(tr.source) };
                  this.project.audio.push(resolvedTrack);
                  newAudio.push(resolvedTrack);
                }
              }
              if (newAudio.length > 0) {
                this._preloadAudioTracks(newAudio, gen);
              }
            });
            st.inFlightChunks.set(desc.id, p);
          }
          tasks.push(st.inFlightChunks.get(desc.id));
          mutated = true;
        }
      }

      if (tasks.length > 0) {
        await Promise.all(tasks);
      }

      if (mutated && gen === this._loadGen) {
        const mergedShots = [];
        const orderedDescs = [...st.loadedChunks.values()]
          .sort((a, b) => (a._desc?.start || 0) - (b._desc?.start || 0));
        for (const ch of orderedDescs) {
          if (Array.isArray(ch.shots)) mergedShots.push(...ch.shots);
        }
        this.project.shots = mergedShots;
        this._compiledShots = this._compileStages(this.project);
      }

      return {
        loadedChunks: st.loadedChunks.size,
        loadedSymbols: this.symMap.size,
      };
    }

    load(project, initialTime = 0, opts = {}) {
      this._loadGen = (this._loadGen || 0) + 1;
      const gen = this._loadGen;
      if (!opts.keepStreamState) {
        this._streamState = null;
      }
      this._stopAudio();
      this._drawing = false;
      this.lastTs = 0;
      this.project = project;
      this._compiledShots = this._compileStages(project);
      this.symMap = new Map([
        ...this.sharedPackSymbols.entries(),
        ...(project.symbols || []).map((s) => [s.id, s]),
      ]);
      this.pathCache.clear();
      this.taperCache.clear();
      this.extentCache.clear();
      this.boundsCache.clear();
      // Pre-seed O(1) binary Float32 Path2D & geometric extents when loaded from a VF_FLAG_PATH_POOL container!
      if (project._vfCompiledPaths instanceof Map) {
        for (const [k, rec] of project._vfCompiledPaths.entries()) {
          const p2d = rec.path2d || VectorFilmPlayer._buildPath2DFromBytecode(rec.bytecode, this.canvas);
          if (p2d) this.pathCache.set(k, p2d);
          if (typeof rec.extent === "number") this.extentCache.set(k, rec.extent);
          if (Array.isArray(rec.bounds)) this.boundsCache.set(k, rec.bounds);
        }
      }
      this.symbolBitmapCache.clear();
      this._symbolBoundsCache.clear();
      this.firedCues.clear();
      this.audioBuffers.clear();
      this.audioRawCache.clear();
      this._audioPending.clear();
      this.imageCache?.clear?.();
      this.videoCache?.clear?.();
      this.vars = { ...(project.variables || {}) };
      this.localVars.clear();
      this.slotOverrides.clear();
      this.visOverrides.clear();
      this.propOverrides.clear();
      this._textOverrides.clear();
      this._initStateMachines(project);
      if (this._hostData && Object.keys(this._hostData).length > 0) {
        this.bindData(this._hostData);
      }
      this.velocities.clear();
      this.activeTweens = [];
      this.activeTimers = [];
      this.spawnedLayers = [];
      this._collideCooldowns.clear();
      this._layerBoxes.clear();
      this._dragState = null;
      this._hitRegions = [];
      this._hoveredLayerId = null;
      this._pressedLayerId = null;
      this._lastShotId = null;
      this._activeShot = null;
      this._preloadAudioTracks(project.audio || [], gen);
      this._preloadImages(project);
      const w = project.canvas?.width || 1280;
      const h = project.canvas?.height || 720;
      this._syncCanvasResolution(w, h);
      this.curTime = Math.min(initialTime, Math.max(0, (project.duration || 1) - 0.05));
      this.drawAt(this.curTime);
      this.onTimeUpdate(this.curTime, project.duration || 1);
      if (!this.rafId) this.rafId = this._reqFrame(this._tick);
    }

    _syncCanvasResolution(W, H) {
      let scale = 1;
      if (typeof window !== "undefined" && this.canvas && typeof this.canvas.getBoundingClientRect === "function") {
        const rect = this.canvas.getBoundingClientRect();
        if (rect.width > 0 && rect.height > 0) {
          const dpr = Math.min(2.5, window.devicePixelRatio || 1);
          const fitScale = Math.min((rect.width * dpr) / W, (rect.height * dpr) / H);
          scale = Math.max(1, Math.min(3, fitScale));
        }
      }
      const pw = Math.max(W, Math.round(W * scale));
      const ph = Math.max(H, Math.round(H * scale));
      this._renderScale = pw / W;
      if (this.canvas.width !== pw || this.canvas.height !== ph) {
        this.canvas.width = pw;
        this.canvas.height = ph;
      }
      return this._renderScale;
    }

    resize() {
      if (!this.project) return;
      const W = this.project.canvas?.width || 1280;
      const H = this.project.canvas?.height || 720;
      const prev = this._renderScale || 1;
      const next = this._syncCanvasResolution(W, H);
      if (Math.abs(next - prev) > 0.25 && this.symbolBitmapCache) {
        this.symbolBitmapCache.clear();
      }
      this.drawAt(this.curTime);
    }

    _reqFrame(fn) {
      if (this.canvas && typeof this.canvas.requestAnimationFrame === "function") {
        return this.canvas.requestAnimationFrame(fn);
      }
      if (typeof requestAnimationFrame === "function") return requestAnimationFrame(fn);
      return setTimeout(() => fn(Date.now()), 16);
    }

    _cancelFrame(id) {
      if (!id) return;
      if (this.canvas && typeof this.canvas.cancelAnimationFrame === "function") {
        this.canvas.cancelAnimationFrame(id);
      } else if (typeof cancelAnimationFrame === "function") {
        cancelAnimationFrame(id);
      } else {
        clearTimeout(id);
      }
    }

    play() {
      this.playing = true;
      this.lastTs = performance.now();
      this._ensureAudio();
      const gen = this._loadGen;
      const tracks = this.project?.audio || [];
      if (tracks.length && this.audioBuffers.size < tracks.length) {
        this._preloadAudioTracks(tracks, gen).then(() => {
          if (gen === this._loadGen && this.playing && !this.muted && this.audioTrackNodes.length === 0) {
            this._startAudioTracks(this.curTime);
          }
        });
      }
      this._startAudioTracks(this.curTime);
      this._syncAudio(Math.max(0, this.curTime - 0.05), this.curTime);
      if (!this.rafId) this.rafId = this._reqFrame(this._tick);
      if (typeof this.onPlayStateChange === "function") this.onPlayStateChange(true);
    }

    pause() {
      this.playing = false;
      this.lastTs = 0;
      this._stopAudio();
      if (typeof this.onPlayStateChange === "function") this.onPlayStateChange(false);
    }

    toggle() {
      if (this.playing) this.pause();
      else this.play();
      return this.playing;
    }

    seek(t) {
      if (!this.project) return;
      this._stopAudio();
      this.firedCues.clear();
      this.curTime = Math.max(0, Math.min(this.project.duration || 1, t));
      if (this._streamState) {
        this.prepareStreamWindow(this.curTime).then(() => {
          if (this.project) this.drawAt(this.curTime);
        });
      }
      this.drawAt(this.curTime);
      if (this.playing && !this.muted) this._startAudioTracks(this.curTime);
    }

    destroy() {
      this.playing = false;
      this._stopAudio();
      if (this.rafId) this._cancelFrame(this.rafId);
      this.rafId = null;
    }

    setMuted(m) {
      this.muted = !!m;
      if (this.muted) {
        this._stopAudio();
      } else {
        if (this.audioCtx && this.audioCtx.state === "suspended") {
          this.audioCtx.resume().catch(() => {});
        }
        if (this.playing) this._startAudioTracks(this.curTime);
      }
      return this.muted;
    }

    setVolume(v) {
      const vol = Math.max(0, Math.min(1, Number(v)));
      this.volume = Number.isFinite(vol) ? vol : 1.0;
      if (this.audioCtx && this.audioCtx.state === "suspended" && this.volume > 0) {
        this.audioCtx.resume().catch(() => {});
      }
      if (this.masterGain && this.audioCtx) {
        this.masterGain.gain.setTargetAtTime(this.volume, this.audioCtx.currentTime, 0.02);
      }
      if (this.volume === 0 && !this.muted) {
        this.setMuted(true);
      } else if (this.volume > 0 && this.muted) {
        this.setMuted(false);
      }
      return this.volume;
    }

    unlockAudio() {
      const ac = this._ensureAudio();
      if (!ac) return Promise.resolve(false);
      const resumeP = ac.state === "suspended" ? ac.resume().catch(() => {}) : Promise.resolve();
      return resumeP.then(() => {
        if (this.playing && !this.muted && this.audioTrackNodes.length === 0) {
          this._startAudioTracks(this.curTime);
        }
        return ac.state === "running";
      });
    }

    setPlaybackRate(r) {
      const next = Math.max(0.25, Math.min(4.0, Number(r) || 1.0));
      if (next !== this.playbackRate) {
        this.playbackRate = next;
        if (this.playing && !this.muted) {
          this._stopAudio();
          this._startAudioTracks(this.curTime);
        }
      }
      return this.playbackRate;
    }

    setLoop(on) {
      this.loop = !!on;
      return this.loop;
    }

    getShots() {
      return this._compiledShots || this.project?.shots || [];
    }

    stepShot(delta) {
      const shots = this.getShots();
      if (!shots.length) return;
      let idx = 0;
      for (let i = 0; i < shots.length; i++) {
        if (this.curTime >= shots[i].start - 0.02) idx = i;
      }
      const next = Math.max(0, Math.min(shots.length - 1, idx + delta));
      this.seek(shots[next].start + 0.02);
    }

    setDebugRig(on) {
      this.debugRig = !!on;
      if (this.project) this.drawAt(this.curTime);
      return this.debugRig;
    }

    // Fast cached geometric extent estimator for scale-aware shading & stroke protection
    _estimatePathExtent(d) {
      if (!d) return 0;
      let ext = this.extentCache.get(d);
      if (ext !== undefined) return ext;
      const nums = d.match(/-?\d+(?:\.\d+)?/g);
      if (!nums || nums.length < 4) {
        this.extentCache.set(d, 0);
        return 0;
      }
      let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity;
      for (let i = 0; i + 1 < nums.length; i += 2) {
        const x = parseFloat(nums[i]), y = parseFloat(nums[i + 1]);
        if (x < minX) minX = x;
        if (x > maxX) maxX = x;
        if (y < minY) minY = y;
        if (y > maxY) maxY = y;
      }
      ext = Math.max(maxX - minX, maxY - minY);
      this.extentCache.set(d, ext);
      return ext;
    }

    _ensureGrainCanvas() {
      if (this.grainCanvas) return this.grainCanvas;
      const c = PLATFORM.createCanvas(160, 90);
      if (!c) return null;
      c.width = 160;
      c.height = 160;
      const g = c.getContext("2d");
      const img = g.createImageData(160, 160);
      const d = img.data;
      let s = 1337;
      for (let i = 0; i < d.length; i += 4) {
        s = (s * 16807) % 2147483647;
        const v = s & 255;
        d[i] = v;
        d[i + 1] = v;
        d[i + 2] = Math.max(0, v - 8);
        d[i + 3] = 255;
      }
      g.putImageData(img, 0, 0);
      this.grainCanvas = c;
      return c;
    }

    _ensureAudio() {
      if (this.muted) return null;
      if (!this.audioCtx) {
        const AC = typeof window !== "undefined" && (window.AudioContext || window.webkitAudioContext);
        if (!AC) return null;
        try {
          if (typeof navigator !== "undefined" && navigator.audioSession && "type" in navigator.audioSession) {
            navigator.audioSession.type = "playback";
          }
        } catch {}
        this.audioCtx = new AC();
        this.masterGain = this.audioCtx.createGain();
        this.masterGain.gain.value = typeof this.volume === "number" ? this.volume : 1.0;
        this.masterGain.connect(this.audioCtx.destination);
        this.audioBuses = {
          bgm: this.audioCtx.createGain(),
          sfx: this.audioCtx.createGain(),
          voice: this.audioCtx.createGain(),
        };
        for (const k of ["bgm", "sfx", "voice"]) {
          this.audioBuses[k].gain.value = this.busVolumes[k] ?? 1.0;
          this.audioBuses[k].connect(this.masterGain);
        }
      }
      if (this.audioCtx.state === "suspended") {
        this.audioCtx.resume().catch(() => {});
      }
      return this.audioCtx;
    }

    _audioBus(kind = "sfx") {
      const ac = this._ensureAudio();
      if (!ac) return null;
      const key = kind === "bgm" || kind === "voice" ? kind : "sfx";
      return (this.audioBuses && this.audioBuses[key]) || this.masterGain || ac.destination;
    }

    /** Set independent WebAudio bus volume (`"bgm" | "sfx" | "voice"`). */
    setBusVolume(bus, volume) {
      const key = bus === "bgm" || bus === "voice" ? bus : "sfx";
      const v = Math.max(0, Math.min(2, Number(volume) || 0));
      this.busVolumes[key] = v;
      if (this.audioBuses && this.audioBuses[key] && this.audioCtx) {
        this.audioBuses[key].gain.setValueAtTime(v, this.audioCtx.currentTime);
      }
    }

    /** Smoothly fade a WebAudio bus (`"bgm" | "sfx" | "voice"`) over `durationSec`. */
    fadeBus(bus, targetVolume, durationSec = 0.4) {
      const key = bus === "bgm" || bus === "voice" ? bus : "sfx";
      const v = Math.max(0, Math.min(2, Number(targetVolume) || 0));
      this.busVolumes[key] = v;
      if (this.audioBuses && this.audioBuses[key] && this.audioCtx) {
        const g = this.audioBuses[key].gain;
        const now = this.audioCtx.currentTime;
        g.cancelScheduledValues(now);
        g.setValueAtTime(g.value, now);
        g.linearRampToValueAtTime(v, now + Math.max(0.01, Number(durationSec) || 0.01));
      }
    }

    /** Low-latency overlapping SFX trigger using decoded AudioBuffer pool. */
    playSfx(id, volume = 1.0) {
      const ac = this._ensureAudio();
      if (!ac) return false;
      const buf = this.audioBuffers.get(id);
      if (!buf) return false;
      const src = ac.createBufferSource();
      src.buffer = buf;
      const g = ac.createGain();
      g.gain.value = Math.max(0, Math.min(2, volume));
      src.connect(g);
      g.connect(this._audioBus("sfx"));
      src.start(0);
      return true;
    }

    _audioOut() {
      const ac = this._ensureAudio();
      if (!ac) return null;
      return this.masterGain || ac.destination;
    }

    /** Export Video + Synchronized Web Audio (MP4/WebM, zero-FFmpeg, vector-optimized bitrate) */
    exportVideo(opts = {}) {
      return new Promise((resolve, reject) => {
        if (!this.project) return reject(new Error("No project loaded"));
        if (typeof MediaRecorder === "undefined" || !this.canvas.captureStream) {
          return reject(new Error("当前浏览器不支持 MediaRecorder / captureStream 录制"));
        }
        const fps = Number(opts.fps) || 24;
        const bitrate = Number(opts.bitrate) || 600_000;
        const audioBitrate = Number(opts.audioBitrate) || 64_000;
        const includeAudio = opts.includeAudio !== false;
        const onProgress = opts.onProgress || (() => {});
        const signal = opts.signal || null;

        const mp4List = [
          "video/mp4;codecs=avc1.42E01E,mp4a.40.2",
          "video/mp4;codecs=avc1.640028,mp4a.40.2",
          "video/mp4",
        ];
        const webmList = [
          "video/webm;codecs=vp9,opus",
          "video/webm;codecs=vp8,opus",
          "video/webm",
        ];
        const candidates = opts.preferFormat === "webm" ? [...webmList, ...mp4List] : [...mp4List, ...webmList];
        const mimeType = candidates.find((m) => MediaRecorder.isTypeSupported(m)) || "";
        const ext = mimeType.includes("mp4") ? "mp4" : "webm";

        const W = this.project.canvas?.width || 1280;
        const H = this.project.canvas?.height || 720;
        const wasMuted = this.muted;
        const wasLoop = this.loop;
        const wasRate = this.playbackRate;
        const prevScale = this._renderScale || 1;

        if (opts.width && opts.height) {
          const ew = Math.max(2, Math.round(Number(opts.width)) & ~1);
          const eh = Math.max(2, Math.round(Number(opts.height)) & ~1);
          this._renderScale = ew / W;
          this.canvas.width = ew;
          this.canvas.height = eh;
          if (Math.abs(this._renderScale - prevScale) > 0.2 && this.symbolBitmapCache) {
            this.symbolBitmapCache.clear();
          }
        }

        this.loop = false;
        this.playbackRate = 1.0;
        this.muted = !includeAudio;
        const ac = includeAudio ? this._ensureAudio() : null;
        if (ac && ac.state === "suspended") ac.resume().catch(() => {});

        const stream = new MediaStream();
        for (const vt of this.canvas.captureStream(fps).getVideoTracks()) stream.addTrack(vt);
        if (includeAudio && ac && this.masterGain && ac.createMediaStreamDestination) {
          this.recordDest = ac.createMediaStreamDestination();
          this.masterGain.connect(this.recordDest);
          for (const at of this.recordDest.stream.getAudioTracks()) stream.addTrack(at);
        }

        const chunks = [];
        const recOpts = { videoBitsPerSecond: bitrate, audioBitsPerSecond: audioBitrate };
        if (mimeType) recOpts.mimeType = mimeType;
        const rec = new MediaRecorder(stream, recOpts);
        let aborted = false;

        const cleanup = () => {
          if (this.recordDest && this.masterGain) {
            try { this.masterGain.disconnect(this.recordDest); } catch {}
            this.recordDest = null;
          }
          this.muted = wasMuted;
          this.loop = wasLoop;
          this.playbackRate = wasRate;
          if (typeof this.resize === "function") this.resize();
        };

        const onAbort = () => {
          aborted = true;
          this.pause();
          if (rec.state !== "inactive") {
            try { rec.stop(); } catch {}
          }
        };
        if (signal) {
          if (signal.aborted) {
            cleanup();
            return reject(new DOMException("Export aborted", "AbortError"));
          }
          signal.addEventListener("abort", onAbort, { once: true });
        }

        rec.ondataavailable = (e) => { if (e.data && e.data.size > 0) chunks.push(e.data); };
        rec.onerror = (e) => {
          if (signal) signal.removeEventListener("abort", onAbort);
          cleanup();
          reject(e.error || new Error("MediaRecorder error"));
        };
        rec.onstop = () => {
          if (signal) signal.removeEventListener("abort", onAbort);
          cleanup();
          if (aborted) return reject(new DOMException("Export aborted", "AbortError"));
          const blob = new Blob(chunks, { type: mimeType || "video/webm" });
          resolve({ blob, ext, mimeType: mimeType || "video/webm" });
        };

        const dur = Math.max(0.2, this.project.duration || 1);
        this.pause();
        this.seek(0);
        rec.start(250);
        this.play();

        const check = () => {
          if (aborted) return;
          const p = Math.min(1, this.curTime / dur);
          onProgress(p);
          if (!this.playing || this.curTime >= dur - 0.04) {
            this.pause();
            onProgress(1);
            if (rec.state !== "inactive") rec.stop();
          } else {
            requestAnimationFrame(check);
          }
        };
        requestAnimationFrame(check);
      });
    }

    /** Export a single high-resolution pure-vector frame as PNG */
    async exportFrame(opts = {}) {
      if (!this.project) throw new Error("No project loaded");
      const time = typeof opts.time === "number" ? opts.time : this.curTime;
      const W = this.project.canvas?.width || 1280;
      const H = this.project.canvas?.height || 720;
      let targetCanvas = this.canvas;
      let tempPlayer = null;
      if (opts.width && opts.height && typeof document !== "undefined") {
        const ew = Math.max(2, Math.round(Number(opts.width)));
        const eh = Math.max(2, Math.round(Number(opts.height)));
        const off = document.createElement("canvas");
        off.width = ew;
        off.height = eh;
        tempPlayer = new VectorFilmPlayer(off);
        tempPlayer.setMuted(true);
        tempPlayer.load(this.project, time);
        tempPlayer.pause();
        tempPlayer._renderScale = ew / W;
        off.width = ew;
        off.height = eh;
        if (typeof tempPlayer.waitForImages === "function") await tempPlayer.waitForImages();
        tempPlayer.drawAt(time);
        targetCanvas = off;
      } else if (typeof opts.time === "number") {
        this.drawAt(time);
      }
      try {
        const blob = await new Promise((resolve, reject) => {
          if (typeof targetCanvas.toBlob === "function") {
            targetCanvas.toBlob((b) => (b ? resolve(b) : reject(new Error("PNG 导出失败"))), "image/png");
          } else {
            reject(new Error("当前环境不支持 canvas.toBlob"));
          }
        });
        return { blob, ext: "png", mimeType: "image/png" };
      } finally {
        if (tempPlayer) tempPlayer.destroy();
      }
    }

    async _renderOfflineMasterAudio(duration, sampleRate = 48000) {
      const tracks = this.project?.audio || [];
      if (!tracks.length || typeof OfflineAudioContext === "undefined") return null;
      const totalSamples = Math.max(1, Math.ceil(duration * sampleRate));
      const offline = new OfflineAudioContext(2, totalSamples, sampleRate);
      const bgmBus = offline.createGain();
      bgmBus.gain.setValueAtTime(1.0, 0);
      bgmBus.connect(offline.destination);

      const decoded = [];
      for (const tr of tracks) {
        if (!tr || !tr.source) continue;
        try {
          let raw = this.audioRawCache && this.audioRawCache.get(tr.source);
          if (!raw) {
            const res = await fetch(tr.source);
            if (!res.ok) continue;
            raw = await res.arrayBuffer();
            if (this.audioRawCache) this.audioRawCache.set(tr.source, raw);
          }
          const abuf = await offline.decodeAudioData(raw.slice(0));
          decoded.push({ tr, abuf });
        } catch {}
      }
      if (!decoded.length) return null;

      // Auto-duck BGM (-11.5dB) whenever any voice track is active
      const voiceSpans = [];
      for (const { tr, abuf } of decoded) {
        if ((tr.kind || "") === "voice") {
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
        const loops = tr.loop_count && tr.loop_count > 1 ? tr.loop_count : 0;
        src.loop = !!(tr.loop || loops > 1);
        if (tr.rate && tr.rate > 0.25 && tr.rate < 4) src.playbackRate.value = tr.rate;
        if (tr.detune) src.detune.value = tr.detune;
        const g = offline.createGain();
        const baseVol = Math.max(0, Math.min(2, tr.volume ?? 1.0));
        const st = Math.max(0, tr.start || 0);
        const playDur = tr.duration > 0
          ? tr.duration
          : loops > 1
            ? abuf.duration * loops
            : (tr.loop ? Math.max(0.1, duration - st) : abuf.duration);
        let en = Math.min(duration, st + playDur);
        if (typeof tr.stop_at === "number" && tr.stop_at > st) en = Math.min(en, tr.stop_at);
        if (en <= st) continue;
        g.gain.setValueAtTime(tr.fade_in > 0 ? 0.0001 : baseVol, st);
        if (tr.fade_in > 0) g.gain.linearRampToValueAtTime(baseVol, Math.min(en, st + tr.fade_in));
        if (tr.fade_out > 0 && en - tr.fade_out > st) {
          g.gain.setValueAtTime(baseVol, en - tr.fade_out);
          g.gain.linearRampToValueAtTime(0.0001, en);
        }
        let head = src;
        if (tr.lowpass && tr.lowpass > 80) {
          const lp = offline.createBiquadFilter();
          lp.type = "lowpass";
          lp.frequency.value = tr.lowpass;
          head.connect(lp);
          head = lp;
        }
        head.connect(g);
        g.connect(tr.kind === "bgm" ? bgmBus : offline.destination);
        src.start(st, 0, Math.max(0.05, en - st));
      }
      return await offline.startRendering();
    }

    _muxMp4(width, height, fps, vSamples, avcC, aSamples, aSampleRate, aChannels, aAsc) {
      const concatU8 = (arrs) => {
        let total = 0;
        for (const a of arrs) total += a.byteLength;
        const out = new Uint8Array(total);
        let off = 0;
        for (const a of arrs) { out.set(a, off); off += a.byteLength; }
        return out;
      };
      const u32be = (v) => { const b = new Uint8Array(4); new DataView(b.buffer).setUint32(0, v >>> 0, false); return b; };
      const u16be = (v) => { const b = new Uint8Array(2); new DataView(b.buffer).setUint16(0, v & 0xffff, false); return b; };
      const strBytes = (s) => new Uint8Array([...s].map((c) => c.charCodeAt(0)));
      const mp4Box = (type, ...parts) => {
        const body = concatU8(parts);
        return concatU8([u32be(8 + body.byteLength), strBytes(type), body]);
      };
      const mp4FullBox = (type, ver, flags, ...parts) => {
        const vf = new Uint8Array([ver & 0xff, (flags >> 16) & 0xff, (flags >> 8) & 0xff, flags & 0xff]);
        return mp4Box(type, vf, ...parts);
      };
      const buildEsdsBox = (asc) => {
        const decSpecific = concatU8([new Uint8Array([0x05, asc.byteLength]), asc]);
        const decConfig = concatU8([
          new Uint8Array([0x04, 13 + decSpecific.byteLength, 0x40, 0x15, 0, 0, 0]),
          u32be(192000), u32be(128000), decSpecific,
        ]);
        const slConfig = new Uint8Array([0x06, 0x01, 0x02]);
        const esDesc = concatU8([new Uint8Array([0x03, 3 + decConfig.byteLength + slConfig.byteLength, 0, 2, 0]), decConfig, slConfig]);
        return mp4FullBox("esds", 0, 0, esDesc);
      };

      const vTimescale = 90000;
      const mvhdScale = 1000;
      const frameDur = Math.round(vTimescale / fps);
      const totalVUnits = vSamples.reduce((s, x) => s + (x.dur || frameDur), 0);
      const durMs = Math.max(1, Math.round((totalVUnits / vTimescale) * mvhdScale));

      const ftyp = mp4Box("ftyp", strBytes("isom"), u32be(512), strBytes("isomiso2avc1mp41"));
      const vData = concatU8(vSamples.map((s) => s.data));
      const hasAudio = aSamples && aSamples.length > 0 && aAsc && aAsc.byteLength > 0;
      const aData = hasAudio ? concatU8(aSamples.map((s) => s.data)) : new Uint8Array(0);
      const mdat = mp4Box("mdat", vData, aData);

      const identityMatrix = concatU8([
        u32be(0x00010000), u32be(0), u32be(0),
        u32be(0), u32be(0x00010000), u32be(0),
        u32be(0), u32be(0), u32be(0x40000000),
      ]);
      const mvhd = mp4FullBox("mvhd", 0, 0,
        u32be(0), u32be(0), u32be(mvhdScale), u32be(durMs),
        u32be(0x00010000), u16be(0x0100), new Uint8Array(10),
        identityMatrix, new Uint8Array(24), u32be(hasAudio ? 3 : 2)
      );

      const vTkhd = mp4FullBox("tkhd", 0, 3,
        u32be(0), u32be(0), u32be(1), u32be(0), u32be(durMs),
        new Uint8Array(8), u16be(0), u16be(0), u16be(0), u16be(0),
        identityMatrix, u32be(width << 16), u32be(height << 16)
      );
      const vMdhd = mp4FullBox("mdhd", 0, 0, u32be(0), u32be(0), u32be(vTimescale), u32be(totalVUnits), u16be(0x55c4), u16be(0));
      const vHdlr = mp4FullBox("hdlr", 0, 0, u32be(0), strBytes("vide"), new Uint8Array(12), strBytes("VideoHandler\0"));
      const vmhd = mp4FullBox("vmhd", 0, 1, new Uint8Array(8));
      const dinf = mp4Box("dinf", mp4FullBox("dref", 0, 0, u32be(1), mp4FullBox("url ", 0, 1)));
      const colr = mp4Box("colr", strBytes("nclx"), u16be(1), u16be(1), u16be(1), new Uint8Array([0]));
      const avc1 = mp4Box("avc1",
        new Uint8Array(6), u16be(1), new Uint8Array(16), u16be(width), u16be(height),
        u32be(0x00480000), u32be(0x00480000), u32be(0), u16be(1),
        new Uint8Array(32), u16be(0x0018), u16be(0xffff),
        mp4Box("avcC", avcC), colr
      );
      const vStsd = mp4FullBox("stsd", 0, 0, u32be(1), avc1);
      const vSttsParts = [u32be(vSamples.length)];
      const vStszParts = [u32be(0), u32be(vSamples.length)];
      const keyIdxs = [];
      vSamples.forEach((s, idx) => {
        vSttsParts.push(u32be(1), u32be(s.dur || frameDur));
        vStszParts.push(u32be(s.data.byteLength));
        if (s.key) keyIdxs.push(idx + 1);
      });
      const vStts = mp4FullBox("stts", 0, 0, ...vSttsParts);
      const vStss = mp4FullBox("stss", 0, 0, u32be(keyIdxs.length), ...keyIdxs.map(u32be));
      const vStsc = mp4FullBox("stsc", 0, 0, u32be(1), u32be(1), u32be(vSamples.length), u32be(1));
      const vStsz = mp4FullBox("stsz", 0, 0, ...vStszParts);

      let aParts = null;
      if (hasAudio) {
        const totalAUnits = aSamples.reduce((s, x) => s + x.dur, 0);
        const aDurMs = Math.max(1, Math.round((totalAUnits / aSampleRate) * mvhdScale));
        const aTkhd = mp4FullBox("tkhd", 0, 3,
          u32be(0), u32be(0), u32be(2), u32be(0), u32be(aDurMs),
          new Uint8Array(8), u16be(0), u16be(0), u16be(0x0100), u16be(0),
          identityMatrix, u32be(0), u32be(0)
        );
        const aMdhd = mp4FullBox("mdhd", 0, 0, u32be(0), u32be(0), u32be(aSampleRate), u32be(totalAUnits), u16be(0x55c4), u16be(0));
        const aHdlr = mp4FullBox("hdlr", 0, 0, u32be(0), strBytes("soun"), new Uint8Array(12), strBytes("SoundHandler\0"));
        const smhd = mp4FullBox("smhd", 0, 0, new Uint8Array(4));
        const mp4a = mp4Box("mp4a",
          new Uint8Array(6), u16be(1), new Uint8Array(8),
          u16be(aChannels), u16be(16), u16be(0), u16be(0), u32be(aSampleRate << 16),
          buildEsdsBox(aAsc)
        );
        const aStsd = mp4FullBox("stsd", 0, 0, u32be(1), mp4a);
        const aSttsParts = [u32be(aSamples.length)];
        const aStszParts = [u32be(0), u32be(aSamples.length)];
        for (const s of aSamples) {
          aSttsParts.push(u32be(1), u32be(s.dur));
          aStszParts.push(u32be(s.data.byteLength));
        }
        const aStts = mp4FullBox("stts", 0, 0, ...aSttsParts);
        const aStsc = mp4FullBox("stsc", 0, 0, u32be(1), u32be(1), u32be(aSamples.length), u32be(1));
        const aStsz = mp4FullBox("stsz", 0, 0, ...aStszParts);
        aParts = { aTkhd, aMdhd, aHdlr, smhd, aStsd, aStts, aStsc, aStsz };
      }

      const buildMoov = (vOff, aOff) => {
        const vStco = mp4FullBox("stco", 0, 0, u32be(1), u32be(vOff));
        const vTrak = mp4Box("trak", vTkhd, mp4Box("mdia", vMdhd, vHdlr, mp4Box("minf", vmhd, dinf, mp4Box("stbl", vStsd, vStts, vStss, vStsc, vStsz, vStco))));
        const moovParts = [mvhd, vTrak];
        if (aParts) {
          const aStco = mp4FullBox("stco", 0, 0, u32be(1), u32be(aOff));
          const aTrak = mp4Box("trak", aParts.aTkhd, mp4Box("mdia", aParts.aMdhd, aParts.aHdlr, mp4Box("minf", aParts.smhd, dinf, mp4Box("stbl", aParts.aStsd, aParts.aStts, aParts.aStsc, aParts.aStsz, aStco))));
          moovParts.push(aTrak);
        }
        return mp4Box("moov", ...moovParts);
      };

      const probeMoov = buildMoov(0, 0);
      const vOffset = ftyp.byteLength + probeMoov.byteLength + 8;
      const aOffset = vOffset + vData.byteLength;
      const moov = buildMoov(vOffset, aOffset);
      return new Blob([ftyp, moov, mdat], { type: "video/mp4" });
    }

    /** Offline frame-exact H.264 + AAC FastStart MP4 exporter via WebCodecs (faster than realtime, zero dropped frames) */
    async exportMp4WebCodecs(opts = {}) {
      if (!this.project) throw new Error("No project loaded");
      if (typeof VideoEncoder === "undefined" || typeof VideoFrame === "undefined" || typeof document === "undefined") {
        return null;
      }
      const W = this.project.canvas?.width || 1280;
      const H = this.project.canvas?.height || 720;
      const width = (Math.max(2, Math.round(Number(opts.width || W)))) & ~1;
      const height = (Math.max(2, Math.round(Number(opts.height || H)))) & ~1;
      const fps = Math.max(6, Math.min(60, Number(opts.fps) || 24));
      const bitrate = Number(opts.bitrate) || 600_000;
      const qp = Number(opts.qp) || (bitrate >= 900_000 ? 22 : bitrate <= 350_000 ? 31 : 27);
      const includeAudio = opts.includeAudio !== false;
      const onProgress = opts.onProgress || (() => {});
      const signal = opts.signal || null;
      const checkAbort = () => {
        if (signal && signal.aborted) throw new DOMException("Export aborted", "AbortError");
      };

      const areaScale = Math.max(0.35, Math.min(2.0, (width * height) / (1280 * 720)));
      const scaledBitrate = Math.round(bitrate * areaScale);
      const codecs = ["avc1.640028", "avc1.4d0028", "avc1.420028", "avc1.42001f"];
      let chosen = null;
      let useQuantizer = false;
      for (const codec of codecs) {
        const qpCfg = { codec, width, height, framerate: fps, bitrateMode: "quantizer", latencyMode: "quality", avc: { format: "avc" } };
        const supQp = await VideoEncoder.isConfigSupported(qpCfg).catch(() => null);
        if (supQp && supQp.supported) { chosen = qpCfg; useQuantizer = true; break; }
      }
      if (!chosen) {
        for (const codec of codecs) {
          const qualityCfg = { codec, width, height, bitrate: scaledBitrate, framerate: fps, bitrateMode: "variable", latencyMode: "quality", avc: { format: "avc" } };
          const supQ = await VideoEncoder.isConfigSupported(qualityCfg).catch(() => null);
          if (supQ && supQ.supported) { chosen = qualityCfg; break; }
          const basicCfg = { codec, width, height, bitrate: scaledBitrate, framerate: fps, avc: { format: "avc" } };
          const supB = await VideoEncoder.isConfigSupported(basicCfg).catch(() => null);
          if (supB && supB.supported) { chosen = basicCfg; break; }
        }
      }
      if (!chosen) return null;

      const vSamples = [];
      let avcC = null;
      let encError = null;
      const frameDurUs = Math.round(1_000_000 / fps);
      const frameDur90k = Math.round(90_000 / fps);
      const venc = new VideoEncoder({
        output: (chunk, metaInfo) => {
          if (!avcC && metaInfo && metaInfo.decoderConfig && metaInfo.decoderConfig.description) {
            const desc = metaInfo.decoderConfig.description;
            avcC = desc instanceof Uint8Array ? desc.slice() : new Uint8Array(desc);
          }
          const data = new Uint8Array(chunk.byteLength);
          chunk.copyTo(data);
          vSamples.push({ data, key: chunk.type === "key", dur: frameDur90k });
        },
        error: (e) => { encError = e; },
      });
      venc.configure(chosen);

      const vecCanvas = document.createElement("canvas");
      vecCanvas.width = width;
      vecCanvas.height = height;
      const vecPlayer = new VectorFilmPlayer(vecCanvas);
      vecPlayer.setMuted(true);
      vecPlayer.load(this.project, 0);
      vecPlayer.pause();
      vecPlayer._renderScale = width / W;
      vecCanvas.width = width;
      vecCanvas.height = height;
      if (typeof vecPlayer.waitForImages === "function") await vecPlayer.waitForImages();

      const shots = this._compiledShots || this.project.shots || [];
      const shotKeyFrames = new Set([0]);
      for (const s of shots) shotKeyFrames.add(Math.max(0, Math.round((s.start || 0) * fps)));
      const maxGop = Math.max(48, Math.round(fps * 8));
      let framesSinceKey = maxGop;

      const diffW = 64, diffH = 36;
      const diffCanvas = document.createElement("canvas");
      diffCanvas.width = diffW;
      diffCanvas.height = diffH;
      const diffCtx = diffCanvas.getContext("2d", { willReadFrequently: true });
      let prevThumb = null;
      const sampleDurs = [];

      const dur = Math.max(0.2, this.project.duration || 1);
      const totalFrames = Math.max(1, Math.round(dur * fps));
      try {
        for (let i = 0; i < totalFrames; i++) {
          checkAbort();
          if (encError) throw encError;
          const t = Math.min(dur, i / fps);
          vecPlayer.drawAt(t);
          diffCtx.clearRect(0, 0, diffW, diffH);
          diffCtx.drawImage(vecCanvas, 0, 0, diffW, diffH);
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
          } else {
            prevThumb = new Uint8ClampedArray(curThumb);
            sampleDurs.push(frameDur90k);
            const isKey = shotKeyFrames.has(i) || framesSinceKey >= maxGop;
            framesSinceKey = isKey ? 1 : (framesSinceKey + 1);
            const vf = new VideoFrame(vecCanvas, { timestamp: i * frameDurUs, duration: frameDurUs });
            const encOpts = useQuantizer ? { keyFrame: isKey, avc: { quantizer: qp } } : { keyFrame: isKey };
            venc.encode(vf, encOpts);
            vf.close();
            while (venc.encodeQueueSize > 6) await new Promise((r) => setTimeout(r, 6));
          }
          onProgress(((i + 1) / totalFrames) * 0.84, `正在渲染编码 ${i + 1} / ${totalFrames} 帧...`);
          if (i % 4 === 0) await new Promise((r) => setTimeout(r, 0));
        }
        await venc.flush();
      } finally {
        vecPlayer.destroy();
        try { venc.close(); } catch {}
      }
      if (encError) throw encError;
      if (!avcC || vSamples.length === 0) return null;
      for (let k = 0; k < vSamples.length && k < sampleDurs.length; k++) vSamples[k].dur = sampleDurs[k];

      const aSamples = [];
      let aSampleRate = 48000, aChannels = 2, aAsc = null;
      if (includeAudio && typeof AudioEncoder !== "undefined" && typeof AudioData !== "undefined" && Array.isArray(this.project.audio) && this.project.audio.length > 0) {
        try {
          onProgress(0.88, "正在离线混音并编码 AAC...");
          const abuf = await this._renderOfflineMasterAudio(dur, 48000);
          if (abuf) {
            aSampleRate = abuf.sampleRate;
            aChannels = Math.min(2, abuf.numberOfChannels);
            const aCfg = { codec: "mp4a.40.2", sampleRate: aSampleRate, numberOfChannels: aChannels, bitrate: Number(opts.audioBitrate) || 96_000 };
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
                error: () => {},
              });
              aenc.configure(aCfg);
              const maxFrames = Math.min(abuf.length, Math.round(dur * aSampleRate));
              const step = 1024;
              let chunkIdx = 0;
              try {
                for (let offF = 0; offF < maxFrames; offF += step) {
                  checkAbort();
                  const n = Math.min(step, maxFrames - offF);
                  const planar = new Float32Array(n * aChannels);
                  for (let ch = 0; ch < aChannels; ch++) {
                    planar.set(abuf.getChannelData(ch).subarray(offF, offF + n), ch * n);
                  }
                  const ad = new AudioData({
                    format: "f32-planar",
                    sampleRate: aSampleRate,
                    numberOfFrames: n,
                    numberOfChannels: aChannels,
                    timestamp: Math.round((offF / aSampleRate) * 1_000_000),
                    data: planar,
                  });
                  aenc.encode(ad);
                  ad.close();
                  if ((++chunkIdx) % 24 === 0) {
                    while (aenc.encodeQueueSize > 16) await new Promise((r) => setTimeout(r, 4));
                    await new Promise((r) => setTimeout(r, 0));
                  }
                }
                await aenc.flush();
              } finally {
                try { aenc.close(); } catch {}
              }
            }
          }
        } catch (err) {
          if (err && err.name === "AbortError") throw err;
        }
      }

      onProgress(0.96, "正在封装 FastStart MP4...");
      const blob = this._muxMp4(width, height, fps, vSamples, avcC, aSamples, aSampleRate, aChannels, aAsc);
      onProgress(1, "导出完成");
      return { blob, ext: "mp4", mimeType: "video/mp4", engine: "webcodecs" };
    }

    /** Unified Engine Export API: format = "mp4" | "webm" | "png" | "vf" */
    async export(opts = {}) {
      const fmt = String(opts.format || "mp4").toLowerCase();
      const onProgress = opts.onProgress || (() => {});
      if (fmt === "png") {
        return await this.exportFrame(opts);
      }
      if (fmt === "vf") {
        onProgress(0.3, "正在获取 .vf 矢量母带...");
        if (opts.vfBlob) {
          onProgress(1, "下载完成");
          return { blob: opts.vfBlob, ext: "vf", mimeType: "application/octet-stream" };
        }
        if (opts.vfUrl) {
          const res = await fetch(opts.vfUrl, { signal: opts.signal || undefined });
          if (!res.ok) throw new Error("HTTP " + res.status);
          const blob = await res.blob();
          onProgress(1, "下载完成");
          return { blob, ext: "vf", mimeType: "application/octet-stream" };
        }
        throw new Error("未提供 .vf 源地址或数据");
      }
      if (fmt === "mp4") {
        try {
          const wc = await this.exportMp4WebCodecs(opts);
          if (wc && wc.blob && wc.blob.size > 0) return wc;
        } catch (err) {
          if (err && err.name === "AbortError") throw err;
          // Fall back to MediaRecorder if WebCodecs fails on this browser
        }
      }
      return await this.exportVideo({
        ...opts,
        preferFormat: fmt === "webm" ? "webm" : "mp4",
        onProgress: (p) => onProgress(p, p >= 1 ? "封装完成..." : "正在实时录制视频..."),
      });
    }

    static downloadBlob(blob, filename) {
      if (typeof document === "undefined" || !blob) return;
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = filename;
      document.body.appendChild(a);
      a.click();
      document.body.removeChild(a);
      setTimeout(() => URL.revokeObjectURL(url), 4000);
    }

    _stopAudio() {
      for (const n of this.activeNodes) {
        try { n.stop?.(); n.disconnect?.(); } catch {}
      }
      this.activeNodes = [];
      for (const n of this.audioTrackNodes) {
        try { n.stop?.(); n.disconnect?.(); } catch {}
      }
      this.audioTrackNodes = [];
      this.liveVoiceLevel = 0;
    }

    async _preloadAudioTracks(tracks, gen) {
      if (!Array.isArray(tracks) || !tracks.length || typeof fetch === "undefined") return;
      const myGen = gen !== undefined ? gen : this._loadGen;
      for (const tr of tracks) {
        if (myGen !== this._loadGen) return;
        if (!tr?.source || this.audioBuffers.has(tr.source) || this._audioPending.has(tr.source)) continue;
        this._audioPending.add(tr.source);
        try {
          let raw = this.audioRawCache.get(tr.source);
          if (!raw) {
            const res = await fetch(tr.source);
            if (myGen !== this._loadGen) return;
            if (!res.ok) continue;
            raw = await res.arrayBuffer();
            if (myGen !== this._loadGen) return;
            this.audioRawCache.set(tr.source, raw);
          }
          const ac = this._ensureAudio();
          if (!ac || myGen !== this._loadGen) return;
          const buf = await ac.decodeAudioData(raw.slice(0));
          if (myGen !== this._loadGen) return;
          this.audioBuffers.set(tr.source, buf);
        } catch {}
        finally {
          if (myGen === this._loadGen) this._audioPending.delete(tr.source);
        }
      }
    }

    _startAudioTracks(atTime) {
      const tracks = this.project?.audio;
      if (!Array.isArray(tracks) || !tracks.length || this.muted) return;
      const ac = this._ensureAudio();
      if (!ac) return;
      if (!this.voiceAnalyser) {
        this.voiceAnalyser = ac.createAnalyser();
        this.voiceAnalyser.fftSize = 256;
        this.voiceData = new Uint8Array(this.voiceAnalyser.frequencyBinCount);
        this.voiceAnalyser.connect(this._audioOut());
      }
      if (!this.bgmGain) {
        this.bgmGain = ac.createGain();
        this.bgmGain.gain.value = 1.0;
        this.bgmGain.connect(this._audioOut());
      }
      const now = ac.currentTime;
      const projDur = this.project?.duration || 60;
      const playRate = this.playbackRate || 1.0;
      for (const tr of tracks) {
        const buf = this.audioBuffers.get(tr.source);
        if (!buf) continue;
        const startAt = tr.start || 0;
        const loops = tr.loop_count && tr.loop_count > 1 ? tr.loop_count : 0;
        const isLoop = !!(tr.loop || loops > 1);
        let trackDur = tr.duration > 0
          ? tr.duration
          : loops > 1
            ? buf.duration * loops
            : (tr.loop ? Math.max(0.1, projDur - startAt) : buf.duration);
        let endAt = startAt + trackDur;
        if (typeof tr.stop_at === "number" && tr.stop_at > startAt) {
          endAt = Math.min(endAt, tr.stop_at);
        }
        if (atTime >= endAt) continue;
        const src = ac.createBufferSource();
        src.buffer = buf;
        src.loop = isLoop;
        const effRate = ((tr.rate && tr.rate > 0.25 && tr.rate < 4) ? tr.rate : 1.0) * playRate;
        src.playbackRate.value = Math.max(0.25, Math.min(4.0, effRate));
        if (tr.detune) src.detune.value = tr.detune;
        const g = ac.createGain();
        const baseVol = tr.volume ?? 1.0;
        const startDelay = Math.max(0, (startAt - atTime) / playRate);
        const remDur = Math.max(0.05, (endAt - Math.max(atTime, startAt)) / playRate);
        const absStart = now + startDelay;
        const absEnd = absStart + remDur;
        const fadeIn = Math.max(0, (tr.fade_in || 0) / playRate);
        const fadeOut = Math.max(0, (tr.fade_out || 0) / playRate);
        if (atTime <= startAt && fadeIn > 0.01) {
          g.gain.setValueAtTime(0.0001, absStart);
          g.gain.linearRampToValueAtTime(baseVol, Math.min(absEnd, absStart + fadeIn));
        } else {
          g.gain.setValueAtTime(baseVol, now);
        }
        if (fadeOut > 0.01 && absEnd - fadeOut > now) {
          g.gain.setValueAtTime(baseVol, Math.max(now, absEnd - fadeOut));
          g.gain.linearRampToValueAtTime(0.0001, absEnd);
        }
        let head = src;
        if (tr.lowpass && tr.lowpass > 80) {
          const lp = ac.createBiquadFilter();
          lp.type = "lowpass";
          lp.frequency.value = tr.lowpass;
          head.connect(lp);
          head = lp;
        }
        head.connect(g);
        const dest = tr.kind === "voice"
          ? this.voiceAnalyser
          : tr.kind === "bgm"
            ? this.bgmGain
            : (this._audioBus ? this._audioBus(tr.kind) : this._audioOut());
        g.connect(dest);
        if (tr.echo && tr.echo > 0.01) {
          const dl = ac.createDelay(1.0);
          dl.delayTime.value = tr.echo_delay || 0.16;
          const eg = ac.createGain();
          eg.gain.value = Math.min(0.65, tr.echo);
          g.connect(dl).connect(eg).connect(dest);
        }

        if (atTime <= startAt) {
          src.start(absStart, 0, remDur);
        } else {
          const offset = tr.loop ? ((atTime - startAt) % Math.max(0.1, buf.duration)) : (atTime - startAt);
          src.start(now, offset, remDur);
        }
        this.audioTrackNodes.push(src);
      }
    }

    _updateLiveVoiceAndDucking() {
      if (!this.voiceAnalyser || !this.voiceData || !this.playing || this.muted) {
        this.liveVoiceLevel = 0;
        return;
      }
      this.voiceAnalyser.getByteTimeDomainData(this.voiceData);
      let sum = 0;
      for (let i = 0; i < this.voiceData.length; i++) {
        const v = (this.voiceData[i] - 128) / 128;
        sum += v * v;
      }
      const rms = Math.sqrt(sum / this.voiceData.length);
      this.liveVoiceLevel = Math.min(1, rms * 3.8);
      if (this.bgmGain && this.audioCtx) {
        const target = this.liveVoiceLevel > 0.08 ? 0.35 : 1.0;
        this.bgmGain.gain.setTargetAtTime(target, this.audioCtx.currentTime, 0.12);
      }
    }

    _triggerCue(cue) {
      const ac = this._ensureAudio();
      const out = this._audioOut();
      if (!ac || !out) return;
      const now = ac.currentTime;
      const dur = Math.max(0.15, cue.duration || 1.5);
      const gainVal = cue.gain ?? 0.16;

      if (cue.kind === "wind" || cue.kind === "iris_whoosh") {
        const buf = ac.createBuffer(1, Math.floor(ac.sampleRate * dur), ac.sampleRate);
        const ch = buf.getChannelData(0);
        let last = 0;
        for (let i = 0; i < ch.length; i++) {
          const w = Math.random() * 2 - 1;
          last = (last + 0.04 * w) / 1.04;
          ch[i] = last * 3.2;
        }
        const src = ac.createBufferSource();
        src.buffer = buf;
        const flt = ac.createBiquadFilter();
        flt.type = "bandpass";
        flt.frequency.setValueAtTime(cue.kind === "iris_whoosh" ? 420 : 320, now);
        if (cue.kind === "iris_whoosh") flt.frequency.exponentialRampToValueAtTime(1600, now + dur * 0.65);
        flt.Q.value = cue.kind === "iris_whoosh" ? 2.4 : 1.4;
        const g = ac.createGain();
        g.gain.setValueAtTime(0.001, now);
        g.gain.linearRampToValueAtTime(gainVal, now + dur * 0.3);
        g.gain.exponentialRampToValueAtTime(0.001, now + dur);
        src.connect(flt).connect(g).connect(out);
        src.start(now);
        src.stop(now + dur + 0.05);
        this.activeNodes.push(src);
      } else if (cue.kind === "blood_drop") {
        const osc = ac.createOscillator();
        const g = ac.createGain();
        osc.type = "sine";
        osc.frequency.setValueAtTime(cue.freq || 740, now);
        osc.frequency.exponentialRampToValueAtTime(220, now + 0.16);
        g.gain.setValueAtTime(gainVal, now);
        g.gain.exponentialRampToValueAtTime(0.001, now + 0.24);
        osc.connect(g).connect(out);
        osc.start(now);
        osc.stop(now + 0.26);
        this.activeNodes.push(osc);
      } else if (cue.kind === "bird_chirp") {
        const notes = cue.notes || [1860, 2340, 2090];
        notes.forEach((f, i) => {
          const t0 = now + i * 0.14;
          const osc = ac.createOscillator();
          const g = ac.createGain();
          osc.type = "sine";
          osc.frequency.setValueAtTime(f * 0.88, t0);
          osc.frequency.exponentialRampToValueAtTime(f * 1.12, t0 + 0.08);
          g.gain.setValueAtTime(0.001, t0);
          g.gain.linearRampToValueAtTime(gainVal * 0.65, t0 + 0.02);
          g.gain.exponentialRampToValueAtTime(0.001, t0 + 0.12);
          osc.connect(g).connect(out);
          osc.start(t0);
          osc.stop(t0 + 0.14);
          this.activeNodes.push(osc);
        });
      } else if (cue.kind === "dramatic_sting") {
        const freqs = cue.notes || [73.42, 110.0, 155.56];
        freqs.forEach((f) => {
          const osc = ac.createOscillator();
          const flt = ac.createBiquadFilter();
          const g = ac.createGain();
          osc.type = "sawtooth";
          osc.frequency.setValueAtTime(f, now);
          flt.type = "lowpass";
          flt.frequency.setValueAtTime(980, now);
          flt.frequency.exponentialRampToValueAtTime(180, now + dur);
          g.gain.setValueAtTime(0.001, now);
          g.gain.linearRampToValueAtTime(gainVal / freqs.length, now + 0.04);
          g.gain.exponentialRampToValueAtTime(0.001, now + dur);
          osc.connect(flt).connect(g).connect(out);
          osc.start(now);
          osc.stop(now + dur + 0.05);
          this.activeNodes.push(osc);
        });
      } else {
        const freqs = cue.notes || [220, 261.63, 329.63, 440];
        const wave = cue.kind === "magic_hum" ? "triangle" : "sine";
        freqs.forEach((f, idx) => {
          const osc = ac.createOscillator();
          const g = ac.createGain();
          osc.type = wave;
          osc.frequency.setValueAtTime(f, now);
          if (cue.kind === "magic_hum") osc.detune.setValueAtTime((idx - 1.5) * 6, now);
          const startOff = cue.arp ? idx * 0.08 : 0;
          g.gain.setValueAtTime(0.001, now + startOff);
          g.gain.linearRampToValueAtTime(gainVal / freqs.length, now + startOff + Math.min(0.45, dur * 0.25));
          g.gain.exponentialRampToValueAtTime(0.001, now + dur);
          osc.connect(g).connect(out);
          osc.start(now + startOff);
          osc.stop(now + dur + 0.05);
          this.activeNodes.push(osc);
        });
      }
    }

    _syncAudio(prevT, nextT) {
      const cues = this.project?.sound_cues;
      if (!Array.isArray(cues) || !cues.length || this.muted) return;
      if (nextT < prevT) {
        this.firedCues.clear();
        this._stopAudio();
      }
      for (let i = 0; i < cues.length; i++) {
        if (this.firedCues.has(i)) continue;
        const c = cues[i];
        if (nextT >= c.time && nextT <= c.time + 0.35) {
          this.firedCues.add(i);
          this._triggerCue(c);
        }
      }
    }

    _tick(ts) {
      const realDt = this._actionLastTs ? Math.min(0.1, Math.max(0, (ts - this._actionLastTs) / 1000)) : 0;
      this._actionLastTs = ts;
      const actionDirty = this.project ? this._stepActionEngine(realDt) : false;

      if (this.playing && this.project) {
        const prevT = this.curTime;
        const dur = Math.max(0.1, this.project.duration || 1);
        if (this.lastTs) {
          const dt = ((ts - this.lastTs) / 1000) * this.playbackRate;
          const next = this.curTime + dt;
          if (next >= dur) {
            const lastShot = this._compiledShots?.[this._compiledShots.length - 1];
            const stopAtEnd = Array.isArray(lastShot?.on_exit) && lastShot.on_exit.some((a) => a?.action === "stop");
            if (stopAtEnd) {
              this.curTime = Math.max(0, dur - 0.002);
              this.pause();
            } else if (this.loop) {
              this.curTime = next % dur;
            } else {
              this.curTime = dur;
              this.pause();
            }
          } else {
            this.curTime = next;
          }
        }
        this.lastTs = ts;
        if (this._streamState && Math.abs(this.curTime - this._streamState.lastWindowCheckT) >= 2.0) {
          this._streamState.lastWindowCheckT = this.curTime;
          this.prepareStreamWindow(this.curTime);
        }
        this._updateLiveVoiceAndDucking();
        this._syncAudio(prevT, this.curTime);
        this.drawAt(this.curTime);
      } else {
        this.lastTs = 0;
        if (actionDirty && this.project) this.drawAt(this.curTime);
      }
      this.rafId = this._reqFrame(this._tick);
    }

    _path2d(d) {
      let p = this.pathCache.get(d);
      if (!p) {
        p = PLATFORM.createPath2D(d, this.canvas);
        if (p) this.pathCache.set(d, p);
      }
      return p;
    }

    _svgPath(d) {
      let el = this.svgPathCache.get(d);
      if (!el) {
        el = document.createElementNS(SVG_NS, "path");
        el.setAttribute("d", d);
        this.svgPathCache.set(d, el);
      }
      return el;
    }

    _rgba(c, mul = 1) {
      if (!c) return "rgba(0,0,0,0)";
      return `rgba(${Math.round(c[0])},${Math.round(c[1])},${Math.round(c[2])},${(c[3] / 255) * mul})`;
    }

    // Commercial Easing Library (cubic_bezier, back_out, elastic_out, bounce_out, spring)
    _ease(e, u) {
      u = Math.max(0, Math.min(1, u));
      if (!e || e === "linear") return u;
      if (e === "step") return u < 1 ? 0 : 1;
      if (e === "ease_in") return u * u * u;
      if (e === "ease_out") return 1 - Math.pow(1 - u, 3);
      if (e === "ease_in_out") return u < 0.5 ? 4 * u * u * u : 1 - Math.pow(-2 * u + 2, 3) / 2;
      if (e === "back_out") {
        const c1 = 1.70158, c3 = c1 + 1;
        return 1 + c3 * Math.pow(u - 1, 3) + c1 * Math.pow(u - 1, 2);
      }
      if (e === "back_in") {
        const c1 = 1.70158, c3 = c1 + 1;
        return c3 * u * u * u - c1 * u * u;
      }
      if (e === "back_in_out") {
        const c2 = 1.70158 * 1.525;
        return u < 0.5
          ? (Math.pow(2 * u, 2) * ((c2 + 1) * 2 * u - c2)) / 2
          : (Math.pow(2 * u - 2, 2) * ((c2 + 1) * (u * 2 - 2) + c2) + 2) / 2;
      }
      if (e === "elastic_out") {
        if (u === 0 || u === 1) return u;
        return Math.pow(2, -10 * u) * Math.sin((u * 10 - 0.75) * ((2 * Math.PI) / 3)) + 1;
      }
      if (e === "bounce_out") {
        const n1 = 7.5625, d1 = 2.75;
        if (u < 1 / d1) return n1 * u * u;
        if (u < 2 / d1) return n1 * (u -= 1.5 / d1) * u + 0.75;
        if (u < 2.5 / d1) return n1 * (u -= 2.25 / d1) * u + 0.9375;
        return n1 * (u -= 2.625 / d1) * u + 0.984375;
      }
      if (e === "spring" || (typeof e === "string" && e.startsWith("spring"))) {
        const m = typeof e === "string" ? e.match(/spring\(\s*([\d.]+)\s*,\s*([\d.]+)\s*\)/) : null;
        const w = m ? parseFloat(m[1]) : 10.0;
        const z = m ? parseFloat(m[2]) : 0.45;
        return 1 - Math.exp(-z * w * u) * Math.cos(w * Math.sqrt(Math.max(0.05, 1 - z * z)) * u);
      }
      if (typeof e === "string" && e.startsWith("cubic_bezier(")) {
        const nums = e.slice(13, -1).split(",").map(Number);
        if (nums.length === 4 && nums.every(isFinite)) {
          return solveCubicBezier(nums[0], nums[1], nums[2], nums[3], u);
        }
      }
      return u;
    }

    _sample(anim, t, fb) {
      if (anim === undefined || anim === null) return fb;
      if (typeof anim === "number" || typeof anim === "string" || Array.isArray(anim)) return anim;
      const kfs = anim.keyframes;
      if (!Array.isArray(kfs) || kfs.length === 0) return fb;
      const kfT = (k) => (Array.isArray(k) ? k[0] : k.time);
      const kfV = (k) => (Array.isArray(k) ? k[1] : k.value);
      const kfE = (k) => (Array.isArray(k) ? k[2] : k.easing);
      if (t <= kfT(kfs[0])) return kfV(kfs[0]);
      const last = kfs[kfs.length - 1];
      if (t >= kfT(last)) return kfV(last);
      for (let i = 0; i < kfs.length - 1; i++) {
        const k0 = kfs[i], k1 = kfs[i + 1];
        const t0 = kfT(k0), t1 = kfT(k1);
        if (t >= t0 && t <= t1) {
          const a = kfV(k0), b = kfV(k1);
          if (typeof a === "string" || typeof b === "string") return a;
          const u = this._ease(kfE(k1) || kfE(k0), (t - t0) / Math.max(1e-6, t1 - t0));
          return Array.isArray(a) ? a.map((v, idx) => v + (b[idx] - v) * u) : a + (b - a) * u;
        }
      }
      return kfV(last);
    }

    _tf(tf, t) {
      const d = tf || {};
      return {
        position: [...this._sample(d.position, t, [0, 0])],
        pivot: [...this._sample(d.pivot, t, [0, 0])],
        scale: [...this._sample(d.scale, t, [1, 1])],
        rotation: this._sample(d.rotation, t, 0),
        rotation_x: this._sample(d.rotation_x, t, 0),
        rotation_y: this._sample(d.rotation_y, t, 0),
        opacity: this._sample(d.opacity, t, 1),
        z: this._sample(d.z, t, 0),
      };
    }

    _blend(m) {
      if (m === "add") return "lighter";
      if (m === "screen") return "screen";
      if (m === "multiply") return "multiply";
      if (m === "overlay") return "overlay";
      return "source-over";
    }

    _apply25D(ctx, tf, cam, screenSpace) {
      const W = this.project.canvas.width, H = this.project.canvas.height;
      const cx = W * 0.5, cy = H * 0.5;
      if (!screenSpace && cam) {
        const persp = cam.perspective > 10 ? cam.perspective : 0;
        const zRel = (tf.z || 0) - (cam.z || 0);
        const pScale = persp > 0 ? Math.max(0.12, persp / Math.max(80, persp - zRel)) : 1.0;
        ctx.translate(cx, cy);
        ctx.scale(cam.zoom * pScale, cam.zoom * pScale);
        if (cam.roll) ctx.rotate((-cam.roll * Math.PI) / 180);
        ctx.translate(-cx - cam.position[0], -cy - cam.position[1]);
      }
      ctx.translate(tf.position[0], tf.position[1]);
      const px = tf.pivot?.[0] || 0, py = tf.pivot?.[1] || 0;
      if (px || py) ctx.translate(px, py);
      if (tf.rotation) ctx.rotate((tf.rotation * Math.PI) / 180);
      const rx = Math.cos(((tf.rotation_x || 0) * Math.PI) / 180);
      const ry = Math.cos(((tf.rotation_y || 0) * Math.PI) / 180);
      ctx.scale(tf.scale[0] * ry, tf.scale[1] * rx);
      if (px || py) ctx.translate(-px, -py);
    }

    _filters(ctx, filters, t) {
      if (!filters || !filters.length) return;
      for (const fl of filters) {
        if (fl.kind === "drop_shadow") {
          ctx.shadowOffsetX = fl.offset[0];
          ctx.shadowOffsetY = fl.offset[1];
          ctx.shadowBlur = fl.blur;
          ctx.shadowColor = this._rgba(this._sample(fl.color, t, [0, 0, 0, 180]), 1);
        } else if (fl.kind === "glow") {
          ctx.shadowOffsetX = 0;
          ctx.shadowOffsetY = 0;
          ctx.shadowBlur = fl.blur * 1.25;
          ctx.shadowColor = this._rgba(this._sample(fl.color, t, [255, 255, 255, 180]), Math.min(1, fl.strength || 1));
        } else if (fl.kind === "blur" && fl.radius > 0.5) {
          ctx.filter = `blur(${fl.radius.toFixed(1)}px)`;
        }
      }
    }

    // Analytical 2-Bone IK Solver with joint-type bend safety, soft-stretch damping, and angle clamping
    _solveIK2Bone(ik, t) {
      const root = this._sample(ik.root, t, [0, 0]);
      let target;
      if (ik.gait) {
        const g = ik.gait;
        const freq = g.freq ?? (g.kind === "run" ? 7.2 : 4.6);
        const stride = g.stride ?? (g.kind === "run" ? 36 : 26);
        const lift = g.lift ?? (g.kind === "run" ? 20 : 12);
        const phase = t * freq + (g.phase_offset || 0);
        const groundY = g.ground_y ?? (root[1] + (ik.l1 || 40) + (ik.l2 || 40) - 8);
        const fx = (g.center_x ?? root[0]) + Math.sin(phase) * stride;
        const fy = groundY - Math.max(0, Math.cos(phase)) * lift;
        target = [fx, fy];
      } else {
        target = this._sample(ik.target, t, [root[0] + 60, root[1]]);
      }
      const l1 = Math.max(1, ik.l1 || 60);
      const l2 = Math.max(1, ik.l2 || 60);
      // Joint-type anatomical bend safety: knee bends forward (+X when facing=+1), elbow bends backward
      let bend = ik.bend_dir ?? 1;
      if (ik.joint_type === "knee") bend = (ik.facing ?? 1) >= 0 ? -1 : 1;
      else if (ik.joint_type === "elbow") bend = (ik.facing ?? 1) >= 0 ? 1 : -1;

      const dx = target[0] - root[0], dy = target[1] - root[1];
      const maxReach = (l1 + l2) * 0.992;
      const minReach = Math.max(Math.abs(l1 - l2) + 2, (l1 + l2) * 0.22);
      const rawDist = Math.hypot(dx, dy);
      const dist = Math.max(minReach, Math.min(maxReach, rawDist));
      const baseAngle = Math.atan2(dy, dx);
      const cosA = Math.max(-1, Math.min(1, (l1 * l1 + dist * dist - l2 * l2) / (2 * l1 * dist)));
      const minBendRad = ((ik.min_bend_deg ?? 4) * Math.PI) / 180;
      const maxBendRad = ((ik.max_bend_deg ?? 140) * Math.PI) / 180;
      const clampedAlpha = Math.max(minBendRad * 0.5, Math.min(maxBendRad * 0.5, Math.acos(cosA)));
      const a1 = baseAngle + bend * clampedAlpha;
      const elbow = [root[0] + Math.cos(a1) * l1, root[1] + Math.sin(a1) * l1];
      const a2 = Math.atan2(target[1] - elbow[1], target[0] - elbow[0]);
      const end = [elbow[0] + Math.cos(a2) * l2, elbow[1] + Math.sin(a2) * l2];
      return { root, elbow, end, target, a1, a2, l1, l2 };
    }

    // Linear-Blend Vector Skinning along a 2-Bone IK chain (seamless bending sleeves/limbs/capes!)
    _buildSkinnedPath(vs, t) {
      const ik = this._solveIK2Bone(vs.ik_skin, t);
      const r0 = vs.ik_skin.width_root ?? 18;
      const r1 = vs.ik_skin.width_elbow ?? 14;
      const r2 = vs.ik_skin.width_end ?? 10;
      const n1x = -Math.sin(ik.a1), n1y = Math.cos(ik.a1);
      const n2x = -Math.sin(ik.a2), n2y = Math.cos(ik.a2);
      const mx = (n1x + n2x) * 0.5, my = (n1y + n2y) * 0.5;
      const mLen = Math.max(0.2, Math.hypot(mx, my));
      const enx = mx / mLen, eny = my / mLen;

      const p0L = [ik.root[0] + n1x * r0, ik.root[1] + n1y * r0];
      const p0R = [ik.root[0] - n1x * r0, ik.root[1] - n1y * r0];
      const p1L = [ik.elbow[0] + enx * r1, ik.elbow[1] + eny * r1];
      const p1R = [ik.elbow[0] - enx * r1, ik.elbow[1] - eny * r1];
      const p2L = [ik.end[0] + n2x * r2, ik.end[1] + n2y * r2];
      const p2R = [ik.end[0] - n2x * r2, ik.end[1] - n2y * r2];
      const tip = [ik.end[0] + Math.cos(ik.a2) * (r2 * 0.7), ik.end[1] + Math.sin(ik.a2) * (r2 * 0.7)];
      const cap0 = [ik.root[0] - Math.cos(ik.a1) * (r0 * 0.55), ik.root[1] - Math.sin(ik.a1) * (r0 * 0.55)];

      return `M ${p0L[0].toFixed(1)},${p0L[1].toFixed(1)} `
        + `Q ${((p0L[0] + p1L[0]) * 0.5).toFixed(1)},${((p0L[1] + p1L[1]) * 0.5).toFixed(1)} ${p1L[0].toFixed(1)},${p1L[1].toFixed(1)} `
        + `Q ${((p1L[0] + p2L[0]) * 0.5).toFixed(1)},${((p1L[1] + p2L[1]) * 0.5).toFixed(1)} ${p2L[0].toFixed(1)},${p2L[1].toFixed(1)} `
        + `Q ${tip[0].toFixed(1)},${tip[1].toFixed(1)} ${p2R[0].toFixed(1)},${p2R[1].toFixed(1)} `
        + `Q ${((p2R[0] + p1R[0]) * 0.5).toFixed(1)},${((p2R[1] + p1R[1]) * 0.5).toFixed(1)} ${p1R[0].toFixed(1)},${p1R[1].toFixed(1)} `
        + `Q ${((p1R[0] + p0R[0]) * 0.5).toFixed(1)},${((p1R[1] + p0R[1]) * 0.5).toFixed(1)} ${p0R[0].toFixed(1)},${p0R[1].toFixed(1)} `
        + `Q ${cap0[0].toFixed(1)},${cap0[1].toFixed(1)} ${p0L[0].toFixed(1)},${p0L[1].toFixed(1)} Z`;
    }

    // True Tapered Variable-Width Ink Ribbon Polygon (multi-subpath safe, cached per path + width)
    _taperedPath2D(d, baseW, taper) {
      const key = `${d}|${baseW.toFixed(2)}|${taper.start ?? 0.2}|${taper.peak ?? 1.35}|${taper.end ?? 0.2}`;
      let cached = this.taperCache.get(key);
      if (cached) return cached;
      const subpaths = d.trim().split(/(?=[Mm])/).map((s) => s.trim()).filter(Boolean);
      const samples = Math.min(48, Math.max(12, taper.samples || 22));
      const wStart = taper.start ?? 0.22;
      const wPeak = taper.peak ?? 1.35;
      const wEnd = taper.end ?? 0.22;
      let out = "";
      for (const sp of subpaths) {
        const el = this._svgPath(sp);
        const total = el.getTotalLength();
        if (!total || !isFinite(total)) continue;
        const left = [], right = [];
        const eps = Math.max(0.5, total / (samples * 4));
        for (let i = 0; i <= samples; i++) {
          const u = i / samples;
          const len = u * total;
          const pt = el.getPointAtLength(len);
          const pPrev = el.getPointAtLength(Math.max(0, len - eps));
          const pNext = el.getPointAtLength(Math.min(total, len + eps));
          const tx = pNext.x - pPrev.x, ty = pNext.y - pPrev.y;
          const tl = Math.max(1e-4, Math.hypot(tx, ty));
          const nx = -ty / tl, ny = tx / tl;
          const env = Math.sin(u * Math.PI);
          const endLerp = wStart + (wEnd - wStart) * u;
          const halfW = baseW * 0.5 * (endLerp + (wPeak - endLerp) * Math.pow(env, 0.75));
          left.push([pt.x + nx * halfW, pt.y + ny * halfW]);
          right.push([pt.x - nx * halfW, pt.y - ny * halfW]);
        }
        out += `M ${left[0][0].toFixed(1)},${left[0][1].toFixed(1)}`;
        for (let i = 1; i < left.length; i++) out += ` L ${left[i][0].toFixed(1)},${left[i][1].toFixed(1)}`;
        for (let i = right.length - 1; i >= 0; i--) out += ` L ${right[i][0].toFixed(1)},${right[i][1].toFixed(1)}`;
        out += " Z ";
      }
      if (!out) return null;
      cached = new Path2D(out);
      this.taperCache.set(key, cached);
      return cached;
    }

    _bezierToD(bp) {
      if (!bp || !bp.start || !Array.isArray(bp.segments)) return "";
      let d = `M ${bp.start[0].toFixed(2)},${bp.start[1].toFixed(2)}`;
      for (const seg of bp.segments) {
        d += ` C ${seg.ctrl1[0].toFixed(2)},${seg.ctrl1[1].toFixed(2)} ${seg.ctrl2[0].toFixed(2)},${seg.ctrl2[1].toFixed(2)} ${seg.to[0].toFixed(2)},${seg.to[1].toFixed(2)}`;
      }
      if (bp.closed) d += " Z";
      return d;
    }

    _lerpBezier(a, b, u) {
      if (!a || !b || !a.segments || !b.segments) return this._bezierToD(u < 0.5 ? a : b);
      const n = Math.max(a.segments.length, b.segments.length);
      const pt = (p0, p1) => [p0[0] + (p1[0] - p0[0]) * u, p0[1] + (p1[1] - p0[1]) * u];
      const s = pt(a.start, b.start);
      let d = `M ${s[0].toFixed(2)},${s[1].toFixed(2)}`;
      for (let i = 0; i < n; i++) {
        const sa = a.segments[Math.min(i, a.segments.length - 1)];
        const sb = b.segments[Math.min(i, b.segments.length - 1)];
        const c1 = pt(sa.ctrl1, sb.ctrl1);
        const c2 = pt(sa.ctrl2, sb.ctrl2);
        const to = pt(sa.to, sb.to);
        d += ` C ${c1[0].toFixed(2)},${c1[1].toFixed(2)} ${c2[0].toFixed(2)},${c2[1].toFixed(2)} ${to[0].toFixed(2)},${to[1].toFixed(2)}`;
      }
      if (a.closed || b.closed) d += " Z";
      return d;
    }

    // Multi-Bone Chain Cloth / Hair Wave Skinning (4-8 segment S-wave propagation!)
    _buildChainSkinnedPath(cs, t) {
      const root = this._sample(cs.root, t, [0, 0]);
      const n = Math.min(12, Math.max(2, cs.segments || 6));
      const segLen = cs.seg_len || 28;
      const baseDeg = this._sample(cs.base_angle_deg, t, 90);
      const ampDeg = this._sample(cs.wave_amp_deg, t, 14);
      const freq = cs.wave_freq ?? 2.2;
      const phaseStep = cs.wave_phase_step ?? 0.72;
      const stiff = cs.stiffness ?? 0.85;
      const widths = Array.isArray(cs.widths) && cs.widths.length >= 2 ? cs.widths : [18, 28, 10];

      const joints = [[root[0], root[1]]];
      const angles = [];
      let cx = root[0], cy = root[1];
      let curDeg = baseDeg;
      for (let i = 0; i < n; i++) {
        const frac = (i + 1) / n;
        const wave = Math.sin(t * freq - i * phaseStep + (cs.phase || 0)) * ampDeg * Math.pow(frac, stiff);
        curDeg = baseDeg + wave;
        const rad = (curDeg * Math.PI) / 180;
        angles.push(rad);
        cx += Math.cos(rad) * segLen;
        cy += Math.sin(rad) * segLen;
        joints.push([cx, cy]);
      }

      const sampleWidth = (u) => {
        const idxF = u * (widths.length - 1);
        const i0 = Math.floor(idxF), i1 = Math.min(widths.length - 1, i0 + 1);
        return widths[i0] + (widths[i1] - widths[i0]) * (idxF - i0);
      };

      const left = [], right = [];
      for (let i = 0; i <= n; i++) {
        const a = i === 0 ? angles[0] : i === n ? angles[n - 1] : (angles[i - 1] + angles[i]) * 0.5;
        const nx = -Math.sin(a), ny = Math.cos(a);
        const w = sampleWidth(i / n);
        left.push([joints[i][0] + nx * w, joints[i][1] + ny * w]);
        right.push([joints[i][0] - nx * w, joints[i][1] - ny * w]);
      }

      let d = `M ${left[0][0].toFixed(1)},${left[0][1].toFixed(1)}`;
      for (let i = 1; i < left.length; i++) {
        const prev = left[i - 1], cur = left[i];
        d += ` Q ${((prev[0] + cur[0]) * 0.5).toFixed(1)},${((prev[1] + cur[1]) * 0.5).toFixed(1)} ${cur[0].toFixed(1)},${cur[1].toFixed(1)}`;
      }
      const lastA = angles[n - 1];
      const tipW = sampleWidth(1);
      const tip = [joints[n][0] + Math.cos(lastA) * tipW * 0.65, joints[n][1] + Math.sin(lastA) * tipW * 0.65];
      d += ` Q ${tip[0].toFixed(1)},${tip[1].toFixed(1)} ${right[n][0].toFixed(1)},${right[n][1].toFixed(1)}`;
      for (let i = right.length - 2; i >= 0; i--) {
        const prev = right[i + 1], cur = right[i];
        d += ` Q ${((prev[0] + cur[0]) * 0.5).toFixed(1)},${((prev[1] + cur[1]) * 0.5).toFixed(1)} ${cur[0].toFixed(1)},${cur[1].toFixed(1)}`;
      }
      return d + " Z";
    }

    _morphSvgD(d0, d1, u) {
      if (u <= 0.001) return d0;
      if (u >= 0.999) return d1;
      const tokRe = /([a-zA-Z])|(-?\d*\.?\d+(?:e[-+]?\d+)?)/g;
      const t0 = d0.match(tokRe) || [];
      const t1 = d1.match(tokRe) || [];
      if (t0.length === t1.length && t0.length > 0) {
        let match = true;
        const out = new Array(t0.length);
        for (let i = 0; i < t0.length; i++) {
          const a = t0[i], b = t1[i];
          const isCmdA = /^[a-zA-Z]$/.test(a), isCmdB = /^[a-zA-Z]$/.test(b);
          if (isCmdA !== isCmdB || (isCmdA && a !== b)) { match = false; break; }
          out[i] = isCmdA ? a : (parseFloat(a) + (parseFloat(b) - parseFloat(a)) * u).toFixed(2);
        }
        if (match) return out.join(" ");
      }
      // Fallback: arc-length resampled smooth morph for arbitrary topologies
      try {
        const el0 = this._svgPath(d0), el1 = this._svgPath(d1);
        const len0 = el0.getTotalLength(), len1 = el1.getTotalLength();
        if (len0 > 0 && len1 > 0) {
          const N = 24;
          const pts = [];
          for (let i = 0; i <= N; i++) {
            const p0 = el0.getPointAtLength((i / N) * len0);
            const p1 = el1.getPointAtLength((i / N) * len1);
            pts.push(`${i === 0 ? "M" : "L"} ${(p0.x + (p1.x - p0.x) * u).toFixed(1)},${(p0.y + (p1.y - p0.y) * u).toFixed(1)}`);
          }
          if (/[Zz]\s*$/.test(d0) || /[Zz]\s*$/.test(d1)) pts.push("Z");
          return pts.join(" ");
        }
      } catch {}
      return u < 0.5 ? d0 : d1;
    }

    _resolveShapeD(vs, t) {
      if (vs.ik_skin) return this._buildSkinnedPath(vs, t);
      if (vs.chain_skin) return this._buildChainSkinnedPath(vs.chain_skin, t);
      if (Array.isArray(vs.path_keyframes) && vs.path_keyframes.length) {
        const kfs = vs.path_keyframes;
        if (kfs[0].path) {
          if (t <= kfs[0].time) return this._bezierToD(kfs[0].path);
          const last = kfs[kfs.length - 1];
          if (t >= last.time) return this._bezierToD(last.path);
          for (let i = 0; i < kfs.length - 1; i++) {
            const k0 = kfs[i], k1 = kfs[i + 1];
            if (t >= k0.time && t <= k1.time) {
              const u = this._ease(k1.easing || k0.easing, (t - k0.time) / Math.max(1e-6, k1.time - k0.time));
              return this._lerpBezier(k0.path, k1.path, u);
            }
          }
          return this._bezierToD(last.path);
        }
        // Smooth SVG `d` Path Morphing (`{ time, d, easing }` OR compact `[time, d, easing]`)
        const norm = kfs.map((k) => Array.isArray(k) ? { time: k[0], d: k[1], easing: k[2] || "ease_in_out" } : { time: k.time ?? k.t ?? 0, d: k.d, easing: k.easing || "ease_in_out" }).filter((k) => k.d);
        if (norm.length) {
          if (t <= norm[0].time) return norm[0].d;
          const lastD = norm[norm.length - 1];
          if (t >= lastD.time) return lastD.d;
          for (let i = 0; i < norm.length - 1; i++) {
            const a = norm[i], b = norm[i + 1];
            if (t >= a.time && t <= b.time) {
              const span = Math.max(1e-5, b.time - a.time);
              let u = (t - a.time) / span;
              if (a.easing === "step") u = 0;
              else if (a.easing !== "linear") u = u * u * (3 - 2 * u);
              return this._morphSvgD(a.d, b.d, u);
            }
          }
          return lastD.d;
        }
      }
      return vs.d || "";
    }

    _resolveImageUrl(src) {
      if (!src || typeof src !== "string") return "";
      if (src.startsWith("data:") || src.startsWith("http://") || src.startsWith("https://") || src.startsWith("/") || src.startsWith("blob:")) {
        return src;
      }
      if (typeof window !== "undefined" && window.location && window.location.protocol.startsWith("http")) {
        return `/api/file?path=${encodeURIComponent(src)}`;
      }
      return src;
    }

    _getOrLoadImage(src) {
      if (!src) return null;
      const existing = this.imageCache.get(src);
      if (existing) return existing;
      const img = PLATFORM.createImage(this.canvas);
      if (!img) return null;
      img.crossOrigin = "anonymous";
      const rec = { img, loaded: false, failed: false };
      this.imageCache.set(src, rec);
      const p = new Promise((resolve) => {
        img.onload = () => {
          rec.loaded = true;
          if (this.project && !this.playing) this.drawAt(this.curTime);
          resolve(rec);
        };
        img.onerror = () => { rec.failed = true; resolve(rec); };
      });
      this._pendingImages.push(p);
      img.src = this._resolveImageUrl(src);
      return rec;
    }

    _preloadImages(project) {
      this._pendingImages = [];
      const visitLayers = (layers) => {
        if (!Array.isArray(layers)) return;
        for (const l of layers) {
          if (l?.image?.source) this._getOrLoadImage(l.image.source);
          if (l?.video?.source) this._getOrLoadVideo(l.video.source, l.video);
        }
      };
      for (const sym of project.symbols || []) visitLayers(sym.layers);
      for (const st of Array.isArray(project.stages) ? project.stages : Object.values(project.stages || {})) visitLayers(st?.layers);
      for (const sh of project.shots || []) { visitLayers(sh.layers); visitLayers(sh.extra_layers); }
    }

    async waitForImages() {
      if (this._pendingImages && this._pendingImages.length) {
        await Promise.all(this._pendingImages);
      }
    }

    _getOrLoadVideo(src, opts) {
      if (!src || typeof document === "undefined") return null;
      const existing = this.videoCache.get(src);
      if (existing) return existing;
      const vid = document.createElement("video");
      vid.crossOrigin = "anonymous";
      vid.playsInline = true;
      vid.muted = opts && opts.muted === false ? false : true;
      vid.loop = !!(opts && opts.loop_video);
      vid.preload = "auto";
      const rec = { video: vid, loaded: false, failed: false };
      this.videoCache.set(src, rec);
      vid.addEventListener("loadeddata", () => {
        rec.loaded = true;
        if (this.project && !this.playing) this.drawAt(this.curTime);
      });
      vid.addEventListener("error", () => { rec.failed = true; });
      vid.src = this._resolveImageUrl(src);
      return rec;
    }

    _drawVideoPart(ctx, v, localTime) {
      if (!v || !v.source) return;
      const rec = this._getOrLoadVideo(v.source, v);
      if (!rec || rec.failed || !rec.video) return;
      const el = rec.video;
      const start = v.start || 0;
      let targetTime = Math.max(0, (localTime || 0) - start);
      if (el.duration && isFinite(el.duration) && el.duration > 0) {
        targetTime = v.loop_video ? (targetTime % el.duration) : Math.min(targetTime, el.duration - 0.02);
      }
      if (el.readyState >= 2) {
        if (Math.abs((el.currentTime || 0) - targetTime) > (this.playing ? 0.18 : 0.04)) {
          try { el.currentTime = targetTime; } catch (_) {}
        }
        if (this.playing && el.paused) {
          el.play().catch(() => {});
        } else if (!this.playing && !el.paused) {
          el.pause();
        }
        const dw = v.width || el.videoWidth || 320;
        const dh = v.height || el.videoHeight || 240;
        ctx.drawImage(el, 0, 0, dw, dh);
      }
    }

    _drawImagePart(ctx, im) {
      if (!im || !im.source) return;
      const rec = this._getOrLoadImage(im.source);
      if (!rec || !rec.loaded || rec.failed) return;
      const img = rec.img;
      const crop = Array.isArray(im.crop) && im.crop.length === 4 ? im.crop : null;
      const sw = crop ? crop[2] : (img.naturalWidth || img.width || 1);
      const sh = crop ? crop[3] : (img.naturalHeight || img.height || 1);
      const dw = im.width || sw;
      const dh = im.height || sh;
      const ax = Array.isArray(im.anchor) ? im.anchor[0] : 0.5;
      const ay = Array.isArray(im.anchor) ? im.anchor[1] : 0.5;
      const dx = (im.x || 0) - dw * ax;
      const dy = (im.y || 0) - dh * ay;
      if (crop) {
        ctx.drawImage(img, crop[0], crop[1], crop[2], crop[3], dx, dy, dw, dh);
      } else {
        ctx.drawImage(img, dx, dy, dw, dh);
      }
    }

    _drawShape(ctx, vs, t, ovColor, celShade) {
      const d = this._resolveShapeD(vs, t);
      if (!d) return;
      let deformed = false;
      if (Array.isArray(vs.deforms) && vs.deforms.length) {
        for (const df of vs.deforms) {
          if (df.kind === "squash_stretch") {
            const amt = this._sample(df.amount, t, 0);
            if (Math.abs(amt) > 0.001) {
              if (!deformed) { ctx.save(); deformed = true; }
              const pv = df.pivot || [0, 0];
              ctx.translate(pv[0], pv[1]);
              ctx.scale(1 + amt, 1 / Math.max(0.3, 1 + amt));
              ctx.translate(-pv[0], -pv[1]);
            }
          } else if (df.kind === "wind_flow") {
            const sway = Math.sin(t * (df.speed || 1.4)) * ((df.strength || 8) / Math.max(40, df.span || 140)) * 0.14;
            if (!deformed) { ctx.save(); deformed = true; }
            ctx.transform(1, 0, sway, 1, 0, 0);
          }
        }
      }
      const isDynamic = !!(vs.ik_skin || vs.chain_skin || vs.path_keyframes?.length);
      const p2d = isDynamic ? new Path2D(d) : this._path2d(d);
      const compiledRec = (typeof d === "string" && d.startsWith("vfp://") && this.project?._vfCompiledPaths)
        ? this.project._vfCompiledPaths.get(d)
        : null;
      const fillRule = compiledRec
        ? (compiledRec.evenOdd ? "evenodd" : "nonzero")
        : ((d.match(/[Mm]/g) || []).length > 1 ? "evenodd" : "nonzero");

      if (vs.fill || ovColor) {
        let customFilled = false;
        if (ovColor) {
          ctx.fillStyle = this._rgba(ovColor, 1);
        } else if (vs.fill.kind === "solid") {
          ctx.fillStyle = this._rgba(this._sample(vs.fill.color, t, [255, 255, 255, 255]), 1);
        } else if (vs.fill.kind === "linear_gradient") {
          const g = ctx.createLinearGradient(vs.fill.start[0], vs.fill.start[1], vs.fill.end[0], vs.fill.end[1]);
          if (vs.fill.stops && vs.fill.stops.length >= 2) {
            for (const s of vs.fill.stops) g.addColorStop(s.offset, this._rgba(this._sample(s.color, t, [255, 255, 255, 255]), 1));
          } else {
            g.addColorStop(0, this._rgba(this._sample(vs.fill.color_start, t, [255, 255, 255, 255]), 1));
            g.addColorStop(1, this._rgba(this._sample(vs.fill.color_end, t, [0, 0, 0, 255]), 1));
          }
          ctx.fillStyle = g;
        } else if (vs.fill.kind === "radial_gradient") {
          const g = ctx.createRadialGradient(
            vs.fill.center[0], vs.fill.center[1], 0,
            vs.fill.center[0], vs.fill.center[1], Math.max(1, vs.fill.radius)
          );
          if (vs.fill.stops && vs.fill.stops.length >= 2) {
            for (const s of vs.fill.stops) g.addColorStop(s.offset, this._rgba(this._sample(s.color, t, [255, 255, 255, 255]), 1));
          } else {
            g.addColorStop(0, this._rgba(this._sample(vs.fill.color_inner, t, [255, 255, 255, 255]), 1));
            g.addColorStop(1, this._rgba(this._sample(vs.fill.color_outer, t, [0, 0, 0, 255]), 1));
          }
          ctx.fillStyle = g;
        } else if (vs.fill.kind === "matrix_radial_gradient" && Array.isArray(vs.fill.matrix)) {
          customFilled = true;
          const [a, b, c, dM, tx, ty] = vs.fill.matrix;
          const focal = Math.max(-0.98, Math.min(0.98, vs.fill.focal_point || 0));
          ctx.save();
          ctx.clip(p2d, fillRule);
          ctx.transform(a, b, c, dM, tx, ty);
          const g = ctx.createRadialGradient(focal * 819.2, 0, 0, 0, 0, 819.2);
          if (vs.fill.stops && vs.fill.stops.length >= 2) {
            for (const s of vs.fill.stops) g.addColorStop(s.offset, this._rgba(this._sample(s.color, t, [255, 255, 255, 255]), 1));
          } else {
            g.addColorStop(0, this._rgba(this._sample(vs.fill.color_inner, t, [255, 255, 255, 255]), 1));
            g.addColorStop(1, this._rgba(this._sample(vs.fill.color_outer, t, [0, 0, 0, 255]), 1));
          }
          ctx.fillStyle = g;
          ctx.fillRect(-16384, -16384, 32768, 32768);
          ctx.restore();
        } else if (vs.fill.kind === "bitmap" && vs.fill.source) {
          customFilled = true;
          const rec = this._getOrLoadImage(vs.fill.source);
          if (rec && rec.loaded && !rec.failed && rec.img) {
            ctx.save();
            ctx.imageSmoothingEnabled = vs.fill.smoothed !== false;
            const pat = ctx.createPattern(rec.img, vs.fill.repeat ? "repeat" : "no-repeat");
            if (pat) {
              if (Array.isArray(vs.fill.matrix) && vs.fill.matrix.length === 6 && typeof DOMMatrix !== "undefined" && pat.setTransform) {
                const [a, b, c, dM, tx, ty] = vs.fill.matrix;
                pat.setTransform(new DOMMatrix([a, b, c, dM, tx, ty]));
              }
              ctx.fillStyle = pat;
              ctx.fill(p2d, fillRule);
            }
            ctx.restore();
          }
        }
        if (!customFilled) ctx.fill(p2d, fillRule);

        // Scale-Aware Scene-Light Auto Cel-Shading & Rim Light
        // Skips tiny detail shapes (< 42px) and soft radial gradients (blush/glow/halo) so details never get haloed!
        const sp = this.project?.style_profile;
        const extent = this._estimatePathExtent(d);
        const isSoftRadial = vs.fill?.kind === "radial_gradient";
        const effCel = celShade ? celShade : (celShade === undefined && !isSoftRadial && extent >= 48 ? sp?.default_cel_shade : false);
        if (effCel && this._curLight && extent >= 26) {
          const sl = this._curLight;
          const ang = ((sl.angle_deg ?? 35) * Math.PI) / 180;
          const lx = Math.cos(ang), ly = Math.sin(ang);
          const rimStrength = typeof effCel === "object" ? (effCel.rim ?? 1) : 1;
          const shStrength = typeof effCel === "object" ? (effCel.shadow ?? 0.85) : 0.85;
          ctx.save();
          ctx.clip(p2d, fillRule);
          if (shStrength > 0.01 && sl.shadow_color) {
            const off = Math.min(sl.shadow_offset ?? 7, extent * 0.14);
            ctx.save();
            ctx.globalCompositeOperation = "multiply";
            ctx.globalAlpha *= shStrength;
            ctx.strokeStyle = this._rgba(sl.shadow_color, 1);
            ctx.lineWidth = off * 2.1;
            ctx.translate(-lx * off, -ly * off);
            ctx.stroke(p2d);
            ctx.restore();
          }
          if (rimStrength > 0.01 && sl.rim_color) {
            const rw = Math.min(sl.rim_width ?? 3.5, extent * 0.08);
            ctx.save();
            ctx.globalCompositeOperation = "screen";
            ctx.globalAlpha *= rimStrength;
            ctx.strokeStyle = this._rgba(sl.rim_color, 1);
            ctx.lineWidth = rw * 2.0;
            ctx.translate(lx * rw * 0.85, ly * rw * 0.85);
            ctx.stroke(p2d);
            ctx.restore();
          }
          ctx.restore();
        }
      }

      if (vs.stroke) {
        const sp = this.project?.style_profile;
        const extent = this._estimatePathExtent(d);
        const w = this._sample(vs.stroke.width, t, 1) * (sp?.stroke_scale ?? 1);
        if (w > 0.05) {
          const col = this._rgba(this._sample(vs.stroke.color, t, [255, 255, 255, 255]), 1);
          if (vs.stroke.taper && !isDynamic) {
            const tp = this._taperedPath2D(d, w, typeof vs.stroke.taper === "object" ? vs.stroke.taper : {});
            if (tp) {
              ctx.fillStyle = col;
              ctx.fill(tp);
            }
          } else {
            ctx.strokeStyle = col;
            ctx.lineCap = "round";
            ctx.lineJoin = "round";
            if ((vs.stroke.ink || (sp?.force_ink && extent >= 36)) && w >= 1.2) {
              ctx.save();
              ctx.translate(0.7, 0.9);
              ctx.lineWidth = w * 1.18;
              ctx.globalAlpha *= 0.45;
              ctx.stroke(p2d);
              ctx.restore();
            }
            ctx.lineWidth = w;
            ctx.stroke(p2d);
          }
        }
      }
      // Articulated Hand End-Effector on 2-Bone IK limbs (zero missing hands, locked to wrist!)
      if (vs.ik_skin && vs.ik_skin.hand_color) {
        const ik = this._solveIK2Bone(vs.ik_skin, t);
        const ang = Math.atan2(ik.end[1] - ik.elbow[1], ik.end[0] - ik.elbow[0]);
        const hr = vs.ik_skin.hand_radius || Math.max(6.5, (vs.ik_skin.width_tip || 6.5) * 1.18);
        ctx.save();
        ctx.translate(ik.end[0], ik.end[1]);
        ctx.rotate(ang);
        ctx.fillStyle = this._rgba(vs.ik_skin.hand_color, 1);
        ctx.beginPath();
        ctx.ellipse(hr * 0.45, 0, hr * 1.08, hr * 0.86, 0, 0, Math.PI * 2);
        ctx.fill();
        if (vs.stroke) {
          ctx.strokeStyle = this._rgba(vs.stroke.color || [24, 24, 34, 220], 1);
          ctx.lineWidth = Math.max(1.2, (vs.stroke.width || 1.6) * 0.85);
          ctx.stroke();
        }
        ctx.restore();
      }
      // Runtime Rig Debug Overlay (draws IK bones, joints, & targets directly on canvas!)
      if (this.debugRig && vs.ik_skin) {
        const ik = this._solveIK2Bone(vs.ik_skin, t);
        ctx.save();
        ctx.strokeStyle = "#22d3ee";
        ctx.lineWidth = 2.5;
        ctx.beginPath();
        ctx.moveTo(ik.root[0], ik.root[1]);
        ctx.lineTo(ik.elbow[0], ik.elbow[1]);
        ctx.lineTo(ik.end[0], ik.end[1]);
        ctx.stroke();
        for (const [jx, jy, col] of [[ik.root[0], ik.root[1], "#facc15"], [ik.elbow[0], ik.elbow[1], "#22d3ee"], [ik.end[0], ik.end[1], "#4ade80"], [ik.target[0], ik.target[1], "#f43f5e"]]) {
          ctx.fillStyle = col;
          ctx.beginPath();
          ctx.arc(jx, jy, 4.5, 0, Math.PI * 2);
          ctx.fill();
        }
        ctx.restore();
      }
      if (deformed) ctx.restore();
    }

    _hasActiveVoiceTrack(globalT, speaker) {
      const tracks = this.project?.audio;
      if (!Array.isArray(tracks) || !tracks.length) return false;
      for (const tr of tracks) {
        if ((tr.kind || "") !== "voice") continue;
        if (speaker && speaker !== "any" && (!tr.speaker || tr.speaker !== speaker)) continue;
        const local = globalT - (tr.start || 0);
        const dur = tr.duration || 0;
        if (local >= 0 && (dur <= 0 || local <= dur)) return true;
      }
      return false;
    }

    _sampleVoiceViseme(globalT, speaker) {
      const tracks = this.project?.audio;
      if (!Array.isArray(tracks) || !tracks.length) return null;
      for (const tr of tracks) {
        if ((tr.kind || "") !== "voice") continue;
        if (speaker && speaker !== "any" && (!tr.speaker || tr.speaker !== speaker)) continue;
        const local = globalT - (tr.start || 0);
        const dur = tr.duration || 0;
        if (local < 0 || (dur > 0 && local > dur)) continue;
        if (Array.isArray(tr.visemes) && tr.visemes.length > 0) {
          let code = "X";
          for (const cue of tr.visemes) {
            if (local >= cue[0]) code = cue[1];
            else break;
          }
          return code;
        }
      }
      return null;
    }

    _sampleVoiceEnvelope(globalT, speaker) {
      const tracks = this.project?.audio;
      if (!Array.isArray(tracks) || !tracks.length) return 0;
      let peak = 0;
      for (const tr of tracks) {
        if ((tr.kind || "") !== "voice") continue;
        if (speaker && speaker !== "any" && (!tr.speaker || tr.speaker !== speaker)) continue;
        const local = globalT - (tr.start || 0);
        const dur = tr.duration || 0;
        if (local < 0 || (dur > 0 && local > dur)) continue;
        if (Array.isArray(tr.envelope) && tr.envelope.length > 0) {
          const efps = tr.envelope_fps || 15;
          const idxF = local * efps;
          const i0 = Math.floor(idxF);
          if (i0 >= 0 && i0 < tr.envelope.length) {
            const i1 = Math.min(tr.envelope.length - 1, i0 + 1);
            const f = idxF - i0;
            const v = (tr.envelope[i0] * (1 - f) + tr.envelope[i1] * f) / 9;
            if (v > peak) peak = v;
          }
        } else {
          // Fallback syllabic cadence if envelope not precomputed
          const syll = Math.max(0, Math.sin(local * 14.5) * 0.55 + Math.sin(local * 23.1) * 0.3 + 0.35);
          if (syll > peak) peak = syll;
        }
      }
      return Math.max(0, Math.min(1, peak));
    }

    _sampleClipCurve(frames, t) {
      if (!Array.isArray(frames) || !frames.length) return 0;
      if (frames.length === 1 || t <= frames[0][0]) return frames[0][1];
      const last = frames[frames.length - 1];
      if (t >= last[0]) return last[1];
      for (let i = 0; i < frames.length - 1; i++) {
        const a = frames[i], b = frames[i + 1];
        if (t >= a[0] && t <= b[0]) {
          const span = b[0] - a[0];
          if (span <= 1e-6) return b[1];
          const u = (t - a[0]) / span;
          const ease = a[2] || "ease_in_out";
          let e = u;
          if (ease === "step") e = 0;
          else if (ease === "linear") e = u;
          else if (ease === "ease_in") e = u * u * u;
          else if (ease === "ease_out") e = 1 - Math.pow(1 - u, 3);
          else if (ease === "back_out") { const c1 = 1.70158, c3 = c1 + 1; e = 1 + c3 * Math.pow(u - 1, 3) + c1 * Math.pow(u - 1, 2); }
          else e = u * u * (3 - 2 * u); // smoothstep ease_in_out
          return a[1] + (b[1] - a[1]) * e;
        }
      }
      return last[1];
    }

    _evalMotionTracks(sym, inst, localT, rigVals, activeSlots) {
      const tracks = inst.motion_tracks;
      if (!Array.isArray(tracks) || !tracks.length) return;
      const accum = {};
      const wSum = {};
      let bestSlotW = {};
      for (const tr of tracks) {
        if (!tr || !tr.clip) continue;
        const clip = (sym.animations && sym.animations[tr.clip]) || (this.project?.animations && this.project.animations[tr.clip]);
        if (!clip) continue;
        const from = tr.from ?? 0;
        const to = tr.to ?? Infinity;
        if (localT < from - 1e-4 || localT > to + 1e-4) continue;
        const bi = tr.blend_in ?? 0.2;
        const bo = tr.blend_out ?? 0.2;
        let w = tr.weight ?? 1.0;
        if (bi > 1e-4 && localT - from < bi) {
          const u = Math.max(0, Math.min(1, (localT - from) / bi));
          w *= u * u * (3 - 2 * u);
        }
        if (Number.isFinite(to) && bo > 1e-4 && to - localT < bo) {
          const u = Math.max(0, Math.min(1, (to - localT) / bo));
          w *= u * u * (3 - 2 * u);
        }
        if (w <= 0.001) continue;
        const dur = Math.max(0.05, clip.duration || 1.0);
        const speed = tr.speed ?? 1.0;
        let ct = (localT - from) * speed + (tr.phase ?? 0);
        const loop = tr.loop !== undefined ? tr.loop : (clip.loop !== false);
        ct = loop ? (((ct % dur) + dur) % dur) : Math.max(0, Math.min(dur, ct));

        if (clip.bones) {
          for (const [bId, chans] of Object.entries(clip.bones)) {
            if (!chans) continue;
            for (const ch of ["rot", "x", "y"]) {
              if (!chans[ch]) continue;
              const key = `bone_${bId}_${ch}`;
              const v = this._sampleClipCurve(chans[ch], ct);
              accum[key] = (accum[key] || 0) + v * w;
              wSum[key] = (wSum[key] || 0) + w;
            }
          }
        }
        if (clip.rig_params) {
          for (const [pk, curve] of Object.entries(clip.rig_params)) {
            const v = this._sampleClipCurve(curve, ct);
            accum[pk] = (accum[pk] || 0) + v * w;
            wSum[pk] = (wSum[pk] || 0) + w;
          }
        }
        if (clip.slots && activeSlots) {
          for (const [sk, frames] of Object.entries(clip.slots)) {
            if (!Array.isArray(frames) || !frames.length) continue;
            if (w >= (bestSlotW[sk] || 0)) {
              let val = frames[0][1];
              for (const f of frames) { if (ct >= f[0]) val = f[1]; }
              activeSlots[sk] = val;
              bestSlotW[sk] = w;
            }
          }
        }
      }
      for (const [key, sum] of Object.entries(accum)) {
        const ws = wSum[key] || 1;
        const blended = ws > 1 ? sum / ws : sum;
        rigVals[key] = (rigVals[key] || 0) + blended;
      }
    }

    _solveSkeleton(sym, st, rigVals) {
      const bones = sym?.skeleton?.bones;
      if (!Array.isArray(bones) || !bones.length) return null;
      const byId = new Map();
      for (const b of bones) if (b && b.id) byId.set(b.id, b);
      const solved = new Map();
      const autoBreath = sym.skeleton.auto_breath !== false;
      const breath = autoBreath ? Math.sin(st * 2.15) : 0;

      const evalBone = (b, depth = 0) => {
        if (solved.has(b.id)) return solved.get(b.id);
        if (depth > 16) return { x: 0, y: 0, rot: 0, sx: 1, sy: 1, dx: 0, dy: 0, drot: 0, restX: b.x || 0, restY: b.y || 0 };
        const rx = b.x || 0, ry = b.y || 0, rrot = b.rot || 0;
        let ox = rigVals[`bone_${b.id}_x`] || 0;
        let oy = rigVals[`bone_${b.id}_y`] || 0;
        let orot = rigVals[`bone_${b.id}_rot`] || 0;
        if (autoBreath) {
          if (b.id === "chest" || b.id === "spine") { oy += breath * -1.4; orot += breath * 0.6; }
          else if (b.id === "head") { orot += Math.sin(st * 1.45 + 0.7) * 1.1; }
        }
        if (b.id === "head") {
          orot += (rigVals.head_yaw || 0) * 6.5;
          oy += (rigVals.head_pitch || 0) * 3.5;
        }
        // Anatomical Joint Angle Limits (Spine / Mixamo style physiological clamps)
        const lim = b.limits || (
          b.id === "head" ? [-35, 35] :
          b.id === "neck" ? [-25, 25] :
          b.id === "hip" ? [-110, 110] :
          (b.id === "spine" || b.id === "chest" || b.id === "torso") ? [-45, 45] :
          (b.id === "arm_l" || b.id === "arm_r" || b.id === "upper_arm_l" || b.id === "upper_arm_r") ? [-165, 165] :
          (b.id === "forearm_l" || b.id === "forearm_r") ? [-150, 150] :
          (b.id === "hand_l" || b.id === "hand_r") ? [-70, 70] :
          (b.id === "leg_l" || b.id === "leg_r" || b.id === "thigh_l" || b.id === "thigh_r") ? [-105, 105] :
          (b.id === "shin_l" || b.id === "shin_r") ? [-135, 135] :
          (b.id === "foot_l" || b.id === "foot_r") ? [-60, 60] :
          (b.id === "skirt" || b.id === "skirt_l" || b.id === "skirt_r" || b.id === "cape" || b.id === "hair_back") ? [-45, 45] : null
        );
        if (lim) orot = Math.max(lim[0], Math.min(lim[1], orot));
        let wx = rx + ox, wy = ry + oy, wrot = rrot + orot;
        let restWx = rx, restWy = ry, restWrot = rrot;
        if (b.parent && byId.has(b.parent)) {
          const p = evalBone(byId.get(b.parent), depth + 1);
          const pr = (p.rot * Math.PI) / 180;
          const pc = Math.cos(pr), ps = Math.sin(pr);
          wx = p.x + (rx + ox) * pc - (ry + oy) * ps;
          wy = p.y + (rx + ox) * ps + (ry + oy) * pc;
          wrot = p.rot + rrot + orot;
          const rpr = (p.restRot * Math.PI) / 180;
          const rpc = Math.cos(rpr), rps = Math.sin(rpr);
          restWx = p.restX + rx * rpc - ry * rps;
          restWy = p.restY + rx * rps + ry * rpc;
          restWrot = p.restRot + rrot;
        }
        const res = {
          id: b.id, parent: b.parent || null, len: b.len || 24,
          x: wx, y: wy, rot: wrot,
          restX: restWx, restY: restWy, restRot: restWrot,
          dx: wx - restWx, dy: wy - restWy, drot: wrot - restWrot,
        };
        solved.set(b.id, res);
        return res;
      };
      for (const b of bones) if (b && b.id) evalBone(b, 0);
      return solved;
    }

    _drawDebugSkeleton(ctx, skelMap, rigVals) {
      if (!skelMap) return;
      ctx.save();
      for (const b of skelMap.values()) {
        if (b.parent && skelMap.has(b.parent)) {
          const p = skelMap.get(b.parent);
          ctx.strokeStyle = b.id.startsWith("face") || b.id === "head" ? "#e879f9" : "#fbbf24";
          ctx.lineWidth = 2.2;
          ctx.beginPath();
          ctx.moveTo(p.x, p.y);
          ctx.lineTo(b.x, b.y);
          ctx.stroke();
        }
        ctx.fillStyle = b.id.startsWith("face") || b.id === "head" ? "#f0abfc" : "#38bdf8";
        ctx.beginPath();
        ctx.arc(b.x, b.y, b.id === "root" || b.id === "hip" ? 5 : 3.5, 0, Math.PI * 2);
        ctx.fill();
      }
      ctx.restore();
    }

    _applyFaceBind(tf, l, rigVals) {
      const fb = l.face_bind;
      if (!fb || !rigVals) return;
      const yaw = rigVals.head_yaw || 0;
      const pitch = rigVals.head_pitch || 0;
      const gazeX = rigVals.gaze_x || 0;
      const gazeY = rigVals.gaze_y || 0;
      const browMood = rigVals.brow_mood || 0;
      const eyeOpenL = rigVals.eye_open_l ?? 1;
      const eyeOpenR = rigVals.eye_open_r ?? 1;
      const mouthOpen = rigVals.mouth_open || 0;
      const mouthSmile = rigVals.mouth_smile || 0;

      if (fb === "face_anchor") {
        tf.position[0] += yaw * 9.0;
        tf.position[1] += pitch * 6.0;
      } else if (fb === "hair_front") {
        tf.position[0] += yaw * 5.5;
        tf.position[1] += pitch * 3.0;
      } else if (fb === "hair_back") {
        tf.position[0] -= yaw * 7.5;
        tf.position[1] -= pitch * 3.0;
      } else if (fb === "eye_l" || fb === "eye_l_mask") {
        tf.position[0] += yaw * 7.5;
        tf.position[1] += pitch * 5.0;
        tf.scale[1] *= Math.max(0.06, Math.min(1.25, eyeOpenL));
      } else if (fb === "eye_r" || fb === "eye_r_mask") {
        tf.position[0] += yaw * 7.5;
        tf.position[1] += pitch * 5.0;
        tf.scale[1] *= Math.max(0.06, Math.min(1.25, eyeOpenR));
      } else if (fb === "pupil_l") {
        tf.position[0] += yaw * 8.0 + Math.max(-1, Math.min(1, gazeX)) * 4.2;
        tf.position[1] += pitch * 5.2 + Math.max(-1, Math.min(1, gazeY)) * 2.8;
      } else if (fb === "pupil_r") {
        tf.position[0] += yaw * 8.0 + Math.max(-1, Math.min(1, gazeX)) * 4.2;
        tf.position[1] += pitch * 5.2 + Math.max(-1, Math.min(1, gazeY)) * 2.8;
      } else if (fb === "brow_l") {
        tf.position[0] += yaw * 7.5;
        tf.position[1] += pitch * 4.8 - browMood * 4.0;
        tf.rotation += -browMood * 10.0;
      } else if (fb === "brow_r") {
        tf.position[0] += yaw * 7.5;
        tf.position[1] += pitch * 4.8 - browMood * 4.0;
        tf.rotation += browMood * 10.0;
      } else if (fb === "mouth") {
        tf.position[0] += yaw * 8.5;
        tf.position[1] += pitch * 5.5;
        if (!l.procedural_mouth) {
          tf.scale[1] *= 1 + mouthOpen * 1.15;
          tf.scale[0] *= 1 + mouthSmile * 0.12 - mouthOpen * 0.1;
        }
      }
    }

    _drawProceduralMouth(ctx, pm, rigVals) {
      const cx = pm.x ?? 0, cy = pm.y ?? 0;
      let open = Math.max(0, Math.min(1, rigVals.mouth_open || 0));
      const smile = Math.max(-1, Math.min(1, rigVals.mouth_smile || 0));
      const baseW = pm.width ?? 15;
      // Rhubarb / Preston Blair 8-Viseme Phoneme Shaping (`A..H, X`)
      const vis = rigVals.viseme;
      let wMult = 1 + smile * 0.1 - open * 0.16;
      if (vis === "X" || vis === "A") { open = 0; wMult = vis === "A" ? 0.94 : 1.0; }
      else if (vis === "B") { open = Math.max(open, 0.22); wMult = 1.06; }
      else if (vis === "C") { open = Math.max(open, 0.52); wMult = 1.02; }
      else if (vis === "D") { open = Math.max(open, 0.92); wMult = 1.08; }
      else if (vis === "E") { open = Math.max(open, 0.62); wMult = 0.72; }
      else if (vis === "F") { open = Math.max(open, 0.26); wMult = 0.92; }
      else if (vis === "G") { open = Math.max(open, 0.42); wMult = 0.96; }
      else if (vis === "H") { open = Math.max(open, 0.45); wMult = 0.56; }
      const w = baseW * wMult;
      const lipCol = this._rgba(pm.lip_color || [198, 68, 76, 255], 1);
      const innerCol = this._rgba(pm.inner_color || [92, 26, 38, 255], 1);
      const tongueCol = this._rgba(pm.tongue_color || [224, 114, 124, 255], 1);
      const hw = w * 0.5;
      const cornerY = cy - smile * 2.2;

      ctx.save();
      if (open > 0.05) {
        // Smooth rounded D/oval storybook open mouth (cubic Bezier, no sharp football corners)
        const topCtrlY = cornerY - open * 1.4 + Math.max(0, -smile) * 0.8;
        const cavityH = Math.max(2.6, open * 11.2);
        const botY = cornerY + cavityH;

        const mouthPath = new Path2D();
        mouthPath.moveTo(cx - hw, cornerY);
        mouthPath.bezierCurveTo(cx - hw * 0.45, topCtrlY, cx + hw * 0.45, topCtrlY, cx + hw, cornerY);
        mouthPath.bezierCurveTo(cx + hw * 0.92, botY, cx - hw * 0.92, botY, cx - hw, cornerY);
        mouthPath.closePath();
        ctx.fillStyle = innerCol;
        ctx.fill(mouthPath);

        if (open > 0.22) {
          ctx.save();
          ctx.clip(mouthPath);
          // Curved upper teeth strip anchored cleanly to actual upper lip
          if (smile > -0.25 && open > 0.3) {
            const teethH = Math.min(2.6, open * 3.1);
            ctx.fillStyle = "rgba(255,252,248,0.92)";
            ctx.beginPath();
            ctx.roundRect ? ctx.roundRect(cx - hw * 0.78, Math.min(cornerY, topCtrlY) - 0.8, hw * 1.56, teethH + 1.0, 1.5)
              : ctx.rect(cx - hw * 0.78, Math.min(cornerY, topCtrlY) - 0.8, hw * 1.56, teethH + 1.0);
            ctx.fill();
          }
          // Soft rounded tongue at bottom of cavity
          ctx.fillStyle = tongueCol;
          ctx.beginPath();
          ctx.ellipse(cx, botY + 0.6, hw * 0.64, Math.max(1.8, cavityH * 0.42), 0, 0, Math.PI * 2);
          ctx.fill();
          ctx.restore();
        }
        ctx.strokeStyle = lipCol;
        ctx.lineWidth = pm.stroke_width ?? 2.0;
        ctx.lineCap = "round";
        ctx.lineJoin = "round";
        ctx.stroke(mouthPath);
      } else {
        // Closed expressive curved lip line
        const midY = cy + smile * 2.6;
        ctx.beginPath();
        ctx.moveTo(cx - hw, cornerY);
        ctx.quadraticCurveTo(cx, midY, cx + hw, cornerY);
        ctx.strokeStyle = lipCol;
        ctx.lineWidth = pm.stroke_width ?? 2.2;
        ctx.lineCap = "round";
        ctx.stroke();
      }
      ctx.restore();
    }

    _resolveTf(layer, localT, byId, cache, rigVals, skelMap) {
      if (cache.has(layer.id)) return cache.get(layer.id);
      const tf = this._tf(layer.transform, localT);

      // Commercial MG Primitive 1: Staggered Entrance (`pop_up`, `slide_left`, `slide_right`, `fade_up`, `scale_in`)
      if (layer.entrance) {
        const en = layer.entrance;
        const delay = en.delay || 0;
        const dur = Math.max(0.08, en.duration || 0.45);
        if (localT < delay) {
          tf.opacity = 0;
        } else if (localT < delay + dur) {
          const u = (localT - delay) / dur;
          const c1 = 1.70158, c3 = c1 + 1;
          const backOut = 1 + c3 * Math.pow(u - 1, 3) + c1 * Math.pow(u - 1, 2);
          const easeOut = 1 - Math.pow(1 - u, 3);
          const k = en.kind || "pop_up";
          tf.opacity *= Math.min(1, u * 2.2);
          if (k === "pop_up") { tf.position[1] += (1 - backOut) * (en.dist ?? 38); tf.scale[0] *= Math.max(0.05, 0.72 + 0.28 * backOut); tf.scale[1] *= Math.max(0.05, 0.72 + 0.28 * backOut); }
          else if (k === "scale_in") { const s = Math.max(0.05, backOut); tf.scale[0] *= s; tf.scale[1] *= s; }
          else if (k === "slide_left") { tf.position[0] += (1 - easeOut) * (en.dist ?? 90); }
          else if (k === "slide_right") { tf.position[0] -= (1 - easeOut) * (en.dist ?? 90); }
          else if (k === "fade_up") { tf.position[1] += (1 - easeOut) * (en.dist ?? 28); }
        }
      }

      // Commercial MG Primitive 2: Living Ambient Motion (`sway`, `float`, `pulse`, `drift`, `flicker`)
      if (layer.ambient) {
        const am = layer.ambient;
        const f = am.freq ?? 1.2;
        const ph = am.phase ?? 0;
        const amp = am.amp ?? 8;
        const k = am.kind || "float";
        if (k === "float") tf.position[1] += Math.sin(localT * f + ph) * amp;
        else if (k === "sway") tf.rotation += Math.sin(localT * f + ph) * amp;
        else if (k === "drift") tf.position[0] += localT * amp;
        else if (k === "pulse") { const s = 1 + Math.sin(localT * f + ph) * (amp * 0.01); tf.scale[0] *= s; tf.scale[1] *= s; }
        else if (k === "flicker") tf.opacity *= Math.max(0.35, Math.min(1, 0.85 + Math.sin(localT * f * 7.3 + ph) * 0.1 + Math.cos(localT * f * 13.1) * 0.06));
      }

      // Procedural Locomotion Torso Bounce & Forward Run Lean
      if (layer.locomotion_bounce) {
        const lb = layer.locomotion_bounce;
        const freq = lb.freq ?? 8.4;
        tf.position[1] -= Math.abs(Math.sin(localT * freq)) * (lb.amp_y ?? 10);
        tf.rotation += (lb.lean_deg ?? 0) + Math.sin(localT * freq * 2) * (lb.sway_deg ?? 1.5);
      }

      // Standard Rig v1: 8-Parameter Live2D/Rive Face Rig Binding
      // (Note: bone_bind is applied as a true rigid-body joint-pivot matrix in _drawSymbol so sibling parts never shear!)
      if (layer.face_bind && rigVals) {
        this._applyFaceBind(tf, layer, rigVals);
      }

      // 2.5D Rig Parameter Binding (head_turn, eye_look, etc.)
      if (layer.rig_bind && rigVals) {
        const binds = Array.isArray(layer.rig_bind) ? layer.rig_bind : [layer.rig_bind];
        for (const rb of binds) {
          const v = rigVals[rb.param];
          if (v === undefined || v === null) continue;
          if (rb.tx) tf.position[0] += v * rb.tx;
          if (rb.ty) tf.position[1] += (rb.abs_y ? Math.abs(v) : v) * rb.ty;
          if (rb.sx) tf.scale[0] *= Math.max(0.15, 1 + (rb.abs_sx ? Math.abs(v) : v) * rb.sx);
          if (rb.sy) tf.scale[1] *= Math.max(0.15, 1 + (rb.abs_sy ? Math.abs(v) : v) * rb.sy);
          if (rb.rot) tf.rotation += v * rb.rot;
          if (rb.depth_z) tf.z += v * rb.depth_z;
        }
      }

      if (layer.follow_path && layer.follow_path.d) {
        const el = this._svgPath(layer.follow_path.d);
        const total = el.getTotalLength();
        if (total && isFinite(total)) {
          const len = Math.max(0, Math.min(1, this._sample(layer.follow_path.progress, localT, 0))) * total;
          const pt = el.getPointAtLength(len);
          tf.position = [pt.x, pt.y];
        }
      }

      if (layer.parent && byId.has(layer.parent)) {
        const pLayer = byId.get(layer.parent);
        const p = this._resolveTf(pLayer, localT, byId, cache, rigVals, skelMap);

        // Deterministic Secondary Spring Follow-Through (scrub-safe inertia & overshoot!)
        if (layer.follow_spring && localT > 0.01) {
          const fs = layer.follow_spring;
          const dt = Math.max(0.02, Math.min(0.12, fs.lag || 0.06));
          const pPrev = this._tf(pLayer.transform, Math.max(0, localT - dt));
          const vx = (p.position[0] - pPrev.position[0]) / dt;
          const vy = (p.position[1] - pPrev.position[1]) / dt;
          const vRot = (p.rotation - pPrev.rotation) / dt;
          const stiff = fs.stiffness || 12;
          const osc = Math.sin(localT * stiff) * Math.exp(-0.25 * (fs.damping || 0.35)) * 0.25 + 1.0;
          tf.rotation += Math.max(-28, Math.min(28, (-vx * (fs.rot_gain ?? 0.06) - vRot * (fs.lag_rot ?? 0.28)) * osc));
          tf.position[0] += Math.max(-24, Math.min(24, -vx * (fs.pos_gain ?? 0.025)));
          tf.position[1] += Math.max(-24, Math.min(24, -vy * (fs.pos_gain ?? 0.025)));
        }

        const rad = ((p.rotation || 0) * Math.PI) / 180;
        const c = Math.cos(rad), s = Math.sin(rad);
        const sx = tf.position[0] * p.scale[0], sy = tf.position[1] * p.scale[1];
        const flipSign = (p.scale[0] * p.scale[1]) < 0 ? -1 : 1;
        tf.position = [p.position[0] + sx * c - sy * s, p.position[1] + sx * s + sy * c];
        tf.scale = [tf.scale[0] * p.scale[0], tf.scale[1] * p.scale[1]];
        tf.rotation = p.rotation + tf.rotation * flipSign;
        tf.opacity *= p.opacity;
        tf.z += p.z;
      }
      cache.set(layer.id, tf);
      return tf;
    }

    _computeSvgBounds(d, ox, oy) {
      if (typeof d === "string" && d.startsWith("vfp://") && this.project?._vfCompiledPaths) {
        const rec = this.project._vfCompiledPaths.get(d);
        if (rec && rec.bounds) {
          return [rec.bounds[0] + ox, rec.bounds[1] + oy, rec.bounds[2] + ox, rec.bounds[3] + oy];
        }
      }
      let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
      const add = (x, y) => {
        const px = x + ox, py = y + oy;
        if (px < minX) minX = px; if (px > maxX) maxX = px;
        if (py < minY) minY = py; if (py > maxY) maxY = py;
      };
      const toks = d.match(/[a-zA-Z]|-?\d*\.?\d+/g);
      if (!toks) return null;
      let i = 0, cmd = "", cx = 0, cy = 0, sx = 0, sy = 0;
      const num = () => parseFloat(toks[i++]) || 0;
      while (i < toks.length) {
        if (/^[a-zA-Z]$/.test(toks[i])) cmd = toks[i++];
        if (!cmd) break;
        if (cmd === "M" || cmd === "m") {
          const x = num(), y = num();
          cx = cmd === "m" ? cx + x : x; cy = cmd === "m" ? cy + y : y;
          sx = cx; sy = cy; add(cx, cy);
          cmd = cmd === "M" ? "L" : "l";
        } else if (cmd === "L" || cmd === "l") {
          const x = num(), y = num();
          cx = cmd === "l" ? cx + x : x; cy = cmd === "l" ? cy + y : y;
          add(cx, cy);
        } else if (cmd === "H" || cmd === "h") {
          const x = num();
          cx = cmd === "h" ? cx + x : x; add(cx, cy);
        } else if (cmd === "V" || cmd === "v") {
          const y = num();
          cy = cmd === "v" ? cy + y : y; add(cx, cy);
        } else if (cmd === "Q" || cmd === "q") {
          const x1 = num(), y1 = num(), x = num(), y = num();
          const qx = cmd === "q" ? cx + x1 : x1, qy = cmd === "q" ? cy + y1 : y1;
          cx = cmd === "q" ? cx + x : x; cy = cmd === "q" ? cy + y : y;
          add(qx, qy); add(cx, cy);
        } else if (cmd === "C" || cmd === "c") {
          const x1 = num(), y1 = num(), x2 = num(), y2 = num(), x = num(), y = num();
          const c1x = cmd === "c" ? cx + x1 : x1, c1y = cmd === "c" ? cy + y1 : y1;
          const c2x = cmd === "c" ? cx + x2 : x2, c2y = cmd === "c" ? cy + y2 : y2;
          cx = cmd === "c" ? cx + x : x; cy = cmd === "c" ? cy + y : y;
          add(c1x, c1y); add(c2x, c2y); add(cx, cy);
        } else if (cmd === "Z" || cmd === "z") {
          cx = sx; cy = sy; cmd = "";
        } else {
          break;
        }
      }
      return isFinite(minX) ? [minX, minY, maxX, maxY] : null;
    }

    _tryDrawCachedStaticSymbol(ctx, sym, inst) {
      if (typeof document === "undefined") return false;
      if (!sym || (sym.layers && sym.layers.length) || !sym.parts || sym.parts.length < 6) return false;
      if (inst.color_overrides && Object.keys(inst.color_overrides).length > 0) return false;
      const curM = typeof ctx.getTransform === "function" ? ctx.getTransform() : null;
      const effScale = curM ? Math.max(Math.hypot(curM.a, curM.b), Math.hypot(curM.c, curM.d)) : (this._renderScale || 1);
      let entry = this.symbolBitmapCache.get(sym.id);
      if (entry === false) return false;
      // During camera close-up zoom, bypass lower-res bitmap cache and render crisp live vector paths!
      if (entry && effScale > (entry.dpr || 1.5) * 1.15) return false;
      if (!entry) {
        if (effScale > 2.6) return false;
        let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
        for (const p of sym.parts) {
          const sh = p.shape;
          if (!sh || (sh.path_keyframes && sh.path_keyframes.length) || (sh.deforms && sh.deforms.length) || !sh.d) {
            this.symbolBitmapCache.set(sym.id, false);
            return false;
          }
          const ox = p.offset?.[0] || 0, oy = p.offset?.[1] || 0;
          const b = this._computeSvgBounds(sh.d, ox, oy);
          if (b) {
            if (b[0] < minX) minX = b[0]; if (b[1] < minY) minY = b[1];
            if (b[2] > maxX) maxX = b[2]; if (b[3] > maxY) maxY = b[3];
          }
        }
        const pad = 12;
        const w = Math.ceil(maxX - minX + pad * 2);
        const h = Math.ceil(maxY - minY + pad * 2);
        if (!isFinite(w) || !isFinite(h) || w <= 2 || h <= 2 || w > 2048 || h > 2048) {
          this.symbolBitmapCache.set(sym.id, false);
          return false;
        }
        const targetDpr = Math.max(2, Math.min(2.5, this._renderScale || 1));
        const dpr = Math.min(targetDpr, (w * h > 520000 ? Math.min(1.75, targetDpr) : targetDpr));
        const off = PLATFORM.createCanvas(Math.max(1, Math.round(w * dpr)), Math.max(1, Math.round(h * dpr)));
        if (!off) {
          this.symbolBitmapCache.set(sym.id, false);
          return false;
        }
        off.width = Math.max(1, Math.round(w * dpr));
        off.height = Math.max(1, Math.round(h * dpr));
        const octx = off.getContext("2d");
        octx.scale(dpr, dpr);
        octx.translate(-(minX - pad), -(minY - pad));
        for (const p of sym.parts) {
          octx.save();
          if (p.offset) octx.translate(p.offset[0] || 0, p.offset[1] || 0);
          this._drawShape(octx, p.shape, 0, null, null);
          octx.restore();
        }
        if (this.symbolBitmapCache.size >= 128) {
          const firstKey = this.symbolBitmapCache.keys().next().value;
          this.symbolBitmapCache.delete(firstKey);
        }
        entry = { canvas: off, x: minX - pad, y: minY - pad, w, h, dpr };
        this.symbolBitmapCache.set(sym.id, entry);
      }
      ctx.drawImage(entry.canvas, entry.x, entry.y, entry.w, entry.h);
      return true;
    }

    _drawGlyphRuns(ctx, runs) {
      const fonts = this.project && this.project.glyph_fonts;
      if (!fonts || !Array.isArray(runs) || !runs.length) return;
      for (const run of runs) {
        const ftable = fonts[String(run.font)];
        if (!ftable || !Array.isArray(run.g)) continue;
        ctx.fillStyle = this._rgba(run.color || [255, 255, 255, 255], 1);
        let cx = run.x || 0;
        const cy = run.y || 0;
        const sc = run.scale || 1;
        const g = run.g;
        for (let i = 0; i + 1 < g.length; i += 2) {
          const d = ftable[String(g[i])];
          if (d) {
            ctx.save();
            ctx.translate(cx, cy);
            ctx.scale(sc, sc);
            ctx.fill(this._path2d(d), "evenodd");
            ctx.restore();
          }
          cx += g[i + 1] * 0.1;
        }
      }
    }

    setRig3DPointerGaze(yawNorm, pitchNorm) {
      this._rig3dPointerGaze = (yawNorm == null || pitchNorm == null)
        ? null
        : [Math.max(-1, Math.min(1, Number(yawNorm) || 0)), Math.max(-1, Math.min(1, Number(pitchNorm) || 0))];
      if (!this.playing && this.project) this.drawAt(this.curTime);
    }

    _drawRig3DSymbol(ctx, sym, inst, localT) {
      const DEG = Math.PI / 180;
      const KAPPA = 0.5522847498;
      const r1 = (n) => Number(n).toFixed(1);
      const clamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v));
      const add3 = (a, b) => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
      const sub3 = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
      const lerp3 = (a, b, t) => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
      const norm3 = (a) => {
        const l = Math.hypot(a[0], a[1], a[2]);
        return l > 1e-6 ? [a[0] / l, a[1] / l, a[2] / l] : [0, 0, 1];
      };
      const norm2 = (v, fb = [1, 0]) => {
        const l = Math.hypot(v[0], v[1]);
        return l > 1e-4 ? [v[0] / l, v[1] / l] : fb;
      };
      const mulM = (A, B) => {
        const O = [[0, 0, 0], [0, 0, 0], [0, 0, 0]];
        for (let i = 0; i < 3; i++) {
          for (let j = 0; j < 3; j++) {
            O[i][j] = A[i][0] * B[0][j] + A[i][1] * B[1][j] + A[i][2] * B[2][j];
          }
        }
        return O;
      };
      const rotM = (pxDeg, pyDeg, pzDeg) => {
        const cx = Math.cos(pxDeg * DEG), sx = Math.sin(pxDeg * DEG);
        const cy = Math.cos(pyDeg * DEG), sy = Math.sin(pyDeg * DEG);
        const cz = Math.cos(pzDeg * DEG), sz = Math.sin(pzDeg * DEG);
        return mulM(
          [[cz, -sz, 0], [sz, cz, 0], [0, 0, 1]],
          mulM([[cy, 0, sy], [0, 1, 0], [-sy, 0, cy]], [[1, 0, 0], [0, cx, -sx], [0, sx, cx]])
        );
      };
      const xf3 = (M, v) => [
        M[0][0] * v[0] + M[0][1] * v[1] + M[0][2] * v[2],
        M[1][0] * v[0] + M[1][1] * v[1] + M[1][2] * v[2],
        M[2][0] * v[0] + M[2][1] * v[1] + M[2][2] * v[2],
      ];
      const easeS = (e, u) => {
        const t = clamp(u, 0, 1);
        if (e === "ease_in") return t * t;
        if (e === "ease_out") return 1 - (1 - t) * (1 - t);
        if (e === "ease_in_out") return t < 0.5 ? 2 * t * t : 1 - Math.pow(-2 * t + 2, 2) / 2;
        return t;
      };
      const ellD = (cx, cy, ux, uy, vx, vy) => {
        const p0 = [cx + ux, cy + uy], p1 = [cx + vx, cy + vy], p2 = [cx - ux, cy - uy], p3 = [cx - vx, cy - vy];
        return `M ${r1(p0[0])},${r1(p0[1])} `
          + `C ${r1(p0[0] + vx * KAPPA)},${r1(p0[1] + vy * KAPPA)} ${r1(p1[0] + ux * KAPPA)},${r1(p1[1] + uy * KAPPA)} ${r1(p1[0])},${r1(p1[1])} `
          + `C ${r1(p1[0] - ux * KAPPA)},${r1(p1[1] - uy * KAPPA)} ${r1(p2[0] + vx * KAPPA)},${r1(p2[1] + vy * KAPPA)} ${r1(p2[0])},${r1(p2[1])} `
          + `C ${r1(p2[0] - vx * KAPPA)},${r1(p2[1] - vy * KAPPA)} ${r1(p3[0] - ux * KAPPA)},${r1(p3[1] - uy * KAPPA)} ${r1(p3[0])},${r1(p3[1])} `
          + `C ${r1(p3[0] + ux * KAPPA)},${r1(p3[1] + uy * KAPPA)} ${r1(p0[0] - vx * KAPPA)},${r1(p0[1] - vy * KAPPA)} ${r1(p0[0])},${r1(p0[1])} Z`;
      };
      const headD = (cx, cy, ux, uy, vx, vy, yawSin, chinTaper) => {
        const chL = 0.84 + Math.max(0, -yawSin) * 0.08, chR = 0.84 + Math.max(0, yawSin) * 0.08;
        const js = yawSin * 0.08, ct = 0.42 * chinTaper;
        const top = [cx + vx * 1.02, cy + vy * 1.02];
        const tR = [cx + ux * 0.98 + vx * 0.28, cy + uy * 0.98 + vy * 0.28];
        const cR = [cx + ux * chR - vx * 0.34, cy + uy * chR - vy * 0.34];
        const chin = [cx + ux * js - vx * 0.98, cy + uy * js - vy * 0.98];
        const cL = [cx - ux * chL - vx * 0.34, cy - uy * chL - vy * 0.34];
        const tL = [cx - ux * 0.98 + vx * 0.28, cy - uy * 0.98 + vy * 0.28];
        return `M ${r1(top[0])},${r1(top[1])} `
          + `C ${r1(top[0] + ux * 0.58)},${r1(top[1] + uy * 0.58)} ${r1(tR[0] + vx * 0.38)},${r1(tR[1] + vy * 0.38)} ${r1(tR[0])},${r1(tR[1])} `
          + `C ${r1(tR[0] - vx * 0.24)},${r1(tR[1] - vy * 0.24)} ${r1(cR[0] + vx * 0.22)},${r1(cR[1] + vy * 0.22)} ${r1(cR[0])},${r1(cR[1])} `
          + `C ${r1(cR[0] - vx * 0.34)},${r1(cR[1] - vy * 0.34)} ${r1(chin[0] + ux * ct)},${r1(chin[1] + uy * ct)} ${r1(chin[0])},${r1(chin[1])} `
          + `C ${r1(chin[0] - ux * ct)},${r1(chin[1] - uy * ct)} ${r1(cL[0] - vx * 0.34)},${r1(cL[1] - vy * 0.34)} ${r1(cL[0])},${r1(cL[1])} `
          + `C ${r1(cL[0] + vx * 0.22)},${r1(cL[1] + vy * 0.22)} ${r1(tL[0] - vx * 0.24)},${r1(tL[1] - vy * 0.24)} ${r1(tL[0])},${r1(tL[1])} `
          + `C ${r1(tL[0] + vx * 0.38)},${r1(tL[1] + vy * 0.38)} ${r1(top[0] - ux * 0.58)},${r1(top[1] - uy * 0.58)} ${r1(top[0])},${r1(top[1])} Z`;
      };
      const crescD = (cx, cy, ux, uy, vx, vy, lU, lV, isRim) => {
        const len = Math.hypot(lU, lV), sgn = isRim ? 1 : -1;
        const lu = len > 1e-4 ? (lU / len) * sgn : (isRim ? -0.7 : 0.7);
        const lv = len > 1e-4 ? (lV / len) * sgn : (isRim ? 0.7 : -0.7);
        const pu = -lv, pv = lu;
        const axX = ux * lu + vx * lv, axY = uy * lu + vy * lv;
        const peX = ux * pu + vx * pv, peY = uy * pu + vy * pv;
        const pT = [cx + peX, cy + peY], pM = [cx + axX, cy + axY], pB = [cx - peX, cy - peY];
        const ins = isRim ? 0.84 : 0.42, ki = KAPPA * ins, kp = KAPPA * 0.88;
        const pI = [cx + axX * ins, cy + axY * ins];
        return `M ${r1(pT[0])},${r1(pT[1])} `
          + `C ${r1(pT[0] + axX * KAPPA)},${r1(pT[1] + axY * KAPPA)} ${r1(pM[0] + peX * KAPPA)},${r1(pM[1] + peY * KAPPA)} ${r1(pM[0])},${r1(pM[1])} `
          + `C ${r1(pM[0] - peX * KAPPA)},${r1(pM[1] - peY * KAPPA)} ${r1(pB[0] + axX * KAPPA)},${r1(pB[1] + axY * KAPPA)} ${r1(pB[0])},${r1(pB[1])} `
          + `C ${r1(pB[0] + axX * ki)},${r1(pB[1] + axY * ki)} ${r1(pI[0] - peX * kp)},${r1(pI[1] - peY * kp)} ${r1(pI[0])},${r1(pI[1])} `
          + `C ${r1(pI[0] + peX * kp)},${r1(pI[1] + peY * kp)} ${r1(pT[0] + axX * ki)},${r1(pT[1] + axY * ki)} ${r1(pT[0])},${r1(pT[1])} Z`;
      };
      const ribbonD = (p0, p1, p2, w0, w1, w2) => {
        const n0 = norm2([-(p1[1] - p0[1]), p1[0] - p0[0]], [0, 1]);
        const n2 = norm2([-(p2[1] - p1[1]), p2[0] - p1[0]], n0);
        const nm = norm2([n0[0] + n2[0], n0[1] + n2[1]], n0);
        const aL = [p0[0] + n0[0] * w0, p0[1] + n0[1] * w0], aR = [p0[0] - n0[0] * w0, p0[1] - n0[1] * w0];
        const mL = [p1[0] + nm[0] * w1, p1[1] + nm[1] * w1], mR = [p1[0] - nm[0] * w1, p1[1] - nm[1] * w1];
        const bL = [p2[0] + n2[0] * w2, p2[1] + n2[1] * w2], bR = [p2[0] - n2[0] * w2, p2[1] - n2[1] * w2];
        return `M ${r1(aL[0])},${r1(aL[1])} Q ${r1(mL[0])},${r1(mL[1])} ${r1(bL[0])},${r1(bL[1])} L ${r1(bR[0])},${r1(bR[1])} Q ${r1(mR[0])},${r1(mR[1])} ${r1(aR[0])},${r1(aR[1])} Z`;
      };

      const spec = Object.assign({
        hipY: 112, spineLen: 68, neckLen: 16, headRx: 25, headRy: 28, headRz: 25,
        shoulderW: 21, upperArmLen: 34, foreArmLen: 31, hipW: 13, thighLen: 52, shinLen: 52,
        waistR: [15, 12], chestR: [17, 13], skirtHemY: -108, skirtR: [54, 44],
        hasGown: true, hasCloak: true, collarStyle: "sweetheart", headgear: "ribbon_bow",
        hairStyle: "bob_locks", beard: "none",
      }, sym.rig3d.spec || {});
      const c = Object.assign({
        skin: [255, 245, 238, 255], skinShade: [232, 206, 196, 255], blush: [242, 132, 146, 115],
        hair: [30, 32, 46, 255], hairHi: [86, 96, 142, 135], eye: [58, 42, 62, 255], lip: [204, 48, 72, 255],
        primary: [158, 42, 64, 255], primaryDark: [98, 22, 38, 255], secondary: [238, 198, 98, 255],
        secDark: [182, 138, 48, 255], cape: [128, 28, 46, 255], capeDark: [78, 14, 28, 255], boot: [68, 36, 42, 255],
      }, (sym.rig3d.spec && sym.rig3d.spec.colors) || {});
      const track = inst.rig3d_track || (inst.slots && inst.slots.__rig3d_track) || {};

      // Sample pose & pre-solved spring track
      const normP = (p = {}) => ({
        t: p.t ?? 0, easing: p.easing || "ease_in_out",
        pos: p.pos || [0, 0, 0], pelvisRot: p.pelvisRot || [0, 0, 0], spineRot: p.spineRot || [0, 0, 0], headRot: p.headRot || [0, 0, 0],
        armL_sh: (p.armL && p.armL.shoulder) || p.armL_sh || [8, 0, 16], armL_el: (p.armL && p.armL.elbow) ?? p.armL_el ?? 18,
        armR_sh: (p.armR && p.armR.shoulder) || p.armR_sh || [8, 0, -16], armR_el: (p.armR && p.armR.elbow) ?? p.armR_el ?? 18,
        legL_hp: (p.legL && p.legL.hip) || p.legL_hp || [0, 0, 2], legL_kn: (p.legL && p.legL.knee) ?? p.legL_kn ?? 4,
        legR_hp: (p.legR && p.legR.hip) || p.legR_hp || [0, 0, -2], legR_kn: (p.legR && p.legR.knee) ?? p.legR_kn ?? 4,
        gaze: p.gaze || [0, 0], blink: p.blink ?? 0, browLift: p.browLift ?? 0, eyeSquint: p.eyeSquint ?? 0, eyeWide: p.eyeWide ?? 0,
        mouthOpen: p.mouthOpen ?? 0, mouthSpread: p.mouthSpread ?? 0.1, browMood: p.browMood || "gentle",
        handLPose: p.handLPose || (p.armL && p.armL.handPose) || "auto",
        handRPose: p.handRPose || (p.armR && p.armR.handPose) || "auto",
      });
      const poses = Array.isArray(track.poses) ? track.poses : [];
      let pose = normP(poses[0]);
      if (poses.length > 1) {
        if (localT >= (poses[poses.length - 1].t ?? 0)) pose = normP(poses[poses.length - 1]);
        else if (localT > (poses[0].t ?? 0)) {
          for (let i = 0; i < poses.length - 1; i++) {
            const a = normP(poses[i]), b = normP(poses[i + 1]);
            if (localT >= a.t && localT <= b.t) {
              const u = easeS(b.easing, (localT - a.t) / Math.max(1e-5, b.t - a.t));
              const lv = (va, vb) => va.map((x, idx) => x + (vb[idx] - x) * u);
              const ls = (sa, sb) => sa + (sb - sa) * u;
              pose = {
                t: localT, easing: b.easing,
                pos: lv(a.pos, b.pos), pelvisRot: lv(a.pelvisRot, b.pelvisRot), spineRot: lv(a.spineRot, b.spineRot), headRot: lv(a.headRot, b.headRot),
                armL_sh: lv(a.armL_sh, b.armL_sh), armL_el: ls(a.armL_el, b.armL_el),
                armR_sh: lv(a.armR_sh, b.armR_sh), armR_el: ls(a.armR_el, b.armR_el),
                legL_hp: lv(a.legL_hp, b.legL_hp), legL_kn: ls(a.legL_kn, b.legL_kn),
                legR_hp: lv(a.legR_hp, b.legR_hp), legR_kn: ls(a.legR_kn, b.legR_kn),
                gaze: lv(a.gaze, b.gaze), blink: ls(a.blink, b.blink),
                browLift: ls(a.browLift, b.browLift), eyeSquint: ls(a.eyeSquint, b.eyeSquint), eyeWide: ls(a.eyeWide, b.eyeWide),
                mouthOpen: ls(a.mouthOpen, b.mouthOpen), mouthSpread: ls(a.mouthSpread, b.mouthSpread),
                browMood: u < 0.5 ? a.browMood : b.browMood,
                handLPose: u < 0.5 ? a.handLPose : b.handLPose,
                handRPose: u < 0.5 ? a.handRPose : b.handRPose,
              };
              break;
            }
          }
        }
      }
      const spArr = Array.isArray(track.springs) ? track.springs : [];
      let spring = [0, 0, 0, 0, 0, 0];
      if (spArr.length === 1 || (spArr.length > 1 && localT <= spArr[0][0])) spring = spArr[0].slice(1, 7);
      else if (spArr.length > 1 && localT >= spArr[spArr.length - 1][0]) spring = spArr[spArr.length - 1].slice(1, 7);
      else if (spArr.length > 1) {
        for (let i = 0; i < spArr.length - 1; i++) {
          const a = spArr[i], b = spArr[i + 1];
          if (localT >= a[0] && localT <= b[0]) {
            const u = (localT - a[0]) / Math.max(1e-5, b[0] - a[0]);
            spring = [1, 2, 3, 4, 5, 6].map((k) => a[k] + (b[k] - a[k]) * u);
            break;
          }
        }
      }

      // Pre-sample smooth co-articulated mouth opening so active speakers don't shut their eyes mid-vowel!
      const lipEn = inst.auto_lip_sync !== undefined ? !!inst.auto_lip_sync : !!sym.auto_lip_sync;
      const lipSpk = lipEn ? (inst.lip_sync_speaker ?? sym.lip_sync_speaker ?? "any") : (inst.lip_sync_speaker ?? null);
      const spkActive = !!(lipSpk && this._hasActiveVoiceTrack(this.curTime, lipSpk));
      const visCode = spkActive ? this._sampleVoiceViseme(this.curTime, lipSpk) : null;
      const visMap = { X: [0, 0.12], A: [0.04, 0.05], B: [0.34, 0.18], C: [0.62, 0.24], D: [0.92, 0.08], E: [0.70, -0.18], F: [0.36, -0.24], G: [0.44, 0.14], H: [0.52, 0.06] };
      let preMOpen = clamp(pose.mouthOpen, 0, 1), preMSpread = clamp(pose.mouthSpread, -0.4, 0.4);
      if (Array.isArray(track.mouth_kfs) && track.mouth_kfs.length > 0) {
        const mkfs = track.mouth_kfs;
        if (localT <= mkfs[0][0]) {
          preMOpen = clamp(mkfs[0][1] ?? 0, 0, 1);
          preMSpread = clamp(mkfs[0][2] ?? 0.1, -0.4, 0.4);
        } else if (localT >= mkfs[mkfs.length - 1][0]) {
          const lastMk = mkfs[mkfs.length - 1];
          preMOpen = clamp(lastMk[1] ?? 0, 0, 1);
          preMSpread = clamp(lastMk[2] ?? 0.1, -0.4, 0.4);
        } else {
          for (let i = 0; i < mkfs.length - 1; i++) {
            const ma = mkfs[i], mb = mkfs[i + 1];
            if (localT >= ma[0] && localT <= mb[0]) {
              const span = Math.max(1e-4, mb[0] - ma[0]);
              const bw = Math.min(span, 0.11);
              const u = clamp((localT - ma[0]) / bw, 0, 1);
              const su = u * u * (3 - 2 * u);
              const oa = clamp(ma[1] ?? 0, 0, 1), ob = clamp(mb[1] ?? 0, 0, 1);
              const sa = clamp(ma[2] ?? 0.1, -0.4, 0.4), sb = clamp(mb[2] ?? 0.1, -0.4, 0.4);
              preMOpen = oa + (ob - oa) * su;
              preMSpread = sa + (sb - sa) * su;
              break;
            }
          }
        }
      }
      if (visCode && visMap[visCode]) {
        if (visMap[visCode][0] >= preMOpen) { preMOpen = visMap[visCode][0]; preMSpread = visMap[visCode][1]; }
      } else if (spkActive) {
        const env = Math.max(this._sampleVoiceEnvelope(this.curTime, lipSpk), this.liveVoiceLevel || 0);
        if (env > preMOpen) preMOpen = clamp(env, 0, 1);
      }

      if (Math.abs(pose.pelvisRot[2] || 0) < 45) {
        const breath = Math.sin(localT * 2.15) * 1.2;
        pose.spineRot = [pose.spineRot[0] + breath * 0.6, pose.spineRot[1], pose.spineRot[2]];
        if (pose.blink < 0.15 && preMOpen < 0.18) {
          const phase = (((localT + (spec.hipY % 7) * 0.41) % 4.1) + 4.1) % 4.1;
          if (phase < 0.13) pose.blink = Math.max(pose.blink, Math.sin((phase / 0.13) * Math.PI));
        }
      }
      if (this._rig3dPointerGaze) {
        pose.headRot = [pose.headRot[0] + this._rig3dPointerGaze[1] * 10, pose.headRot[1] + this._rig3dPointerGaze[0] * 18, pose.headRot[2]];
        pose.gaze = [pose.gaze[0] + this._rig3dPointerGaze[0] * 10, pose.gaze[1] + this._rig3dPointerGaze[1] * 6];
      }

      const camSpec = track.camera || {};
      const fov = camSpec.fov ?? 950;
      const orbitYaw = this._sample(camSpec.orbit_yaw, localT, 0);
      const orbitPitch = this._sample(camSpec.orbit_pitch, localT, 0);
      const target3 = camSpec.target || [0, 90, 0];
      const Rcam = mulM(rotM(-orbitPitch, 0, 0), rotM(0, -orbitYaw, 0));
      const cam = {
        transformDir: (d3) => norm3(xf3(Rcam, d3)),
        project: (p3) => {
          const cp = add3(xf3(Rcam, sub3(p3, target3)), target3);
          const s = fov > 50 ? fov / Math.max(120, fov - cp[2]) : 1.0;
          return { x: cp[0] * s, y: -cp[1] * s, z: cp[2], s };
        },
      };
      const topoZ = (slotBase, localZ) => slotBase + clamp(localZ, -35, 35) * 0.45;

      const limbD = (p0, p1, p2, w0, w1, w2) => {
        const a = cam.project(p0), b = cam.project(p1), cp = cam.project(p2);
        const perp = (p, q, fb) => { const dx = q.x - p.x, dy = q.y - p.y, l = Math.hypot(dx, dy); return l > 0.5 ? [-dy / l, dx / l] : fb; };
        const dir = (p, q, fb) => { const dx = q.x - p.x, dy = q.y - p.y, l = Math.hypot(dx, dy); return l > 0.5 ? [dx / l, dy / l] : fb; };
        const n1 = perp(a, b, [1, 0]), n2 = perp(b, cp, n1), d1 = dir(a, b, [0, 1]), d2 = dir(b, cp, d1);
        const rmx = (n1[0] + n2[0]) * 0.5, rmy = (n1[1] + n2[1]) * 0.5, ml = Math.max(0.58, Math.hypot(rmx, rmy));
        const nm = [rmx / ml, rmy / ml];
        const r0 = w0 * a.s, r1w = w1 * b.s, r2w = w2 * cp.s;
        const s1 = Math.hypot(b.x - a.x, b.y - a.y) * 0.36, s2 = Math.hypot(cp.x - b.x, cp.y - b.y) * 0.36;
        const L0 = [a.x + n1[0] * r0, a.y + n1[1] * r0], R0 = [a.x - n1[0] * r0, a.y - n1[1] * r0];
        const L1 = [b.x + nm[0] * r1w, b.y + nm[1] * r1w], R1 = [b.x - nm[0] * r1w, b.y - nm[1] * r1w];
        const L2 = [cp.x + n2[0] * r2w, cp.y + n2[1] * r2w], R2 = [cp.x - n2[0] * r2w, cp.y - n2[1] * r2w];
        const t1x = d1[0] * s1, t1y = d1[1] * s1, t2x = d2[0] * s2, t2y = d2[1] * s2;
        const tm = norm2([d1[0] + d2[0], d1[1] + d2[1]], d1), cap0 = r0 * 0.85, cap2 = r2w * 0.92;
        return `M ${r1(L0[0])},${r1(L0[1])} `
          + `C ${r1(L0[0] + t1x)},${r1(L0[1] + t1y)} ${r1(L1[0] - tm[0] * s1)},${r1(L1[1] - tm[1] * s1)} ${r1(L1[0])},${r1(L1[1])} `
          + `C ${r1(L1[0] + tm[0] * s2)},${r1(L1[1] + tm[1] * s2)} ${r1(L2[0] - t2x)},${r1(L2[1] - t2y)} ${r1(L2[0])},${r1(L2[1])} `
          + `C ${r1(L2[0] + d2[0] * cap2)},${r1(L2[1] + d2[1] * cap2)} ${r1(R2[0] + d2[0] * cap2)},${r1(R2[1] + d2[1] * cap2)} ${r1(R2[0])},${r1(R2[1])} `
          + `C ${r1(R2[0] - t2x)},${r1(R2[1] - t2y)} ${r1(R1[0] + tm[0] * s2)},${r1(R1[1] + tm[1] * s2)} ${r1(R1[0])},${r1(R1[1])} `
          + `C ${r1(R1[0] - tm[0] * s1)},${r1(R1[1] - tm[1] * s1)} ${r1(R0[0] + t1x)},${r1(R0[1] + t1y)} ${r1(R0[0])},${r1(R0[1])} `
          + `C ${r1(R0[0] - d1[0] * cap0)},${r1(R0[1] - d1[1] * cap0)} ${r1(L0[0] - d1[0] * cap0)},${r1(L0[1] - d1[1] * cap0)} ${r1(L0[0])},${r1(L0[1])} Z`;
      };
      const creaseD = (p0, p1, p2, w1) => {
        const a = cam.project(p0), b = cam.project(p1), cp = cam.project(p2);
        const v1 = norm2([a.x - b.x, a.y - b.y], [0, -1]), v2 = norm2([cp.x - b.x, cp.y - b.y], [1, 0]);
        const bis = norm2([v1[0] + v2[0], v1[1] + v2[1]], [1, 0]), len = w1 * b.s * 0.82;
        const ps = [b.x + bis[0] * (len * 0.18), b.y + bis[1] * (len * 0.18)], pe = [b.x + bis[0] * len, b.y + bis[1] * len];
        const peP = [-bis[1] * len * 0.18, bis[0] * len * 0.18];
        return `M ${r1(ps[0])},${r1(ps[1])} C ${r1(ps[0] + bis[0] * len * 0.4 + peP[0])},${r1(ps[1] + bis[1] * len * 0.4 + peP[1])} ${r1(pe[0] - bis[0] * len * 0.25 + peP[0])},${r1(pe[1] - bis[1] * len * 0.25 + peP[1])} ${r1(pe[0])},${r1(pe[1])}`;
      };
      const frustD = (orig3, R, topY, topRx, topRz, botY, botRx, botRz, zBias, hemOff3, scAmp) => {
        const pTop = cam.project(add3(orig3, xf3(R, [0, topY, zBias])));
        const pBot = cam.project(add3(add3(orig3, xf3(R, [0, botY, zBias])), hemOff3));
        const axX = cam.transformDir(xf3(R, [1, 0, 0])), axZ = cam.transformDir(xf3(R, [0, 0, 1])), axY = cam.transformDir(xf3(R, [0, 1, 0]));
        const sil = (rx, rz) => {
          const vx = axX[0] * rx, vz = axZ[0] * rz, vyx = -axX[1] * rx, vyz = -axZ[1] * rz, lx = Math.hypot(vx, vz);
          return lx < 1e-3 ? [rx, 0] : [lx, vyx * (vx / lx) + vyz * (vz / lx)];
        };
        const tS = sil(topRx, topRz), bS = sil(botRx, botRz);
        const TL = [pTop.x - tS[0] * pTop.s, pTop.y - tS[1] * pTop.s], TR = [pTop.x + tS[0] * pTop.s, pTop.y + tS[1] * pTop.s];
        const BL = [pBot.x - bS[0] * pBot.s, pBot.y - bS[1] * pBot.s], BR = [pBot.x + bS[0] * pBot.s, pBot.y + bS[1] * pBot.s];
        const dX = -axY[0] * pBot.s, dY = axY[1] * pBot.s;
        const bowB = Math.abs(axY[2]) * botRz * 0.52 + 4.5, bowT = Math.abs(axY[2]) * topRz * 0.35 + 2.0;
        const BM1 = [BL[0] * 0.66 + BR[0] * 0.34 + dX * (bowB + scAmp), BL[1] * 0.66 + BR[1] * 0.34 + dY * (bowB + scAmp)];
        const BM2 = [BL[0] * 0.34 + BR[0] * 0.66 + dX * (bowB + scAmp), BL[1] * 0.34 + BR[1] * 0.66 + dY * (bowB + scAmp)];
        const mC = [(BL[0] + BR[0]) * 0.5 + dX * (bowB - scAmp * 0.35), (BL[1] + BR[1]) * 0.5 + dY * (bowB - scAmp * 0.35)];
        const fX = (BR[0] - BL[0]) * 0.04, fY = (BR[1] - BL[1]) * 0.04;
        return `M ${r1(TL[0])},${r1(TL[1])} `
          + `C ${r1(TL[0] * 0.62 + BL[0] * 0.38 - fX)},${r1(TL[1] * 0.62 + BL[1] * 0.38 - fY)} ${r1(TL[0] * 0.25 + BL[0] * 0.75 - fX)},${r1(TL[1] * 0.25 + BL[1] * 0.75 - fY)} ${r1(BL[0])},${r1(BL[1])} `
          + `C ${r1(BL[0] * 0.72 + BM1[0] * 0.28 + dX * scAmp)},${r1(BL[1] * 0.72 + BM1[1] * 0.28 + dY * scAmp)} ${r1(BM1[0] * 0.85 + mC[0] * 0.15)},${r1(BM1[1] * 0.85 + mC[1] * 0.15)} ${r1(mC[0])},${r1(mC[1])} `
          + `C ${r1(mC[0] * 0.15 + BM2[0] * 0.85)},${r1(mC[1] * 0.15 + BM2[1] * 0.85)} ${r1(BM2[0] * 0.28 + BR[0] * 0.72 + dX * scAmp)},${r1(BM2[1] * 0.28 + BR[1] * 0.72 + dY * scAmp)} ${r1(BR[0])},${r1(BR[1])} `
          + `C ${r1(TR[0] * 0.25 + BR[0] * 0.75 + fX)},${r1(TR[1] * 0.25 + BR[1] * 0.75 + fY)} ${r1(TR[0] * 0.62 + BR[0] * 0.38 + fX)},${r1(TR[1] * 0.62 + BR[1] * 0.38 + fY)} ${r1(TR[0])},${r1(TR[1])} `
          + `C ${r1(TR[0] * 0.66 + TL[0] * 0.34 + dX * bowT)},${r1(TR[1] * 0.66 + TL[1] * 0.34 + dY * bowT)} ${r1(TR[0] * 0.34 + TL[0] * 0.66 + dX * bowT)},${r1(TR[1] * 0.34 + TL[1] * 0.66 + dY * bowT)} ${r1(TL[0])},${r1(TL[1])} Z`;
      };

      const lightCam = cam.transformDir(norm3(track.light_dir || [-0.52, 0.64, 0.56]));
      const rimColor = track.rim_color || [255, 232, 182, 138];
      let rootPos = add3([0, spec.hipY, 0], pose.pos);
      const R_pelvis = rotM(pose.pelvisRot[0], pose.pelvisRot[1], pose.pelvisRot[2]);
      const R_spine = mulM(R_pelvis, rotM(pose.spineRot[0], pose.spineRot[1], pose.spineRot[2]));
      const R_head = mulM(R_spine, rotM(pose.headRot[0], pose.headRot[1], pose.headRot[2]));
      const R_hair = mulM(R_head, rotM(spring[0], 0, spring[1]));
      const R_cape = mulM(R_spine, rotM(spring[2], 0, spring[3]));

      const solveLegAt = (rp, sgn, hp, kn) => {
        const hpPos = add3(rp, xf3(R_pelvis, [sgn * spec.hipW, -4, 0]));
        const R_th = mulM(R_pelvis, rotM(hp[0], hp[1], hp[2]));
        const knPos = add3(hpPos, xf3(R_th, [0, -spec.thighLen, 0]));
        const R_sh = mulM(R_th, rotM(Math.abs(kn), 0, 0));
        const akPos = add3(knPos, xf3(R_sh, [0, -spec.shinLen, 0]));
        const localShinBack = Math.sin((hp[0] + Math.abs(kn)) * DEG);
        const plantar = clamp((localShinBack - 0.76) / 0.24, 0, 1) * 74.0;
        const R_foot = plantar > 0.01 ? mulM(R_sh, rotM(-plantar, 0, 0)) : R_sh;
        const toePos = add3(akPos, xf3(R_foot, [0, -4, 12]));
        return { hpPos, knPos, akPos, toePos };
      };
      const supRatio = clamp(Math.abs(Math.sin((pose.pelvisRot[2] || 0) * DEG)), 0, 1);
      if (supRatio < 0.45) {
        const preL = solveLegAt(rootPos, -1, pose.legL_hp, pose.legL_kn);
        const preR = solveLegAt(rootPos, 1, pose.legR_hp, pose.legR_kn);
        const minY = Math.min(preL.knPos[1], preL.akPos[1], preL.toePos[1], preR.knPos[1], preR.akPos[1], preR.toePos[1]);
        const isBentPosture = Math.abs(pose.legL_kn) > 45 || Math.abs(pose.legR_kn) > 45;
        if (minY < -2.0 || (isBentPosture && minY > 2.5)) {
          rootPos = [rootPos[0], rootPos[1] - minY, rootPos[2]];
        }
      }

      const chestPos = add3(rootPos, xf3(R_spine, [0, spec.spineLen * 0.86, 0]));
      const neckBase = add3(rootPos, xf3(R_spine, [0, spec.spineLen, 0]));
      const headCenter = add3(neckBase, xf3(R_head, [0, spec.neckLen + spec.headRy * 0.72, 0]));

      const solveArm = (sgn, sh, elb) => {
        const safeEl = Math.min(104, Math.abs(elb));
        const shPos = add3(chestPos, xf3(R_spine, [sgn * spec.shoulderW, 0, 0]));
        const R_ua = mulM(R_spine, rotM(sh[0], sh[1], sh[2]));
        const elPos = add3(shPos, xf3(R_ua, [0, -spec.upperArmLen, 0]));
        const R_fa = mulM(R_ua, rotM(-safeEl, 0, -sgn * 5));
        const wrPos = add3(elPos, xf3(R_fa, [0, -spec.foreArmLen, 0]));
        const hdPos = add3(wrPos, xf3(R_fa, [0, -6.5, 2.0]));
        return { shPos, elPos, wrPos, hdPos, faRot: R_fa, elBend: safeEl };
      };
      const armL = solveArm(-1, pose.armL_sh, pose.armL_el), armR = solveArm(1, pose.armR_sh, pose.armR_el);
      const legL = solveLegAt(rootPos, -1, pose.legL_hp, pose.legL_kn), legR = solveLegAt(rootPos, 1, pose.legR_hp, pose.legR_kn);

      const ov = inst.color_overrides || {};
      const shapes = [];
      let seq = 0;
      const emit = (id, d, fillCol, z, opacity = 1, stroke = null, bm = "normal") => {
        if (opacity <= 0.015) return;
        const col = ov[id] || fillCol;
        shapes.push({
          id, z, opacity, bm, seq: seq++,
          shape: {
            d,
            ...(col ? { fill: { kind: "solid", color: col } } : {}),
            ...(stroke ? { stroke: { color: stroke[0], width: stroke[1] } } : {}),
          },
        });
      };

      const gSh = cam.project([rootPos[0], 0, rootPos[2]]);
      const shRx = (spec.hasGown ? 48 : 30) * (1 + supRatio * 0.9) * gSh.s;
      emit("ground_shadow", ellD(gSh.x, gSh.y, shRx, 0, 0, 9.5 * gSh.s), [10, 12, 22, 85], -882, 0.45);
      emit("ground_core_ao", ellD(gSh.x, gSh.y, shRx * 0.56, 0, 0, 4.8 * gSh.s), [6, 8, 16, 138], -880, 0.62);

      const pPelvis = cam.project(rootPos), pChest = cam.project(lerp3(rootPos, chestPos, 0.55));
      const effSkirtHemY = supRatio < 0.45 ? Math.max(spec.skirtHemY, -Math.max(16, rootPos[1] - 2)) : spec.skirtHemY;
      if (spec.hasCloak) {
        const cOrig = add3(neckBase, xf3(R_spine, [0, -2, -6]));
        const zCape = cam.project(add3(cOrig, xf3(R_cape, [0, -(spec.spineLen * 0.72), -14]))).z;
        const effCapeBot = supRatio < 0.45
          ? Math.max(-(spec.spineLen - effSkirtHemY * 0.88), -Math.max(24, neckBase[1] - 3))
          : -(spec.spineLen - spec.skirtHemY * 0.88);
        emit("cloak", frustD(cOrig, R_cape, 0, spec.shoulderW * 0.94, 7, effCapeBot, spec.skirtR[0] * 1.08, 22, -12, [spring[3] * 0.55, 0, -spring[2] * 0.45], 5.5), c.cape, topoZ(-560, zCape), 1, [c.capeDark || c.primaryDark, 2.3]);
      }

      for (const [tag, lg] of [["L", legL], ["R", legR]]) {
        const zLeg = cam.project(lerp3(lg.knPos, lg.akPos, 0.5)).z;
        if (!spec.hasGown) {
          emit(`leg_${tag}`, limbD(lerp3(lg.hpPos, lg.knPos, 0.35), lg.knPos, lg.akPos, 7.6, 6.6, 5.2), c.primaryDark, topoZ(-240, zLeg), 1);
        }
        const pA = cam.project(lg.akPos), pT = cam.project(lg.toePos), fdx = pT.x - pA.x, fdy = pT.y - pA.y;
        const ux = Math.abs(fdx) < 2 && Math.abs(fdy) < 2 ? 7.6 * pA.s : fdx * 0.88;
        const uy = Math.abs(fdx) < 2 && Math.abs(fdy) < 2 ? 0 : fdy * 0.88;
        const vy = Math.abs(ux * 0.44) > 0.01 ? ux * 0.44 : 5.6 * pA.s;
        emit(`boot_${tag}`, ellD((pA.x + pT.x) * 0.5, (pA.y + pT.y) * 0.5, ux, uy, -uy * 0.44, vy), c.boot, topoZ(spec.hasGown ? -260 : -225, zLeg), 1);
      }

      const skSwing = [spring[5] * 0.48, 0, -spring[4] * 0.42];
      emit("lower_garment", frustD(rootPos, R_pelvis, 6, spec.waistR[0], spec.waistR[1], effSkirtHemY, spec.skirtR[0], spec.skirtR[1], 2, skSwing, spec.hasGown ? 5.2 : 2.8), spec.hasGown ? c.secondary : c.primary, topoZ(-140, pPelvis.z), 1, [spec.hasGown ? c.secDark : c.primaryDark, 2.3]);

      const pSkMid = cam.project(add3(rootPos, xf3(R_pelvis, [0, effSkirtHemY * 0.52, 4])));
      const skR = cam.transformDir(xf3(R_pelvis, [(spec.waistR[0] + spec.skirtR[0]) * 0.46, 0, 0]));
      const skU = cam.transformDir(xf3(R_pelvis, [0, Math.abs(effSkirtHemY) * 0.46, 0]));
      const skLU = lightCam[0] * (skR[0] >= 0 ? 1 : -1);
      emit("garment_cel_shadow", crescD(pSkMid.x, pSkMid.y, skR[0] * pSkMid.s, -skR[1] * pSkMid.s, skU[0] * pSkMid.s, -skU[1] * pSkMid.s, skLU, lightCam[1], false), [20, 14, 40, 52], topoZ(-136, pPelvis.z), 1);
      emit("garment_rim_light", crescD(pSkMid.x, pSkMid.y, skR[0] * pSkMid.s * 0.98, -skR[1] * pSkMid.s * 0.98, skU[0] * pSkMid.s * 0.98, -skU[1] * pSkMid.s * 0.98, skLU, lightCam[1], true), rimColor, topoZ(-134, pPelvis.z), 0.38);
      const pWAo = cam.project(add3(rootPos, xf3(R_pelvis, [0, 1.5, 4])));
      emit("waist_ao", ellD(pWAo.x, pWAo.y, spec.waistR[0] * 0.96 * pWAo.s, 0, 0, 4.2 * pWAo.s), [16, 12, 30, 68], topoZ(-128, pPelvis.z), 1);

      for (const [pTag, lonDeg] of [["L2", -38], ["L", -17], ["R", 17], ["R2", 38]]) {
        const lon = lonDeg * DEG, nC = cam.transformDir(xf3(R_pelvis, [Math.sin(lon), 0.12, Math.cos(lon)]));
        if (nC[2] > 0.10) {
          const pt0 = cam.project(add3(rootPos, xf3(R_pelvis, [spec.waistR[0] * 0.72 * Math.sin(lon), 0, spec.waistR[1] * 0.9 * Math.cos(lon) + 2])));
          const pt1 = cam.project(add3(rootPos, xf3(R_pelvis, [spec.skirtR[0] * 0.55 * Math.sin(lon), effSkirtHemY * 0.5, spec.skirtR[1] * 0.72 * Math.cos(lon) + 2])));
          const pt2 = cam.project(add3(add3(rootPos, xf3(R_pelvis, [spec.skirtR[0] * 0.78 * Math.sin(lon), effSkirtHemY * 0.93, spec.skirtR[1] * 0.88 * Math.cos(lon) + 2])), skSwing));
          emit(`garment_pleat_${pTag}`, ribbonD([pt0.x, pt0.y], [pt1.x, pt1.y], [pt2.x, pt2.y], 0.35 * pt0.s, 1.25 * pt1.s, 0.22 * pt2.s), spec.hasGown ? c.secDark : c.primaryDark, topoZ(-132, pPelvis.z), clamp((nC[2] - 0.10) * 2.0, 0, 0.55));
        }
      }

      emit("torso", frustD(rootPos, R_spine, spec.spineLen - 2, spec.chestR[0], spec.chestR[1], 2, spec.waistR[0], spec.waistR[1], 0, [0, 0, 0], 1.8), c.primary, topoZ(0, pChest.z), 1, [c.primaryDark, 2.3]);
      const trR = cam.transformDir(xf3(R_spine, [spec.chestR[0] * 0.9, 0, 0])), trU = cam.transformDir(xf3(R_spine, [0, spec.spineLen * 0.44, 0]));
      emit("torso_cel_shadow", crescD(pChest.x, pChest.y, trR[0] * pChest.s, -trR[1] * pChest.s, trU[0] * pChest.s, -trU[1] * pChest.s, lightCam[0] * (trR[0] >= 0 ? 1 : -1), lightCam[1], false), [18, 12, 34, 42], topoZ(4, pChest.z), 1);
      const chFN = cam.transformDir(xf3(R_spine, [0, 0, 1]));
      if (chFN[2] > 0.08) {
        const pP = cam.project(add3(rootPos, xf3(R_spine, [0, spec.spineLen * 0.52, spec.chestR[1] * 0.82])));
        const pR = cam.transformDir(xf3(R_spine, [spec.chestR[0] * 0.46, 0, 0])), pU = cam.transformDir(xf3(R_spine, [0, spec.spineLen * 0.36, 0]));
        emit("bodice_panel", ellD(pP.x, pP.y, pR[0] * pP.s, -pR[1] * pP.s, pU[0] * pP.s, -pU[1] * pP.s), spec.hasGown ? c.primaryDark : c.secondary, topoZ(8, pP.z), clamp((chFN[2] - 0.08) * 1.8, 0, 0.82));
      }

      if (spec.collarStyle === "royal_high") {
        const pHC = cam.project(add3(neckBase, xf3(R_spine, [0, 10, -7])));
        const hcR = cam.transformDir(xf3(R_spine, [spec.chestR[0] * 1.48, 0, 0])), hcU = cam.transformDir(xf3(R_spine, [0, 15, -4]));
        emit("royal_collar", ellD(pHC.x, pHC.y, hcR[0] * pHC.s, -hcR[1] * pHC.s, hcU[0] * pHC.s, -hcU[1] * pHC.s), [244, 238, 248, 255], topoZ(-36, pHC.z), 1, [c.secondary, 1.8]);
      }
      const pCol = cam.project(add3(rootPos, xf3(R_spine, [0, spec.spineLen - 4, 2.5])));
      const colR = cam.transformDir(xf3(R_spine, [spec.chestR[0] * 0.94, 0, 0])), colU = cam.transformDir(xf3(R_spine, [0, -5.8, 4.5]));
      emit("collar", ellD(pCol.x, pCol.y, colR[0] * pCol.s, -colR[1] * pCol.s, colU[0] * pCol.s, -colU[1] * pCol.s), c.secondary, topoZ(14, pCol.z), 1, [c.secDark, 1.2]);
      const pBelt = cam.project(add3(rootPos, xf3(R_spine, [0, 4.2, 2.2])));
      const bR0 = cam.transformDir(xf3(R_spine, [spec.waistR[0] * 1.03, 0, 0])), bU0 = cam.transformDir(xf3(R_spine, [0, 3.3, 2.0]));
      emit("waist_belt", ellD(pBelt.x, pBelt.y, bR0[0] * pBelt.s, -bR0[1] * pBelt.s, bU0[0] * pBelt.s, -bU0[1] * pBelt.s), spec.hasGown ? c.secDark : c.boot, topoZ(16, pChest.z), 1, [c.primaryDark, 1.1]);
      if (chFN[2] > 0.14) {
        const pBkl = cam.project(add3(rootPos, xf3(R_spine, [0, 4.4, spec.waistR[1] * 0.96])));
        emit("belt_buckle", ellD(pBkl.x, pBkl.y, 3.6 * pBkl.s, 0, 0, 2.8 * pBkl.s), [244, 206, 108, 255], topoZ(18, pChest.z), clamp((chFN[2] - 0.14) * 2.4, 0, 0.95), [[142, 98, 28, 240], 1.1]);
        const pBr = cam.project(add3(rootPos, xf3(R_spine, [0, spec.spineLen - 7.0, spec.chestR[1] * 0.88])));
        emit("collar_gem", ellD(pBr.x, pBr.y, 2.5 * pBr.s, 0, 0, 3.1 * pBr.s), spec.hasGown ? [226, 48, 78, 255] : [242, 198, 92, 255], topoZ(20, pCol.z), clamp((chFN[2] - 0.14) * 2.4, 0, 0.95), [[255, 242, 210, 230], 1.0]);
      }

      const neckRoot = add3(neckBase, xf3(R_spine, [0, -4.5, 0]));
      const neckTop = lerp3(neckBase, headCenter, 0.68), pNeck = cam.project(lerp3(neckRoot, neckTop, 0.5));
      const zNeckSlot = topoZ(26, pNeck.z);
      emit("neck", limbD(neckRoot, lerp3(neckRoot, neckTop, 0.5), neckTop, 7.6, 7.0, 6.8), c.skinShade, zNeckSlot, 1);
      const pCAo = cam.project(lerp3(neckRoot, neckTop, 0.80));
      emit("chin_neck_ao", ellD(pCAo.x, pCAo.y, 7.4 * pCAo.s, 0, 0, 3.6 * pCAo.s), [72, 42, 48, 86], zNeckSlot + 1.0, 1);

      const hasActProp = Array.isArray(track.sockets) && track.sockets.some((it) => localT >= (it.from ?? 0) && localT <= (it.to ?? 1e9));
      const sockets = {};
      {
        const fl = cam.project(legL.akPos), fr = cam.project(legR.akPos);
        sockets.feet = { x: (fl.x + fr.x) * 0.5, y: (fl.y + fr.y) * 0.5, z: topoZ(-225, (fl.z + fr.z) * 0.5), rot: 0, s: (fl.s + fr.s) * 0.5, flipX: 1 };
      }
      for (const [tag, arm, tSgn, reqHP] of [["L", armL, -1, pose.handLPose], ["R", armR, 1, pose.handRPose]]) {
        const zSh = cam.project(arm.shPos).z;
        const zArm = cam.project(lerp3(arm.elPos, arm.wrPos, 0.55)).z, zHand = cam.project(arm.hdPos).z;
        const isFarArm = zSh < pChest.z - 5.5 && zHand < pChest.z + 4.0;
        const armSlotBase = isFarArm ? -320 : 520;
        const slEnd = lerp3(arm.shPos, arm.elPos, spec.hasGown ? 0.44 : 0.36);
        const slD = limbD(arm.shPos, lerp3(arm.shPos, slEnd, 0.5), slEnd, spec.hasGown ? 9.2 : 8.6, spec.hasGown ? 8.8 : 8.0, 7.5);
        const armD = limbD(lerp3(arm.shPos, arm.elPos, 0.16), arm.elPos, arm.wrPos, 7.4, 6.2, 4.9);
        if (spec.hasGown) {
          emit(`sleeve_cap_${tag}`, slD, c.secondary, topoZ(armSlotBase - 4, zSh), 1, [c.secDark, 1.6]);
          emit(`arm_${tag}`, armD, c.primary, topoZ(armSlotBase, zArm), 1, [c.primaryDark, 1.85]);
        } else {
          emit(`sleeve_cap_ink_${tag}`, slD, c.primary, topoZ(armSlotBase - 5, zSh), 1, [c.primaryDark, 3.2]);
          emit(`arm_ink_${tag}`, armD, c.primary, topoZ(armSlotBase - 4.5, zArm), 1, [c.primaryDark, 3.5]);
          emit(`sleeve_cap_${tag}`, slD, c.primary, topoZ(armSlotBase - 1, zSh), 1);
          emit(`arm_${tag}`, armD, c.primary, topoZ(armSlotBase, zArm), 1);
        }
        if (arm.elBend > 36) emit(`arm_crease_${tag}`, creaseD(arm.shPos, arm.elPos, arm.wrPos, 6.1), null, topoZ(armSlotBase + 8, zArm), clamp((arm.elBend - 36) / 55, 0, 0.58), [c.primaryDark, 1.35]);
        const pWr = cam.project(arm.wrPos);
        emit(`cuff_${tag}`, ellD(pWr.x, pWr.y, 5.4 * pWr.s, 0, 0, 4.4 * pWr.s), c.secondary, topoZ(armSlotBase + 18, zHand), 1, [c.secDark, 1.1]);
        const pHd = cam.project(arm.hdPos), faD = cam.transformDir(xf3(arm.faRot, [0, -6.4, 0]));
        const hux = Math.hypot(faD[0], faD[1]) > 1.2 ? faD[0] * pHd.s : 6.0 * pHd.s;
        const huy = Math.hypot(faD[0], faD[1]) > 1.2 ? -faD[1] * pHd.s : 0;
        const hl = Math.max(3.5, Math.hypot(hux, huy)), hvx = (-huy / hl) * 5.2 * pHd.s, hvy = (hux / hl) * 5.2 * pHd.s;
        const effHP = reqHP && reqHP !== "auto" ? reqHP : (hasActProp && tag === "R") ? "grip" : arm.elBend > 82 ? "clutch" : arm.elBend > 38 ? (spec.hasGown ? "graceful" : "open") : "relaxed";
        const hLine = [Math.round(c.skinShade[0] * 0.74), Math.round(c.skinShade[1] * 0.68), Math.round(c.skinShade[2] * 0.70), 235];
        const [fExt, fSpr, thMul] = effHP === "open" ? [1.30, 1.15, 0.95] : effHP === "graceful" ? [1.26, 0.94, 0.85] : effHP === "point" ? [0.80, 0.74, 0.55] : (effHP === "fist" || effHP === "grip") ? [0.76, 0.86, 0.50] : (effHP === "cup" || effHP === "clutch") ? [0.98, 0.90, 0.70] : [1.08, 0.88, 0.74];
        const px = pHd.x + hux * (fExt - 1) * 0.32, py = pHd.y + huy * (fExt - 1) * 0.32;
        const handZBase = topoZ(armSlotBase + 28, zHand);
        const palmD = headD(px, py, hvx * fSpr, hvy * fSpr, hux * fExt, huy * fExt, 0.18 * tSgn, (effHP === "fist" || effHP === "grip") ? 1.15 : 0.72);
        const idxD = effHP === "point"
          ? ribbonD(
              [pHd.x + hux * 0.35 + hvx * 0.35 * tSgn, pHd.y + huy * 0.35 + hvy * 0.35 * tSgn],
              [pHd.x + hux * 1.05 + hvx * 0.38 * tSgn, pHd.y + huy * 1.05 + hvy * 0.38 * tSgn],
              [pHd.x + hux * 1.65 + hvx * 0.34 * tSgn, pHd.y + huy * 1.65 + hvy * 0.34 * tSgn],
              1.55 * pHd.s, 1.25 * pHd.s, 0.75 * pHd.s
            )
          : null;
        const th0 = [pHd.x - hux * 0.35 + hvx * 0.45 * tSgn, pHd.y - huy * 0.35 + hvy * 0.45 * tSgn];
        const th1 = [pHd.x + hux * 0.12 + hvx * (0.88 * thMul) * tSgn, pHd.y + huy * 0.12 + hvy * (0.88 * thMul) * tSgn];
        const th2 = [pHd.x + hux * 0.56 + hvx * (1.05 * thMul) * tSgn, pHd.y + huy * 0.56 + hvy * (1.05 * thMul) * tSgn];
        const thumbD = ribbonD(th0, th1, th2, 1.75 * pHd.s, 1.45 * pHd.s, 0.85 * pHd.s);
        emit(`hand_ink_${tag}`, palmD, c.skin, handZBase, 1, [hLine, 2.4]);
        if (idxD) emit(`finger_idx_ink_${tag}`, idxD, c.skin, handZBase + 0.1, 1, [hLine, 2.1]);
        emit(`thumb_ink_${tag}`, thumbD, c.skin, handZBase + 0.2, 1, [hLine, 2.1]);
        emit(`hand_${tag}`, palmD, c.skin, handZBase + 1.0, 1);
        if (idxD) {
          emit(`finger_idx_${tag}`, idxD, c.skin, handZBase + 1.2, 1);
        } else if (effHP !== "fist" && effHP !== "grip") {
          for (const fOff of [-0.28, 0.24]) {
            const fs0 = [px + hux * 0.34 + hvx * fOff, py + huy * 0.34 + hvy * fOff];
            const fs1 = [px + hux * (0.84 * fExt) + hvx * (fOff * 0.88), py + huy * (0.84 * fExt) + hvy * (fOff * 0.88)];
            emit(`hand_fsep_${tag}_${fOff < 0 ? "a" : "b"}`, `M ${r1(fs0[0])},${r1(fs0[1])} L ${r1(fs1[0])},${r1(fs1[1])}`, null, handZBase + 2.0, 0.52, [hLine, 0.9]);
          }
        }
        emit(`thumb_${tag}`, thumbD, c.skin, handZBase + 1.4, 1);
        const sk = { x: pHd.x, y: pHd.y, z: handZBase + 8.0, rot: (Math.atan2(huy, hux) * 180) / Math.PI, s: pHd.s, flipX: 1 };
        sockets[`hand_${tag.toLowerCase()}`] = sk;
        sockets[`arm_${tag.toLowerCase()}`] = sk;
      }

      const pHead = cam.project(headCenter);
      const hRC = cam.transformDir(xf3(R_head, [1, 0, 0])), hUC = cam.transformDir(xf3(R_head, [0, 1, 0])), hFC = cam.transformDir(xf3(R_head, [0, 0, 1]));
      const faceHemi = clamp((hFC[2] + 0.02) / 0.28, 0, 1);
      const u2x = hUC[0], u2y = -hUC[1], u2L = Math.hypot(u2x, u2y);
      let hUx, hUy, hVx, hVy;
      if (u2L > 0.15) {
        const nyx = u2x / u2L, nyy = u2y / u2L, nxx = -nyy, nxy = nyx;
        const ry2 = (spec.headRy * u2L + spec.headRz * (1 - u2L)) * pHead.s;
        const rx2 = Math.max(spec.headRx * 0.88 * pHead.s, (spec.headRx * Math.abs(hRC[0] * nxx - hRC[1] * nxy) + spec.headRz * Math.abs(hFC[0] * nxx - hFC[1] * nxy)) * pHead.s);
        hUx = nxx * rx2; hUy = nxy * rx2; hVx = nyx * ry2; hVy = nyy * ry2;
      } else {
        hUx = spec.headRx * pHead.s; hUy = 0; hVx = 0; hVy = -spec.headRz * pHead.s;
      }
      sockets.head = { x: pHead.x, y: pHead.y, z: topoZ(200, pHead.z), rot: 0, s: pHead.s, flipX: 1 };
      sockets.torso = { x: pChest.x, y: pChest.y, z: topoZ(0, pChest.z), rot: 0, s: pChest.s, flipX: 1 };

      const yawSin = clamp(hFC[0], -1, 1);
      const hairOut = [Math.round(c.hair[0] * 0.52), Math.round(c.hair[1] * 0.50), Math.round(c.hair[2] * 0.56), 242];
      const isShortCrop = spec.hairStyle === "short_tousled";
      const isHooded = spec.headgear === "hood";
      const pBH = cam.project(add3(headCenter, xf3(R_hair, [0, isShortCrop ? 4.5 : -7, -6.5])));
      const [bhSx, bhSy] = (spec.hairStyle === "bob_locks" || spec.hairStyle === "long_waves") ? [1.36, 1.42] : isShortCrop ? [1.06, 0.84] : [1.15, 1.12];
      if (!isHooded) {
        emit("back_hair", headD(pBH.x, pBH.y, hUx * bhSx, hUy * bhSx, hVx * bhSy, hVy * bhSy, -yawSin * 0.45, isShortCrop ? 0.88 : 1.14), c.hair, topoZ(-480, pBH.z), 1, [hairOut, 2.0]);
        if (spec.hairStyle === "bob_locks" || spec.hairStyle === "long_waves") {
          for (const [stTag, sgn] of [["L", -1], ["R", 1]]) {
            const pl = cam.project(add3(headCenter, xf3(R_hair, [sgn * spec.headRx * 0.92, -spec.headRy * 0.85, -7.5])));
            emit(`back_hair_plume_${stTag}`, ellD(pl.x, pl.y, hUx * 0.52, hUy * 0.52, hVx * 0.78, hVy * 0.78), c.hair, topoZ(-486, pBH.z), 1, [hairOut, 1.6]);
          }
        }
      }
      const chinTaper = spec.faceShape === "oval_maiden" ? 0.58 : spec.faceShape === "regal_cheek" ? 0.64 : spec.faceShape === "chiseled_hero" ? 0.90 : spec.faceShape === "round_child" ? 0.98 : spec.faceShape === "kind_elder" ? 0.82 : spec.collarStyle === "royal_high" ? 0.64 : (spec.hasGown && spec.beard === "none") ? 0.58 : spec.hipY < 105 ? 0.92 : 0.86;
      const skOut = [Math.round(c.skinShade[0] * 0.74), Math.round(c.skinShade[1] * 0.66), Math.round(c.skinShade[2] * 0.68), 242];
      for (const [eTag, eSgn] of [["L", -1], ["R", 1]]) {
        const earPt = cam.project(add3(headCenter, xf3(R_head, [eSgn * spec.headRx * 0.98, -spec.headRy * 0.08, -1.5])));
        const earN = cam.transformDir(xf3(R_head, [eSgn * 0.92, 0, 0.38]));
        if (earN[2] > -0.25 && faceHemi > 0.05 && spec.headgear !== "hood") {
          const ez = topoZ(earN[2] > 0.18 ? 204 : 186, pHead.z);
          emit(`ear_${eTag}`, ellD(earPt.x, earPt.y, hUx * 0.15, hUy * 0.15, hVx * 0.23, hVy * 0.23), c.skin, ez, faceHemi, [skOut, 1.3]);
          emit(`ear_inner_${eTag}`, ellD(earPt.x - hUx * 0.02 * eSgn, earPt.y, hUx * 0.08, hUy * 0.08, hVx * 0.12, hVy * 0.12), c.skinShade, ez + 0.5, 0.85 * faceHemi);
        }
      }
      const zHeadSlot = topoZ(200, pHead.z);
      emit("head_base", headD(pHead.x, pHead.y, hUx, hUy, hVx, hVy, yawSin, chinTaper), c.skin, zHeadSlot, 1, [skOut, 1.85]);

      const uN = norm2([hUx, hUy], [1, 0]), vN = norm2([hVx, hVy], [0, -1]);
      const l2x = lightCam[0], l2y = -lightCam[1];
      const hLU = l2x * uN[0] + l2y * uN[1], hLV = l2x * vN[0] + l2y * vN[1];
      emit("head_sss_band", crescD(pHead.x, pHead.y, hUx * 0.90, hUy * 0.90, hVx * 0.90, hVy * 0.90, hLU, hLV, false), [238, 108, 96, 26], zHeadSlot + 2.0, 1);
      emit("head_cel_shadow", crescD(pHead.x, pHead.y, hUx * 0.96, hUy * 0.96, hVx * 0.96, hVy * 0.96, hLU, hLV, false), [182, 132, 138, 38], zHeadSlot + 3.0, 1);
      emit("head_bounce_light", crescD(pHead.x, pHead.y, hUx * 0.96, hUy * 0.96, hVx * 0.96, hVy * 0.96, 0, 1, true), rimColor, zHeadSlot + 4.0, 0.24);
      emit("head_rim_light", crescD(pHead.x, pHead.y, hUx * 0.985, hUy * 0.985, hVx * 0.985, hVy * 0.985, hLU, hLV, true), rimColor, zHeadSlot + 5.0, 0.58);

      const surf = (lonDeg, latDeg, prot = 1.02) => {
        const lon = lonDeg * DEG, lat = latDeg * DEG, cl = Math.cos(lat), sl = Math.sin(lat), co = Math.cos(lon), so = Math.sin(lon);
        const pr = cam.project(add3(headCenter, xf3(R_head, [spec.headRx * cl * so * prot, spec.headRy * sl * prot, spec.headRz * cl * co * prot])));
        const nC = cam.transformDir(xf3(R_head, norm3([(cl * so) / spec.headRx, sl / spec.headRy, (cl * co) / spec.headRz])));
        const tO = cam.transformDir(xf3(R_head, [co, 0, -so])), tA = cam.transformDir(xf3(R_head, [-sl * so, cl, -sl * co]));
        return { x: pr.x, y: pr.y, z: pr.z, s: pr.s, facing: nC[2], vis: clamp((nC[2] - 0.08) / 0.24, 0, 1) * faceHemi, tLon: [tO[0], -tO[1]], tLat: [tA[0], -tA[1]] };
      };

      if (!isShortCrop && supRatio < 0.45 && spec.headgear !== "hood") {
        for (const [tag, sgn] of [["L", -1], ["R", 1]]) {
          const la = surf(sgn * 76, 26, 1.05);
          if (la.vis > 0.05) {
            const pT = cam.project(add3(headCenter, xf3(R_hair, [sgn * spec.headRx * 1.14, -spec.headRy * 0.78, -2.5])));
            const dx = pT.x - la.x, dy = pT.y - la.y, nx = -dy * 0.30 * sgn, ny = dx * 0.30 * sgn;
            emit(`side_lock_${tag}`, `M ${r1(la.x - nx * 0.7)},${r1(la.y - ny * 0.7)} C ${r1(la.x + dx * 0.45 - nx * 0.95)},${r1(la.y + dy * 0.45 - ny * 0.95)} ${r1(pT.x - dx * 0.2 - nx * 0.4)},${r1(pT.y - dy * 0.2 - ny * 0.4)} ${r1(pT.x)},${r1(pT.y)} C ${r1(pT.x - dx * 0.15 + nx * 0.55)},${r1(pT.y - dy * 0.15 + ny * 0.55)} ${r1(la.x + dx * 0.35 + ny * 0 + nx * 0.85)},${r1(la.y + dy * 0.35 + ny * 0.85)} ${r1(la.x + nx * 0.5)},${r1(la.y + ny * 0.5)} Z`, c.hair, topoZ(332, la.z), la.vis * clamp(1 - supRatio * 2, 0, 1));
          }
        }
      }

      const fh = surf(0, 54, 1.03), fhAlpha = clamp((fh.facing + 0.35) / 0.38, 0, 1);
      const fhX = pHead.x + hVx * 0.80 + hUx * (yawSin * 0.05), fhY = pHead.y + hVy * 0.80 + hUy * (yawSin * 0.05);
      if (!isHooded) {
        emit("front_hair", ellD(fhX, fhY, hUx * 1.04, hUy * 1.04, hVx * 0.27, hVy * 0.27), c.hair, topoZ(340, fh.z), fhAlpha, [hairOut, 1.3]);
        const bangSpecs = spec.hairStyle === "updo_locks"
          ? [["L", -0.44, 0.56, -0.92, 0.36], ["C", -0.14, 0.68, 0.06, 0.52], ["R", 0.44, 0.56, 0.92, 0.36]]
          : isShortCrop
            ? [["L", -0.46, 0.60, -0.78, 0.42], ["C", -0.08, 0.62, 0.14, 0.46], ["R", 0.44, 0.58, 0.78, 0.42]]
            : [["L", -0.36, 0.58, -0.90, 0.34], ["C", -0.12, 0.66, 0.16, 0.48], ["R", 0.38, 0.58, 0.90, 0.36]];
        for (const [bTag, u0, v0, u2, v2] of bangSpecs) {
          const bp0 = [pHead.x + hUx * u0 + hVx * (v0 + 0.24), pHead.y + hUy * u0 + hVy * (v0 + 0.24)];
          const bp1 = [pHead.x + hUx * ((u0 + u2) * 0.52) + hVx * ((v0 + v2) * 0.54 + 0.10), pHead.y + hUy * ((u0 + u2) * 0.52) + hVy * ((v0 + v2) * 0.54 + 0.10)];
          const bp2 = [pHead.x + hUx * u2 + hVx * v2, pHead.y + hUy * u2 + hVy * v2];
          emit(`bang_clump_${bTag}`, ribbonD(bp0, bp1, bp2, 5.2 * pHead.s, 3.8 * pHead.s, 0.75 * pHead.s), c.hair, topoZ(342, fh.z), fhAlpha);
        }
        if (c.hairHi && fh.vis > 0.18) emit("hair_shine", crescD(fhX - hVx * 0.04, fhY - hVy * 0.04, hUx * 0.66, hUy * 0.66, hVx * 0.14, hVy * 0.14, 0, -1, true), c.hairHi, topoZ(345, fh.z), fh.vis * 0.55);
      }

      const cTop = surf(0, 78, 1.12), hgSlot = topoZ(360, cTop.z);
      if (spec.headgear === "ribbon_bow") {
        const bLM = [cTop.x - hUx * 0.24 + hVx * 0.08, cTop.y - hUy * 0.24 + hVy * 0.08];
        const bLT = [cTop.x - hUx * 0.52 + hVx * 0.16, cTop.y - hUy * 0.52 + hVy * 0.16];
        const bRM = [cTop.x + hUx * 0.24 + hVx * 0.08, cTop.y + hUy * 0.24 + hVy * 0.08];
        const bRT = [cTop.x + hUx * 0.52 + hVx * 0.16, cTop.y + hUy * 0.52 + hVy * 0.16];
        const kc = [cTop.x, cTop.y];
        emit("headgear_bow_l", ribbonD(kc, bLM, bLT, 2.2 * cTop.s, 6.2 * cTop.s, 4.4 * cTop.s), [218, 38, 62, 255], hgSlot, 1, [[128, 18, 32, 235], 1.3]);
        emit("headgear_bow_r", ribbonD(kc, bRM, bRT, 2.2 * cTop.s, 6.2 * cTop.s, 4.4 * cTop.s), [218, 38, 62, 255], hgSlot, 1, [[128, 18, 32, 235], 1.3]);
        emit("headgear", ellD(cTop.x, cTop.y, hUx * 0.14, hUy * 0.14, hVx * 0.15, hVy * 0.15), [242, 62, 84, 255], hgSlot + 2.0, 1, [[128, 18, 32, 240], 1.3]);
      } else if (spec.headgear === "crown") {
        emit("headgear", frustD(headCenter, R_head, spec.headRy * 1.24, 15.5, 14.5, spec.headRy * 0.82, 14.5, 13.5, 0, [0, 0, 0], -2.6), c.secondary, hgSlot, 1, [c.secDark, 1.5]);
        for (const [si, su, shH] of [["c", 0, 0.48], ["l", -0.36, 0.34], ["r", 0.36, 0.34]]) {
          const spB = [cTop.x + hUx * su, cTop.y + hUy * su];
          const spM = [spB[0] + hVx * (shH * 0.5), spB[1] + hVy * (shH * 0.5)];
          const spT = [spB[0] + hVx * shH, spB[1] + hVy * shH];
          emit(`crown_spire_${si}`, ribbonD(spB, spM, spT, 3.6 * cTop.s, 2.2 * cTop.s, 0.4 * cTop.s), c.secondary, hgSlot + 2.0, 1, [c.secDark, 1.1]);
        }
        emit("crown_gem", ellD(cTop.x + hVx * 0.08, cTop.y + hVy * 0.08, 2.1 * cTop.s, 0, 0, 2.7 * cTop.s), [218, 34, 68, 255], hgSlot + 4.0, 1);
      } else if (spec.headgear === "pointed_cap" || spec.headgear === "feather_beret") {
        const isCap = spec.headgear === "pointed_cap";
        emit("headgear", frustD(headCenter, R_hair, spec.headRy * (isCap ? 1.98 : 1.42), isCap ? 5 : 19, isCap ? 5 : 17, spec.headRy * 0.62, spec.headRx * 1.06, spec.headRz * 1.06, -2, [spring[1] * 0.42, 0, -spring[0] * 0.35], 2.0), isCap ? c.primary : c.cape, hgSlot, 1, [c.primaryDark, 1.6]);
        if (!isCap) {
          const fp0 = [cTop.x + hUx * 0.52, cTop.y + hUy * 0.52];
          const fp1 = [fp0[0] + hUx * 0.42 + hVx * 0.45, fp0[1] + hUy * 0.42 + hVy * 0.45];
          const fp2 = [fp0[0] + hUx * 0.78 + hVx * 0.88, fp0[1] + hUy * 0.78 + hVy * 0.88];
          emit("headgear_feather", ribbonD(fp0, fp1, fp2, 1.6 * cTop.s, 3.4 * cTop.s, 0.4 * cTop.s), [238, 86, 68, 255], hgSlot + 3.0, 1);
        }
      } else if (spec.headgear === "brimmed_hat") {
        const brimC = surf(0, 58, 1.04);
        emit("headgear_brim", ellD(pHead.x + hVx * 0.68, pHead.y + hVy * 0.68, hUx * 1.48, hUy * 1.48, hVx * 0.22, hVy * 0.22), c.primaryDark, topoZ(358, brimC.z), 1, [c.secDark, 1.5]);
        emit("headgear", frustD(headCenter, R_hair, spec.headRy * 1.62, 11, 10, spec.headRy * 0.64, spec.headRx * 0.96, spec.headRz * 0.96, -1, [0, 0, 0], 1.5), c.primary, hgSlot + 2.0, 1, [c.primaryDark, 1.5]);
      } else if (spec.headgear === "hood") {
        const hoodCol = c.cape, hoodRim = c.capeDark || [24, 18, 32, 255];
        emit("headgear", headD(pHead.x, pHead.y - hVy * 0.10, hUx * 1.30, hUy * 1.30, hVx * 1.32, hVy * 1.32, -yawSin * 0.3, 1.16), hoodCol, topoZ(-475, pHead.z), 1, [hoodRim, 1.8]);
        emit("headgear_cowl", crescD(pHead.x, pHead.y + hVy * 0.14, hUx * 1.24, hUy * 1.24, hVx * 1.14, hVy * 1.14, 0, -1, false), hoodCol, hgSlot + 4.0, 1, [hoodRim, 1.5]);
      }

      if (spec.beard && spec.beard !== "none") {
        const bd = surf(0, -37, 1.08), isGt = spec.beard === "goatee", bs = isGt ? 0.36 : 0.74, bvs = isGt ? 0.34 : 0.56;
        emit("beard", headD(bd.x - hVx * 0.22, bd.y - hVy * 0.22, hUx * bs, hUy * bs, hVx * bvs, hVy * bvs, yawSin * 0.35, 0.74), c.hair, topoZ(265, bd.z), clamp((bd.facing + 0.15) / 0.35, 0, 1) * faceHemi, [[48, 24, 14, 200], 1.3]);
      }

      const blink = clamp(pose.blink, 0, 1), bLift = clamp(pose.browLift || 0, -1, 1);
      const eSq = clamp(pose.eyeSquint || 0, 0, 1), eWd = clamp(pose.eyeWide || 0, 0, 1);
      const gLon = clamp(pose.gaze[0], -18, 18), gLat = clamp(pose.gaze[1], -10, 10);
      let eyeAccX = 0, eyeAccY = 0, eyeAccS = 0;
      for (const [tag, sgn] of [["L", -1], ["R", 1]]) {
        const eye = surf(sgn * 21, -1, 1.03), iris = surf(sgn * 21 + gLon * 0.35, -1 + gLat * 0.35, 1.055);
        eyeAccX += eye.x; eyeAccY += eye.y; eyeAccS += eye.s;
        const brow = surf(sgn * 22, 16.5 + bLift * 5.5, 1.05), cheek = surf(sgn * 31, -13 + eSq * 2.5, 1.03);
        const oMul = clamp(1 + eWd * 0.28 - eSq * 0.30, 0.55, 1.35);
        const isFemEye = !!(spec.hasGown && (!spec.beard || spec.beard === "none") && spec.headgear !== "hood");
        const ew = (isFemEye ? 6.1 : 5.4) * eye.s, eh = Math.max(0.85 * eye.s, (isFemEye ? 5.5 : 4.7) * oMul * (1 - blink * 0.88) * eye.s);
        const ux = eye.tLon[0] * ew, uy = eye.tLon[1] * ew, eyeZ = topoZ(232, eye.z);
        emit(`eye_white_${tag}`, ellD(eye.x, eye.y, ux, uy, eye.tLat[0] * eh, eye.tLat[1] * eh), [252, 253, 255, 255], eyeZ, eye.vis * (1 - blink * 0.85));
        emit(`eye_sclera_sh_${tag}`, crescD(eye.x, eye.y, ux, uy, eye.tLat[0] * eh, eye.tLat[1] * eh, 0, -1, false), [198, 210, 234, 155], eyeZ + 1.0, eye.vis * (1 - blink * 0.88));
        const iSc = 1 - eWd * 0.08, iw = (isFemEye ? 3.85 : 3.35) * iSc * iris.s, ih = Math.max(0.6 * iris.s, (isFemEye ? 4.15 : 3.60) * iSc * oMul * (1 - blink * 0.9) * iris.s);
        emit(`iris_${tag}`, ellD(iris.x, iris.y, iris.tLon[0] * iw, iris.tLon[1] * iw, iris.tLat[0] * ih, iris.tLat[1] * ih), c.eye, eyeZ + 2.0, eye.vis * (1 - blink * 0.92));
        const iGlowCol = [Math.min(255, c.eye[0] + 76), Math.min(255, c.eye[1] + 78), Math.min(255, c.eye[2] + 86), 195];
        emit(`iris_glow_${tag}`, crescD(iris.x, iris.y, iris.tLon[0] * (iw * 0.88), iris.tLon[1] * (iw * 0.88), iris.tLat[0] * (ih * 0.88), iris.tLat[1] * (ih * 0.88), 0, -1, true), iGlowCol, eyeZ + 3.0, eye.vis * (1 - blink * 0.92));
        emit(`pupil_${tag}`, ellD(iris.x, iris.y, iris.tLon[0] * (iw * 0.48), iris.tLon[1] * (iw * 0.48), iris.tLat[0] * (ih * 0.50), iris.tLat[1] * (ih * 0.50)), [18, 14, 28, 248], eyeZ + 4.0, eye.vis * (1 - blink * 0.93));
        emit(`eye_catchlight_${tag}`, ellD(iris.x + (-iris.tLon[0] * 1.15 + iris.tLat[0] * 1.18) * iris.s, iris.y + (-iris.tLon[1] * 1.15 + iris.tLat[1] * 1.18) * iris.s, 1.25 * iris.s, 0, 0, 1.25 * iris.s), [255, 255, 255, 250], eyeZ + 5.0, eye.vis * (1 - blink * 0.95));
        emit(`eye_sparkle2_${tag}`, ellD(iris.x + (iris.tLon[0] * 1.02 - iris.tLat[0] * 0.98) * iris.s, iris.y + (iris.tLon[1] * 1.02 - iris.tLat[1] * 0.98) * iris.s, 0.65 * iris.s, 0, 0, 0.65 * iris.s), [255, 255, 255, 215], eyeZ + 6.0, eye.vis * (1 - blink * 0.95));
        if (eSq > 0.10 && blink < 0.65) {
          const sqY = -eh * (0.72 - eSq * 0.28);
          emit(`eye_squint_${tag}`, ellD(eye.x + eye.tLat[0] * sqY, eye.y + eye.tLat[1] * sqY, ux * 1.05, uy * 1.05, eye.tLat[0] * (eh * 0.55), eye.tLat[1] * (eh * 0.55)), c.skin, eyeZ + 7.0, eye.vis * clamp(eSq * 1.25, 0, 0.95));
        }
        const lPkH = (1 - blink * 1.45) * eh, wExt = isFemEye ? 1.24 : 1.06, wLft = (isFemEye ? 1.25 : 0.25) * eye.s;
        const lpIn = [eye.x - ux * 0.96 * sgn + eye.tLat[0] * (lPkH * 0.16), eye.y - uy * 0.96 * sgn + eye.tLat[1] * (lPkH * 0.16)];
        const lpMid = [eye.x + ux * 0.05 * sgn + eye.tLat[0] * (lPkH * 1.72), eye.y + uy * 0.05 * sgn + eye.tLat[1] * (lPkH * 1.72)];
        const lpOut = [eye.x + ux * wExt * sgn + eye.tLat[0] * (lPkH * 0.28 + wLft), eye.y + uy * wExt * sgn + eye.tLat[1] * (lPkH * 0.28 + wLft)];
        emit(`eye_lash_${tag}`, ribbonD(lpIn, lpMid, lpOut, 0.55 * eye.s, (isFemEye ? 1.45 : 1.22) * eye.s, 0.42 * eye.s), [28, 20, 36, 250], eyeZ + 9.0, eye.vis);
        if (blink < 0.72) {
          const crH = lPkH + 1.85 * eye.s;
          emit(`eyelid_crease_${tag}`, ribbonD([eye.x - ux * 0.76 * sgn + eye.tLat[0] * (crH * 0.48), eye.y - uy * 0.76 * sgn + eye.tLat[1] * (crH * 0.48)], [eye.x + eye.tLat[0] * (crH * 1.56), eye.y + eye.tLat[1] * (crH * 1.56)], [eye.x + ux * 0.84 * sgn + eye.tLat[0] * (crH * 0.52), eye.y + uy * 0.84 * sgn + eye.tLat[1] * (crH * 0.52)], 0.2 * eye.s, 0.52 * eye.s, 0.2 * eye.s), skOut, eyeZ + 8.0, eye.vis * 0.48);
        }
        const tilt = pose.browMood === "fury" ? -sgn * 0.36 : pose.browMood === "sorrow" ? sgn * 0.32 : pose.browMood === "joy" ? sgn * 0.14 : 0;
        const btx = brow.tLon[0] + brow.tLat[0] * tilt, bty = brow.tLon[1] + brow.tLat[1] * tilt;
        const bSp = 5.8 * brow.s, bAr = (1.1 + Math.max(0, bLift) * 0.9) * brow.s;
        const bpIn = [brow.x - btx * bSp * sgn, brow.y - bty * bSp * sgn], bpMid = [brow.x + brow.tLat[0] * bAr, brow.y + brow.tLat[1] * bAr], bpOut = [brow.x + btx * bSp * sgn, brow.y + bty * bSp * sgn];
        emit(`brow_${tag}`, ribbonD(bpIn, bpMid, bpOut, 1.45 * brow.s, 1.30 * brow.s, 0.32 * brow.s), c.hair, topoZ(252, brow.z), brow.vis);
        emit(`cheek_${tag}`, ellD(cheek.x, cheek.y, cheek.tLon[0] * (4.9 * cheek.s), cheek.tLon[1] * (4.9 * cheek.s), cheek.tLat[0] * (2.9 * cheek.s), cheek.tLat[1] * (2.9 * cheek.s)), c.blush, zHeadSlot + 6.0, cheek.vis * (0.76 + eSq * 0.18));
      }
      sockets.eyes = { x: eyeAccX * 0.5, y: eyeAccY * 0.5, z: topoZ(235, pHead.z), rot: 0, s: eyeAccS * 0.5, flipX: 1 };

      if (spec.hasGlasses) {
        const glL = surf(-21, -1, 1.11), glR = surf(21, -1, 1.11), glB = surf(0, 0.5, 1.13);
        const glZ = topoZ(310, glB.z);
        for (const [tag, gl] of [["L", glL], ["R", glR]]) {
          if (gl.vis > 0.08) {
            const gr = 6.2 * gl.s;
            emit(`glasses_${tag}`, ellD(gl.x, gl.y, gl.tLon[0] * gr, gl.tLon[1] * gr, gl.tLat[0] * (gr * 0.92), gl.tLat[1] * (gr * 0.92)), [215, 242, 255, 42], glZ, gl.vis, [[212, 168, 64, 245], 1.7]);
          }
        }
        if (glL.vis > 0.25 && glR.vis > 0.25) {
          emit("glasses_bridge", `M ${r1(glL.x + glL.tLon[0] * 5.2 * glL.s)},${r1(glL.y + glL.tLon[1] * 5.2 * glL.s)} C ${r1(glB.x)},${r1(glB.y - 1.8 * glB.s)} ${r1(glB.x)},${r1(glB.y - 1.8 * glB.s)} ${r1(glR.x - glR.tLon[0] * 5.2 * glR.s)},${r1(glR.y - glR.tLon[1] * 5.2 * glR.s)}`, null, glZ + 2.0, Math.min(glL.vis, glR.vis), [[212, 168, 64, 245], 1.6]);
        }
      }

      const nTop = surf(0, -2, 1.04), nB = surf(0, -10.5, 1.04), nT = surf(0, -11.5, 1.16);
      const nVis = clamp((nB.facing + 0.15) / 0.35, 0, 1) * faceHemi, nSide = yawSin >= 0 ? 1 : -1;
      const noseZ = topoZ(256, nT.z);
      emit("nose", ribbonD([nTop.x + nB.tLon[0] * (0.6 * nSide * nB.s), nTop.y + nB.tLon[1] * (0.6 * nSide * nB.s)], [nT.x + nB.tLon[0] * (0.9 * nSide * nB.s), nT.y + nB.tLon[1] * (0.9 * nSide * nB.s)], [nB.x - nB.tLon[0] * (0.7 * nSide * nB.s) - nB.tLat[0] * (1.1 * nB.s), nB.y - nB.tLon[1] * (0.7 * nSide * nB.s) - nB.tLat[1] * (1.1 * nB.s)], 0.35 * nB.s, 1.15 * nB.s, 0.45 * nB.s), skOut, noseZ, nVis * 0.62);
      emit("nose_tip_hi", ellD(nT.x, nT.y, 1.05 * nB.s, 0, 0, 0.85 * nB.s), [255, 252, 248, 145], noseZ + 1.0, nVis * 0.72);

      // Smooth Co-Articulated Mouth Stack (`topoZ(285..291)` — guaranteed visible ABOVE `beard` at `265`!)
      const mOpen = preMOpen, mSpread = preMSpread;
      const mS = surf(0, -23.5, 1.05), mw = (4.6 + mSpread * 2.8) * mS.s, mouthZ = topoZ(285, mS.z);
      sockets.mouth = { x: mS.x, y: mS.y, z: mouthZ, rot: 0, s: mS.s, flipX: 1 };
      if (this._activeLayerId && this._activeLayerTf && this._frameSockets) {
        const atf = this._activeLayerTf, rad = ((atf.rotation || 0) * Math.PI) / 180, cs = Math.cos(rad), sn = Math.sin(rad);
        const bMap = new Map();
        for (const [k, b] of Object.entries(sockets)) {
          const lx = b.x * atf.scale[0], ly = b.y * atf.scale[1];
          bMap.set(k, { x: atf.position[0] + lx * cs - ly * sn, y: atf.position[1] + lx * sn + ly * cs, rot: (atf.rotation || 0) + b.rot, flipX: atf.scale[0] < 0 ? -1 : 1 });
        }
        this._frameSockets.set(this._activeLayerId, bMap);
      }
      if (mOpen < 0.08) {
        const smLft = (pose.browMood === "joy" ? 1.15 : (pose.browMood === "fury" || pose.browMood === "sorrow") ? -0.75 : 0.38) * mS.s;
        emit("mouth_outer", ribbonD([mS.x - mS.tLon[0] * mw + mS.tLat[0] * smLft, mS.y - mS.tLon[1] * mw + mS.tLat[1] * smLft], [mS.x - mS.tLat[0] * (0.3 * mS.s), mS.y - mS.tLat[1] * (0.3 * mS.s)], [mS.x + mS.tLon[0] * mw + mS.tLat[0] * smLft, mS.y + mS.tLon[1] * mw + mS.tLat[1] * smLft], 0.50 * mS.s, 1.55 * mS.s, 0.50 * mS.s), c.lip, mouthZ, mS.vis);
      } else {
        const mh = (1.40 + mOpen * 4.6) * mS.s;
        emit("mouth_outer", ellD(mS.x, mS.y, mS.tLon[0] * mw, mS.tLon[1] * mw, mS.tLat[0] * mh, mS.tLat[1] * mh), c.lip, mouthZ, mS.vis);
        const mIh = Math.max(0.5 * mS.s, mOpen * 3.5 * mS.s);
        emit("mouth_inner", ellD(mS.x, mS.y, mS.tLon[0] * (mw * 0.74), mS.tLon[1] * (mw * 0.74), mS.tLat[0] * mIh, mS.tLat[1] * mIh), [68, 16, 28, 255], mouthZ + 3.0, mS.vis * clamp(mOpen * 1.9, 0, 1));
        if (mOpen > 0.24) {
          emit("mouth_tongue", crescD(mS.x, mS.y, mS.tLon[0] * (mw * 0.58), mS.tLon[1] * (mw * 0.58), mS.tLat[0] * (mIh * 0.85), mS.tLat[1] * (mIh * 0.85), 0, -1, true), [216, 86, 106, 235], mouthZ + 5.0, mS.vis);
          emit("mouth_teeth", crescD(mS.x, mS.y, mS.tLon[0] * (mw * 0.66), mS.tLon[1] * (mw * 0.66), mS.tLat[0] * (mIh * 0.92), mS.tLat[1] * (mIh * 0.92), 0, -1, false), [252, 248, 244, 242], mouthZ + 6.0, mS.vis);
        }
      }

      const xfPath2D = (rawD, tx, ty, ux, uy, vx, vy) => {
        const toks = String(rawD || "").match(/[a-zA-Z]|[-+]?(?:\d+\.?\d*|\.\d+)(?:e[-+]?\d+)?/gi) || [];
        let out = "", ti = 0, cmd = "";
        const num = () => parseFloat(toks[ti++] || "0");
        const pt = (lx, ly) => `${r1(tx + lx * ux + ly * vx)},${r1(ty + lx * uy + ly * vy)}`;
        while (ti < toks.length) {
          if (/^[a-zA-Z]$/.test(toks[ti])) cmd = toks[ti++].toUpperCase();
          if (cmd === "Z") { out += "Z "; cmd = ""; }
          else if (cmd === "M" || cmd === "L" || cmd === "T") { out += `${cmd} ${pt(num(), num())} `; }
          else if (cmd === "Q" || cmd === "S") { out += `${cmd} ${pt(num(), num())} ${pt(num(), num())} `; }
          else if (cmd === "C") { out += `C ${pt(num(), num())} ${pt(num(), num())} ${pt(num(), num())} `; }
          else ti++;
        }
        return out.trim();
      };

      if (Array.isArray(track.sockets)) {
        track.sockets.forEach((ap, idx) => {
          if (localT < (ap.from ?? 0) || localT > (ap.to ?? 1e9)) return;
          const sk = sockets[String(ap.socket || "hand_r").toLowerCase()] || sockets.hand_r;
          if (!sk) return;
          const k = String(ap.prop || "").toLowerCase(), s = Math.max(0.2, sk.s || 1);
          const ca = Math.cos((sk.rot || 0) * DEG), sa = Math.sin((sk.rot || 0) * DEG);
          const ux = ca * s, uy = sa * s, vx = -sa * s, vy = ca * s, zb = sk.z + 0.9;
          if (Array.isArray(ap.paths) && ap.paths.length > 0) {
            const pSc = ap.scale ?? 1.0;
            ap.paths.forEach((pv, pi) => {
              if (!pv?.d) return;
              const xfd = xfPath2D(pv.d, sk.x, sk.y, ux * pSc, uy * pSc, vx * pSc, vy * pSc);
              const st = pv.stroke ? [pv.stroke.color || pv.stroke, (pv.stroke.width ?? 1.6) * Math.sqrt(s)] : null;
              emit(`prop_${idx}_custom_${pi}`, xfd, pv.fill || null, zb + (pv.z_off ?? pi * 0.04), 1, st);
            });
            return;
          }
          if (/apple|苹果|果/.test(k)) {
            emit(`prop_${idx}_ag`, ellD(sk.x - ux * 3, sk.y - uy * 3 - 5 * s, ux * 8.5, uy * 8.5, vx * 9.5, vy * 9.5), [132, 204, 22, 255], zb, 1, [[48, 74, 18, 220], 1.6]);
            emit(`prop_${idx}_ar`, ellD(sk.x + ux * 2.5, sk.y + uy * 2.5 - 5 * s, ux * 8.8, uy * 8.8, vx * 9.8, vy * 9.8), [220, 38, 48, 255], zb + 0.1, 1, [[96, 16, 24, 220], 1.6]);
            emit(`prop_${idx}_as`, ellD(sk.x + ux * 5, sk.y + uy * 5 - 8 * s, ux * 2.4, uy * 2.4, vx * 3.8, vy * 3.8), [255, 238, 238, 210], zb + 0.2, 1);
          } else if (/lantern|lamp|灯|火|烛/.test(k)) {
            emit(`prop_${idx}_lg`, ellD(sk.x, sk.y + 12 * s, 18 * s, 0, 0, 20 * s), [255, 198, 78, 90], zb - 0.1, 1, null, "screen");
            emit(`prop_${idx}_lb`, ellD(sk.x, sk.y + 12 * s, 8.5 * s, 0, 0, 12.5 * s), [255, 214, 102, 245], zb + 0.1, 1, [[78, 52, 28, 255], 2.2]);
          } else if (/dagger|sword|blade|knife|匕首|剑|刀/.test(k)) {
            const dx = (ux * 0.55 - vx * 0.84) / s, dy = (uy * 0.55 - vy * 0.84) / s, px = -dy, py = dx;
            const hB = [sk.x - dx * 6.5 * s, sk.y - dy * 6.5 * s], gC = [sk.x + dx * 3.5 * s, sk.y + dy * 3.5 * s];
            const bM = [sk.x + dx * 16.5 * s, sk.y + dy * 16.5 * s], bT = [sk.x + dx * 31.0 * s, sk.y + dy * 31.0 * s];
            emit(`prop_${idx}_grip`, ribbonD(hB, [sk.x, sk.y], gC, 2.1 * s, 2.4 * s, 2.2 * s), [96, 56, 34, 255], zb + 0.12, 1, [[48, 26, 16, 245], 1.2]);
            emit(`prop_${idx}_pommel`, ellD(hB[0], hB[1], 2.7 * s, 0, 0, 2.7 * s), [224, 178, 72, 255], zb + 0.16, 1, [[120, 82, 22, 240], 1.0]);
            emit(`prop_${idx}_blade`, ribbonD(gC, bM, bT, 4.2 * s, 3.1 * s, 0.25 * s), [226, 236, 248, 255], zb + 0.20, 1, [[76, 92, 114, 255], 1.45]);
            emit(`prop_${idx}_fuller`, ribbonD([gC[0] + dx * 2 * s, gC[1] + dy * 2 * s], bM, [bT[0] - dx * 3.5 * s, bT[1] - dy * 3.5 * s], 1.1 * s, 0.8 * s, 0.15 * s), [255, 255, 255, 210], zb + 0.24, 1);
            emit(`prop_${idx}_guard`, ribbonD([gC[0] - px * 7.2 * s, gC[1] - py * 7.2 * s], gC, [gC[0] + px * 7.2 * s, gC[1] + py * 7.2 * s], 1.3 * s, 2.4 * s, 1.3 * s), [228, 182, 74, 255], zb + 0.28, 1, [[124, 84, 22, 245], 1.2]);
          } else {
            emit(`prop_${idx}_tk`, ellD(sk.x, sk.y - 5 * s, 8.5 * s, 0, 0, 9.5 * s), [246, 198, 72, 250], zb + 0.1, 1, [[138, 94, 24, 240], 1.8]);
          }
        });
      }

      shapes.sort((a, b) => a.z - b.z || a.seq - b.seq);
      // Prevent outer layer drop_shadow / glow from ever duplicating onto internal Rig3D face/bang sub-shapes!
      ctx.shadowBlur = 0;
      ctx.shadowOffsetX = 0;
      ctx.shadowOffsetY = 0;
      ctx.shadowColor = "transparent";
      for (const it of shapes) {
        ctx.save();
        ctx.globalAlpha *= clamp(it.opacity, 0, 1);
        if (it.bm && it.bm !== "normal") ctx.globalCompositeOperation = this._blend(it.bm);
        this._drawShape(ctx, it.shape, 0, null, false);
        ctx.restore();
      }
    }

    _drawSymbol(ctx, inst, localT, depth) {
      if (depth > 24) return;
      const sym = this.symMap.get(inst.symbol);
      if (!sym) return;
      if (sym.glyph_runs && sym.glyph_runs.length) {
        this._drawGlyphRuns(ctx, sym.glyph_runs);
      }
      if (sym.rig3d) {
        this._drawRig3DSymbol(ctx, sym, inst, localT);
        return;
      }
      if (this._tryDrawCachedStaticSymbol(ctx, sym, inst)) return;
      const dur = sym.duration > 0 ? sym.duration : 1.0;
      let st = localT * (inst.speed ?? 1.0) + (inst.time_offset || 0);
      if (inst.play_mode === "single_frame" && inst.frame_time != null) {
        st = Number(this._sample(inst.frame_time, localT, 0)) || 0;
      } else if (inst.play_mode === "play_once") st = Math.max(0, Math.min(Math.max(0, dur - 0.002), st));
      else st = ((st % dur) + dur) % dur;

      // Resolve Active Slots (instance overrides symbol defaults)
      const activeSlots = {};
      if (sym.default_slots) Object.assign(activeSlots, sym.default_slots);
      if (inst.slots) {
        for (const [k, track] of Object.entries(inst.slots)) {
          activeSlots[k] = this._sample(track, localT, activeSlots[k]);
        }
      }
      // Runtime interactive slot overrides (`set_slot` / Flash Button `up|over|down` states!)
      if (this._activeLayerId && this.slotOverrides.has(this._activeLayerId)) {
        Object.assign(activeSlots, this.slotOverrides.get(this._activeLayerId));
      }

      // Resolve Active 2.5D & Face Rig Parameters (+ Automatic Natural Blink & Voice Envelope Lip-Sync!)
      const rigVals = {
        head_yaw: 0, head_pitch: 0,
        eye_open_l: 1, eye_open_r: 1,
        gaze_x: 0, gaze_y: 0,
        brow_mood: 0, mouth_open: 0, mouth_smile: 0,
        auto_blink: 1,
      };
      if (sym.default_rig_params) Object.assign(rigVals, sym.default_rig_params);
      if (inst.rig_params) {
        for (const [k, track] of Object.entries(inst.rig_params)) {
          rigVals[k] = this._sample(track, localT, rigVals[k] ?? 0);
        }
      }
      if (rigVals.eye_open !== undefined) {
        rigVals.eye_open_l = rigVals.eye_open;
        rigVals.eye_open_r = rigVals.eye_open;
      }
      // Deterministic natural auto-blink (seeded per symbol id so characters don't blink in unison)
      if (rigVals.auto_blink > 0.5 && (rigVals.eye_open_l > 0.15 || rigVals.eye_open_r > 0.15)) {
        let h = 0;
        for (let ci = 0; ci < sym.id.length; ci++) h = (h * 31 + sym.id.charCodeAt(ci)) % 997;
        const period = 3.2 + (h % 17) * 0.11;
        const phase = (this.curTime + (h % 29) * 0.17) % period;
        if (phase < 0.15) {
          const blink = 1 - Math.sin((phase / 0.15) * Math.PI);
          rigVals.eye_open_l *= Math.max(0.06, blink);
          rigVals.eye_open_r *= Math.max(0.06, blink);
        }
      }
      // Mood-coupled default mouth smile (prevents smiling during angry/fear/collapse!)
      const curExpr = activeSlots.expression || "neutral";
      if (!inst.rig_params?.mouth_smile) {
        rigVals.mouth_smile = curExpr === "happy" ? 0.85 : curExpr === "angry" ? -0.7 : (curExpr === "fear" || curExpr === "sad") ? -0.55 : curExpr === "sleep" ? 0.12 : 0.15;
      }
      // Auto Look-At & 3/4 View Orientation (commercial 2D head turn + gaze tracking)
      if (inst.look_at) {
        const la = inst.look_at;
        let yaw = 0, pitch = 0;
        if (typeof la.yaw === "number") yaw = la.yaw;
        else if (la.dir === "front" || la.dir === "camera") yaw = 0;
        else if (la.dir === "side" || la.dir === "profile") yaw = 0.85;
        else yaw = 0.48; // default 3/4 view looking forward along actor facing direction
        if (typeof la.pitch === "number") pitch = la.pitch;
        rigVals.head_yaw = (rigVals.head_yaw || 0) * 0.4 + yaw * 0.6;
        rigVals.head_pitch = (rigVals.head_pitch || 0) * 0.4 + pitch * 0.6;
        rigVals.gaze_x = Math.max(-1, Math.min(1, yaw * 1.15));
        rigVals.gaze_y = Math.max(-1, Math.min(1, pitch * 1.1));
      }
      // Deterministic + Live Voice Lip-Sync (strictly scoped to active speaking character!)
      const lipEnabled = inst.auto_lip_sync !== undefined ? !!inst.auto_lip_sync : !!sym.auto_lip_sync;
      const lipSpeaker = lipEnabled
        ? (inst.lip_sync_speaker ?? sym.lip_sync_speaker ?? "any")
        : (inst.lip_sync_speaker ?? null);
      const speakerActive = !!(lipSpeaker && curExpr !== "sleep" && this._hasActiveVoiceTrack(this.curTime, lipSpeaker));
      const visCode = speakerActive ? this._sampleVoiceViseme(this.curTime, lipSpeaker) : null;
      if (visCode) rigVals.viseme = visCode;
      // Derive mouth openness directly from exact Rhubarb viseme code when present (never out-of-phase!)
      const visOpenMap = { X: 0, A: 0, B: 0.34, F: 0.36, G: 0.44, H: 0.50, C: 0.62, E: 0.72, D: 0.94 };
      const visLevel = visCode ? (visOpenMap[visCode] ?? 0) : null;
      const envLevel = (visLevel === null && speakerActive) ? this._sampleVoiceEnvelope(this.curTime, lipSpeaker) : 0;
      const liveLvl = speakerActive ? this.liveVoiceLevel : 0;
      const voiceLvl = curExpr === "sleep" ? 0 : Math.max(visLevel ?? envLevel, liveLvl);
      if (voiceLvl > 0.03) {
        rigVals.mouth_open = Math.max(rigVals.mouth_open || 0, Math.min(1, voiceLvl));
      }
      if (curExpr === "sleep") rigVals.mouth_open = 0;
      if (lipEnabled && !inst.slots?.mouth) {
        const mo = Math.max(0, rigVals.mouth_open || 0);
        activeSlots.mouth = mo >= 0.55 ? "gasp" : mo >= 0.15 ? "speak" : "idle";
      }

      // Evaluate Keyframe Animation Clips & Smooth Crossfade Motion Tracks
      this._evalMotionTracks(sym, inst, localT, rigVals, activeSlots);

      const skelMap = this._solveSkeleton(sym, st, rigVals);
      // Record world bone sockets for cross-actor `attach_to` prop hand-off constraints!
      if (skelMap && this._activeLayerId && this._activeLayerTf && this._frameSockets) {
        const atf = this._activeLayerTf;
        const rad = ((atf.rotation || 0) * Math.PI) / 180;
        const cs = Math.cos(rad), sn = Math.sin(rad);
        const bMap = new Map();
        for (const [bid, b] of skelMap.entries()) {
          const lx = b.x * atf.scale[0], ly = b.y * atf.scale[1];
          bMap.set(bid, {
            x: atf.position[0] + lx * cs - ly * sn,
            y: atf.position[1] + lx * sn + ly * cs,
            rot: (atf.rotation || 0) + b.drot * (atf.scale[0] < 0 ? -1 : 1),
            flipX: atf.scale[0] < 0 ? -1 : 1,
          });
        }
        this._frameSockets.set(this._activeLayerId, bMap);
      }
      const ov = inst.color_overrides || {};
      const items = [];
      let seq = 0;
      const sById = new Map();
      const sCache = new Map();
      for (const part of sym.parts || []) items.push({ kind: "part", part, z: 0, seq: seq++ });
      if (Array.isArray(sym.layers) && sym.layers.length) {
        for (const l of sym.layers) sById.set(l.id, l);
        for (const l of sym.layers) {
          if (l.is_mask) continue;
          if (l.slot && l.slot_variant !== undefined && activeSlots[l.slot] !== undefined) {
            if (activeSlots[l.slot] !== l.slot_variant) continue;
          }
          if (l.visibility && (st < l.visibility.from || (st >= l.visibility.to && l.visibility.to < dur - 0.0012))) continue;
          const tf = this._resolveTf(l, st, sById, sCache, rigVals, skelMap);
          if (tf.opacity <= 0.002) continue;
          items.push({ kind: "layer", l, tf, z: tf.z || 0, seq: seq++ });
        }
      }
      items.sort((a, b) => a.z - b.z || a.seq - b.seq);
      for (const it of items) {
        if (it.kind === "part") {
          ctx.save();
          if (it.part.offset) ctx.translate(it.part.offset[0], it.part.offset[1]);
          this._drawShape(ctx, it.part.shape, st, ov[it.part.id], it.part.cel_shade);
          ctx.restore();
        } else {
          const l = it.l, tf = it.tf;
          ctx.save();
          ctx.globalAlpha *= Math.max(0, Math.min(1, tf.opacity));
          if (l.blend_mode && l.blend_mode !== "normal") ctx.globalCompositeOperation = this._blend(l.blend_mode);
          if (l.masked_by && sById.has(l.masked_by)) {
            const ml = sById.get(l.masked_by);
            if (ml?.vector_shape?.d) {
              const mtf = this._resolveTf(ml, st, sById, sCache, rigVals, skelMap);
              const curM = typeof ctx.getTransform === "function" ? ctx.getTransform() : null;
              if (ml.bone_bind && skelMap && skelMap.has(ml.bone_bind)) {
                const mb = skelMap.get(ml.bone_bind);
                ctx.translate(mb.x, mb.y);
                if (mb.drot) ctx.rotate((mb.drot * Math.PI) / 180);
                ctx.translate(-mb.restX, -mb.restY);
              }
              ctx.translate(mtf.position[0], mtf.position[1]);
              const mpx = mtf.pivot?.[0] || 0, mpy = mtf.pivot?.[1] || 0;
              if (mpx || mpy) ctx.translate(mpx, mpy);
              if (mtf.rotation) ctx.rotate((mtf.rotation * Math.PI) / 180);
              ctx.scale(mtf.scale[0], mtf.scale[1]);
              if (mpx || mpy) ctx.translate(-mpx, -mpy);
              ctx.clip(this._path2d(ml.vector_shape.d), "evenodd");
              if (curM) ctx.setTransform(curM);
            }
          }
          // True Rigid-Body Joint-Pivot Bone Transform: P' = R(drot) * (P - P_joint) + P_joint + (dx, dy)
          if (l.bone_bind && skelMap && skelMap.has(l.bone_bind)) {
            const b = skelMap.get(l.bone_bind);
            ctx.translate(b.x, b.y);
            if (b.drot) ctx.rotate((b.drot * Math.PI) / 180);
            ctx.translate(-b.restX, -b.restY);
          }
          ctx.translate(tf.position[0], tf.position[1]);
          const px = tf.pivot?.[0] || 0, py = tf.pivot?.[1] || 0;
          if (px || py) ctx.translate(px, py);
          if (tf.rotation) ctx.rotate((tf.rotation * Math.PI) / 180);
          ctx.scale(tf.scale[0], tf.scale[1]);
          if (Array.isArray(l.skew) && l.skew.length === 2) {
            const skx = Math.tan(((l.skew[0] || 0) * Math.PI) / 180);
            const sky = Math.tan(((l.skew[1] || 0) * Math.PI) / 180);
            ctx.transform(1, sky, skx, 1, 0, 0);
          }
          if (px || py) ctx.translate(-px, -py);
          this._filters(ctx, l.filters, st);
          if (l.procedural_mouth) this._drawProceduralMouth(ctx, l.procedural_mouth, rigVals);
          else if (l.image) this._drawImagePart(ctx, l.image);
          else if (l.video) this._drawVideoPart(ctx, l.video, st);
          else if (l.vector_shape) this._drawShape(ctx, l.vector_shape, st, ov[l.id], l.cel_shade);
          if (l.symbol_instance) {
            const prevActiveId = this._activeLayerId;
            this._activeLayerId = l.id;
            this._drawSymbol(ctx, l.symbol_instance, st, depth + 1);
            this._activeLayerId = prevActiveId;
            const subInter = this._getInteraction(l);
            if (subInter) {
              const subBox = this._symbolScreenBounds(ctx, l.symbol_instance.symbol, subInter.hit_padding ?? 4);
              this._layerBoxes.set(l.id, subBox);
              this._hitRegions.push({ layer: l, bounds: subBox });
            }
          }
          ctx.restore();
        }
      }
      if (this.debugRig && skelMap) {
        this._drawDebugSkeleton(ctx, skelMap, rigVals);
      }
    }

    _drawSymbolOffscreen(ctx, l, localT) {
      const inst = l.symbol_instance;
      if (!inst || !this.symMap.has(inst.symbol)) return false;
      const lb = this._getSymbolLocalBounds(inst.symbol) || [-140, -320, 140, 40];
      const pad = 56;
      const x0 = Math.floor(lb[0] - pad);
      const y0 = Math.floor(lb[1] - pad);
      const w = Math.ceil(lb[2] - lb[0] + pad * 2);
      const h = Math.ceil(lb[3] - lb[1] + pad * 2);
      if (!isFinite(w) || !isFinite(h) || w <= 2 || h <= 2 || w > 2400 || h > 2400) return false;
      const curM = typeof ctx.getTransform === "function" ? ctx.getTransform() : null;
      const effScale = curM ? Math.max(Math.hypot(curM.a, curM.b), Math.hypot(curM.c, curM.d)) : (this._renderScale || 1);
      const maxDim = Math.max(w, h);
      const maxSafeDpr = Math.max(1, Math.min(4.5, 3200 / Math.max(1, maxDim)));
      const dpr = Math.max(1, Math.min(maxSafeDpr, Math.ceil(effScale * 2) / 2));
      const pw = Math.max(2, Math.round(w * dpr));
      const ph = Math.max(2, Math.round(h * dpr));
      if (!this._symCompCanvas) {
        this._symCompCanvas = PLATFORM.createCanvas(pw, ph);
      }
      const off = this._symCompCanvas;
      if (!off) return false;
      if (off.width < pw) off.width = pw;
      if (off.height < ph) off.height = ph;
      const octx = off.getContext("2d");
      octx.save();
      octx.setTransform(1, 0, 0, 1, 0, 0);
      octx.globalCompositeOperation = "source-over";
      octx.globalAlpha = 1;
      octx.filter = "none";
      octx.shadowBlur = 0;
      octx.shadowColor = "rgba(0,0,0,0)";
      octx.clearRect(0, 0, pw, ph);
      octx.scale(dpr, dpr);
      octx.translate(-x0, -y0);
      this._drawSymbol(octx, inst, localT, 0);
      octx.restore();
      ctx.drawImage(off, 0, 0, pw, ph, x0, y0, w, h);
      return true;
    }

    _drawParticles(ctx, l, localT) {
      const em = l.particles;
      if (!em || em.rate <= 0 || em.lifetime <= 0) return;
      const emitStart = l.visibility?.from ?? 0;
      const emitEnd = em.duration !== undefined ? emitStart + em.duration : (l.visibility?.to ?? Infinity);
      const emitLocalT = localT - emitStart;
      if (emitLocalT < 0) return;
      const firstIdx = Math.max(0, Math.floor((emitLocalT - em.lifetime) * em.rate));
      const maxSpawnT = Math.min(emitLocalT, Math.max(0, emitEnd - emitStart));
      const lastIdx = Math.max(0, Math.floor(maxSpawnT * em.rate));
      const seed = Number(em.seed || 1);
      const gx = em.gravity?.[0] || 0;
      const gy = em.gravity?.[1] || 0;
      const rotSpd = em.rotation_speed || 0;
      for (let idx = firstIdx; idx <= lastIdx && idx - firstIdx < 64; idx++) {
        const spawnT = idx / em.rate;
        const age = emitLocalT - spawnT;
        if (age < 0 || age >= em.lifetime) continue;
        const progress = Math.max(0, Math.min(1, age / em.lifetime));
        const h1 = Math.sin(seed * 12.9898 + idx * 78.233 + 1.1) * 43758.5453;
        const h2 = Math.sin(seed * 39.346 + idx * 11.135 + 2.3) * 24634.6345;
        const h3 = Math.sin(seed * 93.989 + idx * 67.345 + 3.7) * 19283.4821;
        const h4 = Math.sin(seed * 51.713 + idx * 29.871 + 5.1) * 31415.9265;
        const rx = (h1 - Math.floor(h1)) * 2 - 1;
        const ry = (h2 - Math.floor(h2)) * 2 - 1;
        const rvx = (h3 - Math.floor(h3)) * 2 - 1;
        const rvy = (h4 - Math.floor(h4)) * 2 - 1;
        const vx = (em.velocity?.[0] || 0) + rvx * (em.velocity_jitter?.[0] || 0);
        const vy = (em.velocity?.[1] || 0) + rvy * (em.velocity_jitter?.[1] || 0);
        const px = rx * (em.spread?.[0] || 0) * 0.5 + vx * age + 0.5 * gx * age * age;
        const py = ry * (em.spread?.[1] || 0) * 0.5 + vy * age + 0.5 * gy * age * age;
        const s0 = em.scale_range?.[0] ?? 0.5;
        const s1 = em.scale_range?.[1] ?? 1.0;
        const sc = (s0 + (s1 - s0) * progress) * (l.vector_shape ? 0.36 : 1.0);
        const fadeLin = progress < 0.1 ? progress / 0.1 : 1 - (progress - 0.1) / 0.9;
        const fade = l.vector_shape ? fadeLin * fadeLin * 0.55 : fadeLin;
        if (fade <= 0.015) continue;
        ctx.save();
        ctx.globalAlpha *= fade;
        ctx.translate(px, py);
        if (rotSpd) ctx.rotate((((rx * 180 + rotSpd * age) * Math.PI) / 180));
        ctx.scale(sc, sc);
        if (l.vector_shape) {
          this._drawShape(ctx, l.vector_shape, localT, null, false);
        } else {
          const r = (em.size || 3.4) * 0.5;
          ctx.fillStyle = this._rgba(em.color || [255, 252, 232, 220], 1);
          ctx.beginPath();
          ctx.arc(0, 0, r, 0, Math.PI * 2);
          ctx.fill();
        }
        ctx.restore();
      }
    }

    _drawFx(ctx, fx, localT, W, H) {
      const k = fx.kind;
      const col = fx.color || [255, 255, 255, 200];
      ctx.save();
      if (k === "ripple") {
        // Expanding concentric ripples (e.g. blood drops on snow, water, magic pulse)
        const rings = fx.rings || 3;
        const maxR = fx.max_radius || 140;
        const delay = fx.delay || 0;
        const period = fx.period || 1.6;
        const cx = fx.x ?? 0, cy = fx.y ?? 0;
        if (localT >= delay) {
          const rt = localT - delay;
          for (let i = 0; i < rings; i++) {
            const u = ((rt - i * (period / rings)) % period + period) % period / period;
            if (rt < i * (period / rings)) continue;
            const r = 8 + u * maxR;
            const alpha = (1 - u) * (1 - u);
            ctx.strokeStyle = this._rgba(col, alpha * 0.9);
            ctx.lineWidth = Math.max(1.2, (fx.width || 4.0) * (1 - u * 0.7));
            ctx.beginPath();
            ctx.ellipse(cx, cy, r, r * (fx.aspect ?? 0.55), 0, 0, Math.PI * 2);
            ctx.stroke();
          }
        }
      } else if (k === "magic_rings") {
        // Rotating concentric arcane/editorial motion-graphics rings + orbiting ticks
        const cx = fx.x ?? 0, cy = fx.y ?? 0;
        const r0 = fx.radius || 180;
        ctx.globalCompositeOperation = "screen";
        for (let i = 0; i < 3; i++) {
          const r = r0 * (0.68 + i * 0.2);
          const dir = i % 2 === 0 ? 1 : -1;
          ctx.save();
          ctx.translate(cx, cy);
          ctx.rotate(localT * (0.45 + i * 0.22) * dir);
          ctx.strokeStyle = this._rgba(col, 0.45 - i * 0.1);
          ctx.lineWidth = 2.4 - i * 0.4;
          ctx.setLineDash(i === 1 ? [14, 10] : i === 2 ? [4, 12] : []);
          ctx.beginPath();
          ctx.arc(0, 0, r, 0, Math.PI * 2);
          ctx.stroke();
          ctx.restore();
        }
      } else if (k === "speed_lines") {
        // High-energy cinema chase speed lines along screen edges
        const count = fx.count || 28;
        ctx.strokeStyle = this._rgba(col, 0.42);
        ctx.lineCap = "round";
        for (let i = 0; i < count; i++) {
          const s = Math.sin(i * 41.3 + 7.1) * 43758.5453;
          const r = s - Math.floor(s);
          const y = r * H;
          const spd = 950 + (i % 5) * 260;
          const len = 110 + (i % 4) * 55;
          const x = W - (((localT * spd + i * 173) % (W + len * 2)) - len);
          ctx.lineWidth = 1.5 + (i % 3) * 0.9;
          ctx.beginPath();
          ctx.moveTo(x, y);
          ctx.lineTo(x + len, y);
          ctx.stroke();
        }
      } else if (k === "spotlight") {
        // Dramatic cinema radial spotlight vignette
        const cx = fx.x ?? W * 0.5, cy = fx.y ?? H * 0.45;
        const r = fx.radius || 460;
        const g = ctx.createRadialGradient(cx, cy, r * 0.28, cx, cy, r * 1.45);
        g.addColorStop(0, "rgba(0,0,0,0)");
        g.addColorStop(1, this._rgba(fx.color || [6, 8, 16, 210], 1));
        ctx.fillStyle = g;
        ctx.fillRect(0, 0, W, H);
      }
      ctx.restore();
    }

    _drawWeather(ctx, w, localT, W, H) {
      const count = Math.min(72, Math.max(12, Math.round((w.intensity || 0.5) * 68)));
      const wind = w.wind || -60;
      const isSnow = w.kind === "snow" || w.kind === "petals";
      ctx.save();
      ctx.strokeStyle = this._rgba(w.color || (isSnow ? [240, 248, 255, 190] : [175, 215, 255, 130]), 1);
      ctx.fillStyle = ctx.strokeStyle;
      ctx.lineWidth = isSnow ? 1.5 : 1.3;
      for (let i = 0; i < count; i++) {
        const s1 = Math.sin(i * 12.9898 + 4.1414) * 43758.5453;
        const s2 = Math.sin(i * 78.233 + 1.9191) * 23421.631;
        const r1 = s1 - Math.floor(s1), r2 = s2 - Math.floor(s2);
        const speed = isSnow ? 70 + r1 * 55 : 480 + r1 * 240;
        const y = ((r2 * H + localT * speed) % (H + 60)) - 30;
        const x = ((r1 * W + localT * wind + (isSnow ? Math.sin(localT * 2 + i) * 18 : 0)) % (W + 80) + W + 80) % (W + 80) - 40;
        if (isSnow) {
          ctx.beginPath();
          ctx.arc(x, y, 2 + r2 * 2.4, 0, Math.PI * 2);
          ctx.fill();
        } else {
          ctx.beginPath();
          ctx.moveTo(x, y);
          ctx.lineTo(x + wind * 0.035, y + 18 + r2 * 14);
          ctx.stroke();
        }
      }
      ctx.restore();
    }

    _drawGodRays(ctx, gr, localT) {
      const rays = Math.min(8, gr.ray_count || 5);
      const ox = gr.origin?.[0] ?? 640, oy = gr.origin?.[1] ?? -40;
      const len = gr.length || 880;
      const spread = ((gr.spread_deg || 46) * Math.PI) / 180;
      const baseAngle = ((gr.angle_deg ?? 90) * Math.PI) / 180;
      const col = gr.color || [255, 232, 175, 75];
      ctx.save();
      ctx.globalCompositeOperation = "screen";
      for (let i = 0; i < rays; i++) {
        const frac = rays === 1 ? 0 : i / (rays - 1) - 0.5;
        const a = baseAngle + frac * spread + Math.sin(localT * 0.6 + i) * 0.03;
        const hw = 0.045 + (i % 2) * 0.02;
        const g = ctx.createLinearGradient(ox, oy, ox + Math.cos(a) * len, oy + Math.sin(a) * len);
        g.addColorStop(0, this._rgba(col, 0.7));
        g.addColorStop(1, this._rgba(col, 0));
        ctx.fillStyle = g;
        ctx.beginPath();
        ctx.moveTo(ox, oy);
        ctx.lineTo(ox + Math.cos(a - hw) * len, oy + Math.sin(a - hw) * len);
        ctx.lineTo(ox + Math.cos(a + hw) * len, oy + Math.sin(a + hw) * len);
        ctx.closePath();
        ctx.fill();
      }
      ctx.restore();
    }

    _wrapLines(ctx, text, maxW) {
      if (!maxW || maxW <= 0) return text.split("\n");
      const out = [];
      for (const para of text.split("\n")) {
        let line = "";
        for (const ch of para) {
          const test = line + ch;
          if (line.length > 0 && ctx.measureText(test).width > maxW) {
            out.push(line);
            line = ch;
          } else {
            line = test;
          }
        }
        if (line.length > 0 || para.length === 0) out.push(line);
      }
      return out;
    }

    drawAt(t) {
      if (this._drawing) return;
      this._drawing = true;
      try {
        this._drawAtInner(t);
      } finally {
        this._drawing = false;
      }
    }

    _drawAtInner(t) {
      const shots = this._compiledShots || this.project?.shots;
      if (!this.project || !shots?.length) return;
      const W = this.project.canvas.width, H = this.project.canvas.height;
      let shot = shots[shots.length - 1];
      for (const s of shots) {
        if (t >= s.start && t <= s.start + s.duration) {
          shot = s;
          break;
        }
      }
      const localT = Math.max(0, Math.min(shot.duration, t - shot.start));
      // Fire Flash/SWF Shot Enter/Exit Actions (`shot.on_enter` / `shot.on_exit`)
      if (shot.id !== this._lastShotId) {
        const prevShot = this._lastShotId ? shots.find((s) => s.id === this._lastShotId) : null;
        this._lastShotId = shot.id;
        if (prevShot?.on_exit) this.executeActions(prevShot.on_exit);
        if (shot.on_enter) this.executeActions(shot.on_enter);
      }
      this._hitRegions = [];
      this._curLight = shot.scene_light || null;
      const bg = shot.background || this.project.canvas.background || [10, 14, 28, 255];
      const camRaw = shot.camera || {};
      const cam = {
        position: [...this._sample(camRaw.position, localT, [0, 0])],
        zoom: this._sample(camRaw.zoom, localT, 1),
        roll: this._sample(camRaw.roll, localT, 0),
        z: this._sample(camRaw.z, localT, 0),
        perspective: camRaw.perspective || 0,
        focus_z: camRaw.focus_z !== undefined ? this._sample(camRaw.focus_z, localT, 0) : undefined,
        aperture: camRaw.aperture !== undefined ? this._sample(camRaw.aperture, localT, 0) : 0,
      };
      // Procedural Deterministic Camera Shake (exact parity with Rust `physics::evaluate_camera_shake` + legacy `camera.shake`)
      if (shot.camera_shake) {
        const cs = shot.camera_shake;
        const start = cs.start ?? 0;
        const dur = cs.duration ?? 0.6;
        const dt = localT - start;
        if (dt >= 0 && dt <= dur && dur > 0) {
          const env = Math.pow(1 - dt / dur, 2);
          const amp = (cs.intensity || 0) * env;
          const w = (cs.frequency ?? 22.0) * Math.PI * 2;
          cam.position[0] += Math.sin(dt * w) * amp + Math.cos(dt * w * 1.73) * amp * 0.4;
          cam.position[1] += Math.cos(dt * w * 1.31 + 0.7) * amp + Math.sin(dt * w * 2.11) * amp * 0.35;
        }
      } else if (camRaw.shake) {
        const sh = typeof camRaw.shake === "object" && !camRaw.shake.keyframes ? camRaw.shake : { intensity: camRaw.shake };
        const amp = this._sample(sh.intensity, localT, 0);
        if (amp > 0.05) {
          const f = sh.freq || 16;
          const sx = (Math.sin(localT * f * 1.13) * 0.6 + Math.sin(localT * f * 2.41 + 1.7) * 0.4) * amp;
          const sy = (Math.cos(localT * f * 0.97 + 0.5) * 0.6 + Math.sin(localT * f * 2.19 + 2.9) * 0.4) * amp;
          const sr = Math.sin(localT * f * 0.83 + 1.1) * (sh.roll_deg ?? amp * 0.08);
          cam.position[0] += sx;
          cam.position[1] += sy;
          cam.roll += sr;
        }
      }

      let shotFade = 1.0, activeTr = null;
      if (shot.transition_in && shot.transition_in.duration > 0 && localT < shot.transition_in.duration) {
        const p = Math.max(0, Math.min(1, localT / shot.transition_in.duration));
        if (shot.transition_in.kind === "fade") shotFade *= p;
        else activeTr = { kind: shot.transition_in.kind, progress: p };
      }
      if (shot.transition_out && shot.transition_out.duration > 0 && localT > shot.duration - shot.transition_out.duration) {
        const p = Math.max(0, Math.min(1, (shot.duration - localT) / shot.transition_out.duration));
        if (shot.transition_out.kind === "fade") shotFade *= p;
        else activeTr = { kind: shot.transition_out.kind, progress: p };
      }

      const ctx = this.ctx;
      const rs = this._renderScale || 1;
      ctx.save();
      ctx.setTransform(rs, 0, 0, rs, 0, 0);
      ctx.globalCompositeOperation = "source-over";
      ctx.globalAlpha = 1;
      ctx.fillStyle = this._rgba(bg, 1);
      ctx.fillRect(0, 0, W, H);

      this._activeShot = shot;
      this._layerBoxes.clear();
      const otioLayers = [];
      if (Array.isArray(this.project.tracks)) {
        const projDur = this.project.duration || 0;
        for (const tr of this.project.tracks) {
          for (const clip of tr.clips || []) {
            const clipEnd = clip.start + clip.duration;
            const isEnd = Math.abs(t - clipEnd) <= 1e-4 && t >= projDur - 0.05;
            if (t >= clip.start && (t < clipEnd || isEnd)) {
              const clipLocalT = Math.max(0, Math.min(clip.duration, t - clip.start));
              for (const cl of clip.layers || []) {
                otioLayers.push({ ...cl, _otioLocalT: clipLocalT, _otioDur: clip.duration });
              }
            }
          }
        }
      }
      const combinedLayers = [...shot.layers, ...this.spawnedLayers, ...otioLayers];
      const byId = new Map(combinedLayers.map((l) => [l.id, l]));
      const tfCache = new Map();
      this._frameSockets = new Map();
      const visible = [];
      for (let idx = 0; idx < combinedLayers.length; idx++) {
        const l = combinedLayers[idx];
        const layerT = l._otioLocalT !== undefined ? l._otioLocalT : localT;
        const layerSpanDur = l._otioDur !== undefined ? l._otioDur : shot.duration;
        if (l.is_mask) continue;
        if (this.visOverrides.has(l.id) && !this.visOverrides.get(l.id)) continue;
        if (l.visibility && (layerT < l.visibility.from || (layerT >= l.visibility.to && l.visibility.to < layerSpanDur - 1e-4))) continue;
        const tf = this._resolveTf(l, layerT, byId, tfCache, null);
        // Apply VF-Action live property overrides (`set_prop` / `tween_prop` / drag-and-drop)
        const pov = this.propOverrides.get(l.id);
        if (pov) {
          if (pov.x !== undefined) tf.position[0] = pov.x;
          if (pov.y !== undefined) tf.position[1] = pov.y;
          if (pov.dx !== undefined) tf.position[0] += pov.dx;
          if (pov.dy !== undefined) tf.position[1] += pov.dy;
          if (pov.scale_x !== undefined) tf.scale[0] = pov.scale_x;
          if (pov.scale_y !== undefined) tf.scale[1] = pov.scale_y;
          if (pov.rotation !== undefined) tf.rotation = pov.rotation;
          if (pov.opacity !== undefined) tf.opacity = Math.max(0, Math.min(1, pov.opacity));
        }
        // Framework Grounding Contract: lock grounded actors/props strictly to stage.ground_y (zero floating!)
        if (l.ground && typeof shot.ground_y === "number") {
          tf.position[1] = shot.ground_y + (l.ground_offset || 0);
        }
        if (tf.opacity * shotFade <= 0.002) continue;
        visible.push({ l, tf, idx });
      }
      visible.sort((a, b) => (a.l.screen_space === b.l.screen_space ? a.tf.z - b.tf.z || a.idx - b.idx : a.l.screen_space ? 1 : -1));
      // Ensure actors with symbols are evaluated before props attached to them if same/higher z
      const drawOrder = [...visible.filter((v) => !v.l.attach_to), ...visible.filter((v) => !!v.l.attach_to)];

      for (const { l, tf } of drawOrder) {
        const layerT = l._otioLocalT !== undefined ? l._otioLocalT : localT;
        // Dynamic Cross-Actor Bone Attachment Constraint (`attach_to`: single or time-segmented hand-off!)
        if (l.attach_to) {
          const segs = Array.isArray(l.attach_to) ? l.attach_to : [l.attach_to];
          const active = segs.find((s) => layerT >= (s.from ?? 0) && layerT <= (s.to ?? Infinity));
          if (active && this._frameSockets.has(active.layer)) {
            const bMap = this._frameSockets.get(active.layer);
            const sock = bMap.get(active.bone || "arm_r") || bMap.get("hand_r") || bMap.get("torso");
            if (sock) {
              const ox = (active.offset?.[0] || 0) * sock.flipX;
              const oy = active.offset?.[1] || 0;
              tf.position = [sock.x + ox, sock.y + oy];
              if (active.inherit_rot !== false) tf.rotation += sock.rot;
            }
          }
        }
        this._activeLayerId = l.id;
        this._activeLayerTf = tf;
        ctx.save();
        ctx.globalAlpha = Math.max(0, Math.min(1, tf.opacity * shotFade));
        ctx.globalCompositeOperation = this._blend(l.blend_mode);
        if (l.masked_by && byId.has(l.masked_by)) {
          const ml = byId.get(l.masked_by);
          if (ml?.vector_shape?.d) {
            this._apply25D(ctx, this._resolveTf(ml, localT, byId, tfCache, null), cam, ml.screen_space);
            ctx.clip(this._path2d(ml.vector_shape.d), "evenodd");
            ctx.setTransform(rs, 0, 0, rs, 0, 0);
          }
        }
        // True 2.5D Layer Parallax: layers with `parallax` (<1 far, 1 mid, >1 foreground) shift dynamically with camera!
        if (!l.screen_space && l.parallax !== undefined) {
          const px = Array.isArray(l.parallax) ? l.parallax[0] : l.parallax;
          const py = Array.isArray(l.parallax) ? l.parallax[1] : l.parallax;
          tf.position = [tf.position[0] + cam.position[0] * (1 - px), tf.position[1] + cam.position[1] * (1 - py)];
        }
        this._apply25D(ctx, tf, cam, l.screen_space);
        if (Array.isArray(l.skew) && l.skew.length === 2) {
          const sx = Math.tan(((l.skew[0] || 0) * Math.PI) / 180);
          const sy = Math.tan(((l.skew[1] || 0) * Math.PI) / 180);
          ctx.transform(1, sy, sx, 1, 0, 0);
        }
        if (l.clip_mask_d) ctx.clip(this._path2d(l.clip_mask_d), "evenodd");
        if (Array.isArray(l.clip_rect) && l.clip_rect.length === 4) {
          ctx.beginPath();
          ctx.rect(l.clip_rect[0], l.clip_rect[1], l.clip_rect[2], l.clip_rect[3]);
          ctx.clip();
        }
        this._filters(ctx, l.filters, layerT);
        if (Array.isArray(l.color_transform) && l.color_transform.length >= 7) {
          const [rm, gm, bm, am = 1, ra, ga, ba, aa = 0] = l.color_transform;
          const prevF = ctx.filter && ctx.filter !== "none" ? ctx.filter + " " : "";
          const cxUrl = this._getCxformFilterUrl(rm, gm, bm, am, ra, ga, ba, aa);
          if (cxUrl) {
            ctx.filter = `${prevF}url(#${cxUrl})`;
          } else {
            const lumMult = Math.max(0.05, (rm + gm + bm) / 3);
            const lumAdd = (ra + ga + ba) / (3 * 255);
            const br = Math.max(0.05, Math.min(3.5, lumMult + lumAdd));
            ctx.filter = `${prevF}brightness(${br.toFixed(2)})`;
          }
        }
        // Camera Auto Depth-of-Field Blur (foreground/background optical bokeh!)
        if (!l.screen_space && cam.aperture > 0.001 && cam.focus_z !== undefined) {
          const dofBlur = Math.min(10, Math.abs((tf.z || 0) - cam.focus_z) * cam.aperture);
          if (dofBlur > 0.45) {
            const prevF = ctx.filter && ctx.filter !== "none" ? ctx.filter + " " : "";
            ctx.filter = `${prevF}blur(${dofBlur.toFixed(1)}px)`;
          }
        }

        if (l.fx) {
          this._drawFx(ctx, l.fx, layerT, W, H);
        } else if (l.particles) {
          this._drawParticles(ctx, l, layerT);
        } else if (l.weather) {
          this._drawWeather(ctx, l.weather, layerT, W, H);
        } else if (l.god_rays) {
          this._drawGodRays(ctx, l.god_rays, layerT);
        } else if (l.image) {
          this._drawImagePart(ctx, l.image);
        } else if (l.video) {
          this._drawVideoPart(ctx, l.video, layerT);
        } else if (l.vector_shape) {
          this._drawShape(ctx, l.vector_shape, layerT, null, l.cel_shade);
          const inter = this._getInteraction(l);
          const m = this._ctxMatrix(ctx);
          const dStr = this._resolveShapeD(l.vector_shape, layerT);
          const ext = Math.max(24, this._estimatePathExtent(dStr) * 0.5 || 40);
          const p0 = this._xfPoint(m, -ext, -ext);
          const p1 = this._xfPoint(m, ext, ext);
          const box = [Math.min(p0.x, p1.x), Math.min(p0.y, p1.y), Math.max(p0.x, p1.x), Math.max(p0.y, p1.y)];
          this._layerBoxes.set(l.id, box);
          if (inter) {
            if (dStr) this._hitRegions.push({ layer: l, path2d: this._path2d(dStr), matrix: m });
            else this._hitRegions.push({ layer: l, bounds: box });
          }
        } else if (l.symbol_instance) {
          const needsUnifiedComp =
            (Array.isArray(l.filters) && l.filters.length > 0) ||
            (l.blend_mode && l.blend_mode !== "normal") ||
            tf.opacity * shotFade < 0.995;
          if (!needsUnifiedComp || !this._drawSymbolOffscreen(ctx, l, layerT)) {
            this._drawSymbol(ctx, l.symbol_instance, layerT, 0);
          }
          const inter = this._getInteraction(l);
          const pad = inter?.hit_padding ?? 4;
          const box = this._symbolScreenBounds(ctx, l.symbol_instance.symbol, pad);
          this._layerBoxes.set(l.id, box);
          if (inter) {
            this._hitRegions.push({ layer: l, bounds: box });
          }
        } else if (l.text) {
          const tx = l.text;
          const famParts = [tx.font_family || '"Microsoft YaHei"'];
          if (Array.isArray(tx.font_fallback) && tx.font_fallback.length) {
            famParts.push(...tx.font_fallback);
          }
          famParts.push("system-ui", "sans-serif");
          ctx.font = `${tx.font_size}px ${famParts.join(", ")}`;
          ctx.textAlign = tx.align === "center" ? "center" : tx.align === "right" ? "right" : "left";
          ctx.textBaseline = l.anchor === "center" ? "middle" : "top";
          if (tx.input && typeof document !== "undefined") {
            this._syncInputOverlay(l, tx, this._ctxMatrix(ctx));
          }
          // Live Flash-style variable interpolation in text (`{{varName}}`)
          const boundVal = tx.var_name && this.vars[tx.var_name] !== undefined ? String(this.vars[tx.var_name]) : null;
          const srcText = boundVal !== null ? boundVal : String(tx.content || (tx.input ? (tx.placeholder || "") : ""));
          const rawContent = srcText.replace(/\{\{(\w+)\}\}/g, (_, k) => (this.vars[k] !== undefined ? String(this.vars[k]) : ""));
          const lines = this._wrapLines(ctx, rawContent, tx.max_width || 0);
          const lh = tx.font_size * (tx.line_height || 1.3);
          const startY = l.anchor === "center" ? -((lines.length - 1) * lh) * 0.5 : 0;
          lines.forEach((line, li) => {
            const y = startY + li * lh;
            if (tx.stroke_color && tx.stroke_width > 0.1) {
              ctx.strokeStyle = this._rgba(tx.stroke_color, 1);
              ctx.lineWidth = tx.stroke_width;
              ctx.lineJoin = "round";
              ctx.strokeText(line, 0, y);
            }
            ctx.fillStyle = this._rgba(tx.color, 1);
            ctx.fillText(line, 0, y);
          });
        }
        ctx.restore();
      }

      const sp = this.project?.style_profile || {};
      const pp = shot.post_process || {};
      const bloomAmt = Math.max(0, Math.min(2.0, pp.bloom_intensity ?? pp.bloom ?? sp.bloom ?? 0));
      const bloomThresh = Math.max(0.1, Math.min(0.99, pp.bloom_threshold ?? 0.72));
      const warmth = Math.max(-0.5, Math.min(0.5, pp.warmth ?? 0));
      const vignette = Math.max(0, Math.min(0.9, pp.vignette ?? 0));
      const grainAmt = pp.grain ?? sp.grain ?? 0;

      if (bloomAmt > 0.01) {
        const bw = Math.max(64, Math.round(W / 4));
        const bh = Math.max(36, Math.round(H / 4));
        if (!this.bloomCanvas || this.bloomCanvas.width !== bw || this.bloomCanvas.height !== bh) {
          this.bloomCanvas = PLATFORM.createCanvas(bw, bh);
          if (this.bloomCanvas) {
            this.bloomCanvas.width = bw;
            this.bloomCanvas.height = bh;
            this.bloomCtx = this.bloomCanvas.getContext("2d");
          }
        }
        if (this.bloomCtx) {
          this.bloomCtx.save();
          this.bloomCtx.clearRect(0, 0, bw, bh);
          // Approximate luminance threshold extraction so dark midtones never muddy-bloom!
          const br = Math.max(0.18, 1.0 - bloomThresh * 0.65);
          this.bloomCtx.filter = `brightness(${br.toFixed(2)}) contrast(2.6)`;
          this.bloomCtx.drawImage(this.canvas, 0, 0, bw, bh);
          this.bloomCtx.restore();
          ctx.save();
          ctx.globalCompositeOperation = "screen";
          ctx.globalAlpha = Math.min(0.38, bloomAmt);
          ctx.filter = "blur(8px)";
          ctx.drawImage(this.bloomCanvas, 0, 0, W, H);
          ctx.restore();
        }
      }
      if (Math.abs(warmth) > 0.001) {
        const rm = 1.0 + warmth * 0.16;
        const bm = 1.0 - warmth * 0.16;
        const cxId = this._getCxformFilterUrl(rm, 1.0, bm, 1.0, 0, 0, 0, 0);
        if (cxId) {
          const ppW = this.canvas.width || W;
          const ppH = this.canvas.height || H;
          if (!this._ppCanvas || this._ppCanvas.width !== ppW || this._ppCanvas.height !== ppH) {
            this._ppCanvas = PLATFORM.createCanvas(ppW, ppH);
            if (this._ppCanvas) {
              this._ppCanvas.width = ppW;
              this._ppCanvas.height = ppH;
            }
          }
          if (this._ppCanvas) {
            const pctx = this._ppCanvas.getContext("2d");
            pctx.clearRect(0, 0, ppW, ppH);
            pctx.drawImage(this.canvas, 0, 0);
            ctx.save();
            ctx.setTransform(1, 0, 0, 1, 0, 0);
            ctx.globalCompositeOperation = "copy";
            ctx.filter = `url(#${cxId})`;
            ctx.drawImage(this._ppCanvas, 0, 0);
            ctx.restore();
          }
        } else {
          // Cross-platform Canvas2D fallback (MiniProgram / OffscreenCanvas without DOM SVG filters)
          ctx.save();
          ctx.setTransform(1, 0, 0, 1, 0, 0);
          ctx.globalCompositeOperation = "multiply";
          if (warmth > 0) {
            ctx.fillStyle = `rgb(255, 255, ${Math.round(255 * bm)})`;
          } else {
            ctx.fillStyle = `rgb(${Math.round(255 * rm)}, 255, 255)`;
          }
          ctx.fillRect(0, 0, this.canvas.width || W, this.canvas.height || H);
          ctx.restore();
        }
      }
      if (vignette > 0.001) {
        // Aspect-normalized elliptical vignette matching Rust `vig = clamp(1 - 0.5*(nx^2 + ny^2)*vignette, 0.25, 1)`
        ctx.save();
        ctx.translate(W * 0.5, H * 0.5);
        ctx.scale(W * 0.5, H * 0.5);
        const vg = ctx.createRadialGradient(0, 0, 0, 0, 0, Math.SQRT2);
        vg.addColorStop(0, "rgba(0,0,0,0)");
        vg.addColorStop(0.5, `rgba(0,0,0,${Math.min(0.75, vignette * 0.25).toFixed(4)})`);
        vg.addColorStop(0.7071, `rgba(0,0,0,${Math.min(0.75, vignette * 0.50).toFixed(4)})`);
        vg.addColorStop(1, `rgba(0,0,0,${Math.min(0.75, vignette).toFixed(4)})`);
        ctx.fillStyle = vg;
        ctx.fillRect(-1.02, -1.02, 2.04, 2.04);
        ctx.restore();
      }
      if (grainAmt > 0.005) {
        const tile = this._ensureGrainCanvas();
        const pat = ctx.createPattern(tile, "repeat");
        if (pat) {
          const tick12 = Math.floor(t * 12);
          const ox = (tick12 * 37) % 160;
          const oy = (tick12 * 61) % 160;
          ctx.save();
          ctx.globalCompositeOperation = "overlay";
          ctx.globalAlpha = Math.min(0.22, grainAmt);
          ctx.translate(-ox, -oy);
          ctx.fillStyle = pat;
          ctx.fillRect(ox, oy, W + 160, H + 160);
          ctx.restore();
        }
      }
      if (activeTr && activeTr.progress < 0.999) {
        const p = activeTr.progress;
        if (activeTr.kind === "flash_cut") {
          ctx.fillStyle = `rgba(255,255,255,${1 - p})`;
          ctx.fillRect(0, 0, W, H);
        } else if (activeTr.kind === "iris_circle") {
          const maxR = Math.hypot(W * 0.5, H * 0.5) + 6;
          ctx.fillStyle = "rgb(6,8,14)";
          ctx.beginPath();
          ctx.rect(0, 0, W, H);
          ctx.arc(W * 0.5, H * 0.5, maxR * p, 0, Math.PI * 2, true);
          ctx.fill("evenodd");
        } else if (activeTr.kind === "wipe_left") {
          const cutX = Math.round(W * p);
          ctx.fillStyle = "rgb(6,8,14)";
          ctx.fillRect(cutX, 0, W - cutX, H);
        } else if (activeTr.kind === "wipe_right") {
          const cutX = Math.round(W * (1 - p));
          ctx.fillStyle = "rgb(6,8,14)";
          ctx.fillRect(0, 0, cutX, H);
        }
      }
      ctx.restore();
      if (Array.isArray(shot.skeletons) && shot.skeletons.length) {
        this._drawShotWeightedMeshes(ctx, shot, localT);
      }
      const _nowMs = typeof performance !== "undefined" ? performance.now() : Date.now();
      if (this._prof._lastFrameTs > 0) {
        const dtMs = Math.max(1, _nowMs - this._prof._lastFrameTs);
        this._prof.frameMs = dtMs;
        this._prof.fps = Math.round(1000 / dtMs);
        this._stepStateMachines(Math.min(0.1, dtMs / 1000));
      }
      this._prof._lastFrameTs = _nowMs;
      this._prof.activeLayers = (shot.layers || []).length + this.spawnedLayers.length;
      this.onTimeUpdate(t, this.project.duration || 1, shot.id);
    }

    _syncInputOverlay(layer, tx, matrix) {
      if (typeof document === "undefined" || !this.canvas || !this.canvas.parentElement) return;
      if (!this._inputOverlays) this._inputOverlays = new Map();
      let el = this._inputOverlays.get(layer.id);
      if (!el) {
        el = document.createElement(tx.multiline ? "textarea" : "input");
        el.placeholder = tx.placeholder || "";
        el.value = (tx.var_name && this.vars[tx.var_name] !== undefined) ? String(this.vars[tx.var_name]) : (tx.content || "");
        el.style.cssText = "position:absolute;z-index:20;background:rgba(15,23,42,0.72);color:#f8fafc;border:1px solid rgba(148,163,184,0.45);border-radius:6px;padding:4px 8px;outline:none;box-sizing:border-box;";
        el.addEventListener("input", () => {
          tx.content = el.value;
          if (tx.var_name) this.vars[tx.var_name] = el.value;
          if (!this.playing && this.project) this.drawAt(this.curTime);
        });
        const parent = this.canvas.parentElement;
        if (getComputedStyle(parent).position === "static") parent.style.position = "relative";
        parent.appendChild(el);
        this._inputOverlays.set(layer.id, el);
      }
      const rect = this.canvas.getBoundingClientRect();
      const cw = this.canvas.width || 1280, ch = this.canvas.height || 720;
      const scale = Math.min(rect.width / cw, rect.height / ch);
      const offX = (rect.width - cw * scale) * 0.5, offY = (rect.height - ch * scale) * 0.5;
      const pt = matrix.transformPoint(new DOMPoint(0, 0));
      el.style.left = `${offX + pt.x * scale}px`;
      el.style.top = `${offY + pt.y * scale}px`;
      el.style.width = `${Math.max(80, (tx.max_width || 220) * scale)}px`;
      el.style.fontSize = `${Math.max(11, (tx.font_size || 18) * scale)}px`;
    }

    _drawShotWeightedMeshes(ctx, shot, localT) {
      for (const skel of shot.skeletons || []) {
        if (!Array.isArray(skel.weighted_meshes) || !skel.weighted_meshes.length) continue;
        // Evaluate bone rest & current transforms
        const origin = this._sample(skel.origin, localT, [0, 0]);
        const restBones = new Map();
        const curBones = new Map();
        for (const b of skel.bones || []) {
          const rp = b.parent ? restBones.get(b.parent) : null;
          const rParEnd = rp ? rp.end : origin;
          const rParAng = rp ? rp.angle : 0;
          const rRad = (rParAng * Math.PI) / 180;
          const rs = [
            rParEnd[0] + (b.rest_pos?.[0] || 0) * Math.cos(rRad) - (b.rest_pos?.[1] || 0) * Math.sin(rRad),
            rParEnd[1] + (b.rest_pos?.[0] || 0) * Math.sin(rRad) + (b.rest_pos?.[1] || 0) * Math.cos(rRad),
          ];
          const rAng = rParAng + (b.rest_angle || 0);
          const rAR = (rAng * Math.PI) / 180;
          restBones.set(b.id, { start: rs, end: [rs[0] + (b.length || 0) * Math.cos(rAR), rs[1] + (b.length || 0) * Math.sin(rAR)], angle: rAng });

          const cp = b.parent ? curBones.get(b.parent) : null;
          const cParEnd = cp ? cp.end : origin;
          const cParAng = cp ? cp.angle : 0;
          const cRad = (cParAng * Math.PI) / 180;
          const cs = [
            cParEnd[0] + (b.rest_pos?.[0] || 0) * Math.cos(cRad) - (b.rest_pos?.[1] || 0) * Math.sin(cRad),
            cParEnd[1] + (b.rest_pos?.[0] || 0) * Math.sin(cRad) + (b.rest_pos?.[1] || 0) * Math.cos(cRad),
          ];
          const delta = this._sample(b.pose_angle, localT, 0);
          const cAng = cParAng + (b.rest_angle || 0) + delta;
          const cAR = (cAng * Math.PI) / 180;
          curBones.set(b.id, { start: cs, end: [cs[0] + (b.length || 0) * Math.cos(cAR), cs[1] + (b.length || 0) * Math.sin(cAR)], angle: cAng });
        }
        for (const wm of skel.weighted_meshes) {
          const pts = (wm.vertices || []).map((v) => {
            let sx = 0, sy = 0, tw = 0;
            for (const bw of v.weights || []) {
              const rb = restBones.get(bw.bone), cb = curBones.get(bw.bone);
              if (!rb || !cb || bw.weight <= 0) continue;
              const da = ((cb.angle - rb.angle) * Math.PI) / 180;
              const lx = v.rest_pos[0] - rb.start[0], ly = v.rest_pos[1] - rb.start[1];
              sx += (cb.start[0] + lx * Math.cos(da) - ly * Math.sin(da)) * bw.weight;
              sy += (cb.start[1] + lx * Math.sin(da) + ly * Math.cos(da)) * bw.weight;
              tw += bw.weight;
            }
            return { pos: tw > 1e-6 ? [sx / tw, sy / tw] : v.rest_pos, color: v.color || [255, 255, 255, 255] };
          });
          const idx = wm.indices || [];
          ctx.save();
          for (let i = 0; i + 2 < idx.length; i += 3) {
            const p0 = pts[idx[i]], p1 = pts[idx[i + 1]], p2 = pts[idx[i + 2]];
            if (!p0 || !p1 || !p2) continue;
            ctx.beginPath();
            ctx.moveTo(p0.pos[0], p0.pos[1]);
            ctx.lineTo(p1.pos[0], p1.pos[1]);
            ctx.lineTo(p2.pos[0], p2.pos[1]);
            ctx.closePath();
            ctx.fillStyle = this._rgba(p0.color, 1);
            ctx.fill();
            if (wm.outline_color) {
              ctx.strokeStyle = this._rgba(wm.outline_color, 1);
              ctx.lineWidth = wm.outline_width || 1.5;
              ctx.stroke();
            }
          }
          ctx.restore();
        }
      }
    }

    _getCxformFilterUrl(rm, gm, bm, am, ra, ga, ba, aa) {
      if (typeof document === "undefined") return null;
      const key = `${rm.toFixed(2)}_${gm.toFixed(2)}_${bm.toFixed(2)}_${am.toFixed(2)}_${Math.round(ra)}_${Math.round(ga)}_${Math.round(ba)}_${Math.round(aa)}`;
      if (!this._cxFilters) this._cxFilters = new Map();
      if (this._cxFilters.has(key)) return this._cxFilters.get(key);
      if (!this._cxSvg) {
        const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
        svg.setAttribute("width", "0");
        svg.setAttribute("height", "0");
        svg.style.cssText = "position:absolute;width:0;height:0;pointer-events:none;";
        const defs = document.createElementNS("http://www.w3.org/2000/svg", "defs");
        svg.appendChild(defs);
        document.body.appendChild(svg);
        this._cxSvg = defs;
      }
      const id = `vf_cx_${this._cxFilters.size + 1}`;
      const flt = document.createElementNS("http://www.w3.org/2000/svg", "filter");
      flt.setAttribute("id", id);
      flt.setAttribute("color-interpolation-filters", "sRGB");
      const mat = document.createElementNS("http://www.w3.org/2000/svg", "feColorMatrix");
      mat.setAttribute("type", "matrix");
      const vals = [
        rm, 0, 0, 0, ra / 255,
        0, gm, 0, 0, ga / 255,
        0, 0, bm, 0, ba / 255,
        0, 0, 0, am, aa / 255,
      ].map((v) => Number(v).toFixed(4)).join(" ");
      mat.setAttribute("values", vals);
      flt.appendChild(mat);
      this._cxSvg.appendChild(flt);
      this._cxFilters.set(key, id);
      return id;
    }

    _initStateMachines(project) {
      this._stateMachines = [];
      for (const sm of project.state_machines || []) {
        const values = {};
        for (const inp of sm.inputs || []) {
          if (inp.type === "bool") values[inp.name] = inp.default ? 1 : 0;
          else if (inp.type === "number") values[inp.name] = Number(inp.default) || 0;
        }
        const layerStates = (sm.layers || []).map((l) => ({
          current: l.initial_state,
          previous: null,
          blendElapsed: 0,
          blendDuration: 0,
        }));
        this._stateMachines.push({ def: sm, values, triggers: {}, layerStates });
      }
    }

    setInput(name, value) {
      const num = typeof value === "boolean" ? (value ? 1 : 0) : Number(value) || 0;
      for (const sm of this._stateMachines) {
        sm.values[name] = num;
      }
      this._stepStateMachines(0);
      if (!this.playing && this.project) this.drawAt(this.curTime);
    }

    fireTrigger(name) {
      for (const sm of this._stateMachines) {
        sm.triggers[name] = true;
      }
      this._stepStateMachines(0.016);
      if (!this.playing && this.project) this.drawAt(this.curTime);
    }

    getActiveStates() {
      const out = {};
      for (const sm of this._stateMachines) {
        for (let i = 0; i < (sm.def.layers || []).length; i++) {
          out[`${sm.def.id}.${sm.def.layers[i].name}`] = sm.layerStates[i]?.current || "";
        }
      }
      return out;
    }

    _evalSmNodeProps(sm, node) {
      const out = { ...(node.props || {}) };
      const bt = node.blend_tree;
      if (bt && Array.isArray(bt.stops) && bt.stops.length > 0) {
        const x = sm.values[bt.input] ?? 0;
        const stops = [...bt.stops].sort((a, b) => a.threshold - b.threshold);
        if (x <= stops[0].threshold) Object.assign(out, stops[0].props);
        else if (x >= stops[stops.length - 1].threshold) Object.assign(out, stops[stops.length - 1].props);
        else {
          for (let i = 0; i < stops.length - 1; i++) {
            const a = stops[i], b = stops[i + 1];
            if (x >= a.threshold && x <= b.threshold) {
              const t = (x - a.threshold) / Math.max(1e-6, b.threshold - a.threshold);
              const keys = new Set([...Object.keys(a.props || {}), ...Object.keys(b.props || {})]);
              for (const k of keys) {
                const v0 = a.props?.[k] ?? 0;
                const v1 = b.props?.[k] ?? v0;
                out[k] = v0 + (v1 - v0) * t;
              }
              break;
            }
          }
        }
      }
      return out;
    }

    _stepStateMachines(dt) {
      if (!this._stateMachines.length) return;
      for (const sm of this._stateMachines) {
        const layers = sm.def.layers || [];
        for (let i = 0; i < layers.length; i++) {
          const layer = layers[i];
          const st = sm.layerStates[i];
          let matched = null;
          for (const tr of layer.transitions || []) {
            if (tr.from !== "*" && tr.from !== st.current) continue;
            if (tr.to === st.current) continue;
            if (tr.trigger && !sm.triggers[tr.trigger]) continue;
            const ok = (tr.conditions || []).every((c) => {
              const v = sm.values[c.input] ?? 0;
              if (c.op === "eq") return Math.abs(v - c.value) < 1e-4;
              if (c.op === "ne") return Math.abs(v - c.value) >= 1e-4;
              if (c.op === "gt") return v > c.value;
              if (c.op === "gte") return v >= c.value;
              if (c.op === "lt") return v < c.value;
              if (c.op === "lte") return v <= c.value;
              return false;
            });
            if (ok) { matched = tr; break; }
          }
          if (matched) {
            st.previous = st.current;
            st.current = matched.to;
            st.blendElapsed = 0;
            st.blendDuration = Math.max(0, matched.blend_duration ?? 0.2);
          } else if (st.previous) {
            st.blendElapsed += dt;
            if (st.blendElapsed >= st.blendDuration) st.previous = null;
          }
          const curNode = (layer.states || []).find((s) => s.name === st.current);
          if (!curNode) continue;
          let props = this._evalSmNodeProps(sm, curNode);
          if (st.previous) {
            const prevNode = (layer.states || []).find((s) => s.name === st.previous);
            if (prevNode) {
              const rawT = st.blendDuration > 1e-5 ? Math.min(1, st.blendElapsed / st.blendDuration) : 1;
              const w = rawT * rawT * (3 - 2 * rawT);
              const prevProps = this._evalSmNodeProps(sm, prevNode);
              const merged = {};
              const keys = new Set([...Object.keys(prevProps), ...Object.keys(props)]);
              for (const k of keys) {
                const v0 = prevProps[k] ?? props[k] ?? 0;
                const v1 = props[k] ?? 0;
                merged[k] = v0 + (v1 - v0) * w;
              }
              props = merged;
            }
          }
          const target = curNode.target_layer || layer.name;
          const existing = this.propOverrides.get(target) || {};
          for (const [k, v] of Object.entries(props)) {
            existing[k] = layer.blend_mode === "additive" ? (existing[k] || 0) + v : v;
          }
          this.propOverrides.set(target, existing);
        }
        sm.triggers = {};
      }
    }

    /** Commercial Data Binding: maps host business data paths directly onto vector layers. */
    bindData(hostData) {
      this._hostData = hostData || {};
      const bindings = this.project?.data_bindings || [];
      for (const b of bindings) {
        let cur = this._hostData;
        for (const seg of String(b.source || "").split(".")) {
          if (cur == null) break;
          cur = cur[seg];
        }
        if (cur === undefined) continue;
        const scale = b.scale ?? 1;
        const offset = b.offset ?? 0;
        if (b.target_prop === "text") {
          let s = typeof cur === "number" ? String(Math.round((cur * scale + offset) * 100) / 100) : String(cur);
          if (b.format) s = b.format.replace("{}", s);
          this._textOverrides.set(b.target_layer, s);
          // Also patch live text layer content if present
          for (const sh of this.project?.shots || []) {
            for (const l of sh.layers || []) {
              if (l.id === b.target_layer && l.text) l.text.content = s;
            }
          }
        } else if (b.target_prop === "visible") {
          this.visOverrides.set(b.target_layer, Boolean(cur));
        } else if (typeof cur === "number") {
          const ov = this.propOverrides.get(b.target_layer) || {};
          ov[b.target_prop] = cur * scale + offset;
          this.propOverrides.set(b.target_layer, ov);
        }
      }
      if (!this.playing && this.project) this.drawAt(this.curTime);
    }

    getProfilerStats() {
      return {
        fps: this._prof.fps,
        frameMs: Math.round(this._prof.frameMs * 100) / 100,
        drawCalls: this._prof.drawCalls,
        cacheHits: this._prof.cacheHits,
        cacheMisses: this._prof.cacheMisses,
        activeLayers: this._prof.activeLayers,
        activeState: this.getActiveStates(),
        vars: { ...this.vars },
        eventLog: this._prof.eventLog.slice(-20),
      };
    }

    /** Extract embedded VF02 bytes from a `.vf.png` (`vf02` chunk) or `.vf.webp` (`VF02` RIFF chunk). */
    static extractVfFromLiveImage(arrayBuffer) {
      const bytes = arrayBuffer instanceof Uint8Array ? arrayBuffer : new Uint8Array(arrayBuffer);
      // PNG: 89 50 4E 47 0D 0A 1A 0A
      if (bytes.length >= 20 && bytes[0] === 0x89 && bytes[1] === 0x50 && bytes[2] === 0x4e && bytes[3] === 0x47) {
        const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
        let pos = 8;
        while (pos + 12 <= bytes.length) {
          const len = view.getUint32(pos, false);
          if (pos + 12 + len > bytes.length) break;
          if (bytes[pos + 4] === 0x76 && bytes[pos + 5] === 0x66 && bytes[pos + 6] === 0x30 && bytes[pos + 7] === 0x32) {
            return bytes.subarray(pos + 8, pos + 8 + len);
          }
          if (bytes[pos + 4] === 0x49 && bytes[pos + 5] === 0x45 && bytes[pos + 6] === 0x4e && bytes[pos + 7] === 0x44) break;
          pos += 12 + len;
        }
        return null;
      }
      // WebP: RIFF....WEBP
      if (bytes.length >= 20 && bytes[0] === 0x52 && bytes[1] === 0x49 && bytes[2] === 0x46 && bytes[3] === 0x46 &&
          bytes[8] === 0x57 && bytes[9] === 0x45 && bytes[10] === 0x42 && bytes[11] === 0x50) {
        const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
        let pos = 12;
        while (pos + 8 <= bytes.length) {
          const len = view.getUint32(pos + 4, true);
          if (pos + 8 + len > bytes.length) break;
          if (bytes[pos] === 0x56 && bytes[pos + 1] === 0x46 && bytes[pos + 2] === 0x30 && bytes[pos + 3] === 0x32) {
            return bytes.subarray(pos + 8, pos + 8 + len);
          }
          pos += 8 + len + (len & 1);
        }
      }
      return null;
    }

    /** Zero-decompression O(1) cover extractor for `.vf` (`VF02` with `0x02` flag) or `.vf.png`/`.vf.webp` live images. */
    static extractCover(arrayBuffer) {
      const bytes = arrayBuffer instanceof Uint8Array ? arrayBuffer : new Uint8Array(arrayBuffer);
      if (bytes.length >= 8 && bytes[0] === 0x89 && bytes[1] === 0x50 && bytes[2] === 0x4e && bytes[3] === 0x47) {
        const blob = new Blob([bytes], { type: "image/png" });
        return { mime: "image/png", bytes, blob, blobUrl: URL.createObjectURL(blob) };
      }
      if (bytes.length >= 12 && bytes[0] === 0x52 && bytes[1] === 0x49 && bytes[2] === 0x46 && bytes[3] === 0x46 &&
          bytes[8] === 0x57 && bytes[9] === 0x45 && bytes[10] === 0x42 && bytes[11] === 0x50) {
        const blob = new Blob([bytes], { type: "image/webp" });
        return { mime: "image/webp", bytes, blob, blobUrl: URL.createObjectURL(blob) };
      }
      if (bytes.length < 20 || bytes[0] !== 0x56 || bytes[1] !== 0x46 || bytes[2] !== 0x30 || bytes[3] !== 0x32) return null;
      if ((bytes[4] & 0x02) === 0) return null;
      const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
      let off = 20;
      if (off >= bytes.length) return null;
      const mlen = bytes[off++];
      if (off + mlen + 4 > bytes.length) return null;
      const mime = new TextDecoder().decode(bytes.subarray(off, off + mlen)) || "image/webp";
      off += mlen;
      const dlen = view.getUint32(off, true);
      off += 4;
      if (off + dlen > bytes.length) return null;
      const chunk = bytes.subarray(off, off + dlen);
      const blob = new Blob([chunk], { type: mime });
      return { mime, bytes: chunk, blob, blobUrl: URL.createObjectURL(blob) };
    }

    /** Pack a compact WebP cover (max 720px, q=0.76, ~6–12 KB) + VF02 scene into a Live Vector WebP (`.vf.webp`).
     *  Falls back to `.vf.png` only on browsers without WebP canvas encoding. */
    static async packLiveWebp(canvas, project, opts = {}) {
      const maxDim = opts.maxDim || 720;
      const quality = opts.quality || 0.76;
      const sw = canvas.width || 720, sh = canvas.height || 1280;
      const longest = Math.max(sw, sh);
      let targetCanvas = canvas;
      if (longest > maxDim) {
        const scale = maxDim / longest;
        const c = PLATFORM.createCanvas(Math.max(2, Math.round(sw * scale) & ~1), Math.max(2, Math.round(sh * scale) & ~1));
        if (c) {
          c.width = Math.max(2, Math.round(sw * scale) & ~1);
          c.height = Math.max(2, Math.round(sh * scale) & ~1);
          c.getContext("2d").drawImage(canvas, 0, 0, c.width, c.height);
          targetCanvas = c;
        }
      }
      const webpBlob = await new Promise((resolve) => targetCanvas.toBlob((b) => resolve(b), "image/webp", quality));
      if (!webpBlob || webpBlob.type !== "image/webp") {
        const pngBlob = await VectorFilmPlayer.packLivePng(targetCanvas, project, opts);
        return { blob: pngBlob, ext: "vf.png", mime: "image/png" };
      }
      const webpBytes = new Uint8Array(await webpBlob.arrayBuffer());
      const jsonBytes = new TextEncoder().encode(JSON.stringify(project));
      let payload = jsonBytes;
      let flags = 0x00;
      if (typeof CompressionStream !== "undefined") {
        const cs = new CompressionStream("deflate");
        const compBuf = await new Response(new Blob([jsonBytes]).stream().pipeThrough(cs)).arrayBuffer();
        payload = new Uint8Array(compBuf);
        flags = 0x01;
      }
      const w = Math.min(65535, project.canvas?.width || sw);
      const h = Math.min(65535, project.canvas?.height || sh);
      const fps = Math.round(Math.max(1, Math.min(240, opts.fps || 24)) * 100);
      const durMs = Math.round(Math.max(0.05, project.duration || 1) * 1000);
      const vf = new Uint8Array(20 + payload.length + 2);
      const dv = new DataView(vf.buffer);
      vf.set([0x56, 0x46, 0x30, 0x32, flags, 0], 0);
      dv.setUint16(6, w, true);
      dv.setUint16(8, h, true);
      dv.setUint16(10, fps, true);
      dv.setUint32(12, durMs, true);
      dv.setUint32(16, payload.length, true);
      vf.set(payload, 20);
      dv.setUint16(20 + payload.length, 0, true);

      const basePad = webpBytes.length & 1;
      const vfPad = vf.length & 1;
      const out = new Uint8Array(webpBytes.length + basePad + 8 + vf.length + vfPad);
      out.set(webpBytes, 0);
      const chunkOff = webpBytes.length + basePad;
      out.set([0x56, 0x46, 0x30, 0x32], chunkOff); // "VF02" RIFF chunk
      const oView = new DataView(out.buffer);
      oView.setUint32(chunkOff + 4, vf.length, true);
      out.set(vf, chunkOff + 8);
      oView.setUint32(4, out.length - 8, true); // update RIFF container size
      return { blob: new Blob([out], { type: "image/webp" }), ext: "vf.webp", mime: "image/webp" };
    }

    /** Pack a Canvas cover frame + VectorFilm project into a Live Vector Image (`.vf.png`) directly in browser! */
    static async packLivePng(canvas, project, opts = {}) {
      const pngBlob = await new Promise((resolve, reject) => {
        canvas.toBlob((b) => (b ? resolve(b) : reject(new Error("Canvas PNG capture failed"))), "image/png");
      });
      const pngBytes = new Uint8Array(await pngBlob.arrayBuffer());
      const jsonBytes = new TextEncoder().encode(JSON.stringify(project));
      let payload = jsonBytes;
      let flags = 0x00;
      if (typeof CompressionStream !== "undefined") {
        const cs = new CompressionStream("deflate");
        const compBuf = await new Response(new Blob([jsonBytes]).stream().pipeThrough(cs)).arrayBuffer();
        payload = new Uint8Array(compBuf);
        flags = 0x01;
      }
      const w = Math.min(65535, project.canvas?.width || canvas.width || 1280);
      const h = Math.min(65535, project.canvas?.height || canvas.height || 720);
      const fps = Math.round(Math.max(1, Math.min(240, opts.fps || 24)) * 100);
      const durMs = Math.round(Math.max(0.05, project.duration || 1) * 1000);
      const vf = new Uint8Array(20 + payload.length + 2);
      const dv = new DataView(vf.buffer);
      vf.set([0x56, 0x46, 0x30, 0x32, flags, 0], 0);
      dv.setUint16(6, w, true);
      dv.setUint16(8, h, true);
      dv.setUint16(10, fps, true);
      dv.setUint32(12, durMs, true);
      dv.setUint32(16, payload.length, true);
      vf.set(payload, 20);
      dv.setUint16(20 + payload.length, 0, true); // media_count = 0

      // Locate IEND chunk in PNG and inject valid CRC32 `vf02` ancillary chunk before IEND
      const pView = new DataView(pngBytes.buffer, pngBytes.byteOffset, pngBytes.byteLength);
      let pos = 8, iendPos = -1;
      while (pos + 12 <= pngBytes.length) {
        const len = pView.getUint32(pos, false);
        if (pngBytes[pos + 4] === 0x49 && pngBytes[pos + 5] === 0x45 && pngBytes[pos + 6] === 0x4e && pngBytes[pos + 7] === 0x44) {
          iendPos = pos; break;
        }
        pos += 12 + len;
      }
      if (iendPos < 0) throw new Error("Invalid PNG (missing IEND)");
      let crc = 0xffffffff;
      const typeBytes = [0x76, 0x66, 0x30, 0x32]; // "vf02"
      const feedCrc = (b) => {
        crc ^= b;
        for (let k = 0; k < 8; k++) crc = (crc & 1) ? ((crc >>> 1) ^ 0xedb88320) : (crc >>> 1);
      };
      for (const b of typeBytes) feedCrc(b);
      for (let i = 0; i < vf.length; i++) feedCrc(vf[i]);
      crc = (crc ^ 0xffffffff) >>> 0;

      const out = new Uint8Array(pngBytes.length + vf.length + 12);
      out.set(pngBytes.subarray(0, iendPos), 0);
      const oView = new DataView(out.buffer);
      oView.setUint32(iendPos, vf.length, false);
      out.set(typeBytes, iendPos + 4);
      out.set(vf, iendPos + 8);
      oView.setUint32(iendPos + 8 + vf.length, crc, false);
      out.set(pngBytes.subarray(iendPos), iendPos + 12 + vf.length);
      return new Blob([out], { type: "image/png" });
    }

    /** Decode a native VF01/VF02 `.vf` binary container (or `.vf.png`/`.vf.webp` live image), or fallback to UTF-8 JSON. */
    static async decodeVf(arrayBuffer) {
      const rawBytes = arrayBuffer instanceof Uint8Array ? arrayBuffer : new Uint8Array(arrayBuffer);
      const embedded = VectorFilmPlayer.extractVfFromLiveImage(rawBytes);
      const bytes = embedded || rawBytes;
      const isV1 = bytes.length >= 20 && bytes[0] === 0x56 && bytes[1] === 0x46 && bytes[2] === 0x30 && bytes[3] === 0x31;
      const isV2 = bytes.length >= 20 && bytes[0] === 0x56 && bytes[1] === 0x46 && bytes[2] === 0x30 && bytes[3] === 0x32;
      if (isV1 || isV2) {
        const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
        const flags = bytes[4];
        const payloadLen = view.getUint32(16, true);
        let offset = 20;
        let coverInfo = null;
        if (isV2 && (flags & 0x02) !== 0 && offset < bytes.length) {
          const mlen = bytes[offset++];
          const mime = new TextDecoder().decode(bytes.subarray(offset, offset + mlen)) || "image/webp";
          offset += mlen;
          const dlen = view.getUint32(offset, true);
          offset += 4;
          const cchunk = bytes.subarray(offset, offset + dlen);
          offset += dlen;
          coverInfo = { mime, blobUrl: URL.createObjectURL(new Blob([cchunk], { type: mime })) };
        }
        const payload = bytes.subarray(offset, offset + payloadLen);
        let text;
        if (flags & 0x01) {
          const ds = new DecompressionStream("deflate");
          const stream = new Blob([payload]).stream().pipeThrough(ds);
          text = await new Response(stream).text();
        } else {
          text = new TextDecoder().decode(payload);
        }
        const scene = JSON.parse(text);
        if (coverInfo) scene._vfCover = coverInfo;

        const mediaStart = offset + payloadLen;
        if (isV2 && mediaStart + 2 <= bytes.length) {
          let mOff = mediaStart;
          const mediaCount = view.getUint16(mOff, true);
          mOff += 2;
          if (mediaCount > 0) {
            const decoder = new TextDecoder();
            const blobUrls = new Array(mediaCount);
            for (let i = 0; i < mediaCount && mOff + 5 <= bytes.length; i++) {
              const mimeLen = bytes[mOff++];
              const mime = decoder.decode(bytes.subarray(mOff, mOff + mimeLen)) || "application/octet-stream";
              mOff += mimeLen;
              const dataLen = view.getUint32(mOff, true);
              mOff += 4;
              const chunk = bytes.subarray(mOff, mOff + dataLen);
              mOff += dataLen;
              blobUrls[i] = URL.createObjectURL(new Blob([chunk], { type: mime }));
            }
            const patchRefs = (node) => {
              if (!node || typeof node !== "object") return;
              if (Array.isArray(node)) {
                for (let i = 0; i < node.length; i++) {
                  if (typeof node[i] === "string" && node[i].startsWith("vf://")) {
                    const idx = Number(node[i].slice(5));
                    if (blobUrls[idx]) node[i] = blobUrls[idx];
                  } else {
                    patchRefs(node[i]);
                  }
                }
                return;
              }
              for (const k of Object.keys(node)) {
                const v = node[k];
                if (typeof v === "string" && v.startsWith("vf://")) {
                  const idx = Number(v.slice(5));
                  if (blobUrls[idx]) node[k] = blobUrls[idx];
                } else if (v && typeof v === "object") {
                  patchRefs(v);
                }
              }
            };
            patchRefs(scene);
          }

          // Decode optional VF_FLAG_PATH_POOL (0x04) Zlib-compressed binary Float32 Bezier bytecode pool!
          if ((flags & 0x04) !== 0 && mOff + 4 <= bytes.length) {
            const poolZLen = view.getUint32(mOff, true);
            mOff += 4;
            if (mOff + poolZLen <= bytes.length && typeof DecompressionStream !== "undefined") {
              const ds = new DecompressionStream("deflate");
              const rawPoolBuf = await new Response(new Blob([bytes.subarray(mOff, mOff + poolZLen)]).stream().pipeThrough(ds)).arrayBuffer();
              const rawPool = new Uint8Array(rawPoolBuf);
              const pv = new DataView(rawPool.buffer);
              if (rawPool.length >= 4) {
                const pCount = pv.getUint32(0, true);
                let pOff = 4;
                const compiled = new Map();
                for (let idx = 0; idx < pCount && pOff + 4 <= rawPool.length; idx++) {
                  const bLen = pv.getUint32(pOff, true);
                  pOff += 4;
                  if (pOff + bLen > rawPool.length) break;
                  const bc = rawPool.subarray(pOff, pOff + bLen);
                  pOff += bLen;
                  const { path2d, extent, bounds, evenOdd } = VectorFilmPlayer._decodePathBytecode(bc);
                  compiled.set(`vfp://${idx}`, { path2d, extent, bounds, evenOdd, bytecode: bc });
                }
                scene._vfCompiledPaths = compiled;
              }
            }
          }
        }
        return scene;
      }
      return JSON.parse(new TextDecoder().decode(bytes));
    }

    static configurePlatform(overrides = {}) {
      Object.assign(PLATFORM, overrides);
    }

    static _buildPath2DFromBytecode(bc, hostCanvas) {
      return VectorFilmPlayer._decodePathBytecode(bc, hostCanvas).path2d;
    }

    static _decodePathBytecode(bc, hostCanvas) {
      const p = PLATFORM.createPath2D(null, hostCanvas);
      const dv = new DataView(bc.buffer, bc.byteOffset, bc.byteLength);
      let i = 0, moveCount = 0, minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity;
      const track = (x, y) => {
        if (x < minX) minX = x;
        if (x > maxX) maxX = x;
        if (y < minY) minY = y;
        if (y > maxY) maxY = y;
      };
      while (i < bc.length) {
        const op = bc[i];
        if (op === 0x01 && i + 9 <= bc.length) {
          const x = dv.getFloat32(i + 1, true), y = dv.getFloat32(i + 5, true);
          if (p) p.moveTo(x, y);
          moveCount++;
          track(x, y);
          i += 9;
        } else if (op === 0x02 && i + 25 <= bc.length) {
          const c1x = dv.getFloat32(i + 1, true), c1y = dv.getFloat32(i + 5, true);
          const c2x = dv.getFloat32(i + 9, true), c2y = dv.getFloat32(i + 13, true);
          const x = dv.getFloat32(i + 17, true), y = dv.getFloat32(i + 21, true);
          if (p) p.bezierCurveTo(c1x, c1y, c2x, c2y, x, y);
          track(c1x, c1y); track(c2x, c2y); track(x, y);
          i += 25;
        } else if (op === 0x03) {
          if (p) p.closePath();
          i += 1;
        } else {
          break;
        }
      }
      const extent = isFinite(minX) ? Math.max(maxX - minX, maxY - minY) : 0;
      const bounds = isFinite(minX) ? [minX, minY, maxX, maxY] : null;
      return { path2d: p, extent, bounds, evenOdd: moveCount > 1 };
    }
  }

  if (root) root.VectorFilmPlayer = VectorFilmPlayer;
  if (typeof module !== "undefined" && module.exports) module.exports = { VectorFilmPlayer };
})(typeof globalThis !== "undefined" ? globalThis : (typeof window !== "undefined" ? window : this));

// VectorFilm Native H5 Web Component: <vf-player src="demo.vf" controls autoplay loop></vf-player>
// Decodes VF01 compact binary containers natively using browser DecompressionStream('deflate')
// with zero third-party dependencies. Requires `vectorfilm-player.js` (VectorFilmPlayer).

(function (root) {
  const VF_MAGIC_V1 = [0x56, 0x46, 0x30, 0x31]; // "VF01"
  const VF_MAGIC_V2 = [0x56, 0x46, 0x30, 0x32]; // "VF02"
  const VF_HEADER_LEN = 20;

  function patchVfMediaUrls(project, blobUrls) {
    if (!blobUrls || !blobUrls.length) return;
    const resolvePtr = (s) => {
      if (typeof s === "string" && s.startsWith("vf://")) {
        const idx = Number(s.slice(5));
        if (Number.isInteger(idx) && blobUrls[idx]) return blobUrls[idx];
      }
      return s;
    };
    if (Array.isArray(project.audio)) {
      for (const tr of project.audio) {
        if (tr && tr.source) tr.source = resolvePtr(tr.source);
      }
    }
    const patchLayers = (layers) => {
      if (!Array.isArray(layers)) return;
      for (const l of layers) {
        if (l?.image?.source) l.image.source = resolvePtr(l.image.source);
        if (l?.video?.source) l.video.source = resolvePtr(l.video.source);
      }
    };
    for (const sym of project.symbols || []) {
      for (const p of sym.parts || []) {
        if (p?.shape?.fill?.kind === "bitmap" && p.shape.fill.source) {
          p.shape.fill.source = resolvePtr(p.shape.fill.source);
        }
      }
      patchLayers(sym.layers);
    }
    for (const sh of project.shots || []) patchLayers(sh.layers);
  }

  async function decodeVfBuffer(buf) {
    const bytes = buf instanceof Uint8Array ? buf : new Uint8Array(buf);
    const isV1 =
      bytes.length >= VF_HEADER_LEN &&
      bytes[0] === VF_MAGIC_V1[0] &&
      bytes[1] === VF_MAGIC_V1[1] &&
      bytes[2] === VF_MAGIC_V1[2] &&
      bytes[3] === VF_MAGIC_V1[3];
    const isV2 =
      bytes.length >= VF_HEADER_LEN &&
      bytes[0] === VF_MAGIC_V2[0] &&
      bytes[1] === VF_MAGIC_V2[1] &&
      bytes[2] === VF_MAGIC_V2[2] &&
      bytes[3] === VF_MAGIC_V2[3];
    if (isV1 || isV2) {
      const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
      const flags = bytes[4];
      const payloadLen = view.getUint32(16, true);
      const payloadEnd = VF_HEADER_LEN + payloadLen;
      const payload = bytes.subarray(VF_HEADER_LEN, payloadEnd);
      let jsonBytes;
      if ((flags & 0x01) !== 0) {
        if (typeof DecompressionStream === "undefined") {
          throw new Error("Browser does not support native DecompressionStream('deflate')");
        }
        const ds = new DecompressionStream("deflate");
        const stream = new Blob([payload]).stream().pipeThrough(ds);
        const ab = await new Response(stream).arrayBuffer();
        jsonBytes = new Uint8Array(ab);
      } else {
        jsonBytes = payload;
      }
      const text = new TextDecoder("utf-8").decode(jsonBytes);
      const project = JSON.parse(text);

      // VF02 Zero-Base64 Raw Binary Media Table -> zero-copy Blob URLs!
      if (isV2 && payloadEnd + 2 <= bytes.length) {
        let pos = payloadEnd;
        const count = view.getUint16(pos, true);
        pos += 2;
        const dec = new TextDecoder("utf-8");
        const blobUrls = [];
        for (let i = 0; i < count && pos < bytes.length; i++) {
          const mimeLen = bytes[pos++];
          const mime = dec.decode(bytes.subarray(pos, pos + mimeLen));
          pos += mimeLen;
          if (pos + 4 > bytes.length) break;
          const dataLen = view.getUint32(pos, true);
          pos += 4;
          const slice = bytes.subarray(pos, pos + dataLen);
          pos += dataLen;
          blobUrls.push(URL.createObjectURL(new Blob([slice], { type: mime })));
        }
        patchVfMediaUrls(project, blobUrls);
      }
      return project;
    }
    // Fallback: plain JSON text
    const text = new TextDecoder("utf-8").decode(bytes);
    return JSON.parse(text);
  }

  function fmtTime(sec) {
    const s = Math.max(0, sec || 0);
    const m = Math.floor(s / 60);
    const r = Math.floor(s % 60);
    return `${m}:${r < 10 ? "0" : ""}${r}`;
  }

  class VfPlayerElement extends HTMLElement {
    static get observedAttributes() {
      return ["src", "controls", "autoplay", "loop", "muted"];
    }

    constructor() {
      super();
      this.attachShadow({ mode: "open" });
      this._player = null;
      this._duration = 1;
      this._curTime = 0;
      this._loaded = false;
      this._renderShell();
    }

    _renderShell() {
      this.shadowRoot.innerHTML = `
        <style>
          :host {
            display: block;
            position: relative;
            background: #090d16;
            border-radius: 10px;
            overflow: hidden;
            user-select: none;
            font-family: system-ui, -apple-system, sans-serif;
          }
          .stage {
            position: relative;
            width: 100%;
            height: 100%;
            min-height: 220px;
            display: flex;
            align-items: center;
            justify-content: center;
          }
          canvas {
            width: 100%;
            height: 100%;
            display: block;
            object-fit: contain;
          }
          .bar {
            position: absolute;
            left: 10px;
            right: 10px;
            bottom: 10px;
            display: flex;
            align-items: center;
            gap: 8px;
            padding: 6px 10px;
            border-radius: 8px;
            background: rgba(10, 14, 24, 0.78);
            backdrop-filter: blur(8px);
            color: #e2e8f0;
            font-size: 12px;
            opacity: 0;
            transition: opacity 0.2s ease;
          }
          .stage:hover .bar, .bar.paused { opacity: 1; }
          .bar.hidden { display: none; }
          button {
            border: 0;
            background: rgba(255, 255, 255, 0.1);
            color: #fff;
            border-radius: 6px;
            padding: 4px 8px;
            cursor: pointer;
            font-size: 12px;
          }
          button:hover { background: rgba(255, 255, 255, 0.22); }
          input[type="range"] {
            flex: 1;
            accent-color: #38bdf8;
            cursor: pointer;
          }
          .time { font-variant-numeric: tabular-nums; opacity: 0.85; min-width: 72px; text-align: center; }
        </style>
        <div class="stage">
          <canvas></canvas>
          <div class="bar paused">
            <button class="btn-play" title="Play/Pause">▶</button>
            <input class="scrub" type="range" min="0" max="1000" value="0" />
            <span class="time">0:00 / 0:00</span>
            <button class="btn-mute" title="Mute/Unmute">🔊</button>
            <button class="btn-fs" title="Fullscreen">⛶</button>
          </div>
        </div>
      `;

      this._stage = this.shadowRoot.querySelector(".stage");
      this._canvas = this.shadowRoot.querySelector("canvas");
      this._bar = this.shadowRoot.querySelector(".bar");
      this._btnPlay = this.shadowRoot.querySelector(".btn-play");
      this._scrub = this.shadowRoot.querySelector(".scrub");
      this._timeEl = this.shadowRoot.querySelector(".time");
      this._btnMute = this.shadowRoot.querySelector(".btn-mute");
      this._btnFs = this.shadowRoot.querySelector(".btn-fs");

      this._btnPlay.addEventListener("click", () => {
        if (!this._player) return;
        if (this._player.playing) this.pause();
        else this.play();
      });
      this._scrub.addEventListener("input", () => {
        if (!this._player) return;
        const frac = Number(this._scrub.value) / 1000;
        this.seek(frac * this._duration);
      });
      this._btnMute.addEventListener("click", () => {
        if (!this._player) return;
        const next = !this._player.muted;
        this._player.setMuted(next);
        this._btnMute.textContent = next ? "🔇" : "🔊";
      });
      this._btnFs.addEventListener("click", () => {
        if (document.fullscreenElement) document.exitFullscreen();
        else if (this.requestFullscreen) this.requestFullscreen();
      });

      // Optional drag-and-drop `.vf` file playback
      this.addEventListener("dragover", (e) => {
        if (this.hasAttribute("dropzone")) e.preventDefault();
      });
      this.addEventListener("drop", async (e) => {
        if (!this.hasAttribute("dropzone")) return;
        e.preventDefault();
        const file = e.dataTransfer && e.dataTransfer.files && e.dataTransfer.files[0];
        if (file) {
          const ab = await file.arrayBuffer();
          await this.loadBytes(new Uint8Array(ab));
          this.play();
        }
      });
    }

    connectedCallback() {
      this._syncControlsVisibility();
      const src = this.getAttribute("src");
      if (src) this.loadUrl(src);
    }

    attributeChangedCallback(name, oldVal, newVal) {
      if (oldVal === newVal) return;
      if (name === "src" && newVal && this.isConnected) {
        this.loadUrl(newVal);
      } else if (name === "controls") {
        this._syncControlsVisibility();
      } else if (name === "loop" && this._player) {
        this._player.loop = this.hasAttribute("loop");
      } else if (name === "muted" && this._player) {
        this._player.setMuted(this.hasAttribute("muted"));
      }
    }

    _syncControlsVisibility() {
      if (!this._bar) return;
      if (this.hasAttribute("controls")) this._bar.classList.remove("hidden");
      else this._bar.classList.add("hidden");
    }

    _ensurePlayer() {
      if (this._player) return this._player;
      const Cls = root.VectorFilmPlayer;
      if (!Cls) {
        throw new Error("VectorFilmPlayer not loaded. Include vectorfilm-player.js before vf-player.js.");
      }
      this._player = new Cls(this._canvas, (t, dur) => {
        this._curTime = t;
        this._duration = Math.max(0.05, dur || 1);
        this._scrub.value = String(Math.round((t / this._duration) * 1000));
        this._timeEl.textContent = `${fmtTime(t)} / ${fmtTime(this._duration)}`;
        const isPlaying = !!(this._player && this._player.playing);
        this._btnPlay.textContent = isPlaying ? "⏸" : "▶";
        this._bar.classList.toggle("paused", !isPlaying);
      });
      this._player.loop = this.hasAttribute("loop");
      if (this.hasAttribute("muted")) {
        this._player.setMuted(true);
        this._btnMute.textContent = "🔇";
      }
      return this._player;
    }

    async loadUrl(url) {
      const resp = await fetch(url);
      if (!resp.ok) throw new Error(`Failed to fetch ${url}: ${resp.status}`);
      const ab = await resp.arrayBuffer();
      await this.loadBytes(new Uint8Array(ab));
      if (this.hasAttribute("autoplay")) this.play();
    }

    async loadBytes(bytes) {
      const project = await decodeVfBuffer(bytes);
      const player = this._ensurePlayer();
      const cw = (project.canvas && project.canvas.width) || 1280;
      const ch = (project.canvas && project.canvas.height) || 720;
      this._canvas.width = cw;
      this._canvas.height = ch;
      if (!this.style.aspectRatio) {
        this.style.aspectRatio = `${cw} / ${ch}`;
      }
      player.load(project, 0);
      this._loaded = true;
      this.dispatchEvent(new CustomEvent("load", { detail: { project } }));
    }

    play() {
      if (!this._player || !this._loaded) return;
      this._player.play();
      this._btnPlay.textContent = "⏸";
      this._bar.classList.remove("paused");
    }

    pause() {
      if (!this._player) return;
      this._player.pause();
      this._btnPlay.textContent = "▶";
      this._bar.classList.add("paused");
    }

    seek(sec) {
      if (!this._player) return;
      this._player.seek(sec);
    }

    emit(eventName, payload) {
      if (!this._player) return;
      this._player.emitEvent(eventName, payload);
    }

    setVar(name, value) {
      if (!this._player) return;
      this._player.vars[name] = value;
      if (!this._player.playing && this._loaded) this._player.drawAt(this._player.curTime);
    }

    getVar(name) {
      return this._player ? this._player.vars[name] : undefined;
    }

    setInput(name, value) {
      if (this._player && this._player.setInput) this._player.setInput(name, value);
    }

    fireTrigger(name) {
      if (this._player && this._player.fireTrigger) this._player.fireTrigger(name);
    }

    bindData(data) {
      if (this._player && this._player.bindData) this._player.bindData(data);
    }

    setBusVolume(bus, volume) {
      if (this._player && this._player.setBusVolume) this._player.setBusVolume(bus, volume);
    }

    fadeBus(bus, targetVolume, durationSec) {
      if (this._player && this._player.fadeBus) this._player.fadeBus(bus, targetVolume, durationSec);
    }

    getProfilerStats() {
      return this._player && this._player.getProfilerStats ? this._player.getProfilerStats() : null;
    }
  }

  if (typeof customElements !== "undefined" && !customElements.get("vf-player")) {
    customElements.define("vf-player", VfPlayerElement);
  }

  if (root) {
    root.VectorFilmVF = { decode: decodeVfBuffer, VfPlayerElement };
  }
})(typeof globalThis !== "undefined" ? globalThis : window);

const VectorFilmPlayer = globalThis.VectorFilmPlayer;
const decodeVfBuffer = globalThis.VectorFilmVF && globalThis.VectorFilmVF.decode;
const VfPlayerElement = globalThis.VectorFilmVF && globalThis.VectorFilmVF.VfPlayerElement;
function registerVfPlayer(tagName = "vf-player") {
  if (typeof customElements !== "undefined" && VfPlayerElement && !customElements.get(tagName)) {
    customElements.define(tagName, VfPlayerElement);
  }
}
module.exports = { VectorFilmPlayer, decodeVfBuffer, VfPlayerElement, registerVfPlayer, default: VectorFilmPlayer };
