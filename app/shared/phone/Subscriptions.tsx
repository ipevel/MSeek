import { feel } from "../../ui/feel";
import { host, signal, Text, token, untracked, View, Clipboard } from "nsh";
import { Button, Input, ContextMenu } from "nsh/base";
import { Glyph } from "../../ui/Controls";
import { Flag, type FlagCode } from "../../ui/Flag";
import { BarAction, CardHead, cardLayout, Cell, Chip, type Choice, CollapsingPage, ConfirmSheet, FieldCell, SwipeRow, GlassButton, glyphs, Group, IconTile, PillButton, InfoButton, Latency, ListRow, Toggle, UpdateButton, UsageBar } from "../../ui/Mobile";
import { PaneSelection } from "../../ui/Material";
import { nodes, type Node } from "../fixtures/home";
import { activationError, combine, isUsed, nodesOf, profiles, setCombine, useProfile } from "../home/profiles";
import { protocols, unsupported } from "../protocols";
import { trafficLine, unlimited } from "../traffic";
import { accountStore } from "../state/account";
import type { JSX } from "nsh/types";
import { zh as home } from "../zh";
import type { Source } from "../fixtures/subscriptions";
import { GLOBAL, overrideStore } from "../state/overrides";
import { subscriptionStore } from "../state/subscriptions";
import { bilingual, common, say } from "../strings/feedback";
import { phoneSubscriptionStrings, subscriptionStrings } from "../strings/subscriptions";
import { ProviderAccounts, ProviderLogo } from "./Account";
import { ago, BusinessError, codeOf } from "../live";

const refusal = (failure: unknown, fallback: string) => failure instanceof BusinessError ? failure.message : fallback;

const words = bilingual(subscriptionStrings);
const t = bilingual(phoneSubscriptionStrings);
type Interval = keyof typeof t.intervals;

const cities: Record<string, FlagCode> = { 香港: "HK", 东京: "JP", 新加坡: "SG", 台北: "TW", 洛杉矶: "US" };
const flagOf = (label: string) => cities[Object.keys(cities).find(city => label.startsWith(city)) ?? ""] ?? null;

