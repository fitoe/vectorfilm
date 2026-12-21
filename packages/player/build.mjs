import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const rootDir = path.resolve(__dirname, "../..");
const runtimeDir = path.join(rootDir, "runtime");
const distDir = path.join(__dirname, "dist");

fs.mkdirSync(distDir, { recursive: true });

const coreSrc = fs.readFileSync(path.join(runtimeDir, "vectorfilm-player.js"), "utf8");
const wcSrc = fs.readFileSync(path.join(runtimeDir, "vf-player.js"), "utf8");

const banner = `/*! @vectorfilm/player v0.4.0 | MIT OR Apache-2.0 | https://fitoe.github.io/vectorfilm/ */\n`;

// 1. Single-file IIFE bundle for <script> / CDN (jsDelivr / unpkg)
const iifeBundle = `${banner}${coreSrc}\n${wcSrc}\n`;
fs.writeFileSync(path.join(distDir, "vf-player.bundle.js"), iifeBundle, "utf8");

// 2. ESM entry
const esmEntry = `${banner}${coreSrc}
${wcSrc}
export const VectorFilmPlayer = globalThis.VectorFilmPlayer;
export const decodeVfBuffer = globalThis.VectorFilmVF && globalThis.VectorFilmVF.decode;
export const VfPlayerElement = globalThis.VectorFilmVF && globalThis.VectorFilmVF.VfPlayerElement;
export function registerVfPlayer(tagName = "vf-player") {
  if (typeof customElements !== "undefined" && VfPlayerElement && !customElements.get(tagName)) {
    customElements.define(tagName, VfPlayerElement);
  }
}
export default VectorFilmPlayer;
`;
fs.writeFileSync(path.join(distDir, "index.mjs"), esmEntry, "utf8");

// 3. CommonJS entry
const cjsEntry = `${banner}${coreSrc}
${wcSrc}
const VectorFilmPlayer = globalThis.VectorFilmPlayer;
const decodeVfBuffer = globalThis.VectorFilmVF && globalThis.VectorFilmVF.decode;
const VfPlayerElement = globalThis.VectorFilmVF && globalThis.VectorFilmVF.VfPlayerElement;
function registerVfPlayer(tagName = "vf-player") {
  if (typeof customElements !== "undefined" && VfPlayerElement && !customElements.get(tagName)) {
    customElements.define(tagName, VfPlayerElement);
  }
}
module.exports = { VectorFilmPlayer, decodeVfBuffer, VfPlayerElement, registerVfPlayer, default: VectorFilmPlayer };
`;
fs.writeFileSync(path.join(distDir, "index.cjs"), cjsEntry, "utf8");

