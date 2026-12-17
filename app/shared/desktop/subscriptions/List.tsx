import { View, type JSX } from "nsh";
import { Menu, type MenuItem } from "nsh/desktop";
import type { ContextMenuEvent } from "nsh/types";
import { Badge, Button, Empty, IconButton, Label, MenuButton, os, Page, Row, Section, SwitchRow } from "../../../ui/Desktop";
import { Avatar, Disclosure, ItemRow, Meter, Spinner } from "../../../ui/DesktopItems";
import { Flag } from "../../../ui/Flag";
import type { AccountData, Entitlement } from "../../fixtures/account";
import type { Source } from "../../fixtures/subscriptions";
import { combine, nodesOf, profiles, setCombine } from "../../home/profiles";
import { protocols } from "../../protocols";
import { accountStore } from "../../state/account";
import { GLOBAL, overrideStore } from "../../state/overrides";
import { subscriptionStore } from "../../state/subscriptions";
import { accountStrings, phoneAccountStrings } from "../../strings/account";
import { bilingual } from "../../strings/feedback";
import { phoneSubscriptionStrings } from "../../strings/subscriptions";
import { trafficLine } from "../../traffic";
import { zh as home } from "../../zh";
import { nodeRoute, planKey, planName, sourceName, sourceOrigin, type SubscriptionsUi } from "./controller";
import { s } from "./strings";

const t = bilingual(phoneSubscriptionStrings);
const w = bilingual(accountStrings);
const pa = bilingual(phoneAccountStrings);

export const popup = (items: (MenuItem | false)[], event?: ContextMenuEvent) => void Menu.popup(items, event?.pagePosition);

export function addMenu(ui: SubscriptionsUi): MenuItem[] {
  const keys = os === "macos" ? { link: "mod+n", file: "mod+o", text: "mod+shift+v" } : { link: "ctrl+l", file: "ctrl+o", text: "ctrl+shift+v" };
  return [
    { label: s.addProvider, onSelect: () => ui.nav.push("signin") },
    { type: "separator" },
    { label: s.link, shortcut: keys.link, onSelect: () => void ui.openLink() },
    { label: s.file, shortcut: keys.file, onSelect: () => void ui.importFile() },
    { label: s.text, shortcut: keys.text, onSelect: () => ui.nodesDialog.set(true) },
    { type: "separator" },
    { label: s.node, submenu: protocols.map(protocol => ({ label: protocol.label, onSelect: () => ui.newNode(protocol.id) })) },
  ];
}

export function Latency(props: { value: number | null | undefined }) {
  const tone = () => props.value == null || props.value > 300 ? "destructive" : props.value >= 100 ? "warning" : "success";
  return <If when={props.value !== undefined}>
    <Label size="small" weight="medium" tone={tone()}>{props.value == null ? home.timeout : s.latency(props.value)}</Label>
  </If>;
}

export function NodeRows(props: { ui: SubscriptionsUi; subscription: string; count: number }) {
  return <Each of={nodesOf(props.subscription, props.count)}>{(node, index) =>
    <ItemRow nested lane strong={false} title={node().name} lines={[{ text: node().protocol }]} id={`node-${props.subscription}-${index()}`}
      badges={<If when={node().edited}><Badge label={home.editedNode} tone="info" /></If>}
      describe={s.join([node().name, node().edited ? home.editedNode : "", node().region.name, node().protocol, node().latency === undefined ? "" : node().latency === null ? home.timeout : s.latency(node().latency!)])}
      leading={<Flag code={node().region.code} size={18} />} trailing={<Latency value={node().latency} />} chevron={node().editable !== false}
      onPress={node().editable === false ? undefined : () => props.ui.nav.push("node", nodeRoute(props.subscription, node().name))} />
  }</Each>;
}

