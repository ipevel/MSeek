import { signal, View } from "nsh";
import { Button, Section } from "../../../ui/Desktop";
import { StateBar } from "../../../ui/DesktopBanner";
import { RateCard } from "../../../ui/DesktopChart";
import { Fact, Facts, Inspector } from "../../../ui/DesktopInspector";
import { LogView } from "../../../ui/DesktopLog";
import { SearchField } from "../../../ui/DesktopSearch";
import { Table, TableSkeleton, type TableSort } from "../../../ui/DesktopTable";

type Item = { id: number; host: string; rule: string; rate: number };
const items: Item[] = [
  { id: 1, host: "video.example.com:443", rule: "YouTube", rate: 1200 },
  { id: 2, host: "cdn.example.net:443", rule: "Domestic", rate: 640 },
  { id: 3, host: "api.example.com:443", rule: "OpenAI", rate: 84 },
];

export function ActivityControls() {
  const selected = signal<string | number | null>(2);
  const sort = signal<TableSort>({ key: "rate", descending: true });
  const query = signal("video");
  const rows = () => [...items].sort((a, b) => (sort().key === "host" ? a.host.localeCompare(b.host) : a.rate - b.rate) * (sort().descending ? -1 : 1));
  return <>
    <Section title="Data table"><View style={{ height: 150 }} class="flex-row">
      <Table label="Connections" rows={rows()} rowKey={row => row.id} selected={selected()} onSelect={selected.set} sort={sort()}
        onSort={key => sort.update(current => ({ key, descending: current.key === key ? !current.descending : key !== "host" }))}
        action={{ icon: "x", label: row => `Close ${row.host}`, onPress: () => {} }}
        columns={[
          { key: "host", title: "Host · Rule", width: 200, grow: 2, sortable: true, text: row => row.host, detail: row => row.rule },
          { key: "rate", title: "Rate", width: 90, align: "end", sortable: true, numeric: true, text: row => `${row.rate} KB/s` },
        ]} />
    </View></Section>
    <Section title="Loading table"><View style={{ height: 120 }}><TableSkeleton label="Loading" rows={3} /></View></Section>
    <Section title="Log"><View style={{ height: 120 }}>
      <LogView label="Log" titles={{ time: "Time", level: "Level", message: "Message" }} lines={[
        { key: "1", time: "10:41:58", level: "Warning", tone: "warn", message: "Tokyo 01 timed out and was skipped" },
        { key: "2", time: "10:42:08", level: "Info", tone: "idle", message: "Connected to Tokyo 03 (Hysteria2) in 1.8 s" },
      ]} />
    </View></Section>
    <View class="flex-row gap-3 items-center"><SearchField label="Search" clearLabel="Clear Search" placeholder="Search host, process or rule" value={query()} onChange={query.set} width={260} /></View>
    <RateCard title="Live rates" caption="Last 40 seconds" down="12.4 MB/s" up="860 KB/s" downLabel="Download" upLabel="Upload"
      samples={[2, 4, 3, 8, 6, 7, 4, 10, 9, 14, 8, 5, 7, 11, 9, 12.4].map((down, index) => ({ down, up: [0.5, 1, 1.2, 0.7][index % 4] }))} />
    <StateBar title="Paused" body="12 new entries held back" action={{ label: "Resume", onPress: () => {} }} />
    <View class="flex-row" style={{ height: 300 }}>
      <Inspector title="Connection details" subtitle="video.example.com:443" closeLabel="Close Details" onClose={() => {}}
        footer={<Button wide label="Close Connection" onPress={() => {}} />}>
        <Facts><Fact label="Network" value="TCP" /><Fact label="Source" value="192.168.1.12:53122" mono /><Fact label="Route" value="Streaming → Hong Kong 01" /></Facts>
      </Inspector>
    </View>
  </>;
}
