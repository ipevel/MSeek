import { ContextMenu } from "nsh/base";
import { fileLine } from "../traffic";
import { cleanup, signal, Text, token, View } from "nsh";
import { Glyph } from "../../ui/Controls";
import { cardLayout, CardHead, Chip, SwipeRow, Cell, type Choice, CollapsingPage, ConfirmSheet, GlassButton, glyphs, Group, ListRow, ModeSwitch } from "../../ui/Mobile";
import { PaneSelection } from "../../ui/Material";
import { groupName, ruleDetail, ruleName } from "../fixtures/rules";
import { planStore } from "../state/plans";
import { zh } from "../zh";
import { GroupsSection, planTitle, readOnlyShown, routingText as t, ruleLine, RulesSection, type PlanNaming } from "./Rules";

export function RoutingTab(props: {
  bottom: number; namePlan: (mode: PlanNaming) => void; openPlan: (id: string) => void;
}) {
  const store = planStore;
  const open = signal<string[]>([]);
  const pane = PaneSelection();
  const toggle = (id: string) => open.update(list => list.includes(id) ? list.filter(item => item !== id) : [...list, id]);
  const removing = signal<{ id: string; title: string } | null>(null);
  function remove(id: string) {
    store.view(id);
    store.removePlan();
    store.view(null);
  }
  const cards = () => [...store.plans().filter(plan => !plan.readOnly), ...store.plans().filter(plan => plan.readOnly)].map(plan => ({
    id: plan.id, title: planTitle(plan), readOnly: !!plan.readOnly, stats: fileLine(store.updatedOf(plan), store.sizeOf(plan), t.file) }));
  const kept = (card: { id: string; readOnly: boolean }) => card.id === "default" || card.readOnly;
  return <View class="flex-1 bg-background">
    <CollapsingPage title={zh.tabs[1]} bottom={props.bottom} refresh={() => store.checkTemplate()} actions={
      <GlassButton label={t.newPlan} round onPress={() => props.namePlan("new")}>
        <Glyph path={glyphs.plus} size={22} weight={2.2} color={token("foreground")} />
      </GlassButton>
    }>
      <View class="mb-4">
        <Each of={cards()} key={card => card.id}>{(card, index) =>
          <Group class="mb-3" title={index() === 0 ? t.planGroup : undefined}>
            <ContextMenu title={card().title} items={[
              ...(store.current() === card().id ? [] : [{ id: "use", label: t.use, icon: "checkmark.circle" }]),
              { id: "edit", label: t.edit, icon: "pencil" },
              ...(kept(card()) ? [] : [{ id: "remove", label: t.remove, icon: "trash", destructive: true }]),
            ]} onSelect={({ id }) => id === "use" ? store.use(card().id) : id === "edit" ? (pane?.choose(card().title), props.openPlan(card().id)) : removing.set(card())}
              trigger={<SwipeRow remove={kept(card()) ? undefined : () => removing.set(card())}>
                <CardHead title={card().title} stats={card().stats} chosen={store.current() === card().id} chosenLabel={t.inUse}
                  opened={open().includes(card().id)} toggle={() => toggle(card().id)} choose={() => store.use(card().id)}
                  open={() => props.openPlan(card().id)} openLabel={t.edit}
                  tags={card().readOnly ? <Chip label={t.subscriptionTag} small /> : undefined} />
              </SwipeRow>} />
            <If when={open().includes(card().id)}>
              <If when={card().readOnly} else={
                <Each of={store.rulesOf(card().id)}>{rule =>
                  <ListRow title={ruleName(rule())} detail={ruleDetail(rule())} inset={cardLayout.text} right={cardLayout.right + 2} divider compact
                    trailing={<Text class="text-muted-foreground text-[13px] line-clamp-1 max-w-[40%]">{groupName(rule().target)}</Text>} />
                }</Each>
              }>
                <Each of={store.rulesOf(card().id).slice(0, readOnlyShown)}>{rule =>
                  <ListRow title={ruleLine(rule())} inset={cardLayout.text} right={cardLayout.right + 2} divider compact
                    trailing={<Text class="text-muted-foreground text-[13px] line-clamp-1 max-w-[40%]">{rule().target}</Text>} />
                }</Each>
              </If>
            </If>
          </Group>
        }</Each>
      </View>
    </CollapsingPage>
    <ConfirmSheet open={!!removing()} title={removing() ? t.removeTitle(removing()!.title) : ""} message={t.removeNote} icon={glyphs.trash} destructive
      confirm={t.remove} cancel={t.cancel} onClose={() => removing.set(null)}
      onConfirm={() => { const gone = removing(); removing.set(null); if (gone) remove(gone.id); }} />
  </View>;
}

