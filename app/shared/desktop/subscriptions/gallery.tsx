import { signal, View } from "nsh";
import { Badge, IconButton, Label, Section } from "../../../ui/Desktop";
import { CodeField } from "../../../ui/DesktopCode";
import { Avatar, Disclosure, ItemRow, Meter, Spinner } from "../../../ui/DesktopItems";
import { Flag } from "../../../ui/Flag";

export function SubscriptionsControls() {
  const open = signal(true);
  const yaml = signal("dns:\n  enable: true\nproxies [HK 01]\n");
  return <>
    <Section title="Items, meters, logos" list>
      <ItemRow title="An account" lines={[{ text: "With its logo in the disclosure's lane" }]} lane chevron onPress={() => {}}
        leading={<Avatar initial="E" icon="cloud" size={28} />} trailing={<IconButton label="Refresh" icon="refresh" onPress={() => {}} />} />
      <ItemRow title="An item" lines={[{ text: "↑:4.06G,↓:34.14G,Total:200.00G,Expires:2026-12-31" }]} expanded={open()} onPress={() => {}}
        badges={<><Badge label="Enabled" tone="ok" /><Badge label="File" /></>} meter={<Meter value={19} label="Usage" />}
        leading={<Disclosure label="Show nodes" open={open()} onPress={() => open.update(on => !on)} />}
        trailing={<IconButton label="More" icon="more" onPress={() => {}} />} />
      <If when={open()}>
        <ItemRow nested lane strong={false} title="HK 01" lines={[{ text: "Hysteria2" }]} leading={<Flag code="HK" size={18} />} chevron onPress={() => {}}
          trailing={<Label size="small" tone="success">32 ms</Label>} />
      </If>
      <ItemRow title="Failing, updating" lines={[{ text: "nodes.example.org" }, { text: "Update failed: HTTP 503", tone: "warning" }]}
        meter={<Meter value={94} label="Usage" />} leading={<Disclosure label="Show nodes" open={false} onPress={() => {}} />}
        trailing={<><Spinner label="Updating" /><IconButton label="More" icon="more" onPress={() => {}} /></>} />
      <ItemRow title="Disabled" lines={[{ text: "Expires 2026-08-10" }]} disabled leading={<Avatar initial="N" size={28} />} lane />
    </Section>
    <View class="gap-2">
      <CodeField label="Override" value={yaml()} onChange={yaml.set} height={120} error={{ line: 3, message: "Line 3: missing “:”" }} />
      <CodeField label="Override" value="prepend-rules:\n  - DOMAIN-SUFFIX,example.com,DIRECT\n" onChange={() => {}} height={80} />
    </View>
  </>;
}
