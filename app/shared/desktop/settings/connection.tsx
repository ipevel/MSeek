import { signal } from "nsh";
import { FieldRow, IconButton, Label, os, Row, Section, SelectRow, SwitchRow, TextField, type Option } from "../../../ui/Desktop";
import { Expander, NumberRow } from "../../../ui/DesktopForm";
import { dnsStore } from "../../state/dns";
import { latencyStore } from "../../state/latency";
import { networkStore } from "../../state/networks";
import { ipStacks, tunnelStore } from "../../state/tunnel";
import { say } from "../../strings/feedback";
import { ipStackStrings } from "../../strings/settings";
import type { DesktopApp } from "../app";
import { card } from "./shared";
import { t } from "./strings";

type Stack = "config" | "system" | "mixed";

export function SecretRow(props: { title: string; value: string; onChange: (value: string) => void; placeholder?: string; show: string; hide: string; icon?: Parameters<typeof Row>[0]["icon"]; mono?: boolean; width?: number }) {
  const shown = signal(false);
  return <Row title={props.title} icon={props.icon}>
    <TextField label={props.title} value={props.value} onChange={props.onChange} placeholder={props.placeholder} masked={!shown()} mono={props.mono} width={props.width ?? 200} />
    <IconButton label={shown() ? props.hide : props.show} icon={shown() ? "eyeOff" : "eye"} selected={shown()} onPress={() => shown.update(value => !value)} />
  </Row>;
}

export function Connection(props: { app: DesktopApp }) {
  const s = props.app.settings;
  const nav = props.app.navs[5];
  const prefs = () => s.prefs();
  const stacks = (): Option<Stack>[] => [{ value: "config", label: t.config }, { value: "system", label: "System" }, { value: "mixed", label: "Mixed" }];
  const proxy = () => tunnelStore.value().proxy;
  const front = () => proxy().front;
  const port = () => s.port() === "" ? null : Number(s.port());

  const tun = () => os === "macos"
    ? <Row title={t.tun} subtitle={t.tunAlways} value={t.enabled} />
    : <SwitchRow id="settings-tun" title={t.tun} subtitle={t.tunNote[os]} checked={prefs().tun} onChange={on => s.save({ tun: on })} />;
  const systemProxy = () => <SwitchRow id="settings-system-proxy" title={t.proxy} subtitle={t.proxyNote[os]} checked={prefs().proxy} onChange={on => s.save({ proxy: on })} />;
  const stack = () => <SelectRow title={t.stack} options={stacks()} value={prefs().stack} onChange={value => s.save({ stack: value })} />;
  const ipv6 = () => <SelectRow id="settings-ip-stack" title="IPv6" subtitle={say(ipStackStrings[tunnelStore.value().ipStack].note)} value={tunnelStore.value().ipStack}
    options={ipStacks.map(value => ({ value, label: say(ipStackStrings[value].label) }))} onChange={ipStack => tunnelStore.set({ ipStack })} />;
  const mixedPort = () => <NumberRow id="settings-port" title={t.port} icon={card("server")} value={port()} min={1} max={65535}
    onChange={value => s.port.set(value === null ? "" : String(value))} onCommit={s.savePort} error={s.invalid() ? t.portInvalid : undefined} />;
  const lan = () => <>
    <SwitchRow id="settings-lan" title={t.lan} subtitle={prefs().lan ? t.lanOnNote : t.lanNote} icon={card("network")} checked={prefs().lan} onChange={on => s.save({ lan: on })} />
    <If when={prefs().lan}>
      <FieldRow title={t.user} value={proxy().user} placeholder={t.optional} width={200} onChange={user => tunnelStore.setProxy({ user: user.trim() })} />
      <SecretRow title={t.password} value={proxy().password} placeholder={t.optional} show={t.showPassword} hide={t.hidePassword} onChange={password => tunnelStore.setProxy({ password })} />
    </If>
  </>;

  return <>
    {os === "macos" ? <Section title={t.takeover} actions={<Label size="small" tone="muted">{t.whenConnected}</Label>}>
      {tun()}
      {stack()}
      <SwitchRow title={t.networks} subtitle={t.networksNote} checked={prefs().networks} onChange={on => s.save({ networks: on })} />
      {ipv6()}
      {mixedPort()}
      {lan()}
    </Section> : os === "windows" ? <Section title={t.connectionGroup}>
      <Expander title={t.takeover} subtitle={t.takeoverExpander} icon="shield" defaultOpen>
        {tun()}
        {systemProxy()}
        {stack()}
        {ipv6()}
      </Expander>
      {mixedPort()}
      {lan()}
    </Section> : <>
      <Section title={t.takeover} note={t.takeoverNote}>
        {tun()}
        {systemProxy()}
        {stack()}
        {ipv6()}
      </Section>
      <Section title={t.ports}>
        {mixedPort()}
        {lan()}
      </Section>
    </>}

    <Section title={t.proxyGroup}>
      <Row id="settings-latency" title={t.latency} icon={card("gauge")} subtitle={latencyStore.value().method === "tcp" || latencyStore.value().method === "icmp" ? t.latencyAuto : undefined}
        value={t.methods[latencyStore.value().method]} chevron onPress={() => nav.push("latency")} />
      <Row id="settings-front" title={t.front} icon={card("chain")} value={front().enabled && front().server ? `${front().server}:${front().port}` : t.off}
        chevron onPress={() => nav.push("front")} />
    </Section>

    <Section title={t.protocols}>
      <Row id="settings-dns" title="DNS" icon={card("globe")} value={t.modes[dnsStore.value().mode]} chevron onPress={() => nav.push("dns")} />
      <Row id="settings-tcp" title="TCP" icon={card("arrows")} value={t.fingerprints[tunnelStore.value().tcp.fingerprint || "none"]} chevron onPress={() => nav.push("tcp")} />
      <Row id="settings-udp" title="UDP" icon={card("zap")} value={tunnelStore.value().udp.forward ? t.on : t.off} chevron onPress={() => nav.push("udp")} />
      <Row id="settings-networks" title={t.meshNetworks} icon={card("waypoints")} value={t.meshValue(networkStore.networks().length, networkStore.networks().filter(item => item.status === "online").length)}
        chevron onPress={() => props.app.go(1, "networks")} />
    </Section>
  </>;
}
