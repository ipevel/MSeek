/** A value Rust owns, read by calling it (tracked). */
export interface Accessor<T> {
  (): T;
}

/** Provider account with last known billing status. */
export interface AccountRow {
  id: string;
  name: string;
  origin: string;
  account: string;
  state: ProviderState;
  subscriptions: (Subscription)[];
  active: number | null;
  syncedAt: number | null;
  error: AppError | null;
}

/** Account list in display order. */
export interface AccountsView {
  rows: (AccountRow)[];
}

/** Sanitized error with a stable identifier and optional retry delay. */
export interface AppError {
  code: string;
  message: string;
  retryable: boolean;
  retryAfterS?: number | null;
}

/** Supported appearance values. */
export type Appearance = "system" | "light" | "dark";

/** Remote backup preview and byte length. */
export interface BackupEntry {
  id: string;
  info: FileInfo;
  size: number;
}

/** Backup destination and last upload outcome. */
export interface BackupTarget {
  id: string;
  provider: string;
  account: string;
  lastBackupAt: number | null;
  lastError: string | null;
}

/** Enabled destinations and progress state. */
export interface BackupView {
  targets: (BackupTarget)[];
  busy: boolean;
  icloudAvailable: boolean;
}

/** Supported close action values. */
export type CloseAction = "hide" | "quit";

/** Supported condition values. */
export type Condition = "active" | "expiring" | "trafficLow" | "expired" | "trafficUsedUp" | "notStarted" | "disabled" | "unusable";

/** Live flow with byte totals and per-second rates. */
export interface ConnectionRow {
  id: string;
  host: string;
  network: string;
  rule: string;
  chains: (string)[];
  process: string;
  upload: number;
  download: number;
  up: number;
  down: number;
  startedAtMs: number;
  source: string;
  destination: string;
  ruleEntryId: string;
}

/** Local crash metadata without raw report contents. */
export interface CrashReport {
  id: string;
  createdAt: number;
  summary: string;
}

/** Latency method, timeout in seconds and simultaneous probes. */
export interface DelayOptions {
  method: string;
  timeout: number;
  concurrency: number;
}

/** Nodes the latest delay test has measured, and in all. */
export interface DelayProgress {
  done: number;
  total: number;
}

/** Measurement method used and whether it replaced the requested method. */
export interface DelayResult {
  method: string;
  fallback: boolean;
}

/** Supported delay test values. */
export type DelayTest = "http" | "tcp";

/** One application notification; only link events carry a payload. */
export interface Event {
  kind: EventKind;
  link: LinkAction | null;
}

/** Supported event kind values. */
export type EventKind = "link" | "showWindow" | "systemProxyUnavailable" | "restoreCompleted";

/** Backup preview before destructive operations. */
export interface FileInfo {
  legacy: boolean;
  createdAt: number;
  device: string;
  appVersion: string;
  profiles: number;
  plans: number;
}

/** A selected volunteer server, without its OpenVPN credentials. */
export interface GateServer {
  name: string;
  country: string;
  latency: number;
}

/** Active choice and available members of a proxy group. */
export interface Group {
  name: string;
  kind: string;
  now: string;
  selectable: boolean;
  autoMember: string | null;
  regions: (Region)[];
  others: (string)[];
}

/** Forty samples per direction, oldest first. */
export interface History {
  up: (number)[];
  down: (number)[];
}

/** Mode-specific groups and their origin. */
export interface HomePanel {
  source: PanelSource;
  mode: Mode;
  groups: (Group)[];
}

/** One rule of the running core, as mihomo reports it. */
export interface KernelRule {
  computed: boolean;
  kind: string;
  payload: string;
  target: string;
}

/** Supported language values. */
export type Language = "zh" | "en";

/** Supported language pref values. */
export type LanguagePref = "system" | "zh" | "en";

/** Formatted delay and display category. */
export interface Latency {
  text: string;
  level: LatencyLevel;
}

/** Supported latency level values. */
export type LatencyLevel = "unknown" | "good" | "fair" | "poor";

