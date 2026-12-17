import { samples } from "../samples";
import { computed, openUrl, signal } from "nsh";
import type * as Api from "../api/types";
import { entitlements, exampleAccount, providers, type AccountData, type Entitlement, type Provider } from "../fixtures/account";
import { business, call, watched } from "../live";
import { knowLogos, logoOf, logosForAccounts } from "./logos";
import { profileView } from "./subscriptions";

const GB = 1024 ** 3;
const gigabytes = (value: number) => Number((value / GB).toFixed(2));
const day = (seconds: number) => seconds ? new Date(seconds * 1000).toISOString().slice(0, 10) : "";
const hostOf = (origin: string) => origin.replace(/^https?:\/\//i, "").replace(/\/+$/, "");
const statusOf: Record<Api.Condition, Entitlement["status"]> = {
  active: "valid", notStarted: "valid", expiring: "expiring", trafficLow: "high", expired: "expired", trafficUsedUp: "expired",
  disabled: "disabled", unusable: "disabled",
};

const providerOf = (name: string, host: string): Provider => ({ name, host, mode: "standard", get logo() { return logoOf(host); } });

const planId = (host: string, id: number) => `${host}#${id}`;

function accountOf(row: Api.AccountRow, names: Map<number, string>, profiles: Api.ProfileRow[], updating: string[] = [], failed: string[] = []): AccountData {
  const provider = providerOf(row.name, hostOf(row.origin));
  return {
    providerId: row.id, provider, email: row.account, current: row.active ?? null, online: 0, limit: 0, reauth: row.state === "signInRequired",
    subscriptions: row.subscriptions.map(sub => {
      const profile = profiles.find(item => item.providerId === row.id && item.remoteId === sub.id);
      const key = planId(provider.host, sub.id);
      return {
        id: sub.id, name: sub.name, localName: names.get(sub.id),
        used: gigabytes(sub.usage.upload + sub.usage.download), upload: gigabytes(sub.usage.upload), total: gigabytes(sub.usage.total),
        expires: day(sub.usage.expire), reset: "",
        nodes: profile?.proxyCount ?? 0,
        status: row.state === "signInRequired" ? "reauth" : statusOf[sub.condition],
        updating: updating.includes(key), updatedAt: profile?.updatedAt || undefined,
        updateFailed: failed.includes(key) || !!profile?.updateFailed || profile?.status === "update_failed",
        autoUpdate: profile?.autoUpdate, hours: profile?.hours,
      };
    }),
  };
}

const stamped = (accounts: AccountData[]): AccountData[] => accounts.map(account => ({ ...account,
  subscriptions: account.subscriptions.map(sub => ({ autoUpdate: true, hours: 12, updatedAt: Date.now() / 1000 - 7200, ...sub })) }));

export function usable(item: Entitlement) {
  return item.status === "valid" || item.status === "high" || item.status === "expiring";
}

export function createAccounts(initial: AccountData[] = samples ? [exampleAccount] : [], failDirectory = false) {
  const sampleAccounts = signal(stamped(initial));
  const updatingPlans = signal<string[]>([]);
  const failedPlans = signal<string[]>([]);
  const view = watched(api => api.Accounts.view(), { rows: [] } satisfies Api.AccountsView);
  const localNames = signal(new Map<string, Map<number, string>>());
  const liveAccounts = computed(() => view().rows.map(row => accountOf(row, localNames().get(row.id) ?? new Map(), profileView().rows, updatingPlans(), failedPlans())));
  const accounts = Object.assign(() => business() ? liveAccounts() : sampleAccounts(), { update: sampleAccounts.update });
  logosForAccounts(() => view().rows.map(row => hostOf(row.origin)));
  const idOf = (host: string) => view().rows.find(row => hostOf(row.origin) === host)?.id ?? "";
  let flow: Api.SignInFlow | null = null;
  let probed = "";
  async function flowFor(host: string) {
    const api = business()!;
    if (!flow || probed !== host) {
      flow?.dispose();
      flow = new api.Accounts.SignInFlow();
      probed = "";
      await call(() => flow!.probe(`https://${host}`));
      probed = host;
    }
    return flow;
  }
  async function afterStep(step: Api.Step, replace?: (old: string) => Promise<boolean>) {
    if (step.kind === "twoFactor") return null;
    if (step.kind === "replace" && replace && !await replace(step.account ?? "")) {
      flow?.dispose();
      flow = null;
      probed = "";
      throw new Error("replaceDeclined");
    }
    const signed = await call(() => flow!.complete(step.kind === "replace"));
    flow?.dispose();
    flow = null;
    probed = "";
    return accountOf(signed.provider, new Map(), signed.profiles.rows);
  }
  const remainingAttempts = signal<number | null>(null);
  const wait = () => new Promise<void>(resolve => setTimeout(resolve, 400));
  let challenge: AccountData | undefined;
  let recipient = "";
  let expires = 0;

  async function listProviders() {
    const api = business();
    if (api) {
      const list = await call(() => api.Accounts.directory());
      knowLogos(list);
      return list.map(item => providerOf(item.name, hostOf(item.origin)));
    }
    await wait();
    if (failDirectory) {
      failDirectory = false;
      throw new Error("failed");
    }
    return providers;
  }

  async function verifyProvider(address: string) {
    const api = business();
    if (api) {
      const host = hostOf(address.trim());
      if (accounts().some(account => account.provider.host === host.toLowerCase())) throw new Error("added");
      flow?.dispose();
      flow = new api.Accounts.SignInFlow();
      const probe = await call(() => flow!.probe(address.trim().includes("://") ? address.trim() : `https://${host}`));
      probed = hostOf(probe.origin);
      return providerOf(probe.name, probed);
    }
    await wait();
    const host = address.trim().toLowerCase().replace(/^https:\/\//, "").replace(/\/$/, "");
    if (accounts().some(account => account.provider.host === host)) throw new Error("added");
    const provider = providers.find(item => item.host === host);
    if (!provider) throw new Error("invalid");
    return provider;
  }

  function checkEmail(email: string) {
    if (!/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(email)) throw new Error("badEmail");
  }

  async function sendCode(provider: Provider, email: string) {
    checkEmail(email);
    if (business()) {
      const current = await flowFor(provider.host);
      await call(() => current.sendEmailCode(email));
      return 60;
    }
    await wait();
    if (email === "fail@example.com") throw new Error("sendFailed");
    recipient = `${provider.host}:${email}`;
    expires = Date.now() + 600000;
    return 60;
  }

  function finish(account: AccountData) {
    const available = account.subscriptions.filter(usable);
    const result = { ...account, current: available.length === 1 ? available[0].id : null };
    accounts.update(items => [...items.filter(item => item.provider.host !== account.provider.host), result]);
    challenge = undefined;
    return result;
  }

  async function signIn(provider: Provider, email: string, method: "password" | "emailCode", secret: string, replace?: (old: string) => Promise<boolean>) {
    checkEmail(email);
    if (business()) {
      const current = await flowFor(provider.host);
      return afterStep(await call(() => method === "password" ? current.signInPassword(email, secret) : current.signInEmailCode(email, secret)), replace);
    }
    await wait();
    if (method === "password" && secret !== "example") {
      remainingAttempts.update(count => Math.max(0, (count ?? 5) - 1));
      throw new Error("badPassword");
    }
    if (method === "emailCode" && (recipient !== `${provider.host}:${email}` || Date.now() >= expires || secret.replace(/\s/g, "") !== "483920")) throw new Error("badCode");
    recipient = "";
    remainingAttempts.set(null);
    const count = provider.mode === "empty" ? 0 : provider.mode === "single" ? 1 : entitlements.length;
    const subscriptions = entitlements.slice(0, count).map(item => ({ ...item, url: item.url?.replace("cloud.example", provider.host) }));
    const account = { ...exampleAccount, provider, email, subscriptions };
    if (provider.mode !== "twoFactor") return finish(account);
    challenge = account;
    return null;
  }

  async function verifyFactor(value: string, recovery: boolean, replace?: (old: string) => Promise<boolean>) {
    if (business() && flow) {
      const account = await afterStep(await call(() => flow!.verifyTwoFactor(value)), replace);
      if (!account) throw new Error(recovery ? "badRecovery" : "badCode");
      return account;
    }
    await wait();
    if (!challenge || value !== (recovery ? "example-recovery" : "482913")) throw new Error(recovery ? "badRecovery" : "badCode");
    return finish(challenge);
  }

  function choose(host: string, id: number) {
    const api = business();
    if (api) return void call(() => api.Accounts.use(idOf(host), id)).catch(error => console.error(String(error)));
    accounts.update(items => items.map(item => item.provider.host === host && item.subscriptions.some(sub => sub.id === id && usable(sub))
      ? { ...item, current: id, subscriptions: item.subscriptions.map(sub => sub.id === id ? { ...sub, hidden: false } : sub) } : item));
  }

  function editSource(host: string, id: number, changes: Pick<Entitlement, "localName" | "hidden">) {
    if (changes.localName === "") throw new Error("required");
    if (business()) {
      if (changes.localName === undefined) return;
      const account = idOf(host);
      localNames.update(all => new Map(all).set(account, new Map(all.get(account) ?? []).set(id, changes.localName!)));
      return;
    }
    accounts.update(items => items.map(item => item.provider.host !== host ? item : {
      ...item, current: changes.hidden && item.current === id ? null : item.current,
      subscriptions: item.subscriptions.map(sub => sub.id === id ? { ...sub, ...changes } : sub),
    }));
  }

  const profileOf = (host: string, id: number) => profileView().rows.find(row => row.providerId === idOf(host) && row.remoteId === id) ?? null;
  function patchPlan(host: string, id: number, changes: Partial<Entitlement>) {
    accounts.update(items => items.map(item => item.provider.host !== host ? item
      : { ...item, subscriptions: item.subscriptions.map(sub => sub.id === id ? { ...sub, ...changes } : sub) }));
  }
  const without = (list: string[], key: string) => list.filter(item => item !== key);

  async function sync(host: string) {
    const api = business();
    if (api) return call(() => api.Accounts.sync(idOf(host)));
    await wait();
    const account = accounts().find(item => item.provider.host === host);
    if (account && !account.subscriptions.length) finish(stamped([{ ...account, subscriptions: [{ ...entitlements[0], url: `https://${host}/s/pro` }] }])[0]);
  }

  async function download(host: string, id: number) {
    const key = planId(host, id);
    const api = business();
    try {
      if (api) {
        const profile = profileOf(host, id);
        if (profile) await call(() => api.Profiles.update(profile.id));
      } else {
        await wait();
        patchPlan(host, id, { updatedAt: Date.now() / 1000 });
      }
      failedPlans.update(list => without(list, key));
    } catch (error) {
      failedPlans.update(list => [...without(list, key), key]);
      console.error(`update ${key}: ${String(error)}`);
    }
  }

  async function updatePlan(host: string, id: number) {
    const key = planId(host, id);
    if (updatingPlans().includes(key)) return;
    updatingPlans.update(list => [...list, key]);
    if (!business()) patchPlan(host, id, { updating: true });
    try {
      await sync(host).catch(error => console.error(`sync ${host}: ${String(error)}`));
      await download(host, id);
    } finally {
      updatingPlans.update(list => without(list, key));
      if (!business()) patchPlan(host, id, { updating: false });
    }
  }

  async function refresh(host: string) {
    await sync(host).catch(error => console.error(`sync ${host}: ${String(error)}`));
    const account = accounts().find(item => item.provider.host === host);
    const plans = (account?.subscriptions ?? []).filter(sub => business() ? !!profileOf(host, sub.id) : usable(sub));
    await Promise.all(plans.map(sub => download(host, sub.id)));
  }

  function configurePlan(host: string, id: number, changes: { autoUpdate?: boolean; hours?: number }) {
    const api = business();
    if (!api) return patchPlan(host, id, changes);
    const profile = profileOf(host, id);
    if (!profile) return;
    void call(async () => {
      if (changes.hours != null && changes.hours !== profile.hours) await api.Profiles.edit(profile.id, { hours: changes.hours });
      if (changes.autoUpdate != null && changes.autoUpdate !== profile.autoUpdate) await api.Profiles.setAutoUpdate(profile.id, changes.autoUpdate);
    }).catch(error => console.error(String(error)));
  }

  async function openProvider(provider: Provider, section: "profile" | "passwordSettings" | "sessions" | "forgot") {
    const api = business();
    const id = idOf(provider.host);
    const url = api && id ? section === "sessions" ? api.Accounts.devicesUrl(id) : section === "passwordSettings" ? api.Accounts.securityUrl(id) : `https://${provider.host}`
      : api ? `https://${provider.host}` : `https://${provider.host}/${section}`;
    const result = await openUrl(url).catch(() => ({ opened: false }));
    if (!result.opened) throw new Error("openFailed");
  }

  function signOut(host: string) {
    const api = business();
    if (api) return void call(() => api.Accounts.signOut(idOf(host))).catch(error => console.error(String(error)));
    accounts.update(items => items.filter(account => account.provider.host !== host));
  }

  return { listAccounts: () => accounts(), listProviders, verifyProvider, sendCode, signIn, verifyFactor, choose, sync, refresh, updatePlan, configurePlan, openProvider, signOut, editSource,
    remainingAttempts, cancelChallenge: () => { challenge = undefined; recipient = ""; remainingAttempts.set(null); flow?.dispose(); flow = null; probed = ""; } };
}

export const accountStore = createAccounts();
