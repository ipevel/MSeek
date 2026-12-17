import { platform, signal, View } from "nsh";
import { BarAction, Cell, type Choice, CollapsingPage, ConfirmSheet, FieldCell, glyphs, Group, Toggle } from "../../ui/Mobile";
import { groupName, ruleName } from "../fixtures/rules";
import { templateRules } from "../fixtures/template.generated";
import { outbounds, planStore, type Group as PlanGroup, type Rule } from "../state/plans";
import { bilingual } from "../strings/feedback";
import { networkStore } from "../state/networks";
import { targetLabel } from "./Networks";

const t = bilingual({
  zh: {
    rule: "规则", newRule: "新建规则", group: "策略组", newGroup: "新建策略组", done: "完成",
    condition: "条件", kind: "类型", content: "内容", set: "规则集", target: "去向", policy: "策略", noResolve: "不解析域名",
    noResolveNote: "IP 规则不为域名查询 DNS，按连接时的 IP 匹配。", matchNote: "以上规则都不匹配的流量走这里；这条固定在最后，只能改去向。",
    removeRule: "删除规则", removeGroup: "删除策略组", removeRuleTitle: "删除这条规则？", removeGroupTitle: (name: string) => `删除「${name}」？`,
    removeNote: "删除后无法撤销。", remove: "删除", cancel: "取消",
    order: "位置", position: (at: number, of: number) => `第 ${at} 条，共 ${of} 条`, top: "移到最前", up: "上移", down: "下移",
    name: "名称", groupKind: "类型", members: "成员", choose: "选择成员", allNodes: "包含所有节点", count: (n: number) => `${n} 项`,
    membersNote: "按顺序显示，第一项是默认选择。包含所有节点时，订阅里的节点排在这些成员之后。",
    inUse: (n: number) => `有 ${n} 条规则或策略组在用它，先改掉它们才能删除。`, nameTaken: "已有同名的策略组", nameEmpty: "请填写名称",
    kinds: { "RULE-SET": "规则集", "DOMAIN-SUFFIX": "域名后缀", DOMAIN: "完整域名", "DOMAIN-KEYWORD": "域名关键词", "IP-CIDR": "IP 段", GEOIP: "国家或地区 IP", "DST-PORT": "目标端口", "PROCESS-NAME": "进程名" } as Record<string, string>,
    groupKinds: { select: "手动选择", "url-test": "自动测速", fallback: "故障转移", "load-balance": "负载均衡" } as Record<string, string>,
    groupKindNotes: { select: "在节点页里手动选", "url-test": "定时测速，用延迟最低的", fallback: "按顺序用第一个可用的", "load-balance": "把连接分到多个成员" } as Record<string, string>,
  },
  en: {
    rule: "Rule", newRule: "New Rule", group: "Group", newGroup: "New Group", done: "Done",
    condition: "Condition", kind: "Type", content: "Value", set: "Rule Set", target: "Route", policy: "Policy", noResolve: "No DNS Lookup",
    noResolveNote: "IP rules match the connection's IP without looking the domain up.", matchNote: "Traffic no rule above matches goes here; this rule stays last and only its route can change.",
    removeRule: "Delete Rule", removeGroup: "Delete Group", removeRuleTitle: "Delete This Rule?", removeGroupTitle: (name: string) => `Delete “${name}”?`,
    removeNote: "This can't be undone.", remove: "Delete", cancel: "Cancel",
    order: "Position", position: (at: number, of: number) => `${at} of ${of}`, top: "Move to Top", up: "Move Up", down: "Move Down",
    name: "Name", groupKind: "Type", members: "Members", choose: "Choose Members", allNodes: "Include All Nodes", count: (n: number) => n === 1 ? "1 item" : `${n} items`,
    membersNote: "Shown in order; the first is the default. With all nodes included, the subscription's nodes follow these members.",
    inUse: (n: number) => `${n} rules or groups use it. Change them before deleting it.`, nameTaken: "A group has this name", nameEmpty: "Enter a name",
    kinds: { "RULE-SET": "Rule Set", "DOMAIN-SUFFIX": "Domain Suffix", DOMAIN: "Domain", "DOMAIN-KEYWORD": "Domain Keyword", "IP-CIDR": "IP Range", GEOIP: "Country IPs", "DST-PORT": "Destination Port", "PROCESS-NAME": "Process Name" } as Record<string, string>,
    groupKinds: { select: "Manual", "url-test": "Fastest", fallback: "Fallback", "load-balance": "Load Balance" } as Record<string, string>,
    groupKindNotes: { select: "Chosen by hand on the node page", "url-test": "Tested regularly; the lowest latency wins", fallback: "The first one that works, in order", "load-balance": "Spreads connections over the members" } as Record<string, string>,
  },
});

