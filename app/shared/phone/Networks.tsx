import { Clipboard, platform, signal, token, untracked, View } from "nsh";
import { BarAction, Cell, Chip, type ChipTone, type Choice, CollapsingPage, ConfirmSheet, FieldCell, glyphs, Group, IconTile, RadioMark, SwipeRow, Toggle } from "../../ui/Mobile";
import { feel } from "../../ui/feel";
import { groupName } from "../fixtures/rules";
import { business, errorText } from "../live";
import { planStore } from "../state/plans";
import { blankNetwork, exitTargets, gateCountries, networkProblems, networkStore, supports, type GateAssign, type Network, type NetworkDraft, type NetworkKind,
  type NetworkStatus, type TailscaleOptions, type VpnGate, type Warp, type WarpProtocol } from "../state/networks";
import { bilingual, common, say } from "../strings/feedback";

const t = bilingual({
  zh: {
    networks: "组网", exits: "链式出口", none: "无", off: "关闭",
    networksValue: (total: number, online: number) => total === 0 ? "无" : online ? `${online} 个在线` : `${total} 个`,
    exitsValue: (names: string[]) => names.length ? names.join("、") : "关闭", list: (items: string[]) => items.join("、"),
    networksNote: "用来访问自己的设备，只作规则的目标，不当代理出口。", addNetwork: "添加网络", newNetwork: "添加网络", add: "添加", done: "完成",
    kind: "类型", name: "名称", namePlaceholder: "比如：家里", device: "设备名",
    login: "登录方式", logins: { browser: "浏览器登录", key: "认证密钥" } as Record<string, string>,
    loginDetails: { browser: "在浏览器里登录 Tailscale 账户后连上", key: "用管理控制台生成的密钥加入，不用登录" } as Record<string, string>,
    authKey: "认证密钥", authKeyNote: "使用 Tailscale 管理控制台里可复用或临时的认证密钥。", browserNote: "保存后在浏览器里登录 Tailscale，登录后连上。",
    control: "控制服务器 URL", controlNote: "留空时使用 Tailscale 默认的控制服务器；也可以填 Headscale 的地址。", optional: "可选",
    networkId: "网络 ID", networkIdNote: "16 位，在 ZeroTier 的管理页里查看。加入后要等网络管理员授权这台设备。",
    networkName: "网络名称", networkSecret: "网络密钥", peers: "节点地址", peersNote: "一个或几个公共或自建节点，用逗号分开，例如 tcp://public.example.com:11010。",
    via: "经由", direct: "直连", viaNote: "经由策略组时没有点对点直连，只走中继。",
    lowPower: "低电量模式", lowPowerNote: "首次同步网络后，空闲时释放 Tailscale 的网络资源，需要时再连接；空闲期间不刷新网络变化。",
    exitNode: "出口节点", exitNodeNote: "tailnet 里用作出口的设备；留空时只处理 tailnet 的流量。",
    derp: "始终使用 DERP", derpNote: "强制经 DERP 中继服务器转发 Tailscale 流量，不走直接的 UDP 通道。",
    subnets: "使用 Tailscale 子网", subnetsNote: "接受 tailnet 里设备公布的子网路由。",
    resetIdentity: "重置 Tailscale 标识", resetTitle: "重置 Tailscale 标识？", reset: "重置",
    resetNote: "删除本机的 Tailscale 身份与认证密钥，网络改为停用；再启用时作为新设备加入 tailnet。",
    enable: "启用", enableNote: "停用时离开这个网络，设置与登录都保留。", status: "状态",
    statuses: { online: "在线", waiting: "等待授权", connecting: "正在连接", off: "已停用" } as Record<string, string>, waitingSignIn: "等待登录",
    address: "地址", devices: "设备", devicesValue: (n: number) => `${n} 台`, nodeId: "本机节点 ID",
    approvalNote: "在 ZeroTier 的管理页里授权这台设备后连上。点按节点 ID 可以复制。", copied: "已复制本机节点 ID。",
    signIn: "在浏览器里登录", signInNote: "在浏览器里登录 Tailscale 后连上。",
    removeNetwork: "删除网络", removeTitle: (name: string) => `删除「${name}」？`, remove: "删除", cancel: "取消",
    removeNote: "本机的登录状态和密钥一并删除，指向它的规则会拒绝连接。设备要到网络的管理页移除。",
    problems: { nameRequired: "请填写名称", nameTaken: "已有同名的网络", deviceRequired: "请填写设备名", keyRequired: "请填写认证密钥",
      controlInvalid: "填写 https:// 开头的地址", networkIdInvalid: "填写 16 位的网络 ID（0–9、a–f）", networkNameRequired: "请填写网络名称",
      secretRequired: "请填写网络密钥", peersRequired: "至少填写一个节点地址，例如 tcp://public.example.com:11010" } as Record<string, string>,
    tailscaleLine: (address: string | undefined, devices: number | undefined) => address ? `Tailscale · ${address}${devices ? ` · ${devices} 台设备` : ""}` : "Tailscale",
    zerotierLine: (id: string | undefined) => id ? `ZeroTier · 本机 ID ${id}` : "ZeroTier", easytierLine: (address: string | undefined) => address ? `EasyTier · ${address}` : "EasyTier",
    viaLine: (line: string, via: string) => `${line} · 经由 ${via}`,
    exitsNote: "先经过代理节点，再从这里出去。启用的出口可以作规则的目标。",
    warp: "WARP 出口", warpIntro: "Cloudflare 能看到访问的网站，代理节点看不到。启用后，规则可以把流量交给它。", protocol: "协议",
    warpProtocols: { "masque-h2": "MASQUE（HTTP/2）", "masque-h3": "MASQUE（HTTP/3）", wireguard: "WireGuard" } as Record<string, string>,
    warpProtocolNotes: { "masque-h2": "只需要 TCP，任何节点都能当跳板", "masque-h3": "需要节点转发 UDP", wireguard: "需要节点转发 UDP" } as Record<string, string>,
    account: "账户", registeredValue: "已注册", unregistered: "未注册",
    registered: (date: string, device: string) => `${Number(date.slice(5, 7))} 月 ${Number(date.slice(8, 10))} 日注册 · 设备 ${device}`, notRegistered: "启用后自动注册一个免费账户。",
    ready: "已就绪", disabled: "未启用", exitLine: (via: string, detail: string) => `经由 ${via} · ${detail}`,
    gate: "VPN Gate 出口", gateWarnTitle: "换一个 IP，不保护隐私", gateWarn: "服务器由志愿者提供，他们能看到你访问的网站并保留两周日志；请勿用于大流量下载和视频。",
    serverCount: "服务器数量", servers: (n: number) => `${n} 台`, countries: "国家", countriesNote: "一台失效后，分到它的网站可能换到另一个国家的服务器。",
    countriesEmpty: "至少选一个国家。", countryNames: { JP: "日本", KR: "韩国", US: "美国", TH: "泰国" } as Record<string, string>, assign: "分配方式",
    assigns: { site: "按网站分配", rotate: "按连接轮换" } as Record<string, string>,
    assignNotes: { site: "同一网站总走同一台，网站看到的 IP 不变", rotate: "每个连接换一台，网站看到的 IP 会变" } as Record<string, string>,
    serverList: (n: number) => `服务器 · 在用 ${n} 台`, refresh: "立即刷新", refreshing: "正在刷新…", noServers: "启用后列出在用的服务器",
    registering: "正在注册…", registerOnConnect: "连接后经所选的策略组注册一个免费账户。", warpUnsupported: "这台设备暂时不能注册 WARP。",
    registerFailed: (why: string) => `注册未成功：${why}。下次连接时再试。`,
    gateOnConnect: "连接后列出在用的服务器", gateUnsupported: "这台设备暂时取不到 VPN Gate 的服务器", gateFailed: (why: string) => `未能取得服务器：${why}`,
  },
  en: {
    networks: "Networks", exits: "Chained Exits", none: "None", off: "Off",
    networksValue: (total: number, online: number) => total === 0 ? "None" : online ? `${online} Online` : String(total),
    exitsValue: (names: string[]) => names.length ? names.join(", ") : "Off", list: (items: string[]) => items.join(", "),
    networksNote: "To reach your own devices; only rules' targets, not proxy exits.", addNetwork: "Add Network", newNetwork: "Add Network", add: "Add", done: "Done",
    kind: "Type", name: "Name", namePlaceholder: "For example, Home", device: "Device Name",
    login: "Sign In With", logins: { browser: "Browser", key: "Auth Key" },
    loginDetails: { browser: "Connects once you sign in to Tailscale in the browser", key: "Joins with a key from the admin console, no sign-in" },
    authKey: "Auth Key", authKeyNote: "A reusable or ephemeral auth key from the Tailscale admin console.", browserNote: "Once saved, sign in to Tailscale in the browser; it connects after.",
    control: "Control Server URL", controlNote: "Empty uses Tailscale's own control server; a Headscale address works too.", optional: "Optional",
    networkId: "Network ID", networkIdNote: "16 digits, on ZeroTier's admin page. Once joined, the network's admin approves this device.",
    networkName: "Network Name", networkSecret: "Network Secret", peers: "Peers", peersNote: "One or more public or self-hosted peers, separated by commas, such as tcp://public.example.com:11010.",
    via: "Through", direct: "Direct", viaNote: "Through a group there's no direct path, only relays.",
    lowPower: "Low Power Mode", lowPowerNote: "After the first network sync, releases Tailscale's network resources while idle and reconnects when needed; network changes aren't refreshed while idle.",
    exitNode: "Exit Node", exitNodeNote: "A device of the tailnet used as the exit; empty handles only tailnet traffic.",
    derp: "Always Use DERP", derpNote: "Forces Tailscale traffic through DERP relay servers and disables direct UDP paths.",
    subnets: "Use Tailscale Subnets", subnetsNote: "Accepts the subnet routes devices in the tailnet advertise.",
    resetIdentity: "Reset Tailscale Identity", resetTitle: "Reset the Tailscale identity?", reset: "Reset",
    resetNote: "Deletes this device's Tailscale identity and auth key and turns the network off; turned on again, it joins the tailnet as a new device.",
    enable: "Enable", enableNote: "While off, this device leaves the network; its settings and sign-in stay.", status: "Status",
    statuses: { online: "Online", waiting: "Awaiting Approval", connecting: "Connecting", off: "Off" }, waitingSignIn: "Awaiting Sign-In",
    address: "Address", devices: "Devices", devicesValue: (n: number) => String(n), nodeId: "Node ID",
    approvalNote: "Connects once the network's admin approves this device on ZeroTier's admin page. Tap the node ID to copy it.", copied: "Node ID copied.",
    signIn: "Sign In in Browser", signInNote: "Connects once you sign in to Tailscale in the browser.",
    removeNetwork: "Delete Network", removeTitle: (name: string) => `Delete “${name}”?`, remove: "Delete", cancel: "Cancel",
    removeNote: "This device's sign-in and keys are deleted too, and rules that point to it refuse connections. Remove the device on the network's admin page.",
    problems: { nameRequired: "Enter a name", nameTaken: "A network has this name", deviceRequired: "Enter a device name", keyRequired: "Enter the auth key",
      controlInvalid: "Enter an address starting with https://", networkIdInvalid: "Enter the 16-digit network ID (0–9, a–f)", networkNameRequired: "Enter the network name",
      secretRequired: "Enter the network secret", peersRequired: "Enter at least one peer, such as tcp://public.example.com:11010" },
    tailscaleLine: (address: string | undefined, devices: number | undefined) => address ? `Tailscale · ${address}${devices ? ` · ${devices === 1 ? "1 device" : `${devices} devices`}` : ""}` : "Tailscale",
    zerotierLine: (id: string | undefined) => id ? `ZeroTier · node ${id}` : "ZeroTier", easytierLine: (address: string | undefined) => address ? `EasyTier · ${address}` : "EasyTier",
    viaLine: (line: string, via: string) => `${line} · through ${via}`,
    exitsNote: "Traffic leaves through a proxy node first, then from here. Rules can send traffic to an exit that's on.",
    warp: "WARP Exit", warpIntro: "Cloudflare sees the websites you visit; the proxy node doesn't. Once on, rules can send traffic to it.", protocol: "Protocol",
    warpProtocols: { "masque-h2": "MASQUE (HTTP/2)", "masque-h3": "MASQUE (HTTP/3)", wireguard: "WireGuard" },
    warpProtocolNotes: { "masque-h2": "TCP only: any node can carry it", "masque-h3": "Needs a node that forwards UDP", wireguard: "Needs a node that forwards UDP" },
    account: "Account", registeredValue: "Registered", unregistered: "Not Registered",
    registered: (date: string, device: string) => `Registered ${["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][Number(date.slice(5, 7)) - 1]} ${Number(date.slice(8, 10))} · device ${device}`,
    notRegistered: "A free account is registered when you enable it.",
    ready: "Ready", disabled: "Off", exitLine: (via: string, detail: string) => `Through ${via} · ${detail}`,
    gate: "VPN Gate Exit", gateWarnTitle: "Another IP, Not Privacy", gateWarn: "Volunteers run these servers; they see the websites you visit and keep logs for two weeks. Don't use them for large downloads or video.",
    serverCount: "Servers", servers: (n: number) => n === 1 ? "1 server" : `${n} servers`, countries: "Countries", countriesNote: "When a server fails, its websites may move to a server in another country.",
    countriesEmpty: "Choose at least one country.", countryNames: { JP: "Japan", KR: "South Korea", US: "United States", TH: "Thailand" }, assign: "Assignment",
    assigns: { site: "By Website", rotate: "Rotate per Connection" },
    assignNotes: { site: "A website always uses the same server and sees the same IP", rotate: "Each connection takes another server; websites see the IP change" },
    serverList: (n: number) => `Servers · ${n} in use`, refresh: "Refresh Now", refreshing: "Refreshing…", noServers: "Servers in use are listed once it's on",
    registering: "Registering…", registerOnConnect: "A free account is registered through the chosen group once connected.", warpUnsupported: "This device can't register WARP yet.",
    registerFailed: (why: string) => `Registration didn't go through: ${why}. It's tried again on the next connection.`,
    gateOnConnect: "Servers in use are listed once connected", gateUnsupported: "This device can't get VPN Gate's servers yet", gateFailed: (why: string) => `Couldn't get the servers: ${why}`,
  },
});

