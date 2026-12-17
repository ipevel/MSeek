export type Accessor<T> = () => T
export type Stop = () => void

export type Mode = "rule" | "global" | "direct"
export type Phase = "idle" | "connecting" | "connected" | "disconnecting" | "recovering" | "recoveryFailed" | "otherUser" | "unavailable" | "needsApproval" | "needsReboot"
export type Takeover = "settings" | "tun" | "none"
export type Page = "home" | "profiles" | "accounts" | "settings" | "activity" | "backup" | "about"
export type QuitReason = "user" | "logout" | "shutdown" | "restart" | "update"
export type QuitOutcome = "quit" | "cancelled"
export type LogLevel = "debug" | "info" | "warning" | "error"
export type RestoreMode = "replace" | "merge"
export type Language = "zh" | "en"
export type LanguagePref = "system" | "zh" | "en"
export type Appearance = "system" | "light" | "dark"
export type CloseAction = "hide" | "quit"
export type TunStack = "profile" | "system" | "mips" | "gvisor" | "mixed"
export type DelayTest = "http" | "tcp"
export type PerAppMode = "off" | "include" | "exclude"
export type LinkKind = "install" | "provider" | "ignored"
export type EventKind = "link" | "showWindow" | "systemProxyUnavailable" | "restoreCompleted"
export type ProfileKind = "link" | "file" | "provider" | "manual"
export type Condition = "active" | "expiring" | "trafficLow" | "expired" | "trafficUsedUp" | "notStarted" | "disabled" | "unusable"
export type ProviderState = "signedIn" | "signInRequired" | "accountDisabled" | "credentialsUnavailable"
export type StepKind = "twoFactor" | "confirm" | "replace"
export type LatencyLevel = "unknown" | "good" | "fair" | "poor"

export interface AppError {
  code: string
  message: string
  retryable: boolean
  retryAfterS?: number | null
}

export interface Traffic {
  up: number
  down: number
  upTotal: number
  downTotal: number
}

export interface History {
  up: number[]
  down: number[]
}

export interface TunnelState {
  phase: Phase
  mode: Mode
  startedAtMs: number
  tunEnabled: boolean
  systemProxyEnabled: boolean
  takeover: Takeover
  canTakeOver: boolean
  coreAvailable: boolean
  traffic: Traffic
  history: History
  lastError?: AppError | null
}

export interface LinkAction {
  kind: LinkKind
  origin?: string | null
  name?: string | null
  handle?: string | null
}

export interface Event {
  kind: EventKind
  link?: LinkAction | null
}

export interface Node {
  name: string
  kind: string
  delayMs?: number | null
  selected: boolean
}

export interface Region {
  code: string
  nodes: Node[]
}

export interface Group {
  name: string
  kind: string
  now: string
  selectable: boolean
  autoMember?: string | null
  regions: Region[]
  others: string[]
}

export type PanelSource = "kernel" | "configuration"
export interface DelayOptions { method: string; timeout: number; concurrency: number }
export interface DelayResult { method: string; fallback: boolean }
export interface DelayProgress { done: number; total: number }

export interface HomePanel {
  source: PanelSource
  mode: Mode
  groups: Group[]
}

export interface RegionInfo {
  code: string
  name: string
  lon: number
  lat: number
}

export interface LocalPlace {
  ip?: string | null
  city?: string | null
  cityZh?: string | null
  region?: string | null
  regionZh?: string | null
  countryCode?: string | null
  countryZh?: string | null
  isp?: string | null
  ispZh?: string | null
  longitude?: number | null
  latitude?: number | null
}

export interface Usage {
  upload: number
  download: number
  total: number
  expire: number
}

export interface ProfileRow {
  id: string
  name: string
  kind: ProfileKind
  providerId: string | null
  remoteId: number | null
  active: boolean
  inPool: boolean
  hasRules?: boolean | null
  autoUpdate: boolean
  hours: number
  updatedAt: number
  usage?: Usage | null
  proxyCount?: number | null
  status: string
  condition?: Condition | null
  notice?: string | null
  updateFailed: boolean
  droppedEdits?: number | null
}