const placeholders: Record<string, string> = { "DOMAIN-SUFFIX": "example.com", DOMAIN: "www.example.com", "DOMAIN-KEYWORD": "example", "IP-CIDR": "10.0.0.0/8", GEOIP: "CN", "DST-PORT": "443", "PROCESS-NAME": "app" };
const kinds = () => Object.keys(t.kinds).filter(kind => kind !== "PROCESS-NAME" || !["ios", "android"].includes(platform.os));
const sets = [...new Set(templateRules.filter(rule => rule.kind === "RULE-SET").map(rule => rule.value))];
const resolvable = (rule: Rule) => rule.kind === "IP-CIDR" || rule.kind === "GEOIP" || (rule.kind === "RULE-SET" && rule.behavior === "ipcidr");

export interface EditorProps { back: () => void; bottom: number; choose: (request: Choice) => void }

export function RulePage(props: EditorProps & { index: number | null; prefill?: Partial<Rule> | null }) {
  const store = planStore;
  const existing = props.index === null ? null : store.plan().rules[props.index];
  const at = () => props.index;
  const draft = signal<Rule>(existing ? { ...existing } : props.prefill
    ? { kind: "DOMAIN-SUFFIX", value: "", target: store.plan().groups[0]?.name ?? "DIRECT", ...props.prefill }
    : { kind: "RULE-SET", value: sets[0], target: store.plan().groups[0]?.name ?? "DIRECT", behavior: "domain" });
  const match = () => draft().kind === "MATCH";
  const remove = signal(false);
  const targets = () => [...store.plan().groups.map(group => group.name), ...networkStore.targets(), ...outbounds];
  function save() {
    const index = at();
    if (index === null) store.addRule(draft(), !!props.prefill);
    else store.updateRule(index, draft());
    props.back();
  }
  const set = (patch: Partial<Rule>) => draft.update(rule => ({ ...rule, ...patch }));
  return <View class="flex-1 bg-background">
    <CollapsingPage title={existing ? t.rule : t.newRule} back={props.back} bottom={props.bottom} actions={<BarAction label={t.done} onPress={save} />}>
      <If when={!match()} else={<Group title={t.condition} note={t.matchNote}><Cell title={ruleName(draft())} /></Group>}>
        <Group title={t.condition} note={resolvable(draft()) ? t.noResolveNote : undefined}>
          <Cell title={t.kind} value={t.kinds[draft().kind] ?? draft().kind} chevron field onPress={() => props.choose({
            title: t.kind, value: () => draft().kind, options: kinds().map(id => ({ id, label: t.kinds[id] })),
            choose: id => set({ kind: id, value: id === "RULE-SET" ? sets[0] : "", behavior: id === "RULE-SET" ? "domain" : undefined, noResolve: undefined }),
          })} />
          <If when={draft().kind === "RULE-SET"} else={
            <FieldCell label={t.content} value={draft().value} placeholder={placeholders[draft().kind]} divider mono
              keyboardType={draft().kind === "DST-PORT" ? "number-pad" : "url"} onChange={value => set({ value: value.trim() })} />
          }>
            <Cell title={t.set} value={ruleName(draft())} chevron field divider onPress={() => props.choose({
              title: t.set, value: () => draft().value, options: sets.map(id => ({ id, label: ruleName({ kind: "RULE-SET", value: id, target: "" }) })),
              choose: id => set({ value: id, behavior: templateRules.find(rule => rule.value === id)?.behavior }),
            })} />
          </If>
          <If when={resolvable(draft())}>
            <Cell title={t.noResolve} divider trailing={<Toggle checked={!!draft().noResolve} label={t.noResolve} onChange={value => set({ noResolve: value || undefined })} />} />
          </If>
        </Group>
      </If>
      <Group title={t.target}>
        <Cell title={t.policy} value={targetLabel(draft().target)} chevron field onPress={() => props.choose({
          title: t.policy, value: () => draft().target, options: targets().map(id => ({ id, label: targetLabel(id) })),
          choose: id => set({ target: id }),
        })} />
      </Group>
      <If when={existing && !match()}>
        <Group><Cell title={t.removeRule} destructive onPress={() => remove.set(true)} /></Group>
      </If>
    </CollapsingPage>
    <ConfirmSheet open={remove()} title={t.removeRuleTitle} message={t.removeNote} icon={glyphs.trash} destructive
      confirm={t.remove} cancel={t.cancel} onClose={() => remove.set(false)}
      onConfirm={() => { remove.set(false); const index = at(); if (index !== null) store.removeRule(index); props.back(); }} />
  </View>;
}

