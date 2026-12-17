import { cleanup, createMotion, effect, platform, reduceMotion, Scroll, signal, Text, token, View } from "nsh";
import { Button, Input } from "nsh/base";
import { Glyph } from "../../ui/Controls";
import { feel } from "../../ui/feel";
import { Flag } from "../../ui/Flag";
import { CardRow, Cell, type Choice, CollapsingPage, GlassButton, glyphs, Group, Latency, Surface } from "../../ui/Mobile";
import { nodes, regions, type Node } from "../fixtures/home";
import { nodesOf, usedProfiles } from "./profiles";
import { nodeSummary, planName } from "./summary";
import type { HomeState } from "../state";
import { zh } from "../zh";

const android = platform.os === "android";
const best = (members: Node[]) => {
  const known = members.map(server => server.latency).filter((value): value is number => value != null);
  return known.length ? Math.min(...known) : null;
};
const ordered = [...regions].sort((a, b) =>
  (best(nodes.filter(server => server.region === a)) ?? Infinity) - (best(nodes.filter(server => server.region === b)) ?? Infinity));
const sourceOf = new Map<Node, string>();
function pool(): Node[] {
  const used = usedProfiles();
  if (used.length < 2) return nodes;
  const list: Node[] = [];
  for (const item of used) for (const server of nodesOf(item.key, item.nodes ?? 24)) {
    if (list.includes(server)) continue;
    list.push(server);
    sourceOf.set(server, item.title);
  }
  return list;
}
const membersOf = (group: number) => group === 3 ? pool().filter(server => server.region.index === 4) : pool();

const queue = () => ordered.flatMap(region => pool().filter(server => server.region === region));
const run = signal<Node[]>([]);
const done = signal(0);
const testing = () => done() < run().length;
let timer: ReturnType<typeof setInterval> | undefined;
function measureAll() {
  clearInterval(timer);
  if (testing()) {
    done.set(run().length);
    return;
  }
  run.set(queue());
  done.set(0);
  timer = setInterval(() => {
    done.update(count => count + 1);
    if (done() >= run().length) clearInterval(timer);
  }, 450);
}
const pending = (server: Node) => testing() && run().indexOf(server) >= done();

function routes(home: HomeState) {
  const selectedIn = (group: number) => group === 0 ? home.node() : group === 1 ? nodes[0] : home.selections()[group];
  return {
    selectedIn,
    groupStats(group: number) {
      if (group === 1) return zh.lowest(nodes[0].name);
      if (group === 0 && home.automatic()) return `${zh.groups[1]} · ${nodes[0].name}`;
      const region = home.chosenRegion(group);
      return region === null ? selectedIn(group).name : `${regions[region].name} · ${selectedIn(group).name}`;
    },
    choose(server: Node, group: number) {
      if (home.mode() === "global") home.select(server);
      else if (group === 0) {
        home.automatic.set(false);
        home.select(server, 0);
      } else home.select(server, group);
    },
    selected: (server: Node, group: number) => home.mode() === "global"
      ? home.globalVia() === "node" && home.node() === server
      : home.chosenRegion(group) === null && (group === 0 ? !home.automatic() && home.node() === server : home.selections()[group] === server),
  };
}

function MeasureButton(props: { available: boolean }) {
  const spin = createMotion();
  effect(() => {
    if (testing()) spin.play("spin");
    else spin.reset();
  });
  return <GlassButton label={testing() ? zh.testing : zh.test} round={!testing()} onPress={measureAll} class={testing() ? "px-3 gap-1.5" : ""}>
    <If when={testing()} else={<Glyph path={glyphs.gauge} size={22} weight={2} color={token(props.available ? "foreground" : "faint")} />}>
      <View style={spin.style}><Glyph path={glyphs.spinner} size={16} weight={2.4} color={token("foreground")} /></View>
      <Text class="text-foreground text-[15px] font-medium">{`${done()} / ${run().length}`}</Text>
    </If>
  </GlassButton>;
}

