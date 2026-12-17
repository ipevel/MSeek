import { planStore } from "../state/plans";
import { zh } from "../zh";

export interface NodeSummary {
  mode: keyof typeof zh.modes;
  phase: keyof typeof zh.states;
  testing: boolean;
  progress: { done: number; total: number } | null;
  plan: string;
  groups: number;
  nodes: number;
}

export function planName() {
  const plan = planStore.plans().find(item => item.id === planStore.current());
  return !plan || plan.builtin ? zh.defaultPlan : plan.source?.name ?? plan.name;
}

export function nodeSummary(view: NodeSummary) {
  const running = view.progress && view.progress.done < view.progress.total;
  const progress = running ? zh.testingAll(view.progress!.done, view.progress!.total) : zh.measuring;
  const smart = view.mode === "smart";
  return [
    zh.modes[view.mode],
    view.testing ? progress : zh.states[view.phase],
    smart ? view.plan : "",
    smart ? zh.groupCount(view.groups) : "",
    view.mode === "direct" ? "" : zh.count(view.nodes),
  ].filter(Boolean).join(" · ");
}