export function GroupPage(props: EditorProps & { name: string | null }) {
  const store = planStore;
  const existing = props.name === null ? null : store.plan().groups.find(group => group.name === props.name) ?? null;
  const draft = signal<PlanGroup>(existing ? { ...existing, options: [...existing.options] } : { name: "", key: "", type: "select", options: [store.plan().groups[0]?.name ?? "DIRECT", "DIRECT"], nodes: true });
  const remove = signal(false);
  const uses = () => existing ? store.uses(existing.name) : 0;
  const problem = () => {
    const name = draft().name.trim();
    if (!name) return t.nameEmpty;
    if (name !== existing?.name && store.plan().groups.some(group => group.name === name)) return t.nameTaken;
    return "";
  };
  const candidates = () => [...store.plan().groups.map(group => group.name).filter(name => name !== existing?.name), ...outbounds];
  function save() {
    if (problem()) return;
    const group = { ...draft(), name: draft().name.trim(), key: existing?.key ?? draft().name.trim() };
    if (existing) store.updateGroup(existing.name, group);
    else store.addGroup(group);
    props.back();
  }
  const set = (patch: Partial<PlanGroup>) => draft.update(group => ({ ...group, ...patch }));
  return <View class="flex-1 bg-background">
    <CollapsingPage title={existing ? groupName(existing.name) : t.newGroup} back={props.back} bottom={props.bottom} actions={<BarAction label={t.done} onPress={save} dimmed={!!problem()} />}>
      <Group note={draft().name.trim() ? (problem() || undefined) : undefined}>
        <FieldCell label={t.name} value={draft().name} placeholder={t.newGroup} onChange={value => set({ name: value })} />
        <Cell title={t.groupKind} value={t.groupKinds[draft().type] ?? draft().type} chevron field divider onPress={() => props.choose({
          title: t.groupKind, value: () => draft().type, note: () => t.groupKindNotes[draft().type] ?? "",
          options: Object.keys(t.groupKinds).map(id => ({ id, label: t.groupKinds[id] })),
          choose: id => set({ type: id }),
        })} />
      </Group>
      <Group title={t.members} note={t.membersNote}>
        <Cell title={t.choose} value={t.count(draft().options.length)} chevron field onPress={() => props.choose({
          title: t.members, value: () => "", options: candidates().map(id => ({ id, label: groupName(id) })),
          selected: id => draft().options.includes(id),
          choose: id => set({ options: draft().options.includes(id) ? draft().options.filter(item => item !== id) : [...draft().options, id] }),
        })} />
        <Cell title={t.allNodes} divider trailing={<Toggle checked={draft().nodes} label={t.allNodes} onChange={value => set({ nodes: value })} />} />
      </Group>
      <If when={existing}>
        <Group note={uses() ? t.inUse(uses()) : undefined}>
          <Cell title={t.removeGroup} destructive disabled={uses() > 0} onPress={() => remove.set(true)} />
        </Group>
      </If>
    </CollapsingPage>
    <ConfirmSheet open={remove()} title={t.removeGroupTitle(existing ? groupName(existing.name) : "")} message={t.removeNote} icon={glyphs.trash} destructive
      confirm={t.remove} cancel={t.cancel} onClose={() => remove.set(false)}
      onConfirm={() => { remove.set(false); if (existing) store.removeGroup(existing.name); props.back(); }} />
  </View>;
}
