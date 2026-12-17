import { platform, signal, token, untracked, View } from "nsh";
import { BarAction, Cell, type Choice, CollapsingPage, ConfirmSheet, FieldCell, glyphs, Group, IconTile, RadioMark, SwipeRow, Toggle } from "../../ui/Mobile";
import { feel } from "../../ui/feel";
import { type OnDemandAction, type OnDemandMode, type OnDemandNetwork, type OnDemandRule, tunnelStore } from "../state/tunnel";
import { bilingual } from "../strings/feedback";
import { business } from "../live";

const t = bilingual({
  zh: {
    title: "隧道", profile: "VPN 配置", allowed: "已允许", profileNote: "系统设置 › VPN 里也能看到这个配置。",
    onDemand: "按需连接", tunnel: "隧道", proxy: "代理", tcp: "TCP", udp: "UDP",
    on: "开启", off: "关闭",
    modes: { off: "关闭", always: "始终开启", rules: "按规则连接" } as Record<string, string>,
    modeDetails: {
      off: "只在你点「连接」时连接",
      always: "断开后自动重连，网络变化时也保持连接",
      rules: "按下面的规则，在指定的网络上连接或断开",
    } as Record<string, string>,
    rules: "规则", rulesNote: "从上到下，第一条符合当前网络的规则生效；都不符合时保持现状。", addRule: "添加规则",
    networks: { any: "任意网络", wifi: "Wi-Fi", cellular: "蜂窝网络", ethernet: "有线网络" } as Record<string, string>,
    wifiNamed: (names: string[]) => `Wi-Fi「${names.join("、")}」`, anyWifi: "任意 Wi-Fi", actions: { connect: "连接", disconnect: "断开", ignore: "不处理" } as Record<string, string>,
    actionDetails: { connect: "连上隧道", disconnect: "断开隧道", ignore: "已连接就保持，未连接就不连" } as Record<string, string>,
    rule: "规则", newRule: "新规则", network: "网络", ssids: "Wi-Fi 名称", ssidsPlaceholder: "不填即任意 Wi-Fi",
    ssidsNote: "多个名称用逗号分开。", action: "动作", done: "完成", removeRule: "删除规则", removeTitle: "删除这条规则？", cancel: "取消",
    enforce: "强制路由", enforceNote: "开启后，隧道的路由优先于本地网络自己定义的路由。默认关闭。",
    ignoredNote: "开启「包括所有网络」时，系统不再看「强制路由」。",
    includeLocal: "包括本地网络", includeLocalNote: "开启「包括所有网络」或「强制路由」时才有效。关闭时，本地网络的连接不经过隧道；与「强制路由」一起开启时，隧道的路由也用于本地网络。",
    includeAPNs: "包括 APNs", includeAPNsNote: "开启后，苹果推送通知服务（APNs）的流量也经过隧道。",
    includeCellular: "包括蜂窝服务", includeCellularNote: "开启后，蜂窝服务的可路由流量（VoLTE、Wi-Fi 通话、IMS、彩信、可视语音信箱等）也经过隧道。",
    fakeIp: "Fake IP 范围", fakeIpNote: "改动后重新连接隧道才生效。", cidrInvalid: "填 CIDR 网段，例如 198.18.0.0/16。",
    scope: "接管范围", includeAll: "包括所有网络", includeAllNote: "开启后，所有网络流量都经过隧道（少数系统流量除外），重连时也不绕过。",
    excludeLocal: "局域网直连", excludeAPNs: "推送通知不经过隧道", excludeCellular: "电话与短信不经过隧道",
    scopeNote: "局域网直连：打印机、投屏等局域网设备不经过隧道。", excludeLocalNote: "打印机、投屏等局域网设备不经过隧道。",
    sleep: "睡眠时断开", sleepNote: "锁屏睡眠时断开，唤醒后按「按需连接」重新连接。",
    compat: "兼容模式", compatNote: "开启后，隧道不设为默认路由，应用经系统代理使用它，可改善与个别应用的兼容问题。",
    front: "前置代理", frontNote: "开启后，连接每个节点都先经过这个代理。",
    local: "代理设置", localNote: "系统代理指向的本机代理。", localType: "代理类型", localPort: "代理端口", localAddress: "代理地址",
    proxyTypes: { http: "HTTP", socks5: "SOCKS5" } as Record<string, string>, server: "服务器", port: "端口",
    tlsNote: "Reality 节点始终用内核自带的实现；指纹决定 TLS 握手模仿哪种客户端，用于自身没有设置指纹的节点。",
    fingerprint: "指纹", notWithNetwork: "系统自带",
    fingerprints: { "": "不模仿", safari16: "Safari 16.0", safari26: "Safari 26", chrome120: "Chrome 120", chrome131: "Chrome 131",
      firefox120: "Firefox 120", ios14: "iOS 14", edge106: "Edge 106", random: "随机" } as Record<string, string>,
    fingerprintDetails: { safari26: "支持 X25519MLKEM768", chrome131: "支持 X25519MLKEM768", random: "每次连接随机选一种" } as Record<string, string>,
    libraries: { rustls: "内置", network: "系统" } as Record<string, string>,
    libraryDetails: { rustls: "Rustls/TLS 1.3/全部 iOS/内存更低", network: "Network/TLS 1.3/iOS 12 及以上/系统指纹" } as Record<string, string>,
    readSize: "最大读取长度", readSizeNote: "每次从连接读取的最大字节数。数值越大吞吐越高，占用内存也越多。", connection: "连接",
    share: "代理共享", shareNote: "开启后，同一局域网的其他设备可以把这台手机当作 HTTP / SOCKS5 代理。",
    address: "局域网地址", httpPort: "HTTP 端口", socksPort: "SOCKS5 端口", user: "用户名", password: "密码", optional: "可选",
    authNote: "设置后，连接代理需要这组用户名与密码。",
    fastOpen: "TCP 快速打开", fastOpenNote: "握手时就带上数据，减少一次往返；个别网络不支持时会自动退回。",
    timeout: "连接超时", keepAlive: "保持连接间隔", seconds: (value: number) => `${value} 秒`,
    forward: "启用转发", forwardNote: "开启时，UDP 流量按配置的规则转发；关闭时，全部 UDP 流量直连。", blockQuic: "阻止 QUIC",
    blockStun: "禁用 STUN", blockStunNote: "开启后阻止 STUN，防止 WebRTC 泄露你的真实 IP 地址。",
    ports: "允许端口", allPorts: "全部端口", portsNote: "留空时允许所有端口；填 0 时不允许任何端口。多个端口或范围用逗号分开，例如 53,443,1000-2000。",
    udpTimeoutNote: "UDP 会话多久没有数据就结束，单位是秒。",
    blockQuicNote: "阻止 UDP 443，让 HTTP/3 回落到 TCP；节点对 UDP 支持不好时有用。",
    udpTimeout: "UDP 会话超时", unsupported: "节点不支持 UDP 时",
    unsupportedOptions: { direct: "直连", reject: "拒绝" } as Record<string, string>,
  },
  en: {
    title: "Tunnel", profile: "VPN Configuration", allowed: "Allowed", profileNote: "This configuration also shows in Settings › VPN.",
    onDemand: "Connect On Demand", tunnel: "Tunnel", proxy: "Proxy", tcp: "TCP", udp: "UDP",
    on: "On", off: "Off",
    modes: { off: "Off", always: "Always On", rules: "By Rules" },
    modeDetails: {
      off: "Connects only when you tap Connect",
      always: "Reconnects after it drops and through network changes",
      rules: "Connects or disconnects on the networks the rules below name",
    },
    rules: "Rules", rulesNote: "From the top, the first rule that fits the current network applies; with none, nothing changes.", addRule: "Add Rule",
    networks: { any: "Any Network", wifi: "Wi-Fi", cellular: "Cellular", ethernet: "Ethernet" },
    wifiNamed: (names: string[]) => `Wi-Fi “${names.join("”, “")}”`, anyWifi: "Any Wi-Fi", actions: { connect: "Connect", disconnect: "Disconnect", ignore: "Leave As Is" },
    actionDetails: { connect: "Brings the tunnel up", disconnect: "Takes the tunnel down", ignore: "Stays connected if it is, doesn't connect if not" },
    rule: "Rule", newRule: "New Rule", network: "Network", ssids: "Wi-Fi Names", ssidsPlaceholder: "Empty for any Wi-Fi",
    ssidsNote: "Separate names with commas.", action: "Action", done: "Done", removeRule: "Delete Rule", removeTitle: "Delete this rule?", cancel: "Cancel",
    enforce: "Enforce Routes", enforceNote: "When on, the tunnel's routes win over routes the local network defines. Off by default.",
    ignoredNote: "With Include All Networks on, the system ignores Enforce Routes.",
    includeLocal: "Include Local Network", includeLocalNote: "Applies with Include All Networks or Enforce Routes on. When off, local network connections stay outside the tunnel; with Enforce Routes, on applies the tunnel's routes to the local network too.",
    includeAPNs: "Include APNs", includeAPNsNote: "When on, Apple Push Notification service traffic goes through the tunnel too.",
    includeCellular: "Include Cellular Services", includeCellularNote: "When on, cellular services' routable traffic (VoLTE, Wi-Fi Calling, IMS, MMS, visual voicemail and more) goes through the tunnel too.",
    fakeIp: "Fake IP Range", fakeIpNote: "A change applies once the tunnel reconnects.", cidrInvalid: "A CIDR range, such as 198.18.0.0/16.",
    scope: "Coverage", includeAll: "Include All Networks", includeAllNote: "When on, all network traffic goes through the tunnel (bar a few system exceptions), even while it reconnects.",
    excludeLocal: "Direct Local Network", excludeAPNs: "Push Notifications Bypass", excludeCellular: "Calls and Texts Bypass",
    scopeNote: "Direct Local Network: printers, casting and other local devices stay outside the tunnel.",
    excludeLocalNote: "Printers, casting and other local devices stay outside the tunnel.",
    sleep: "Disconnect on Sleep", sleepNote: "Disconnects while the device sleeps; Connect On Demand reconnects it when it wakes.",
    compat: "Compatibility Mode", compatNote: "When on, the tunnel isn't the default route; apps use it through the system proxy, which helps a few apps that don't work otherwise.",
    front: "Front Proxy", frontNote: "When on, every node is reached through this proxy first.",
    local: "Proxy Settings", localNote: "The local proxy the system proxy points to.", localType: "Proxy Type", localPort: "Proxy Port", localAddress: "Proxy Address",
    proxyTypes: { http: "HTTP", socks5: "SOCKS5" }, server: "Server", port: "Port",
    tlsNote: "The TLS library the core uses; the fingerprint is the client whose TLS handshake it imitates, for nodes that don't set their own.",
    fingerprint: "Fingerprint", notWithNetwork: "The System's",
    fingerprints: { "": "None", safari16: "Safari 16.0", safari26: "Safari 26", chrome120: "Chrome 120", chrome131: "Chrome 131",
      firefox120: "Firefox 120", ios14: "iOS 14", edge106: "Edge 106", random: "Random" },
    fingerprintDetails: { safari26: "Supports X25519MLKEM768", chrome131: "Supports X25519MLKEM768", random: "A random one for each connection" },
    libraries: { rustls: "Built-in", network: "System" },
    libraryDetails: { rustls: "Rustls/TLS 1.3/All iOS/Lower memory", network: "Network/TLS 1.3/iOS 12+/System fingerprint" },
    readSize: "Maximum Read Length", readSizeNote: "The most bytes read from a connection at a time. Larger is faster but holds more memory.", connection: "Connection",
    share: "Proxy Sharing", shareNote: "When on, other devices on the local network can use this phone as an HTTP / SOCKS5 proxy.",
    address: "Local Address", httpPort: "HTTP Port", socksPort: "SOCKS5 Port", user: "User", password: "Password", optional: "Optional",
    authNote: "When set, connecting to the proxy takes this user and password.",
    fastOpen: "TCP Fast Open", fastOpenNote: "Sends data with the handshake, saving a round trip; falls back where a network doesn't allow it.",
    timeout: "Connection Timeout", keepAlive: "Keep-Alive Interval", seconds: (value: number) => `${value} s`,
    forward: "Forward UDP", forwardNote: "When on, UDP follows the configured rules; when off, all UDP goes direct.", blockQuic: "Block QUIC",
    blockStun: "Block STUN", blockStunNote: "When on, STUN is blocked so WebRTC can't reveal your real IP address.",
    ports: "Allowed Ports", allPorts: "All ports", portsNote: "Empty allows every port; 0 allows none. Separate ports or ranges with commas, such as 53,443,1000-2000.",
    udpTimeoutNote: "How long a UDP session lasts without traffic, in seconds.",
    blockQuicNote: "Blocks UDP 443 so HTTP/3 falls back to TCP; useful when the nodes handle UDP poorly.",
    udpTimeout: "UDP Session Timeout", unsupported: "When a Node Has No UDP",
    unsupportedOptions: { direct: "Go Direct", reject: "Refuse" },
  },
});

