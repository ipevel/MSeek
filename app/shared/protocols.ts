import { platform } from "nsh";

export const iosUnsupported = { protocols: ["sudoku", "openvpn", "zerotier", "easytier"], plugins: ["restls", "kcptun", "jls"] };
export const unsupported = (id: string, list: keyof typeof iosUnsupported = "protocols") => platform.os === "ios" && iosUnsupported[list].includes(id);

export type Value = string | boolean;
export type Values = Record<string, Value>;
export type Section = "auth" | "transport" | "tls" | "advanced";

export interface Field {
  key: string;
  kind: "text" | "secret" | "number" | "choice" | "toggle" | "list" | "multiline";
  section: Section;
  options?: readonly string[];
  labels?: Record<string, readonly [string, string]>;
  label?: readonly [string, string];
  initial?: Value;
  missing?: Value;
  when?: (values: Values) => boolean;
  required?: boolean | ((values: Values) => boolean);
  presence?: string;
  implies?: (values: Values) => Values;
}

export interface Protocol {
  id: string;
  label: string;
  fields: Field[];
  address?: false;
}

export const fieldNames: Record<string, [string, string]> = {
  password: ["密码", "Password"], uuid: ["UUID", "UUID"], username: ["用户名", "Username"], psk: ["预共享密钥", "Pre-shared key"],
  "auth-str": ["认证字符串", "Auth string"], key: ["密钥", "Key"], cipher: ["加密方式", "Cipher"], alterId: ["额外 ID", "Alter ID"],
  flow: ["流控", "Flow"], encryption: ["VLESS 加密", "VLESS encryption"], network: ["传输方式", "Network"],
  "ws-opts.path": ["WebSocket 路径", "WebSocket path"], "ws-opts.headers.Host": ["WebSocket Host", "WebSocket host"],
  "ws-opts.v2ray-http-upgrade": ["HTTPUpgrade", "HTTPUpgrade"], "ws-opts.max-early-data": ["早期数据上限", "Max early data"],
  "ws-opts.early-data-header-name": ["早期数据头", "Early data header"], "grpc-opts.grpc-service-name": ["gRPC 服务名", "gRPC service"],
  "h2-opts.path": ["HTTP/2 路径", "HTTP/2 path"], "h2-opts.host": ["HTTP/2 Host", "HTTP/2 hosts"],
  "http-opts.method": ["HTTP 方法", "HTTP method"], "http-opts.path": ["HTTP 路径", "HTTP paths"], "http-opts.headers.Host": ["HTTP Host", "HTTP hosts"],
  "xhttp-opts.path": ["XHTTP 路径", "XHTTP path"], "xhttp-opts.host": ["XHTTP Host", "XHTTP host"], "xhttp-opts.mode": ["XHTTP 模式", "XHTTP mode"],
  tls: ["TLS", "TLS"], servername: ["SNI", "SNI"], sni: ["SNI", "SNI"], "skip-cert-verify": ["跳过证书验证", "Skip certificate check"],
  fingerprint: ["证书 SHA-256", "Certificate SHA-256"], alpn: ["ALPN", "ALPN"], "client-fingerprint": ["TLS 指纹", "TLS fingerprint"],
  reality: ["Reality", "Reality"], "reality-opts.public-key": ["Reality 公钥", "Reality public key"],
  "reality-opts.short-id": ["Reality Short ID", "Reality short ID"], "ech-opts.enable": ["ECH", "ECH"],
  "ech-opts.config": ["ECH 配置", "ECH config"], "shadow-tls": ["ShadowTLS", "ShadowTLS"],
  "shadow-tls-opts.password": ["ShadowTLS 密码", "ShadowTLS password"], "shadow-tls-opts.version": ["ShadowTLS 版本", "ShadowTLS version"],
  udp: ["UDP 转发", "UDP relay"], "udp-over-tcp": ["UDP over TCP", "UDP over TCP"], "udp-over-tcp-version": ["UDP over TCP 版本", "UDP over TCP version"],
  "packet-encoding": ["UDP 封装", "Packet encoding"], plugin: ["插件", "Plugin"], "plugin-opts.mode": ["插件模式", "Plugin mode"],
  "plugin-opts.host": ["插件 Host", "Plugin host"], "plugin-opts.path": ["插件路径", "Plugin path"], "plugin-opts.tls": ["插件 TLS", "Plugin TLS"],
  "plugin-opts.skip-cert-verify": ["插件跳过证书验证", "Plugin skips certificate check"], "plugin-opts.mux": ["插件多路复用", "Plugin multiplexing"],
  "plugin-opts.v2ray-http-upgrade": ["插件 HTTPUpgrade", "Plugin HTTPUpgrade"], "plugin-opts.password": ["插件密码", "Plugin password"],
  "plugin-opts.version": ["ShadowTLS 版本", "ShadowTLS version"], "plugin-opts.version-hint": ["Restls TLS 版本", "Restls TLS version"],
  "plugin-opts.restls-script": ["Restls 脚本", "Restls script"], obfs: ["混淆", "Obfuscation"], "obfs-param": ["混淆参数", "Obfuscation parameter"],
  "obfs-password": ["混淆密码", "Obfuscation password"], protocol: ["协议插件", "Protocol plugin"], "protocol-param": ["协议参数", "Protocol parameter"],
  ports: ["端口跳跃", "Port hopping"], "hop-interval": ["跳跃间隔 秒", "Hop interval seconds"], up: ["上行带宽 Mbps", "Upload Mbps"],
  down: ["下行带宽 Mbps", "Download Mbps"], token: ["令牌（TUIC v4）", "Token (TUIC v4)"], "congestion-controller": ["拥塞控制", "Congestion control"],
  "udp-relay-mode": ["UDP 中继模式", "UDP relay mode"], "reduce-rtt": ["0-RTT", "0-RTT"], "heartbeat-interval": ["心跳间隔 ms", "Heartbeat ms"],
  "disable-sni": ["不发送 SNI", "Don't send SNI"], "private-key": ["私钥", "Private key"], "public-key": ["公钥", "Public key"],
  "pre-shared-key": ["预共享密钥", "Pre-shared key"], ip: ["IPv4 地址", "IPv4 address"], ipv6: ["IPv6 地址", "IPv6 address"], "ip-version": ["IP 版本", "IP version"],
  reserved: ["Reserved", "Reserved"], mtu: ["MTU", "MTU"], "persistent-keepalive": ["保活间隔 秒", "Keepalive seconds"], dns: ["DNS", "DNS"],
  "remote-dns-resolve": ["经隧道解析 DNS", "Resolve DNS through the tunnel"], amnezia: ["AmneziaWG", "AmneziaWG"],
  "idle-session-check-interval": ["空闲检查间隔 秒", "Idle check seconds"], "idle-session-timeout": ["空闲超时 秒", "Idle timeout seconds"],
  "min-idle-session": ["最少空闲会话", "Minimum idle sessions"], transport: ["传输方式", "Transport"], "port-range": ["端口范围", "Port range"],
  multiplexing: ["多路复用", "Multiplexing"], "handshake-mode": ["握手方式", "Handshake mode"], "traffic-pattern": ["流量模式", "Traffic pattern"],
  quic: ["QUIC", "QUIC"], "quic-congestion-control": ["QUIC 拥塞控制", "QUIC congestion control"],
  "insecure-concurrency": ["并发连接", "Concurrent connections"], pin: ["证书 Pin", "Certificate pin"], morph: ["流量整形", "Traffic shaping"],
  "tcp-prelude": ["TCP 前导", "TCP prelude"], "udp-prelude": ["UDP 前导", "UDP prelude"], "handshake-timeout": ["握手超时 ms", "Handshake timeout ms"],
  "setup-timeout": ["建立超时 ms", "Setup timeout ms"], version: ["版本", "Version"], mode: ["模式", "Mode"], userkey: ["用户密钥", "User key"],
  reuse: ["连接复用", "Connection reuse"], "obfs-opts.mode": ["混淆", "Obfuscation"], "obfs-opts.host": ["混淆 Host", "Obfuscation host"],
  "private-key-passphrase": ["私钥口令", "Key passphrase"], "host-key": ["主机公钥", "Host keys"], "host-key-algorithms": ["主机密钥算法", "Host key algorithms"],
  "zero-rtt": ["0-RTT", "0-RTT"], "udp-over-stream": ["UDP over stream", "UDP over stream"], "aead-method": ["AEAD 方式", "AEAD method"],
  "padding-min": ["最小填充", "Minimum padding"], "padding-max": ["最大填充", "Maximum padding"], "table-type": ["表类型", "Table type"],
  "http-mask": ["HTTP 伪装", "HTTP mask"], "http-mask-mode": ["伪装模式", "Mask mode"], "http-mask-tls": ["伪装 TLS", "Mask over TLS"],
  "http-mask-host": ["伪装 Host", "Mask host"], "path-root": ["路径前缀", "Path prefix"], multiplex: ["多路复用", "Multiplexing"], uri: ["URI", "URI"],
  "max-connections": ["最大连接数", "Maximum connections"], "ss-opts.enabled": ["Shadowsocks 加密", "Shadowsocks layer"],
  "ss-opts.method": ["Shadowsocks 方式", "Shadowsocks method"], "ss-opts.password": ["Shadowsocks 密码", "Shadowsocks password"],
  proto: ["传输协议", "Protocol"], ca: ["CA 证书", "CA certificate"], cert: ["客户端证书", "Client certificate"], "tls-auth": ["tls-auth 密钥", "tls-auth key"],
  "key-direction": ["密钥方向", "Key direction"], "tls-crypt": ["tls-crypt 密钥", "tls-crypt key"], "tls-crypt-v2": ["tls-crypt-v2 密钥", "tls-crypt-v2 key"],
  "data-ciphers": ["数据加密方式", "Data ciphers"], auth: ["HMAC 摘要", "HMAC digest"], "comp-lzo": ["LZO 压缩", "LZO compression"],
  "auth-key": ["认证密钥", "Auth key"], hostname: ["设备名", "Device name"], "control-url": ["控制服务器", "Control server"],
  "exit-node": ["出口节点", "Exit node"], "accept-routes": ["接受子网路由", "Accept subnet routes"], ephemeral: ["临时设备", "Ephemeral device"],
  "identity-secret": ["身份私钥", "Identity secret"], planet: ["Planet 文件", "Planet file"], "network-name": ["网络名", "Network name"],
  "network-secret": ["网络密钥", "Network secret"], peers: ["对等节点", "Peers"], ipv4: ["IPv4 地址", "IPv4 address"], dhcp: ["DHCP", "DHCP"],
  "exit-nodes": ["出口节点", "Exit nodes"], "enable-encryption": ["加密", "Encryption"], "encryption-algorithm": ["加密算法", "Encryption algorithm"],
  forward: ["服务器指定目标", "Server picks the target"], ws: ["WebSocket", "WebSocket"], mux: ["多路复用", "Multiplexing"],
};

