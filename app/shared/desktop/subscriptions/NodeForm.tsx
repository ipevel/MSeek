import { Clipboard, signal, untracked } from "nsh";
import { ActionRow, Button, Field, FieldRow, IconButton, os, Page, Row, Section, SelectRow, SwitchRow, TextField, type Crumb } from "../../../ui/Desktop";
import type { Node } from "../../fixtures/home";
import { idOf, nodesOf, profiles } from "../../home/profiles";
import { isRequired, knownProtocol, protocols, protocolText, type Field as FormField } from "../../protocols";
import { choicesOf, createNodeDraft, failureText, fieldLabel, formSections, optionLabel } from "../../nodeForm";
import { subscriptionStore } from "../../state/subscriptions";
import { language } from "../../strings/feedback";
import { confirmAction } from "../../../ui/Feedback";
import { zh } from "../../zh";
import { nodeSeparator, sourceName, type SubscriptionsUi } from "./controller";
import { s } from "./strings";

export function resolveNode(arg: string): { node: Node | null; key: string; protocol?: string } {
  if (arg.startsWith("new:")) return { node: null, key: "source:manual", protocol: arg.slice(4) };
  const at = arg.indexOf(nodeSeparator);
  const key = arg.slice(0, at);
  const name = arg.slice(at + 1);
  const count = key.startsWith("source:")
    ? subscriptionStore.listSubscriptions().find(row => `source:${row.id}` === key)?.nodes ?? 0
    : profiles().find(item => item.key === key)?.nodes ?? 0;
  return { node: nodesOf(key, count).find(node => node.name === name) ?? null, key };
}
const subscriptionTitle = (key: string) => {
  if (key.startsWith("source:")) { const row = subscriptionStore.listSubscriptions().find(item => `source:${item.id}` === key); return row ? sourceName(row) : ""; }
  return profiles().find(item => item.key === key)?.title ?? "";
};

const NONE = "∅";