const android = platform.os === "android";
const kinds: NetworkKind[] = ["tailscale", "zerotier", "easytier"];
const kindLabels: Record<NetworkKind, string> = { tailscale: "Tailscale", zerotier: "ZeroTier", easytier: "EasyTier" };
const tones: Record<NetworkStatus, ChipTone> = { online: "ok", waiting: "warn", connecting: "plain", off: "plain" };

export type NetworkRoute = "tunnel-networks" | "tunnel-exits";
export type ExitRoute = "exit-warp" | "exit-gate";

export const networkSummary = {
  networksTitle: () => t.networks,
  exitsTitle: () => t.exits,
  networks: () => {
    const list = networkStore.networks().filter(item => supports.network(item.kind));
    return t.networksValue(list.length, list.filter(item => item.status === "online").length);
  },
  exits: () => t.exitsValue([...(networkStore.warp().enabled ? ["WARP"] : []), ...(networkStore.gate().enabled && supports.gate() ? ["VPN Gate"] : [])]),
};

export function targetLabel(id: string) {
  if (id === exitTargets.warp) return t.warp;
  if (id === exitTargets.gate) return t.gate;
  return groupName(id);
}

const statusLabel = (network: Network) => network.status === "waiting" && network.kind === "tailscale" ? t.waitingSignIn : t.statuses[network.status];

