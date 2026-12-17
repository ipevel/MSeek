import { signal, View, type Signal } from "nsh";
import { ActionRow, Badge, Button, Field, FormDialog, Label, MenuButton, Mono, os, RadioList, Row, Section } from "../../../ui/Desktop";
import { Expander } from "../../../ui/DesktopForm";
import { updateStore } from "../../state/updates";
import { common, say } from "../../strings/feedback";
import type { DesktopApp } from "../app";
import { card, glyph, rowButton } from "./shared";
import { t } from "./strings";

interface Restoring { source: Signal<"file" | "cloud">; file: Signal<string | null> }
const restorings = new WeakMap<DesktopApp, Restoring>();
export function restoringOf(app: DesktopApp): Restoring {
  let state = restorings.get(app);
  if (!state) {
    state = { source: signal<"file" | "cloud">("file"), file: signal<string | null>(null) };
    restorings.set(app, state);
  }
  return state;
}

export async function startRestore(app: DesktopApp, source: "file" | "cloud", path?: string) {
  const state = restoringOf(app);
  state.source.set(source);
  state.file.set(path ? path.split(/[\\/]/).pop() ?? path : null);
  await app.settings.select(source === "file" ? "fromFile" : "cloud", path);
}

export function RestoreDialog(props: { app: DesktopApp }) {
  const s = props.app.settings;
  const state = restoringOf(props.app);
  const backup = () => s.backups()[s.chosen()];
  const cloud = () => state.source() === "cloud";
  return <FormDialog id="settings-restore" title={cloud() ? t.restoreCloudTitle : t.restoreFileTitle} open={s.backups().length > 0}
    onClose={() => s.backups.set([])} cancel={say(common.cancel)} busy={s.busy()} width={os === "windows" ? 448 : 460}
    submit={{ label: t.restore, onPress: () => void s.restore() }}>
    <If when={cloud()} else={<View class="gap-1">
      <Mono>{state.file() ?? backup()?.name ?? ""}</Mono>
      <Label size="small" tone="muted">{t.records(backup()?.records.length ?? 0)}</Label>
    </View>}>
      <Field label={t.backups}>
        <RadioList label={t.backups} value={String(s.chosen())} onChange={value => s.chosen.set(Number(value))}
          options={s.backups().map((item, index) => ({ value: String(index), label: item.name, note: t.records(item.records.length) }))} />
      </Field>
    </If>
    <Label size="small" tone="muted">{t.localHas(s.snapshot().local.records.length)}</Label>
    <Field label={t.howRestore}>
      <RadioList label={t.howRestore} value={s.mode()} onChange={s.mode.set}
        options={[{ value: "merge", label: t.merge, note: t.mergeNote }, { value: "replace", label: t.replace, note: t.replaceNote }]} />
    </Field>
  </FormDialog>;
}

