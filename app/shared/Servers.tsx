import { cleanup, Clipboard, effect, Scroll, signal, Text, View } from "nsh";
import { Button as Pressable, Input, Switch } from "nsh/base";
import { Menu, type MenuItem } from "nsh/desktop";
import { Glyph, NodeRow } from "../ui/Controls";
import { Button, Empty, Icon, IconButton, Label, os } from "../ui/Desktop";
import { paths } from "../ui/icons";
import { feedback, type Skin } from "../ui/skin";
import type { DesktopApp } from "./desktop/app";
import { LiveServers } from "./desktop/LiveServers";
import { home as words } from "./desktop/strings";
import { nodes, regions, type Node } from "./fixtures/home";
import { chosenProfile, combine, hasProfile, isUsed, profiles, usedProfiles, useProfile } from "./home/profiles";
import { nodeSummary, planName } from "./home/summary";
import type { HomeState } from "./state";
import { zh } from "./zh";

export function ServerHeader(props: { home: HomeState; header?: boolean; app?: DesktopApp }) {
  const testing = signal(false);
  let timer: ReturnType<typeof setTimeout>;
  cleanup(() => clearTimeout(timer));
  const live = () => props.home.isLive();
  function measure() {
    if (live()) { void props.home.testDelays(); return; }
    clearTimeout(timer);
    if (testing()) { testing.set(false); return; }
    testing.set(true);
    timer = setTimeout(() => testing.set(false), 700);
  }
  const busy = () => live() ? props.home.testing() : testing();
  const testLabel = () => !busy() ? zh.test : live() ? zh.measuring : zh.testing;
  const testOff = () => live() && (!props.home.groups().length || busy());
  const name = () => !hasProfile() ? zh.noProfileTitle : combine() && usedProfiles().length > 1 ? zh.subscriptionsCount(usedProfiles().length) : chosenProfile()?.title ?? zh.profile;
  const detail = () => !hasProfile() ? "" : nodeSummary({
    mode: props.home.mode(), phase: props.home.phase(), testing: busy(), progress: props.home.delayProgress(), plan: planName(),
    groups: live() ? props.home.groups().length : zh.groups.length, nodes: live() ? props.home.nodes().length : nodes.length,
  });
  function switchSubscription() {
    const items: MenuItem[] = profiles().map(item => ({ label: item.title, checked: isUsed(item.key), onSelect: () => useProfile(item.key) }));
    void Menu.popup([...items, { type: "separator" }, { label: words.manage, onSelect: () => props.app?.go(4) }]);
  }
  return <If when={hasProfile()} else={<If when={props.header}><View class="flex-1 items-center justify-center"><Text class="text-foreground font-bold" style={{ fontSize: 15 }}>{zh.tabs[0]}</Text></View></If>}>
  <View class="flex-row items-center gap-2" classList={{ "flex-1 px-3": !!props.header, "px-3.5 pt-3.5 pb-1": !props.header }}>
    <Pressable accessibilityLabel={zh.switchProfile(name())} disabled={!hasProfile()} onPress={switchSubscription}
      class={`flex-1 flex-row items-center gap-2.5 rounded-lg px-1 py-1 ${feedback}`}>
      <If when={!props.header}><View class="items-center justify-center rounded-lg bg-foreground/10" style={{ width: 31, height: 31 }}><Icon name="cloud" size={17} /></View></If>
      <View class="flex-1 gap-0.5">
        <View class="flex-row items-center gap-1">
          <Text class="text-foreground font-semibold" style={{ fontSize: props.header ? 15 : 13 }}>{name()}</Text>
          <If when={hasProfile()}><Icon name="chevronDown" size={11} tone="muted" /></If>
        </View>
        <Text class="text-muted-foreground" style={{ fontSize: props.header ? 12 : 11, numberOfLines: 2 }}>{detail()}</Text>
      </View>
    </Pressable>
    <If when={hasProfile() && props.home.mode() !== "direct"}>
      <If when={os === "windows"} else={<IconButton label={testLabel()} icon={busy() && !live() ? "x" : "gauge"} onPress={measure} id="test-all" disabled={testOff()} />}>
        <Button label={testLabel()} onPress={measure} id="test-all" disabled={testOff()} />
      </If>
    </If>
  </View>
  </If>;
}