export function networkLine(network: Network) {
  const line = network.kind === "tailscale" ? t.tailscaleLine(network.status === "off" ? undefined : network.address, network.status === "online" ? network.devices : undefined)
    : network.kind === "zerotier" ? t.zerotierLine(network.address) : t.easytierLine(network.status === "online" ? network.address : undefined);
  return network.via === "DIRECT" ? line : t.viaLine(line, groupName(network.via));
}

const Switch = (row: { title: string; on: boolean; set: (on: boolean) => void; divider?: boolean }) =>
  <Cell title={row.title} divider={row.divider} trailing={<Toggle checked={row.on} label={row.title} onChange={row.set} />} />;

export function NetworksPage(props: { back: () => void; bottom: number; edit: (id: string | null) => void }) {
  const removing = signal<Network | null>(null);
  return <View class="flex-1 bg-background">
    <CollapsingPage title={t.networks} back={props.back} bottom={props.bottom}>
      <Group note={t.networksNote}>
        <Each of={networkStore.networks()} key={network => network.id}>{(network, index) =>
          <SwipeRow remove={() => removing.set(network())} label={`${t.remove} ${network().name}`}>
            <If when={supports.network(network().kind)} else={
              <Cell testID={`network-${network().name}`} title={network().name} note={`${kindLabels[network().kind]} · ${say(common.unsupported)}`}
                divider={index() > 0} disabled label={`${network().name}，${say(common.unsupported)}`} onPress={() => props.edit(network().id)} />
            }>
              <Cell testID={`network-${network().name}`} title={network().name} note={networkLine(network())} divider={index() > 0} chevron
                label={`${network().name}，${statusLabel(network())}`} onPress={() => props.edit(network().id)}
                trailing={<Chip label={statusLabel(network())} tone={tones[network().status]} />} />
            </If>
          </SwipeRow>
        }</Each>
        <Cell testID="add-network" title={t.addNetwork} accent divider={networkStore.networks().length > 0} onPress={() => props.edit(null)} />
      </Group>
    </CollapsingPage>
    <ConfirmSheet open={!!removing()} title={t.removeTitle(removing()?.name ?? "")} message={t.removeNote} icon={glyphs.trash} destructive
      confirm={t.remove} cancel={t.cancel} onClose={() => removing.set(null)}
      onConfirm={() => { const network = removing(); removing.set(null); if (network) networkStore.remove(network.id); }} />
  </View>;
}