export function PlanPage(props: {
  id: string; back: () => void; bottom: number; choose: (request: Choice) => void;
  openRule: (index: number | null) => void; openGroup: (name: string | null) => void; namePlan: (mode: PlanNaming) => void;
}) {
  const store = planStore;
  store.view(props.id);
  cleanup(() => store.view(null));
  const tab = signal<"rules" | "groups">("rules");
  const plan = () => store.plans().find(item => item.id === props.id);
  const readOnly = () => !!plan()?.readOnly;
  const title = () => planTitle(plan());
  const confirming = signal<"reset" | "remove" | null>(null);
  const check = () => store.templateCheck();
  return <View class="flex-1 bg-background">
    <CollapsingPage title={title()} back={props.back} bottom={props.bottom} actions={
      <If when={!readOnly()}>
        <GlassButton label={tab() === "rules" ? t.newRule : t.newGroup} round
          onPress={() => tab() === "rules" ? props.openRule(null) : props.openGroup(null)}>
          <Glyph path={glyphs.plus} size={22} weight={2.2} color={token("foreground")} />
        </GlassButton>
      </If>
    }>
      <If when={readOnly()}><Text class="text-muted-foreground text-[13px] mx-5 -mt-1 mb-4">{t.fromSource(title())}</Text></If>
      <View class="mx-4 mb-4"><ModeSwitch label={title()} value={tab()} disabled={false} choose={value => tab.set(value)}
        options={{ rules: t.rules, groups: t.groups }} /></View>
      <If when={tab() === "rules"}><RulesSection openRule={index => props.openRule(index)} /></If>
      <If when={tab() === "groups"}><GroupsSection openGroup={name => props.openGroup(name)} /></If>
      <Group note={plan()?.builtin ? ({ idle: t.templateNote, checking: t.templateChecking, latest: t.templateLatest,
        updated: t.templateUpdated(store.templateDate()), failed: t.templateFailed })[check()] : undefined}>
        <If when={plan()?.builtin}>
          <Cell title={check() === "checking" ? t.checking : t.checkTemplate} accent disabled={check() === "checking"} onPress={() => void store.checkTemplate()} />
        </If>
        <Cell title={t.duplicate} accent divider={!!plan()?.builtin} onPress={() => props.namePlan("duplicate")} />
        <If when={!plan()?.builtin && !readOnly()}><Cell title={t.rename} accent divider onPress={() => props.namePlan("rename")} /></If>
        <If when={plan()?.builtin && store.modified()}><Cell title={t.reset} accent divider onPress={() => confirming.set("reset")} /></If>
      </Group>
      <If when={!plan()?.builtin && !readOnly()}><Group><Cell title={t.remove} destructive onPress={() => confirming.set("remove")} /></Group></If>
    </CollapsingPage>
    <ConfirmSheet open={confirming() === "reset"} title={t.resetTitle} message={t.resetNote} icon={glyphs.refresh} destructive
      confirm={t.reset} cancel={t.cancel} onClose={() => confirming.set(null)} onConfirm={() => { confirming.set(null); store.reset(); }} />
    <ConfirmSheet open={confirming() === "remove"} title={t.removeTitle(title())} message={t.removeNote} icon={glyphs.trash} destructive
      confirm={t.remove} cancel={t.cancel} onClose={() => confirming.set(null)} onConfirm={() => { confirming.set(null); store.removePlan(); props.back(); }} />
  </View>;
}
