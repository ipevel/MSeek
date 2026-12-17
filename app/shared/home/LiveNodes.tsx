import { cleanup, createMotion, effect, reduceMotion, Scroll, signal, Text, token, View } from "nsh";
import { Button, Input } from "nsh/base";
import { Glyph } from "../../ui/Controls";
import { feel } from "../../ui/feel";
import { Flag } from "../../ui/Flag";
import { CardRow, Cell, CollapsingPage, GlassButton, glyphs, Group, Latency, Surface } from "../../ui/Mobile";
import type { Node } from "../fixtures/home";
import { errorText } from "../live";
import type { HomeState } from "../state";
import type { LiveGroup, LiveRegion } from "./business";
import { hasProfile } from "./profiles";
import { nodeSummary, planName } from "./summary";
import { latencyStore } from "../state/latency";
import { zh } from "../zh";

const best = (members: Node[]) => {
  const known = members.map(server => server.latency).filter((value): value is number => value !== null);
  return known.length ? Math.min(...known) : null;
};

function MeasureButton(props: { home: HomeState; available: boolean }) {
  const spin = createMotion();
  effect(() => {
    if (props.home.testing()) spin.play("spin");
    else spin.reset();
  });
  return <GlassButton label={props.home.testing() ? zh.measuring : zh.test} round={!props.home.testing()}
    onPress={() => { if (props.available) void props.home.testDelays(); }} class={props.home.testing() ? "px-3 gap-1.5" : ""}>
    <If when={props.home.testing()} else={<Glyph path={glyphs.gauge} size={22} weight={2} color={token(props.available ? "foreground" : "faint")} />}>
      <View style={spin.style}><Glyph path={glyphs.spinner} size={16} weight={2.4} color={token("foreground")} /></View>
      <Text class="text-foreground text-[15px] font-medium">{zh.measuring}</Text>
    </If>
  </GlassButton>;
}

function uses(group: LiveGroup) {
  if (!group.node) return group.now;
  return group.node.name === group.now ? group.now : `${group.now} · ${group.node.name}`;
}

const GLOBAL = "GLOBAL";

