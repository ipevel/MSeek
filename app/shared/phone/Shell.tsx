import { AnimatedValue, cleanup, colorScheme, computed, effect, host, platform, reduceMotion, safeArea, signal, untracked, UrlScheme, View, windowSize, type JSX, type ViewStyle } from "nsh";
import { tunnelStore } from "../state/tunnel";
import { diagnosticsStore } from "../state/diagnostics";
import { chosenProfile, hasProfile, profiles, useProfile } from "../home/profiles";
import { readLink } from "../links";
import { createNavStack, NavPage as SystemPage, NavStack } from "nsh/base";
import { Icon, TabBar } from "nsh/mobile";
import { icons } from "../../ui/Controls";
import { ChoicePage, contentSpan, DetailRoot, GlassTabs, railWidth, verticalBar, type Choice, type NavItem } from "../../ui/Mobile";
import type { Skin } from "../../ui/skin";
import { MobileHome } from "../home/MobileHome";
import { MobileNodes, NodeGroupPage } from "../home/MobileNodes";
import { NodePage } from "./NodePage";
import { LiveGroupPage, LiveNodes } from "../home/LiveNodes";
import type { Node } from "../fixtures/home";
import type { Rule } from "../state/plans";
import type { HomeState } from "../state";
import { zh } from "../zh";
import { Choose, Directory, ProviderPage, SignIn, TwoFactor, type AccountRoute } from "./Account";
import { ConnectionPage, type ConnectionDetail, PhoneActivity } from "./Activity";
import { PlanPage, RoutingTab } from "./Routing";
import { GroupPage, RulePage } from "./PlanEditor";
import { PlanNamePage, type PlanNaming } from "./Rules";
import { AboutPage, SchemesPage, BackupPage, LatencyPage, LicencesPage, ResetPage, PhoneSettings, ReleaseNotesPage, UpdatesPage } from "./Settings";
import { DnsEntryPage, DnsPage } from "./Dns";
import { DiagnosticsPage } from "./Diagnostics";
import { FakeIpPage, FrontProxyPage, OnDemandPage, OnDemandRulePage, ProxyPage, ProxySharePage, TcpPage, TunnelOptionsPage, UdpPage } from "./Tunnel";
import { ExitsPage, GatePage, NetworkPage, NetworksPage, WarpPage } from "./Networks";
import { networkStore } from "../state/networks";
import { createSettings } from "../state/settings";
import type { DnsList } from "../state/dns";
import { AddPage, AddTypePage, NodesImportPage, PhoneSubscriptions, SourceEditPage, SourcePage } from "./Subscriptions";
import { PerAppPage } from "./PerApp";
import { AdaptiveFrame, DetailPlaceholder, NodePanel, panelRoom } from "./Adaptive";
import type { WindowLayout } from "./layout";

const tabs = [0, 1, 4, 5];
const symbols = ["shield", "signpost.right.and.left", "waveform.path.ecg", "person.crop.circle", "link", "gearshape"];
const filledSymbols = ["shield.fill", "signpost.right.and.left.fill", "waveform.path.ecg", "person.crop.circle.fill", "link", "gearshape.fill"];
const vectors = [icons[0], icons[1], icons[2], icons[3], icons[4], icons[5]];
const svg = (body: string) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">${body}</svg>`;
const line = `fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"`;
const solid = `fill="black" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"`;
const gear = icons[5].replace(/^M12 15a3 3 0 1 0 0-6a3 3 0 1 0 0 6 /, "");
const filled = [
  svg(`<path ${solid} d="${icons[0]}"/>`),
  svg(`<path ${line} d="M6 3v12 M18 9a9 9 0 0 1-9 9"/><circle ${solid} cx="18" cy="6" r="3"/><circle ${solid} cx="6" cy="18" r="3"/>`),
  svg(`<path ${line} d="${icons[2]}"/>`),
  svg(`<path ${solid} d="${icons[3]}"/>`),
  svg(`<path ${line} d="${icons[4]}"/>`),
  svg(`<path ${solid} fill-rule="evenodd" d="${gear} M12 16.2a4.2 4.2 0 1 0 0-8.4a4.2 4.2 0 1 0 0 8.4"/>`),
];
const tabIcons = symbols.map((symbol, index) => platform.os === "ios" ? <Icon symbol={symbol} />
  : <Icon svg={svg(`<path ${line} d="${vectors[index]}"/>`)} />);
