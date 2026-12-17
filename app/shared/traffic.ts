import type { Usage } from "./api/types";

export const unlimited = "∞";

const GB = 1024 ** 3;
export function bytes(value: number) {
  const units = ["B", "K", "M", "G", "T", "P"];
  let index = 0;
  while (value >= 1024 && index < units.length - 1) { value /= 1024; index++; }
  return index === 0 ? `${Math.round(value)}B` : `${value.toFixed(2)}${units[index]}`;
}
export function day(seconds: number) {
  const date = new Date(seconds * 1000);
  const two = (value: number) => String(value).padStart(2, "0");
  return `${date.getFullYear()}-${two(date.getMonth() + 1)}-${two(date.getDate())}`;
}
export function trafficLine(usage: Usage, words: { total: string; expire: string }) {
  return `↑:${bytes(usage.upload)},↓:${bytes(usage.download)},${words.total}:${usage.total ? bytes(usage.total) : unlimited},${words.expire}:${usage.expire ? day(usage.expire) : unlimited}`;
}
export function usageOf(upload: number, download: number, total: number, expires?: string): Usage {
  return { upload: upload * GB, download: download * GB, total: total * GB, expire: expires ? Date.parse(`${expires}T00:00:00`) / 1000 : 0 };
}

export function fileLine(updated: number, size: number, words: { updated: string; size: string }) {
  return `${words.updated}:${day(updated)},${words.size}:${bytes(size)}`;
}
export function utf8Size(text: string) {
  let size = 0;
  for (const letter of text) {
    const code = letter.codePointAt(0)!;
    size += code < 0x80 ? 1 : code < 0x800 ? 2 : code < 0x10000 ? 3 : 4;
  }
  return size;
}