const fingerprints = ["", "chrome", "firefox", "safari", "ios", "android", "edge", "360", "qq", "random", "randomized",
  "chrome120", "firefox120", "safari16"] as const;
const congestion = ["bbr", "cubic", "new_reno", "bbr_meta_v1", "bbr_meta_v2"] as const;
const required = true;
const unless = (key: string) => (values: Values) => !String(values[key] ?? "").trim();

function tls(options: {
  optional?: boolean; nameKey?: "sni" | "servername"; reality?: boolean; skipVerify?: boolean; pin?: boolean;
  alpn?: boolean; fingerprint?: boolean; ech?: boolean;
} = {}): Field[] {
  const on = (values: Values) => !options.optional || values.tls === true;
  const plain = (values: Values) => on(values) && values.reality !== true;
  const fields: Field[] = [];
  if (options.optional) fields.push({ key: "tls", kind: "toggle", section: "tls", initial: false });
  fields.push({ key: options.nameKey ?? "sni", kind: "text", section: "tls", when: on });
  if (options.reality) {
    fields.push({ key: "reality", kind: "toggle", section: "tls", initial: false, presence: "reality-opts", when: on,
      implies: (values): Values => values.reality === true && !values["client-fingerprint"] ? { "client-fingerprint": "chrome" } : {} },
    { key: "reality-opts.public-key", kind: "secret", section: "tls", required, when: values => on(values) && values.reality === true },
    { key: "reality-opts.short-id", kind: "text", section: "tls", when: values => on(values) && values.reality === true });
  }
  if (options.skipVerify !== false) fields.push({ key: "skip-cert-verify", kind: "toggle", section: "tls", initial: false, when: plain });
  if (options.pin !== false) fields.push({ key: "fingerprint", kind: "text", section: "tls", when: plain });
  if (options.alpn !== false) fields.push({ key: "alpn", kind: "list", section: "tls", when: plain });
  if (options.fingerprint !== false) {
    fields.push({ key: "client-fingerprint", kind: "choice", section: "tls", options: fingerprints, when: on,
      required: values => values.reality === true });
  }
  if (options.ech !== false) {
    fields.push({ key: "ech-opts.enable", kind: "toggle", section: "tls", initial: false, when: plain },
      { key: "ech-opts.config", kind: "text", section: "tls", when: values => plain(values) && values["ech-opts.enable"] === true });
  }
  return fields;
}

