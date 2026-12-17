import { computed, signal, Text, token, untracked, View } from "nsh";
import type { JSX, TouchProps } from "nsh/types";
import { Button, Input } from "nsh/base";
import { Glyph } from "../../ui/Controls";
import { BarAction, Cell, type Choice, CollapsingPage, ConfirmSheet, createDragOrder, DragHandle, DragSlot, FieldCell, glyphs, Group, InfoButton, SwipeRow } from "../../ui/Mobile";
import { baseGroups, groupDefault, groupName, matchHost, ruleDetail, ruleName } from "../fixtures/rules";
import { blankSource, templateSource } from "../state/planSources";
import { planStore, type Group as PlanGroup, type Plan, type Rule } from "../state/plans";
import { bilingual } from "../strings/feedback";

const t = bilingual({
  zh: {
    title: "分流", routing: "分流", plan: "分流规则", planGroup: "分流方案", fromSubscription: "来自订阅", subscriptionTag: "订阅", file: { updated: "更新", size: "大小" }, inUse: "当前", use: "使用", plansHint: "点方案即改用它；点箭头展开它的规则，点 ⓘ 编辑。", mine: "我的方案", defaultPlan: "默认", rules: "规则", groups: "策略组",
    search: "搜索规则，或输入网址测试分流", hit: (host: string) => `${host} 会命中`, goes: (target: string) => `去往 ${target}`,
    order: "规则从上到下匹配，命中第一条就停止。按住前面的 ≡ 拖动可以调整顺序；点规则可以修改或删除。", grip: "拖动以调整顺序",
    builtin: (date: string) => `内置模板 ${date}`, checkTemplate: "检查模板更新", checking: "正在检查…", templateNote: "默认方案基于内置分流模板。", templateChecking: "正在检查分流模板的更新…", templateLatest: "分流模板已是最新。", templateUpdated: (date: string) => `分流模板已更新到 ${date}。`, templateFailed: "暂时无法检查，请稍后再试。", edited: "已修改", custom: (rules: number) => `${rules} 条规则`, readOnly: "只读",
    base: "基础", services: "服务", groupsNote: "每组默认用第一项；在首页的节点页里切换。",
    groupCount: (count: number) => `策略组 · ${count} 个`, ruleCount: (count: number) => `规则 · ${count} 条`, more: (count: number) => `还有 ${count} 条`,
    fromSource: (name: string) => `来自订阅「${name}」，随订阅更新。要修改，请复制一份。`, noGroups: "这份配置没有策略组",
    groupKinds: { select: "手动选择", "url-test": "自动测速", fallback: "故障转移", "load-balance": "负载均衡" } as Record<string, string>, allNodes: "所有节点",
    list: (items: string[]) => items.join("、"), memberList: (names: string[]) => names.length > 3 ? `${names.slice(0, 3).join("、")} 等 ${names.length} 项` : names.join("、"),
    add: "添加", newRule: "新建规则", newGroup: "新建策略组", newPlan: "新建方案…", duplicate: "复制方案…", rename: "重命名…",
    reset: "恢复默认", remove: "删除方案", edit: "编辑", up: "上移", down: "下移", top: "移到最前", removeRule: "删除",
    planName: "方案名称", save: "完成", namePlaceholder: "比如：工作、出差", newTitle: "新建方案", duplicateTitle: "复制方案", renameTitle: "重命名方案",
    basedOn: "基于", template: "内置分流模板", blank: "空白方案", resetTitle: "恢复默认方案？", resetNote: "默认方案会回到内置分流模板，你做的修改会丢失。",
    removeTitle: (name: string) => `删除「${name}」？`, removeNote: "删除后改用默认方案。", cancel: "取消", copyName: (name: string) => `${name} 副本`,
  },
  en: {
    title: "Rules", routing: "Rules", plan: "Routing Rules", planGroup: "Routing Plans", fromSubscription: "From the subscription", subscriptionTag: "Subscription", file: { updated: "Updated", size: "Size" }, inUse: "Current", use: "Use", plansHint: "Tap a plan to use it, its arrow to see its rules, ⓘ to edit it.", mine: "My Plans", defaultPlan: "Default", rules: "Rules", groups: "Groups",
    search: "Search rules, or enter a website to test", hit: (host: string) => `${host} matches`, goes: (target: string) => `Goes to ${target}`,
    order: "Rules match from the top; the first one that matches wins. Drag the ≡ in front to reorder; tap a rule to change or delete it.", grip: "Drag to reorder",
    builtin: (date: string) => `Built-in template ${date}`, checkTemplate: "Check for Template Update", checking: "Checking…", templateNote: "The default plan follows the built-in routing template.", templateChecking: "Checking for a newer routing template…", templateLatest: "The routing template is up to date.", templateUpdated: (date: string) => `The routing template was updated to ${date}.`, templateFailed: "Couldn’t check right now. Try again later.", edited: "Edited", custom: (rules: number) => `${rules} rules`, readOnly: "Read only",
    base: "Base", services: "Services", groupsNote: "Each group uses its first choice; switch it on the home screen's node page.",
    groupCount: (count: number) => `Groups · ${count}`, ruleCount: (count: number) => `Rules · ${count}`, more: (count: number) => `${count} more`,
    fromSource: (name: string) => `From the subscription “${name}”, updated with it. Copy it to make changes.`, noGroups: "This configuration has no policy groups",
    groupKinds: { select: "Manual", "url-test": "Fastest", fallback: "Fallback", "load-balance": "Load Balance" } as Record<string, string>, allNodes: "all nodes",
    list: (items: string[]) => items.join(", "), memberList: (names: string[]) => names.length > 3 ? `${names.slice(0, 3).join(", ")} and ${names.length - 3} more` : names.join(", "),
    add: "Add", newRule: "New Rule", newGroup: "New Group", newPlan: "New Plan…", duplicate: "Duplicate Plan…", rename: "Rename…",
    reset: "Restore Default", remove: "Delete Plan", edit: "Edit", up: "Move Up", down: "Move Down", top: "Move to Top", removeRule: "Delete",
    planName: "Plan Name", save: "Done", namePlaceholder: "For example, Work or Travel", newTitle: "New Plan", duplicateTitle: "Duplicate Plan", renameTitle: "Rename Plan",
    basedOn: "Based On", template: "Built-in routing template", blank: "Blank plan", resetTitle: "Restore the Default Plan?", resetNote: "The default plan goes back to the built-in routing template and your changes are lost.",
    removeTitle: (name: string) => `Delete “${name}”?`, removeNote: "The default plan is used instead.", cancel: "Cancel", copyName: (name: string) => `${name} Copy`,
  },
});