export function NodeForm(props: { ui: SubscriptionsUi; arg: string; parents: Crumb[] }) {
  const ui = props.ui;
  const target = untracked(() => resolveNode(props.arg));
  const node = target.node;
  const creating = node === null;
  const profile = idOf(target.key);
  const fromSubscription = !creating && profile !== "manual";
  const form = createNodeDraft(node, profile, target.protocol ?? "ss", message => { ui.feedback.show({ message, error: true }); ui.nav.pop(); });
  const draft = form.draft;
  const revealed = signal<string[]>([]);
  const busy = signal(false);
  async function save() {
    if (!form.valid() || !form.changed() || busy()) return;
    busy.set(true);
    try {
      if (creating) await subscriptionStore.addManualNode(form.trimmed(), zh.manualSource);
      else await subscriptionStore.editNode(profile, node.name, form.trimmed());
    } catch (failure) {
      ui.feedback.show({ message: failureText(failure), error: true });
      return;
    } finally { busy.set(false); }
    if (creating) ui.nav.popTo(1); else ui.nav.pop();
    ui.feedback.show({ message: s.nodeSaved });
  }
  async function remove() {
    if (!node) return;
    if (!await confirmAction(language(), zh.deleteNodeTitle(node.name), zh.deleteNodeNote, s.deleteAction, true)) return;
    const last = subscriptionStore.manualNodes().length <= 1;
    try { await subscriptionStore.removeManualNode(node.name); }
    catch (failure) { ui.feedback.show({ message: failureText(failure), error: true }); return; }
    if (last) ui.nav.popTo(1); else ui.nav.pop();
    ui.feedback.show({ message: s.nodeDeleted });
  }
  async function restore() {
    if (!node || busy()) return;
    if (!await confirmAction(language(), zh.restoreNodeTitle(node.name), zh.restoreNodeNote, zh.restoreAction, true)) return;
    busy.set(true);
    try { await subscriptionStore.restoreNode(profile, node.name); }
    catch (failure) { ui.feedback.show({ message: failureText(failure), error: true }); return; }
    finally { busy.set(false); }
    ui.nav.pop();
    ui.feedback.show({ message: zh.nodeRestored });
  }
  async function copyInfo() {
    if (!node) return;
    const done = await Clipboard.writeText(`${node.name} · ${node.region.name} · ${protocolText(draft())}`).catch(() => "failed");
    ui.feedback.show(done === "failed" ? { message: s.clipboard, error: true } : { message: s.copiedInfo });
  }
  const hint = (field: FormField) => {
    const needed = isRequired(field, draft().values);
    if (field.kind === "list") return needed ? zh.requiredList : zh.listHint;
    if (field.kind === "multiline") return `${needed ? zh.required : zh.optional} · ${zh.pasteHint}`;
    return needed ? zh.required : zh.optional;
  };
  const reveal = (field: FormField) => revealed.update(list => list.includes(field.key) ? list.filter(key => key !== field.key) : [...list, field.key]);
  function RevealButton(props: { field: FormField }) {
    const shown = () => revealed().includes(props.field.key);
    return <IconButton label={shown() ? s.hideValue(fieldLabel(props.field)) : s.showValue(fieldLabel(props.field))} icon={shown() ? "eyeOff" : "eye"} selected={shown()}
      onPress={() => reveal(props.field)} />;
  }

  function Value(props: { field: FormField }) {
    const field = props.field;
    const value = () => draft().values[field.key] ?? "";
    const id = `node-field-${field.key}`;
    if (field.kind === "toggle") return <SwitchRow id={id} title={fieldLabel(field)} checked={value() === true} onChange={next => form.setValue(field.key, next)} />;
    if (field.kind === "choice") return <SelectRow id={id} title={fieldLabel(field)} value={String(value()) === "" ? NONE : String(value())}
      options={choicesOf(field, value()).map(option => ({ value: option === "" ? NONE : option, label: optionLabel(field, option) }))}
      onChange={next => form.setValue(field.key, next === NONE ? "" : next)} />;
    const secret = () => field.kind === "secret";
    return <Row title={fieldLabel(field)}>
      <TextField id={id} label={fieldLabel(field)} value={String(value())} placeholder={hint(field)} mono={field.kind !== "text"} masked={secret() && !revealed().includes(field.key)}
        width={field.kind === "number" ? 140 : 260} align={os === "macos" ? "right" : "left"} onChange={next => form.setValue(field.key, next)} onSubmit={() => void save()} />
      <If when={secret()}><RevealButton field={field} /></If>
    </Row>;
  }

  const title = () => creating ? s.newNode(form.protocol().label) : node.name;
  return <Page title={title()} parents={props.parents} id="node-page"
    actions={<Button id="save-node" label={creating ? s.addNode : s.save} variant="primary" disabled={!form.changed() || !form.valid() || busy()} onPress={() => void save()} />}>
    <If when={form.loaded()}>
      <Section>
        <SelectRow id="node-protocol" title={s.protocol} value={draft().protocol} onChange={form.switchTo}
          options={[...knownProtocol(draft().protocol) ? [] : [form.protocol()], ...protocols].map(item => ({ value: item.id, label: item.label }))} />
      </Section>
      <Section note={fromSubscription ? zh.fromSubscription(subscriptionTitle(target.key)) : undefined}>
        <If when={fromSubscription} else={
          <FieldRow id="node-name" title={s.nodeName} value={draft().name} placeholder={zh.required} width={260} onChange={value => form.set({ name: value })} onSubmit={() => void save()} />
        }>
          <Row id="node-name" title={s.nodeName} value={draft().name} />
        </If>
        <If when={form.addressed()}>
          <FieldRow id="node-server" title={s.server} value={draft().server} placeholder={zh.serverHint} width={260} onChange={value => form.set({ server: value })} onSubmit={() => void save()} />
          <FieldRow id="node-port" title={s.port} value={draft().port} width={140} onChange={value => form.set({ port: value })} onSubmit={() => void save()}
            invalid={!!draft().port && !form.portValid()} error={!!draft().port && !form.portValid() ? s.badPort : undefined} />
        </If>
      </Section>
      <Each of={formSections}>{section => {
        const fields = () => form.fields(section().id);
        const rows = () => fields().filter(field => field.kind !== "multiline");
        const blocks = () => fields().filter(field => field.kind === "multiline");
        return <If when={fields().length > 0}>
          <If when={rows().length > 0}>
            <Section title={section().title()}>
              <Each of={rows()} key={field => field.key + field.kind + (field.options?.join() ?? "")}>{field => <Value field={field()} />}</Each>
            </Section>
          </If>
          <Each of={blocks()} key={field => field.key}>{field =>
            <Field label={fieldLabel(field())} help={hint(field())}>
              <TextField id={`node-field-${field().key}`} label={fieldLabel(field())} value={String(draft().values[field().key] ?? "")} multiline mono height={96}
                onChange={next => form.setValue(field().key, next)} />
            </Field>
          }</Each>
        </If>;
      }}</Each>
      <If when={!creating}>
        <Section>
          <ActionRow id="copy-node" title={s.copyInfo} icon="copy" label={s.copyShort} onPress={() => void copyInfo()} />
          <If when={fromSubscription && node!.edited}>
            <ActionRow id="restore-node" title={zh.restoreNode} icon="undo" label={s.restoreShort} variant="danger" onPress={() => void restore()} />
          </If>
          <If when={!fromSubscription}>
            <ActionRow id="delete-node" title={zh.deleteNode} icon="trash" label={s.deleteShort} variant="danger" onPress={() => void remove()} />
          </If>
        </Section>
      </If>
    </If>
  </Page>;
}
