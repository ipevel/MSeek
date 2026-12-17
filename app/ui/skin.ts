export interface Skin {
  panel: number;
  card: number;
  radius: number;
  control: number;
  row: number;
  segment: number;
  action: number;
  title: number;
  rail?: boolean;
  mapZoom: number;
  band: number;
  insetX: number;
  insetY: number;
  glass?: boolean;
  mobile?: boolean;
  fluent?: boolean;
  header?: boolean;
}

export const feedback = "hover:bg-foreground/5 active:bg-foreground/10 focus-visible:ring-2 focus-visible:ring-ring transition-colors duration-150 motion-reduce:transition-none";

export type Platform = "android" | "linux" | "macos" | "windows";
