/**
 * @vectorfilm/plugin-miniprogram
 * WeChat (wx) & Douyin (tt) MiniProgram Canvas 2D runtime component for VectorFilm.
 */

function getMiniProgramApi() {
  if (typeof wx !== 'undefined' && wx && typeof wx.request === 'function') return wx;
  if (typeof tt !== 'undefined' && tt && typeof tt.request === 'function') return tt;
  return null;
}

function fetchScene(url) {
  return new Promise((resolve, reject) => {
    const api = getMiniProgramApi();
    if (!api) {
      reject(new Error('MiniProgram runtime (wx/tt) not detected'));
      return;
    }
    const isBinary = /\.vf(\?|$)/i.test(url);
    api.request({
      url,
      method: 'GET',
      responseType: isBinary ? 'arraybuffer' : 'text',
      dataType: isBinary ? 'other' : 'json',
      success(res) {
        if (res.statusCode >= 200 && res.statusCode < 300) {
          resolve(res.data);
        } else {
          reject(new Error(`HTTP ${res.statusCode} while fetching ${url}`));
        }
      },
      fail(err) {
        reject(err);
      }
    });
  });
}

function parseProjectPayload(payload) {
  if (payload && typeof payload === 'object' && !(payload instanceof ArrayBuffer)) {
    return payload;
  }
  if (typeof payload === 'string') {
    return JSON.parse(payload);
  }
  if (payload instanceof ArrayBuffer) {
    const bytes = new Uint8Array(payload);
    // Check VF02 magic header ("VF02")
    if (bytes.length >= 4 && bytes[0] === 0x56 && bytes[1] === 0x46 && bytes[2] === 0x30 && bytes[3] === 0x32) {
      return { __vfBinary: true, bytes };
    }
    let str = '';
    for (let i = 0; i < bytes.length; i++) str += String.fromCharCode(bytes[i]);
    return JSON.parse(str);
  }
  throw new Error('Unsupported VectorFilm payload format');
}

function drawSceneFrame(ctx, project, timeSec, width, height) {
  ctx.clearRect(0, 0, width, height);
  const bg = (project && project.background) || '#0f172a';
  ctx.fillStyle = bg;
  ctx.fillRect(0, 0, width, height);

  if (!project || !Array.isArray(project.scenes) || project.scenes.length === 0) return;
  const scene = project.scenes[0];
  const scaleX = width / (project.width || width || 1);
  const scaleY = height / (project.height || height || 1);

  ctx.save();
  ctx.scale(scaleX, scaleY);

  const symbols = project.symbols || {};
  const layers = Array.isArray(scene.layers) ? scene.layers : [];
  for (let i = 0; i < layers.length; i++) {
    const layer = layers[i];
    if (layer.visible === false) continue;
    const t = layer.transform || {};
    const x = t.x || 0;
    const y = t.y || 0;
    const rot = ((t.rotation || 0) * Math.PI) / 180;
    const sx = t.scale_x != null ? t.scale_x : 1;
    const sy = t.scale_y != null ? t.scale_y : 1;
    const opacity = t.opacity != null ? t.opacity : 1;

    ctx.save();
    ctx.globalAlpha = opacity;
    ctx.translate(x, y);
    ctx.rotate(rot);
    ctx.scale(sx, sy);

    const sym = layer.symbol ? symbols[layer.symbol] : null;
    if (sym && Array.isArray(sym.shapes)) {
      for (let j = 0; j < sym.shapes.length; j++) {
        const sh = sym.shapes[j];
        if (sh.fill && sh.fill.color) {
          ctx.fillStyle = sh.fill.color;
        }
        if (sh.kind === 'Rect' || (sh.rect && typeof sh.rect.w === 'number')) {
          const r = sh.rect || sh;
          ctx.fillRect(r.x || 0, r.y || 0, r.w || r.width || 0, r.h || r.height || 0);
        } else if (sh.kind === 'Ellipse' || (sh.ellipse && typeof sh.ellipse.rx === 'number')) {
          const e = sh.ellipse || sh;
          ctx.beginPath();
          ctx.ellipse(e.cx || 0, e.cy || 0, Math.abs(e.rx || 0), Math.abs(e.ry || 0), 0, 0, Math.PI * 2);
          ctx.fill();
        }
      }
    }
    ctx.restore();
  }
  ctx.restore();
}