// 4. TypeScript definitions
const indexDts = `export interface VfEventDetail {
  event: string;
  payload?: unknown;
}

export interface VfProfilerStats {
  fps: number;
  frameMs: number;
  drawCalls: number;
  cacheHits: number;
  cacheMisses: number;
  activeLayers: number;
  activeState: Record<string, string>;
}

export declare class VectorFilmPlayer {
  constructor(canvas: HTMLCanvasElement, options?: {
    autoplay?: boolean;
    loop?: boolean;
    fps?: number;
    debug?: boolean;
    onTime?: (t: number) => void;
    onEvent?: (detail: VfEventDetail) => void;
  });
  vars: Record<string, unknown>;
  playing: boolean;
  curTime: number;
  load(project: Record<string, unknown>, startTime?: number): void;
  play(): void;
  pause(): void;
  toggle(): boolean;
  seek(sec: number): void;
  resize(): void;
  setMuted(muted: boolean): boolean;
  setVolume(volume: number): number;
  unlockAudio(): Promise<boolean>;
  setPlaybackRate(rate: number): number;
  setLoop(on: boolean): boolean;
  stepShot(delta: number): void;
  drawAt(sec: number): void;
  exportFrame(opts?: { time?: number; width?: number; height?: number }): Promise<{ blob: Blob; ext: "png"; mimeType: string }>;
  exportVideo(opts?: { fps?: number; bitrate?: number; audioBitrate?: number; width?: number; height?: number; includeAudio?: boolean; preferFormat?: "mp4" | "webm"; signal?: AbortSignal; onProgress?: (ratio: number) => void }): Promise<{ blob: Blob; ext: string; mimeType: string }>;
  exportMp4WebCodecs(opts?: { fps?: number; bitrate?: number; audioBitrate?: number; qp?: number; width?: number; height?: number; includeAudio?: boolean; signal?: AbortSignal; onProgress?: (ratio: number, message?: string) => void }): Promise<{ blob: Blob; ext: "mp4"; mimeType: string; engine: "webcodecs" } | null>;
  export(opts?: { format?: "mp4" | "webm" | "png" | "vf"; fps?: number; bitrate?: number; audioBitrate?: number; qp?: number; width?: number; height?: number; includeAudio?: boolean; vfUrl?: string; vfBlob?: Blob; signal?: AbortSignal; onProgress?: (ratio: number, message?: string) => void }): Promise<{ blob: Blob; ext: string; mimeType: string; engine?: string }>;
  static downloadBlob(blob: Blob, filename: string): void;
  emitEvent(name: string, payload?: unknown): void;
  setInput(name: string, value: boolean | number): void;
  fireTrigger(name: string): void;
  bindData(data: Record<string, unknown>): void;
  setBusVolume(bus: "bgm" | "sfx" | "voice", volume: number): void;
  fadeBus(bus: "bgm" | "sfx" | "voice", targetVolume: number, durationSec: number): void;
  getProfilerStats(): VfProfilerStats;
  destroy(): void;
}

export declare function decodeVfBuffer(buf: ArrayBuffer | Uint8Array): Promise<Record<string, unknown>>;

export declare class VfPlayerElement extends HTMLElement {
  src: string | null;
  loadUrl(url: string): Promise<void>;
  loadBytes(bytes: ArrayBuffer | Uint8Array): Promise<void>;
  play(): void;
  pause(): void;
  seek(sec: number): void;
  emit(eventName: string, payload?: unknown): void;
  setVar(name: string, value: unknown): void;
  getVar(name: string): unknown;
  setInput(name: string, value: boolean | number): void;
  fireTrigger(name: string): void;
  bindData(data: Record<string, unknown>): void;
  setBusVolume(bus: "bgm" | "sfx" | "voice", volume: number): void;
  fadeBus(bus: "bgm" | "sfx" | "voice", targetVolume: number, durationSec: number): void;
  getProfilerStats(): VfProfilerStats | null;
}

export declare function registerVfPlayer(tagName?: string): void;
export default VectorFilmPlayer;

declare global {
  interface HTMLElementTagNameMap {
    "vf-player": VfPlayerElement;
  }
}
`;
fs.writeFileSync(path.join(distDir, "index.d.ts"), indexDts, "utf8");

// 5. React wrapper (@vectorfilm/player/react)
const reactMjs = `import React, { useEffect, useRef, forwardRef, useImperativeHandle } from "react";
import "./index.mjs";

export const VfPlayer = forwardRef(function VfPlayer(
  { src, controls = true, autoplay = false, loop = true, vars, data, inputs, onEvent, onLoad, className, style },
  ref
) {
  const elRef = useRef(null);
  useImperativeHandle(ref, () => elRef.current, []);

  useEffect(() => {
    const el = elRef.current;
    if (!el) return;
    const handleEvent = (e) => onEvent && onEvent(e.detail, e);
    const handleLoad = (e) => onLoad && onLoad(e.detail, e);
    el.addEventListener("vf-event", handleEvent);
    el.addEventListener("load", handleLoad);
    return () => {
      el.removeEventListener("vf-event", handleEvent);
      el.removeEventListener("load", handleLoad);
    };
  }, [onEvent, onLoad]);

  useEffect(() => {
    const el = elRef.current;
    if (!el || !vars) return;
    for (const [k, v] of Object.entries(vars)) el.setVar(k, v);
  }, [vars]);

  useEffect(() => {
    const el = elRef.current;
    if (!el || !data || typeof el.bindData !== "function") return;
    el.bindData(data);
  }, [data]);

  useEffect(() => {
    const el = elRef.current;
    if (!el || !inputs || typeof el.setInput !== "function") return;
    for (const [k, v] of Object.entries(inputs)) el.setInput(k, v);
  }, [inputs]);

  return React.createElement("vf-player", {
    ref: elRef,
    src,
    controls: controls ? "" : undefined,
    autoplay: autoplay ? "" : undefined,
    loop: loop ? "" : undefined,
    class: className,
    style,
  });
});

export default VfPlayer;
`;
fs.writeFileSync(path.join(distDir, "react.mjs"), reactMjs, "utf8");