/** Bundled dependency notice. */
export interface License {
  name: string;
  version: string;
  license: string;
  text: string;
}

/** An install handle replaces sensitive URL contents. */
export interface LinkAction {
  kind: LinkKind;
  origin: string | null;
  name: string | null;
  handle: string | null;
}

/** Supported link kind values. */
export type LinkKind = "install" | "provider" | "ignored";

/** Public directory entry. */
export interface ListedProvider {
  name: string;
  origin: string;
  logo: string | null;
}

/** The local IP's address, place and network; all empty until the first lookup succeeds. */
export interface LocalPlace {
  ip?: string | null;
  city?: string | null;
  cityZh?: string | null;
  region?: string | null;
  regionZh?: string | null;
  countryCode?: string | null;
  countryZh?: string | null;
  isp?: string | null;
  ispZh?: string | null;
  longitude?: number | null;
  latitude?: number | null;
}

/** Supported log level values. */
export type LogLevel = "debug" | "info" | "warning" | "error";

/** Filtered log slice and continuation cursor. */
export interface LogPage {
  rows: (LogRow)[];
  nextSeq: number;
  truncated: boolean;
}

/** One sanitized log line with monotonic sequence number. */
export interface LogRow {
  seq: number;
  level: LogLevel;
  message: string;
  timeMs: number;
}

/** Effective login item registration. */
export interface LoginItemStatus {
  enabled: boolean;
  needsApproval: boolean;
}

/** Notification of newly available log data. */
export interface LogsCursor {
  seq: number;
  paused: boolean;
}

/** A mesh network of the running configuration and where it stands. */
export interface MeshNetwork {
  name: string;
  id: string;
  kind: string;
  state: MeshState;
  loginUrl: string;
  addresses: (string)[];
  peerCount: number;
  nodeId: string;
  networkName: string;
  error: string;
}

/** Supported mesh state values. */
export type MeshState = "starting" | "needsLogin" | "waiting" | "online" | "failed";

/** Supported mode values. */
export type Mode = "rule" | "global" | "direct";

/** A selectable proxy with its last delay. */
export interface Node {
  name: string;
  kind: string;
  delayMs: number | null;
  selected: boolean;
}

/** Supported page values. */
export type Page = "home" | "profiles" | "accounts" | "settings" | "activity" | "backup" | "about";

/** Origin of the displayed policy groups. */
export type PanelSource = "kernel" | "configuration";

/** Supported per app mode values. */
export type PerAppMode = "off" | "include" | "exclude";

/** Supported phase values. */
export type Phase = "idle" | "connecting" | "connected" | "disconnecting" | "recovering" | "recoveryFailed" | "otherUser" | "unavailable" | "needsApproval" | "needsReboot";

/** Public authentication policy and existing account match. */
export interface Probe {
  origin: string;
  name: string;
  methods: (string)[];
  captcha: (string)[];
  codeLength: number;
  providerId: string | null;
}

/** Omitted fields retain their previous values (written out for the same reason as `SettingsPatch`). */
export interface ProfileEdit {
  name?: string | null;
  url?: string | null;
  autoUpdate?: boolean | null;
  hours?: number | null;
}

/** Supported profile kind values. */
export type ProfileKind = "link" | "manual" | "file" | "provider";

/** A saved proxy available without a running tunnel. */
export interface ProfileNode {
  /** Proxy name in the source profile. */
  name: string;
  /** Proxy type from the configuration. */
  protocol: string;
  /** Region code, or an empty string when unknown. */
  region: string;
  /** Whether the source contains an editable proxy with this name. */
  editable: boolean;
  /** Whether this device has local settings for the proxy. */
  edited: boolean;
}

