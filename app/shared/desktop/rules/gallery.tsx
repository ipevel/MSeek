import { signal, View } from "nsh";
import { Icon, Label, MenuButton, Section } from "../../../ui/Desktop";
import { Banner, BannerText, Checkbox, CheckList } from "../../../ui/DesktopInputs";
import { SearchField } from "../../../ui/DesktopSearch";
import { createReorder, tableRow, TableRow } from "../../../ui/DesktopReorder";

export function RulesControls() {
  const checked = signal(true);
  const search = signal("");
  const chosen = signal(["b"]);
  const rows = signal(["First", "Second", "Third"]);
  const order = createReorder({ height: () => tableRow, count: () => rows().length, move: (from, to) => rows.update(list => {
    const next = [...list];
    const [moved] = next.splice(from, 1);
    next.splice(to, 0, moved);
    return next;
  }) });
  return <>
    <Section title="Check boxes, search fields, banners">
      <View class="gap-3 p-3">
        <View class="flex-row gap-6">
          <Checkbox label="Checked" checked={checked()} onChange={checked.set} />
          <Checkbox label="With a note" note="Says what it changes" checked={!checked()} onChange={value => checked.set(!value)} />
          <Checkbox label="Disabled" checked disabled onChange={() => {}} />
        </View>
        <View class="flex-row gap-2">
          <SearchField label="Test" icon="routes" mono value={search()} onChange={search.set} placeholder="api.example.com" clearLabel="Clear" />
          <SearchField label="Search" value="youtube" onChange={() => {}} placeholder="Search" width={180} clearLabel="Clear" />
        </View>
        <CheckList label="Members" chosen={chosen()} toggle={value => chosen.update(list => list.includes(value) ? list.filter(item => item !== value) : [...list, value])}
          options={[{ value: "a", label: "Proxy" }, { value: "b", label: "Auto" }, { value: "c", label: "Direct" }]} maxHeight={96} />
        <Banner tone="info" onClose={() => {}} close="Close" action={{ label: "Show", onPress: () => {} }}><BannerText>api.example.com matches rule 4</BannerText></Banner>
        <Banner tone="warn" title="Another IP, not privacy"><BannerText>Volunteers run these servers.</BannerText></Banner>
      </View>
    </Section>
    <Section title="A list that reorders" note="Drag a grip; the last row stays" list>
      <Each of={rows()} key={row => row}>{(row, index) =>
        <TableRow label={row()} onPress={() => {}} grip={order.handle(index)} gripLabel={`Drag ${row()}`} lifted={order.lifted(index())} offset={order.offset(index())}
          animate={order.dragging()} hit={index() === 1} trailing={<MenuButton iconOnly label={`More for ${row()}`} items={() => [{ label: "Edit…" }]} />}>
          <Icon name="layers" size={16} tone="muted" />
          <View class="flex-1"><Label>{row()}</Label><Label size="small" tone="muted" mono>RULE-SET Example</Label></View>
          <Label>Proxy</Label>
        </TableRow>
      }</Each>
      <TableRow label="Fixed" fixed={<Icon name="lock" size={14} tone="muted" />} onPress={() => {}}>
        <View class="flex-1"><Label>Everything else</Label><Label size="small" tone="muted">Always last</Label></View>
      </TableRow>
    </Section>
  </>;
}
