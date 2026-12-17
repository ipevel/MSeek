import { batch } from "nsh";
import { ActionRow, Button, Page, Row, Section, SelectRow, SwitchRow } from "../../../ui/Desktop";
import { confirmAction } from "../../../ui/Feedback";
import { defaults } from "../../fixtures/settings";
import { accountStore } from "../../state/account";
import { activityLogging } from "../../state/activity";
import { diagnosticsStore, type LogLevel } from "../../state/diagnostics";
import { dnsStore } from "../../state/dns";
import { latencyStore } from "../../state/latency";
import { planStore } from "../../state/plans";
import { networkStore } from "../../state/networks";
import { subscriptionStore } from "../../state/subscriptions";
import { tunnelStore } from "../../state/tunnel";
import { ruleIntervals, subscriptionIntervals, updateStore, type UpdateSchedule } from "../../state/updates";
import { os } from "../../../ui/Desktop";
import type { DesktopApp } from "../app";
import { crumbs, language, rowButton } from "./shared";
import { t } from "./strings";

export function UpdatesPage(props: { app: DesktopApp }) {
  const value = () => updateStore.value();
  const Schedule = (row: { id: string; title: string; note: string; schedule: () => UpdateSchedule; intervals: number[]; set: (patch: Partial<UpdateSchedule>) => void }) =>
    <Section title={row.title} note={row.note}>
      <SwitchRow id={row.id} title={t.autoUpdate} checked={row.schedule().auto} onChange={auto => row.set({ auto })} />
      <If when={row.schedule().auto}>
        <SelectRow title={t.interval} options={row.intervals.map(hours => ({ value: String(hours), label: t.every(hours) }))} value={String(row.schedule().every)}
          onChange={hours => row.set({ every: Number(hours) })} />
      </If>
    </Section>;
  return <Page title={t.updates} parents={crumbs(props.app)} id="settings-updates-page">
    <Schedule id="settings-update-subscriptions" title={t.subscriptions} note={t.subscriptionsNote} schedule={() => value().subscriptions} intervals={subscriptionIntervals}
      set={patch => updateStore.setSubscriptions(patch)} />
    <Schedule id="settings-update-rules" title={t.rules} note={t.rulesNote} schedule={() => value().rules} intervals={ruleIntervals}
      set={patch => updateStore.setRules(patch)} />
    <Section note={t.meteredNote}>
      <SwitchRow title={t.metered} checked={value().wifiOnly} onChange={on => updateStore.setWifiOnly(on)} />
    </Section>
  </Page>;
}

export function DiagnosticsPage(props: { app: DesktopApp }) {
  const s = props.app.settings;
  const reports = () => s.snapshot().reports;
  const levels: LogLevel[] = ["debug", "info", "warning", "error"];
  return <Page title={t.diagnosticsPage} parents={crumbs(props.app)} id="settings-diagnostics-page">
    <Section title={t.logs} note={`${t.loggingNote}\n${t.level}：${t.levelDetails[diagnosticsStore.level()]}`}>
      <SwitchRow id="settings-logging" title={t.logging} checked={activityLogging()} onChange={on => activityLogging.set(on)} />
      <If when={activityLogging()}>
        <Row title={t.viewActivity} chevron onPress={() => props.app.go(2)} />
      </If>
      <SelectRow id="settings-log-level" title={t.level} options={levels.map(level => ({ value: level, label: t.levelNames[level] }))} value={diagnosticsStore.level()}
        onChange={level => diagnosticsStore.setLevel(level)} />
    </Section>
    <Section title={t.exports} note={t.exportNote}>
      <ActionRow title={t.diagnostics} subtitle={t.privacy} label={t.exportAction} disabled={s.busy()} onPress={() => void s.report("diagnostics")} />
      <Row title={t.crashes} subtitle={reports() ? t.hasCrash : t.noCrash}>
        <Button size={rowButton} label={t.clear} describe={`${t.crashes}，${t.clear}`} disabled={!reports() || s.busy()} onPress={() => void s.clearReports()} />
        <Button size={rowButton} label={t.exportAction} describe={`${t.crashes}，${t.exportAction}`} disabled={!reports() || s.busy()} onPress={() => void s.report("crashes")} />
      </Row>
    </Section>
  </Page>;
}

export function ResetPage(props: { app: DesktopApp }) {
  const s = props.app.settings;
  function resetSettings() {
    batch(() => {
      tunnelStore.reset();
      dnsStore.reset();
      latencyStore.reset();
      updateStore.reset();
      diagnosticsStore.reset();
      activityLogging.set(false);
      const { apps: _apps, routing: _routing, ...desktop } = defaults;
      s.save({ ...desktop, tray: os !== "linux" });
      s.port.set(String(defaults.port));
      s.invalid.set(false);
    });
  }
  async function ask(kind: "settings" | "all") {
    const all = kind === "all";
    if (!await confirmAction(language(props.app), all ? t.eraseAllTitle : t.resetSettingsTitle, all ? t.eraseAllNote : t.resetSettingsNote,
      all ? t.eraseConfirm : t.resetConfirm2, all)) return;
    resetSettings();
    if (all) {
      for (const row of subscriptionStore.listSubscriptions()) subscriptionStore.remove(row.id);
      for (const account of accountStore.listAccounts()) accountStore.signOut(account.provider.host);
      planStore.erase();
      networkStore.erase();
    }
    props.app.navs[5].popTo(1);
    s.feedback.show({ message: all ? t.eraseDone : t.resetDone });
  }
  return <Page title={t.reset} parents={crumbs(props.app)} id="settings-reset-page">
    <Section note={t.resetSettingsNote}>
      <ActionRow id="settings-reset-settings" title={t.resetSettings} label={t.resetAction} onPress={() => void ask("settings")} />
    </Section>
    <Section note={t.eraseAllNote}>
      <ActionRow id="settings-erase" title={t.eraseAll} label={t.eraseAction} variant="danger" onPress={() => void ask("all")} />
    </Section>
  </Page>;
}
