import { signal } from "nsh";
import { Button, Row, Section, SwitchRow } from "../../../ui/Desktop";
import { AppIcon, Expander, NumberRow, StatusDot, Swatches, type Swatch } from "../../../ui/DesktopForm";

export function SettingsControls() {
  const port = signal<number | null>(7890);
  const swatch = signal<Swatch>("system");
  const on = signal(true);
  const invalid = () => port() === null || port()! < 1 || port()! > 65535;
  return <>
    <Section title="Settings controls" note="An expander, a number row (checked on Return, on leaving it and on each step), GNOME's swatches, a status dot, the app icon.">
      <Expander title="An expander" subtitle="Rows under it, open by default" icon="shield" defaultOpen trailing={<Button label="Act" onPress={() => {}} />}>
        <SwitchRow title="A nested switch" checked={on()} onChange={on.set} />
        <Row title="A nested row" value="Value" />
      </Expander>
      <NumberRow title="A number" icon="server" value={port()} min={1} max={65535} onChange={port.set} onCommit={() => {}} error={invalid() ? "Enter 1 to 65535" : undefined} />
      <Swatches label="Appearance" value={swatch()} onChange={swatch.set} options={[{ value: "system", label: "System" }, { value: "light", label: "Light" }, { value: "dark", label: "Dark" }]} />
      <Row title="Service running" subtitle="A state with its dot" leading={<StatusDot tone="ok" />} />
      <Row title="The app icon" leading={<AppIcon size={32} />} />
    </Section>
  </>;
}
