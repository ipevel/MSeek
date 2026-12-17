import { signal, untracked, View } from "nsh";
import { BarAction, Cell, type Choice, CollapsingPage, ConfirmSheet, FieldCell, glyphs, Group } from "../../ui/Mobile";
import { dnsStore, type DnsList, validEntry } from "../state/dns";
import { bilingual } from "../strings/feedback";

const t = bilingual({
  zh: {
    title: "DNS", mode: "模式", modeDetails: { "fake-ip": "应用先拿到保留地址，由节点解析，连接更快", "redir-host": "先在本机解析，应用拿到真实地址，兼容性更好" } as Record<string, string>,
    modes: { "fake-ip": "Fake-IP", "redir-host": "真实 IP" } as Record<string, string>,
    lists: { overseas: "境外域名", domestic: "国内域名", nodes: "节点域名", bootstrap: "引导 DNS", filter: "Fake-IP 排除" } as Record<string, string>,
    notes: {
      overseas: "其余域名按规则发往这些服务器（DoH、DoT、DoQ 或 IP）。",
      domestic: "国内和局域网域名（geosite:cn、private），直连查询。",
      nodes: "解析节点服务器自己的域名，直连查询。",
      bootstrap: "解析上面这些服务器自己的域名，只能填 IP。",
      filter: "这些域名不用 Fake-IP，直接返回真实地址；+. 匹配所有子域名。",
    } as Record<string, string>,
    add: "添加", entry: { overseas: "服务器", domestic: "服务器", nodes: "服务器", bootstrap: "IP 地址", filter: "域名" } as Record<string, string>,
    placeholder: { overseas: "https://dns.example/dns-query", domestic: "https://dns.example/dns-query", nodes: "https://dns.example/dns-query",
      bootstrap: "223.5.5.5", filter: "+.example.com" } as Record<string, string>,
    done: "完成", remove: "删除", cancel: "取消", removeTitle: "删除这一项？", invalid: { server: "填 https://、tls://、quic:// 开头的地址或 IP", bootstrap: "只能填 IP 地址", filter: "填域名，可用 + 和 *" } as Record<string, string>,
    maintenance: "维护", flushCache: "清除 DNS 缓存", flushFakeIp: "清除 Fake-IP 记录", cleared: "已清除",
    reset: "恢复默认", resetTitle: "恢复默认 DNS？", resetNote: "模式与所有列表回到内置的设置。",
  },
  en: {
    title: "DNS", mode: "Mode", modeDetails: { "fake-ip": "Apps get a reserved address; the node resolves: faster", "redir-host": "Resolved here first; apps get real addresses: more compatible" },
    modes: { "fake-ip": "Fake-IP", "redir-host": "Real IP" },
    lists: { overseas: "Other Domains", domestic: "Domestic Domains", nodes: "Node Domains", bootstrap: "Bootstrap DNS", filter: "Fake-IP Exceptions" },
    notes: {
      overseas: "Every other name goes to these servers the way the rules send traffic (DoH, DoT, DoQ or an IP).",
      domestic: "Domestic and local names (geosite:cn, private), resolved directly.",
      nodes: "The proxy servers' own names, resolved directly.",
      bootstrap: "Resolves the servers' own names above: IP addresses only.",
      filter: "These names get real addresses, not Fake-IP; +. matches every subdomain.",
    },
    add: "Add", entry: { overseas: "Server", domestic: "Server", nodes: "Server", bootstrap: "IP Address", filter: "Domain" },
    placeholder: { overseas: "https://dns.example/dns-query", domestic: "https://dns.example/dns-query", nodes: "https://dns.example/dns-query",
      bootstrap: "223.5.5.5", filter: "+.example.com" },
    done: "Done", remove: "Delete", cancel: "Cancel", removeTitle: "Delete this entry?", invalid: { server: "Use an https://, tls:// or quic:// address, or an IP", bootstrap: "IP addresses only", filter: "A domain; + and * allowed" },
    maintenance: "Maintenance", flushCache: "Clear DNS Cache", flushFakeIp: "Clear Fake-IP Records", cleared: "Cleared",
    reset: "Restore Defaults", resetTitle: "Restore the default DNS?", resetNote: "The mode and every list go back to the built-in settings.",
  },
});

