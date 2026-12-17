import { Clipboard, signal, Text, View } from "nsh";
import { BarAction, Cell, type Choice, CollapsingPage, ConfirmSheet, FieldCell, glyphs, Group, TextBlockCell, Toggle } from "../../ui/Mobile";
import type { Node } from "../fixtures/home";
import { idOf, profiles } from "../home/profiles";
import { choicesOf, createNodeDraft, failureText, fieldLabel, formSections, optionLabel, shownValue } from "../nodeForm";
import { isRequired, protocols, protocolText, unsupported, type Field } from "../protocols";
import { subscriptionStore } from "../state/subscriptions";
import { common, say } from "../strings/feedback";
import { zh } from "../zh";

export function NodePage(props: { server: Node | null; back: () => void; bottom: number; choose: (request: Choice) => void;
  subscription?: string; protocol?: string; done?: () => void }) {
  const node = props.server;
  const creating = node === null;
  const profile = idOf(props.subscription ?? "source:manual");
  const fromSubscription = !creating && profile !== "manual";
  const error = signal("");
  const form = createNodeDraft(node, profile, props.protocol ?? "ss", message => error.set(message));
  const draft = form.draft;
  const busy = signal(false);
  const removing = signal(false);
  const restoring = signal(false);

  async function save() {
    if (!form.valid() || !form.changed() || busy()) return;
    busy.set(true);
    error.set("");
    try {
      if (creating) await subscriptionStore.addManualNode(form.trimmed(), zh.manualSource);
      else await subscriptionStore.editNode(profile, node.name, form.trimmed());
    } catch (failure) {
      error.set(failureText(failure));
      return;
    } finally { busy.set(false); }
    (creating ? props.done ?? props.back : props.back)();
  }
  async function restore() {
    restoring.set(false);
    if (!node || busy()) return;
    busy.set(true);
    error.set("");
    try { await subscriptionStore.restoreNode(profile, node.name); }
    catch (failure) { error.set(failureText(failure)); return; }
    finally { busy.set(false); }
    props.back();
  }
  async function remove() {
    if (!node) return;
    removing.set(false);
    try { await subscriptionStore.removeManualNode(node.name); }
    catch (failure) { error.set(failureText(failure)); return; }
    props.back();
  }
  function openChoice(field: Field) {
    props.choose({ title: fieldLabel(field), value: () => String(draft().values[field.key] ?? ""),
      options: choicesOf(field, draft().values[field.key] ?? "").map(id => field.key === "plugin" && unsupported(id, "plugins")
        ? { id, label: optionLabel(field, id), disabled: true, detail: say(common.unsupported) } : { id, label: optionLabel(field, id) }),
      choose: id => form.setValue(field.key, id) });
  }

  function EditRow(props: { field: Field; divider: boolean }) {
    const field = props.field;
    const value = () => draft().values[field.key] ?? "";
    const needed = () => isRequired(field, draft().values);
    if (field.kind === "toggle") return <Cell title={fieldLabel(field)} divider={props.divider}
      trailing={<Toggle checked={value() === true} label={fieldLabel(field)} onChange={next => form.setValue(field.key, next)} />} />;
    if (field.kind === "choice") return <Cell title={fieldLabel(field)} value={shownValue(field, value())} chevron field divider={props.divider}
      onPress={() => openChoice(field)} />;
    if (field.kind === "multiline") return <TextBlockCell label={fieldLabel(field)} value={String(value())} divider={props.divider}
      placeholder={needed() ? `${zh.required} · ${zh.pasteHint}` : `${zh.optional} · ${zh.pasteHint}`} onChange={next => form.setValue(field.key, next)} />;
    return <FieldCell label={fieldLabel(field)} value={String(value())} mono={field.kind !== "text"} divider={props.divider}
      masked={field.kind === "secret"}
      placeholder={field.kind === "list" ? (needed() ? zh.requiredList : zh.listHint) : needed() ? zh.required : zh.optional}
      keyboardType={field.kind === "number" ? "number-pad" : "default"} onChange={next => form.setValue(field.key, next)} />;
  }
  return <View class="flex-1 bg-background">
    <CollapsingPage title={creating ? zh.newNode : node.name} back={props.back} bottom={props.bottom}
      actions={<BarAction testID="save-node" label={zh.save} onPress={() => void save()} disabled={!form.changed() || !form.valid()} busy={busy()} />}>
      <If when={!!error()}>
        <Text class="text-destructive text-[13px] mx-8 mb-3" accessibilityLiveRegion="assertive">{error()}</Text>
      </If>
      <If when={form.loaded()}>
        <Group>
          <Cell title={zh.protocolRow} value={form.protocol().label} chevron field
            onPress={() => props.choose({
              title: zh.protocolRow, value: () => draft().protocol, choose: form.switchTo,
              options: protocols.map(item => unsupported(item.id) ? { id: item.id, label: item.label, disabled: true, detail: say(common.unsupported) } : { id: item.id, label: item.label }),
            })} />
        </Group>
        <Group note={fromSubscription ? zh.fromSubscription(profiles().find(item => item.key === props.subscription)?.title ?? "") : undefined}>
          <If when={fromSubscription} else={<FieldCell label={zh.nameRow} value={draft().name} placeholder={zh.required} onChange={value => form.set({ name: value })} />}>
            <Cell title={zh.nameRow} value={draft().name} />
          </If>
          <If when={form.addressed()}>
            <FieldCell label={zh.serverRow} value={draft().server} placeholder={zh.serverHint} keyboardType="url" mono divider onChange={value => form.set({ server: value })} />
            <FieldCell label={zh.portRow} value={draft().port} keyboardType="number-pad" mono divider onChange={value => form.set({ port: value })} />
          </If>
        </Group>
        <If when={form.addressed() && !!draft().port && !form.portValid() && !!draft().name.trim() && !!draft().server.trim()}>
          <Text class="text-destructive text-[13px] mx-8 -mt-5 mb-6">{zh.portInvalid}</Text>
        </If>
        <Each of={formSections}>{section => {
          const fields = () => form.fields(section().id);
          return <If when={fields().length > 0}>
            <Group title={section().title()}>
              <Each of={fields()} key={field => field.key + field.kind + (field.options?.join() ?? "")}>{(field, index) =>
                <EditRow field={field()} divider={index() > 0} />
              }</Each>
            </Group>
          </If>;
        }}</Each>
        <If when={!creating}>
          <Group>
            <Cell title={zh.copyInfo} accent onPress={() => void Clipboard.writeText(`${node!.name} · ${node!.region.name} · ${protocolText(draft())}`)} />
          </Group>
          <If when={fromSubscription && node!.edited}>
            <Group><Cell title={zh.restoreNode} destructive onPress={() => restoring.set(true)} /></Group>
          </If>
          <If when={!fromSubscription}>
            <Group><Cell title={zh.deleteNode} destructive onPress={() => removing.set(true)} /></Group>
          </If>
        </If>
      </If>
    </CollapsingPage>
    <ConfirmSheet open={removing()} icon={glyphs.trash} destructive confirm={zh.deleteNode} cancel={say(common.cancel)}
      title={node ? zh.deleteNodeTitle(node.name) : ""} message={zh.deleteNodeNote}
      onClose={() => removing.set(false)} onConfirm={() => void remove()} />
    <ConfirmSheet open={restoring()} icon={glyphs.refresh} destructive confirm={zh.restoreAction} cancel={say(common.cancel)}
      title={node ? zh.restoreNodeTitle(node.name) : ""} message={zh.restoreNodeNote}
      onClose={() => restoring.set(false)} onConfirm={() => void restore()} />
  </View>;
}