function transport(networks: readonly string[]): Field[] {
  const is = (...names: string[]) => (values: Values) => names.includes(String(values.network));
  return [
    { key: "network", kind: "choice", section: "transport", options: networks },
    { key: "ws-opts.path", kind: "text", section: "transport", when: is("ws") },
    { key: "ws-opts.headers.Host", kind: "text", section: "transport", when: is("ws") },
    { key: "ws-opts.v2ray-http-upgrade", kind: "toggle", section: "transport", initial: false, when: is("ws") },
    { key: "ws-opts.max-early-data", kind: "number", section: "advanced", when: is("ws") },
    { key: "ws-opts.early-data-header-name", kind: "text", section: "advanced", when: is("ws") },
    { key: "http-opts.method", kind: "text", section: "transport", when: is("http") },
    { key: "http-opts.path", kind: "list", section: "transport", when: is("http") },
    { key: "http-opts.headers.Host", kind: "list", section: "transport", when: is("http") },
    { key: "h2-opts.path", kind: "text", section: "transport", when: is("h2") },
    { key: "h2-opts.host", kind: "list", section: "transport", when: is("h2") },
    { key: "grpc-opts.grpc-service-name", kind: "text", section: "transport", when: is("grpc") },
    { key: "xhttp-opts.path", kind: "text", section: "transport", when: is("xhttp") },
    { key: "xhttp-opts.host", kind: "text", section: "transport", when: is("xhttp") },
    { key: "xhttp-opts.mode", kind: "choice", section: "transport", options: ["auto", "packet-up", "stream-up", "stream-one"], when: is("xhttp") },
  ];
}

function shadowTls(): Field[] {
  const on = (values: Values) => values["shadow-tls"] === true;
  return [
    { key: "shadow-tls", kind: "toggle", section: "transport", initial: false, presence: "shadow-tls-opts" },
    { key: "shadow-tls-opts.password", kind: "secret", section: "transport", required, when: on },
    { key: "shadow-tls-opts.version", kind: "choice", section: "transport", options: ["3", "2", "1"], missing: "2", when: on },
  ];
}

const udp: Field = { key: "udp", kind: "toggle", section: "advanced", initial: true };
const ipVersion: Field = { key: "ip-version", kind: "choice", section: "advanced", options: ["", "ipv4", "ipv6"], labels: {
  "": ["自动", "Automatic"], ipv4: ["IPv4", "IPv4"], ipv6: ["IPv6", "IPv6"],
  "ipv4-prefer": ["优先 IPv4", "Prefer IPv4"], "ipv6-prefer": ["优先 IPv6", "Prefer IPv6"], dual: ["双栈", "Dual stack"] } };
const ssCiphers = [
  "aes-128-gcm", "aes-192-gcm", "aes-256-gcm", "chacha20-ietf-poly1305", "xchacha20-ietf-poly1305",
  "2022-blake3-aes-128-gcm", "2022-blake3-aes-256-gcm", "2022-blake3-chacha20-poly1305",
  "chacha8-ietf-poly1305", "xchacha8-ietf-poly1305", "aes-128-ccm", "aes-192-ccm", "aes-256-ccm", "aes-128-gcm-siv", "aes-256-gcm-siv",
  "rabbit128-poly1305", "aegis-128l", "aegis-256", "aez-384", "deoxys-ii-256-128", "lea-128-gcm", "lea-192-gcm", "lea-256-gcm",
  "ascon128", "ascon128a", "2022-blake3-chacha8-poly1305", "2022-blake3-aes-128-ccm", "2022-blake3-aes-256-ccm",
  "aes-128-ctr", "aes-192-ctr", "aes-256-ctr", "aes-128-cfb", "aes-192-cfb", "aes-256-cfb", "rc4-md5", "chacha20-ietf", "xchacha20", "chacha20",
  "none",
] as const;
const plugin = (values: Values, ...names: string[]) => names.includes(String(values.plugin));
const http1 = (values: Values) => plugin(values, "v2ray-plugin", "gost-plugin");

