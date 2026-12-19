export interface VectorFilmController {
  play(): void;
  pause(): void;
  seek(sec: number): void;
  isPlaying(): boolean;
  getTime(): number;
  evaluateAt(sec: number): { time: number; layers: unknown[] };
  destroy(): void;
}

export function getNativeModule(): Record<string, unknown> | null;
export function createController(sceneJson: string | Record<string, unknown>): VectorFilmController;