export function SubscriptionList(props: { ui: SubscriptionsUi; loading: boolean }) {
  const ui = props.ui;
  const accounts = () => accountStore.listAccounts();
  const rows = () => subscriptionStore.listSubscriptions();
  const plansOf = (account: AccountData) => account.subscriptions.filter(plan => ui.canUse(planKey(account, plan)));
  const count = () => accounts().reduce((sum, account) => sum + plansOf(account).length, 0) + rows().length;
  const empty = () => !accounts().length && !rows().length;
  const actions = () => <>
    <If when={!empty()}><If when={os === "windows"} else={
      <If when={ui.updating()} else={<IconButton id="update-all" label={s.updateAll} icon="refresh" onPress={() => void ui.updateAll()} />}>
        <Spinner label={s.updatingAll(ui.updating()!.done, ui.updating()!.total)} box={os === "linux" ? 34 : 28} />
      </If>
    }>
      <Button id="update-all" label={s.updateAll} caption={ui.updating() ? s.updatingAll(ui.updating()!.done, ui.updating()!.total) : s.updateAll}
        icon="refresh" busy={!!ui.updating()} onPress={() => void ui.updateAll()} />
    </If></If>
    <MenuButton id="add-menu" label={s.add} icon="plus" variant="primary" iconOnly={os === "linux"} items={() => addMenu(ui)} />
  </>;
  return <Page title={s.title} caption={props.loading || empty() ? undefined : s.count(count())} id="subscriptions-page" width="wide" actions={actions()}>
    <If when={!props.loading} else={
      <View class="flex-row items-center justify-center gap-2 py-16"><Spinner label={s.loading} /><Label tone="muted">{s.loading}</Label></View>
    }>
      <If when={!empty()} else={
        <Empty id="subscriptions-empty" icon="link" title={s.emptyTitle} body={s.emptyBody}>
          <Button id="empty-sign-in" label={s.signIn} variant="primary" onPress={() => ui.nav.push("signin")} />
          <Button id="empty-link" label={s.importLink} onPress={() => void ui.openLink()} />
        </Empty>
      }>
        <If when={count() > 1}>
          <Section>
            <SwitchRow id="combine" title={s.combine} subtitle={combine() ? s.combineOnNote : s.combineNote} icon="layers" checked={combine()} onChange={setCombine} />
          </Section>
        </If>
        <Each of={accounts()} key={account => account.provider.host}>{account =>
          <Section title={account().provider.name} list id={`provider-${account().provider.host}`}>
            <AccountRow ui={ui} account={account()} />
            <Each of={plansOf(account())} key={plan => plan.id}>{plan => <PlanRow ui={ui} account={account()} plan={plan()} />}</Each>
          </Section>
        }</Each>
        <If when={rows().length}>
          <Section title={s.imported} list id="imported">
            <Each of={rows()} key={row => row.id}>{row => <SourceRow ui={ui} row={row()} />}</Each>
          </Section>
        </If>
        <Section title={s.overrides}>
          <Row title={s.global} subtitle={s.overrideNote(overrideStore.has(GLOBAL))} icon="terminal">
            <Button id="edit-global" label={s.editShort} size={os === "macos" ? "small" : "medium"} describe={s.join([s.global, s.editShort])} onPress={ui.openGlobal} />
          </Row>
        </Section>
      </If>
    </If>
  </Page>;
}

function AccountRow(props: { ui: SubscriptionsUi; account: AccountData }) {
  const host = () => props.account.provider.host;
  const busy = () => props.ui.refreshing().includes(host());
  return <ItemRow id={`account-${host()}`} lane title={props.account.email} lines={[{ text: busy() ? s.refreshing : s.account }]} chevron
    describe={pa.pair(props.account.provider.name, props.account.email)}
    leading={<Avatar initial={props.account.provider.name.slice(0, 1)} icon={host() === "cloud.example" ? "cloud" : undefined} image={props.account.provider.logo} size={os === "macos" ? 20 : 28} />}
    onPress={() => props.ui.nav.push("provider", host())} onContextMenu={event => popup(props.ui.accountMenu(props.account), event)}
    trailing={<If when={busy()} else={<IconButton label={s.refresh(props.account.provider.name)} icon="refresh" onPress={() => void props.ui.refresh(host())} />}>
      <Spinner label={s.refreshing} box={os === "macos" ? 28 : os === "linux" ? 34 : 32} />
    </If>} />;
}