const declared: Protocol[] = [
  { id: "ss", label: "Shadowsocks", fields: [
    { key: "cipher", kind: "choice", section: "auth", options: ssCiphers, initial: "aes-256-gcm" },
    { key: "password", kind: "secret", section: "auth", required: values => values.cipher !== "none" },
    { key: "plugin", kind: "choice", section: "transport", options: ["", "obfs", "v2ray-plugin", "gost-plugin", "shadow-tls", "restls"] },
    { key: "plugin-opts.mode", kind: "choice", section: "transport", options: ["http", "tls"], when: values => plugin(values, "obfs") },
    { key: "plugin-opts.mode", kind: "choice", section: "transport", options: ["websocket"], when: http1 },
    { key: "plugin-opts.host", kind: "text", section: "transport", when: values => plugin(values, "obfs", "v2ray-plugin", "gost-plugin"),
      required: values => plugin(values, "obfs") },
    { key: "plugin-opts.host", kind: "text", section: "transport", required, when: values => plugin(values, "shadow-tls", "restls") },
    { key: "plugin-opts.path", kind: "text", section: "transport", when: http1 },
    { key: "plugin-opts.tls", kind: "toggle", section: "transport", initial: false, when: http1 },
    { key: "plugin-opts.skip-cert-verify", kind: "toggle", section: "transport", initial: false,
      when: values => http1(values) && values["plugin-opts.tls"] === true },
    { key: "plugin-opts.mux", kind: "toggle", section: "transport", initial: true, missing: true, when: http1 },
    { key: "plugin-opts.v2ray-http-upgrade", kind: "toggle", section: "transport", initial: false, when: values => plugin(values, "v2ray-plugin") },
    { key: "plugin-opts.password", kind: "secret", section: "transport", required, when: values => plugin(values, "shadow-tls", "restls") },
    { key: "plugin-opts.version", kind: "choice", section: "transport", options: ["3", "2", "1"], missing: "2", when: values => plugin(values, "shadow-tls") },
    { key: "plugin-opts.version-hint", kind: "choice", section: "transport", options: ["tls13", "tls12"], when: values => plugin(values, "restls") },
    { key: "plugin-opts.restls-script", kind: "text", section: "transport", when: values => plugin(values, "restls") },
    { key: "client-fingerprint", kind: "choice", section: "transport", options: fingerprints, when: values => plugin(values, "shadow-tls", "restls") },
    udp,
    { key: "udp-over-tcp", kind: "toggle", section: "advanced", initial: false },
    { key: "udp-over-tcp-version", kind: "choice", section: "advanced", options: ["1", "2"], when: values => values["udp-over-tcp"] === true },
  ] },
  { id: "ssr", label: "ShadowsocksR", fields: [
    { key: "cipher", kind: "choice", section: "auth", initial: "aes-256-cfb", options: ["aes-128-cfb", "aes-192-cfb", "aes-256-cfb",
      "aes-128-ctr", "aes-192-ctr", "aes-256-ctr", "chacha20-ietf", "chacha20", "xchacha20", "rc4-md5", "none"] },
    { key: "password", kind: "secret", section: "auth", required },
    { key: "obfs", kind: "choice", section: "transport", options: ["plain", "http_simple", "http_post", "random_head", "tls1.2_ticket_auth", "tls1.2_ticket_fastauth"] },
    { key: "obfs-param", kind: "text", section: "transport", when: values => values.obfs !== "plain" },
    { key: "protocol", kind: "choice", section: "transport", options: ["origin", "auth_sha1_v4", "auth_aes128_md5", "auth_aes128_sha1", "auth_chain_a", "auth_chain_b"] },
    { key: "protocol-param", kind: "text", section: "transport", when: values => values.protocol !== "origin" },
    udp,
  ] },
  { id: "vmess", label: "VMess", fields: [
    { key: "uuid", kind: "secret", section: "auth", required },
    { key: "alterId", kind: "number", section: "auth", initial: "0" },
    { key: "cipher", kind: "choice", section: "auth", options: ["auto", "aes-128-gcm", "chacha20-poly1305", "aes-128-cfb", "none", "zero"] },
    ...transport(["tcp", "ws", "http", "h2", "grpc"]),
    ...shadowTls(),
    ...tls({ optional: true, nameKey: "servername" }),
    { key: "packet-encoding", kind: "choice", section: "advanced", options: ["", "packetaddr", "xudp"] },
    udp,
  ] },
  { id: "vless", label: "VLESS", fields: [
    { key: "uuid", kind: "secret", section: "auth", required },
    { key: "encryption", kind: "text", section: "auth" },
    { key: "flow", kind: "choice", section: "auth", options: ["", "xtls-rprx-vision"],
      when: values => values.network === "tcp" || !!String(values.encryption ?? "").trim() && values.encryption !== "none" },
    ...transport(["tcp", "ws", "http", "h2", "grpc", "xhttp"]),
    ...shadowTls(),
    ...tls({ optional: true, nameKey: "servername", reality: true }),
    { key: "packet-encoding", kind: "choice", section: "advanced", options: ["xudp", "packetaddr"] },
    udp,
  ] },
  { id: "trojan", label: "Trojan", fields: [
    { key: "password", kind: "secret", section: "auth", required },
    ...transport(["tcp", "ws", "grpc"]),
    ...shadowTls(),
    ...tls({ reality: true }),
    { key: "ss-opts.enabled", kind: "toggle", section: "advanced", initial: false },
    { key: "ss-opts.method", kind: "choice", section: "advanced", options: ["aes-128-gcm", "aes-256-gcm", "chacha20-ietf-poly1305"],
      when: values => values["ss-opts.enabled"] === true },
    { key: "ss-opts.password", kind: "secret", section: "advanced", required, when: values => values["ss-opts.enabled"] === true },
    udp,
  ] },
  { id: "anytls", label: "AnyTLS", fields: [
    { key: "password", kind: "secret", section: "auth", required },
    ...shadowTls(),
    ...tls({ reality: true }),
    { key: "idle-session-check-interval", kind: "number", section: "advanced", initial: "30" },
    { key: "idle-session-timeout", kind: "number", section: "advanced", initial: "30" },
    { key: "min-idle-session", kind: "number", section: "advanced", initial: "0" },
    udp,
  ] },
  { id: "hysteria2", label: "Hysteria2", fields: [
    { key: "password", kind: "secret", section: "auth", required },
    { key: "ports", kind: "text", section: "transport" },
    { key: "hop-interval", kind: "number", section: "transport", when: values => !!String(values.ports ?? "").trim() },
    { key: "obfs", kind: "choice", section: "transport", options: ["", "salamander", "gecko"] },
    { key: "obfs-password", kind: "secret", section: "transport", required, when: values => !!values.obfs },
    { key: "up", kind: "number", section: "transport" },
    { key: "down", kind: "number", section: "transport" },
    ...tls({ fingerprint: false, ech: false }),
  ] },
  { id: "hysteria", label: "Hysteria", fields: [
    { key: "auth-str", kind: "secret", section: "auth" },
    { key: "protocol", kind: "choice", section: "transport", options: ["udp", "wechat-video", "faketcp"] },
    { key: "ports", kind: "text", section: "transport" },
    { key: "obfs", kind: "text", section: "transport" },
    { key: "up", kind: "number", section: "transport", initial: "30", required },
    { key: "down", kind: "number", section: "transport", initial: "200", required },
    ...tls({ fingerprint: false, ech: false }),
  ] },
  { id: "tuic", label: "TUIC", fields: [
    { key: "uuid", kind: "secret", section: "auth", required: unless("token") },
    { key: "password", kind: "secret", section: "auth", required: unless("token") },
    { key: "token", kind: "secret", section: "auth" },
    { key: "congestion-controller", kind: "choice", section: "transport", options: congestion, missing: "new_reno" },
    { key: "udp-relay-mode", kind: "choice", section: "transport", options: ["native", "quic"] },
    { key: "reduce-rtt", kind: "toggle", section: "transport", initial: false },
    { key: "udp-over-stream", kind: "toggle", section: "advanced", initial: false },
    { key: "heartbeat-interval", kind: "number", section: "advanced", initial: "10000" },
    ...tls({ fingerprint: false, ech: false }),
    { key: "disable-sni", kind: "toggle", section: "tls", initial: false },
  ] },
  { id: "wireguard", label: "WireGuard", fields: [
    { key: "private-key", kind: "secret", section: "auth", required },
    { key: "public-key", kind: "secret", section: "auth", required },
    { key: "pre-shared-key", kind: "secret", section: "auth" },
    { key: "ip", kind: "text", section: "transport", required: unless("ipv6") },
    { key: "ipv6", kind: "text", section: "transport" },
    { key: "dns", kind: "list", section: "transport" },
    { key: "remote-dns-resolve", kind: "toggle", section: "transport", initial: false },
    { key: "reserved", kind: "text", section: "advanced" },
    { key: "mtu", kind: "number", section: "advanced", initial: "1408" },
    { key: "persistent-keepalive", kind: "number", section: "advanced" },
    { key: "amnezia", kind: "toggle", section: "advanced", initial: false, presence: "amnezia-wg-option" },
    ...["jc", "jmin", "jmax", "s1", "s2", "h1", "h2", "h3", "h4"].map((name): Field => ({ key: `amnezia-wg-option.${name}`, kind: "number",
      section: "advanced", label: [name[0].toUpperCase() + name.slice(1), name[0].toUpperCase() + name.slice(1)],
      when: values => values.amnezia === true })),
    udp,
  ] },
  { id: "mieru", label: "Mieru", fields: [
    { key: "username", kind: "text", section: "auth", required },
    { key: "password", kind: "secret", section: "auth", required },
    { key: "transport", kind: "choice", section: "transport", options: ["TCP", "UDP"] },
    { key: "port-range", kind: "text", section: "transport" },
    { key: "multiplexing", kind: "choice", section: "advanced", options: ["MULTIPLEXING_DEFAULT", "MULTIPLEXING_OFF", "MULTIPLEXING_LOW", "MULTIPLEXING_MIDDLE", "MULTIPLEXING_HIGH"] },
    { key: "handshake-mode", kind: "choice", section: "advanced", options: ["HANDSHAKE_DEFAULT", "HANDSHAKE_STANDARD", "HANDSHAKE_NO_WAIT"] },
    { key: "traffic-pattern", kind: "text", section: "advanced" },
    { ...udp, initial: false },
  ] },
  { id: "naive", label: "Naive", fields: [
    { key: "username", kind: "text", section: "auth", required },
    { key: "password", kind: "secret", section: "auth", required },
    { key: "quic", kind: "toggle", section: "transport", initial: false },
    { key: "quic-congestion-control", kind: "choice", section: "transport", options: ["bbr", "bbr2", "cubic", "reno"], missing: "cubic", when: values => values.quic === true },
    { key: "sni", kind: "text", section: "tls" },
    { key: "insecure-concurrency", kind: "number", section: "advanced" },
    { key: "udp-over-tcp", kind: "toggle", section: "advanced", label: ["UDP 转发（UDP over TCP）", "UDP relay (UDP over TCP)"], initial: false },
    { key: "udp-over-tcp-version", kind: "choice", section: "advanced", options: ["1", "2"], missing: "2", when: values => values["udp-over-tcp"] === true },
  ] },
  { id: "nowhere", label: "Nowhere", fields: [
    { key: "password", kind: "secret", section: "auth", required },
    { key: "network", kind: "choice", section: "transport", options: ["tcp", "udp"] },
    { key: "morph", kind: "toggle", section: "transport", initial: true, missing: true },
    { key: "tcp-prelude", kind: "choice", section: "transport", options: ["fade", "full8", "low7"], when: values => values.network !== "udp" },
    { key: "udp-prelude", kind: "choice", section: "transport", options: ["fade", "full8", "low7"], when: values => values.network === "udp" },
    { key: "sni", kind: "text", section: "tls" },
    { key: "pin", kind: "text", section: "tls" },
    { key: "handshake-timeout", kind: "number", section: "advanced" },
    { key: "setup-timeout", kind: "number", section: "advanced" },
    { ...udp, missing: true },
  ] },
  { id: "snell", label: "Snell", fields: [
    { key: "psk", kind: "secret", section: "auth", required },
    { key: "version", kind: "choice", section: "auth", options: ["6", "5", "4", "3", "2", "1"], initial: "5", missing: "1" },
    { key: "mode", kind: "choice", section: "auth", options: ["default", "unshaped", "unsafe-raw"], when: values => values.version === "6" },
    { key: "userkey", kind: "secret", section: "auth", when: values => values.version === "6" },
    { key: "obfs-opts.mode", kind: "choice", section: "transport", options: ["", "http", "tls"], when: values => values.version !== "6" },
    { key: "obfs-opts.host", kind: "text", section: "transport", when: values => values.version !== "6" && !!values["obfs-opts.mode"] },
    { key: "reuse", kind: "toggle", section: "advanced", initial: false, when: values => Number(values.version) >= 4 },
    { ...udp, when: values => Number(values.version) >= 3 },
  ] },
  { id: "http", label: "HTTP", fields: [
    { key: "username", kind: "text", section: "auth" },
    { key: "password", kind: "secret", section: "auth" },
    ...tls({ optional: true, alpn: false, fingerprint: false, ech: false }),
  ] },
  { id: "socks5", label: "SOCKS5", fields: [
    { key: "username", kind: "text", section: "auth" },
    { key: "password", kind: "secret", section: "auth" },
    { key: "tls", kind: "toggle", section: "tls", initial: false },
    { key: "skip-cert-verify", kind: "toggle", section: "tls", initial: false, when: values => values.tls === true },
    { key: "fingerprint", kind: "text", section: "tls", when: values => values.tls === true },
    udp,
  ] },
  { id: "ssh", label: "SSH", fields: [
    { key: "username", kind: "text", section: "auth", required },
    { key: "password", kind: "secret", section: "auth", required: unless("private-key") },
    { key: "private-key", kind: "multiline", section: "auth" },
    { key: "private-key-passphrase", kind: "secret", section: "auth", when: values => !!String(values["private-key"] ?? "").trim() },
    { key: "host-key", kind: "list", section: "advanced" },
    { key: "host-key-algorithms", kind: "list", section: "advanced" },
  ] },
  { id: "shadowquic", label: "ShadowQUIC", fields: [
    { key: "username", kind: "text", section: "auth", required },
    { key: "password", kind: "secret", section: "auth", required },
    { key: "congestion-controller", kind: "choice", section: "transport", options: congestion, missing: "new_reno" },
    { key: "zero-rtt", kind: "toggle", section: "transport", initial: false },
    { key: "udp-over-stream", kind: "toggle", section: "transport", initial: false },
    { key: "up", kind: "number", section: "transport" },
    { key: "down", kind: "number", section: "transport" },
    { key: "sni", kind: "text", section: "tls" },
    { key: "alpn", kind: "list", section: "tls" },
  ] },
  { id: "sudoku", label: "Sudoku", fields: [
    { key: "key", kind: "secret", section: "auth", required },
    { key: "aead-method", kind: "choice", section: "auth", options: ["chacha20-poly1305", "aes-128-gcm", "none"] },
    { key: "table-type", kind: "choice", section: "transport", options: ["prefer_ascii", "prefer_entropy", "up_ascii_down_entropy", "up_entropy_down_ascii"], missing: "prefer_entropy" },
    { key: "padding-min", kind: "number", section: "transport", initial: "10" },
    { key: "padding-max", kind: "number", section: "transport", initial: "30" },
    { key: "http-mask", kind: "toggle", section: "transport", initial: true, missing: true },
    { key: "http-mask-mode", kind: "choice", section: "transport", options: ["legacy", "stream", "poll", "auto", "ws"], when: values => values["http-mask"] === true },
    { key: "http-mask-tls", kind: "toggle", section: "transport", initial: false,
      when: values => values["http-mask"] === true && ["stream", "poll", "auto"].includes(String(values["http-mask-mode"])) },
    { key: "http-mask-host", kind: "text", section: "transport", when: values => values["http-mask"] === true },
    { key: "path-root", kind: "text", section: "transport", when: values => values["http-mask"] === true },
    { key: "multiplex", kind: "choice", section: "advanced", options: ["off", "auto", "on"] },
  ] },
  { id: "masque", label: "MASQUE", fields: [
    { key: "private-key", kind: "secret", section: "auth", required },
    { key: "public-key", kind: "secret", section: "auth", required },
    { key: "ip", kind: "text", section: "transport" },
    { key: "ipv6", kind: "text", section: "transport" },
    { key: "uri", kind: "text", section: "transport" },
    { key: "network", kind: "choice", section: "transport", options: ["", "h2", "h3-l4proxy"],
      labels: { "": ["HTTP/3", "HTTP/3"], h2: ["HTTP/2", "HTTP/2"], "h3-l4proxy": ["HTTP/3 四层代理", "HTTP/3 layer-4 proxy"] } },
    { key: "congestion-controller", kind: "choice", section: "transport", options: congestion, missing: "new_reno", when: values => values.network !== "h2" },
    { key: "sni", kind: "text", section: "tls" },
    { key: "skip-cert-verify", kind: "toggle", section: "tls", initial: false },
    { key: "mtu", kind: "number", section: "advanced", initial: "1280" },
    udp,
  ] },
  { id: "trusttunnel", label: "TrustTunnel", fields: [
    { key: "username", kind: "text", section: "auth", required },
    { key: "password", kind: "secret", section: "auth", required },
    { key: "quic", kind: "toggle", section: "transport", initial: false },
    { key: "congestion-controller", kind: "choice", section: "transport", options: congestion, missing: "new_reno", when: values => values.quic === true },
    ...tls(),
    { key: "max-connections", kind: "number", section: "advanced" },
    udp,
  ] },
  { id: "openvpn", label: "OpenVPN", fields: [
    { key: "username", kind: "text", section: "auth" },
    { key: "password", kind: "secret", section: "auth" },
    { key: "ca", kind: "multiline", section: "auth", required },
    { key: "cert", kind: "multiline", section: "auth" },
    { key: "key", kind: "multiline", section: "auth", label: ["客户端私钥", "Client key"], when: values => !!String(values.cert ?? "").trim() },
    { key: "proto", kind: "choice", section: "transport", options: ["udp", "tcp"] },
    { key: "tls-auth", kind: "multiline", section: "tls" },
    { key: "key-direction", kind: "choice", section: "tls", options: ["", "0", "1"], when: values => !!String(values["tls-auth"] ?? "").trim() },
    { key: "tls-crypt", kind: "multiline", section: "tls" },
    { key: "tls-crypt-v2", kind: "multiline", section: "tls" },
    { key: "cipher", kind: "text", section: "advanced" },
    { key: "data-ciphers", kind: "list", section: "advanced" },
    { key: "auth", kind: "text", section: "advanced" },
    { key: "comp-lzo", kind: "choice", section: "advanced", options: ["", "yes", "no"],
      labels: { yes: ["开启", "On"], no: ["关闭", "Off"] } },
    { key: "mtu", kind: "number", section: "advanced" },
    { key: "dns", kind: "list", section: "advanced" },
  ] },
  { id: "tailscale", label: "Tailscale", address: false, fields: [
    { key: "auth-key", kind: "secret", section: "auth", required },
    { key: "hostname", kind: "text", section: "auth" },
    { key: "control-url", kind: "text", section: "transport" },
    { key: "exit-node", kind: "text", section: "transport" },
    { key: "accept-routes", kind: "toggle", section: "transport", initial: false },
    { key: "ephemeral", kind: "toggle", section: "advanced", initial: false },
    udp,
  ] },
  { id: "zerotier", label: "ZeroTier", address: false, fields: [
    { key: "network", kind: "text", section: "auth", label: ["网络 ID", "Network ID"], required },
    { key: "identity-secret", kind: "secret", section: "auth" },
    { key: "planet", kind: "text", section: "transport" },
    { key: "dns", kind: "list", section: "transport" },
    { key: "mtu", kind: "number", section: "advanced" },
    udp,
  ] },
  { id: "easytier", label: "EasyTier", address: false, fields: [
    { key: "network-name", kind: "text", section: "auth", required },
    { key: "network-secret", kind: "secret", section: "auth" },
    { key: "peers", kind: "list", section: "transport", required },
    { key: "dhcp", kind: "toggle", section: "transport", initial: true, missing: true },
    { key: "ipv4", kind: "text", section: "transport", required: values => values.dhcp !== true, when: values => values.dhcp !== true },
    { key: "hostname", kind: "text", section: "transport" },
    { key: "exit-nodes", kind: "list", section: "transport" },
    { key: "enable-encryption", kind: "toggle", section: "advanced", initial: true, missing: true },
    { key: "encryption-algorithm", kind: "text", section: "advanced", when: values => values["enable-encryption"] === true },
    { key: "mtu", kind: "number", section: "advanced" },
    udp,
  ] },
  { id: "gost-relay", label: "GOST Relay", fields: [
    { key: "username", kind: "text", section: "auth" },
    { key: "password", kind: "secret", section: "auth" },
    { key: "forward", kind: "toggle", section: "transport", initial: false },
    { key: "ws", kind: "toggle", section: "transport", initial: false },
    { key: "ws-opts.path", kind: "text", section: "transport", when: values => values.ws === true },
    { key: "ws-opts.headers.Host", kind: "text", section: "transport", when: values => values.ws === true },
    { key: "mux", kind: "toggle", section: "transport", initial: false },
    ...tls({ optional: true, alpn: false, pin: false, ech: false }),
    udp,
  ] },
];
export const protocols = declared.map(protocol => protocol.address === false ? protocol : { ...protocol, fields: [...protocol.fields, ipVersion] });