type Tint = "tile-gray" | "tile-cyan" | "tile-red" | "tile-green" | "tile-indigo" | "tile-orange" | "tile-blue";
const Switch = (row: { title: string; on: boolean; set: (on: boolean) => void; path?: string; tint?: Tint; divider?: boolean }) =>
  <Cell title={row.title} divider={row.divider} tile={row.path ? <IconTile path={row.path} tint={token(row.tint ?? "tile-gray")} /> : undefined}
    trailing={<Toggle checked={row.on} label={row.title} onChange={row.set} />} />;
function Seconds(props: { title: string; value: number; options: number[]; set: (value: number) => void; choose: (request: Choice) => void; divider?: boolean }) {
  return <Cell title={props.title} value={t.seconds(props.value)} chevron field divider={props.divider} onPress={() => props.choose({
    title: props.title, value: () => String(props.value), options: props.options.map(value => ({ id: String(value), label: t.seconds(value) })),
    choose: id => props.set(Number(id)),
  })} />;
}

export function onDemandTitle(rule: Pick<OnDemandRule, "network" | "ssids">) {
  if (rule.network !== "wifi") return t.networks[rule.network];
  return rule.ssids.length ? t.wifiNamed(rule.ssids) : t.anyWifi;
}

export type TunnelRoute = "on-demand" | "tunnel-options" | "tunnel-proxy" | "tunnel-tcp" | "tunnel-udp";
export const tunnelSummary = {
  onDemand: () => t.modes[tunnelStore.value().onDemand],
  proxy: () => tunnelStore.value().proxy.compat ? t.compat : tunnelStore.value().proxy.share ? t.share : "",
  udp: () => tunnelStore.value().udp.forward ? t.on : t.off,
};

