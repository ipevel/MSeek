import { cleanup, effect, Scroll, signal, untracked, View } from "nsh";
import { Menu, type MenuItem } from "nsh/desktop";
import { Badge, Button, Label, MenuButton, Notice, Page, Row, Section, Select, Switcher, metrics, os } from "../../../ui/Desktop";
import { confirmAction } from "../../../ui/Feedback";
import { chosenProfile } from "../../home/profiles";
import type { Plan, Rule } from "../../state/plans";
import { common, language, say } from "../../strings/feedback";
import { fileLine } from "../../traffic";
import { zh } from "../../zh";
import type { DesktopApp } from "../app";
import { GateDialog, GroupDialog, NetworkDialog, PlanNameDialog, RuleDialog, WarpDialog } from "./dialogs";
import { GroupsView } from "./GroupsView";
import { isIPv4, isIPv6 } from "./match";
import { RulesView } from "./RulesView";
import { createRulesPage, type RulesPage } from "./state";
import { t } from "./strings";

export const ruleRoute = "rule";
export const networksRoute = "networks";

function prefillOf(arg: string | undefined): Partial<Rule> {
  let parsed: { type?: string; value?: string } = {};
  try { parsed = JSON.parse(arg ?? "{}") as typeof parsed; } catch { parsed = {}; }
  let value = (parsed.value ?? "").trim();
  const ip = isIPv4(value) || isIPv6(value);
  const kind = parsed.type && t.kinds[parsed.type] ? parsed.type : ip ? "IP-CIDR" : "DOMAIN-SUFFIX";
  if (kind === "IP-CIDR" && ip && !value.includes("/")) value = `${value}/${isIPv4(value) ? 32 : 128}`;
  return { kind, value };
}

export function RulesTab(props: { app: DesktopApp }) {
  const nav = props.app.navs[1];
  const page = createRulesPage();
  const store = page.store;
  effect(page.sync);
  cleanup(() => store.view(null));
  effect(() => {
    const top = nav.top();
    if (top.id !== ruleRoute) return;
    untracked(() => {
      page.show(store.readOnly(store.current()) ? "default" : store.current());
      page.setTab("rules");
      page.rule.set({ index: null, prefill: prefillOf(top.arg) });
    });
  });
  effect(() => { if (!page.rule() && untracked(() => nav.top().id === ruleRoute)) nav.pop(); });
  effect(() => {
    if (nav.top().id !== networksRoute) return;
    untracked(() => { page.setTab("groups"); nav.pop(); });
  });
  const wide = signal(true);
  const editable = () => !page.readOnly();
  return <Page id="rules-page" title={zh.tabs[1]} caption={t.caption(page.nameOf(store.current()))} width="full" fixed
    switcher={<Switcher label={zh.tabs[1]} value={page.tab()} onChange={page.setTab} options={[
      { value: "rules", label: t.rulesCount(store.plan().rules.length), icon: "routes" },
      { value: "groups", label: t.groupsCount(store.plan().groups.length), icon: "layers" },
    ]} />}
    actions={<If when={editable()}>
      <Button id="rules-add" variant="primary" icon="plus" label={page.tab() === "rules" ? t.addRule : t.addGroup}
        onPress={() => page.tab() === "rules" ? page.rule.set({ index: null }) : page.group.set({ name: null })} />
    </If>}
    footer={<Notice state={page.feedback} undo={say(common.undo)} dismiss={say(common.dismiss)} />}>
    <View class="flex-1 min-h-0 flex-row" onLayout={({ bounds }) => wide.set(bounds.size.width >= 900)}
      style={{ paddingHorizontal: os === "windows" ? metrics.page : 20, paddingTop: os === "windows" ? 8 : 16, gap: os === "windows" ? 24 : 20 }}>
      <If when={wide()}><PlanList page={page} /></If>
      <View class="flex-1 min-w-0" style={{ gap: os === "macos" ? 12 : 16 }}>
        <PlanHeader page={page} fold={!wide()} />
        <If when={page.tab() === "rules"}><RulesView page={page} /></If>
        <If when={page.tab() === "groups"}><GroupsView page={page} /></If>
      </View>
    </View>
    <RuleDialog page={page} />
    <GroupDialog page={page} />
    <PlanNameDialog page={page} />
    <NetworkDialog page={page} />
    <WarpDialog page={page} />
    <GateDialog page={page} />
  </Page>;
}

function plansOf(page: RulesPage) {
  const store = page.store;
  const row = (plan: Plan) => ({ id: plan.id, title: page.nameOf(plan.id), line: fileLine(store.updatedOf(plan), store.sizeOf(plan), t.file), readOnly: !!plan.readOnly });
  const plans = store.plans();
  return [...plans.filter(plan => plan.builtin), ...plans.filter(plan => plan.readOnly), ...plans.filter(plan => !plan.builtin && !plan.readOnly)].map(row);
}

