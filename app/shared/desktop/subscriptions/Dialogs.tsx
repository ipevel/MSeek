import { batch, effect, signal, untracked } from "nsh";
import { Field, FormDialog, Label, os, Select, TextField } from "../../../ui/Desktop";
import { CodeField } from "../../../ui/DesktopCode";
import { accountStore } from "../../state/account";
import { check, GLOBAL, overrideStore } from "../../state/overrides";
import { subscriptionStore } from "../../state/subscriptions";
import { bilingual } from "../../strings/feedback";
import { BusinessError, codeOf } from "../../live";
import { subscriptionStrings } from "../../strings/subscriptions";
import { planName, sourceName, type SubscriptionsUi } from "./controller";
import { s, type Interval } from "./strings";

const words = bilingual(subscriptionStrings);
const widths = {
  link: os === "windows" ? 416 : os === "linux" ? 420 : 470,
  short: os === "windows" ? 416 : os === "linux" ? 420 : 368,
  code: 576,
};
const intervals: Interval[] = ["off", "1h", "6h", "12h", "24h"];

export function Dialogs(props: { ui: SubscriptionsUi }) {
  return <>
    <LinkDialog ui={props.ui} />
    <NodesDialog ui={props.ui} />
    <EditDialog ui={props.ui} />
    <OverrideDialog ui={props.ui} />
    <FileDialog ui={props.ui} />
  </>;
}

function LinkDialog(props: { ui: SubscriptionsUi }) {
  const ui = props.ui;
  const url = signal("");
  const name = signal("");
  const interval = signal<Interval>("6h");
  const busy = signal(false);
  const error = signal("");
  effect(() => {
    const request = ui.linkDialog();
    if (request) untracked(() => batch(() => { url.set(request.url); name.set(request.name); interval.set("6h"); error.set(""); busy.set(false); }));
  });
  const preview = () => subscriptionStore.previewLink(url().trim());
  async function submit() {
    if (busy()) return;
    error.set("");
    if (!/^https?:\/\/\S+$/i.test(url().trim())) { error.set(s.invalid); return; }
    busy.set(true);
    try {
      await subscriptionStore.importFromLink(url().trim(), name().trim(), interval() !== "off", true, interval() === "off" ? 24 : parseInt(interval(), 10));
      ui.linkDialog.set(null);
      ui.feedback.show({ message: s.saved });
    } catch (failure) {
      const code = failure instanceof BusinessError ? codeOf(failure.cause) : (failure as Error).message;
      error.set(code === "forbidden" || code === "http_forbidden" ? s.forbidden
        : code === "invalid" || code === "invalid_url" ? s.invalid
        : failure instanceof BusinessError ? failure.message : s.invalid);
    } finally { busy.set(false); }
  }
  return <FormDialog id="link-dialog" title={s.linkTitle} open={!!ui.linkDialog()} onClose={() => ui.linkDialog.set(null)} cancel={s.cancel} busy={busy()}
    width={widths.link} submit={{ label: busy() ? s.importing : s.importAction, onPress: () => void submit() }}>
    <Field label={s.url} error={error()}
      help={preview() ? s.recognized(words.names[preview()!.nameKey], preview()!.nodes, preview()!.remaining, preview()!.expires) : s.formats}>
      <TextField id="link-url" label={s.url} value={url()} placeholder="https://" invalid={!!error()} disabled={busy()}
        onChange={value => { url.set(value); error.set(""); }} onSubmit={() => void submit()} />
    </Field>
    <Field label={s.name}>
      <TextField id="link-name" label={s.nameLabel} value={name()} disabled={busy()} placeholder={preview() ? words.names[preview()!.nameKey] : s.namePlaceholder}
        onChange={name.set} onSubmit={() => void submit()} />
    </Field>
    <Field label={s.autoUpdate}>
      <Select id="link-interval" label={s.autoUpdate} value={interval()} onChange={interval.set} options={intervals.map(value => ({ value, label: s.intervals[value] }))} />
    </Field>
  </FormDialog>;
}

function NodesDialog(props: { ui: SubscriptionsUi }) {
  const ui = props.ui;
  const text = signal("");
  const name = signal("");
  const busy = signal(false);
  const error = signal("");
  effect(() => {
    if (ui.nodesDialog()) untracked(() => batch(() => { text.set(""); name.set(""); error.set(""); busy.set(false); }));
  });
  const found = () => subscriptionStore.inspectNodes(text()).length;
  async function submit() {
    if (busy()) return;
    if (!text().trim()) { error.set(s.noNodes); return; }
    if (!found()) { error.set(s.unsupported); return; }
    busy.set(true);
    try {
      const count = found();
      await subscriptionStore.importText(text(), name().trim() || s.nodesName);
      ui.nodesDialog.set(false);
      ui.feedback.show({ message: s.nodesSaved(count) });
    } catch { error.set(s.unsupported); }
    finally { busy.set(false); }
  }
  return <FormDialog id="nodes-dialog" title={s.nodesTitle} open={ui.nodesDialog()} onClose={() => ui.nodesDialog.set(false)} cancel={s.cancel} busy={busy()}
    width={widths.short} submit={{ label: busy() ? s.importing : s.importAction, onPress: () => void submit() }}>
    <Field label={s.nodeLinks} error={error()} help={found() ? s.found(found()) : s.nodeHelp}>
      <TextField id="nodes-text" label={s.nodeLinks} value={text()} multiline mono height={os === "macos" ? 120 : 132} invalid={!!error()}
        placeholder="vless://…#香港 01" onChange={value => { text.set(value); error.set(""); }} />
    </Field>
    <Field label={s.name}>
      <TextField id="nodes-name" label={s.nameLabel} value={name()} placeholder={s.nodesName} onChange={name.set} />
    </Field>
  </FormDialog>;
}

