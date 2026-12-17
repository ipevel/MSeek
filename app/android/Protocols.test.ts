import { expect, test } from "nsh/test";
import { documentOf, initialValues, protocolOf, protocols, settingsFromDocument, settled, type NodeSettings } from "../shared/protocols";

type Proxy = Record<string, unknown>;
const sorted = (value: unknown): unknown => Array.isArray(value) ? value.map(sorted)
  : value && typeof value === "object" ? Object.fromEntries(Object.entries(value as Proxy).sort(([a], [b]) => a.localeCompare(b)).map(([key, item]) => [key, sorted(item)]))
  : value;
const same = (a: unknown, b: unknown) => expect(JSON.stringify(sorted(a))).toBe(JSON.stringify(sorted(b)));
const load = (proxy: Proxy) => settingsFromDocument(JSON.stringify(proxy));
const save = (settings: NodeSettings) => JSON.parse(documentOf(settings)) as Proxy;
const change = (settings: NodeSettings, values: NodeSettings["values"]) =>
  ({ ...settings, values: settled(protocolOf(settings.protocol), settings.values, { ...settings.values, ...values }) });

test("a saved node keeps the keys the form does not know, and an edit changes only what changed", () => {
  const node = { name: "东京 01", type: "trojan", server: "jp.example.net", port: 443, password: "p", "ip-version": "ipv4-prefer", smux: { enabled: true } };
  const loaded = load(node);
  expect(loaded.values.udp).toBe(false);
  same(save(loaded), node);
  same(save({ ...loaded, server: "jp2.example.net" }), { ...node, server: "jp2.example.net" });
  const unknown = load({ name: "x", type: "brand-new", server: "s", port: 1, secret: "z" });
  expect(unknown.protocol).toBe("brand-new");
  same(save({ ...unknown, port: "2" }), { name: "x", type: "brand-new", server: "s", port: 2, secret: "z" });
});

test("a field a change brings into use is written as shown, and one it puts out of use is removed", () => {
  const ss = load({ name: "ss", type: "ss", server: "s", port: 8388, cipher: "aes-256-gcm", password: "p" });
  const obfs = save(change(ss, { plugin: "obfs", "plugin-opts.host": "h.example" }));
  expect(obfs.plugin).toBe("obfs");
  expect((obfs["plugin-opts"] as Proxy).mode).toBe("http");
  const saved = load(obfs);
  const v2ray = change({ ...saved, values: { ...saved.values, "plugin-opts.mode": "tls" } }, { plugin: "v2ray-plugin" });
  expect(v2ray.values["plugin-opts.mode"]).toBe("websocket");
  expect((save(v2ray)["plugin-opts"] as Proxy).mode).toBe("websocket");
  const none = save(change(saved, { plugin: "" }));
  expect("plugin" in none || "plugin-opts" in none).toBe(false);
  const tls = load({ name: "t", type: "vless", server: "s", port: 443, uuid: "u", tls: true, servername: "sni.example" });
  const off = save(change(tls, { tls: false }));
  expect(off.tls).toBe(false);
  expect("servername" in off).toBe(false);
});

test("an unchanged name keeps its spaces, since a subscription names its nodes by it", () => {
  const loaded = load({ name: "HK 01 ", type: "trojan", server: "hk.example", port: 443, password: "p" });
  expect(save({ ...loaded, name: loaded.name.trim(), server: "hk2.example" }).name).toBe("HK 01 ");
  expect(save({ ...loaded, name: "HK 02" }).name).toBe("HK 02");
});

test("every protocol's new node reads back the same, and a port edit changes only the port", () => {
  for (const protocol of protocols) {
    const fresh: NodeSettings = { name: "n", protocol: protocol.id, server: "h", port: "443", values: initialValues(protocol) };
    for (const field of protocol.fields) if (field.kind !== "toggle" && field.kind !== "choice" && !fresh.values[field.key]) fresh.values[field.key] = field.kind === "number" ? "7" : "a";
    const once = save(fresh);
    const back = load(once);
    same(save(back), once);
    if (protocol.address !== false) same(save({ ...back, port: "444" }), { ...once, port: 444 });
  }
});

test("a missing key reads as what mihomo does without it", () => {
  const shadowTls = load({ name: "s", type: "trojan", server: "s", port: 443, password: "p", "shadow-tls-opts": { password: "x" } });
  expect(shadowTls.values["shadow-tls-opts.version"]).toBe("2");
  const v2ray = load({ name: "s", type: "ss", server: "s", port: 443, cipher: "aes-256-gcm", password: "p", plugin: "v2ray-plugin", "plugin-opts": { mode: "websocket" } });
  expect(v2ray.values["plugin-opts.mux"]).toBe(true);
  expect(load({ name: "t", type: "tuic", server: "s", port: 443, uuid: "u", password: "p" }).values["congestion-controller"]).toBe("new_reno");
  expect(load({ name: "v", type: "vless", server: "s", port: 443, uuid: "u" }).values["packet-encoding"]).toBe("xudp");
  expect(load({ name: "n", type: "snell", server: "s", port: 443, psk: "k" }).values.version).toBe("1");
  const nowhere = load({ name: "n", type: "nowhere", server: "s", port: 443, password: "p" });
  expect(nowhere.values.morph).toBe(true);
  expect(nowhere.values.udp).toBe(true);
});

test("switches and choices write the types mihomo reads", () => {
  const naive = load({ name: "n", type: "naive", server: "s", port: 443, username: "u", password: "p" });
  const relayed = save(change(naive, { "udp-over-tcp": true }));
  expect(relayed["udp-over-tcp"]).toBe(true);
  expect("udp" in relayed).toBe(false);
  const gost = load({ name: "g", type: "gost-relay", server: "s", port: 443 });
  expect(save(change(gost, { forward: true })).forward).toBe(true);
  const openvpn = load({ name: "o", type: "openvpn", server: "s", port: 1194, ca: "c" });
  expect(save(change(openvpn, { "comp-lzo": "yes" }))["comp-lzo"]).toBe("yes");
  expect(protocolOf("openvpn").fields.some(field => field.key === "udp")).toBe(false);
});