export interface ProfilesView {
  rows: ProfileRow[]
  active?: string | null
}

export interface ProfileEdit {
  name?: string | null
  url?: string | null
  autoUpdate?: boolean | null
  hours?: number | null
}

export interface Removal {
  profile: ProfileRow
  active: boolean
  successor?: ProfileRow | null
  poolNodes?: number | null
}

export interface ListedProvider {
  name: string
  origin: string
  logo?: string | null
}

export interface Subscription {
  id: number
  planId: string
  name: string
  status: string
  usable: boolean
  condition: Condition
  usage: Usage
  notice?: string | null
}

export interface AccountRow {
  id: string
  name: string
  origin: string
  account: string
  state: ProviderState
  subscriptions: Subscription[]
  active?: number | null
  syncedAt?: number | null
  error?: AppError | null
}

export interface AccountsView {
  rows: AccountRow[]
}

export interface ProviderRemoval {
  provider: AccountRow
  profiles: ProfileRow[]
  active: boolean
  successor?: ProfileRow | null
}

export interface Probe {
  origin: string
  name: string
  methods: string[]
  captcha: string[]
  codeLength: number
  providerId?: string | null
}

export interface Step {
  kind: StepKind
  methods: string[]
  account?: string | null
  expiresAt?: number | null
}

export interface SignedIn {
  provider: AccountRow
  profiles: ProfilesView
}

export interface SettingsView {
  language: LanguagePref
  appearance: Appearance
  closeAction: CloseAction
  launchAtLogin: boolean
  tun: boolean
  systemProxy: boolean
  mixedPort: number
  allowLan: boolean
  tunStack: TunStack
  includeAllNetworks: boolean
  warpProtocol: string
  delayTest: DelayTest
  perAppMode: PerAppMode
  perAppPackages: string[]
  notifications: boolean
  tunnelSettings: string
  networkSettings: string
  desktopSettings: string
}

export interface SettingsPatch {
  language?: LanguagePref | null
  appearance?: Appearance | null
  closeAction?: CloseAction | null
  launchAtLogin?: boolean | null
  tun?: boolean | null
  systemProxy?: boolean | null
  mixedPort?: number | null
  allowLan?: boolean | null
  tunStack?: TunStack | null
  includeAllNetworks?: boolean | null
  warpProtocol?: string | null
  delayTest?: DelayTest | null
  perAppMode?: PerAppMode | null
  perAppPackages?: string[] | null
  notifications?: boolean | null
  tunnelSettings?: string | null
  networkSettings?: string | null
  desktopSettings?: string | null
}

export interface LoginItemStatus {
  enabled: boolean
  needsApproval: boolean
}

export interface ConnectionRow {
  id: string
  host: string
  network: string
  rule: string
  chains: string[]
  process: string
  upload: number
  download: number
  up: number
  down: number
  startedAtMs: number
  source: string
  destination: string
  ruleEntryId: string
}

export interface LogRow {
  seq: number
  level: LogLevel
  message: string
  timeMs: number
}

export interface LogPage {
  rows: LogRow[]
  nextSeq: number
  truncated: boolean
}

export interface LogsCursor {
  seq: number
  paused: boolean
}

export interface BackupTarget {
  id: string
  provider: string
  account: string
  lastBackupAt?: number | null
  lastError?: string | null
}

export interface BackupView {
  targets: BackupTarget[]
  busy: boolean
  icloudAvailable: boolean
}

export interface FileInfo {
  legacy: boolean
  createdAt: number
  device: string
  appVersion: string
  profiles: number
  plans: number
}

export interface BackupEntry {
  id: string
  info: FileInfo
  size: number
}