export function TunnelOptionsPage(props: { back: () => void; bottom: number; editFakeIp: () => void }) {
  const store = tunnelStore;
  const value = () => store.value();
  const routed = () => value().includeAll || value().enforceRoutes;
  if (platform.os === "android") return <View class="flex-1 bg-background">
    <CollapsingPage title={t.tunnel} back={props.back} bottom={props.bottom}>
      <Group note={t.excludeLocalNote}>
        <Switch title={t.excludeLocal} on={value().excludeLocal} set={on => store.set({ excludeLocal: on })} />
      </Group>
      <Group title="Fake IP" note={t.fakeIpNote}>
        <Cell title={t.fakeIp} value={value().fakeIpRange} chevron onPress={props.editFakeIp} />
      </Group>
    </CollapsingPage>
  </View>;
  return <View class="flex-1 bg-background">
    <CollapsingPage title={t.tunnel} back={props.back} bottom={props.bottom}>
      <Group note={`${t.enforceNote}\n${t.ignoredNote}`}>
        <Switch title={t.enforce} on={value().enforceRoutes} set={on => store.set({ enforceRoutes: on })} />
      </Group>
      <Group title={t.includeAll} note={`${t.includeAllNote}\n${t.ignoredNote}`}>
        <Switch title={t.includeAll} on={value().includeAll} set={on => store.set({ includeAll: on })} />
      </Group>
      <Group title={t.includeLocal} note={t.includeLocalNote}>
        <Cell title={t.includeLocal} disabled={!routed()}
          trailing={<Toggle checked={routed() && !value().excludeLocal} disabled={!routed()} label={t.includeLocal} onChange={on => store.set({ excludeLocal: !on })} />} />
      </Group>
      <Group title={t.includeAPNs} note={t.includeAPNsNote}>
        <Switch title={t.includeAPNs} on={!value().excludeAPNs} set={on => store.set({ excludeAPNs: !on })} />
      </Group>
      <Group title={t.includeCellular} note={t.includeCellularNote}>
        <Switch title={t.includeCellular} on={!value().excludeCellular} set={on => store.set({ excludeCellular: !on })} />
      </Group>
      <Group title="Fake IP" note={t.fakeIpNote}>
        <Cell title={t.fakeIp} value={value().fakeIpRange} chevron onPress={props.editFakeIp} />
      </Group>
    </CollapsingPage>
  </View>;
}

