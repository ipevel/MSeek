import type { MSeek } from "./api/types";

function extend<Base extends object, Extra extends object>(base: Base, extra: Extra): Base & Extra {
  return new Proxy(base, {
    get(target, key) {
      if (key in extra) return (extra as Record<PropertyKey, unknown>)[key];
      const value = Reflect.get(target, key);
      return typeof value === "function" ? value.bind(target) : value;
    },
  }) as Base & Extra;
}

export async function openBusinessLayer(): Promise<MSeek> {
  const native = await import("mseek");
  if (!native.App.installed()) throw new Error("unavailable");
  return {
    Tunnel: native.Tunnel, App: native.App, Profiles: native.Profiles, Plans: native.Plans, Routing: native.Routing, Settings: native.Settings, Networks: native.Networks,
    Home: extend(native.Home, { localPlace: () => native.Place.local() }),
    Activity: native.Activity, Backup: native.Backup, About: native.About,
    Accounts: extend(native.Accounts, { SignInFlow: native.SignInFlow }),
    I18n: extend(native.I18n, { format: native.Format }),
  };
}
