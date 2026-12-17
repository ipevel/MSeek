import { signal, untracked } from "nsh";
import { Menu } from "nsh/desktop";
import { ActionRow, Button, Field, FieldRow, FormDialog, Page, RadioList, Row, Section, SelectRow, SwitchRow, TextField, type Option } from "../../../ui/Desktop";
import { NumberRow } from "../../../ui/DesktopForm";
import { confirmAction } from "../../../ui/Feedback";
import { dnsStore, validEntry, type DnsList, type DnsMode } from "../../state/dns";
import { latencyStore, type LatencyMethod } from "../../state/latency";
import { tunnelDefaults, tunnelStore } from "../../state/tunnel";
import { common, say } from "../../strings/feedback";
import type { DesktopApp } from "../app";
import { SecretRow } from "./connection";
import { crumbs, language } from "./shared";
import { t } from "./strings";

const seconds = (values: number[]): Option<string>[] => values.map(value => ({ value: String(value), label: t.seconds(value) }));

export function LatencyPage(props: { app: DesktopApp }) {
  const value = () => latencyStore.value();
  const methods: LatencyMethod[] = ["url", "connect", "tcp", "icmp"];
  const throughNode = () => value().method === "url" || value().method === "connect";
  const url = signal(untracked(() => latencyStore.value().url));
  const tried = signal(false);
  const valid = () => /^https?:\/\/\S+$/i.test(url().trim());
  function save() {
    tried.set(true);
    if (valid()) latencyStore.set({ url: url().trim() });
  }
  return <Page title={t.latencyTitle} parents={crumbs(props.app)} id="settings-latency-page">
    <Section title={t.method} note={throughNode() ? undefined : t.latencyAuto}>
      <RadioList label={t.method} value={value().method} onChange={method => latencyStore.set({ method })}
        options={methods.map(method => ({ value: method, label: t.methods[method], note: t.methodDetails[method] }))} />
    </Section>
    <If when={throughNode()}>
      <Section note={t.urlNote}>
        <FieldRow title={t.testUrl} value={url()} width={340} onChange={url.set} onSubmit={save} onBlur={save}
          invalid={tried() && !valid()} error={tried() && !valid() ? t.urlInvalid : undefined} />
      </Section>
    </If>
    <Section note={t.concurrencyNote}>
      <SelectRow title={t.timeout} options={seconds([3, 5, 10, 15])} value={String(value().timeout)} onChange={timeout => latencyStore.set({ timeout: Number(timeout) })} />
      <SelectRow title={t.concurrency} options={[1, 4, 8, 16].map(count => ({ value: String(count), label: String(count) }))} value={String(value().concurrency)}
        onChange={concurrency => latencyStore.set({ concurrency: Number(concurrency) })} />
    </Section>
  </Page>;
}

const lists: DnsList[] = ["overseas", "domestic", "nodes", "bootstrap"];
const cidr = (text: string) => /^(\d{1,3})(\.\d{1,3}){3}\/(\d|[12]\d|3[0-2])$/.test(text.trim()) && text.trim().split("/")[0].split(".").every(part => Number(part) <= 255);

