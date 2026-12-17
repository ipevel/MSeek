import { utf8Size } from "../traffic";
import { computed, signal, effect } from "nsh";
import type { Plans } from "../api/types";
import { business, whenLive } from "../live";
import { samples } from "../samples";
import { subscriptionGroups, subscriptionRules } from "../fixtures/rules";
import { templateGroups, templateRules, templateVersion } from "../fixtures/template.generated";
import type { TemplateGroup, TemplateRule } from "../fixtures/template.generated";
import { shown } from "../strings/feedback";
import { subscriptionStrings } from "../strings/subscriptions";
import { profileView } from "./subscriptions";
import { blankOf, blankSource, templateSource } from "./planSources";

export type Group = TemplateGroup & {
  members?: { name?: { mode: string; pattern: string }; nodes?: { source: string; name: string }[]; node_order?: { name: string; after: number }[]; regions?: string[]; sources?: string[]; exclude?: { mode: string; pattern: string } };
  settings?: Record<string, unknown>;
};
export type Rule = TemplateRule;
export interface Plan { id: string; name: string; builtin: boolean; groups: Group[]; rules: Rule[];
  updated?: number;
  source?: { id: string; name: string } | null;
  readOnly?: boolean }

export const outbounds = ["DIRECT", "REJECT"];

const copy = <T>(value: T): T => JSON.parse(JSON.stringify(value)) as T;

function sampleExtracted(): Plan {
  const name = () => subscriptionStrings[shown()].names[0];
  return {
    id: "main-rules", get name() { return name(); }, builtin: false, readOnly: true, updated: Math.floor(Date.now() / 1000) - 2 * 3600,
    source: { id: "main", get name() { return name(); } },
    groups: subscriptionGroups.map(group => ({ ...group, options: [...group.options] })),
    rules: subscriptionRules.map(([line, target]) => {
      const [kind, value = "", option] = line.split(",");
      return option === "no-resolve" ? { kind, value, target, noResolve: true } : { kind, value, target };
    }),
  };
}

export type TemplateCheck = "idle" | "checking" | "latest" | "updated" | "failed";

