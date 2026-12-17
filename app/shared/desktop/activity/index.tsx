import { computed, keymap, signal, View, windowSize, type InputRef, type JSX } from "nsh";
import { Menu, type MenuItem } from "nsh/desktop";
import { Button, Empty, IconButton, Label, MenuButton, metrics, narrow, Notice, os, Page, Row, Section, Segmented, Select, Switcher, SwitchRow, ToolbarGroup } from "../../../ui/Desktop";
import { StateBar } from "../../../ui/DesktopBanner";
import { RateCard } from "../../../ui/DesktopChart";
import { Fact, Facts, Inspector } from "../../../ui/DesktopInspector";
import { LogView, type LogLine } from "../../../ui/DesktopLog";
import { SearchField } from "../../../ui/DesktopSearch";
import { Table, TableSkeleton, type TableColumn } from "../../../ui/DesktopTable";
import { confirmAction } from "../../../ui/Feedback";
import { levels, type Connection, type LogEntry } from "../../fixtures/activity";
import { activityLogging } from "../../state/activity";
import { planStore } from "../../state/plans";
import { common, language, say } from "../../strings/feedback";
import type { DesktopApp } from "../app";
import { createActivityState, hostOf, type ActivityState, type Protocol, type SortKey } from "./state";
import { words } from "./strings";

const view = signal<"connections" | "logs">("connections");

const rate = (kb: number) => kb >= 1000 ? `${(kb / 1000).toFixed(1)} MB/s` : kb > 0 ? `${kb} KB/s` : "0 B/s";
const size = (kb: number) => kb >= 1000000 ? `${(kb / 1000000).toFixed(1)} GB` : kb >= 1000 ? `${(kb / 1000).toFixed(1)} MB` : `${kb} KB`;
const pad2 = (value: number) => String(value).padStart(2, "0");
const clock = (seconds: number) => seconds >= 3600
  ? `${pad2(Math.floor(seconds / 3600))}:${pad2(Math.floor(seconds / 60) % 60)}:${pad2(seconds % 60)}` : `${pad2(Math.floor(seconds / 60))}:${pad2(seconds % 60)}`;
const tones: Record<LogEntry["level"], LogLine["tone"]> = { debug: "idle", info: "idle", warn: "warn", errorLevel: "bad" };

const inset = () => ({ paddingHorizontal: os === "windows" ? metrics.page : os === "linux" ? 18 : 20, paddingTop: os === "windows" ? 12 : 14, paddingBottom: 18, gap: 12 });

export function ActivityTab(props: { app: DesktopApp }) {
  return <If when={activityLogging()} else={<RecordingOff />}><Recording app={props.app} /></If>;
}

function RecordingOff() {
  return <Page title={words.title} id="activity-page" width="full" fixed>
    <View class="flex-1 items-center justify-center" style={inset()}>
      <View class="w-full items-stretch" style={{ maxWidth: 460 }}>
        <Empty icon="activity" title={words.offTitle} body={words.offBody} id="activity-off" />
        <Section list><SwitchRow id="activity-recording" title={words.recording} checked={activityLogging()} onChange={on => activityLogging.set(on)} /></Section>
      </View>
    </View>
  </Page>;
}

function Recording(props: { app: DesktopApp }) {
  const state = createActivityState();
  const nav = props.app.navs[2];
  return <>
    <If when={nav.top().id === "connection"} else={<Root app={props.app} state={state} />}>
      <ConnectionPage app={props.app} state={state} id={Number(nav.top().arg)} />
    </If>
    <Notice state={state.feedback} undo={say(common.undo)} dismiss={say(common.dismiss)} />
  </>;
}

