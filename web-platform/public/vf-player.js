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
