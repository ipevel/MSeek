import { View } from "nsh";
import { ActionRow, Badge, Button, Icon, IconButton, Label, MenuButton, metrics, narrow, os, Page, Row, Section, SelectRow, SwitchRow, ToolbarGroup } from "../../../ui/Desktop";
import { Banner } from "../../../ui/DesktopInputs";
import { Avatar, ItemRow, Meter, Spinner } from "../../../ui/DesktopItems";
import type { AccountData, Entitlement } from "../../fixtures/account";
import { accountStore, usable } from "../../state/account";
import { accountStrings, phoneAccountStrings } from "../../strings/account";
import { bilingual } from "../../strings/feedback";
import { hourChoices, subscriptionStrings } from "../../strings/subscriptions";
import { ago } from "../../live";
import { planKey, planName, type SubscriptionsUi } from "./controller";
import { popup } from "./List";
import { s } from "./strings";

const w = bilingual(accountStrings);
const words = bilingual(subscriptionStrings);
const pa = bilingual(phoneAccountStrings);
type Tone = "ok" | "warn" | "bad" | "idle";
const tones: Record<Entitlement["status"], Tone> = { valid: "ok", high: "warn", expiring: "warn", expired: "bad", disabled: "bad", reauth: "warn" };
export const statusOf = (plan: Entitlement) => plan.status === "high" ? pa.high(Math.round(plan.used / plan.total * 100)) : (w as unknown as Record<string, string>)[plan.status] ?? w.valid;
export const toneOf = (plan: Entitlement) => tones[plan.status];
export const usageOf = (plan: Entitlement) => plan.total ? s.usageLine(plan.used, plan.total, plan.expires) : s.trial(plan.expires);

export function ProviderPage(props: { ui: SubscriptionsUi; host: string }) {
  const ui = props.ui;
  const account = () => accountStore.listAccounts().find(item => item.provider.host === props.host) ?? null;
  const busy = () => ui.refreshing().includes(props.host);
  const parents = () => [{ label: s.title, onPress: () => ui.nav.popTo(1) }];
  const actions = () => <If when={account()}><ToolbarGroup>
    <If when={busy()} else={<IconButton id="provider-refresh" label={w.refresh} icon="refresh" onPress={() => void ui.refresh(props.host)} />}>
      <Spinner label={s.refreshing} box={os === "macos" ? 28 : os === "linux" ? 34 : 32} />
    </If>
    <Button id="provider-profile" label={pa.profile} icon="external" onPress={() => void ui.openProfile(account()!)} />
    <MenuButton id="provider-more" label={s.more(account()!.provider.name)} icon="more" iconOnly items={() => ui.accountMenu(account()!).slice(1)} />
  </ToolbarGroup></If>;
  return <Page title={account()?.provider.name ?? ""} parents={parents()} id="provider-page" width="wide" actions={actions()}>
    <If when={account()} else={<Label tone="muted">{w.empty}</Label>}>
      <View class="flex-row items-center gap-3">
        <Avatar initial={account()!.provider.name.slice(0, 1)} icon={props.host === "cloud.example" ? "cloud" : undefined} image={account()!.provider.logo} size={os === "macos" ? 40 : 48} />
        <View class="flex-1 min-w-0 gap-0.5">
          <Label size="heading" weight="bold" role="header">{account()!.provider.name}</Label>
          <Label tone="muted" selectable>{busy() ? s.refreshing : `${props.host} · ${account()!.email}`}</Label>
        </View>
      </View>
      <View class={narrow() ? "gap-5" : "flex-row items-start gap-5"}>
        <View class="flex-1 min-w-0 gap-5"><Plans ui={ui} account={account()!} /></View>
        <View class="gap-5" style={{ width: narrow() ? undefined : os === "windows" ? 330 : 300 }}><Account ui={ui} account={account()!} /></View>
      </View>
    </If>
  </Page>;
}

