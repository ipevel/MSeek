import { Clipboard, View } from "nsh";
import { Badge, Button, Icon, Label, os, Page, Row, Section } from "../../../ui/Desktop";
import { AppIcon } from "../../../ui/DesktopForm";
import { desktopName } from "../../../ui/look";
import { common, say } from "../../strings/feedback";
import { settings as shared } from "../../strings/settings";
import type { DesktopApp } from "../app";
import { checkUpdate } from "./general";
import { crumbs, kernel } from "./shared";
import { t } from "./strings";

const schemes = [
  { link: "mseek://install-config?url=<订阅链接>&name=<名称>", note: "install" },
  { link: "mseek://provider?url=https://<服务商地址>", note: "provider" },
  { link: "mseek://connect", note: "connect" },
  { link: "mseek://disconnect", note: "disconnect" },
  { link: "mseek://toggle", note: "toggle" },
];

export function AboutPage(props: { app: DesktopApp }) {
  const s = props.app.settings;
  const nav = props.app.navs[5];
  const version = () => s.snapshot().version;
  const components = () => s.snapshot().licences.filter(item => !item.startsWith("MSeek")).length;
  async function copy(link: string) {
    if (await Clipboard.writeText(link) === "failed") s.feedback.show({ message: say(common.failed), error: true });
    else s.feedback.show({ message: t.copied });
  }
  return <Page title={t.aboutApp} parents={crumbs(props.app)} id="settings-about">
    <View class="items-center gap-1.5 pt-2">
      <View class="mb-2"><AppIcon size={os === "linux" ? 96 : 88} /></View>
      <Label size="heading" weight="bold">{desktopName}</Label>
      {os === "linux"
        ? <Badge label={s.snapshot().version} tone="info" />
        : <Label tone="muted">{t.versionLine(version())}</Label>}
      <Label size="small" tone="muted">{t.kernelLine(kernel())}</Label>
      <View class="flex-row gap-2 mt-3">
        <Button id="settings-about-check" label={t.check} icon="refresh" busy={s.busy()} onPress={() => void checkUpdate(props.app)} />
        <Button id="settings-about-notes" label={t.notes} onPress={() => nav.push("notes")} />
      </View>
    </View>
    <If when={s.available()}>
      <Section>
        <Row title={t.available("1.1.0")} icon={os === "macos" ? undefined : "download"}>
          <Button variant="primary" label={t.install} disabled={s.busy()} onPress={() => void s.install()} />
        </Row>
      </Section>
    </If>
    <Section>
      <Row id="settings-about-licences" title={t.licences} subtitle={t.components(components())} icon={os === "macos" ? undefined : "file"} chevron onPress={() => nav.push("licences")} />
    </Section>
    <Section title={t.schemes} note={t.schemesNote} list id="settings-schemes">
      <Each of={schemes}>{scheme =>
        <Row title={scheme().link} subtitle={t.schemeNotes[scheme().note]} describe={t.copy(scheme().link)} onPress={() => void copy(scheme().link)}>
          <Icon name="copy" size={os === "macos" ? 13 : 16} tone="muted" />
        </Row>
      }</Each>
    </Section>
    <Section title={t.privacyGroup} note={t.placeNote}>
      <Row title={t.place} value="FreeIPAPI" />
    </Section>
    <View class="items-center pb-2"><Label size="small" tone="muted">{t.copyright}</Label></View>
  </Page>;
}

export function NotesPage(props: { app: DesktopApp }) {
  const s = props.app.settings;
  const fromAbout = () => props.app.navs[5].stack().some(route => route.id === "about");
  return <Page title={t.notes} parents={fromAbout() ? crumbs(props.app, { label: t.aboutApp, depth: 2 }) : crumbs(props.app)} id="settings-notes">
    <Section title={t.versionLine(s.snapshot().version)}>
      <Row title={say(shared.changes)} />
    </Section>
  </Page>;
}

export function LicencesPage(props: { app: DesktopApp }) {
  const s = props.app.settings;
  const fromAbout = () => props.app.navs[5].stack().some(route => route.id === "about");
  const items = () => s.snapshot().licences.filter(item => !item.startsWith("MSeek")).map(item => item.split(" · "));
  return <Page title={t.licences} parents={fromAbout() ? crumbs(props.app, { label: t.aboutApp, depth: 2 }) : crumbs(props.app)} id="settings-licences">
    <Label tone="muted">{t.legal}</Label>
    <Section title={t.thirdParty} list>
      <Each of={items()}>{item => <Row title={item()[0]} value={item()[1]} />}</Each>
    </Section>
  </Page>;
}