export interface Versions {
  app: string
  core: string
  service: string
}

export interface License {
  name: string
  version: string
  license: string
  text: string
}

export interface CrashReport {
  id: string
  createdAt: number
  summary: string
}

export interface Latency {
  text: string
  level: LatencyLevel
}

export interface TrayItem {
  id: string
  label: string
  enabled: boolean
  checked: boolean
}

export interface TrayModel {
  connected: boolean
  items: TrayItem[]
}

export interface Tunnel {
  state(): Promise<Accessor<TunnelState>>
  connect(): Promise<void>
  disconnect(): Promise<void>
  toggle(): Promise<void>
  setMode(mode: Mode): Promise<void>
  setTun(on: boolean): Promise<void>
  setSystemProxy(on: boolean): Promise<void>
  takeOver(): Promise<void>
  deactivateExtension(): Promise<void>
  refresh(): Promise<void>
}

export interface App {
  setForeground(visible: boolean): void
  setPage(page: Page): void
  onEvent(cb: (value: Event) => void): Stop
  handleLink(raw: string): LinkAction
  quit(reason: QuitReason): Promise<QuitOutcome>
}

export interface Home {
  panel(): Promise<Accessor<HomePanel>>
  selectProxy(group: string, proxy: string): Promise<void>
  testDelays(group?: string | null, options?: DelayOptions | null): Promise<DelayResult>
  delayProgress(): Promise<Accessor<DelayProgress>>
  regions(): RegionInfo[]
  flagPath(code: string): Promise<string | null>
  localPlace(): Promise<Accessor<LocalPlace>>
}

export interface Plans {
  list(): Promise<string>
  get(id: string): Promise<string>
  create(name: string, source: string): Promise<string>
  update(id: string, document: string): Promise<void>
  delete(id: string): Promise<void>
  usePlan(id: string, sources: string[]): Promise<void>
  restore(): Promise<void>
}

export interface ProfileNode {
  name: string
  protocol: string
  region: string
  edited: boolean
  editable: boolean
}

export interface Profiles {
  setInPool(id: string, on: boolean): Promise<void>
  setEnabled(id: string, on: boolean): Promise<void>
  addManualNode(document: string): Promise<void>
  editManualNode(name: string, document: string): Promise<void>
  removeManualNode(name: string): Promise<void>
  nodes(id: string): Promise<ProfileNode[]>
  node(id: string, name: string): Promise<string>
  editNode(id: string, name: string, document: string): Promise<void>
  restoreNode(id: string, name: string): Promise<void>
  checkTemplate(apply: boolean): Promise<string>
  view(): Promise<Accessor<ProfilesView>>
  importUrl(url: string, name?: string | null, autoUpdate?: boolean | null, hours?: number | null, inPool?: boolean | null): Promise<void>
  importFile(path: string): Promise<void>
  importLinks(text: string, name: string): Promise<void>
  edit(id: string, edit: ProfileEdit): Promise<void>
  update(id: string): Promise<void>
  activate(id: string): Promise<void>
  setAutoUpdate(id: string, on: boolean): Promise<void>
  removal(id: string): Promise<Removal>
  remove(id: string): Promise<void>
}

export interface Accounts {
  SignInFlow: new (address?: string) => SignInFlow
  view(): Promise<Accessor<AccountsView>>
  directory(): Promise<ListedProvider[]>
  logo(url: string): Promise<string | null>
  sync(id: string): Promise<void>
  syncAll(maxAgeS?: number | null): Promise<void>
  signOutRemoval(id: string): Promise<ProviderRemoval>
  signOut(id: string): Promise<void>
  use(id: string, remoteId: number): Promise<void>
  securityUrl(id: string): string
  devicesUrl(id: string): string
}