function actions(app: DesktopApp, state: ActivityState) {
  const locked = () => planStore.readOnly(planStore.current());
  function addRule(row: Connection) {
    const host = hostOf(row);
    const rule = host.ip ? { type: "IP-CIDR", value: `${host.name}/${host.v6 ? 128 : 32}` } : { type: "DOMAIN-SUFFIX", value: host.name };
    app.go(1, "rule", JSON.stringify(rule));
  }
  const menu = (row: Connection): MenuItem[] => [
    { label: words.copyHost, onSelect: () => void state.copy(hostOf(row).name, words.copied) },
    { label: words.close, onSelect: () => void state.close(row) },
    { type: "separator" },
    { label: words.addRuleMenu, disabled: locked(), onSelect: () => addRule(row) },
  ];
  async function closeAll() {
    const count = state.connections().length;
    if (await confirmAction(language(), words.closeAllTitle, words.closeAllBody(count), words.closeAll)) await state.closeAll();
  }
  return { locked, addRule, menu, closeAll };
}

function Root(props: { app: DesktopApp; state: ActivityState }) {
  const state = props.state;
  const home = props.app.home;
  const act = actions(props.app, state);
  const connected = () => home.phase() === "on";
  const ready = () => state.phase() === "ready";
  const count = () => connected() && ready() ? state.connections().length : 0;
  let connectionSearch: InputRef | undefined;
  let logSearch: InputRef | undefined;
  keymap.bind("mod+f", () => (view() === "logs" ? logSearch : connectionSearch)?.focus());

  async function clearLog() {
    if (await confirmAction(language(), words.clearTitle, words.clearBody, words.clear)) state.clear();
  }
  const search = (width: number) => <SearchField label={words.search} clearLabel={words.clearSearch} placeholder={words.search} width={width}
    value={state.query()} onChange={state.query.set} ref={input => { connectionSearch = input; }} id="activity-search" />;
  const logFind = (width: number) => <SearchField label={words.searchLogs} clearLabel={words.clearSearch} placeholder={words.searchLogs} width={width}
    value={state.logQuery()} onChange={state.logQuery.set} ref={input => { logSearch = input; }} id="activity-log-search" />;
  const protocol = () => <Segmented label={words.network} value={state.protocol()} onChange={(value: Protocol) => state.protocol.set(value)}
    options={[{ value: "all", label: words.all }, { value: "TCP", label: "TCP" }, { value: "UDP", label: "UDP" }]} />;
  const policy = () => <MenuButton label={words.policy} icon="filter" caption={state.policy() ?? words.allPolicies} id="activity-policy" items={() => [
    { label: words.allPolicies, checked: state.policy() === null, onSelect: () => state.policy.set(null) },
    { type: "separator" },
    ...state.policies().map(name => ({ label: name, checked: state.policy() === name, onSelect: () => state.policy.set(name) })),
  ]} />;
  const closeAll = () => <Button label={words.closeAll} icon={os === "macos" ? undefined : "x"} id="activity-close-all"
    disabled={!state.connections().length} onPress={() => void act.closeAll()} />;
  const pause = () => <Button label={state.paused() ? words.resume : words.pause} icon={state.paused() ? "play" : "pause"} id="activity-pause"
    variant={state.paused() ? "primary" : "secondary"} onPress={state.togglePause} />;
  const clear = () => <Button label={words.clear} icon={os === "macos" ? undefined : "trash"} id="activity-clear"
    disabled={!state.entries().length} onPress={() => void clearLog()} />;
  const exportLog = () => <Button label={words.export} describe={words.exportLogs} icon={os === "macos" ? undefined : "upload"}
    id="activity-export" disabled={!state.logs().length} onPress={() => void state.exportLogs()} />;
  const level = () => <If when={os === "macos"} else={
    <View class="flex-row items-center gap-2">
      <Label tone="muted">{words.level}</Label>
      <Select label={words.levelFull} id="activity-level" width={os === "windows" ? 100 : undefined} value={state.level()} onChange={state.setLevel}
        options={levels.map(value => ({ value, label: words.levels[value] }))} />
    </View>
  }>
    <MenuButton label={words.levelFull} id="activity-level" caption={words.levelCaption(words.levels[state.level()])}
      items={() => levels.map(value => ({ label: words.levels[value], checked: state.level() === value, onSelect: () => state.setLevel(value) }))} />
  </If>;

  const toolbar = () => <If when={view() === "connections"} else={
    <If when={ready()}>
      <If when={os === "macos"}>{logFind(200)}{level()}<ToolbarGroup>{pause()}{clear()}{exportLog()}</ToolbarGroup></If>
      <If when={os === "linux"}><IconButton label={words.exportLogs} icon="upload" disabled={!state.logs().length} onPress={() => void state.exportLogs()} id="activity-export" /></If>
    </If>
  }>
    <If when={ready() && connected()}>
      <If when={os === "macos" && state.connections().length > 0}>{search(narrow() ? 150 : 220)}{protocol()}{policy()}</If>
      {closeAll()}
    </If>
  </If>;

  return <Page title={words.title} id="activity-page" width="full" fixed actions={toolbar()}
    switcher={<Switcher label={words.sections} value={view()} onChange={view.set}
      options={[{ value: "connections", label: count() ? words.connectionsCount(count()) : words.connections }, { value: "logs", label: words.logs }]} />}>
    <If when={state.phase() !== "error"} else={
      <View class="flex-1 items-center justify-center" style={inset()}>
        <Empty icon="alert" title={words.errorTitle} body={words.errorBody} id="activity-error"><Button label={words.retry} variant="primary" onPress={() => void state.load()} /></Empty>
      </View>
    }>
      <If when={ready()} else={
        <If when={state.slow()}><View class="flex-1" style={inset()}><TableSkeleton label={words.loading} /></View></If>
      }>
        <If when={view() === "connections"} else={
          <Logs state={state} search={logFind} level={level} pause={pause} clear={clear} exportLog={exportLog} />
        }>
          <If when={connected()} else={<Offline app={props.app} />}>
            <Connections app={props.app} state={state} act={act} search={search} protocol={protocol} policy={policy} />
          </If>
        </If>
      </If>
    </If>
  </Page>;
}