/** Profile metadata without configuration or subscription URLs. */
export interface ProfileRow {
  id: string;
  name: string;
  kind: ProfileKind;
  providerId: string | null;
  remoteId: number | null;
  active: boolean;
  inPool: boolean;
  hasRules: boolean | null;
  autoUpdate: boolean;
  hours: number;
  updatedAt: number;
  usage: Usage | null;
  proxyCount: number | null;
  /** Local edits discarded by the latest update, or null when none were discarded. */
  droppedEdits: number | null;
  status: string;
  condition: Condition | null;
  notice: string | null;
  updateFailed: boolean;
}

/** Ordered profiles and active id. */
export interface ProfilesView {
  rows: (ProfileRow)[];
  active: string | null;
}

/** Managed profiles removed by sign-out. */
export interface ProviderRemoval {
  provider: AccountRow;
  profiles: (ProfileRow)[];
  active: boolean;
  successor: ProfileRow | null;
}

/** Supported provider state values. */
export type ProviderState = "signedIn" | "signInRequired" | "accountDisabled" | "credentialsUnavailable";

/** Supported quit outcome values. */
export type QuitOutcome = "quit" | "cancelled";

/** Supported quit reason values. */
export type QuitReason = "user" | "logout" | "shutdown" | "restart" | "update";

/** Proxies grouped by region. */
export interface Region {
  code: string;
  nodes: (Node)[];
}

/** Localized region and map coordinates. */
export interface RegionInfo {
  code: string;
  name: string;
  lon: number;
  lat: number;
}

/** Selection and pool impact before removal. */
export interface Removal {
  profile: ProfileRow;
  active: boolean;
  successor: ProfileRow | null;
  poolNodes: number | null;
}

/** Supported restore mode values. */
export type RestoreMode = "replace" | "merge";

/** The rule a destination meets first, and the way it takes from the rule's target to its node. */
export interface RuleTest {
  computed: boolean;
  needsKernel: boolean;
  matched: boolean;
  index: number;
  kind: string;
  payload: string;
  target: string;
  chain: (string)[];
  resolvedIp: string;
}

/** Unspecified preferences are unchanged. Written out rather than through `mirror!`: the derive sees `Option` only in a type it can read, and an absent key must mean "unchanged". */
export interface SettingsPatch {
  language?: LanguagePref | null;
  appearance?: Appearance | null;
  closeAction?: CloseAction | null;
  launchAtLogin?: boolean | null;
  tun?: boolean | null;
  systemProxy?: boolean | null;
  mixedPort?: number | null;
  allowLan?: boolean | null;
  tunStack?: TunStack | null;
  includeAllNetworks?: boolean | null;
  warpProtocol?: string | null;
  delayTest?: DelayTest | null;
  perAppMode?: PerAppMode | null;
  perAppPackages?: (string)[] | null;
  notifications?: boolean | null;
  tunnelSettings?: string | null;
  networkSettings?: string | null;
  desktopSettings?: string | null;
}

/** Effective user preferences including platform options. */
export interface SettingsView {
  language: LanguagePref;
  appearance: Appearance;
  closeAction: CloseAction;
  launchAtLogin: boolean;
  tun: boolean;
  systemProxy: boolean;
  mixedPort: number;
  allowLan: boolean;
  tunStack: TunStack;
  includeAllNetworks: boolean;
  warpProtocol: string;
  delayTest: DelayTest;
  perAppMode: PerAppMode;
  perAppPackages: (string)[];
  notifications: boolean;
  tunnelSettings: string;
  networkSettings: string;
  desktopSettings: string;
}

/** Result of committing a completed sign-in. */
export interface SignedIn {
  provider: AccountRow;
  profiles: ProfilesView;
}

/** Next sign-in prompt without session or challenge credentials. */
export interface Step {
  kind: StepKind;
  methods: (string)[];
  account: string | null;
  expiresAt: number | null;
}

/** Supported step kind values. */
export type StepKind = "twoFactor" | "confirm" | "replace";

/** Sanitized subscription summary without download links. */
export interface Subscription {
  id: number;
  planId: string;
  name: string;
  status: string;
  usable: boolean;
  condition: Condition;
  usage: Usage;
  notice: string | null;
}