export const routingText = t;

export type PlanNaming = "new" | "duplicate" | "rename";

export const planTitle = (plan: Plan | undefined) => !plan ? "" : plan.builtin ? t.defaultPlan : plan.source?.name ?? plan.name;

export const ruleLine = (rule: Rule) => rule.kind === "MATCH" ? "MATCH" : [rule.kind, rule.value, rule.noResolve ? "no-resolve" : ""].filter(Boolean).join(",");

export const readOnlyShown = 200;

export function PlanRow(props: { choose: (request: Choice) => void; name: (mode: PlanNaming) => void; before?: JSX.Element; title?: string }) {
  const store = planStore;
  const name = props.name;
  const confirming = signal<"reset" | "remove" | null>(null);
  const editable = () => !store.readOnly();
  const planName = () => planTitle(store.plan());
  function chooseRouting() {
    props.choose({
      title: t.plan, value: () => store.current(),
      note: () => ({ idle: t.templateNote, checking: t.templateChecking, latest: t.templateLatest,
        updated: t.templateUpdated(store.templateDate()), failed: t.templateFailed })[store.templateCheck()],
      options: () => store.plans().map(plan => ({ id: plan.id, label: planTitle(plan),
        note: plan.builtin ? (store.modified() ? t.edited : t.builtin(store.templateDate()))
          : plan.readOnly ? `${t.subscriptionTag} · ${t.readOnly}` : t.custom(plan.rules.length) })),
      choose: id => store.use(id),
      actions: () => [
        { label: store.templateCheck() === "checking" ? t.checking : t.checkTemplate, onPress: () => void store.checkTemplate() },
        { label: t.newPlan, onPress: () => name("new") },
        { label: t.duplicate, onPress: () => name("duplicate") },
        ...(editable() && !store.plan().builtin ? [{ label: t.rename, onPress: () => name("rename") }] : []),
        ...(editable() && store.plan().builtin && store.modified() ? [{ label: t.reset, onPress: () => confirming.set("reset") }] : []),
        ...(editable() && !store.plan().builtin ? [{ label: t.remove, destructive: true, onPress: () => confirming.set("remove") }] : []),
      ],
    });
  }
  return <>
    <Group class="mb-4" title={props.title}>
      {props.before}
      <Cell title={t.plan} value={planName()} chevron divider={!!props.before} onPress={chooseRouting} />
    </Group>
    <ConfirmSheet open={confirming() === "reset"} title={t.resetTitle} message={t.resetNote} icon={glyphs.refresh} destructive
      confirm={t.reset} cancel={t.cancel} onClose={() => confirming.set(null)} onConfirm={() => { confirming.set(null); store.reset(); }} />
    <ConfirmSheet open={confirming() === "remove"} title={t.removeTitle(planName())} message={t.removeNote} icon={glyphs.trash} destructive
      confirm={t.remove} cancel={t.cancel} onClose={() => confirming.set(null)} onConfirm={() => { confirming.set(null); store.removePlan(); }} />
  </>;
}

