import { host, platform, setTheme } from "nsh";
import linuxApp from "../linux/nsh.json";
import windowsApp from "../windows/nsh.json";
import macosApp from "../macos/nsh.json";

export type Look = "macos" | "windows" | "linux";
const asked = host.params.look;
export const look: Look = asked === "windows" || asked === "linux" || asked === "macos" ? asked
  : platform.os === "windows" ? "windows" : platform.os === "linux" ? "linux" : "macos";
export const desktopName = { linux: linuxApp, windows: windowsApp, macos: macosApp }[look].name;
if (look !== platform.os && (platform.os === "macos" || platform.os === "windows" || platform.os === "linux")) {
  setTheme({ cssVars: { linux: linuxApp, windows: windowsApp, macos: macosApp }[look].theme.cssVars });
}