/** Supported takeover values. */
export type Takeover = "settings" | "tun" | "none";

/** Bytes per second and cumulative bytes. */
export interface Traffic {
  up: number;
  down: number;
  upTotal: number;
  downTotal: number;
}

/** Stable tray action and localized label. */
export interface TrayItem {
  id: string;
  label: string;
  enabled: boolean;
  checked: boolean;
}

/** Desktop menu state. */
export interface TrayModel {
  connected: boolean;
  items: (TrayItem)[];
}

/** Supported tun stack values. */
export type TunStack = "profile" | "system" | "mips" | "gvisor" | "mixed";

/** Tunnel snapshot with effective capture settings. */
export interface TunnelState {
  phase: Phase;
  mode: Mode;
  startedAtMs: number;
  tunEnabled: boolean;
  systemProxyEnabled: boolean;
  takeover: Takeover;
  canTakeOver: boolean;
  coreAvailable: boolean;
  traffic: Traffic;
  history: History;
  lastError: AppError | null;
}

/** Traffic in bytes and expiry in epoch seconds. */
export interface Usage {
  upload: number;
  download: number;
  total: number;
  expire: number;
}

/** Installed component versions. */
export interface Versions {
  app: string;
  core: string;
  service: string;
}

/** Public details of this device's WARP registration. */
export interface WarpRegistration {
  device: string;
  registeredAtMs: number;
}

/** About native API. */
export interface AboutModule {
  /** Read component versions. */
  versions(): Versions;
  /** List bundled license notices. */
  licenses(): (License)[];
  /** Write sanitized diagnostics locally. */
  exportDiagnostics(path: string): Promise<void>;
  /** List local crash reports without uploading them. */
  crashReports(): Promise<(CrashReport)[]>;
}

/** About native API. */
export declare const About: AboutModule;

/** Accounts native API. */
export interface AccountsModule {
  /** Watch provider summaries. */
  view(): Promise<Accessor<AccountsView>>;
  /** Load public providers. */
  directory(): Promise<(ListedProvider)[]>;
  /** Get a validated logo as a data URL. */
  logo(url: string): Promise<string | null>;
  /** Refresh one account. */
  sync(id: string): Promise<void>;
  /** Refresh stale accounts. */
  syncAll(maxAgeS?: number | null): Promise<void>;
  /** Preview sign-out consequences. */
  signOutRemoval(id: string): Promise<ProviderRemoval>;
  /** Forget an account and its managed profiles. */
  signOut(id: string): Promise<void>;
  /** Select the specified remote subscription. */
  use(id: string, remoteId: number): Promise<void>;
  /** Return the account security destination. */
  securityUrl(id: string): string;
  /** Return the device management destination. */
  devicesUrl(id: string): string;
}

/** Accounts native API. */
export declare const Accounts: AccountsModule;

/** Activity native API. */
export interface ActivityModule {
  /** Poll only while at least one listener is active. */
  onConnections(cb: (value: (ConnectionRow)[]) => void): () => void;
  /** Close the named connection. */
  closeConnection(id: string): Promise<void>;
  /** Close every connection. */
  closeAll(): Promise<void>;
  /** Read matching lines after the cursor. */
  logs(sinceSeq: number, level: LogLevel, query: string): LogPage;
  /** Subscribe to cursor changes without stopping collection. */
  onLogs(cb: (value: LogsCursor) => void): () => void;
  /** Change the minimum collected level. */
  setLogLevel(level: LogLevel): Promise<void>;
  /** Pause presentation, not collection. */
  pauseLogs(paused: boolean): void;
  /** Clear buffered entries. */
  clearLogs(): void;
  /** Format matching lines for export. */
  exportLogs(level: LogLevel, query: string): string;
}

/** Activity native API. */
export declare const Activity: ActivityModule;