export function FakeIpPage(props: { back: () => void; bottom: number }) {
  const store = tunnelStore;
  const draft = signal(untracked(() => store.value().fakeIpRange));
  const valid = () => /^(\d{1,3})(\.\d{1,3}){3}\/(\d|[12]\d|3[0-2])$/.test(draft().trim())
    && draft().trim().split("/")[0].split(".").every(part => Number(part) <= 255);
  function save() {
    if (!valid()) return;
    store.set({ fakeIpRange: draft().trim() });
    props.back();
  }
  return <View class="flex-1 bg-background">
    <CollapsingPage title={t.fakeIp} back={props.back} bottom={props.bottom} actions={<BarAction label={t.done} onPress={save} dimmed={!valid()} />}>
      <Group note={draft().trim() && !valid() ? t.cidrInvalid : t.fakeIpNote}>
        <FieldCell label={t.fakeIp} value={draft()} placeholder="198.18.0.0/16" mono keyboardType="url" onChange={value => draft.set(value)} />
      </Group>
    </CollapsingPage>
  </View>;
}

export function ProxyPage(props: { back: () => void; bottom: number; choose: (request: Choice) => void; open: (route: "proxy-share" | "proxy-front") => void }) {
  const store = tunnelStore;
  const proxy = () => store.value().proxy;
  const port = (text: string) => Math.max(1, Math.min(65535, Number(text.replace(/\D/g, "")) || 0));
  return <View class="flex-1 bg-background">
    <CollapsingPage title={t.proxy} back={props.back} bottom={props.bottom}>
      <Group title={t.compat} note={t.compatNote}>
        <Switch title={t.compat} on={proxy().compat} set={on => store.setProxy({ compat: on })} />
      </Group>
      <Group title={t.share}>
        <Cell title={t.share} value={proxy().share ? t.on : t.off} chevron onPress={() => props.open("proxy-share")} />
      </Group>
      <Group title={t.front} note={t.frontNote}>
        <Cell title={t.front} value={proxy().front.enabled && proxy().front.server ? `${proxy().front.server}:${proxy().front.port}` : t.off} chevron
          onPress={() => props.open("proxy-front")} />
      </Group>
      <Group title={t.local}>
        <Cell title={t.localType} value={t.proxyTypes[proxy().localType]} chevron field onPress={() => props.choose({
          title: t.localType, value: () => proxy().localType,
          options: (["http", "socks5"] as const).map(id => ({ id, label: t.proxyTypes[id] })),
          choose: id => store.setProxy({ localType: id as "http" | "socks5" }),
        })} />
        <FieldCell label={t.localPort} value={String(proxy().localPort)} keyboardType="number-pad" divider onChange={text => store.setProxy({ localPort: port(text) })} />
        <FieldCell label={t.localAddress} value={proxy().localAddress} keyboardType="url" divider onChange={text => store.setProxy({ localAddress: text.trim() })} />
      </Group>
    </CollapsingPage>
  </View>;
}