function createMiniProgramPlayer(canvas, project, options) {
  const opts = options || {};
  const ctx = canvas.getContext('2d');
  const dpr = opts.dpr || 1;
  const width = opts.width || 375;
  const height = opts.height || 240;

  canvas.width = Math.round(width * dpr);
  canvas.height = Math.round(height * dpr);
  ctx.scale(dpr, dpr);

  let playing = opts.autoplay !== false;
  let currentTime = 0;
  let lastTs = 0;
  let rafId = null;
  const duration = (project && project.scenes && project.scenes[0] && project.scenes[0].duration) || 5.0;

  function tick(ts) {
    if (!playing) return;
    if (!lastTs) lastTs = ts;
    const dt = Math.min(0.1, (ts - lastTs) / 1000);
    lastTs = ts;
    currentTime += dt;
    if (currentTime > duration) {
      currentTime = opts.loop !== false ? currentTime % duration : duration;
    }
    drawSceneFrame(ctx, project, currentTime, width, height);
    rafId = canvas.requestAnimationFrame(tick);
  }

  drawSceneFrame(ctx, project, currentTime, width, height);
  if (playing) rafId = canvas.requestAnimationFrame(tick);

  return {
    play() {
      if (playing) return;
      playing = true;
      lastTs = 0;
      rafId = canvas.requestAnimationFrame(tick);
    },
    pause() {
      playing = false;
      if (rafId && typeof canvas.cancelAnimationFrame === 'function') {
        canvas.cancelAnimationFrame(rafId);
      }
      rafId = null;
    },
    seek(sec) {
      currentTime = Math.max(0, Math.min(duration, Number(sec) || 0));
      drawSceneFrame(ctx, project, currentTime, width, height);
    },
    destroy() {
      this.pause();
    }
  };
}

if (typeof Component === 'function') {
  Component({
    properties: {
      src: { type: String, value: '' },
      width: { type: Number, value: 375 },
      height: { type: Number, value: 240 },
      autoplay: { type: Boolean, value: true },
      loop: { type: Boolean, value: true }
    },
    lifetimes: {
      ready() {
        this._initCanvas();
      },
      detached() {
        if (this._player) this._player.destroy();
      }
    },
    methods: {
      _initCanvas() {
        const api = getMiniProgramApi();
        const dpr = api && api.getSystemInfoSync ? api.getSystemInfoSync().pixelRatio || 1 : 1;
        const query = this.createSelectorQuery();
        query.select('#vf-canvas').fields({ node: true, size: true }).exec(async (res) => {
          if (!res || !res[0] || !res[0].node) return;
          const canvas = res[0].node;
          if (!this.data.src) return;
          try {
            const raw = await fetchScene(this.data.src);
            const project = parseProjectPayload(raw);
            this._player = createMiniProgramPlayer(canvas, project, {
              width: this.data.width,
              height: this.data.height,
              dpr,
              autoplay: this.data.autoplay,
              loop: this.data.loop
            });
            this.triggerEvent('ready', { project });
          } catch (err) {
            this.triggerEvent('error', { message: err && err.message ? err.message : String(err) });
          }
        });
      },
      onTouchStart(e) {
        this.triggerEvent('vfpointerdown', e.touches && e.touches[0] ? e.touches[0] : {});
      },
      onTouchMove(e) {
        this.triggerEvent('vfpointermove', e.touches && e.touches[0] ? e.touches[0] : {});
      },
      onTouchEnd(e) {
        this.triggerEvent('vfpointerup', e.changedTouches && e.changedTouches[0] ? e.changedTouches[0] : {});
      }
    }
  });
}

module.exports = {
  getMiniProgramApi,
  fetchScene,
  parseProjectPayload,
  drawSceneFrame,
  createMiniProgramPlayer
};