function planItems(page: RulesPage, id: string): MenuItem[] {
  const store = page.store;
  const readOnly = store.readOnly(id);
  const builtin = store.plans().find(plan => plan.id === id)?.builtin ?? false;
  const shown = () => { if (page.shown() !== id) page.show(id); };
  return [
    { label: store.current() === id ? `${t.current} · ${page.nameOf(id)}` : t.useNamed(page.nameOf(id)), disabled: store.current() === id, onSelect: () => page.use(id) },
    { type: "separator" },
    { label: t.newPlan, onSelect: () => page.naming.set("new") },
    { label: t.duplicate, onSelect: () => { shown(); page.naming.set("duplicate"); } },
    { label: t.rename, disabled: readOnly || builtin, onSelect: () => { shown(); page.naming.set("rename"); } },
    { label: t.reset, disabled: !builtin || !store.modified(), onSelect: () => void resetPlan(page) },
    { type: "separator" },
    { label: store.templateCheck() === "checking" ? t.checking : t.checkTemplate, disabled: store.templateCheck() === "checking", onSelect: () => void store.checkTemplate() },
    { type: "separator" },
    { label: t.remove, disabled: readOnly || builtin, onSelect: () => void removePlan(page, id) },
  ];
}

async function resetPlan(page: RulesPage) {
  if (!await confirmAction(language(), t.resetTitle, t.resetNote, t.resetAction)) return;
  page.store.reset();
}

async function removePlan(page: RulesPage, id: string) {
  const store = page.store;
  const plan = store.plans().find(item => item.id === id);
  if (!plan || plan.builtin || plan.readOnly) return;
  const body = store.current() === id ? t.removeInUse(plan.rules.length) : t.removeIdle(plan.rules.length, page.nameOf(store.current()));
  if (!await confirmAction(language(), t.removeTitle(plan.name), body, t.removeAction)) return;
  store.view(id);
  store.removePlan();
  page.show(store.current());
  page.sync();
}

const templateNote = (page: RulesPage) => ({ idle: t.templateNote, checking: t.templateChecking, latest: t.templateLatest,
  updated: t.templateUpdated(page.store.templateDate()), failed: t.templateFailed })[page.store.templateCheck()];

function PlanList(props: { page: RulesPage }) {
  const page = props.page;
  const store = page.store;
  return <Scroll style={{ width: os === "windows" ? 300 : os === "linux" ? 304 : 280 }} class="shrink-0">
    <View style={{ gap: os === "windows" ? 12 : 14, paddingBottom: 24 }}>
      <Section id="plan-list" title={t.plans} note={templateNote(page)} list>
        <Each of={plansOf(page)} key={plan => plan.id}>{plan =>
          <Row id={`plan-${plan().id}`} title={plan().title} subtitle={plan().line} selected={page.shown() === plan().id}
            describe={[plan().title, plan().readOnly ? t.subscriptionTag : "", store.current() === plan().id ? t.current : "", plan().line].filter(Boolean).join("，")}
            onPress={() => page.show(plan().id)} onContextMenu={() => void Menu.popup(planItems(page, plan().id))}>
            <If when={plan().readOnly}><Badge label={t.subscriptionTag} tone="plain" /></If>
            <If when={store.current() === plan().id}><Badge label={t.current} tone="ok" /></If>
          </Row>
        }</Each>
      </Section>
      <View class="flex-row flex-wrap gap-2">
        <Button id="plan-new" icon="plus" label={t.newPlan} onPress={() => page.naming.set("new")} />
        <Button id="template-check" icon="refresh" label={store.templateCheck() === "checking" ? t.checking : t.checkTemplate} busy={store.templateCheck() === "checking"}
          onPress={() => void store.checkTemplate()} />
      </View>
      <SubscriptionNote />
    </View>
  </Scroll>;
}

function SubscriptionNote() {
  return <If when={!chosenProfile()}><Label size="small" tone="muted">{t.noSubscription}</Label></If>;
}

function PlanHeader(props: { page: RulesPage; fold: boolean }) {
  const page = props.page;
  const store = page.store;
  const id = () => page.shown();
  const plan = () => store.plans().find(item => item.id === id());
  const info = () => `${fileLine(store.updatedOf(plan()!), store.sizeOf(plan()!), t.file)} · ${t.planInfo(plan()!.rules.length, plan()!.groups.length)}`;
  return <View class="gap-1">
    <View class="flex-row items-center gap-2" style={{ minHeight: metrics.control }}>
      <If when={props.fold} else={<Label size={os === "windows" ? "heading" : "title"} weight="bold" lines={1} role="header">{page.nameOf(id())}</Label>}>
        <Label tone="muted">{t.plan}</Label>
        <Select id="plan-picker" label={t.plan} value={id()} onChange={page.show} width={160}
          options={plansOf(page).map(item => ({ value: item.id, label: item.readOnly ? t.tagged(item.title, t.subscriptionTag) : item.title }))} />
      </If>
      <If when={page.readOnly()}><Badge label={t.readOnly} tone="plain" /></If>
      <If when={store.current() === id()}><Badge label={t.current} tone="ok" /></If>
      <MenuButton iconOnly id="plan-menu" label={t.planMenu} items={() => planItems(page, id())} />
      <View class="flex-1" />
      <If when={store.current() !== id()}><Button id="plan-use" label={t.use} describe={t.useNamed(page.nameOf(id()))} onPress={() => page.use(id())} /></If>
    </View>
    <Label size="small" tone="muted" lines={2}>{info()}</Label>
    <If when={page.readOnly()}><Label size="small" tone="muted" lines={2}>{t.fromSource(page.nameOf(id()))}</Label></If>
    <If when={props.fold}><Label size="small" tone="muted">{templateNote(page)}</Label><SubscriptionNote /></If>
  </View>;
}