export interface SignInFlow {
  probe(address: string): Promise<Probe>
  signInPassword(identifier: string, pw: string): Promise<Step>
  sendEmailCode(email: string): Promise<void>
  signInEmailCode(email: string, code: string): Promise<Step>
  verifyTwoFactor(code: string): Promise<Step>
  complete(replace: boolean): Promise<SignedIn>
  dispose(): void
}

export interface Settings {
  settings(): Promise<Accessor<SettingsView>>
  update(patch: SettingsPatch): Promise<void>
  secret(key: string): Promise<string | null>
  setSecret(key: string, value: string): Promise<void>
  loginItem(): Promise<Accessor<LoginItemStatus>>
  setLaunchAtLogin(on: boolean): Promise<void>
  systemProxyAvailable(): Promise<Accessor<boolean>>
}

export interface Activity {
  onConnections(cb: (value: ConnectionRow[]) => void): Stop
  closeConnection(id: string): Promise<void>
  closeAll(): Promise<void>
  logs(sinceSeq: number, level: LogLevel, query: string): LogPage
  onLogs(cb: (value: LogsCursor) => void): Stop
  setLogLevel(level: LogLevel): Promise<void>
  pauseLogs(paused: boolean): void
  clearLogs(): void
  exportLogs(level: LogLevel, query: string): string
}

export interface Backup {
  view(): Promise<Accessor<BackupView>>
  exportFile(path: string): Promise<void>
  inspectFile(path: string): Promise<FileInfo>
  restoreFile(path: string, mode: RestoreMode): Promise<void>
  enableICloud(): Promise<void>
  signInGoogle(): Promise<void>
  signOutGoogle(): Promise<void>
  disableTarget(id: string): Promise<void>
  backupNow(): Promise<void>
  list(targetId: string): Promise<BackupEntry[]>
  restore(targetId: string, entryId: string, mode: RestoreMode): Promise<void>
  deleteAll(targetId: string): Promise<void>
}

export interface About {
  versions(): Versions
  licenses(): License[]
  exportDiagnostics(path: string): Promise<void>
  crashReports(): Promise<CrashReport[]>
}

export interface I18n {
  format: Format
  language(): Promise<Accessor<Language>>
  t(key: string, args?: Record<string, string> | null): string
  errorText(err: AppError): string
}

export interface Format {
  size(bytes: number): string
  rate(bps: number): string
  uptime(seconds: number): string
  latency(ms?: number | null): Latency
  date(ts: number): string
  ago(ts: number): string
}

export interface Desktop {
  tray(): Promise<Accessor<TrayModel>>
  closeRequested(): CloseAction
  readonly launchedAtLogin: boolean
}

export interface RoutingModule {
  rules(): Promise<{ computed?: boolean; kind: string; payload: string; target: string }[]>;
  test(host: string, port: number, network: string): Promise<{ needsKernel?: boolean; matched: boolean; index: number; computed?: boolean; kind: string; payload: string; target: string; chain: string[]; resolvedIp: string }>;
}

export interface MeshNetwork {
  name: string; id: string; kind: string; state: "starting" | "needsLogin" | "waiting" | "online" | "failed";
  loginUrl: string; addresses: string[]; peerCount: number; nodeId: string; networkName: string; error: string;
}
export interface NetworksModule {
  status(): Promise<MeshNetwork[]>;
  login(name: string): Promise<string>;
}

export interface ExitOperations {
  registerWarp(via: string, protocol: string, reset: boolean): Promise<{ device: string; registeredAtMs: number }>
  listVpnGate(via: string, countries: string[], count: number): Promise<{ name: string; country: string; latency: number }[]>
  forgetExits(): Promise<void>
}

export interface MSeek {
  Networks: ExitOperations & NetworksModule
  Routing: RoutingModule
  Tunnel: Tunnel
  App: App
  Home: Home
  Profiles: Profiles
  Plans: Plans
  Accounts: Accounts
  Settings: Settings
  Activity: Activity
  Backup: Backup
  About: About
  I18n: I18n
  Desktop?: Desktop
}
