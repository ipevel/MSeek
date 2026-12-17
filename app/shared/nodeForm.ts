import { cleanup, signal } from "nsh";
import type { Node } from "./fixtures/home";
import { BusinessError } from "./live";
import { fieldNames, initialValues, isRequired, protocolOf, settled, visibleFields, type Field, type NodeSettings, type Section, type Value } from "./protocols";
import { subscriptionStore } from "./state/subscriptions";
import { common, say } from "./strings/feedback";
import { zh } from "./zh";

export const formSections: { id: Section; title: () => string }[] = [
  { id: "auth", title: () => zh.auth }, { id: "transport", title: () => zh.transportSection }, { id: "tls", title: () => "TLS" }, { id: "advanced", title: () => zh.advanced },
];

export const fieldLabel = (field: Field) => say(field.label ?? fieldNames[field.key] ?? fieldNames[field.key.split(".").pop()!] ?? [field.key, field.key]);
export const optionLabel = (field: Field, id: string) => field.labels?.[id] ? say(field.labels[id]) : id === "" ? zh.none : id;
export const choicesOf = (field: Field, value: Value) => {
  const options = field.options ?? [];
  return typeof value !== "string" || options.includes(value) ? options : [...options, value];
};
export function shownValue(field: Field, value: Value) {
  if (field.kind === "toggle") return say(value === true ? common.on : common.off);
  if (field.kind === "choice") return optionLabel(field, String(value));
  return String(value);
}

export function failureText(failure: unknown) {
  if (failure instanceof BusinessError) return failure.message;
  return say(failure instanceof Error && failure.message === "duplicate_node" ? common.duplicateNode : common.failed);
}

export function createNodeDraft(node: Node | null, profile: string, protocolId: string, failed: (message: string) => void) {
  const blank = (id: string): NodeSettings => ({ name: "", protocol: protocolOf(id).id, server: "", port: "443", values: initialValues(protocolOf(id)) });
  const draft = signal(blank(protocolId));
  const saved = signal<NodeSettings | null>(null);
  const loaded = signal(node === null);
  let alive = true;
  cleanup(() => { alive = false; });
  if (node) subscriptionStore.nodeSettings(profile, node).then(value => {
    saved.set(value);
    draft.set(value);
    loaded.set(true);
  }).catch(failure => { if (alive) failed(failureText(failure)); });

  const protocol = () => protocolOf(draft().protocol);
  const addressed = () => protocol().address !== false;
  const port = () => Number(draft().port);
  const portValid = () => Number.isInteger(port()) && port() >= 1 && port() <= 65535;
  const filled = () => visibleFields(protocol(), draft().values)
    .every(field => !isRequired(field, draft().values) || String(draft().values[field.key] ?? "").trim() !== "");
  const set = (patch: Partial<NodeSettings>) => draft.update(value => ({ ...value, ...patch }));
  return {
    draft, loaded, protocol, addressed, portValid, set,
    fields: (section: Section) => visibleFields(protocol(), draft().values).filter(field => field.section === section),
    valid: () => !!draft().name.trim() && (!addressed() || (!!draft().server.trim() && portValid())) && filled(),
    changed: () => node === null || JSON.stringify(draft()) !== JSON.stringify(saved()),
    trimmed: (): NodeSettings => ({ ...draft(), name: draft().name.trim(), server: draft().server.trim() }),
    setValue(key: string, value: Value) {
      draft.update(current => {
        const protocol = protocolOf(current.protocol);
        const values = { ...current.values, [key]: value };
        const field = protocol.fields.find(item => item.key === key);
        return { ...current, values: settled(protocol, current.values, { ...values, ...field?.implies?.(values) }) };
      });
    },
    switchTo(id: string) {
      const values = initialValues(protocolOf(id));
      for (const key of Object.keys(values)) if (key in draft().values) values[key] = draft().values[key];
      set({ protocol: id, values: settled(protocolOf(id), null, values) });
    },
  };
}