/** App native API. */
export interface AppModule {
  /** Whether the host has installed the application. */
  installed(): boolean;
  /** Adjust polling for visibility. */
  setForeground(visible: boolean): void;
  /** Update current page for polling. */
  setPage(page: Page): void;
  /** Subscribe to application notifications until stopped. */
  onEvent(cb: (value: Event) => void): () => void;
  /** Validate an incoming link and return a safe action. */
  handleLink(raw: string): LinkAction;
  /** Apply the platform shutdown policy. */
  quit(reason: QuitReason): Promise<QuitOutcome>;
}

/** App native API. */
export declare const App: AppModule;

/** Backup native API. */
export interface BackupModule {
  /** Watch backup progress and targets. */
  view(): Promise<Accessor<BackupView>>;
  /** Write a portable snapshot. */
  exportFile(path: string): Promise<void>;
  /** Preview a current or legacy backup. */
  inspectFile(path: string): Promise<FileInfo>;
  /** Restore a confirmed file using the selected policy. */
  restoreFile(path: string, mode: RestoreMode): Promise<void>;
  /** Enable Apple cloud backup. */
  enableICloud(): Promise<void>;
  /** Authorize Drive backup through the platform redirect. */
  signInGoogle(): Promise<void>;
  /** Disconnect Drive without deleting remote files. */
  signOutGoogle(): Promise<void>;
  /** Disable future uploads without deleting files. */
  disableTarget(id: string): Promise<void>;
  /** Start a manual backup. */
  backupNow(): Promise<void>;
  /** List available snapshots for the destination. */
  list(targetId: string): Promise<(BackupEntry)[]>;
  /** Restore one remote snapshot. */
  restore(targetId: string, entryId: string, mode: RestoreMode): Promise<void>;
  /** Delete all backups at the confirmed destination. */
  deleteAll(targetId: string): Promise<void>;
}

/** Backup native API. */
export declare const Backup: BackupModule;

/** Desktop native API. */
export interface DesktopModule {
  /** Open the business layer once, before the first page: the app's data, the system keychain and login item, and the platform's service (the development socket in `MSEEK_DEV_SOCKET`, the Windows service, the Linux service, the macOS system extension). `uiLanguages` (BCP 47, most preferred first) resolve the "system" language. */
  open(uiLanguages: (string)[]): Promise<void>;
  /** Read the installed components' versions from the service, without holding the engine. */
  versions(): Promise<Versions>;
  /** Query or change the installed service or system extension. */
  service(action: string): Promise<boolean>;
  /** Clear the local reports listed by About. */
  clearReports(): Promise<void>;
  /** Watch tray state. */
  tray(): Promise<Accessor<TrayModel>>;
  /** Report whether the host shows a tray icon the window can be reopened from: without one, closing the window quits. */
  setTrayAvailable(available: boolean): void;
  /** Resolve window close policy. */
  closeRequested(): CloseAction;
  /** Whether this process was started at login. */
  readonly launchedAtLogin: boolean;
}

/** Desktop native API. */
export declare const Desktop: DesktopModule;

/** Format native API. */
export interface FormatModule {
  /** Format a byte count. */
  size(bytes: number): string;
  /** Format bytes per second. */
  rate(bps: number): string;
  /** Format elapsed seconds. */
  uptime(seconds: number): string;
  /** Format delay and classify quality. */
  latency(ms?: number | null): Latency;
  /** Format Unix seconds as a calendar date. */
  date(ts: number): string;
  /** Format relative time. */
  ago(ts: number): string;
}

/** Format native API. */
export declare const Format: FormatModule;

/** Home native API. */
export interface HomeModule {
  /** Watch current proxy groups. */
  panel(): Promise<Accessor<HomePanel>>;
  /** Watch the latest delay test's progress. */
  delayProgress(): Promise<Accessor<DelayProgress>>;
  /** Select a member of a manual group. */
  selectProxy(group: string, proxy: string): Promise<void>;
  /** Measure delays for one group or all groups. */
  testDelays(group?: string | null, options?: DelayOptions | null): Promise<DelayResult>;
  /** List localized map regions. */
  regions(): (RegionInfo)[];
  /** Resolve a cached flag path if available. */
  flagPath(code: string): Promise<string | null>;
}