export function Servers(props: { home: HomeState; skin: Skin; app?: DesktopApp; compact?: boolean; close?: () => void }) {
  if (props.home.isLive()) return <LiveServers home={props.home} skin={props.skin} app={props.app} close={props.close}
    header={!props.skin.header ? <ServerHeader home={props.home} app={props.app} /> : undefined} />;
  const home = props.home;
  const skin = props.skin;
  const openGroup = signal(0);
  const expanded = signal(home.node().region.index);
  const smart = () => home.mode() === "smart";
  const global = () => home.mode() === "global";
  const filtered = () => home.region() !== -1 || !!home.query().trim();
  const collapsed = signal<number[]>([]);
  effect(() => {
    home.region();
    home.query();
    collapsed.set([]);
  });
  function toggle(key: number) {
    collapsed.update(keys => keys.includes(key) ? keys.filter(item => item !== key) : [...keys, key]);
  }
  const matches = (server: Node) => (home.region() === -1 || home.region() === server.region.index)
    && `${server.region.name}${server.name}${server.protocol}`.toLowerCase().includes(home.query().trim().toLowerCase());
  const named = (server: Node) => `${server.region.name}${server.name}${server.protocol}`.toLowerCase().includes(home.query().trim().toLowerCase());
  const empty = () => !nodes.some(global() ? named : matches);
  const tag = skin.mobile ? zh.inUse : undefined;
  function choose(server: Node, group: number) {
    home.select(server, group);
    props.close?.();
  }
  function nodeMenu(server: Node, at: { x: number; y: number }) {
    const groups: MenuItem[] = smart() ? [0, 2, 3].map(group => ({ label: words.useIn(zh.groups[group]), checked: home.selections()[group] === server, onSelect: () => home.select(server, group) })) : [];
    void Menu.popup([...groups, ...groups.length ? [{ type: "separator" } as MenuItem] : [], { label: words.measure, onSelect: () => {} },
      { label: words.copyName, shortcut: "mod+c", onSelect: () => { void Clipboard.writeText(server.name); } }], at);
  }
  const available = () => home.mode() !== "direct";
  const auto = paths.zap;
  return <View class="flex-1" classList={{ "bg-background": !!skin.mobile && !skin.glass }}>
    <If when={!skin.header}><ServerHeader home={home} app={props.app} /></If>
    <If when={hasProfile()} else={
      <View class="flex-1 justify-center"><Empty icon="link" title={zh.noProfileTitle} body={zh.noProfileBody}>
        <Button label={zh.subscriptionTitle} icon="link" onPress={() => props.app?.go(4)} />
      </Empty></View>
    }>
      <If when={available()} else={<View class="flex-1 justify-center px-6"><Label tone="muted" class="text-center">{zh.direct}</Label></View>}>
        <View class="px-3 gap-2.5 py-2">
          <View class="flex-row items-center gap-2 px-2.5 bg-foreground/5 border border-foreground/10"
            style={{ height: skin.header ? 34 : skin.fluent ? 32 : 28, borderRadius: skin.header ? 6 : skin.fluent ? 4 : 999 }}>
            <Icon name="search" size={13} tone="muted" />
            <Input class="flex-1 text-foreground h-full" style={{ fontSize: skin.header ? 14 : 13 }} accessibilityLabel={zh.search}
              placeholder={zh.search} value={home.query()} onChange={({ value }) => home.query.set(value)} />
          </View>
          <If when={!global()}><View class="flex-row flex-wrap gap-1.5">
            <Each of={[zh.all, ...zh.regions]}>{(name, index) =>
              <Pressable selected={home.region() === index() - 1} onPress={() => home.region.set(index() - 1)}
                accessibilityLabel={zh.filterBy(name())} class={`px-2.5 justify-center ${home.region() === index() - 1 ? "bg-primary" : `bg-foreground/5 ${feedback}`}`}
                style={{ height: skin.header ? 30 : skin.fluent ? 28 : 24, borderRadius: skin.fluent ? 4 : 999 }}>
                <Text class={home.region() === index() - 1 ? "text-primary-foreground font-medium" : "text-foreground"} style={{ fontSize: skin.header ? 13 : 12 }}>{name()}</Text>
              </Pressable>
            }</Each>
          </View></If>
        </View>
        <Scroll class="flex-1 px-2">
          <If when={empty()}><Label tone="muted" class="p-3">{zh.empty}</Label></If>
          <If when={global()}>
            <Each of={nodes.filter(named)}>{server =>
              <NodeRow skin={skin} chosenLabel={tag} name={server().name} detail={server().protocol} flag={server().region.code} stacked timeout={zh.timeout}
                latency={server().latency} selected={home.globalVia() === "node" && home.node() === server()}
                onPress={() => choose(server(), 0)} onContextMenu={at => nodeMenu(server(), at)} />
            }</Each>
          </If>
          <Each of={smart() ? [0, 1, 2, 3] : []}>{group => {
            const selected = () => group() === 0 ? home.node() : home.selections()[group()];
            const groupOpen = () => filtered() ? !collapsed().includes(group()) : openGroup() === group();
            const options = () => nodes.filter(server => matches(server) && (group() !== 3 || server.region.index === 4));
            return <If when={options().length > 0}>
              <If when={smart()}>
                <NodeRow skin={skin} chosenLabel={tag} name={zh.groups[group()]} trailing={selected().name} flag={selected().region.code} latency={selected().latency} timeout={zh.timeout}
                  expanded={groupOpen()} onPress={() => filtered() ? toggle(group()) : openGroup.set(groupOpen() ? -1 : group())} />
              </If>
              <If when={!smart() || groupOpen()}>
                <If when={smart() && !filtered() && group() === 0}>
                  <Switch class={`flex-row items-center gap-2.5 rounded-md pr-2 ${feedback}`} style={{ minHeight: skin.row + 6, paddingLeft: 26 }}
                    accessibilityLabel={zh.groups[1]} checked={home.automatic()} onChange={({ checked }) => home.automatic.set(checked)}
                    trackClass="w-8 h-[18px] rounded-full bg-foreground/20 checked:bg-primary p-0.5 flex-row items-center" thumbClass="size-3.5 rounded-full bg-white shadow-sm checked:translate-x-[14px] transition-transform duration-150">
                    <View class="items-center justify-center rounded-md bg-primary" style={{ width: 20, height: 20 }}><Glyph size={13} path={auto} color="#FFFFFF" weight={2} /></View>
                    <View class="flex-1 gap-0.5">
                      <Text class="text-foreground" style={{ fontSize: skin.header ? 14 : 13 }}>{zh.groups[1]}</Text>
                      <Text class="text-muted-foreground" style={{ fontSize: skin.header ? 12 : 11 }}>{zh.lowest(nodes[0].name)}</Text>
                    </View>
                  </Switch>
                </If>
                <Each of={regions}>{region => {
                  const rows = () => options().filter(server => server.region === region());
                  const key = () => (group() + 1) * 10 + region().index;
                  const open = () => filtered() ? !collapsed().includes(key()) : expanded() === region().index;
                  const inset = () => smart() ? 18 : 0;
                  return <If when={rows().length > 0}>
                    <NodeRow skin={skin} chosenLabel={tag} name={region().name} inset={inset()} flag={region().code} latency={rows()[0]?.latency}
                      detail={zh.count(rows().length)}
                      timeout={zh.timeout} expanded={open()} disabled={group() === 1} selected={home.chosenRegion(group()) === region().index}
                      onPress={() => { home.chooseRegion(region().index, group()); props.close?.(); }}
                      onToggle={() => filtered() ? toggle(key()) : expanded.set(open() ? -1 : region().index)}
                      toggleLabel={open() ? zh.hideNodes(region().name) : zh.showNodes(region().name)} />
                    <If when={open()}>
                      <Each of={rows()}>{server => <NodeRow skin={skin} chosenLabel={tag} name={server().name} detail={server().protocol} inset={inset()} stacked disabled={group() === 1}
                        selected={selected() === server() && home.chosenRegion(group()) === null && (!global() || home.globalVia() === "node")} timeout={zh.timeout} latency={server().latency}
                        onPress={() => choose(server(), group())} onContextMenu={at => nodeMenu(server(), at)} />}</Each>
                    </If>
                  </If>;
                }}</Each>
              </If>
            </If>;
          }}</Each>
          <If when={smart() && !filtered()}>
            <View class="h-px bg-foreground/10 mx-2 my-1.5" />
            <NodeRow skin={skin} chosenLabel={tag} name={zh.groups[4]} trailing="DIRECT" timeout={zh.timeout} onPress={() => {}} disabled />
          </If>
        </Scroll>
        <View class="flex-row items-center justify-start gap-3 px-3.5 py-2.5 border-t border-foreground/10">
          <Label size="small" tone="muted">{zh.latency}</Label><Label size="small" tone="success">{"<100"}</Label>
          <Label size="small" tone="warning">100–300</Label><Label size="small" tone="destructive">{`>300 / ${zh.timeout}`}</Label>
        </View>
      </If>
    </If>
  </View>;
}