export function createPlans() {
  const template = signal({ version: templateVersion as { version: number; generated: string }, groups: templateGroups, rules: templateRules });
  const check = signal<TemplateCheck>("idle");
  const fresh = (): Plan => ({ id: "default", name: "", builtin: true, groups: copy(template().groups), rules: copy(template().rules) });
  const plans = signal<Plan[]>(samples ? [fresh(), sampleExtracted()] : [fresh()]);
  const chosen = signal("default");
  const selected = signal<string | null>(null);
  const error = signal("");
  let sourcesOf = (): string[] => [];
  let pending = Promise.resolve();
  let revision = 0;
  function enqueue(write?: (api: Plans) => Promise<void>) {
    const api = business()?.Plans;
    if (!api) return;
    const ticket = ++revision;
    pending = pending.then(async () => {
      if (write) {
        error.set("");
        try { await write(api); } catch (reason) { error.set(String(reason)); }
      }
      if (ticket !== revision) return;
      const data = JSON.parse(await api.list()) as { plans: Plan[]; current: string; template: Plan; version?: { version: number; generated: string } };
      if (ticket !== revision) return;
      template.set({ version: data.version ?? templateVersion, groups: data.template.groups, rules: data.template.rules });
      plans.set(data.plans);
      selected.set(data.current);
    }).catch(reason => { error.set(String(reason)); });
    return pending;
  }
  whenLive(() => {
    const fetched = computed(() => profileView().rows.map(row => `${row.id}\t${row.name}\t${row.updatedAt}`).join("\n"));
    effect(() => { fetched(); enqueue(); });
    return enqueue();
  });
  function create(name: string, source: string) {
    const sources = sourcesOf();
    return enqueue(async api => api.usePlan(await api.create(name, source), sources));
  }
  const current = () => {
    const live = selected();
    if (business() && live) return live;
    const id = chosen();
    return plans().some(item => item.id === id) ? id : "default";
  };
  const setCurrent = (id: string) => chosen.set(id);
  let made = 0;
  const viewing = signal<string | null>(null);
  const target = () => viewing() ?? current();
  const plan = () => plans().find(item => item.id === target()) ?? plans()[0];
  const readOnly = (id = target()) => !!plans().find(item => item.id === id)?.readOnly;
  const now = () => Math.floor(Date.now() / 1000);
  function edit(change: (plan: Plan) => Plan) {
    if (readOnly()) return;
    plans.update(list => list.map(item => item.id === target() ? { ...change(item), updated: now() } : item));
    if (business()) {
      const item = plan();
      const document = JSON.stringify(item);
      enqueue(api => api.update(item.id, document));
    }
  }
  const last = () => plan().rules.length - 1;

  return {
    plans: () => plans(),
    error: () => error(),
    refresh: () => enqueue(),
    current,
    plan,
    readOnly,
    follow(sources: () => string[]) { sourcesOf = sources; },
    use(id: string, sources = sourcesOf()) {
      if (!business()) return setCurrent(id);
      return enqueue(api => api.usePlan(id, sources));
    },
    modified: () => {
      const base = plans().find(item => item.builtin);
      return !!base && JSON.stringify([base.groups, base.rules]) !== JSON.stringify([template().groups, template().rules]);
    },
    templateDate: () => template().version.generated.slice(5, 10),
    updatedOf: (item: Plan) => item.updated ?? (item.source && profileView().rows.find(row => row.id === item.source!.id)?.updatedAt)
      ?? Math.floor(Date.parse(template().version.generated) / 1000),
    sizeOf: (item: Plan) => utf8Size(JSON.stringify({ groups: item.groups, rules: item.rules })),
    templateCheck: () => check(),
    async checkTemplate() {
      if (check() === "checking") return;
      check.set("checking");
      const api = business();
      if (api) {
        error.set("");
        try {
          const result = await api.Profiles.checkTemplate(true);
          await enqueue();
          check.set(result === "up to date" ? "latest" : "updated");
        } catch (reason) { error.set(String(reason)); check.set("failed"); }
        return;
      }
      await new Promise(resolve => setTimeout(resolve, 900));
      check.set("latest");
    },

    addRule(rule: Rule, first = false) {
      edit(item => ({ ...item, rules: first ? [rule, ...item.rules]
        : [...item.rules.slice(0, -1), rule, item.rules[item.rules.length - 1]] }));
    },
    updateRule(index: number, rule: Rule) {
      edit(item => ({ ...item, rules: item.rules.map((old, at) => at === index ? (old.kind === "MATCH" ? { ...old, target: rule.target } : rule) : old) }));
    },
    removeRule(index: number) {
      if (index >= last()) return;
      edit(item => ({ ...item, rules: item.rules.filter((_, at) => at !== index) }));
    },
    moveRule(from: number, to: number) {
      const end = last() - 1;
      const target = Math.max(0, Math.min(end, to));
      if (from > end || from === target) return;
      edit(item => {
        const rules = [...item.rules];
        const [moved] = rules.splice(from, 1);
        rules.splice(target, 0, moved);
        return { ...item, rules };
      });
    },

    moveGroup(name: string, to: string) {
      edit(item => {
        const groups = [...item.groups];
        const from = groups.findIndex(group => group.name === name);
        const at = groups.findIndex(group => group.name === to);
        if (from < 0 || at < 0 || from === at) return item;
        const [moved] = groups.splice(from, 1);
        groups.splice(at, 0, moved);
        return { ...item, groups };
      });
    },
    addGroup(group: Group) {
      edit(item => ({ ...item, groups: [...item.groups, group] }));
    },
    updateGroup(name: string, group: Group) {
      const rename = (value: string) => value === name ? group.name : value;
      edit(item => ({
        ...item,
        groups: item.groups.map(old => old.name === name ? { ...old, ...group } : { ...old, options: old.options.map(rename) }),
        rules: item.rules.map(rule => ({ ...rule, target: rename(rule.target) })),
      }));
    },
    uses(name: string) {
      return plan().rules.filter(rule => rule.target === name).length + plan().groups.filter(group => group.options.includes(name)).length;
    },
    removeGroup(name: string) {
      edit(item => ({ ...item, groups: item.groups.filter(group => group.name !== name) }));
    },

    newPlan(name: string, from = templateSource) {
      viewing.set(null);
      if (business()) return create(name, from === templateSource ? "" : from);
      const id = `plan-${++made}`;
      const seed = from === templateSource ? fresh() : from === blankSource ? blankOf(fresh())
        : copy(plans().find(item => item.id === from) ?? fresh());
      plans.update(list => [...list, { ...seed, id, name, builtin: false, source: null, readOnly: false, updated: now() }]);
      setCurrent(id);
    },
    rename(name: string) {
      edit(item => item.builtin ? item : { ...item, name });
    },
    removePlan() {
      if (readOnly() || plan().builtin) return;
      const gone = target();
      if (business()) { viewing.set(null); return enqueue(api => api.delete(gone)); }
      if (current() === gone) setCurrent("default");
      viewing.set(null);
      plans.update(list => list.filter(item => item.id !== gone));
    },
    view: (id: string | null) => viewing.set(id),
    rulesOf: (id: string) => plans().find(item => item.id === id)?.rules ?? [],
    reset() {
      if (readOnly()) return;
      if (business()) return enqueue(api => api.restore());
      plans.update(list => list.map(item => item.builtin ? fresh() : item));
    },
    erase() {
      plans.set([fresh()]);
      chosen.set("default");
    },
  };
}

export type PlanStore = ReturnType<typeof createPlans>;
export const planStore = createPlans();