/** Home native API. */
export declare const Home: HomeModule;

/** I18n native API. */
export interface I18nModule {
  /** Watch the resolved language. */
  language(): Promise<Accessor<Language>>;
  /** Format a native message synchronously. */
  t(key: string, args?: Record<string, string> | null): string;
  /** Translate an error by stable code. */
  errorText(err: AppError): string;
}

/** I18n native API. */
export declare const I18n: I18nModule;

/** Networks native API. */
export interface NetworksModule {
  /** Register or reuse this device through a running group. */
  registerWarp(via: string, protocol: string, reset: boolean): Promise<WarpRegistration>;
  /** Refresh the selected VPN Gate servers through a running group. */
  listVpnGate(via: string, countries: (string)[], count: number): Promise<(GateServer)[]>;
  /** Erase local exit credentials and server configurations. */
  forgetExits(): Promise<void>;
  /** Read the running configuration's mesh networks; none while it is stopped. */
  status(): Promise<(MeshNetwork)[]>;
  /** Get the sign-in page of a network that asks for one. */
  login(name: string): Promise<string>;
}

/** Networks native API. */
export declare const Networks: NetworksModule;

/** Place native API. */
export interface PlaceModule {
  /** Watch the local IP's place: looked up at launch, when the network changes and on demand. */
  local(): Promise<Accessor<LocalPlace>>;
}

/** Place native API. */
export declare const Place: PlaceModule;

/** Ordered routing plans. Documents cross the bridge as JSON to retain arbitrary member conditions. */
export interface PlansModule {
  /** Read plans with source and readOnly metadata, and the current plan id. */
  list(): Promise<string>;
  /** Read a plan. */
  get(id: string): Promise<string>;
  /** Create from the template with an empty source, use ":blank" for just the catch-all, or copy a plan by id. */
  create(name: string, source: string): Promise<string>;
  /** Save plan edits. */
  update(id: string, document: string): Promise<void>;
  /** Delete a user plan. */
  delete(id: string): Promise<void>;
  /** Select a plan and its sources. The legacy subscription alias uses the active source’s plan. */
  usePlan(id: string, sources: (string)[]): Promise<void>;
  /** Restore the bundled default. */
  restore(): Promise<void>;
}

/** Ordered routing plans. Documents cross the bridge as JSON to retain arbitrary member conditions. */
export declare const Plans: PlansModule;

/** Profiles native API. */
export interface ProfilesModule {
  /** Change a source's membership in the shared pool. */
  setInPool(id: string, on: boolean): Promise<void>;
  /** Enable or disable a subscription alongside the others. */
  setEnabled(id: string, on: boolean): Promise<void>;
  /** Add one JSON proxy to My Nodes. */
  addManualNode(document: string): Promise<void>;
  /** Replace a manual proxy by its original name. */
  editManualNode(name: string, document: string): Promise<void>;
  /** Delete one manual proxy. */
  removeManualNode(name: string): Promise<void>;
  /** List saved proxies in configuration order. */
  nodes(id: string): Promise<(ProfileNode)[]>;
  /** Read the complete proxy settings as JSON. */
  node(id: string, name: string): Promise<string>;
  /** Replace a subscription proxy's settings on this device. */
  editNode(id: string, name: string, document: string): Promise<void>;
  /** Revert to the subscription's settings for this proxy. */
  restoreNode(id: string, name: string): Promise<void>;
  /** Check for a newer routing template and optionally apply it. */
  checkTemplate(apply: boolean): Promise<string>;
  /** Watch the profile list. */
  view(): Promise<Accessor<ProfilesView>>;
  /** Import a subscription URL or a pending install handle. */
  importUrl(url: string, name?: string | null, autoUpdate?: boolean | null, hours?: number | null, inPool?: boolean | null): Promise<void>;
  /** Import a local configuration. */
  importFile(path: string): Promise<void>;
  /** Import pasted node links. */
  importLinks(text: string, name: string): Promise<void>;
  /** Apply supplied profile fields. */
  edit(id: string, edit: ProfileEdit): Promise<void>;
  /** Refresh one profile. */
  update(id: string): Promise<void>;
  /** Select and apply a profile. */
  activate(id: string): Promise<void>;
  /** Change scheduled updates. */
  setAutoUpdate(id: string, on: boolean): Promise<void>;
  /** Preview removal before confirmation. */
  removal(id: string): Promise<Removal>;
  /** Delete a confirmed profile. */
  remove(id: string): Promise<void>;
}