export function ProxySharePage(props: { back: () => void; bottom: number }) {
  const store = tunnelStore;
  const proxy = () => store.value().proxy;
  const port = (text: string) => Math.max(1, Math.min(65535, Number(text.replace(/\D/g, "")) || 0));
  return <View class="flex-1 bg-background">
    <CollapsingPage title={t.share} back={props.back} bottom={props.bottom}>
      <Group note={t.shareNote}>
        <Switch title={t.share} on={proxy().share} set={on => store.setProxy({ share: on })} />
        <If when={proxy().share && !business()}>
          <Cell title={t.address} value={`192.168.1.23:${proxy().httpPort}`} divider />
        </If>
      </Group>
      <Group>
        <FieldCell label={t.httpPort} value={String(proxy().httpPort)} keyboardType="number-pad" onChange={text => store.setProxy({ httpPort: port(text) })} />
        <FieldCell label={t.socksPort} value={String(proxy().socksPort)} keyboardType="number-pad" divider onChange={text => store.setProxy({ socksPort: port(text) })} />
      </Group>
      <Group>
        <FieldCell label={t.user} value={proxy().user} placeholder={t.optional} onChange={text => store.setProxy({ user: text.trim() })} />
        <FieldCell label={t.password} value={proxy().password} placeholder={t.optional} divider masked onChange={text => store.setProxy({ password: text })} />
      </Group>
    </CollapsingPage>
  </View>;
}