export function LiveNodes(props: { home: HomeState; back: () => void; bottom: number; openGroup: (name: string) => void }) {
  const home = props.home;
  const groups = () => home.groups();
  const global = () => home.mode() === "global";
  const globalGroup = () => groups().find(group => group.name === GLOBAL);
  const globalNodes = () => (globalGroup()?.regions ?? []).filter(row => row.own).flatMap(row => row.nodes);
  const listed = () => global() ? globalNodes().length > 0 : groups().length > 0;
  const available = () => home.mode() !== "direct" && listed();
  const summary = () => nodeSummary({
    mode: home.mode(), phase: home.phase(), testing: home.testing(), progress: home.delayProgress(), plan: planName(),
    groups: groups().length, nodes: global() ? globalNodes().length : home.nodes().length,
  });
  const query = signal("");
  const failed = signal("");
  const shown = () => {
    const text = query().trim().toLowerCase();
    return globalNodes().filter(server => `${server.region.name}${server.name}${server.protocol}`.toLowerCase().includes(text));
  };
  const choose = (name: string) => {
    const group = globalGroup();
    if (!group?.selectable || group.now === name) return;
    feel.select();
    failed.set("");
    home.selectIn(group.name, name).catch(error => failed.set(errorText(error)));
  };
  const methodNames: Record<string, string> = { url: "URL", connect: "Connect", icmp: "ICMP", tcp: "TCP" };
  const fallback = () => home.lastTest()?.fallback ? zh.tcpFallback(methodNames[latencyStore.value().method] ?? latencyStore.value().method) : "";
  return <View class="flex-1" classList={{ "bg-background": Surface() !== "glass" }}>
    <CollapsingPage title={zh.nodes} back={props.back} bottom={props.bottom} actions={<MeasureButton home={home} available={available()} />}
      refresh={available() ? () => void home.testDelays() : undefined}>
      <If when={home.mode() !== "direct"} else={
        <Empty title={zh.directTitle} body={zh.directBody} />
      }>
        <If when={listed()} else={!hasProfile() ? <Empty title={zh.noProfileTitle} body={zh.noProfileBody} />
          : global() ? <Empty title={zh.noNodesTitle} body={zh.noNodesBody} /> : <Empty title={zh.noGroupsTitle} body={zh.noGroupsBody} />}>
          <Text class="text-muted-foreground text-[13px] px-8 pb-1.5 line-clamp-2" accessibilityLiveRegion="polite">{summary()}</Text>
          <If when={fallback()}><Text class="text-muted-foreground text-[13px] px-8 pb-1.5">{fallback()}</Text></If>
          <If when={global()} else={
            <Group>
              <Each of={groups()} key={group => group.name}>{(group, index) =>
                <Cell title={group().name} note={uses(group())} divider={index() > 0} chevron onPress={() => props.openGroup(group().name)}
                  trailing={group().node ? <Latency value={group().node!.latency} timeout={zh.timeout} measuring={home.testing() ? zh.measuring : undefined} /> : undefined} />
              }</Each>
            </Group>
          }>
            <View class="mx-4 mb-3 h-9 rounded-full bg-field flex-row items-center pl-3 gap-2">
              <Glyph path={glyphs.search} size={17} weight={2.2} color={token("muted-foreground")} />
              <Input class="flex-1 h-9 text-foreground text-[17px]" style={{ placeholderColor: token("faint") }} accessibilityLabel={zh.search} placeholder={zh.search}
                value={query()} onChange={({ value }) => query.set(value)} />
            </View>
            <If when={failed()}>
              <Text class="text-destructive text-[13px] px-8 pb-2" accessibilityLiveRegion="assertive">{failed()}</Text>
            </If>
            <If when={shown().length > 0} else={<Text class="text-muted-foreground text-[15px] px-8 py-2">{zh.empty}</Text>}>
              <Group>
                <Each of={shown()} key={server => server.name}>{(server, index) =>
                  <CardRow flat title={server().name} detail={server().protocol} divider={index() > 0}
                    leading={<Flag code={server().region.code} size={22} ring={token("flag-ring")} />}
                    chosen={globalGroup()?.now === server().name} chosenLabel={zh.inUse} disabled={!globalGroup()?.selectable}
                    onPress={() => choose(server().name)}
                    trailing={<Latency value={server().latency} timeout={zh.timeout} measuring={home.testing() ? zh.measuring : undefined} size={12} />} />
                }</Each>
              </Group>
            </If>
          </If>
        </If>
      </If>
    </CollapsingPage>
  </View>;
}

function Empty(props: { title: string; body: string }) {
  return <View class="items-center px-10 pt-16 gap-2">
    <View class="size-14 rounded-full bg-field items-center justify-center mb-2">
      <Glyph path={glyphs.route} size={28} weight={2} color={token("muted-foreground")} />
    </View>
    <Text class="text-foreground text-[17px] font-semibold text-center">{props.title}</Text>
    <Text class="text-muted-foreground text-[15px] text-center">{props.body}</Text>
  </View>;
}