export function NetworkPage(props: { id: string | null; back: () => void; bottom: number; choose: (request: Choice) => void }) {
  const existing = untracked(() => props.id ? networkStore.find(props.id) : undefined);
  const live = () => props.id ? networkStore.find(props.id) : undefined;
  const draft = signal<NetworkDraft>(existing ? { ...existing, tailscale: { ...existing.tailscale } } : blankNetwork("tailscale", platform.os === "ios" ? "iphone" : "android"));
  const tried = signal(false);
  const asking = signal<"reset" | "remove" | null>(null);
  const copied = signal(false);
  const kind = () => draft().kind;
  const problems = () => networkProblems(draft(), name => networkStore.networks().some(item => item.name === name && item.id !== props.id));
  const shown = (...keys: (keyof ReturnType<typeof networkProblems>)[]) => {
    if (!tried()) return undefined;
    const code = keys.map(key => problems()[key]).find(Boolean);
    return code ? t.problems[code] : undefined;
  };
  const set = (patch: Partial<NetworkDraft>) => draft.update(item => ({ ...item, ...patch }));
  const setOption = (patch: Partial<TailscaleOptions>) => draft.update(item => ({ ...item, tailscale: { ...item.tailscale, ...patch } }));
  function save() {
    tried.set(true);
    if (Object.keys(problems()).length) return;
    if (existing) networkStore.update(existing.id, draft());
    else networkStore.add(draft());
    props.back();
  }
  const vias = () => [{ id: "DIRECT", label: t.direct },
    ...planStore.plan().groups.filter(group => group.type === "select").map(group => ({ id: group.name, label: groupName(group.name) }))];
  const statusNote = () => {
    const network = live();
    if (!network) return undefined;
    if (network.status === "off") return t.enableNote;
    if (network.status === "waiting") return network.kind === "zerotier" ? copied() ? `${t.approvalNote}\n${t.copied}` : t.approvalNote : t.signInNote;
    return copied() ? t.copied : undefined;
  };
  function copy(id: string) {
    feel.select();
    void Clipboard.writeText(id);
    copied.set(true);
  }
  return <View class="flex-1 bg-background">
    <CollapsingPage title={existing ? existing.name : t.newNetwork} back={props.back} bottom={props.bottom}
      actions={<BarAction testID="network-save" label={existing ? t.done : t.add} onPress={save} dimmed={tried() && Object.keys(problems()).length > 0} />}>
      <If when={!existing}>
        <Group title={t.kind}>
          <Each of={kinds}>{(item, index) =>
            <Cell title={kindLabels[item()]} note={supports.network(item()) ? undefined : say(common.unsupported)} disabled={!supports.network(item())}
              divider={index() > 0} selected={kind() === item()} mark={<RadioMark checked={kind() === item()} />}
              onPress={() => { feel.select(); set({ kind: item(), secret: "", network: "", peers: "" }); tried.set(false); }} />
          }</Each>
        </Group>
      </If>
      <If when={live()}>
        <Group note={statusNote()}>
          <Switch title={t.enable} on={live()!.enabled} set={on => networkStore.setEnabled(live()!.id, on)} />
          <Cell title={t.status} divider trailing={<Chip label={statusLabel(live()!)} tone={tones[live()!.status]} />} />
          <If when={live()!.kind === "zerotier" && live()!.address && live()!.status !== "off"}>
            <Cell testID="network-node-id" title={t.nodeId} value={live()!.address} divider onPress={() => copy(live()!.address!)} />
          </If>
          <If when={live()!.kind !== "zerotier" && live()!.status === "online" && live()!.address}>
            <Cell title={t.address} value={live()!.address} divider />
          </If>
          <If when={live()!.status === "online" && live()!.devices}>
            <Cell title={t.devices} value={t.devicesValue(live()!.devices!)} divider />
          </If>
          <If when={live()!.kind === "tailscale" && live()!.status === "waiting"}>
            <Cell testID="network-sign-in" title={t.signIn} accent divider external onPress={() => networkStore.signIn(live()!.id)} />
          </If>
        </Group>
      </If>
      <Group title={existing ? kindLabels[kind()] : undefined} note={shown("name", "device")}>
        <FieldCell label={t.name} value={draft().name} placeholder={t.namePlaceholder} onChange={name => set({ name })} />
        <FieldCell label={t.device} value={draft().device} divider onChange={device => set({ device })} />
      </Group>
      <If when={kind() === "tailscale"}>
        <Group note={shown("secret") ?? (draft().login === "key" ? t.authKeyNote : t.browserNote)}>
          <Cell title={t.login} value={t.logins[draft().login]} chevron field onPress={() => props.choose({
            title: t.login, value: () => draft().login,
            options: (["browser", "key"] as const).map(id => ({ id, label: t.logins[id], detail: t.loginDetails[id] })),
            choose: id => set({ login: id as "browser" | "key" }),
          })} />
          <If when={draft().login === "key"}>
            <FieldCell label={t.authKey} value={draft().secret} placeholder="tskey-auth-…" mono masked divider onChange={secret => set({ secret })} />
          </If>
        </Group>
        <Group note={shown("control") ?? t.controlNote}>
          <FieldCell label={t.control} value={draft().control} placeholder="https://controlplane.tailscale.com" keyboardType="url" onChange={control => set({ control })} />
        </Group>
      </If>
      <If when={kind() === "zerotier"}>
        <Group note={shown("network") ?? t.networkIdNote}>
          <FieldCell label={t.networkId} value={draft().network} placeholder="8f2a91c3d04e5b17" mono onChange={network => set({ network })} />
        </Group>
      </If>
      <If when={kind() === "easytier"}>
        <Group note={shown("network", "secret")}>
          <FieldCell label={t.networkName} value={draft().network} onChange={network => set({ network })} />
          <FieldCell label={t.networkSecret} value={draft().secret} masked divider onChange={secret => set({ secret })} />
        </Group>
        <Group note={shown("peers") ?? t.peersNote}>
          <FieldCell label={t.peers} value={draft().peers} placeholder="tcp://public.example.com:11010" mono keyboardType="url" onChange={peers => set({ peers })} />
        </Group>
      </If>
      <Group note={t.viaNote}>
        <Cell title={t.via} value={draft().via === "DIRECT" ? t.direct : groupName(draft().via)} chevron field onPress={() => props.choose({
          title: t.via, value: () => draft().via, options: vias(), choose: via => set({ via }),
        })} />
      </Group>
      <If when={kind() === "tailscale"}>
        <Group note={t.lowPowerNote}>
          <Switch title={t.lowPower} on={draft().tailscale.lowPower} set={lowPower => setOption({ lowPower })} />
        </Group>
        <Group note={t.exitNodeNote}>
          <FieldCell label={t.exitNode} value={draft().tailscale.exitNode} placeholder={t.optional} keyboardType="url" onChange={exitNode => setOption({ exitNode })} />
        </Group>
        <Group note={t.derpNote}>
          <Switch title={t.derp} on={draft().tailscale.alwaysDerp} set={alwaysDerp => setOption({ alwaysDerp })} />
        </Group>
        <Group note={t.subnetsNote}>
          <Switch title={t.subnets} on={draft().tailscale.acceptRoutes} set={acceptRoutes => setOption({ acceptRoutes })} />
        </Group>
        <If when={existing}>
          <Group note={t.resetNote}>
            <Cell title={t.resetIdentity} destructive onPress={() => asking.set("reset")} />
          </Group>
        </If>
      </If>
      <If when={existing}>
        <Group><Cell title={t.removeNetwork} destructive onPress={() => asking.set("remove")} /></Group>
      </If>
    </CollapsingPage>
    <ConfirmSheet open={asking() === "reset"} title={t.resetTitle} message={t.resetNote} icon={glyphs.refresh} destructive
      confirm={t.reset} cancel={t.cancel} onClose={() => asking.set(null)}
      onConfirm={() => { asking.set(null); networkStore.resetIdentity(existing!.id); set({ secret: "" }); }} />
    <ConfirmSheet open={asking() === "remove"} title={t.removeTitle(existing?.name ?? "")} message={t.removeNote} icon={glyphs.trash} destructive
      confirm={t.remove} cancel={t.cancel} onClose={() => asking.set(null)}
      onConfirm={() => { asking.set(null); networkStore.remove(existing!.id); props.back(); }} />
  </View>;
}