export function FrontProxyPage(props: { back: () => void; bottom: number; choose: (request: Choice) => void }) {
  const store = tunnelStore;
  const front = () => store.value().proxy.front;
  const port = (text: string) => Math.max(1, Math.min(65535, Number(text.replace(/\D/g, "")) || 0));
  return <View class="flex-1 bg-background">
    <CollapsingPage title={t.front} back={props.back} bottom={props.bottom}>
      <Group>
        <Switch title={t.front} on={front().enabled} set={on => store.setFront({ enabled: on })} />
      </Group>
      <If when={front().enabled}>
        <Group>
          <Cell title={t.localType} value={t.proxyTypes[front().type]} chevron field onPress={() => props.choose({
            title: t.localType, value: () => front().type,
            options: (["http", "socks5"] as const).map(id => ({ id, label: t.proxyTypes[id] })),
            choose: id => store.setFront({ type: id as "http" | "socks5" }),
          })} />
          <FieldCell label={t.server} value={front().server} placeholder="proxy.example.com" keyboardType="url" divider onChange={text => store.setFront({ server: text.trim() })} />
          <FieldCell label={t.port} value={String(front().port)} keyboardType="number-pad" divider onChange={text => store.setFront({ port: port(text) })} />
        </Group>
        <Group>
          <FieldCell label={t.user} value={front().user} placeholder={t.optional} onChange={text => store.setFront({ user: text.trim() })} />
          <FieldCell label={t.password} value={front().password} placeholder={t.optional} divider masked onChange={text => store.setFront({ password: text })} />
        </Group>
      </If>
    </CollapsingPage>
  </View>;
}