function EditDialog(props: { ui: SubscriptionsUi }) {
  const ui = props.ui;
  const name = signal("");
  const url = signal("");
  const nameError = signal("");
  const urlError = signal("");
  const target = () => ui.editDialog();
  const source = () => { const value = target(); return value?.kind === "source" ? subscriptionStore.listSubscriptions().find(row => row.id === value.id) ?? null : null; };
  const plan = () => {
    const value = target();
    if (value?.kind !== "plan") return null;
    return accountStore.listAccounts().find(account => account.provider.host === value.host)?.subscriptions.find(item => item.id === value.id) ?? null;
  };
  effect(() => {
    if (!target()) return;
    untracked(() => batch(() => {
      name.set(source() ? sourceName(source()!) : plan() ? planName(plan()!) : "");
      url.set(source()?.url ?? "");
      nameError.set(""); urlError.set("");
    }));
  });
  function submit() {
    const value = target();
    if (!value) return;
    nameError.set(""); urlError.set("");
    if (!name().trim()) { nameError.set(s.required); return; }
    try {
      if (value.kind === "source") subscriptionStore.edit(value.id, name().trim(), source()?.url === undefined ? undefined : url().trim());
      else accountStore.editSource(value.host, value.id, { localName: name().trim() });
      ui.editDialog.set(null);
    } catch (failure) {
      if ((failure as Error).message === "required") nameError.set(s.required); else urlError.set(s.invalid);
    }
  }
  return <FormDialog id="edit-dialog" title={s.editTitle} open={!!target()} onClose={() => ui.editDialog.set(null)} cancel={s.cancel}
    width={widths.short} submit={{ label: s.save, onPress: submit }}>
    <Field label={s.nameLabel} error={nameError()}>
      <TextField id="edit-name" label={s.nameLabel} value={name()} invalid={!!nameError()} onChange={value => { name.set(value); nameError.set(""); }} onSubmit={submit} />
    </Field>
    <If when={source()?.url !== undefined}>
      <Field label={s.address} help={s.hint} error={urlError()}>
        <TextField id="edit-url" label={s.address} value={url()} invalid={!!urlError()} onChange={value => { url.set(value); urlError.set(""); }} onSubmit={submit} />
      </Field>
    </If>
  </FormDialog>;
}

function OverrideDialog(props: { ui: SubscriptionsUi }) {
  const ui = props.ui;
  const text = signal("");
  const tried = signal(false);
  effect(() => {
    const request = ui.overrideDialog();
    if (request) untracked(() => batch(() => { text.set(overrideStore.read(request.scope)); tried.set(false); }));
  });
  const problem = () => tried() ? check(text()) : null;
  function submit() {
    const request = ui.overrideDialog();
    if (!request) return;
    tried.set(true);
    if (check(text()) || !overrideStore.write(request.scope, text())) return;
    ui.overrideDialog.set(null);
  }
  const title = () => ui.overrideDialog()?.scope === GLOBAL ? s.globalTitle : s.overrideTitle(ui.overrideDialog()?.name ?? "");
  return <FormDialog id="override-dialog" title={title()} open={!!ui.overrideDialog()} onClose={() => ui.overrideDialog.set(null)} cancel={s.cancel}
    width={widths.code} submit={{ label: s.save, onPress: submit }}>
    <CodeField id="override-text" label={title()} value={text()} height={os === "macos" ? 262 : 268} placeholder="# prepend-rules:"
      error={problem() ? { line: problem()!.line, message: s.overrideError(problem()!.line, problem()!.reason) } : null} onChange={text.set} />
    <Label size="small" tone={problem() ? "destructive" : "muted"}>{problem() ? s.overrideError(problem()!.line, problem()!.reason) : s.overrideHelp}</Label>
  </FormDialog>;
}

function FileDialog(props: { ui: SubscriptionsUi }) {
  const ui = props.ui;
  const name = signal("");
  const busy = signal(false);
  const error = signal("");
  effect(() => {
    const request = ui.fileDialog();
    if (request) untracked(() => batch(() => { name.set(request.name); error.set(request.nodes ? "" : s.unsupported); busy.set(false); }));
  });
  async function submit() {
    const request = ui.fileDialog();
    if (!request || busy()) return;
    if (!request.nodes) { error.set(s.unsupported); return; }
    busy.set(true);
    try {
      if (await ui.importFileAt(request, name().trim() || request.name)) {
        ui.fileDialog.set(null);
        ui.feedback.show({ message: s.saved });
      }
    } catch { error.set(s.unsupported); }
    finally { busy.set(false); }
  }
  return <FormDialog id="file-dialog" title={s.fileTitle} open={!!ui.fileDialog()} onClose={() => ui.fileDialog.set(null)} cancel={s.cancel} busy={busy()}
    width={widths.short} submit={{ label: busy() ? s.importing : s.importAction, onPress: () => void submit(), disabled: !ui.fileDialog()?.nodes }}>
    <Label tone="muted" selectable>{ui.fileDialog()?.path ?? ""}</Label>
    <Field label={s.nameLabel} error={error()} help={ui.fileDialog()?.nodes ? s.found(ui.fileDialog()!.nodes) : undefined}>
      <TextField id="file-name" label={s.nameLabel} value={name()} onChange={name.set} onSubmit={() => void submit()} />
    </Field>
  </FormDialog>;
}