/** Profiles native API. */
export declare const Profiles: ProfilesModule;

/** Routing native API. */
export interface RoutingModule {
  /** List the running core's rules in order; none while it is stopped. */
  rules(): Promise<(KernelRule)[]>;
  /** Ask the kernel which rule of the active configuration a destination meets (a domain or an address; port 0 is 443; network "tcp" or "udp"). */
  test(host: string, port: number, network: string): Promise<RuleTest>;
}

/** Routing native API. */
export declare const Routing: RoutingModule;

/** Settings native API. */
export interface SettingsModule {
  /** Watch effective preferences. */
  settings(): Promise<Accessor<SettingsView>>;
  /** Persist changed fields only. */
  update(patch: SettingsPatch): Promise<void>;
  /** Read one of the app's own secrets (a password or key a settings document leaves out, D155) from the platform's credential store: `tunnel.*` and `network.*` keys only; null when none is kept. */
  secret(key: string): Promise<string | null>;
  /** Keep one of the app's own secrets in the platform's credential store, or forget it (empty). */
  setSecret(key: string, value: string): Promise<void>;
  /** Watch effective launch registration. */
  loginItem(): Promise<Accessor<LoginItemStatus>>;
  /** Request launch registration or removal. */
  setLaunchAtLogin(on: boolean): Promise<void>;
  /** Watch capture availability. */
  systemProxyAvailable(): Promise<Accessor<boolean>>;
}

/** Settings native API. */
export declare const Settings: SettingsModule;

/** Tunnel native API. */
export interface TunnelModule {
  /** Watch the latest tunnel and traffic snapshot. */
  state(): Promise<Accessor<TunnelState>>;
  /** Start the active configuration. */
  connect(): Promise<void>;
  /** Stop the tunnel. */
  disconnect(): Promise<void>;
  /** Connect or disconnect according to the current phase. */
  toggle(): Promise<void>;
  /** Change routing mode. */
  setMode(mode: Mode): Promise<void>;
  /** Change TUN capture. */
  setTun(on: boolean): Promise<void>;
  /** Change system proxy capture. */
  setSystemProxy(on: boolean): Promise<void>;
  /** Request ownership with user authorization. */
  takeOver(): Promise<void>;
  /** Request system extension deactivation. */
  deactivateExtension(): Promise<void>;
  /** Re-read host status. */
  refresh(): Promise<void>;
}

/** Tunnel native API. */
export declare const Tunnel: TunnelModule;

/** SignInFlow native API. */
export declare class SignInFlow {
  /** Start an isolated flow, optionally prefilling an address. */
  constructor(address?: string | null);
  /** Resolve site policy and reset earlier credentials. */
  probe(address: string): Promise<Probe>;
  /** Submit credentials and return only the next prompt. */
  signInPassword(identifier: string, pw: string): Promise<Step>;
  /** Request an email verification code. */
  sendEmailCode(email: string): Promise<void>;
  /** Submit the one-time code. */
  signInEmailCode(email: string, code: string): Promise<Step>;
  /** Verify TOTP against the in-memory challenge. */
  verifyTwoFactor(code: string): Promise<Step>;
  /** Persist the session after replacement consent. */
  complete(replace: boolean): Promise<SignedIn>;
  /** Frees the Rust value now (else when the object is collected); the object throws after. */
  dispose(): void;
  [Symbol.dispose](): void;
}