export function DnsPage(props: { app: DesktopApp }) {
  const s = props.app.settings;
  const value = () => dnsStore.value();
  const fakeIp = () => value().mode === "fake-ip";
  const range = signal(untracked(() => tunnelStore.value().fakeIpRange));
  const editing = signal<{ list: DnsList; index: number | null } | null>(null);
  const draft = signal("");
  const tried = signal(false);
  const shown = () => fakeIp() ? [...lists, "filter" as const] : lists;
  const removable = (list: DnsList) => list === "filter" || value()[list].length > 1;
  const problem = () => {
    const edit = editing();
    if (!edit || !tried()) return undefined;
    if (!validEntry(edit.list, draft())) return t.invalid[edit.list === "bootstrap" ? "bootstrap" : edit.list === "filter" ? "filter" : "server"];
    if (value()[edit.list].some((entry, index) => entry === draft().trim() && index !== edit.index)) return t.duplicate;
    return undefined;
  };
  function edit(list: DnsList, index: number | null) {
    draft.set(index === null ? "" : value()[list][index]);
    tried.set(false);
    editing.set({ list, index });
  }
  function save() {
    const target = editing();
    tried.set(true);
    if (!target || problem()) return;
    dnsStore.put(target.list, target.index, draft());
    editing.set(null);
  }
  async function remove(list: DnsList, index: number) {
    editing.set(null);
    if (await confirmAction(language(props.app), t.removeEntryTitle, value()[list][index], t.delete)) dnsStore.remove(list, index);
  }
  function menu(list: DnsList, index: number) {
    void Menu.popup([
      { label: t.edit, onSelect: () => edit(list, index) },
      { label: t.delete, disabled: !removable(list), onSelect: () => void remove(list, index) },
    ]);
  }
  function saveRange() {
    if (cidr(range())) tunnelStore.set({ fakeIpRange: range().trim() });
  }
  const isDefault = () => dnsStore.isDefault() && tunnelStore.value().fakeIpRange === tunnelDefaults.fakeIpRange;
  async function restore() {
    if (!await confirmAction(language(props.app), t.restoreDnsTitle, t.restoreDnsNote, t.restoreDefaults, false)) return;
    dnsStore.reset();
    tunnelStore.set({ fakeIpRange: tunnelDefaults.fakeIpRange });
    range.set(tunnelDefaults.fakeIpRange);
  }
  function flush(what: "cache" | "fake-ip") {
    if (what === "cache") dnsStore.flushCache(); else dnsStore.flushFakeIp();
    s.feedback.show({ message: what === "cache" ? t.clearedCache : t.clearedFakeIp });
  }
  return <Page title="DNS" parents={crumbs(props.app)} id="settings-dns-page"
    actions={<Button id="settings-dns-defaults" label={t.restoreDefaults} disabled={isDefault()} onPress={() => void restore()} />}>
    <Section title={t.mode}>
      <RadioList label={t.mode} value={value().mode} onChange={(mode: DnsMode) => dnsStore.setMode(mode)}
        options={(["fake-ip", "redir-host"] as const).map(mode => ({ value: mode, label: t.modes[mode], note: t.modeDetails[mode] }))} />
    </Section>
    <If when={fakeIp()}>
      <Section note={t.fakeIpNote}>
        <FieldRow title={t.fakeIpRange} value={range()} width={180} placeholder="198.18.0.0/16" onChange={range.set} onSubmit={saveRange} onBlur={saveRange}
          invalid={!cidr(range())} error={cidr(range()) ? undefined : t.cidrInvalid} />
      </Section>
    </If>
    <Each of={shown()}>{list =>
      <Section title={t.lists[list()]} note={list() === "bootstrap" || list() === "filter" ? t.listNotes[list()] : undefined} list id={`settings-dns-${list()}`}
        actions={<Button size="small" variant="ghost" icon="plus" label={t.add} describe={t.addTo(t.lists[list()])} onPress={() => edit(list(), null)} />}>
        <Each of={value()[list()]}>{(entry, index) =>
          <Row title={entry()} chevron onPress={() => edit(list(), index())} onContextMenu={() => menu(list(), index())} />
        }</Each>
      </Section>
    }</Each>
    <Section title={t.maintenance}>
      <ActionRow title={t.flushCache} label={t.clearShort} onPress={() => flush("cache")} />
      <If when={fakeIp()}><ActionRow title={t.flushFakeIp} label={t.clearShort} onPress={() => flush("fake-ip")} /></If>
    </Section>
    <FormDialog id="settings-dns-entry" open={!!editing()} onClose={() => editing.set(null)} cancel={say(common.cancel)}
      title={editing() ? (editing()!.index === null ? t.addTo(t.lists[editing()!.list]) : t.lists[editing()!.list]) : ""}
      submit={{ label: editing()?.index === null ? t.add : t.done, onPress: save }}
      extra={editing() && editing()!.index !== null && removable(editing()!.list)
        ? <Button variant="danger" label={t.delete} onPress={() => void remove(editing()!.list, editing()!.index!)} /> : undefined}>
      <Field label={editing() ? t.entry[editing()!.list] : ""} error={problem()} help={editing() ? t.listNotes[editing()!.list] : undefined}>
        <TextField label={editing() ? t.entry[editing()!.list] : ""} value={draft()} onChange={draft.set} onSubmit={save} mono invalid={!!problem()}
          placeholder={editing()?.list === "bootstrap" ? "223.5.5.5" : editing()?.list === "filter" ? "+.example.com" : "https://dns.example/dns-query"} />
      </Field>
    </FormDialog>
  </Page>;
}

export function TcpPage(props: { app: DesktopApp }) {
  const tcp = () => tunnelStore.value().tcp;
  const fingerprints = ["none", "safari16", "safari26", "chrome120", "chrome131", "firefox120", "ios14", "edge106", "random"];
  return <Page title="TCP" parents={crumbs(props.app)} id="settings-tcp-page">
    <Section title="TLS" note={t.tlsNote}>
      <Row title="TLS" value="Go TLS" />
      <SelectRow id="settings-fingerprint" title={t.fingerprint} options={fingerprints.map(id => ({ value: id, label: t.fingerprints[id] }))}
        value={tcp().fingerprint || "none"} onChange={id => tunnelStore.setTcp({ fingerprint: id === "none" ? "" : id })} />
    </Section>
    <Section note={t.readSizeNote}>
      <SelectRow title={t.readSize} options={[1024, 2048, 4096, 8192, 16384].map(size => ({ value: String(size), label: String(size) }))}
        value={String(tcp().readSize)} onChange={size => tunnelStore.setTcp({ readSize: Number(size) })} />
    </Section>
    <Section title={t.connectionGroup2} note={t.fastOpenNote}>
      <SwitchRow title={t.fastOpen} checked={tcp().fastOpen} onChange={fastOpen => tunnelStore.setTcp({ fastOpen })} />
      <SelectRow title={t.connectTimeout} options={seconds([5, 10, 20, 30])} value={String(tcp().timeout)} onChange={value => tunnelStore.setTcp({ timeout: Number(value) })} />
      <SelectRow title={t.keepAlive} options={seconds([15, 30, 60, 120])} value={String(tcp().keepAlive)} onChange={value => tunnelStore.setTcp({ keepAlive: Number(value) })} />
    </Section>
  </Page>;
}