const exitVias = () => planStore.plan().groups.filter(group => group.nodes).map(group => ({ id: group.name, label: groupName(group.name) }));

export function ExitsPage(props: { back: () => void; bottom: number; open: (route: ExitRoute) => void }) {
  const warp = () => networkStore.warp();
  const gate = () => networkStore.gate();
  return <View class="flex-1 bg-background">
    <CollapsingPage title={t.exits} back={props.back} bottom={props.bottom}>
      <Group note={t.exitsNote}>
        <Cell testID="exit-warp" title={t.warp} note={t.exitLine(groupName(warp().via), t.warpProtocols[warp().protocol])} chevron
          label={`${t.warp}，${warp().enabled ? t.ready : t.disabled}`} onPress={() => props.open("exit-warp")}
          trailing={<Chip label={warp().enabled ? t.ready : t.disabled} tone={warp().enabled ? "ok" : "plain"} />} />
        <If when={supports.gate()} else={
          <Cell testID="exit-gate" title={t.gate} note={say(common.unsupported)} divider disabled label={`${t.gate}，${say(common.unsupported)}`}
            onPress={() => props.open("exit-gate")} />
        }>
          <Cell testID="exit-gate" title={t.gate} note={t.exitLine(groupName(gate().via), t.list(gate().countries.map(code => t.countryNames[code])))}
            chevron divider label={`${t.gate}，${gate().enabled ? t.ready : t.disabled}`} onPress={() => props.open("exit-gate")}
            trailing={<Chip label={gate().enabled ? t.ready : t.disabled} tone={gate().enabled ? "ok" : "plain"} />} />
        </If>
      </Group>
    </CollapsingPage>
  </View>;
}