const selectedIcons = filled.map((markup, index) => platform.os === "ios" ? <Icon symbol={filledSymbols[index]} /> : <Icon svg={markup} />);
const items = () => tabs.map(index => ({ title: zh.tabs[index], icon: tabIcons[index], selectedIcon: selectedIcons[index] }));
const signpost = "M12 3v3 M12 11v2 M12 18v3 M5 6h11l3 2.5L16 11H5z M19 13H8l-3 2.5L8 18h11z";
const navShapes: Omit<NavItem, "title">[] = [
  { outline: icons[0], selected: { fill: icons[0] } },
  { outline: signpost, selected: { stroke: "M12 3v3 M12 11v2 M12 18v3", fill: "M5 5.5h11l3 2.75L16 11H5z M19 13H8l-3 2.75L8 18.5h11z" } },
  { outline: icons[4], selected: { stroke: icons[4] } },
  { outline: icons[5], selected: { fill: `${gear} M12 16.2a4.2 4.2 0 1 0 0-8.4a4.2 4.2 0 1 0 0 8.4`, evenodd: true } },
];
const navItems = (): NavItem[] => tabs.map((index, at) => ({ title: zh.tabs[index], ...navShapes[at] }));

export function PhoneShell(props: {
  home: HomeState; skin: Skin;
  wide?: boolean;
  wideHome?: (bottom: () => number, stage: (span: { start: number; end: number } | null) => void, panelBottom: () => number,
    add: { provider: () => void; subscription: () => void }) => JSX.Element;
  adaptive?: () => WindowLayout;
}) {
  const home = props.home;
  const nav = createNavStack(["root"]);
  const choice = signal<Choice | null>(null);
  const rule = signal<number | null>(null);
  const group = signal<string | null>(null);
  const source = signal("");
  const provider = signal("");
  const node = signal<Node | null>(null);
  const nodeSource = signal("");
  const newProtocol = signal("ss");
  const nodeGroup = signal(0);
  const liveGroup = signal("");
  const onDemandRule = signal<number | null>(null);
  const network = signal<string | null>(null);
  const settingsState = createSettings("macos");
  const dnsEntry = signal<{ list: DnsList; index: number | null }>({ list: "overseas", index: null });
  const naming = signal<PlanNaming>("new");
  const planId = signal("default");
  const connection = signal<ConnectionDetail | null>(null);
  const rulePrefill = signal<Partial<Rule> | null>(null);
  const openRule = (index: number | null) => { rulePrefill.set(null); rule.set(index); nav.push("rule"); };
  const ruleFor = (prefill: Partial<Rule>) => { rulePrefill.set(prefill); rule.set(null); nav.push("rule"); };
  const openGroup = (name: string | null) => { group.set(name); nav.push("group"); };
  const namePlan = (mode: PlanNaming) => { naming.set(mode); nav.push("plan-name"); };
  const prefill = signal("");
  const openAdd = (value?: string) => { prefill.set(value ?? ""); nav.push("add"); };
  const openNodes = (value?: string) => { prefill.set(value ?? ""); nav.push("nodes-import"); };
  const choose = (request: Choice) => { choice.set(request); nav.push("choice"); };
  function follow(text: string) {
    const link = readLink(text);
    if (!link) return;
    if (link.kind === "install") { home.tab.set(4); nav.popToRoot(); openAdd(link.url); }
    else if (link.kind === "provider") { home.tab.set(4); nav.popToRoot(); nav.push("providers"); }
    else {
      const on = home.phase() === "on" || home.phase() === "connecting";
      if (link.kind === "toggle" || (link.kind === "connect") !== on) home.activate();
    }
  }
  cleanup(UrlScheme.on("open", ({ url }) => follow(url)));
  if (host.available()) {
    effect(() => host.post("tunnel-settings", { ...tunnelStore.value(), tailscale: networkStore.legacyTailscale() }));
    effect(() => host.post("network-settings", { networks: networkStore.networks(), warp: networkStore.warp(), gate: networkStore.gate() }));
    effect(() => host.post("diagnostics-settings", { guard: diagnosticsStore.guard(), level: diagnosticsStore.level() }));
    const status = computed(() => {
      const node = home.mode() === "direct" ? null : home.node();
      return { phase: home.phase(), mode: home.mode(), region: node?.region.name ?? "", node: node?.name ?? "",
        subscription: chosenProfile()?.title ?? "", live: settingsState.prefs().notifications };
    }, { equals: (before, after) => JSON.stringify(before) === JSON.stringify(after) });
    let since: number | null = null;
    effect(() => {
      const now = status();
      if (now.phase === "on" && since === null) since = Date.now();
      if (now.phase !== "on") since = null;
      host.post("status", { ...now, since });
    });
    cleanup(host.on<{ action: "connect" | "disconnect" | "toggle" }>("tunnel-action", data => follow(`mseek://${data.action}`)));
    cleanup(host.on<{ mode: "smart" | "global" | "direct" }>("set-mode", data => home.mode.set(data.mode)));
    cleanup(host.on<{ title: string }>("use-subscription", data => {
      const found = profiles().find(item => item.title === data.title);
      if (found) useProfile(found.key);
    }));
  }
  const column = () => verticalBar();
  const bar = (): "system" | "glass" | "rail" => column() ? "rail" : platform.os === "ios" && props.wide ? "glass" : "system";
  const floating = () => platform.os === "ios" && bar() === "system";
  const barBottom = () => safeArea().bottom >= 30 ? 20 : 16;
  const layout = () => props.adaptive?.() ?? null;
  const androidRail = () => !!layout()?.rail;
  const panes = () => !!layout()?.panes;
  const panel = () => panes() && hasProfile();
  const panelGroup = signal<number | string | null>(null);
  const picked = signal<string | null>(null);
  if (typeof host.params.tab === "number") home.tab.set(host.params.tab as number);
  const bottom = () => bar() === "rail" ? safeArea().bottom + 16 : bar() === "glass" ? barBottom() + 64 + 16
    : floating() ? safeArea().bottom + 84 : androidRail() ? safeArea().bottom + 16 : 16;
  const panelBottom = () => bar() === "glass" ? barBottom() : homeBottom();
  const homeBottom = () => bar() === "rail" ? Math.max(safeArea().bottom, 16) : bar() === "glass" ? barBottom() + 64 + 12
    : floating() ? safeArea().bottom + 66 : androidRail() ? safeArea().bottom + 16 : 16;
  const nodes = (region?: number) => {
    home.query.set("");
    home.region.set(region ?? -1);
    if (panel()) panelGroup.set(null);
    else nav.push("nodes");
  };
  const select = ({ index }: { index: number }) => {
    nav.popToRoot();
    home.tab.set(tabs[index]);
  };
  const push = (next: AccountRoute) => nav.push(next);
  const done = () => nav.popToRoot();
  const fromHome = (next: string) => { if (panes() || (props.wide && props.wideHome)) select({ index: tabs.indexOf(4) }); nav.push(next); };
  effect(() => { if (panel() && ["nodes", "node-group"].includes(String(nav.routes()[nav.routes().length - 1]))) untracked(() => nav.popToRoot()); });
  const NavPage = (page: Parameters<typeof SystemPage>[0]) => {
    const depth = untracked(() => nav.routes().length);
    return <SystemPage statusBar={platform.os === "android" ? { foreground: colorScheme() === "dark" ? "light" : "dark" } : undefined} {...page}>
      <DetailRoot.Provider value={() => panes() && home.tab() !== 0 && depth === 2}>{page.children}</DetailRoot.Provider>
    </SystemPage>;
  };
  const fromList = (next: string) => { if (panes() && home.tab() !== 0) nav.setRoutes(["root", next]); else nav.push(next); };
  const tabPages = () => <If when={home.tab() !== 1} else={<RoutingTab bottom={bottom()} namePlan={mode => { naming.set(mode); fromList("plan-name"); }}
    openPlan={id => { planId.set(id); fromList("plan"); }} />}>
    <If when={home.tab() !== 4} else={<PhoneSubscriptions bottom={bottom()} addProvider={() => fromList("providers")}
      openSource={id => { source.set(id); fromList("source"); }} openAdd={value => { prefill.set(value ?? ""); fromList("add"); }}
      openNodes={value => { prefill.set(value ?? ""); fromList("nodes-import"); }} openAddType={() => fromList("add-type")}
      openProvider={host => { provider.set(host); fromList("provider"); }} inspect={(server, subscription) => { node.set(server); nodeSource.set(subscription); fromList("node"); }}
      editSource={id => { source.set(id); fromList("source-edit"); }} />}>
      <PhoneSettings skin={props.skin} state={settingsState} bottom={bottom()} choose={request => { choice.set(request); fromList("choice"); }} open={fromList} />
    </If>
  </If>;
  const selected = () => Math.max(0, tabs.indexOf(home.tab()));
  const tabBar = (id: string, at: string) => <TabBar testID={id} class={at} items={items()} selectedIndex={selected()} onChange={select} />;
  const ownTabs = (id: string, vertical: boolean, style?: ViewStyle) => <GlassTabs testID={id} items={navItems()} selected={selected()}
    onChange={index => select({ index })} label={zh.tabList} vertical={vertical} style={style} />;
  const span = () => contentSpan();
  const homeStage = signal<{ start: number; end: number } | null>(null);
  const barSpan = () => (props.wide && home.tab() === 0 && homeStage()) || span();
  const barShift = new AnimatedValue(0);
  let barTab = home.tab();
  effect(() => {
    const across = span(), bar = barSpan(), tab = home.tab();
    const to = (bar.start + bar.end) / 2 - (across.start + across.end) / 2;
    untracked(() => { void barShift.timing(to, { duration: tab !== barTab && !reduceMotion() ? 280 : 0 }); barTab = tab; });
  });
  return <View class="flex-1 bg-background">
    <If when={props.wide && home.tab() === 0 && props.wideHome} else={
    <AdaptiveFrame layout={layout()} tab={home.tab()} tabs={tabs} select={index => select({ index })} list={tabPages}
      picked={() => nav.routes().length > 1 ? picked() : null} pick={title => picked.set(title)}>
    <NavStack class="flex-1" state={nav}>{route => {
      if (route === "nodes" && home.isLive()) return <NavPage headerVisible={false} title={zh.routing}>
        <LiveNodes home={home} back={() => nav.pop()} bottom={bottom()} openGroup={name => { liveGroup.set(name); nav.push("node-group"); }} />
      </NavPage>;
      if (route === "node-group" && home.isLive()) return <NavPage headerVisible={false}><LiveGroupPage home={home} name={liveGroup()} back={() => nav.pop()} bottom={bottom()} /></NavPage>;
      if (route === "nodes") return <NavPage headerVisible={false} title={zh.routing}>
        <MobileNodes home={home} back={() => nav.pop()} bottom={bottom()} choose={choose} subscriptions={() => select({ index: tabs.indexOf(4) })}
          openGroup={group => { nodeGroup.set(group); nav.push("node-group"); }} />
      </NavPage>;
      if (route === "node-group") return <NavPage headerVisible={false}><NodeGroupPage home={home} group={nodeGroup()} back={() => nav.pop()} bottom={bottom()} /></NavPage>;
      if (route === "tunnel-options") return <NavPage headerVisible={false}><TunnelOptionsPage back={() => nav.pop()} bottom={bottom()} editFakeIp={() => nav.push("fake-ip")} /></NavPage>;
      if (route === "per-app") return <NavPage headerVisible={false}><PerAppPage back={() => nav.pop()} bottom={bottom()} /></NavPage>;
      if (route === "fake-ip") return <NavPage headerVisible={false}><FakeIpPage back={() => nav.pop()} bottom={bottom()} /></NavPage>;
      if (route === "tunnel-proxy") return <NavPage headerVisible={false}><ProxyPage back={() => nav.pop()} bottom={bottom()} choose={choose} open={next => nav.push(next)} /></NavPage>;
      if (route === "proxy-share") return <NavPage headerVisible={false}><ProxySharePage back={() => nav.pop()} bottom={bottom()} /></NavPage>;
      if (route === "proxy-front") return <NavPage headerVisible={false}><FrontProxyPage back={() => nav.pop()} bottom={bottom()} choose={choose} /></NavPage>;
      if (route === "tunnel-tcp") return <NavPage headerVisible={false}><TcpPage back={() => nav.pop()} bottom={bottom()} choose={choose} /></NavPage>;
      if (route === "tunnel-udp") return <NavPage headerVisible={false}><UdpPage back={() => nav.pop()} bottom={bottom()} choose={choose} /></NavPage>;
      if (route === "tunnel-networks") return <NavPage headerVisible={false}><NetworksPage back={() => nav.pop()} bottom={bottom()}
        edit={id => { network.set(id); nav.push("network"); }} /></NavPage>;
      if (route === "network") return <NavPage headerVisible={false}><NetworkPage id={network()} back={() => nav.pop()} bottom={bottom()} choose={choose} /></NavPage>;
      if (route === "tunnel-exits") return <NavPage headerVisible={false}><ExitsPage back={() => nav.pop()} bottom={bottom()} open={next => nav.push(next)} /></NavPage>;
      if (route === "exit-warp") return <NavPage headerVisible={false}><WarpPage back={() => nav.pop()} bottom={bottom()} choose={choose} /></NavPage>;
      if (route === "exit-gate") return <NavPage headerVisible={false}><GatePage back={() => nav.pop()} bottom={bottom()} choose={choose} /></NavPage>;
      if (route === "settings-reset") return <NavPage headerVisible={false}><ResetPage state={settingsState} back={() => nav.pop()} bottom={bottom()} /></NavPage>;
      if (route === "settings-latency") return <NavPage headerVisible={false}><LatencyPage back={() => nav.pop()} bottom={bottom()} choose={choose} /></NavPage>;
      if (route === "settings-updates") return <NavPage headerVisible={false}><UpdatesPage back={() => nav.pop()} bottom={bottom()} choose={choose} /></NavPage>;
      if (route === "settings-backup") return <NavPage headerVisible={false}><BackupPage state={settingsState} skin={props.skin} back={() => nav.pop()} bottom={bottom()} /></NavPage>;
      if (route === "settings-about") return <NavPage headerVisible={false}><AboutPage state={settingsState} skin={props.skin} back={() => nav.pop()} bottom={bottom()} open={next => nav.push(next)} /></NavPage>;
      if (route === "settings-schemes") return <NavPage headerVisible={false}><SchemesPage back={() => nav.pop()} bottom={bottom()} /></NavPage>;
      if (route === "settings-notes") return <NavPage headerVisible={false}><ReleaseNotesPage state={settingsState} back={() => nav.pop()} bottom={bottom()} /></NavPage>;
      if (route === "settings-licences") return <NavPage headerVisible={false}><LicencesPage state={settingsState} back={() => nav.pop()} bottom={bottom()} /></NavPage>;
      if (route === "on-demand") return <NavPage headerVisible={false}><OnDemandPage back={() => nav.pop()} bottom={bottom()}
        editRule={index => { onDemandRule.set(index); nav.push("on-demand-rule"); }} /></NavPage>;
      if (route === "on-demand-rule") return <NavPage headerVisible={false}><OnDemandRulePage index={onDemandRule()} back={() => nav.pop()} bottom={bottom()} choose={choose} /></NavPage>;
      if (route === "diagnostics") return <NavPage headerVisible={false}><DiagnosticsPage back={() => nav.pop()} bottom={bottom()} choose={choose} state={settingsState} openActivity={() => nav.push("activity")} /></NavPage>;
      if (route === "dns") return <NavPage headerVisible={false}><DnsPage back={() => nav.pop()} bottom={bottom()} choose={choose}
        edit={(list, index) => { dnsEntry.set({ list, index }); nav.push("dns-entry"); }} /></NavPage>;
      if (route === "dns-entry") return <NavPage headerVisible={false}><DnsEntryPage list={dnsEntry().list} index={dnsEntry().index} back={() => nav.pop()} bottom={bottom()} /></NavPage>;
      if (route === "activity") return <NavPage headerVisible={false}><PhoneActivity home={home} skin={props.skin} bottom={bottom()} choose={choose}
        back={() => nav.pop()} openConnection={detail => { connection.set(detail); nav.push("connection"); }} /></NavPage>;
      if (route === "plan") return <NavPage headerVisible={false}><PlanPage id={planId()} back={() => nav.pop()} bottom={bottom()} choose={choose}
        openRule={openRule} openGroup={openGroup} namePlan={namePlan} /></NavPage>;
      if (route === "plan-name") return <NavPage headerVisible={false}><PlanNamePage mode={naming()} back={() => nav.pop()} bottom={bottom()} choose={choose} /></NavPage>;
      if (route === "connection") return <NavPage headerVisible={false}><ConnectionPage detail={connection()!} back={() => nav.pop()} bottom={bottom()} addRule={ruleFor} /></NavPage>;
      if (route === "node") return <NavPage headerVisible={false}><NodePage server={node()} subscription={nodeSource()} protocol={newProtocol()} back={() => nav.pop()} bottom={bottom()} choose={choose} done={() => nav.popToRoot()} /></NavPage>;
      if (route === "choice") return <NavPage headerVisible={false}><ChoicePage request={choice()!} back={() => nav.pop()} bottom={bottom()} /></NavPage>;
      if (route === "rule") return <NavPage headerVisible={false}><RulePage index={rule()} prefill={rulePrefill()} back={() => nav.pop()} bottom={bottom()} choose={choose} /></NavPage>;
      if (route === "source") return <NavPage headerVisible={false}><SourcePage id={source()} back={() => nav.pop()} bottom={bottom()} openEdit={() => nav.push("source-edit")} /></NavPage>;
      if (route === "provider") return <NavPage headerVisible={false}><ProviderPage host={provider()} back={() => nav.pop()} bottom={bottom()} push={push} choose={choose} /></NavPage>;
      if (route === "source-edit") return <NavPage headerVisible={false}><SourceEditPage id={source()} back={() => nav.pop()} bottom={bottom()} /></NavPage>;
      if (route === "add-type") return <NavPage headerVisible={false}><AddTypePage back={() => nav.pop()} bottom={bottom()}
        addProvider={() => nav.push("providers")} openLink={() => openAdd()} openNodes={() => openNodes()} newNode={protocol => { node.set(null); newProtocol.set(protocol); nav.push("node"); }} /></NavPage>;
      if (route === "add") return <NavPage headerVisible={false}><AddPage prefill={prefill()} back={() => nav.pop()} done={() => nav.popToRoot()} bottom={bottom()} choose={choose}
        addProvider={() => nav.push("providers")} openNodes={() => openNodes()} /></NavPage>;
      if (route === "nodes-import") return <NavPage headerVisible={false}><NodesImportPage prefill={prefill()} back={() => nav.pop()} done={() => nav.popToRoot()} bottom={bottom()} /></NavPage>;
      if (route === "group") return <NavPage headerVisible={false}><GroupPage name={group()} back={() => nav.pop()} bottom={bottom()} choose={choose} /></NavPage>;
      if (route === "providers") return <NavPage headerVisible={false}><Directory bottom={bottom()} push={push} back={() => nav.pop()} /></NavPage>;
      if (route === "signin") return <NavPage headerVisible={false}><SignIn bottom={bottom()} push={push} back={() => nav.pop()} done={done} /></NavPage>;
      if (route === "twofactor") return <NavPage headerVisible={false}><TwoFactor bottom={bottom()} push={push} back={() => nav.pop()} done={done} /></NavPage>;
      if (route === "choose") return <NavPage headerVisible={false}><Choose bottom={bottom()} back={() => nav.pop()} done={done} /></NavPage>;
      return <NavPage headerVisible={false} headerBackTitle={zh.back}>
        <If when={home.tab() !== 0} else={
          <View class="flex-1">
            <MobileHome home={home} skin={props.skin} bottom={homeBottom()} nodes={nodes}
              subscriptions={() => select({ index: tabs.indexOf(4) })} addProvider={() => fromHome("providers")} choose={choose}
              addSubscription={() => fromHome("add-type")} lead={panel() ? panelRoom(layout()!).lead : undefined} fold={layout()?.tabletop ?? null} />
            <If when={panel()}>
              <NodePanel home={home} width={panelRoom(layout()!).width} top={safeArea().top + 8} bottom={safeArea().bottom + (layout()!.short ? 8 : 16)}
                group={panelGroup} open={group => panelGroup.set(group)} choose={choose} subscriptions={() => select({ index: tabs.indexOf(4) })} />
            </If>
          </View>
        }>
          <If when={!panes()} else={<DetailPlaceholder tab={home.tab()} />}>{tabPages()}</If>
        </If>
      </NavPage>;
    }}</NavStack>
    </AdaptiveFrame>
    }>{props.wideHome!(homeBottom, span => homeStage.set(span), panelBottom, { provider: () => fromHome("providers"), subscription: () => fromHome("add-type") })}</If>
    <If when={bar() === "rail"} else={
      <If when={bar() === "glass"} else={
        <If when={floating()} else={<If when={!androidRail()}>{tabBar("phone-tabs", platform.os === "android" ? "bg-muted" : "")}</If>}>
          <View class="absolute bottom-0" style={{ left: span().start, right: windowSize().width - span().end }}>{tabBar("phone-tabs", "w-full")}</View>
        </If>
      }>
        <View class="absolute left-0 right-0 items-center" style={{ pointerEvents: "box-none", bottom: barBottom(),
          paddingLeft: span().start, paddingRight: windowSize().width - span().end }}>
          <View style={{ pointerEvents: "box-none", transform: [{ translateX: barShift }] }}>
            {ownTabs("pad-tabs", false, { width: Math.min(440, barSpan().end - barSpan().start - 32) })}
          </View>
        </View>
      </If>
    }>
      <View class="absolute" style={{ pointerEvents: "box-none", bottom: Math.max(safeArea().bottom, 16),
        ...(column()!.side === "right" ? { right: (column()!.inset - railWidth) / 2 } : { left: (column()!.inset - railWidth) / 2 }) }}>
        {ownTabs("rail-tabs", true)}
      </View>
    </If>
  </View>;
}