export function TcpPage(props: { back: () => void; bottom: number; choose: (request: Choice) => void }) {
  const store = tunnelStore;
  const tcp = () => store.value().tcp;
  const fingerprints = ["", "safari16", "safari26", "chrome120", "chrome131", "firefox120", "ios14", "edge106", "random"];
  const libraries = ["rustls", "network"] as const;
  const shapes = () => tcp().tls === "rustls";
  return <View class="flex-1 bg-background">
    <CollapsingPage title={t.tcp} back={props.back} bottom={props.bottom}>
      <Group title="TLS">
        <If when={platform.os === "ios"} else={<Cell title="TLS" value="Go TLS" />}>
          <Cell title="TLS" value={t.libraries[tcp().tls]} chevron field onPress={() => props.choose({
            title: "TLS", value: () => tcp().tls,
            options: libraries.map(id => ({ id, label: t.libraries[id], detail: t.libraryDetails[id] })),
            choose: id => store.setTcp({ tls: id as "rustls" | "network" }),
          })} />
        </If>
        <Cell title={t.fingerprint} value={shapes() ? t.fingerprints[tcp().fingerprint] : t.notWithNetwork} chevron={shapes()} field divider
          disabled={!shapes()} onPress={() => props.choose({
            title: t.fingerprint, value: () => tcp().fingerprint,
            options: fingerprints.map(id => ({ id, label: t.fingerprints[id], detail: t.fingerprintDetails[id] })),
            choose: id => store.setTcp({ fingerprint: id }),
          })} />
      </Group>
      <Group title={t.readSize}>
        <Cell title={t.readSize} value={String(tcp().readSize)} chevron field onPress={() => props.choose({
          title: t.readSize, value: () => String(tcp().readSize),
          options: [1024, 2048, 4096, 8192, 16384].map(size => ({ id: String(size), label: String(size) })),
          choose: id => store.setTcp({ readSize: Number(id) }),
        })} />
      </Group>
      <Group title={t.connection}>
        <Switch title={t.fastOpen} on={tcp().fastOpen} set={on => store.setTcp({ fastOpen: on })} />
        <Seconds title={t.timeout} value={tcp().timeout} options={[5, 10, 20, 30]} set={value => store.setTcp({ timeout: value })} choose={props.choose} divider />
        <Seconds title={t.keepAlive} value={tcp().keepAlive} options={[15, 30, 60, 120]} set={value => store.setTcp({ keepAlive: value })} choose={props.choose} divider />
      </Group>
    </CollapsingPage>
  </View>;
}

export function UdpPage(props: { back: () => void; bottom: number; choose: (request: Choice) => void }) {
  const store = tunnelStore;
  const udp = () => store.value().udp;
  return <View class="flex-1 bg-background">
    <CollapsingPage title={t.udp} back={props.back} bottom={props.bottom}>
      <Group note={t.forwardNote}>
        <Switch title={t.forward} on={udp().forward} set={on => store.setUdp({ forward: on })} />
      </Group>
      <Group note={t.blockStunNote}>
        <Switch title={t.blockStun} on={udp().blockStun} set={on => store.setUdp({ blockStun: on })} />
      </Group>
      <Group note={t.portsNote}>
        <FieldCell label={t.ports} value={udp().ports} placeholder={t.allPorts} keyboardType="url" mono
          onChange={text => store.setUdp({ ports: text.replace(/[^\d,\-\s]/g, "") })} />
      </Group>
      <Group note={t.udpTimeoutNote}>
        <FieldCell label={t.udpTimeout} value={String(udp().timeout)} keyboardType="number-pad"
          onChange={text => store.setUdp({ timeout: Math.max(1, Number(text.replace(/\D/g, "")) || 30) })} />
      </Group>
      <Group note={t.blockQuicNote}>
        <Switch title={t.blockQuic} on={udp().blockQuic} set={on => store.setUdp({ blockQuic: on })} />
        <Cell title={t.unsupported} value={t.unsupportedOptions[udp().unsupported]} chevron field divider onPress={() => props.choose({
          title: t.unsupported, value: () => udp().unsupported,
          options: (["direct", "reject"] as const).map(id => ({ id, label: t.unsupportedOptions[id] })),
          choose: id => store.setUdp({ unsupported: id as "direct" | "reject" }),
        })} />
      </Group>
    </CollapsingPage>
  </View>;
}