export function MobileNodes(props: {
  home: HomeState; back: () => void; bottom: number;
  choose: (request: Choice) => void;
  subscriptions: () => void;
  openGroup: (group: number) => void;
}) {
  const home = props.home;
  const route = routes(home);
  const smart = () => home.mode() === "smart";
  const available = () => home.mode() !== "direct";
  const summary = () => nodeSummary({
    mode: home.mode(), phase: home.phase(), testing: testing(), progress: { done: done(), total: run().length }, plan: planName(),
    groups: zh.groups.length, nodes: pool().length,
  });
  const Row = (row: { title: string; note: string; server?: Node | null; divider?: boolean; open?: () => void; value?: string }) =>
    <Cell title={row.title} note={row.note} divider={row.divider} chevron={!!row.open} value={row.value} onPress={row.open}
      trailing={row.server !== undefined ? <Latency value={row.server?.latency ?? null} timeout={zh.timeout}
        measuring={row.server && pending(row.server) ? zh.measuring : undefined} /> : undefined} />;

  return <View class="flex-1" classList={{ "bg-background": Surface() !== "glass" }}>
    <CollapsingPage title={zh.nodes} back={props.back} bottom={props.bottom} actions={<MeasureButton available={available()} />}
      refresh={available() ? () => { if (!testing()) measureAll(); } : undefined}>
      <If when={available()} else={
        <View class="items-center px-10 pt-16 gap-2">
          <View class="size-14 rounded-full bg-field items-center justify-center mb-2">
            <Glyph path={glyphs.route} size={28} weight={2} color={token("muted-foreground")} />
          </View>
          <Text class="text-foreground text-[17px] font-semibold text-center">{zh.directTitle}</Text>
          <Text class="text-muted-foreground text-[15px] text-center">{zh.directBody}</Text>
        </View>
      }>
        <Text class="text-muted-foreground text-[13px] px-8 pb-1.5 line-clamp-2" accessibilityLiveRegion="polite">{summary()}</Text>
        <If when={smart()} else={<GlobalNodes home={home} />}>
          <Group>
            <Each of={[0, 1, 2, 3]}>{(group, index) =>
              <Row title={zh.groups[group()]} note={route.groupStats(group())} server={route.selectedIn(group())} divider={index() > 0}
                open={() => props.openGroup(group())} />
            }</Each>
            <Row title={zh.groups[4]} note={zh.modes.direct} value="DIRECT" divider />
          </Group>
        </If>
      </If>
    </CollapsingPage>
  </View>;
}

function GlobalNodes(props: { home: HomeState }) {
  const home = props.home;
  const route = routes(home);
  const query = () => home.query().trim().toLowerCase();
  const shown = () => pool().filter(server => `${server.region.name}${server.name}${server.protocol}`.toLowerCase().includes(query()));
  return <>
    <View class="mx-4 mb-3 h-9 rounded-full bg-field flex-row items-center pl-3 gap-2">
      <Glyph path={glyphs.search} size={17} weight={2.2} color={token("muted-foreground")} />
      <Input class="flex-1 h-9 text-foreground text-[17px]" style={{ placeholderColor: token("faint") }} accessibilityLabel={zh.search} placeholder={zh.search}
        value={home.query()} onChange={({ value }) => home.query.set(value)} />
    </View>
    <If when={shown().length > 0} else={<Text class="text-muted-foreground text-[15px] px-8 py-2">{zh.empty}</Text>}>
      <Group>
        <Each of={shown()}>{(server, index) => {
          const detail = () => [server().protocol, usedProfiles().length > 1 ? sourceOf.get(server()) : ""].filter(Boolean).join(" · ");
          return <CardRow flat title={server().name} detail={detail()} divider={index() > 0}
            leading={<Flag code={server().region.code} size={22} ring={token("flag-ring")} />}
            chosen={route.selected(server(), 0)} chosenLabel={zh.inUse} onPress={() => { feel.select(); route.choose(server(), 0); }}
            trailing={<Latency value={server().latency} timeout={zh.timeout} measuring={pending(server()) ? zh.measuring : undefined} size={12} />} />;
        }}</Each>
      </Group>
    </If>
  </>;
}