export function WarpPage(props: { back: () => void; bottom: number; choose: (request: Choice) => void }) {
  const warp = () => networkStore.warp();
  const set = (patch: Partial<Omit<Warp, "registered">>) => networkStore.setWarp({ enabled: warp().enabled, via: warp().via, protocol: warp().protocol, ...patch });
  const account = () => warp().registered;
  const accountNote = () => {
    const registered = account();
    if (registered) return t.registered(registered.date, registered.device);
    if (!warp().enabled || !business()) return t.notRegistered;
    const failure = networkStore.failure("warp");
    if (failure === "unsupported_method") return t.warpUnsupported;
    if (failure) return t.registerFailed(errorText(failure));
    return networkStore.online() ? t.registering : t.registerOnConnect;
  };
  return <View class="flex-1 bg-background">
    <CollapsingPage title={t.warp} back={props.back} bottom={props.bottom}>
      <Group note={t.warpIntro}>
        <Switch title={t.enable} on={warp().enabled} set={enabled => set({ enabled })} />
      </Group>
      <Group note={t.warpProtocolNotes[warp().protocol]}>
        <Cell title={t.via} value={groupName(warp().via)} chevron field onPress={() => props.choose({
          title: t.via, value: () => warp().via, options: exitVias(), choose: via => set({ via }),
        })} />
        <Cell title={t.protocol} value={t.warpProtocols[warp().protocol]} chevron field divider onPress={() => props.choose({
          title: t.protocol, value: () => warp().protocol,
          options: (["masque-h2", "masque-h3", "wireguard"] as const).map(id => ({ id, label: t.warpProtocols[id], detail: t.warpProtocolNotes[id] })),
          choose: id => set({ protocol: id as WarpProtocol }),
        })} />
      </Group>
      <Group>
        <Cell title={t.account} value={account() ? t.registeredValue : t.unregistered}
          note={accountNote()} />
      </Group>
    </CollapsingPage>
  </View>;
}