function SubscriptionRow(props: {
  ui: SubscriptionsUi; keyName: string; title: string; count: number; lines: { text: string; tone?: "warning" | "destructive" }[];
  badges?: JSX.Element; used?: number; updating: boolean; menu: () => (MenuItem | false)[]; onPress: () => void; id: string;
}) {
  const ui = props.ui;
  const open = () => ui.opened().includes(props.keyName);
  const inUse = () => ui.isUsed(props.keyName);
  return <>
    <ItemRow id={props.id} title={props.title} lines={props.lines} expanded={open()}
      describe={s.join([props.title, inUse() ? s.enabled : "", ...props.lines.map(line => line.text)])}
      badges={<><If when={inUse()}><Badge label={s.enabled} tone="ok" /></If>{props.badges}</>}
      meter={props.used !== undefined ? <Meter value={props.used} label={s.usage} /> : undefined}
      leading={<Disclosure id={`${props.id}-nodes`} label={open() ? s.collapse(props.title) : s.expand(props.title)} open={open()} onPress={() => ui.toggle(props.keyName)} />}
      onPress={props.onPress} onContextMenu={event => popup(props.menu(), event)}
      trailing={<>
        <If when={props.updating}><Spinner label={s.updating} box={os === "macos" ? 22 : 28} /></If>
        <IconButton id={`${props.id}-more`} label={s.more(props.title)} icon="more" size={os === "macos" ? 22 : undefined} onPress={() => popup(props.menu())} />
      </>} />
    <If when={open()}><NodeRows ui={ui} subscription={props.keyName} count={props.count} /></If>
  </>;
}

function PlanRow(props: { ui: SubscriptionsUi; account: AccountData; plan: Entitlement }) {
  const key = () => planKey(props.account, props.plan);
  const traffic = () => { const usage = profiles().find(item => item.key === key())?.traffic; return usage ? trafficLine(usage, t.traffic) : ""; };
  const high = () => props.plan.status === "high" || props.plan.status === "expiring";
  return <SubscriptionRow ui={props.ui} id={`plan-${props.account.provider.host}-${props.plan.id}`} keyName={key()} title={planName(props.plan)} count={props.plan.nodes}
    lines={[{ text: traffic() }]} used={props.plan.total ? props.plan.used / props.plan.total * 100 : undefined} updating={!!props.plan.updating}
    badges={<>
      <If when={high()}><Badge label={props.plan.status === "high" ? pa.high(Math.round(props.plan.used / props.plan.total * 100)) : w.expiring} tone="warn" /></If>
      <If when={overrideStore.has(key())}><Badge label={s.overridden} tone="plain" /></If>
    </>}
    menu={() => props.ui.planMenu(props.account, props.plan)} onPress={() => props.ui.usePlan(props.account, props.plan)} />;
}

function SourceRow(props: { ui: SubscriptionsUi; row: Source }) {
  const key = () => `source:${props.row.id}`;
  const usage = () => props.row.traffic?.total ? (props.row.traffic.download + props.row.traffic.upload) / props.row.traffic.total * 100 : undefined;
  const line = () => props.row.traffic ? trafficLine(props.row.traffic, t.traffic)
    : [sourceOrigin(props.row), props.row.inPool === false ? s.outside : ""].filter(Boolean).join(" · ");
  const lines = () => [
    { text: line() },
    ...(props.row.state === "warning" ? [{ text: s.updateFailed, tone: "warning" as const }] : []),
    ...(props.row.state === "broken" ? [{ text: s.unusable, tone: "destructive" as const }] : []),
  ];
  return <SubscriptionRow ui={props.ui} id={`source-${props.row.id}`} keyName={key()} title={sourceName(props.row)} count={props.row.nodes} lines={lines()}
    used={usage()} updating={props.row.state === "updating"}
    badges={<>
      <If when={props.row.kind === "file"}><Badge label={s.fileTag} /></If>
      <If when={props.row.state === "broken"}><Badge label={s.broken} tone="bad" /></If>
      <If when={overrideStore.has(props.row.id)}><Badge label={s.overridden} tone="plain" /></If>
    </>}
    menu={() => props.ui.sourceMenu(props.row)}
    onPress={() => props.ui.canUse(key()) ? props.ui.use(key()) : props.ui.nav.push("source", props.row.id)} />;
}