export function LiveGroupPage(props: { home: HomeState; name: string; back: () => void; bottom: number }) {
  const home = props.home;
  const group = () => home.groups().find(item => item.name === props.name);
  const region = signal("");
  const query = signal("");
  const failed = signal("");
  let leaving: ReturnType<typeof setTimeout> | undefined;
  cleanup(() => clearTimeout(leaving));
  const choose = (proxy: string) => {
    const current = group();
    if (!current?.selectable || current.now === proxy) return;
    feel.select();
    failed.set("");
    home.selectIn(current.name, proxy).then(() => {
      clearTimeout(leaving);
      leaving = setTimeout(props.back, reduceMotion() ? 0 : 180);
    }, error => failed.set(errorText(error)));
  };
  const chooseRegion = (row: LiveRegion) => {
    const current = group();
    if (!current?.selectable || home.regionChosenIn(current, row)) return;
    feel.select();
    failed.set("");
    home.chooseRegionIn(current, row).then(() => {
      clearTimeout(leaving);
      leaving = setTimeout(props.back, reduceMotion() ? 0 : 180);
    }, error => failed.set(errorText(error)));
  };
  const regionOn = (row: LiveRegion) => !!group() && home.regionChosenIn(group()!, row);
  const using = (row: LiveRegion, name: string) => row.own && !regionOn(row) && group()?.now === name;
  const text = () => query().trim().toLowerCase();
  const filtered = () => region() !== "" || !!text();
  const rows = () => [...group()?.regions ?? []].sort((a, b) => (best(a.nodes) ?? Infinity) - (best(b.nodes) ?? Infinity));
  const shown = (row: LiveRegion) => row.nodes
    .filter(server => (region() === "" || region() === row.region.code) && `${row.region.name}${server.name}${server.protocol}`.toLowerCase().includes(text()));
  const ways = () => {
    const current = group();
    if (!current) return [];
    const list = current.auto ? [current.auto, ...current.others] : current.others;
    return list.map(name => ({ name, path: name === current.auto ? glyphs.bolt : name === "DIRECT" || name === "REJECT" ? glyphs.direct : glyphs.branch,
      node: home.groups().find(item => item.name === name)?.node ?? null }));
  };
  return <View class="flex-1" classList={{ "bg-background": Surface() !== "glass" }}>
    <CollapsingPage title={props.name} back={props.back} bottom={props.bottom}>
      <View class="mx-4 h-9 rounded-full bg-field flex-row items-center pl-3 gap-2">
        <Glyph path={glyphs.search} size={17} weight={2.2} color={token("muted-foreground")} />
        <Input class="flex-1 h-9 text-foreground text-[17px]" style={{ placeholderColor: token("faint") }} accessibilityLabel={zh.search} placeholder={zh.search}
          value={query()} onChange={({ value }) => query.set(value)} />
      </View>
      <Scroll horizontal class="mt-2.5 mb-4 grow-0" contentClass="px-4 gap-1.5 flex-row">
        <Each of={["", ...rows().map(row => row.region.code)]}>{code => {
          const on = () => region() === code();
          const name = () => code() === "" ? zh.all : rows().find(row => row.region.code === code())?.region.name ?? code();
          return <Button selected={on()} onPress={() => region.set(code())} accessibilityLabel={zh.filterBy(name())}
            class="h-8 px-3 rounded-full items-center justify-center active:opacity-75 transition-colors duration-150 motion-reduce:transition-none"
            classList={{ "bg-chip-on": on(), "bg-field": !on() }}>
            <Text class={on() ? "text-accent-foreground text-[14px] font-semibold" : "text-foreground text-[14px] font-medium"}>{name()}</Text>
          </Button>;
        }}</Each>
      </Scroll>
      <If when={failed()}>
        <Text class="text-destructive text-[13px] px-8 pb-2" accessibilityLiveRegion="assertive">{failed()}</Text>
      </If>
      <If when={!filtered() && ways().length > 0}>
        <Group class="mb-3">
          <Each of={ways()} key={way => way.name}>{(way, index) =>
            <CardRow flat title={way().name} detail={way().node ? way().node!.name : undefined} divider={index() > 0}
              chosen={group()?.now === way().name} chosenLabel={zh.inUse} disabled={!group()?.selectable} onPress={() => choose(way().name)}
              leading={<Glyph path={way().path} size={22} weight={1.5} color={token("accent-foreground")} />}
              trailing={way().node ? <Latency value={way().node!.latency} timeout={zh.timeout} size={12} /> : undefined} />
          }</Each>
        </Group>
      </If>
      <Each of={rows()} key={row => row.region.code}>{row => <If when={shown(row()).length > 0}>
        <Group class="mb-3">
          <CardRow flat title={row().region.name} leading={<Flag code={row().region.code} size={22} ring={token("flag-ring")} />}
            detail={zh.count(shown(row()).length)}
            chosen={regionOn(row())} chosenLabel={zh.inUse} onPress={group()?.selectable ? () => chooseRegion(row()) : undefined}
            trailing={<Latency value={best(shown(row()))} timeout={zh.timeout} measuring={home.testing() ? zh.measuring : undefined} size={12} />} />
          <Each of={shown(row())} key={server => server.name}>{server =>
            <CardRow flat title={server().name} detail={server().protocol} divider
              chosen={using(row(), server().name)} chosenLabel={zh.inUse} disabled={!group()?.selectable}
              onPress={row().own ? () => choose(server().name) : undefined}
              trailing={<Latency value={server().latency} timeout={zh.timeout} measuring={home.testing() ? zh.measuring : undefined} size={12} />} />
          }</Each>
        </Group>
      </If>}</Each>
      <If when={!rows().some(row => shown(row).length > 0) && (filtered() || ways().length === 0)}>
        <Text class="text-muted-foreground text-[15px] px-8 py-2">{zh.empty}</Text>
      </If>
    </CollapsingPage>
  </View>;
}
