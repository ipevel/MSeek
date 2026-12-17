import { batch, computed, Scroll, signal, View } from "nsh";
import { Menu, type MenuItem } from "nsh/desktop";
import { Button, Empty, Icon, Label, MenuButton, Section, Select, os } from "../../../ui/Desktop";
import type { IconName } from "../../../ui/icons";
import { createReorder, createScroller, tableRow, TableRow } from "../../../ui/DesktopReorder";
import { Banner, BannerText } from "../../../ui/DesktopInputs";
import { SearchField } from "../../../ui/DesktopSearch";
import { ruleName } from "../../fixtures/rules";
import type { Rule } from "../../state/plans";
import { targetName } from "./dialogs";
import { readProbe, testRules } from "./match";
import type { RulesPage } from "./state";
import { t } from "./strings";

const kindIcons: Record<string, IconName> = { "RULE-SET": "layers", DOMAIN: "globe", "DOMAIN-SUFFIX": "globe", "DOMAIN-KEYWORD": "search",
  "IP-CIDR": "network", "IP-CIDR6": "network", GEOIP: "globe", "DST-PORT": "server", "PROCESS-NAME": "monitor", MATCH: "lock" };
const kindName = (rule: Rule) => rule.kind === "MATCH" ? t.fixed : t.kinds[rule.kind] ?? rule.kind;
export const ruleLine = (rule: Rule) => rule.kind === "MATCH" ? "MATCH" : `${rule.kind} ${rule.value}${rule.noResolve ? " · no-resolve" : ""}`;
const written = (rule: Rule) => rule.kind === "MATCH" ? "MATCH" : [rule.kind, rule.value, rule.noResolve ? "no-resolve" : ""].filter(Boolean).join(",");