export function Advanced(props: { app: DesktopApp }) {
  const s = props.app.settings;
  const nav = props.app.navs[5];
  const snapshot = () => s.snapshot();
  const busy = () => s.busy();
  const cloudName = t.cloud[os];
  const cloudLine = () => snapshot().signedIn ? (snapshot().cloud.length ? t.cloudCount(snapshot().cloud.length) : t.noCloud) : t.cloudOff[os];
  const hasCloud = () => snapshot().cloud.length > 0;
  const updates = () => {
    const value = updateStore.value();
    if (!value.subscriptions.auto && !value.rules.auto) return t.off;
    return t.updatesValue(value.subscriptions.auto ? t.every(value.subscriptions.every) : t.off, value.rules.auto ? t.every(value.rules.every) : t.off);
  };
  const running = () => snapshot().running;

  return <>
    <Section title={t.data}>
      <Row id="settings-updates" title={t.updates} icon={card("refresh")} value={updates()} chevron onPress={() => nav.push("updates")} />
    </Section>

    <Section title={t.backup} id="settings-backup">
      <ActionRow id="settings-export" title={t.exportFile} subtitle={t.exportFileNote} icon={glyph("upload")} label={t.exportAction} disabled={busy()}
        onPress={() => void s.backup("file")} />
      <ActionRow id="settings-from-file" title={t.fromFile} subtitle={t.fromFileNote} icon={glyph("download")} label={t.restoreAction} disabled={busy()}
        onPress={() => void startRestore(props.app, "file")} />
      <If when={snapshot().signedIn} else={
        <Row title={cloudName} subtitle={cloudLine()} icon={glyph("cloud")}>
          <Button id="settings-cloud-on" size={rowButton} label={os === "macos" ? t.turnOn : t.signIn} describe={`${cloudName}，${os === "macos" ? t.turnOn : t.signIn}`}
            disabled={busy()} onPress={() => void s.session(true)} />
        </Row>
      }>
        {os === "linux" ? <Expander id="settings-cloud" title={cloudName} subtitle={cloudLine()} icon="cloud" defaultOpen>
          <Row title={t.backupNow}><Button label={t.backupShort} icon="upload" describe={t.backupNow} disabled={busy()} onPress={() => void s.backup("cloud")} /></Row>
          <Row title={t.fromCloudRow} subtitle={t.fromCloudNote}>
            <Button label={t.restoreAction} describe={t.fromCloudRow} disabled={busy() || !hasCloud()} onPress={() => void startRestore(props.app, "cloud")} />
          </Row>
          <Row title={t.signOut}><Button label={t.signOutShort} describe={t.signOut} disabled={busy()} onPress={() => void s.session(false)} /></Row>
          <Row title={t.removeCloudRow}>
            <Button variant="danger" label={t.remove} describe={t.removeCloudRow} disabled={busy() || !hasCloud()} onPress={() => void s.remove()} />
          </Row>
        </Expander> : <Row title={cloudName} subtitle={cloudLine()} icon={card("cloud")}>
          <Button size={rowButton} icon={os === "windows" ? "upload" : undefined} label={t.backupNow} disabled={busy()} onPress={() => void s.backup("cloud")} />
          <Button size={rowButton} label={t.fromCloud} disabled={busy() || !hasCloud()} onPress={() => void startRestore(props.app, "cloud")} />
          <MenuButton iconOnly id="settings-cloud-more" label={t.more(cloudName)} items={() => [
            os === "macos" ? { label: t.turnOff, disabled: busy(), onSelect: () => void s.session(false) } : { label: t.signOut, disabled: busy(), onSelect: () => void s.session(false) },
            { label: t.removeCloud, disabled: busy() || !hasCloud(), onSelect: () => void s.remove() },
          ]} />
        </Row>}
      </If>
    </Section>

    <Section title={t.systemGroup[os]} id="settings-system">
      {os === "macos" ? <Row title={t.extension} subtitle={t.extensionNote}>
        <Badge label={running() ? t.runningBadge : t.stoppedBadge} tone={running() ? "ok" : "idle"} />
        <If when={running()} else={<Button size="small" label={t.activate} disabled={busy()} onPress={() => void s.service("enable")} />}>
          <Button id="settings-deactivate" size="small" label={t.deactivate} describe={`${t.extension}，${t.deactivate}`} disabled={busy()} onPress={() => void s.service("disable")} />
        </If>
      </Row> : os === "windows" ? <>
        <Row title={t.service} subtitle={t.serviceNote} icon="server">
          <Badge label={running() ? t.runningBadge : t.stoppedBadge} tone={running() ? "ok" : "idle"} />
          <If when={running()} else={<Button label={t.activate} disabled={busy()} onPress={() => void s.service("enable")} />}>
            <Button id="settings-restart" label={t.restartService} disabled={busy()} onPress={() => void s.service("restart")} />
          </If>
        </Row>
        <ActionRow title={t.beforeUninstall} subtitle={t.beforeUninstallNote} icon="trash" label={t.removeService} disabled={busy() || !running()}
          onPress={() => void s.service("uninstall")} />
      </> : <Row title={t.daemon} subtitle={t.daemonNote} icon="server">
        <Badge label={running() ? t.runningBadge : t.stoppedBadge} tone={running() ? "ok" : "idle"} />
        <If when={running()} else={<Button label={t.activate} disabled={busy()} onPress={() => void s.service("enable")} />}>
          <Button id="settings-restart" label={t.restartShort} describe={`${t.daemon}，${t.restartShort}`} disabled={busy()} onPress={() => void s.service("restart")} />
        </If>
      </Row>}
    </Section>

    <Section>
      <Row id="settings-diagnostics" title={t.diagnosticsPage} icon={glyph("bug")} chevron onPress={() => nav.push("diagnostics")} />
      <Row id="settings-reset" title={t.reset} icon={glyph("undo")} chevron onPress={() => nav.push("reset")} />
    </Section>
  </>;
}