const reactDts = `import type { CSSProperties, ForwardRefExoticComponent, RefAttributes } from "react";
import type { VfEventDetail, VfPlayerElement } from "./index.d.ts";

export interface VfPlayerProps {
  src: string;
  controls?: boolean;
  autoplay?: boolean;
  loop?: boolean;
  vars?: Record<string, unknown>;
  data?: Record<string, unknown>;
  inputs?: Record<string, boolean | number>;
  onEvent?: (detail: VfEventDetail, rawEvent: CustomEvent<VfEventDetail>) => void;
  onLoad?: (detail: { project: Record<string, unknown> }, rawEvent: CustomEvent) => void;
  className?: string;
  style?: CSSProperties;
}

export declare const VfPlayer: ForwardRefExoticComponent<VfPlayerProps & RefAttributes<VfPlayerElement>>;
export default VfPlayer;
`;
fs.writeFileSync(path.join(distDir, "react.d.ts"), reactDts, "utf8");

// 6. Vue 3 wrapper (@vectorfilm/player/vue)
const vueMjs = `import { defineComponent, h, ref, watch, onMounted, onBeforeUnmount } from "vue";
import "./index.mjs";

export const VfPlayer = defineComponent({
  name: "VfPlayer",
  props: {
    src: { type: String, required: true },
    controls: { type: Boolean, default: true },
    autoplay: { type: Boolean, default: false },
    loop: { type: Boolean, default: true },
    data: { type: Object, default: null },
    inputs: { type: Object, default: null },
  },
  emits: ["vf-event", "load"],
  setup(props, { emit, expose }) {
    const elRef = ref(null);
    const onVfEvent = (e) => emit("vf-event", e.detail);
    const onLoad = (e) => emit("load", e.detail);

    onMounted(() => {
      const el = elRef.value;
      if (!el) return;
      el.addEventListener("vf-event", onVfEvent);
      el.addEventListener("load", onLoad);
      if (props.data && el.bindData) el.bindData(props.data);
      if (props.inputs && el.setInput) {
        for (const [k, v] of Object.entries(props.inputs)) el.setInput(k, v);
      }
    });

    onBeforeUnmount(() => {
      const el = elRef.value;
      if (!el) return;
      el.removeEventListener("vf-event", onVfEvent);
      el.removeEventListener("load", onLoad);
    });

    watch(() => props.data, (val) => {
      if (val && elRef.value && elRef.value.bindData) elRef.value.bindData(val);
    }, { deep: true });

    watch(() => props.inputs, (val) => {
      if (val && elRef.value && elRef.value.setInput) {
        for (const [k, v] of Object.entries(val)) elRef.value.setInput(k, v);
      }
    }, { deep: true });

    expose({ element: elRef });

    return () =>
      h("vf-player", {
        ref: elRef,
        src: props.src,
        controls: props.controls ? "" : undefined,
        autoplay: props.autoplay ? "" : undefined,
        loop: props.loop ? "" : undefined,
      });
  },
});

export default VfPlayer;
`;
fs.writeFileSync(path.join(distDir, "vue.mjs"), vueMjs, "utf8");

const vueDts = `import type { DefineComponent } from "vue";
export declare const VfPlayer: DefineComponent<{
  src: string;
  controls?: boolean;
  autoplay?: boolean;
  loop?: boolean;
  data?: Record<string, unknown>;
  inputs?: Record<string, boolean | number>;
}>;
export default VfPlayer;
`;
fs.writeFileSync(path.join(distDir, "vue.d.ts"), vueDts, "utf8");

console.log(
  `Built @vectorfilm/player -> dist/vf-player.bundle.js (${(iifeBundle.length / 1024).toFixed(1)} KB), index.mjs, index.cjs, react.mjs, vue.mjs, *.d.ts`
);