export function RulesView(props: { page: RulesPage }) {
  const page = props.page;
  const store = page.store;
  const probeText = signal("");
  const query = signal("");
  const target = signal("*");
  const scroller = createScroller();
  const rules = () => store.plan().rules;
  const probe = computed(() => readProbe(probeText()));
  const hit = computed(() => probe() ? testRules(probe()!, rules()) : null);
  const nameOfRule = (rule: Rule) => page.readOnly() ? written(rule) : ruleName(rule);
  const nameOfTarget = (name: string) => page.readOnly() ? name : targetName(name);
  const filtered = () => !!query().trim() || target() !== "*";
  const shown = computed(() => {
    const words = query().trim().toLowerCase();
    return rules().map((rule, index) => ({ rule, index })).filter(({ rule }) => (target() === "*" || rule.target === target())
      && (!words || `${ruleName(rule)} ${rule.kind} ${rule.value} ${targetName(rule.target)} ${rule.target}`.toLowerCase().includes(words)));
  });
  const targets = () => [{ value: "*", label: t.allTargets }, ...[...new Set(rules().map(rule => rule.target))].map(id => ({ value: id, label: nameOfTarget(id) }))];
  const last = () => store.plan().rules.length - 1;
  const order = createReorder({ height: () => tableRow, count: () => last(), scroller, enabled: () => !filtered() && !page.readOnly(),
    move: (from, to) => store.moveRule(from, to) });
  const clearFilters = () => batch(() => { query.set(""); target.set("*"); });
  function reveal() {
    const index = hit();
    if (index === null) return;
    clearFilters();
    scroller.to(Math.max(0, index * tableRow - tableRow * 2));
  }
  function items(index: number): MenuItem[] {
    const rule = store.plan().rules[index];
    if (!rule) return [];
    if (rule.kind === "MATCH") return [{ label: t.edit, onSelect: () => page.rule.set({ index }) }];
    return [
      { label: t.edit, onSelect: () => page.rule.set({ index }) },
      { type: "separator" },
      { label: t.up, disabled: index === 0, onSelect: () => store.moveRule(index, index - 1) },
      { label: t.down, disabled: index >= last() - 1, onSelect: () => store.moveRule(index, index + 1) },
      { label: t.top, disabled: index === 0, onSelect: () => store.moveRule(index, 0) },
      { type: "separator" },
      { label: t.delete, onSelect: () => page.deleteRule(index) },
    ];
  }
  return <View class="flex-1 min-h-0" style={{ gap: os === "macos" ? 10 : 12 }}>
    <View class="flex-row items-center gap-2">
      <SearchField id="rule-tester" label={t.tester} icon="routes" mono value={probeText()} onChange={probeText.set} placeholder={t.testerPlaceholder} clearLabel={t.clear} />
      <SearchField id="rule-search" label={t.search} value={query()} onChange={query.set} placeholder={t.search} width={os === "macos" ? 180 : 200} clearLabel={t.clear} />
      <Select id="rule-target" label={t.target} value={target()} options={targets()} onChange={target.set} width={os === "macos" ? 130 : 150} />
    </View>
    <If when={probeText().trim()}>
      <If when={probe()} else={<Label size="small" tone="muted">{t.badProbe}</Label>}>
        <Banner id="rule-hit" tone="info" action={page.readOnly() ? undefined : { label: t.show, onPress: reveal }} onClose={() => probeText.set("")} close={t.clear}>
          <BannerText>{hit() === null ? "" : t.hit(probe()!.host, hit()! + 1, nameOfRule(rules()[hit()!]), nameOfTarget(rules()[hit()!].target))}</BannerText>
        </Banner>
      </If>
    </If>
    <Scroll ref={scroller.ref} onScroll={scroller.onScroll} class="flex-1">
      <View style={{ paddingBottom: 24 }}>
        <If when={shown().length} else={
          <Empty id="rules-empty" icon="search" title={t.noMatch} body={t.noMatchBody}><Button label={t.clearFilters} onPress={clearFilters} /></Empty>
        }>
          <If when={!page.readOnly()} else={
            <Section title={t.rules} actions={<Label size="small" tone="muted">{t.ownRules(rules().length)}</Label>} list>
              <Each of={shown()}>{item =>
                <TableRow label={`${written(item().rule)}，${item().rule.target}`} height={os === "linux" ? 44 : 38} hit={hit() === item().index}>
                  <Label mono class="flex-1" lines={1}>{written(item().rule)}</Label>
                  <View style={{ width: 150 }}><Label tone="muted" lines={1}>{item().rule.target}</Label></View>
                </TableRow>
              }</Each>
            </Section>
          }>
            <Section note={filtered() ? t.filtered : t.order} list id="rules-table">
              <Each of={shown()} key={item => item.rule}>{item => {
                const index = () => item().index;
                const rule = () => item().rule;
                const match = () => rule().kind === "MATCH";
                return <TableRow id={`rule-${index()}`} label={`${ruleName(rule())}，${targetName(rule().target)}`} onPress={() => page.rule.set({ index: index() })}
                  onContextMenu={e => void Menu.popup(items(index()), e.pagePosition)} hit={hit() === index()}
                  grip={match() || filtered() ? undefined : order.handle(index)} gripLabel={t.gripOf(ruleName(rule()))}
                  fixed={<Icon name={match() ? "lock" : "grip"} size={14} tone="muted" />}
                  lifted={order.lifted(index())} offset={order.offset(index())} animate={order.dragging()}
                  trailing={<If when={!match()} else={<View style={{ width: os === "macos" ? 28 : os === "windows" ? 32 : 34 }} />}>
                    <MenuButton iconOnly id={`rule-menu-${index()}`} label={t.more(ruleName(rule()))} items={() => items(index())} />
                  </If>}>
                  <If when={os !== "macos"}><Icon name={kindIcons[rule().kind] ?? "layers"} size={16} tone="muted" /></If>
                  <View class="flex-1 min-w-0" style={{ gap: 2 }}>
                    <View class="flex-row items-center gap-2 min-w-0">
                      <Label lines={1} weight={match() ? "medium" : "regular"}>{ruleName(rule())}</Label>
                      <If when={!ruleName(rule()).toLowerCase().startsWith(kindName(rule()).toLowerCase())}><Label size="small" tone="muted" lines={1}>{kindName(rule())}</Label></If>
                    </View>
                    <Label size="small" tone="muted" mono lines={1}>{match() ? t.lastNote : ruleLine(rule())}</Label>
                  </View>
                  <View style={{ width: os === "macos" ? 150 : 170 }}>
                    <If when={match()} else={<Label lines={1}>{targetName(rule().target)}</Label>}>
                      <Select id="match-policy" label={`${ruleName(rule())}，${t.policy}`} value={rule().target} width={os === "macos" ? 140 : 160}
                        options={[...store.plan().groups.map(group => group.name), "DIRECT", "REJECT"].map(id => ({ value: id, label: targetName(id) }))}
                        onChange={value => store.updateRule(index(), { ...rule(), target: value })} />
                    </If>
                  </View>
                </TableRow>;
              }}</Each>
            </Section>
          </If>
        </If>
      </View>
    </Scroll>
  </View>;
}