const lists: DnsList[] = ["overseas", "domestic", "nodes", "bootstrap"];
const keepsOne = (list: DnsList) => list !== "filter";

export function DnsPage(props: { back: () => void; bottom: number; choose: (request: Choice) => void; edit: (list: DnsList, index: number | null) => void }) {
  const store = dnsStore;
  const value = () => store.value();
  const resetting = signal(false);
  const List = (list: DnsList) => <Group title={t.lists[list]} note={list === "bootstrap" || list === "filter" ? t.notes[list] : undefined}>
    <Each of={value()[list]}>{(entry, index) =>
      <Cell title={entry()} chevron divider={index() > 0} onPress={() => props.edit(list, index())} />
    }</Each>
    <Cell title={t.add} accent divider={value()[list].length > 0} onPress={() => props.edit(list, null)} />
  </Group>;
  return <View class="flex-1 bg-background">
    <CollapsingPage title={t.title} back={props.back} bottom={props.bottom}>
      <Group>
        <Cell title={t.mode} value={t.modes[value().mode]} chevron field onPress={() => props.choose({
          title: t.mode, value: () => value().mode,
          options: (["fake-ip", "redir-host"] as const).map(id => ({ id, label: t.modes[id], detail: t.modeDetails[id] })),
          choose: id => store.setMode(id as "fake-ip" | "redir-host"),
        })} />
      </Group>
      {lists.map(List)}
      <If when={value().mode === "fake-ip"}>{List("filter")}</If>
      <Group title={t.maintenance}>
        <Cell title={t.flushCache} accent value={store.flushed() === "cache" ? t.cleared : undefined} onPress={store.flushCache} />
        <If when={value().mode === "fake-ip"}>
          <Cell title={t.flushFakeIp} accent divider value={store.flushed() === "fake-ip" ? t.cleared : undefined} onPress={store.flushFakeIp} />
        </If>
      </Group>
      <Group>
        <Cell title={t.reset} accent disabled={store.isDefault()} onPress={() => resetting.set(true)} />
      </Group>
    </CollapsingPage>
    <ConfirmSheet open={resetting()} title={t.resetTitle} message={t.resetNote} icon={glyphs.refresh}
      confirm={t.reset} cancel={t.cancel} onClose={() => resetting.set(false)}
      onConfirm={() => { resetting.set(false); store.reset(); }} />
  </View>;
}

export function DnsEntryPage(props: { list: DnsList; index: number | null; back: () => void; bottom: number }) {
  const store = dnsStore;
  const existing = props.index !== null;
  const draft = signal(untracked(() => existing ? store.value()[props.list][props.index!] ?? "" : ""));
  const removing = signal(false);
  const valid = () => validEntry(props.list, draft());
  const problem = () => draft().trim() && !valid()
    ? t.invalid[props.list === "bootstrap" ? "bootstrap" : props.list === "filter" ? "filter" : "server"] : undefined;
  const removable = () => existing && (!keepsOne(props.list) || store.value()[props.list].length > 1);
  function save() {
    if (!valid()) return;
    store.put(props.list, props.index, draft());
    props.back();
  }
  return <View class="flex-1 bg-background">
    <CollapsingPage title={t.lists[props.list]} back={props.back} bottom={props.bottom} actions={<BarAction label={t.done} onPress={save} dimmed={!valid()} />}>
      <Group note={problem()}>
        <FieldCell label={t.entry[props.list]} value={draft()} placeholder={t.placeholder[props.list]} mono
          keyboardType="url" onChange={value => draft.set(value)} />
      </Group>
      <If when={removable()}>
        <Group><Cell title={t.remove} destructive onPress={() => removing.set(true)} /></Group>
      </If>
    </CollapsingPage>
    <ConfirmSheet open={removing()} title={t.removeTitle} message={draft()} icon={glyphs.trash} destructive
      confirm={t.remove} cancel={t.cancel} onClose={() => removing.set(false)}
      onConfirm={() => { removing.set(false); store.remove(props.list, props.index!); props.back(); }} />
  </View>;
}