export function NodeGroupPage(props: { home: HomeState; group: number; back: () => void; bottom: number }) {
  const home = props.home;
  const route = routes(home);
  const global = props.group === 9;
  const group = global ? 0 : props.group;
  const readOnly = props.group === 1;
  let leaving: ReturnType<typeof setTimeout> | undefined;
  cleanup(() => clearTimeout(leaving));
  const pick = (change: () => void) => () => {
    feel.select();
    change();
    clearTimeout(leaving);
    leaving = setTimeout(props.back, reduceMotion() ? 0 : 180);
  };
  const query = () => home.query().trim().toLowerCase();
  const filtered = () => home.region() !== -1 || !!query();
  const matches = (server: Node) => (home.region() === -1 || home.region() === server.region.index)
    && `${server.region.name}${server.name}${server.protocol}`.toLowerCase().includes(query());
  const Way = (way: { path: string; title: string; detail: string; chosen: boolean; choose: () => void; latency?: Node; divider?: boolean }) =>
    <CardRow flat title={way.title} detail={way.detail} divider={way.divider} chosen={way.chosen} chosenLabel={zh.inUse} onPress={pick(way.choose)}
      leading={<Glyph path={way.path} size={22} weight={1.5} color={token("accent-foreground")} />}
      trailing={way.latency ? <Latency value={way.latency.latency} timeout={zh.timeout} measuring={pending(way.latency) ? zh.measuring : undefined} size={12} /> : undefined} />;

  return <View class="flex-1" classList={{ "bg-background": Surface() !== "glass" }}>
    <CollapsingPage title={global ? "GLOBAL" : zh.groups[props.group]} back={props.back} bottom={props.bottom}>
      <View class="mx-4 h-9 rounded-full bg-field flex-row items-center pl-3 gap-2">
        <Glyph path={glyphs.search} size={17} weight={2.2} color={token("muted-foreground")} />
        <Input class="flex-1 h-9 text-foreground text-[17px]" style={{ placeholderColor: token("faint") }} accessibilityLabel={zh.search} placeholder={zh.search}
          value={home.query()} onChange={({ value }) => home.query.set(value)} />
      </View>
      <Scroll horizontal class="mt-2.5 mb-4 grow-0" contentClass="px-4 gap-1.5 flex-row">
        <Each of={[-1, ...ordered.map(region => region.index)]}>{index => {
          const on = () => home.region() === index();
          return <Button selected={on()} onPress={() => home.region.set(index())}
            accessibilityLabel={zh.filterBy(index() === -1 ? zh.all : regions[index()].name)}
            class={android ? "h-8 px-3 rounded-lg border flex-row items-center justify-center gap-1.5 active:opacity-75 transition-colors duration-150 motion-reduce:transition-none"
              : "h-8 px-3 rounded-full items-center justify-center active:opacity-75 transition-colors duration-150 motion-reduce:transition-none"}
            classList={android ? { "bg-chip-on border-chip-on": on(), "border-faint": !on() } : { "bg-chip-on": on(), "bg-field": !on() }}>
            <If when={android && on()}><Glyph path={glyphs.check} size={16} weight={2} color={token("foreground")} /></If>
            <Text class={android ? "text-foreground text-[14px] font-medium" : on() ? "text-accent-foreground text-[14px] font-semibold" : "text-foreground text-[14px] font-medium"}>
              {index() === -1 ? zh.all : regions[index()].name}
            </Text>
          </Button>;
        }}</Each>
      </Scroll>
      <If when={!filtered() && (global || props.group === 0)}>
        <Group class="mb-3">
          <If when={global} else={
            <Way path={glyphs.bolt} title={zh.groups[1]} detail={zh.lowest(nodes[0].name)} chosen={home.automatic()}
              choose={() => home.automatic.set(true)} latency={nodes[0]} />
          }>
            <Way path={glyphs.bolt} title={zh.groups[1]} detail={zh.lowest(nodes[0].name)} chosen={home.globalVia() === "auto"}
              choose={() => home.chooseGlobal("auto")} latency={nodes[0]} />
            <Way path={glyphs.branch} title={zh.groups[0]} detail={zh.groupCurrent(home.selections()[0].name)} chosen={home.globalVia() === "group"}
              choose={() => home.chooseGlobal("group")} latency={home.selections()[0]} divider />
            <Way path={glyphs.direct} title="DIRECT" detail={zh.modes.direct} chosen={home.globalVia() === "direct"}
              choose={() => home.chooseGlobal("direct")} divider />
          </If>
        </Group>
      </If>
      <Each of={ordered}>{region => {
        const rows = () => membersOf(group).filter(server => server.region === region() && matches(server));
        const chosen = () => home.chosenRegion(group) === region().index;
        return <If when={rows().length > 0}>
          <Group class="mb-3">
            <CardRow flat title={region().name} leading={<Flag code={region().code} size={22} ring={token("flag-ring")} />}
              detail={zh.count(rows().length)}
              chosen={chosen()} chosenLabel={zh.inUse} disabled={readOnly} onPress={pick(() => home.chooseRegion(region().index, group))}
              trailing={<Latency value={best(rows())} timeout={zh.timeout} measuring={rows().some(pending) ? zh.measuring : undefined} size={12} />} />
            <Each of={rows()}>{server => {
              const detail = () => [server().protocol, usedProfiles().length > 1 ? sourceOf.get(server()) : ""].filter(Boolean).join(" · ");
              return <CardRow flat title={server().name} detail={detail()} divider
                chosen={route.selected(server(), group)} chosenLabel={zh.inUse} disabled={readOnly} onPress={pick(() => route.choose(server(), group))}
                trailing={<Latency value={server().latency} timeout={zh.timeout} measuring={pending(server()) ? zh.measuring : undefined} size={12} />} />;
            }}</Each>
          </Group>
        </If>;
      }}</Each>
      <If when={!membersOf(group).some(matches)}>
        <Text class="text-muted-foreground text-[15px] px-8 py-2">{zh.empty}</Text>
      </If>
    </CollapsingPage>
  </View>;
}
