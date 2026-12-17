import { effect, Scroll, signal, Text, View } from "nsh";
import { Button as Pressable, Input } from "nsh/base";
import type { JSX } from "nsh/types";
import { Glyph, NodeRow } from "../../ui/Controls";
import { Button, Empty, Icon, Label } from "../../ui/Desktop";
import { paths } from "../../ui/icons";
import { feedback, type Skin } from "../../ui/skin";
import type { Node } from "../fixtures/home";
import type { LiveGroup, LiveRegion } from "../home/business";
import { hasProfile } from "../home/profiles";
import { codeOf } from "../live";
import { latencyStore } from "../state/latency";
import type { HomeState } from "../state";
import { zh } from "../zh";
import type { DesktopApp } from "./app";

function uses(group: LiveGroup) {
  if (!group.node) return group.now;
  return group.node.name === group.now ? group.now : `${group.now} · ${group.node.name}`;
}
const best = (members: Node[]) => {
  const known = members.map(server => server.latency).filter((value): value is number => value !== null);
  return known.length ? Math.min(...known) : null;
};

export function LiveServers(props: { home: HomeState; skin: Skin; app?: DesktopApp; close?: () => void; header?: JSX.Element }) {
  const home = props.home;
  const skin = props.skin;
  const tag = skin.mobile ? zh.inUse : undefined;
  const groups = () => home.groups();
  const open = signal<string | null>(null);
  const openRegion = signal<string | null>(null);
  effect(() => { if (open() === null && groups().length) open.set(groups().find(group => group.node)?.name ?? groups()[0].name); });
  const filtered = () => home.region() !== -1 || !!home.query().trim();
  const matches = (server: Node) => (home.region() === -1 || home.region() === server.region.index)
    && `${server.region.name}${server.name}${server.protocol}`.toLowerCase().includes(home.query().trim().toLowerCase());
  const methodNames: Record<string, string> = { url: "URL", connect: "Connect", icmp: "ICMP", tcp: "TCP" };
  const fallback = () => home.lastTest()?.fallback ? zh.tcpFallback(methodNames[latencyStore.value().method] ?? latencyStore.value().method) : "";
  const global = () => home.mode() === "global";
  const globalGroup = () => groups().find(group => group.name === "GLOBAL");
  const globalNodes = () => (globalGroup()?.regions ?? []).filter(row => row.own).flatMap(row => row.nodes);
  const named = (server: Node) => `${server.region.name}${server.name}${server.protocol}`.toLowerCase().includes(home.query().trim().toLowerCase());
  const listed = () => global() ? globalNodes().length > 0 : groups().length > 0;
  function choose(group: LiveGroup, name: string) {
    if (!group.selectable || group.now === name) return;
    void home.selectIn(group.name, name);
    props.close?.();
  }
  function chooseRegion(group: LiveGroup, row: LiveRegion) {
    if (!group.selectable || home.regionChosenIn(group, row)) return;
    home.chooseRegionIn(group, row).catch(error => console.error(`region choice: ${codeOf(error)}`));
    props.close?.();
  }
  const glassPanel = !!skin.mobile && !!skin.glass;
  return <View class="flex-1" classList={{ "bg-background": !!skin.mobile && !glassPanel }}>
    {props.header}
    <If when={hasProfile()} else={
      <View class="flex-1 justify-center"><Empty icon="link" title={zh.noProfileTitle} body={zh.noProfileBody}>
        <Button label={zh.subscriptionTitle} icon="link" onPress={() => props.app?.go(4)} />
      </Empty></View>
    }>
      <If when={home.mode() !== "direct"} else={<View class="flex-1 justify-center px-6"><Label tone="muted" class="text-center">{zh.direct}</Label></View>}>
        <If when={listed()} else={<View class="flex-1 justify-center"><Empty id="live-nodes-none" icon="layers"
          title={global() ? zh.noNodesTitle : zh.noGroupsTitle} body={global() ? zh.noNodesBody : zh.noGroupsBody} /></View>}>
          <View class="px-3 gap-2.5 py-2">
            <View class="flex-row items-center gap-2 px-2.5 bg-foreground/5 border border-foreground/10"
              style={{ height: skin.header ? 34 : skin.fluent ? 32 : 28, borderRadius: skin.header ? 6 : skin.fluent ? 4 : 999 }}>
              <Icon name="search" size={13} tone="muted" />
              <Input class="flex-1 text-foreground h-full" style={{ fontSize: skin.header ? 14 : 13 }} accessibilityLabel={zh.search}
                placeholder={zh.search} value={home.query()} onChange={({ value }) => home.query.set(value)} />
            </View>
            <If when={!global()}><View class="flex-row flex-wrap gap-1.5">
              <Each of={[{ name: zh.all, index: -1 }, ...home.regions().map(region => ({ name: region.name, index: region.index }))]}>{chip =>
                <Pressable selected={home.region() === chip().index} onPress={() => home.region.set(chip().index)}
                  accessibilityLabel={zh.filterBy(chip().name)} class={`px-2.5 justify-center ${home.region() === chip().index ? "bg-primary" : `bg-foreground/5 ${feedback}`}`}
                  style={{ height: skin.header ? 30 : skin.fluent ? 28 : 24, borderRadius: skin.fluent ? 4 : 999 }}>
                  <Text class={home.region() === chip().index ? "text-primary-foreground font-medium" : "text-foreground"} style={{ fontSize: skin.header ? 13 : 12 }}>{chip().name}</Text>
                </Pressable>
              }</Each>
            </View></If>
          </View>
          <If when={fallback()}><Label size="small" tone="muted" class="px-4 pb-1.5">{fallback()}</Label></If>
          <Scroll class="flex-1 px-2">
            <If when={!global()} else={<>
              <Each of={globalNodes().filter(named)} key={server => server.name}>{server =>
                <NodeRow skin={skin} chosenLabel={tag} name={server().name} detail={server().protocol} flag={server().region.code} stacked timeout={zh.timeout}
                  latency={server().latency} selected={globalGroup()?.now === server().name} disabled={!globalGroup()?.selectable}
                  onPress={() => choose(globalGroup()!, server().name)} />
              }</Each>
              <If when={!globalNodes().some(named)}><Label tone="muted" class="p-3">{zh.empty}</Label></If>
            </>}>
            <Each of={groups()} key={group => group.name}>{group => {
              const expanded = () => filtered() || open() === group().name;
              const rows = () => group().regions.map(row => ({ whole: row, region: row.region, nodes: row.nodes.filter(matches) })).filter(row => row.nodes.length);
              return <If when={!filtered() || rows().length > 0}>
                <NodeRow skin={skin} chosenLabel={tag} name={group().name} trailing={uses(group())} flag={group().node?.region.code} latency={group().node ? group().node!.latency : undefined}
                  timeout={zh.timeout} expanded={expanded()} onPress={() => open.set(open() === group().name ? "" : group().name)} />
                <If when={expanded()}>
                  <If when={group().auto && !filtered()}>
                    <NodeRow skin={skin} chosenLabel={tag} name={group().auto!} detail={zh.auto} glyph={paths.zap} inset={18} stacked timeout={zh.timeout}
                      selected={group().now === group().auto} disabled={!group().selectable} onPress={() => choose(group(), group().auto!)} />
                  </If>
                  <Each of={rows()} key={row => row.region.code}>{row => {
                    const key = () => `${group().name}/${row().region.code}`;
                    const regionOpen = () => filtered() || openRegion() === key();
                    const toggle = () => openRegion.set(regionOpen() ? null : key());
                    const chosen = () => home.regionChosenIn(group(), row().whole);
                    const using = (name: string) => row().whole.own && !chosen() && group().now === name;
                    return <>
                      <NodeRow skin={skin} chosenLabel={tag} name={row().region.name} inset={18} flag={row().region.code} latency={best(row().nodes)}
                        detail={zh.count(row().nodes.length)}
                        timeout={zh.timeout} expanded={regionOpen()} selected={chosen()}
                        onPress={() => group().selectable ? chooseRegion(group(), row().whole) : toggle()}
                        onToggle={group().selectable ? toggle : undefined} toggleLabel={regionOpen() ? zh.hideNodes(row().region.name) : zh.showNodes(row().region.name)} />
                      <If when={regionOpen()}>
                        <Each of={row().nodes} key={server => server.name}>{server =>
                          <NodeRow skin={skin} chosenLabel={tag} name={server().name} detail={server().protocol} inset={18} stacked timeout={zh.timeout} latency={server().latency}
                            selected={using(server().name)} disabled={!group().selectable || !row().whole.own} onPress={() => choose(group(), server().name)} />
                        }</Each>
                      </If>
                    </>;
                  }}</Each>
                  <If when={!filtered()}>
                    <Each of={group().others.filter(name => name !== group().auto)}>{name =>
                      <NodeRow skin={skin} chosenLabel={tag} name={name()} detail={name() === "DIRECT" ? zh.modes.direct : undefined} glyph={name() === "DIRECT" ? paths.arrows : paths.layers}
                        inset={18} stacked timeout={zh.timeout} selected={group().now === name()} disabled={!group().selectable} onPress={() => choose(group(), name())} />
                    }</Each>
                  </If>
                </If>
              </If>;
            }}</Each>
            <If when={filtered() && !groups().some(group => group.regions.some(row => row.nodes.some(matches)))}><Label tone="muted" class="p-3">{zh.empty}</Label></If>
            </If>
          </Scroll>
          <View class="flex-row items-center justify-start gap-3 px-3.5 py-2.5 border-t border-foreground/10">
            <If when={home.testing()}><Glyph size={12} path={paths.gauge} /></If>
            <Label size="small" tone="muted">{zh.latency}</Label><Label size="small" tone="success">{"<100"}</Label>
            <Label size="small" tone="warning">100–300</Label><Label size="small" tone="destructive">{`>300 / ${zh.timeout}`}</Label>
          </View>
        </If>
      </If>
    </If>
  </View>;
}