function Offline(props: { app: DesktopApp }) {
  const phase = () => props.app.home.phase();
  return <View class="flex-1 items-center justify-center" style={inset()}>
    <Empty icon="power" title={words.offlineTitle} body={words.offlineBody} id="activity-offline">
      <Button label={phase() === "connecting" ? words.connecting : words.connect} variant="primary" busy={phase() === "connecting" || phase() === "disconnecting"}
        onPress={props.app.home.activate} />
    </Empty>
  </View>;
}

function Connections(props: { app: DesktopApp; state: ActivityState; act: ReturnType<typeof actions>;
  search: (width: number) => JSX.Element; protocol: () => JSX.Element; policy: () => JSX.Element }) {
  const state = props.state;
  const nav = props.app.navs[2];
  const wide = () => windowSize().width >= (os === "windows" ? 1100 : 1000);
  const pane = () => wide() && !!state.detail();
  const latest = () => state.rates()[state.rates().length - 1] ?? { down: 0, up: 0 };
  const columns = computed<TableColumn<Connection>[]>(() => {
    const numbers: TableColumn<Connection>[] = [
      { key: "rate", title: words.rate, width: 84, align: "end", sortable: true, numeric: true, text: row => rate(row.rate) },
      { key: "volume", title: words.volume, width: 76, align: "end", sortable: true, numeric: true, muted: os !== "macos", text: row => size(row.volume) },
      { key: "duration", title: words.duration, width: 64, align: "end", sortable: true, numeric: true, muted: os !== "macos", text: row => clock(row.duration) },
    ];
    return os === "macos" ? [
      { key: "host", title: words.host, width: 150, grow: 3, sortable: true, text: row => row.host },
      { key: "rule", title: words.rule, width: 80, grow: 1, text: row => row.rule },
      { key: "route", title: words.route, width: 110, grow: 2, text: row => row.route },
      { key: "process", title: words.process, width: 80, grow: 1, hidden: pane(), text: row => row.process },
      { key: "protocol", title: words.network, width: 50, hidden: pane(), text: row => row.protocol },
      ...numbers,
    ] : [
      { key: "host", title: words.hostRule, width: 190, grow: 3, sortable: true, text: row => row.host, detail: row => `${row.rule} · ${row.protocol}` },
      { key: "route", title: words.route, width: 140, grow: 2, text: row => row.route },
      ...numbers,
    ];
  });
  const empty = () => <Empty icon="search" title={state.query().trim() ? words.noMatch(state.query().trim()) : words.noFiltered}
    body={state.query().trim() ? words.noMatchBody : undefined} id="activity-no-match">
    <Button variant="ghost" label={state.query().trim() ? words.clearSearch : words.clearFilters}
      onPress={() => { state.query.set(""); state.protocol.set("all"); state.policy.set(null); }} />
  </Empty>;
  const detail = () => <Detail app={props.app} state={state} act={props.act} row={state.detail()!} onClose={() => state.selected.set(null)} />;

  return <View class="flex-1 flex-row min-h-0">
    <View class="flex-1 min-w-0 min-h-0" style={inset()}>
      <If when={os !== "macos" && state.connections().length > 0}>
        <View class="flex-row items-center gap-2 flex-wrap">{props.search(narrow() ? 220 : 300)}{props.protocol()}{props.policy()}</View>
      </If>
      <RateCard id="activity-rates" title={words.rates} caption={words.lastSeconds} down={rate(Math.round(latest().down * 1000))} up={rate(Math.round(latest().up * 1000))}
        downLabel={words.down} upLabel={words.up} samples={state.rates()} />
      <If when={state.connections().length > 0} else={
        <View class="flex-1 items-center justify-center"><Empty icon="activity" title={words.noneTitle} body={words.noneBody} id="activity-none" /></View>
      }>
        <View class="flex-1 flex-row min-h-0 gap-3">
          <Table id="activity-table" label={words.table} columns={columns()} rows={state.shown()} rowKey={row => row.id}
            selected={state.selected()} onSelect={key => state.selected.set(key as number | null)}
            sort={state.sort()} onSort={key => state.sortBy(key as SortKey)}
            onActivate={(row, by) => { if (!wide() || (by === "key" && !pane())) nav.push("connection", String(row.id)); }}
            onContextMenu={(row, at) => void Menu.popup(props.act.menu(row), at)}
            action={{ icon: "x", label: row => words.closeOne(row.host), onPress: row => void state.close(row) }}
            empty={empty()} />
          <If when={pane() && os !== "linux"}>{detail()}</If>
        </View>
      </If>
    </View>
    <If when={pane() && os === "linux"}>{detail()}</If>
  </View>;
}