function Updates(props: { account: AccountData; plan: Entitlement }) {
  const host = () => props.account.provider.host;
  const plan = () => props.plan;
  const update = () => void accountStore.updatePlan(host(), plan().id);
  const updated = () => plan().updating ? words.updating : plan().updatedAt ? ago(plan().updatedAt!) : "—";
  return <>
    <If when={plan().updateFailed && !plan().updating}>
      <Banner id="provider-update-failed" tone="warn" title={s.updateFailed} action={{ label: s.retry, onPress: update }} />
    </If>
    <Section id="provider-updates">
      <Row title={s.updatedAt} value={updated()}>
        <Button id="provider-update" label={s.update} icon="refresh" size={os === "macos" ? "small" : "medium"} busy={!!plan().updating}
          caption={plan().updating ? s.updating : s.update} describe={s.join([s.update, planName(plan())])} onPress={update} />
      </Row>
      <SwitchRow id="provider-auto" title={s.autoUpdate} icon="clock" checked={plan().autoUpdate !== false}
        onChange={on => accountStore.configurePlan(host(), plan().id, { autoUpdate: on })} />
      <If when={plan().autoUpdate !== false}>
        <SelectRow id="provider-interval" title={s.interval} nested value={String(plan().hours ?? 12)}
          options={hourChoices(plan().hours).map(hours => ({ value: String(hours), label: words.every(hours) }))}
          onChange={value => accountStore.configurePlan(host(), plan().id, { hours: Number(value) })} />
      </If>
    </Section>
  </>;
}

function Plans(props: { ui: SubscriptionsUi; account: AccountData }) {
  const ui = props.ui;
  const current = () => props.account.subscriptions.find(plan => ui.isUsed(planKey(props.account, plan)))
    ?? props.account.subscriptions.find(plan => plan.id === props.account.current) ?? null;
  return <>
    <If when={current()} else={
      <Section title={s.current}><Row title={props.account.subscriptions.length ? w.choose : s.emptyAccount} subtitle={props.account.subscriptions.length ? undefined : w.emptyHint} /></Section>
    }>
      <Section title={s.current} list id="provider-current">
        <Row title={planName(current()!)} subtitle={ui.isUsed(planKey(props.account, current()!)) ? s.inUse : undefined}>
          <Badge label={statusOf(current()!)} tone={toneOf(current()!)} />
        </Row>
        <Row title={w.usage} value={current()!.total ? `${current()!.used} / ${current()!.total} GB` : "—"} />
        <If when={current()!.total}>
          <View style={{ paddingHorizontal: metrics.inset, paddingBottom: metrics.inset }}><Meter value={current()!.used / current()!.total * 100} label={w.usage} /></View>
        </If>
        <Row title={w.reset} value={current()!.reset} />
        <Row title={w.expiry} value={current()!.expires} />
        <Row title={w.devices} value={`${props.account.online} / ${props.account.limit} ${w.online}`} />
      </Section>
      <Updates account={props.account} plan={current()!} />
    </If>
    <If when={props.account.subscriptions.length}>
      <Section title={s.plans(props.account.subscriptions.length)} list id="provider-plans">
        <Each of={props.account.subscriptions} key={plan => plan.id}>{plan => {
          const key = () => planKey(props.account, plan());
          const used = () => ui.isUsed(key());
          return <ItemRow id={`provider-plan-${plan().id}`} title={planName(plan())} lines={[{ text: usageOf(plan()) }]} disabled={!usable(plan())}
            badges={<Badge label={used() ? s.inUse : statusOf(plan())} tone={used() ? "ok" : toneOf(plan())} />}
            onContextMenu={usable(plan()) ? event => popup(ui.planMenu(props.account, plan(), true), event) : undefined}
            trailing={<If when={usable(plan()) && !used() && ui.canUse(key())}>
              <Button id={`use-plan-${plan().id}`} label={w.use} size={os === "macos" ? "small" : "medium"} describe={s.usePlan(planName(plan()))}
                onPress={() => ui.usePlan(props.account, plan())} />
            </If>} />;
        }}</Each>
      </Section>
    </If>
  </>;
}

function Account(props: { ui: SubscriptionsUi; account: AccountData }) {
  return <>
    <Section title={w.security}>
      <Row title={pa.profile} subtitle={s.profileNote} icon="globe" onPress={() => void props.ui.openProfile(props.account)} id="provider-site">
        <Icon name="external" size={14} tone="muted" />
      </Row>
    </Section>
    <Section>
      <ActionRow id="sign-out" title={s.signOutAction} subtitle={s.signOutNote} icon="logOut" label={s.signOut} variant="danger"
        onPress={() => void props.ui.signOut(props.account)} />
    </Section>
  </>;
}
