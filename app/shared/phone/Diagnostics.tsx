import { platform, Text, token, View } from "nsh";
import { Cell, type Choice, CollapsingPage, glyphs, Group, IconTile, Toggle, UsageBar } from "../../ui/Mobile";
import { diagnosticsStore, type LogLevel } from "../state/diagnostics";
import type { SettingsState } from "./Settings";
import { activityLogging } from "../state/activity";
import { bilingual } from "../strings/feedback";

const t = bilingual({
  zh: {
    title: "诊断", guard: "内存压力监测",
    guardNote: "系统会结束超出内存上限的隧道。开启后，收到内存警告时先关闭空闲连接；警告升级时关闭全部连接并清空 DNS 缓存，隧道保持运行。",
    guardNoteAndroid: "系统内存不足时会结束后台的隧道。开启后，内存紧张时先关闭空闲连接；更紧张时关闭全部连接并清空 DNS 缓存，隧道保持运行。",
    memory: "隧道内存", usage: (used: number, limit: number, peak: number) => `${used} MB / ${limit} MB · 峰值 ${peak} MB`,
    last: "最近一次回收", lastValue: (at: string, closed: number, freed: number) => `${at} · 关闭 ${closed} 个连接 · 释放 ${freed} MB`,
    never: "还没有", levels: { warning: "警告", critical: "严重" } as Record<string, string>,
    logs: "连接与日志", level: "日志级别", logging: "记录连接与日志", view: "查看连接与日志",
    loggingNote: "默认关闭。开启后记录每个连接和运行日志；关闭时什么都不记录。",
    levelNames: { debug: "调试", info: "信息", warning: "警告", error: "错误" } as Record<string, string>,
    levelDetails: { debug: "记录全部细节，占用更多内存与电量", info: "连接、规则与状态变化", warning: "只记录警告与错误", error: "只记录错误" } as Record<string, string>,
    exports: "导出", exportDiagnostics: "导出诊断信息…", exportCrashes: "导出崩溃报告…", none: "无",
    exportNote: "诊断信息含内核日志，其中有访问过的网站。",
  },
  en: {
    title: "Diagnostics", guard: "Memory Pressure Guard",
    guardNote: "The system ends a tunnel that outgrows its memory limit. When on, a memory warning closes idle connections first; if it turns critical, every connection closes and the DNS cache empties, and the tunnel keeps running.",
    guardNoteAndroid: "When memory runs low the system ends a tunnel in the background. When on, low memory closes idle connections first; if it gets worse, every connection closes and the DNS cache empties, and the tunnel keeps running.",
    memory: "Tunnel Memory", usage: (used: number, limit: number, peak: number) => `${used} MB / ${limit} MB · peak ${peak} MB`,
    last: "Last Reclaim", lastValue: (at: string, closed: number, freed: number) => `${at} · ${closed} connections closed · ${freed} MB freed`,
    never: "Not yet", levels: { warning: "Warning", critical: "Critical" },
    logs: "Connections and Logs", level: "Log Level", logging: "Record Connections & Logs", view: "View Connections & Logs",
    loggingNote: "Off by default. When on, each connection and the log are recorded; when off, nothing is.",
    levelNames: { debug: "Debug", info: "Info", warning: "Warning", error: "Error" },
    levelDetails: { debug: "Every detail, at more memory and battery", info: "Connections, rules and state changes", warning: "Warnings and errors only", error: "Errors only" },
    exports: "Export", exportDiagnostics: "Export Diagnostics…", exportCrashes: "Export Crash Reports…", none: "None",
    exportNote: "Diagnostics include the core's logs, which list the websites visited.",
  },
});

export function DiagnosticsPage(props: { back: () => void; bottom: number; choose: (request: Choice) => void;
  state: SettingsState; openActivity: () => void }) {
  const store = diagnosticsStore;
  const reports = props.state;
  const memory = () => store.memory();
  return <View class="flex-1 bg-background">
    <CollapsingPage title={t.title} back={props.back} bottom={props.bottom}>
      <Group note={platform.os === "android" ? t.guardNoteAndroid : t.guardNote}>
        <Cell title={t.guard} tile={<IconTile path={glyphs.memory} tint={token("tile-green")} />}
          trailing={<Toggle checked={store.guard()} label={t.guard} onChange={on => store.setGuard(on)} />} />
      </Group>
      <Group title={t.memory}>
        <If when={memory()}>
          <View class="px-4 py-3 gap-2">
            <UsageBar value={memory()!.used / memory()!.limit * 100} label={t.memory} class="w-full" />
            <Text class="text-muted-foreground text-[13px]">{t.usage(memory()!.used, memory()!.limit, memory()!.peak)}</Text>
          </View>
        </If>
        <Cell title={t.last} divider={!!memory()} value={store.last() ? t.levels[store.last()!.level] : t.never}
          note={store.last() ? t.lastValue(store.last()!.at, store.last()!.closed, store.last()!.freed) : undefined} />
      </Group>
      <Group title={t.logs}>
        <Cell title={t.logging} tile={<IconTile path={glyphs.pulse} tint={token("tile-orange")} />}
          trailing={<Toggle checked={activityLogging()} label={t.logging} onChange={value => activityLogging.set(value)} />} />
        <If when={activityLogging()}>
          <Cell title={t.view} chevron divider onPress={props.openActivity} />
        </If>
        <Cell title={t.level} divider value={t.levelNames[store.level()]} chevron field onPress={() => props.choose({
          title: t.level, value: () => store.level(),
          options: (["debug", "info", "warning", "error"] as const).map(id => ({ id, label: t.levelNames[id], detail: t.levelDetails[id] })),
          choose: id => store.setLevel(id as LogLevel),
        })} />
      </Group>
      <Group title={t.exports} note={t.exportNote}>
        <Cell title={t.exportDiagnostics} accent onPress={() => void reports.report("diagnostics")} />
        <Cell title={t.exportCrashes} accent divider value={reports.snapshot().reports ? undefined : t.none}
          disabled={!reports.snapshot().reports} onPress={() => void reports.report("crashes")} />
      </Group>
    </CollapsingPage>
  </View>;
}