function ConnectionFacts(props: { row: Connection; host?: boolean; boxed?: boolean }) {
  const row = () => props.row;
  return <Facts boxed={props.boxed}>
    <If when={props.host}><Fact label={words.host} value={row().host} mono /></If>
    <Fact label={words.network} value={row().protocol} />
    <Fact label={words.source} value={row().source} mono />
    <Fact label={words.target} value={row().target} mono />
    <Fact label={words.process} value={row().process} />
    <Fact label={words.rule} value={row().rule} />
    <Fact label={words.route} value={row().route} />
    <Fact label={words.rate} value={rate(row().rate)} mono />
    <Fact label={words.down} value={size(row().volume)} mono />
    <Fact label={words.up} value={size(row().up)} mono />
    <Fact label={words.started} value={row().started} mono />
    <Fact label={words.duration} value={clock(row().duration)} mono />
  </Facts>;
}

function ConnectionActions(props: { row: Connection; act: ReturnType<typeof actions>; state: ActivityState }) {
  const ip = () => hostOf(props.row).ip;
  return <>
    <Button wide label={ip() ? words.addRuleIp : words.addRule} icon="plus" id="activity-add-rule" disabled={props.act.locked()} onPress={() => props.act.addRule(props.row)} />
    <Label size="small" tone="muted">{props.act.locked() ? words.addRuleLocked : words.addRuleNote}</Label>
    <Button wide label={words.close} icon={os === "macos" ? undefined : "x"} variant={os === "macos" ? "danger" : "secondary"} id="activity-close"
      onPress={() => void props.state.close(props.row)} />
  </>;
}

