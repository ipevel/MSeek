import { platform } from "nsh";
import { Haptics } from "nsh/mobile";

const touch = platform.os === "ios" || platform.os === "android";

export const feel = {
  select: () => { if (touch) Haptics.selection(); },
  tap: (style: "light" | "medium" | "heavy" | "soft" | "rigid" = "light") => { if (touch) Haptics.impact(style); },
  done: (kind: "success" | "warning" | "error" = "success") => { if (touch) Haptics.notification(kind); },
};
