import { signal, View } from "nsh";
import { ActivityControls } from "./activity/gallery";
import { RulesControls } from "./rules/gallery";
import { SettingsControls } from "./settings/gallery";
import { SubscriptionsControls } from "./subscriptions/gallery";
import { ActionRow, Badge, Button, Empty, Field, FieldRow, FormDialog, Icon, IconButton, Label, MenuButton, Page, RadioList, Row, Section, Segmented,
  SegmentRow, SelectRow, Switcher, SwitchRow, TextField } from "../../ui/Desktop";

export function Gallery() {
  const on = signal(true);
  const choice = signal<"a" | "b" | "c">("a");
  const text = signal("7890");
  const tab = signal<"one" | "two">("one");
  const dialog = signal(false);
  return <Page title="Gallery" id="gallery" actions={<><IconButton label="Refresh" icon="refresh" onPress={() => {}} /><Button label="Add" variant="primary" icon="plus" onPress={() => dialog.set(true)} /></>}
    switcher={<Switcher label="Sections" value={tab()} onChange={tab.set} options={[{ value: "one", label: "General", icon: "gear" }, { value: "two", label: "Connection", icon: "globe" }]} />}>
    <Section title="Buttons">
      <Row title="Variants">
        <Button label="Primary" variant="primary" onPress={() => {}} />
        <Button label="Secondary" onPress={() => {}} />
        <Button label="Ghost" variant="ghost" onPress={() => {}} />
        <Button label="Danger" variant="danger" onPress={() => {}} />
      </Row>
      <Row title="States" subtitle="Disabled, busy, small, with an icon">
        <Button label="Disabled" disabled onPress={() => {}} />
        <Button label="Small" size="small" onPress={() => {}} />
        <Button label="Icon" icon="download" onPress={() => {}} />
        <MenuButton label="Menu" items={() => [{ label: "One" }, { label: "Two", checked: true }]} />
      </Row>
      <Row title="Large"><Button label="Quick Connect" size="large" variant="primary" onPress={() => {}} /></Row>
    </Section>
    <Section title="Rows" note="A note under a section says what is not obvious.">
      <SwitchRow title="A switch" subtitle="Applies at once" icon="power" checked={on()} onChange={on.set} />
      <SelectRow title="A popup" icon="languages" value={choice()} onChange={choice.set} options={[{ value: "a", label: "Follow System" }, { value: "b", label: "Chinese" }, { value: "c", label: "English" }]} />
      <SegmentRow title="Segments" icon="moon" value={choice()} onChange={choice.set} options={[{ value: "a", label: "System" }, { value: "b", label: "Light" }, { value: "c", label: "Dark" }]} />
      <FieldRow title="A field" icon="server" value={text()} onChange={text.set} />
      <Row title="Opens a page" subtitle="With a value and a chevron" icon="globe" value="Fake-IP" chevron onPress={() => {}} />
      <ActionRow title="A command" subtitle="Its button at the end" icon="download" label="Export…" onPress={() => {}} />
      <Row title="Badges"><Badge label="In use" tone="ok" /><Badge label="Expiring" tone="warn" /><Badge label="Failed" tone="bad" /><Badge label="File" /><Badge label="Plain" tone="plain" /></Row>
    </Section>
    <Section title="A list" list>
      <Row title="First" subtitle="One list, not a card per row" leading={<Icon name="link" size={18} />} onPress={() => {}}><Label tone="success">32 ms</Label></Row>
      <Row title="Second" subtitle="Selected" selected leading={<Icon name="file" size={18} />} onPress={() => {}}><Label tone="warning">186 ms</Label></Row>
    </Section>
    <RadioList label="Choose" value={choice()} onChange={choice.set} options={[{ value: "a", label: "URL test", note: "Closest to real use" }, { value: "b", label: "TCP", note: "Only the handshake" }]} />
    <View class="flex-row gap-3 items-center"><Segmented label="Mode" value={choice()} onChange={choice.set} options={[{ value: "a", label: "Smart" }, { value: "b", label: "Global" }, { value: "c", label: "Direct" }]} /></View>
    <RulesControls />
    <SubscriptionsControls />
    <ActivityControls />
    <SettingsControls />
    <Empty icon="link" title="No subscription yet" body="Sign in to a provider or import a subscription."><Button label="Import" variant="primary" onPress={() => {}} /><Button label="Sign In" onPress={() => {}} /></Empty>
    <FormDialog title="Import from Link" open={dialog()} onClose={() => dialog.set(false)} cancel="Cancel" submit={{ label: "Import", onPress: () => dialog.set(false) }}>
      <Field label="Subscription link" help="Clash, sing-box and Base64 lists"><TextField label="Subscription link" value="https://sub.example.com/s/7f3a" onChange={() => {}} /></Field>
      <Field label="Name (optional)" error="A name is required"><TextField label="Name" value="" invalid onChange={() => {}} /></Field>
    </FormDialog>
  </Page>;
}