const portList = (text: string) => !text.trim() || text.split(",").every(part => {
  const match = /^\s*(\d+)(?:\s*-\s*(\d+))?\s*$/.exec(part);
  return !!match && Number(match[1]) <= 65535 && (!match[2] || (Number(match[2]) <= 65535 && Number(match[2]) >= Number(match[1])));
});

export function UdpPage(props: { app: DesktopApp }) {
  const udp = () => tunnelStore.value().udp;
  const ports = signal(untracked(() => tunnelStore.value().udp.ports));
  const timeout = signal<number | null>(untracked(() => tunnelStore.value().udp.timeout));
  const timeoutTried = signal(false);
  const timeoutValid = () => timeout() !== null && timeout()! >= 1 && timeout()! <= 3600;
  function savePorts() {
    if (portList(ports())) tunnelStore.setUdp({ ports: ports().replace(/\s/g, "") });
  }
  function saveTimeout() {
    timeoutTried.set(true);
    if (timeoutValid()) tunnelStore.setUdp({ timeout: timeout()! });
  }
  return <Page title="UDP" parents={crumbs(props.app)} id="settings-udp-page">
    <Section note={t.forwardNote}>
      <SwitchRow id="settings-udp-forward" title={t.forward} checked={udp().forward} onChange={forward => tunnelStore.setUdp({ forward })} />
    </Section>
    <Section note={t.blockStunNote}>
      <SwitchRow title={t.blockStun} checked={udp().blockStun} onChange={blockStun => tunnelStore.setUdp({ blockStun })} />
    </Section>
    <Section note={t.portsNote}>
      <FieldRow title={t.allowedPorts} value={ports()} placeholder={t.allPorts} width={220} onChange={ports.set} onSubmit={savePorts} onBlur={savePorts}
        invalid={!portList(ports())} error={portList(ports()) ? undefined : t.portsInvalid} />
    </Section>
    <Section note={t.udpTimeoutNote}>
      <NumberRow title={t.udpTimeout} value={timeout()} min={1} max={3600} step={5} onChange={timeout.set} onCommit={saveTimeout}
        error={timeoutTried() && !timeoutValid() ? t.timeoutInvalid : undefined} />
    </Section>
    <Section note={t.blockQuicNote}>
      <SwitchRow title={t.blockQuic} checked={udp().blockQuic} onChange={blockQuic => tunnelStore.setUdp({ blockQuic })} />
      <SelectRow title={t.unsupported} options={(["direct", "reject"] as const).map(id => ({ value: id, label: t.unsupportedOptions[id] }))} value={udp().unsupported}
        onChange={unsupported => tunnelStore.setUdp({ unsupported })} />
    </Section>
  </Page>;
}

export function FrontProxyPage(props: { app: DesktopApp }) {
  const front = () => tunnelStore.value().proxy.front;
  const port = signal<number | null>(untracked(() => tunnelStore.value().proxy.front.port));
  const tried = signal(false);
  const valid = () => port() !== null && port()! >= 1 && port()! <= 65535;
  function savePort() {
    tried.set(true);
    if (valid()) tunnelStore.setFront({ port: port()! });
  }
  return <Page title={t.front} parents={crumbs(props.app)} id="settings-front-page">
    <Section note={t.frontNote}>
      <SwitchRow id="settings-front-enable" title={t.front} checked={front().enabled} onChange={enabled => tunnelStore.setFront({ enabled })} />
    </Section>
    <If when={front().enabled}>
      <Section>
        <SelectRow title={t.proxyType} options={[{ value: "http", label: "HTTP" }, { value: "socks5", label: "SOCKS5" }]} value={front().type}
          onChange={type => tunnelStore.setFront({ type: type as "http" | "socks5" })} />
        <FieldRow title={t.server} value={front().server} placeholder="proxy.example.com" width={240} onChange={server => tunnelStore.setFront({ server: server.trim() })} />
        <NumberRow title={t.serverPort} value={port()} min={1} max={65535} onChange={port.set} onCommit={savePort}
          error={tried() && !valid() ? t.portInvalid : undefined} />
      </Section>
      <Section>
        <FieldRow title={t.user} value={front().user} placeholder={t.optional} width={200} onChange={user => tunnelStore.setFront({ user: user.trim() })} />
        <SecretRow title={t.password} value={front().password} placeholder={t.optional} show={t.showPassword} hide={t.hidePassword}
          onChange={password => tunnelStore.setFront({ password })} />
      </Section>
    </If>
  </Page>;
}
