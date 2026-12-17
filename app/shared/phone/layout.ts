import { cleanup, host, signal } from "nsh";

export const railWidth = 96;
export const listWidth = 360;
export const paneGap = 24;
export const panelGap = 12;
export const detailWidth = 960;

export interface Fold { axis: "vertical" | "horizontal"; at: number; half: boolean }

export const fold = signal<Fold | null>(null);

export function followPosture() {
  if (!host.available()) return;
  const take = (data: Fold | null) => fold.set(data && (data.axis === "vertical" || data.axis === "horizontal") ? data : null);
  cleanup(host.on<Fold | null>("posture", take));
  host.call<Fold | null>("posture").then(take).catch(() => {});
}

export interface WindowLayout {
  rail: boolean;
  panes: boolean;
  split: number | null;
  tabletop: number | null;
  short: boolean;
}

export function windowLayout(width: number, height: number, at: Fold | null): WindowLayout {
  const short = height < 480;
  const rail = width >= 600 || short;
  const down = at?.axis === "vertical" ? at : null;
  const lead = rail ? railWidth : 0;
  const splits = !!down && down.at - lead >= 280 && width - down.at >= 300;
  const panes = width >= 840 || (splits && !!down?.half && width >= 600);
  const across = at?.axis === "horizontal" && at.half && at.at > 200 && height - at.at > 200 ? at.at : null;
  return { rail, panes, split: panes && splits ? down!.at : null, tabletop: across, short };
}
