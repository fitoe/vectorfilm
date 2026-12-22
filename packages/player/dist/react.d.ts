import type { CSSProperties, ForwardRefExoticComponent, RefAttributes } from "react";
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
