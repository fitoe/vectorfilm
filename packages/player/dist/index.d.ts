export interface VfEventDetail {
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
