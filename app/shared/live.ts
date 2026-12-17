import { effect, lifecycle, signal, untracked } from "nsh";
import type * as Api from "./api/types";
import { samples } from "./samples";
import { say } from "./strings/feedback";

const layer = signal<Api.MSeek | null>(null);
const waiting: ((api: Api.MSeek) => void)[] = [];
const opening: Promise<unknown>[] = [];

export const business = () => layer();

export async function useBusinessLayer(api: Api.MSeek) {
  if (samples || layer()) return;
  api.App.setForeground(lifecycle() !== "background");
  layer.set(api);
  for (const attach of waiting.splice(0)) attach(api);
  effect(() => api.App.setForeground(lifecycle() !== "background"));
  await Promise.allSettled(opening);
}

export function whenLive(attach: (api: Api.MSeek) => void) {
  const api = layer();
  const start = (host: Api.MSeek) => {
    const result: unknown = attach(host);
    if (result instanceof Promise) opening.push(result);
  };
  if (api) start(api);
  else waiting.push(start);
}

export const preferences = watched(api => api.Settings.settings(), null as Api.SettingsView | null);

export function keepInSettings(field: "tunnelSettings" | "networkSettings" | "desktopSettings", current: () => unknown, restore: (stored: Record<string, unknown>) => void) {
  let saved: string | null = null;
  let pending = 0;
  let reverting = false;
  effect(() => {
    const text = business() ? preferences()?.[field] : undefined;
    if (text === undefined || pending > 0 || text === saved) return;
    saved = text;
    let stored: unknown;
    try { stored = JSON.parse(text); } catch { return; }
    if (stored && typeof stored === "object" && !Array.isArray(stored)) untracked(() => restore(stored as Record<string, unknown>));
  });
  effect(() => {
    const text = JSON.stringify(current());
    const api = business();
    if (!api || saved === null || reverting || text === saved) return;
    const before = saved;
    saved = text;
    pending++;
    api.Settings.update({ [field]: text })
      .catch(error => {
        console.error(`${field}: ${codeOf(error)}`);
        if (saved !== text) return;
        saved = before;
        let stored: unknown;
        try { stored = JSON.parse(before); } catch { return; }
        if (!stored || typeof stored !== "object" || Array.isArray(stored)) return;
        reverting = true;
        try { untracked(() => restore(stored as Record<string, unknown>)); }
        finally { reverting = false; }
        saved = untracked(() => JSON.stringify(current()));
      })
      .finally(() => { pending--; });
  });
}

export function secretKeeper(current: () => Record<string, string>) {
  let saved: Record<string, string> | null = null;
  const tracked = signal(0);
  effect(() => {
    tracked();
    const now = current();
    const api = business();
    if (!api || saved === null) return;
    const write = (key: string, value: string) => void api.Settings.setSecret(key, value).catch(error => console.error(`secret ${key}: ${codeOf(error)}`));
    for (const [key, value] of Object.entries(now)) if ((saved[key] ?? "") !== value) write(key, value);
    for (const key of Object.keys(saved)) if (!(key in now) && saved[key]) write(key, "");
    saved = { ...now };
  });
  return {
    async read(keys: string[]): Promise<Record<string, string | null>> {
      const api = business();
      if (!api) return Object.fromEntries(keys.map(key => [key, null]));
      const values = await Promise.all(keys.map(key => api.Settings.secret(key).catch(() => null)));
      return Object.fromEntries(keys.map((key, index) => [key, values[index]]));
    },
    track(kept: Record<string, string | null>) {
      saved = Object.fromEntries(Object.entries(kept).map(([key, value]) => [key, value ?? ""]));
      tracked.update(count => count + 1);
    },
  };
}

export function watched<T>(open: (api: Api.MSeek) => Promise<Api.Accessor<T>>, fallback: T): Api.Accessor<T> {
  const source = signal<{ read: Api.Accessor<T> } | null>(null);
  whenLive(api => {
    const pending = open(api).then(read => source.set({ read }));
    opening.push(pending);
    pending.catch(error => console.error(`business layer: ${describe(error)}`));
  });
  return () => source()?.read() ?? fallback;
}

export function codeOf(error: unknown): string {
  if (typeof error === "string") return error;
  if (error && typeof error === "object" && "code" in error) return String((error as { code: unknown }).code);
  return error instanceof Error ? error.message : String(error);
}

function describe(error: unknown) {
  return error && typeof error === "object" && "message" in error ? String((error as { message: unknown }).message) : codeOf(error);
}

export function errorText(error: unknown): string {
  const api = layer();
  const app = typeof error === "object" && error !== null && "code" in error ? error as Api.AppError : null;
  const code = codeOf(error);
  if (!api) return app?.message || code;
  let text = "";
  try { text = api.I18n.errorText({ code, message: app?.message ?? code, retryable: app?.retryable ?? false, retryAfterS: app?.retryAfterS ?? null }); }
  catch (failure) { console.error(`errorText(${code}): ${String(failure)}`); }
  return text && text !== code ? text : `${say(unfinished)}${say(open)}${code}${say(close)}`;
}
const unfinished = ["未能完成", "Couldn't finish"] as const;
const open = ["（", " ("] as const;
const close = ["）", ")"] as const;

export class BusinessError extends Error {
  constructor(readonly cause: unknown) {
    super(errorText(cause));
  }
}

export async function call<T>(work: () => Promise<T>): Promise<T> {
  try { return await work(); }
  catch (error) { throw new BusinessError(error); }
}

const agoWords = { now: ["刚刚", "Just now"], minutes: ["分钟前", "min ago"], hours: ["小时前", "h ago"] } as const;
export function ago(seconds: number) {
  const api = business();
  if (api) return api.I18n.format.ago(seconds);
  const elapsed = Math.max(0, Date.now() / 1000 - seconds);
  const gap = say(["", " "]);
  if (elapsed < 60) return say(agoWords.now);
  if (elapsed < 3600) return `${Math.floor(elapsed / 60)}${gap}${say(agoWords.minutes)}`;
  if (elapsed < 86400) return `${Math.floor(elapsed / 3600)}${gap}${say(agoWords.hours)}`;
  return new Date(seconds * 1000).toISOString().slice(0, 10);
}
export function size(bytes: number) {
  const api = business();
  if (api) return api.I18n.format.size(bytes);
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = bytes;
  let unit = 0;
  while (value >= 1000 && unit < units.length - 1) { value /= 1000; unit++; }
  return `${unit >= 2 ? value.toFixed(1) : Math.round(value)} ${units[unit]}`;
}
