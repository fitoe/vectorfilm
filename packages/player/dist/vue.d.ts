import type { DefineComponent } from "vue";
export declare const VfPlayer: DefineComponent<{
  src: string;
  controls?: boolean;
  autoplay?: boolean;
  loop?: boolean;
  data?: Record<string, unknown>;
  inputs?: Record<string, boolean | number>;
}>;
export default VfPlayer;
