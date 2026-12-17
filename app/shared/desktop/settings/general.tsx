import { Button, os, Row, Section, SegmentRow, SelectRow, SwitchRow, ActionRow, type Option } from "../../../ui/Desktop";
import { Expander, StatusDot, Swatches } from "../../../ui/DesktopForm";
import { tunnelStore } from "../../state/tunnel";
import type { Language } from "../../strings/feedback";
import type { DesktopApp } from "../app";
import { card, glyph, kernel, rowButton } from "./shared";
import { t } from "./strings";

type Appearance = "system" | "light" | "dark";

export async function checkUpdate(app: DesktopApp) {
  const s = app.settings;
  await s.update();
  if (!s.available() && !s.feedback.notice()?.error) s.feedback.show({ message: t.latest });
}

export function General(props: { app: DesktopApp }) {
  const s = props.app.settings;
  const nav = props.app.navs[5];
  const prefs = () => s.prefs();
  const appearances = (): Option<Appearance>[] => [{ value: "system", label: t.system }, { value: "light", label: t.light }, { value: "dark", label: t.dark }];
  const languages = (): Option<Language>[] => [{ value: "system", label: t.system }, { value: "zh", label: "简体中文" }, { value: "en", label: "English" }];
  const setAppearance = (appearance: Appearance) => s.save({ appearance });
  const setLanguage = (language: Language) => s.save({ language });
  const reports = () => s.snapshot().reports;
  const components = () => s.snapshot().licences.filter(item => !item.startsWith("MSeek")).length;
  return <>
    <Section title={t.ui} id="settings-interface">
      {os === "macos" ? <>
        <SelectRow id="settings-language" title={t.language} options={languages()} value={prefs().language} onChange={setLanguage} />
        <SegmentRow title={t.appearance} options={appearances()} value={prefs().appearance} onChange={setAppearance} />
      </> : os === "windows" ? <>
        <SelectRow id="settings-appearance" title={t.appearance} subtitle={t.appearanceNote} icon="moon" options={appearances()} value={prefs().appearance} onChange={setAppearance} />
        <SelectRow id="settings-language" title={t.language} subtitle={t.languageNote} icon="languages" options={languages()} value={prefs().language} onChange={setLanguage} />
      </> : <>
        <Swatches label={t.appearance} options={appearances()} value={prefs().appearance} onChange={setAppearance} />
        <SelectRow id="settings-language" title={t.language} subtitle={t.languageNote} options={languages()} value={prefs().language} onChange={setLanguage} />
      </>}
    </Section>

    <Section title={t.startup[os]}>
      <SwitchRow id="settings-login" title={t.login[os]} subtitle={t.loginNote[os] || undefined} icon={card("power")} checked={prefs().login} onChange={login => s.save({ login })} />
      {os === "linux"
        ? <SwitchRow id="settings-background" title={t.background} subtitle={t.stayNote.linux} checked={prefs().background} onChange={background => s.save({ background })} />
        : <SelectRow id="settings-closing" title={t.closing} subtitle={prefs().background ? t.stayNote[os] : t.quitNote} icon={card("x")}
          options={[{ value: "stay", label: t.stay[os] }, { value: "quit", label: t.quitApp }]} value={prefs().background ? "stay" : "quit"}
          onChange={choice => s.save({ background: choice === "stay" })} />}
      <SwitchRow id="settings-tray" title={t.tray[os]} subtitle={t.trayNote[os] || undefined} icon={card("panelTop")} checked={prefs().tray} onChange={tray => s.save({ tray })} />
    </Section>

    <Section title={t.notify}>
      <SwitchRow id="settings-notify-failure" title={t.notifyFailure} subtitle={t.notifyFailureNote} icon={card("bell")} checked={prefs().notifications}
        onChange={notifications => s.save({ notifications })} />
      <SwitchRow title={t.notifyDrop} subtitle={t.notifyDropNote} icon={card("alert")} checked={tunnelStore.value().notifyDisconnect}
        onChange={notifyDisconnect => tunnelStore.set({ notifyDisconnect })} />
    </Section>

    <Section title={t.about} id="settings-about-group">
      {os === "macos" ? <>
        <Row title={s.snapshot().running ? t.running : t.stopped} subtitle={t.serviceLine(kernel())} leading={<StatusDot tone={s.snapshot().running ? "ok" : "idle"} />} />
        <Row title={t.version} subtitle={s.snapshot().version}>
          <Button size="small" label={t.notes} onPress={() => nav.push("notes")} />
          <Button size="small" id="settings-check" label={t.check} busy={s.busy()} onPress={() => void checkUpdate(props.app)} />
        </Row>
      </> : <Expander id="settings-updates-expander" title={t.appLine(s.snapshot().version)} icon="info"
        subtitle={`${s.available() ? `${t.newer} · ` : ""}${t.appNote(kernel())}`}
        trailing={<Button id="settings-check" label={t.check} icon="refresh" busy={s.busy()} onPress={() => void checkUpdate(props.app)} />}>
        <SwitchRow title={t.auto} checked={prefs().auto} onChange={auto => s.save({ auto })} />
        <If when={prefs().auto}>
          <SelectRow title={t.frequency} options={[{ value: "daily", label: t.daily }, { value: "weekly", label: t.weekly }]} value={prefs().frequency}
            onChange={frequency => s.save({ frequency })} />
        </If>
      </Expander>}
      <If when={s.available()}>
        <Row title={t.available("1.1.0")} icon={card("download")}>
          <If when={os !== "macos"}><Button size={rowButton} label={t.notes} onPress={() => nav.push("notes")} /></If>
          <Button size={rowButton} variant="primary" label={t.install} disabled={s.busy()} onPress={() => void s.install()} />
        </Row>
      </If>
      {os === "macos" ? <>
        <SwitchRow title={t.auto} checked={prefs().auto} onChange={auto => s.save({ auto })} />
        <If when={prefs().auto}>
          <SelectRow title={t.frequency} options={[{ value: "daily", label: t.daily }, { value: "weekly", label: t.weekly }]} value={prefs().frequency}
            onChange={frequency => s.save({ frequency })} />
        </If>
        <Row title={t.kernel} value={kernel()} />
        <Row title={t.licence} value="GPL-3.0-only" />
      </> : null}
      <ActionRow title={t.licences} subtitle={t.components(components())} icon={glyph("file")} label={t.view} onPress={() => nav.push("licences")} />
      <ActionRow title={t.diagnostics} subtitle={t.privacy} icon={glyph("bug")} label={t.exportAction} disabled={s.busy()} onPress={() => void s.report("diagnostics")} />
      <Row title={t.crashes} subtitle={reports() ? t.hasCrash : t.noCrash} icon={glyph("file")}>
        <Button size={rowButton} label={t.clear} describe={`${t.crashes}，${t.clear}`} disabled={!reports() || s.busy()} onPress={() => void s.clearReports()} />
        <Button size={rowButton} label={t.exportAction} describe={`${t.crashes}，${t.exportAction}`} disabled={!reports() || s.busy()} onPress={() => void s.report("crashes")} />
      </Row>
      <Row id="settings-open-about" title={t.aboutApp} icon={glyph("info")} chevron onPress={() => nav.push("about")} />
    </Section>
  </>;
}