export function PhoneSubscriptions(props: {
  bottom: number; addProvider: () => void; openSource: (id: string) => void;
  openAdd: (prefill?: string) => void;
  openNodes: (prefill?: string) => void;
  openAddType: () => void;
  openProvider: (host: string) => void;
  inspect: (server: Node, subscription: string) => void;
  editSource?: (id: string) => void;
}) {
  const store = subscriptionStore;
  const rows = () => store.listSubscriptions();
  const name = (row: Source) => row.name || words.names[row.nameKey ?? 0];
  const openSource = props.openSource;
  const editSource = props.editSource;
  async function scan() {
    let value: string | null;
    try { value = await host.call("scanCode", null, { timeout: 0 }) as string | null; }
    catch { value = store.scan(false); }
    if (!value) return;
    if (/^https?:\/\//i.test(value)) props.openAdd(value); else props.openNodes(value);
  }

  const accounts = () => accountStore.listAccounts();
  const removing = signal<Source | null>(null);
  const updateAll = () => Promise.all([
    ...accountStore.listAccounts().map(account => accountStore.refresh(account.provider.host)),
    ...store.listSubscriptions().filter(row => row.kind === "link").map(row => store.update(row)),
  ]);
  const refreshing = signal("");
  async function refresh(host: string) {
    refreshing.set(host);
    try { await accountStore.refresh(host); } finally { refreshing.set(""); }
  }
  const open = signal<string[]>([]);
  const pane = PaneSelection();
  const opening = (title: string, go: () => void) => { pane?.choose(title); go(); };
  const toggle = (key: string) => open.update(list => list.includes(key) ? list.filter(item => item !== key) : [...list, key]);
  const providerRows = () => profiles().filter(item => item.key.startsWith("provider:"));
  const count = () => providerRows().length + rows().length;
  const inUse = (key: string) => isUsed(key);

  function Nodes(props: { key: string; count: number }) {
    return <Each of={nodesOf(props.key, props.count)}>{server =>
      <ListRow title={server().name} detail={server().edited ? `${server().protocol} · ${home.editedNode}` : server().protocol} inset={cardLayout.front + 5} divider right={cardLayout.right} compact onPress={server().editable === false ? undefined : () => inspect(server(), props.key)}
        leading={<Flag code={server().region.code} size={22} ring={token("flag-ring")} />}
        trailing={<View class="flex-row items-center gap-1">
          <Latency value={server().latency} timeout={home.timeout} size={12} />
          <If when={server().editable !== false}>
            <InfoButton label={`${server().name} ${home.details}`} onPress={() => inspect(server(), props.key)} />
          </If>
        </View>} />
    }</Each>;
  }
  const inspect = props.inspect;

  function Head(props: {
    keyName: string; title: string; stats: string; inUse: boolean; tags?: JSX.Element;
    updating: boolean; update: () => void; info?: () => void;
  }) {
    const index = () => profiles().findIndex(item => item.key === props.keyName);
    return <CardHead title={props.title} stats={props.stats} opened={open().includes(props.keyName)} toggle={() => toggle(props.keyName)}
      chosen={props.inUse} chosenLabel={t.inUse} choose={index() < 0 ? undefined : () => useProfile(props.keyName)} open={props.info} openLabel={t.details} tags={props.tags}
      trailing={<>
        <UpdateButton label={t.update} updating={props.updating} onPress={props.update} />
      </>} />;
  }

  function ProviderRow(props: { item: ReturnType<typeof profiles>[number]; first: boolean; openProvider: (host: string) => void }) {
    const key = () => props.item.key;
    const plan = () => accountStore.listAccounts().find(account => account.provider.host === props.item.host)?.subscriptions.find(sub => sub.id === props.item.plan);
    const refreshing = () => !!plan()?.updating;
    const stats = () => props.item.traffic ? trafficLine(props.item.traffic, t.traffic) : "";
    const update = () => props.item.host != null && props.item.plan != null ? accountStore.updatePlan(props.item.host, props.item.plan) : Promise.resolve();
    return <>
      <ContextMenu title={props.item.title} items={[
        { id: "update", label: t.update, icon: "arrow.triangle.2.circlepath" },
        { id: "details", label: home.details, icon: "info.circle" },
      ]} onSelect={({ id }) => id === "update" ? void update() : opening(props.item.title, () => props.openProvider(props.item.host ?? ""))}
        trigger={<Head keyName={key()} title={props.item.title} stats={stats()} inUse={inUse(key())} updating={refreshing()} update={() => void update()}
          info={() => props.openProvider(props.item.host ?? "")} />} />
      <If when={open().includes(key())}><Nodes key={key()} count={props.item.nodes ?? nodes.length} /></If>
    </>;
  }

  function Row(props: { row: Source; first: boolean }) {
    const row = () => props.row;
    const key = () => `source:${row().id}`;
    const host = () => row().url ? row().url!.split("/")[2] : row().filename ?? "";
    const stats = () => row().traffic ? trafficLine(row().traffic!, t.traffic)
      : [host(), row().inPool === false ? t.outside : ""].filter(Boolean).join(" · ");
    const items = () => [
      { id: "update", label: t.update, icon: "arrow.triangle.2.circlepath" },
      ...(row().url ? [{ id: "copy", label: t.copy, icon: "doc.on.doc" }] : []),
      ...(props.row.id !== "manual" && editSource ? [{ id: "edit", label: t.edit, icon: "pencil" }] : []),
      { id: "details", label: home.details, icon: "info.circle" },
      { id: "remove", label: t.remove, icon: "trash", destructive: true },
    ];
    function select(id: string) {
      if (id === "update") void store.update(row());
      else if (id === "copy") void Clipboard.writeText(row().url ?? "");
      else if (id === "edit") opening(name(row()), () => editSource?.(row().id));
      else if (id === "details") opening(name(row()), () => openSource(row().id));
      else if (id === "remove") removing.set(row());
    }
    return <>
      <ContextMenu title={name(row())} items={items()} onSelect={({ id }) => select(id)}
        trigger={<SwipeRow remove={() => removing.set(row())}><Head keyName={key()} title={name(row())} stats={stats()} inUse={inUse(key())} updating={row().state === "updating"}
          update={() => void store.update(row())} info={() => openSource(row().id)}
          tags={<>
            <If when={row().kind === "file"}><Chip label={t.fileTag} small /></If>
            <If when={row().state === "broken"}><Chip label={t.brokenTag} tone="bad" small /></If>
          </>} /></SwipeRow>} />
      <If when={open().includes(key())}><Nodes key={key()} count={row().nodes} /></If>
    </>;
  }

  return <View class="flex-1 bg-background">
    <CollapsingPage title={t.title} bottom={props.bottom} refresh={updateAll} actions={
      <View class="flex-row gap-2">
        <GlassButton label={t.scanLabel} round onPress={() => void scan()}>
          <Glyph path={glyphs.scan} size={21} weight={2.1} color={token("foreground")} />
        </GlassButton>
        <GlassButton label={t.add} round onPress={() => props.openAddType()}>
          <Glyph path={glyphs.plus} size={22} weight={2.2} color={token("foreground")} />
        </GlassButton>
      </View>
    }>
      <If when={activationError()}>
        <Text class="text-destructive text-[13px] px-8 pb-3" accessibilityLiveRegion="assertive">{activationError()}</Text>
      </If>
      <If when={count() > 1}>
        <Group class="mb-4">
          <Cell title={t.combine} tile={<IconTile path={glyphs.layers} tint={token("tile-indigo")} />} onPress={() => { feel.select(); setCombine(!combine()); }}
            trailing={<Toggle checked={combine()} label={t.combine} onChange={value => setCombine(value)} />} />
        </Group>
      </If>
      <Each of={accounts()} key={account => account.provider.host}>{account => {
        const plans = () => providerRows().filter(item => item.host === account().provider.host);
        return <View class="mb-4">
          <Group class="mb-3" title={account().provider.name}>
            <ContextMenu title={account().email} items={[
              { id: "update", label: t.update, icon: "arrow.triangle.2.circlepath" },
              { id: "details", label: home.details, icon: "person.crop.circle" },
            ]} onSelect={({ id }) => id === "update" ? void refresh(account().provider.host) : opening(account().email, () => props.openProvider(account().provider.host))}
              trigger={<CardHead title={account().email} stats={t.accountNote} opened={false} chosen={false} chosenLabel=""
                leading={<ProviderLogo provider={account().provider} size={22} round />}
                open={() => props.openProvider(account().provider.host)} openLabel={t.details}
                trailing={<UpdateButton label={t.update} updating={refreshing() === account().provider.host} onPress={() => void refresh(account().provider.host)} />} />} />
          </Group>
          <Each of={plans()} key={item => item.key}>{item => <Group class="mb-3"><ProviderRow item={item()} first openProvider={props.openProvider} /></Group>}</Each>
        </View>;
      }}</Each>
      <If when={!accounts().length}><ProviderAccounts add={props.addProvider} /></If>
      <If when={rows().length} else={
        <Group title={t.external}><Cell title={t.addTitle} accent onPress={() => props.openAddType()} /></Group>
      }>
        <View class="mb-4">
          <Each of={rows()} key={row => row.id}>{(row, index) =>
            <Group class="mb-3" title={index() === 0 ? t.external : undefined}><Row row={row()} first /></Group>
          }</Each>
        </View>
      </If>
      <If when={overrideStore.has(GLOBAL)}>
        <Group title={t.overrides} note={t.overridesPhone}>
          <Cell title={t.global} value={t.globalSet} tile={<IconTile path={glyphs.code} tint={token("tile-indigo")} />} />
        </Group>
      </If>
    </CollapsingPage>
    <ConfirmSheet open={!!removing()} icon={glyphs.trash} destructive confirm={t.deleteAction} cancel={t.cancel}
      title={removing() ? t.deleteTitle(name(removing()!)) : ""} message={removing() ? t.deleteNote(removing()!.nodes) : undefined}
      onClose={() => removing.set(null)} onConfirm={() => { const gone = removing(); removing.set(null); if (gone) void Promise.resolve(store.remove(gone.id)).catch(error => console.error(String(error))); }} />
  </View>;
}

export function SourcePage(props: { id: string; back: () => void; bottom: number; openEdit: () => void }) {
  const store = subscriptionStore;
  const row = () => store.listSubscriptions().find(item => item.id === props.id) ?? null;
  const title = () => row() ? row()!.name || words.names[row()!.nameKey ?? 0] : "";
  const removing = signal(false);
  const used = () => {
    const [value, total] = (row()?.usage ?? "").split("/").map(part => parseFloat(part));
    return total ? value / total * 100 : null;
  };
  const source = () => row()?.url ? row()!.url!.split("/")[2] : row()?.filename ?? "";
  const updated = () => !row() ? "" : row()!.state === "updating" ? words.updating : row()!.updatedAt ? ago(row()!.updatedAt!)
    : row()!.updated < 0 ? t.whenNow : t.when[row()!.updated] ?? "";
  return <View class="flex-1 bg-background">
    <CollapsingPage title={title()} back={props.back} bottom={props.bottom}>
      <If when={row()}>
        <Group note={[row()!.state === "broken" ? words.broken : row()!.state === "warning" ? words.warning : "",
          row()!.droppedEdits ? home.droppedEdits(row()!.droppedEdits!) : ""].filter(Boolean).join(say(["", " "])) || undefined}>
          <If when={row()!.usage}>
            <View class="px-4 py-3 gap-2">
              <If when={used() !== null}><UsageBar value={used()!} label={row()!.usage!} class="w-full" /></If>
              <Text class="text-muted-foreground text-[13px]">{t.usage(row()!.usage!, row()!.expires ?? unlimited)}</Text>
            </View>
          </If>
          <Cell title={t.nodesRow} value={words.nodes(row()!.nodes)} divider={!!row()!.usage} />
          <If when={source()}><Cell title={t.sourceRow} value={source()} divider /></If>
          <Cell title={t.updatedRow} value={updated()} divider />
        </Group>
        <Group note={[row()!.autoUpdate !== false && row()!.kind === "link" ? t.autoEvery(row()!.hours ?? 6) : "", t.poolNote].filter(Boolean).join(say(["", " "]))}>
          <Cell title={t.update} accent disabled={row()!.kind !== "link" || row()!.state === "updating"} onPress={() => void store.update(row()!)} />
          <Cell title={t.autoRow} divider trailing={<Toggle checked={row()!.autoUpdate !== false} label={t.autoRow} disabled={row()!.kind !== "link"}
            onChange={value => store.configure(row()!.id, { autoUpdate: value, inPool: row()!.inPool })} />} />
          <Cell title={t.pool} divider trailing={<Toggle checked={row()!.inPool !== false} label={t.pool}
            onChange={value => store.configure(row()!.id, { autoUpdate: row()!.autoUpdate, inPool: value })} />} />
        </Group>
        <Group>
          <Cell title={t.details} chevron onPress={props.openEdit} />
          <If when={overrideStore.has(row()!.id)}>
            <Cell title={t.overrideRow} value={t.globalSet} divider />
          </If>
          <If when={row()!.url}><Cell title={t.copy} accent divider onPress={() => void store.copy(row()!.url!)} /></If>
        </Group>
        <Group><Cell title={t.remove} destructive onPress={() => removing.set(true)} /></Group>
      </If>
    </CollapsingPage>
    <ConfirmSheet open={removing()} icon={glyphs.trash} destructive confirm={t.deleteAction} cancel={t.cancel}
      title={t.deleteTitle(title())} message={row() ? t.deleteNote(row()!.nodes) : undefined}
      onClose={() => removing.set(false)} onConfirm={() => { removing.set(false); void Promise.resolve(store.remove(props.id)).catch(error => console.error(String(error))); props.back(); }} />
  </View>;
}

function ErrorNote(props: { text: string }) {
  return <If when={!!props.text}><Text class="text-destructive text-[13px] mx-8 -mt-5 mb-6">{props.text}</Text></If>;
}

function LinkField(props: { value: string; onChange: (value: string) => void; paste: () => void }) {
  return <View class="min-h-[52px] flex-row items-center pl-4 pr-2.5 gap-2">
    <Input testID="link-url" class="flex-1 h-[52px] text-foreground text-[17px]" style={{ placeholderColor: token("faint") }} accessibilityLabel={words.url} placeholder="https://"
      keyboardType="url" autoCapitalize="none" value={props.value} onChange={({ value }) => props.onChange(value)} />
    <If when={!!props.value} else={<PillButton label={t.pasteShort} icon={glyphs.paste} onPress={props.paste} />}>
      <Button accessibilityLabel={t.clear} onPress={() => props.onChange("")} class="size-8 items-center justify-center active:opacity-60">
        <Glyph path={glyphs.close} size={14} weight={2.4} color={token("muted-foreground")} />
      </Button>
    </If>
  </View>;
}

export function AddPage(props: {
  prefill: string; back: () => void; bottom: number; choose: (request: Choice) => void; done?: () => void;
  addProvider: () => void; openNodes: () => void;
}) {
  const store = subscriptionStore;
  const url = signal(untracked(() => props.prefill));
  const name = signal("");
  const auto = signal(true);
  const pool = signal(true);
  const busy = signal(false);
  const error = signal("");
  const interval = signal<Interval>("6h");
  const intervals: Interval[] = ["1h", "6h", "12h", "24h"];
  const preview = () => store.previewLink(url().trim());
  async function confirm() {
    busy.set(true);
    error.set("");
    try {
      await store.importFromLink(url().trim(), name().trim(), auto(), pool(), parseInt(interval(), 10));
      (props.done ?? props.back)();
    } catch (failure) {
      const code = failure instanceof BusinessError ? codeOf(failure.cause) : (failure as Error).message;
      error.set(refusal(failure, code === "forbidden" || code === "http_forbidden" ? words.forbidden : words.invalid));
    } finally {
      busy.set(false);
    }
  }
  async function paste() {
    const value = (await store.paste())?.trim();
    if (value) url.set(value);
  }
  return <View class="flex-1 bg-background">
    <CollapsingPage title={t.linkPage} back={props.back} bottom={props.bottom} actions={
      <BarAction testID="import-link" label={t.importAction} onPress={() => void confirm()} disabled={!url().trim()} busy={busy()} />
    }>
      <Group title={t.linkHeader}>
        <LinkField value={url()} onChange={value => { url.set(value); error.set(""); }} paste={() => void paste()} />
        <If when={preview()}>
          <View class="min-h-11 flex-row items-center gap-2 px-4 py-2.5">
            <View class="absolute top-0 left-4 right-4 h-[0.5px] bg-separator" />
            <Glyph path={glyphs.check} size={16} weight={2.6} color={token("success")} />
            <Text class="text-success text-[15px] flex-1">{t.recognized(words.names[preview()!.nameKey], preview()!.nodes, preview()!.remaining, preview()!.expires)}</Text>
          </View>
        </If>
      </Group>
      <ErrorNote text={error()} />
      <Group title={t.info}>
        <FieldCell label={t.name} value={name()} placeholder={preview() ? words.names[preview()!.nameKey] : t.optionalShort} onChange={value => name.set(value)} />
        <Cell title={t.automatic} divider trailing={<Toggle checked={auto()} label={t.automatic} onChange={value => auto.set(value)} />} />
        <If when={auto()}>
          <Cell title={t.interval} value={t.intervals[interval()]} divider chevron onPress={() => props.choose({
            title: t.interval, value: () => interval(), options: intervals.map(id => ({ id, label: t.intervals[id] })),
            choose: id => interval.set(id as Interval),
          })} />
        </If>
        <Cell title={t.pool} divider trailing={<Toggle checked={pool()} label={t.pool} onChange={value => pool.set(value)} />} />
      </Group>
    </CollapsingPage>
  </View>;
}

export function AddTypePage(props: {
  back: () => void; bottom: number; addProvider: () => void; openLink: () => void; openNodes: () => void;
  newNode: (protocol: string) => void;
}) {
  const store = subscriptionStore;
  const error = signal("");
  async function importFile() {
    error.set("");
    try { await store.importFile(words.formats); props.back(); } catch (failure) { error.set(refusal(failure, words.unsupported)); }
  }
  return <View class="flex-1 bg-background">
    <CollapsingPage title={t.addTitle} back={props.back} bottom={props.bottom}>
      <Group>
        <Cell title={t.providerRow} chevron onPress={props.addProvider} tile={<IconTile path={glyphs.person} tint={token("tile-blue")} />} />
        <Cell title={t.linkPage} chevron divider onPress={props.openLink} tile={<IconTile path={glyphs.link} tint={token("tile-indigo")} />} />
        <Cell title={t.pasteNodes} chevron divider onPress={props.openNodes} tile={<IconTile path={glyphs.paste} tint={token("tile-green")} />} />
        <Cell title={t.file} divider onPress={() => void importFile()} tile={<IconTile path={glyphs.file} tint={token("tile-orange")} />} />
      </Group>
      <Group title={t.manualNode}>
        <Each of={protocols}>{(protocol, index) =>
          <Cell title={protocol().label} chevron={!unsupported(protocol().id)} divider={index() > 0} onPress={() => props.newNode(protocol().id)}
            disabled={unsupported(protocol().id)} note={unsupported(protocol().id) ? say(common.unsupported) : undefined} />
        }</Each>
      </Group>
      <ErrorNote text={error()} />
    </CollapsingPage>
  </View>;
}

export function NodesImportPage(props: { prefill: string; back: () => void; bottom: number; done: () => void }) {
  const store = subscriptionStore;
  const text = signal(untracked(() => props.prefill));
  const name = signal<string | null>(null);
  const busy = signal(false);
  const error = signal("");
  const found = () => store.inspectNodes(text());
  async function paste() {
    const value = await store.paste();
    if (value) text.set(value);
  }
  async function confirm() {
    busy.set(true);
    error.set("");
    try {
      await store.importText(text(), (name() ?? "").trim() || t.imported);
      props.done();
    } catch (failure) {
      error.set(refusal(failure, words.unsupported));
    } finally {
      busy.set(false);
    }
  }
  return <View class="flex-1 bg-background">
    <CollapsingPage title={t.textTitle} back={props.back} bottom={props.bottom} actions={
      <BarAction testID="import-nodes" label={t.importAction} onPress={() => void confirm()} disabled={found().length === 0} busy={busy()} />
    }>
      <Group title={t.lines}>
        <View>
          <Input multiline class="h-[148px] px-4 py-3 text-foreground text-[13px] font-mono" accessibilityLabel={t.lines}
            autoCapitalize="none" value={text()} onChange={({ value }) => { text.set(value); error.set(""); }} />
          <If when={!text()}>
            <View class="absolute right-2.5 bottom-2.5"><PillButton label={t.pasteShort} icon={glyphs.paste} onPress={() => void paste()} /></View>
          </If>
        </View>
      </Group>
      <ErrorNote text={error()} />
      <If when={found().length > 0}>
        <Group title={t.found(found().length)}>
          <Each of={found()}>{(label, index) => {
            const [title, protocol] = label().split(" · ");
            return <Cell title={title} note={protocol} divider={index() > 0}
              tile={<If when={flagOf(title)} else={<IconTile path={glyphs.link} />}><Flag code={flagOf(title)!} size={30} ring={token("flag-ring")} /></If>}
              trailing={<Glyph path={glyphs.check} size={16} weight={2.6} color={token("success")} />} />;
          }}</Each>
        </Group>
      </If>
      <Group note={t.staticNote}>
        <FieldCell label={t.saveAs} value={name() ?? t.imported} onChange={value => name.set(value)} />
      </Group>
    </CollapsingPage>
  </View>;
}

export function SourceEditPage(props: { id: string; back: () => void; bottom: number }) {
  const store = subscriptionStore;
  const row = untracked(() => store.listSubscriptions().find(item => item.id === props.id) ?? null);
  const name = signal(row ? row.name || untracked(() => words.names[row.nameKey ?? 0]) : "");
  const url = signal(row?.url ?? "");
  const error = signal("");
  async function save() {
    if (!row) return props.back();
    try {
      await store.edit(row.id, name().trim(), row.url === undefined ? undefined : url().trim());
      props.back();
    } catch (failure) {
      error.set(refusal(failure, (failure as Error).message === "required" ? words.required : words.invalid));
    }
  }
  return <View class="flex-1 bg-background">
    <CollapsingPage title={t.details} back={props.back} bottom={props.bottom} actions={
      <BarAction testID="save-source" label={t.done} onPress={save} />
    }>
      <Group note={row?.url ? words.hint : undefined}>
        <FieldCell label={t.name} value={name()} onChange={value => { name.set(value); error.set(""); }} />
        <If when={row?.url !== undefined}>
          <FieldCell label={t.address} value={url()} keyboardType="url" onChange={value => { url.set(value); error.set(""); }} divider />
        </If>
      </Group>
      <ErrorNote text={error()} />
    </CollapsingPage>
  </View>;
}