export function OnDemandPage(props: { back: () => void; bottom: number; editRule: (index: number | null) => void }) {
  const store = tunnelStore;
  const value = () => store.value();
  const modes: OnDemandMode[] = ["off", "always", "rules"];
  return <View class="flex-1 bg-background">
    <CollapsingPage title={t.onDemand} back={props.back} bottom={props.bottom}>
      <Group>
        <Each of={modes}>{(mode, index) =>
          <Cell title={t.modes[mode()]} note={t.modeDetails[mode()]} divider={index() > 0} selected={value().onDemand === mode()}
            mark={<RadioMark checked={value().onDemand === mode()} />} onPress={() => { feel.select(); store.set({ onDemand: mode() }); }} />
        }</Each>
      </Group>
      <If when={value().onDemand === "rules"}>
        <Group title={t.rules} note={t.rulesNote}>
          <Each of={value().rules} key={rule => rule.id}>{(rule, index) =>
            <SwipeRow remove={() => store.removeRule(index())}>
              <Cell title={onDemandTitle(rule())} value={t.actions[rule().action]} chevron divider={index() > 0} onPress={() => props.editRule(index())} />
            </SwipeRow>
          }</Each>
          <Cell title={t.addRule} accent divider={value().rules.length > 0} onPress={() => props.editRule(null)} />
        </Group>
      </If>
      <Group note={t.sleepNote}>
        <Switch title={t.sleep} on={value().disconnectOnSleep} set={on => store.set({ disconnectOnSleep: on })} />
      </Group>
    </CollapsingPage>
  </View>;
}

export function OnDemandRulePage(props: { index: number | null; back: () => void; bottom: number; choose: (request: Choice) => void }) {
  const store = tunnelStore;
  const existing = props.index !== null;
  const start = untracked(() => existing ? store.value().rules[props.index!] : undefined);
  const network = signal<OnDemandNetwork>(start?.network ?? "wifi");
  const ssids = signal(start?.ssids.join(", ") ?? "");
  const action = signal<OnDemandAction>(start?.action ?? "connect");
  const removing = signal(false);
  const names = () => network() === "wifi" ? ssids().split(/[,，]/).map(name => name.trim()).filter(Boolean) : [];
  function save() {
    store.putRule(props.index, { network: network(), ssids: names(), action: action() });
    props.back();
  }
  return <View class="flex-1 bg-background">
    <CollapsingPage title={existing ? t.rule : t.newRule} back={props.back} bottom={props.bottom} actions={<BarAction label={t.done} onPress={save} />}>
      <Group note={network() === "wifi" ? t.ssidsNote : undefined}>
        <Cell title={t.network} value={t.networks[network()]} chevron field onPress={() => props.choose({
          title: t.network, value: () => network(),
          options: (platform.os === "ios" ? ["any", "wifi", "cellular"] as const : ["any", "wifi", "cellular", "ethernet"] as const)
            .map(id => ({ id, label: t.networks[id] })),
          choose: id => network.set(id as OnDemandNetwork),
        })} />
        <If when={network() === "wifi"}>
          <FieldCell label={t.ssids} value={ssids()} placeholder={t.ssidsPlaceholder} divider onChange={value => ssids.set(value)} />
        </If>
      </Group>
      <Group>
        <Cell title={t.action} value={t.actions[action()]} chevron field onPress={() => props.choose({
          title: t.action, value: () => action(),
          options: (["connect", "disconnect", "ignore"] as const).map(id => ({ id, label: t.actions[id], detail: t.actionDetails[id] })),
          choose: id => action.set(id as OnDemandAction),
        })} />
      </Group>
      <If when={existing}>
        <Group><Cell title={t.removeRule} destructive onPress={() => removing.set(true)} /></Group>
      </If>
    </CollapsingPage>
    <ConfirmSheet open={removing()} title={t.removeTitle} message={onDemandTitle({ network: network(), ssids: names() })} icon={glyphs.trash} destructive
      confirm={t.removeRule} cancel={t.cancel} onClose={() => removing.set(false)}
      onConfirm={() => { removing.set(false); store.removeRule(props.index!); props.back(); }} />
  </View>;
}
