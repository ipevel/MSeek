import { effect, signal } from "nsh";
import type * as Api from "../api/types";
import { business, whenLive } from "../live";

const hostOf = (origin: string) => origin.replace(/^https?:\/\//i, "").replace(/\/+$/, "").toLowerCase();

const sources = signal<Record<string, string>>({});
const asked = new Set<string>();

export function knowLogos(list: Api.ListedProvider[]) {
  const api = business();
  if (!api) return;
  for (const item of list) {
    const host = hostOf(item.origin);
    if (!item.logo || asked.has(host)) continue;
    asked.add(host);
    void api.Accounts.logo(item.logo)
      .then(source => {
        if (source) sources.update(map => ({ ...map, [host]: source }));
        else asked.delete(host);
      }, () => { asked.delete(host); });
  }
}

export const logoOf = (host: string) => sources()[host.toLowerCase()];

let listed = false;
export function logosForAccounts(hosts: () => string[]) {
  whenLive(api => effect(() => {
    if (listed || !hosts().length) return;
    listed = true;
    api.Accounts.directory().then(knowLogos, () => { listed = false; });
  }));
}
