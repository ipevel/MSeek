import { matchHost } from "../../fixtures/rules";
import type { Rule } from "../../state/plans";

export interface Probe { host: string; ip: boolean; port?: number }

const ipv4 = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/;
export const isIPv4 = (value: string) => {
  const parts = ipv4.exec(value);
  return !!parts && parts.slice(1).every(part => Number(part) <= 255);
};
export const isIPv6 = (value: string) => /^[0-9a-f:]+$/i.test(value) && value.includes(":") && value.split("::").length <= 2;
export const isDomain = (value: string) => /^(?=.{1,253}$)([a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z][a-z0-9-]{0,61}[a-z0-9]$/i.test(value);

export function readProbe(text: string): Probe | null {
  let value = text.trim().toLowerCase().replace(/^[a-z][a-z0-9+.-]*:\/\//, "").split(/[/?#]/)[0];
  if (!value) return null;
  let port: number | undefined;
  const bracket = /^\[([0-9a-f:]+)\](?::(\d+))?$/.exec(value);
  if (bracket) { value = bracket[1]; port = bracket[2] ? Number(bracket[2]) : undefined; }
  else if (!isIPv6(value)) {
    const at = /^(.*):(\d{1,5})$/.exec(value);
    if (at) { value = at[1]; port = Number(at[2]); }
  }
  if (port !== undefined && (port < 1 || port > 65535)) return null;
  if (isIPv4(value) || isIPv6(value)) return { host: value, ip: true, port };
  return isDomain(value) ? { host: value, ip: false, port } : null;
}

const toNumber = (ip: string) => ip.split(".").reduce((sum, part) => sum * 256 + Number(part), 0);
export function inCidr(ip: string, cidr: string) {
  const [base, bits = "32"] = cidr.split("/");
  if (!isIPv4(ip) || !isIPv4(base)) return false;
  const size = Number(bits);
  if (!(size >= 0 && size <= 32)) return false;
  const mask = size === 0 ? 0 : (0xffffffff << (32 - size)) >>> 0;
  return ((toNumber(ip) & mask) >>> 0) === ((toNumber(base) & mask) >>> 0);
}

const privateRanges = ["10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16", "127.0.0.0/8", "169.254.0.0/16", "100.64.0.0/10"];
function portIn(spec: string, port: number) {
  return spec.split("/").some(part => {
    const [from, to] = part.split("-").map(Number);
    return to === undefined || Number.isNaN(to) ? port === from : port >= from && port <= to;
  });
}

export function testRules(probe: Probe, rules: Rule[]): number {
  const index = rules.findIndex(rule => {
    if (rule.kind === "MATCH") return true;
    if (rule.kind === "DST-PORT") return probe.port !== undefined && portIn(rule.value, probe.port);
    if (probe.ip) {
      if (rule.kind === "IP-CIDR" || rule.kind === "IP-CIDR6") return inCidr(probe.host, rule.value);
      if (rule.kind === "RULE-SET" && rule.value === "LAN") return privateRanges.some(range => inCidr(probe.host, range));
      return false;
    }
    if (rule.kind === "PROCESS-NAME" || rule.kind === "IP-CIDR" || rule.kind === "IP-CIDR6" || rule.kind === "GEOIP") return false;
    return matches(probe.host, rule);
  });
  return index < 0 ? rules.length - 1 : index;
}

const never: Rule = { kind: "DOMAIN", value: "\u0000", target: "" };
function matches(host: string, rule: Rule) {
  return matchHost(host, [rule, never]) === rule;
}