export const protocolOf = (id: string): Protocol => protocols.find(protocol => protocol.id === id) ?? (id ? { id, label: id, fields: [] } : protocols[0]);
export const visibleFields = (protocol: Protocol, values: Values) => protocol.fields.filter(field => !field.when || field.when(values));
export const isRequired = (field: Field, values: Values) => typeof field.required === "function" ? field.required(values) : !!field.required;
export function initialValues(protocol: Protocol): Values {
  const values: Values = {};
  for (const field of protocol.fields) {
    if (field.key in values) continue;
    values[field.key] = field.initial ?? (field.kind === "toggle" ? false : field.kind === "choice" ? field.options?.[0] ?? "" : "");
  }
  return values;
}

type Proxy = Record<string, unknown>;
export interface NodeSettings {
  name: string; protocol: string; server: string; port: string; values: Values;
  saved?: { document: Proxy; server: string; port: string; values: Values };
}

export const knownProtocol = (id: string) => protocols.some(protocol => protocol.id === id);
export const protocolText = (settings: NodeSettings) => `${protocolOf(settings.protocol).label}${settings.values.reality === true ? " Reality" : ""}`;
export const protocolLabel = (id: string) => knownProtocol(id) ? protocolOf(id).label : id;

const objectAt = (proxy: Proxy, path: string[], create: boolean) => {
  let target: Proxy | undefined = proxy;
  for (const part of path) {
    if (target && create && (target[part] === null || typeof target[part] !== "object")) target[part] = {};
    target = target?.[part] as Proxy | undefined;
  }
  return target;
};
function put(proxy: Proxy, key: string, value: unknown) {
  const path = key.split(".");
  const last = path.pop()!;
  objectAt(proxy, path, true)![last] = value;
}
function drop(proxy: Proxy, key: string) {
  const path = key.split(".");
  const last = path.pop()!;
  delete objectAt(proxy, path, false)?.[last];
  while (path.length) {
    const parent = objectAt(proxy, path, false);
    if (!parent || Object.keys(parent).length) return;
    delete objectAt(proxy, path.slice(0, -1), false)?.[path[path.length - 1]];
    path.pop();
  }
}
const stored = (field: Field, value: Value) =>
  field.kind === "number" ? Number(value) : field.kind === "list" ? String(value).split(",").map(item => item.trim()).filter(Boolean) : value;

