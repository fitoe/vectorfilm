export interface VfNodeProps {
  id?: string;
  x?: number;
  y?: number;
  width?: number;
  height?: number;
  rotation?: number;
  cornerRadius?: number;
  fill?: string | null;
  stroke?: string | null;
  strokeWidth?: number;
  opacity?: number;
  shadow?: { x?: number; y?: number; blur?: number; color?: string } | null;
  editable?: boolean;
  hittable?: boolean;
  visible?: boolean;
  d?: string;
  text?: string;
  fontSize?: number;
}

export class VfNode {
  constructor(tag: string, props?: VfNodeProps);
  on(event: 'tap' | 'drag' | string, fn: (ev: { x: number; y: number; target: VfNode }) => void): this;
  set(patch: Partial<VfNodeProps>): this;
  getBounds(): [number, number, number, number];
}

export class Rect extends VfNode { constructor(props?: VfNodeProps); }
export class Ellipse extends VfNode { constructor(props?: VfNodeProps); }
export class Path extends VfNode { constructor(props?: VfNodeProps); }
export class Text extends VfNode { constructor(props?: VfNodeProps); }

export class VfCanvas {
  constructor(canvas: HTMLCanvasElement, options?: { width?: number; height?: number; background?: string });
  add(node: VfNode): this;
  remove(node: VfNode): this;
  pickAt(x: number, y: number): VfNode | null;
  pickBox(x0: number, y0: number, x1: number, y1: number): VfNode[];
  markDirty(): void;
  render(): void;
}
