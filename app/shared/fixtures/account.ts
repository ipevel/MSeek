export interface Provider {
  name: string;
  host: string;
  mode: "twoFactor" | "single" | "empty" | "web" | "standard";
  readonly logo?: string;
}

export const providers: Provider[] = [
  { name: "Example Cloud", host: "cloud.example", mode: "twoFactor" },
  { name: "示例服务商", host: "panel.example.com", mode: "single" },
  { name: "Example Net", host: "example.net", mode: "empty" },
  { name: "北岸网络", host: "north.example.org", mode: "standard" },
  { name: "Sample VPN", host: "sample.example", mode: "web" },
];

export interface Entitlement {
  id: number;
  name?: string;
  localName?: string;
  hidden?: boolean;
  updating?: boolean;
  updatedAt?: number;
  updateFailed?: boolean;
  autoUpdate?: boolean;
  hours?: number;
  url?: string;
  used: number;
  upload?: number;
  total: number;
  expires: string;
  reset: string;
  nodes: number;
  status: "valid" | "high" | "expired" | "expiring" | "disabled" | "reauth";
}

export const entitlements: Entitlement[] = [
  { id: 0, url: "https://cloud.example/s/pro", used: 128.85, upload: 11.42, total: 644.25, expires: "2027-01-08", reset: "2026-12-28", nodes: 8, status: "valid" },
  { id: 1, url: "https://cloud.example/s/basic", used: 101.2, upload: 7.93, total: 107.37, expires: "2026-12-21", reset: "2026-12-18", nodes: 6, status: "high" },
  { id: 2, used: 0, total: 0, expires: "2026-08-10", reset: "—", nodes: 0, status: "expired" },
];

export interface AccountData {
  providerId?: string;
  provider: Provider;
  email: string;
  subscriptions: Entitlement[];
  current: number | null;
  online: number;
  limit: number;
  reauth?: boolean;
}

export const exampleAccount: AccountData = {
  provider: providers[0], email: "user@example.com", subscriptions: [...entitlements], current: 0, online: 2, limit: 3,
};