function Detail(props: { app: DesktopApp; state: ActivityState; act: ReturnType<typeof actions>; row: Connection; onClose: () => void }) {
  return <Inspector id="activity-detail" title={os === "macos" ? props.row.host : words.detail} subtitle={os === "linux" ? props.row.host : undefined}
    closeLabel={words.closeDetail} onClose={props.onClose}
    footer={<ConnectionActions row={props.row} act={props.act} state={props.state} />}>
    <ConnectionFacts row={props.row} host={os === "windows"} />
  </Inspector>;
}

function ConnectionPage(props: { app: DesktopApp; state: ActivityState; id: number }) {
  const nav = props.app.navs[2];
  const act = actions(props.app, props.state);
  const row = () => props.state.connections().find(item => item.id === props.id) ?? null;
  const back = () => nav.popTo(1);
  return <Page title={row()?.host ?? words.detail} parents={[{ label: words.title, onPress: back }]} id="activity-connection-page">
    <If when={row()} else={<Empty icon="activity" title={words.gone} body={words.goneBody}><Button label={words.back} onPress={back} /></Empty>}>
      <ConnectionFacts row={row()!} boxed />
      <Section list note={act.locked() ? words.addRuleLocked : words.addRuleNote}>
        <Row id="activity-add-rule" title={hostOf(row()!).ip ? words.addRuleIp : words.addRule} tone="accent" disabled={act.locked()} onPress={() => act.addRule(row()!)} />
      </Section>
      <Section list>
        <Row id="activity-close" title={words.close} tone="destructive" onPress={() => { const item = row(); back(); if (item) void props.state.close(item); }} />
      </Section>
    </If>
  </Page>;
}

function Logs(props: { state: ActivityState; search: (width: number) => JSX.Element; level: () => JSX.Element; pause: () => JSX.Element; clear: () => JSX.Element; exportLog: () => JSX.Element }) {
  const state = props.state;
  const lines = computed<LogLine[]>(() => state.logs().map(entry => ({ key: String(entry.id), time: entry.time, level: words.levels[entry.level], tone: tones[entry.level], message: entry.message })));
  const banner = () => <StateBar id="activity-paused" title={words.paused} body={words.pending(state.pending().length)} action={os === "linux" ? { label: words.resume, onPress: state.togglePause } : undefined} />;
  const copyLine = (line: LogLine, at: { x: number; y: number }) => void Menu.popup([
    { label: words.copyLine, onSelect: () => void state.copy(`${line.time} ${line.level} ${line.message}`, words.copiedLine) },
  ], at);
  const empty = () => <View class="flex-1 items-center justify-center py-12">
    <If when={state.entries().length > 0} else={<Empty icon="file" title={words.noLogs} body={words.noLogsBody} id="activity-no-logs" />}>
      <If when={state.logQuery().trim()} else={
        <Empty icon="filter" title={words.noLevel(words.levels[state.level()])} id="activity-no-level">
          <Button variant="ghost" label={words.lowerLevel} onPress={() => state.setLevel("debug")} />
        </Empty>
      }>
        <Empty icon="search" title={words.noLogMatch(state.logQuery().trim())} id="activity-no-log-match">
          <Button variant="ghost" label={words.clearSearch} onPress={() => state.logQuery.set("")} />
        </Empty>
      </If>
    </If>
  </View>;
  return <View class="flex-1 min-h-0">
    <If when={os === "linux" && state.paused()}>{banner()}</If>
    <View class="flex-1 min-h-0" style={inset()}>
      <If when={os !== "macos"}>
        <View class="flex-row items-center gap-2 flex-wrap">
          {props.level()}{props.search(narrow() ? 200 : 260)}
          <View class="flex-1" />
          {props.pause()}{props.clear()}<If when={os === "windows"}>{props.exportLog()}</If>
        </View>
      </If>
      <If when={os !== "linux" && state.paused()}>{banner()}</If>
      <LogView id="activity-log" label={words.log} lines={lines()} titles={{ time: words.time, level: words.severity, message: words.message }}
        empty={empty()} onContextMenu={copyLine} />
      <Label size="small" tone="muted">{words.redact}</Label>
    </View>
  </View>;
}
