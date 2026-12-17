import { business } from "../../live";
import { liveKernel } from "./live";
import { signal, type Signal } from "nsh";
import { os, type Crumb } from "../../../ui/Desktop";
import type { IconName } from "../../../ui/icons";
import type { DesktopApp } from "../app";
import { t } from "./strings";

export const routes = ["about", "notes", "licences", "latency", "dns", "tcp", "udp", "front", "updates", "diagnostics", "reset"] as const;
export type SettingsRoute = typeof routes[number];

export type SettingsSection = "general" | "connection" | "advanced";
const sections = new WeakMap<DesktopApp, Signal<SettingsSection>>();
export function sectionOf(app: DesktopApp) {
  let section = sections.get(app);
  if (!section) {
    section = signal<SettingsSection>("general");
    sections.set(app, section);
  }
  return section;
}

export function crumbs(app: DesktopApp, ...between: { label: string; depth: number }[]): Crumb[] {
  const nav = app.navs[5];
  return [{ label: t.title, onPress: () => nav.popTo(1) }, ...between.map(crumb => ({ label: crumb.label, onPress: () => nav.popTo(crumb.depth) }))];
}

export const kernel = () => business() ? liveKernel() ?? "—" : "mseek-v1.0.1";

export const card = (name: IconName) => os === "windows" ? name : undefined;
export const glyph = (name: IconName) => os === "macos" ? undefined : name;

export const rowButton = os === "macos" ? "small" as const : "medium" as const;

export const language = (app: DesktopApp) => app.settings.prefs().language;