export function documentOf(settings: NodeSettings) {
  const protocol = protocolOf(settings.protocol);
  const saved = settings.saved?.document.type === settings.protocol ? settings.saved : undefined;
  const proxy: Proxy = saved ? JSON.parse(JSON.stringify(saved.document)) as Proxy : {};
  const name = settings.name.trim();
  if (!saved || name !== String(saved.document.name ?? "").trim()) proxy.name = name;
  proxy.type = settings.protocol;
  if (protocol.address !== false) {
    if (!saved || settings.server !== saved.server) proxy.server = settings.server.trim();
    if (!saved || settings.port !== saved.port) proxy.port = Number(settings.port);
  }
  const before = saved ? visibleFields(protocol, saved.values) : [];
  const shown = visibleFields(protocol, settings.values);
  for (const field of protocol.fields) {
    const value = settings.values[field.key];
    const was = before.includes(field);
    if (field.presence) {
      if (saved && value === saved.values[field.key]) continue;
      if (value === true) put(proxy, field.presence, objectAt(proxy, field.presence.split("."), false) ?? {});
      else drop(proxy, field.presence);
    } else if (!shown.includes(field)) {
      if (was && !shown.some(other => other.key === field.key)) drop(proxy, field.key);
    } else if (saved && was && value === saved.values[field.key]) continue;
    else if (value === undefined || value === "") drop(proxy, field.key);
    else put(proxy, field.key, stored(field, value));
  }
  return JSON.stringify(proxy);
}