export function GatePage(props: { back: () => void; bottom: number; choose: (request: Choice) => void }) {
  const gate = () => networkStore.gate();
  const set = (patch: Partial<Omit<VpnGate, "servers">>) => networkStore.setGate({ enabled: gate().enabled, via: gate().via, count: gate().count,
    countries: gate().countries, assign: gate().assign, ...patch });
  const refused = signal(false);
  function toggle(country: string) {
    const on = gate().countries.includes(country);
    if (on && gate().countries.length === 1) { refused.set(true); return; }
    refused.set(false);
    feel.select();
    set({ countries: on ? gate().countries.filter(item => item !== country) : gateCountries.filter(item => item === country || gate().countries.includes(item)) });
  }
  const servers = () => gate().servers;
  const noServers = () => {
    if (!gate().enabled || !business()) return t.noServers;
    const failure = networkStore.failure("gate");
    if (failure === "unsupported_method") return t.gateUnsupported;
    if (failure) return t.gateFailed(errorText(failure));
    return networkStore.refreshing() ? t.refreshing : t.gateOnConnect;
  };
  return <View class="flex-1 bg-background">
    <CollapsingPage title={t.gate} back={props.back} bottom={props.bottom}>
      <Group>
        <Cell tile={<IconTile path={glyphs.alert} tint={token("tile-orange")} />} title={t.gateWarnTitle} note={t.gateWarn} />
      </Group>
      <Group>
        <Switch title={t.enable} on={gate().enabled} set={enabled => set({ enabled })} />
      </Group>
      <Group note={t.assignNotes[gate().assign]}>
        <Cell title={t.via} value={groupName(gate().via)} chevron field onPress={() => props.choose({
          title: t.via, value: () => gate().via, options: exitVias(), choose: via => set({ via }),
        })} />
        <Cell title={t.serverCount} value={t.servers(gate().count)} chevron field divider onPress={() => props.choose({
          title: t.serverCount, value: () => String(gate().count), options: [1, 2, 3, 4, 5].map(n => ({ id: String(n), label: t.servers(n) })),
          choose: id => set({ count: Number(id) }),
        })} />
        <Cell title={t.assign} value={t.assigns[gate().assign]} chevron field divider onPress={() => props.choose({
          title: t.assign, value: () => gate().assign,
          options: (["site", "rotate"] as const).map(id => ({ id, label: t.assigns[id], detail: t.assignNotes[id] })),
          choose: id => set({ assign: id as GateAssign }),
        })} />
      </Group>
      <Group title={t.countries} note={refused() ? t.countriesEmpty : t.countriesNote}>
        <Each of={gateCountries}>{(country, index) => {
          const on = () => gate().countries.includes(country());
          return <Cell title={t.countryNames[country()]} divider={index() > 0} selected={on()} onPress={() => toggle(country())}
            mark={<RadioMark checked={on()} multiple={android} />} />;
        }}</Each>
      </Group>
      <Group title={t.serverList(servers().length)}>
        <Each of={servers()} key={server => server.name}>{(server, index) =>
          <Cell title={server().name} note={t.countryNames[server().country]} value={`${server().latency} ms`} divider={index() > 0} />
        }</Each>
        <If when={!servers().length}><Cell title={noServers()} /></If>
        <Cell testID="gate-refresh" title={networkStore.refreshing() ? t.refreshing : t.refresh} accent divider disabled={networkStore.refreshing()}
          onPress={() => void networkStore.refresh(gate().countries, gate().count)} />
      </Group>
    </CollapsingPage>
  </View>;
}