export function RulesSection(props: { openRule: (index: number) => void }) {
  const store = planStore;
  const query = signal("");
  const rules = () => store.plan().rules;
  const host = computed(() => {
    const value = query().trim().toLowerCase().replace(/^[a-z]+:\/\//, "").split(/[/?#]/)[0].replace(/:\d+$/, "");
    return /^[a-z0-9-]+(\.[a-z0-9-]+)+$/.test(value) ? value : "";
  });
  const result = computed(() => host() ? matchHost(host(), rules()) : null);
  const shown = computed(() => rules().map((rule, index) => ({ rule, index })).filter(({ rule }) => !!host() ||
    `${ruleName(rule)}${rule.value}${groupName(rule.target)}`.toLowerCase().includes(query().trim().toLowerCase())));
  const draggable = () => !query().trim();
  const order = createDragOrder({ height: ruleHeight, count: () => rules().length - 1, move: (from, to) => store.moveRule(from, to) });
  const more = () => rules().length > readOnlyShown ? t.more(rules().length - readOnlyShown) : undefined;
  return <If when={!store.readOnly()} else={
    <Group title={t.ruleCount(rules().length)} note={more()}>
      <Each of={rules().slice(0, readOnlyShown)}>{(rule, index) =>
        <View class="flex-row items-center gap-3 px-4 min-h-11">
          <If when={index() > 0}><View class="absolute top-0 left-4 right-4 h-[0.5px] bg-separator" /></If>
          <Text class="flex-1 text-foreground text-[15px] font-mono line-clamp-1">{ruleLine(rule())}</Text>
          <Text class="text-muted-foreground text-[15px] line-clamp-1 max-w-[40%]">{rule().target}</Text>
        </View>
      }</Each>
    </Group>
  }>
    <View class="mx-4 mb-5 h-9 rounded-full bg-field flex-row items-center pl-3 gap-2">
      <Glyph path={glyphs.search} size={17} weight={2.2} color={token("muted-foreground")} />
      <Input class="flex-1 h-9 text-foreground text-[17px]" style={{ placeholderColor: token("faint") }} accessibilityLabel={t.search} placeholder={t.search}
        keyboardType="url" autoCapitalize="none" value={query()} onChange={({ value }) => query.set(value)} />
    </View>
    <If when={result()}>
      <Group title={t.hit(host())}>
        <Cell title={ruleName(result()!)} value={t.goes(groupName(result()!.target))} chevron onPress={() => props.openRule(rules().indexOf(result()!))} />
      </Group>
    </If>
    <Group title={t.ruleCount(rules().length)} note={t.order}>
      <Each of={shown()}>{(item, index) => <RuleRow rule={item().rule} first={index() === 0} hit={result() === item().rule}
        onPress={() => props.openRule(item().index)}
        remove={item().index < rules().length - 1 ? () => store.removeRule(item().index) : undefined}
        drag={draggable() && item().index < rules().length - 1 ? order.handle(item().index) : undefined}
        lifted={order.lifted(item().index)} offset={order.offset(item().index)} />}</Each>
    </Group>
  </If>;
}

export function GroupsSection(props: { openGroup: (name: string) => void }) {
  const store = planStore;
  const base = () => store.plan().groups.filter(group => baseGroups.includes(group.key));
  const services = () => store.plan().groups.filter(group => !baseGroups.includes(group.key));
  const within = (list: () => { name: string }[]) => createDragOrder({ height: groupHeight, count: () => list().length,
    move: (from, to) => store.moveGroup(list()[from].name, list()[to].name) });
  const baseOrder = within(base);
  const serviceOrder = within(services);
  const groups = () => store.plan().groups;
  return <If when={!store.readOnly()} else={
    <If when={groups().length > 0} else={<Group title={t.groupCount(0)}><Cell title={t.noGroups} /></Group>}>
      <Group title={t.groupCount(groups().length)}>
        <Each of={groups()}>{(group, index) => <Cell title={group().name} value={groupLine(group())} divider={index() > 0} />}</Each>
      </Group>
    </If>
  }>
    <Group title={t.base}>
      <Each of={base()}>{(group, index) => <GroupRow title={groupName(group().name)} value={groupDefault(group())} first={index() === 0}
        onPress={() => props.openGroup(group().name)} drag={baseOrder.handle(index())} lifted={baseOrder.lifted(index())} offset={baseOrder.offset(index())} />}</Each>
    </Group>
    <Group title={t.services} note={t.groupsNote}>
      <Each of={services()}>{(group, index) => <GroupRow title={groupName(group().name)} value={groupDefault(group())} first={index() === 0}
        onPress={() => props.openGroup(group().name)} drag={serviceOrder.handle(index())} lifted={serviceOrder.lifted(index())} offset={serviceOrder.offset(index())}
        remove={store.uses(group().name) === 0 ? () => store.removeGroup(group().name) : undefined} />}</Each>
    </Group>
  </If>;
}

function groupLine(group: PlanGroup) {
  const members = [...(group.options.length ? [t.memberList(group.options)] : []), ...(group.nodes ? [t.allNodes] : [])];
  return [t.groupKinds[group.type] ?? group.type, t.list(members)].filter(Boolean).join(" · ");
}

const ruleHeight = 52;

function RuleRow(props: {
  rule: Rule; first: boolean; hit: boolean; onPress: () => void;
  drag?: TouchProps;
  lifted?: boolean; offset?: number; remove?: () => void;
}) {
  return <DragSlot height={ruleHeight} offset={props.offset ?? 0} lifted={!!props.lifted}>
    <If when={!props.first && !props.lifted}><View class="absolute top-0 left-4 right-4 h-[0.5px] bg-separator" /></If>
    <SwipeRow remove={props.remove} class="flex-1" row>
    <DragHandle handlers={props.drag} label={t.grip} />
    <Button accessibilityLabel={`${ruleName(props.rule)}，${groupName(props.rule.target)}`} onPress={props.onPress}
      class="flex-1 flex-row items-center gap-3 pl-1 pr-2 active:bg-foreground/5" classList={{ "bg-chip-on": props.hit }}>
      <View class="flex-1 gap-0.5">
        <Text maxFontSizeMultiplier={1.3} class="text-foreground text-[15px] line-clamp-1">{ruleName(props.rule)}</Text>
        <Text maxFontSizeMultiplier={1.3} class="text-muted-foreground text-[11px] line-clamp-1">{ruleDetail(props.rule)}</Text>
      </View>
      <Text maxFontSizeMultiplier={1.3} class="text-muted-foreground text-[15px] line-clamp-1 shrink-0 max-w-[40%]">{groupName(props.rule.target)}</Text>
      <InfoButton label={`${ruleName(props.rule)} ${t.edit}`} onPress={props.onPress} />
    </Button>
    </SwipeRow>
  </DragSlot>;
}

const groupHeight = 44;
function GroupRow(props: { title: string; value: string; first: boolean; onPress: () => void; drag?: TouchProps; lifted: boolean; offset: number;
  remove?: () => void }) {
  return <DragSlot height={groupHeight} offset={props.offset} lifted={props.lifted}>
    <If when={!props.first && !props.lifted}><View class="absolute top-0 left-4 right-4 h-[0.5px] bg-separator" /></If>
    <SwipeRow remove={props.remove} class="flex-1" row>
    <DragHandle handlers={props.drag} label={t.grip} />
    <Button accessibilityLabel={`${props.title}，${props.value}`} onPress={props.onPress}
      class="flex-1 flex-row items-center gap-3 pl-1 pr-2 active:bg-foreground/5">
      <Text maxFontSizeMultiplier={1.3} class="flex-1 text-foreground text-[15px] line-clamp-1">{props.title}</Text>
      <Text maxFontSizeMultiplier={1.3} class="text-muted-foreground text-[15px] line-clamp-1 shrink max-w-[50%]">{props.value}</Text>
      <InfoButton label={`${props.title} ${t.edit}`} onPress={props.onPress} />
    </Button>
    </SwipeRow>
  </DragSlot>;
}

export function PlanNamePage(props: { mode: PlanNaming; back: () => void; bottom: number; choose: (request: Choice) => void }) {
  const store = planStore;
  const mode = props.mode;
  const titleOf = (from: string) => from === templateSource ? t.template : from === blankSource ? t.blank
    : planTitle(store.plans().find(plan => plan.id === from));
  const suggested = (from: string) => from === templateSource || from === blankSource ? "" : t.copyName(titleOf(from));
  const from = signal(untracked(() => mode === "duplicate" ? store.plan().id : templateSource));
  const name = signal(untracked(() => mode === "rename" ? store.plan().name : suggested(from())));
  let typed = false;
  function chooseSource() {
    props.choose({ title: t.basedOn, value: () => from(),
      options: [{ id: templateSource, label: t.template },
        ...store.plans().map(plan => ({ id: plan.id, label: planTitle(plan), detail: plan.readOnly ? t.subscriptionTag : undefined })),
        { id: blankSource, label: t.blank }],
      choose: id => { from.set(id); if (!typed) name.set(suggested(id)); } });
  }
  function save() {
    const value = name().trim();
    if (!value) return;
    if (mode === "rename") store.rename(value);
    else store.newPlan(value, from());
    props.back();
  }
  return <View class="flex-1 bg-background">
    <CollapsingPage title={mode === "duplicate" ? t.duplicateTitle : mode === "rename" ? t.renameTitle : t.newTitle} back={props.back} bottom={props.bottom}
      actions={<BarAction testID="save-plan" label={t.save} onPress={save} disabled={!name().trim()} />}>
      <Group>
        <FieldCell label={t.planName} value={name()} placeholder={t.namePlaceholder} onChange={value => { typed = true; name.set(value); }} />
        <If when={mode !== "rename"}>
          <Cell title={t.basedOn} value={titleOf(from())} chevron field divider onPress={chooseSource} />
        </If>
      </Group>
    </CollapsingPage>
  </View>;
}