export function settled(protocol: Protocol, before: Values | null, after: Values): Values {
  const was = before ? visibleFields(protocol, before) : [];
  const values = { ...after };
  for (const field of visibleFields(protocol, after)) {
    if (was.includes(field) || field.kind !== "choice" || !field.options) continue;
    const value = values[field.key];
    if (typeof value !== "string" || !field.options.includes(value)) values[field.key] = field.initial ?? field.missing ?? field.options[0];
  }
  return values;
}

const absent = (field: Field): Value => field.missing
  ?? (field.kind === "toggle" ? false : field.kind === "choice" && !field.options?.includes("") ? field.options?.[0] ?? "" : "");

export function settingsFromDocument(text: string): NodeSettings {
  const document = JSON.parse(text) as Proxy;
  const protocol = protocolOf(String(document.type ?? ""));
  const at = (path: string) => objectAt(document, path.split("."), false);
  const values: Values = {};
  for (const field of protocol.fields) {
    if (field.key in values) continue;
    if (field.presence) { values[field.key] = at(field.presence) !== undefined; continue; }
    const value = at(field.key) as unknown;
    values[field.key] = value === undefined || value === null ? absent(field)
      : field.kind === "toggle" ? value === true : Array.isArray(value) ? value.join(", ") : String(value);
  }
  const server = String(document.server ?? "");
  const port = document.port === undefined ? "" : String(document.port);
  return { name: String(document.name ?? ""), protocol: protocol.id, server, port, values, saved: { document, server, port, values } };
}
