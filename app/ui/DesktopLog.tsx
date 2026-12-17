import { List, Text, View, type JSX } from "nsh";
import { Badge, os } from "./Desktop";
import { spoken } from "../shared/strings/feedback";

export interface LogLine {
  key: string;
  time: string;
  level: string;
  tone: "idle" | "warn" | "bad" | "info";
  message: string;
}

const look = {
  macos: { row: 30, header: 28, time: 80, level: 70, text: 13, timeText: 12, title: 11, pad: 12, radius: 10 },
  windows: { row: 38, header: 32, time: 72, level: 60, text: 14, timeText: 12, title: 12, pad: 12, radius: 8 },
  linux: { row: 40, header: 0, time: 74, level: 64, text: 14, timeText: 13, title: 13, pad: 12, radius: 12 },
}[os];

export function LogView(props: {
  label: string; lines: LogLine[]; titles: { time: string; level: string; message: string };
  empty?: JSX.Element; onContextMenu?: (line: LogLine, at: { x: number; y: number }) => void; id?: string;
}) {
  return <View class="flex-1 min-h-0 overflow-hidden bg-card border border-foreground/10" style={{ borderRadius: look.radius }}>
    <If when={os !== "linux"}>
      <View class="flex-row items-center border-b border-foreground/10 shrink-0" style={{ height: look.header, paddingHorizontal: look.pad, gap: 8 }}>
        <Text class="text-muted-foreground font-medium" style={{ fontSize: look.title, width: look.time }}>{props.titles.time}</Text>
        <Text class="text-muted-foreground font-medium" style={{ fontSize: look.title, width: look.level }}>{props.titles.level}</Text>
        <Text class="text-muted-foreground font-medium flex-1" style={{ fontSize: look.title }}>{props.titles.message}</Text>
      </View>
    </If>
    <List testID={props.id} accessibilityLabel={props.label} each={props.lines} keyExtractor={line => line.key} estimatedItemSize={look.row}
      initialScrollAtEnd maintainVisibleContentPosition={{ autoscrollToBottomThreshold: look.row }} class="flex-1" empty={props.empty}>
      {(line, index) =>
        <View accessibilityLabel={spoken(line().time, line().level, line().message)}
          onContextMenu={event => props.onContextMenu?.(line(), event.pagePosition)}
          class="flex-row items-start"
          classList={{ "bg-foreground/3": os === "macos" && index() % 2 === 1, "border-t border-foreground/5": os !== "macos" && index() > 0 }}
          style={{ minHeight: look.row, paddingHorizontal: look.pad, paddingVertical: (look.row - 20) / 2, gap: 8 }}>
          <View class="justify-center" style={{ width: look.time, height: 20 }}>
            <Text class={`font-mono tabular-nums ${os === "linux" ? "text-muted-foreground" : "text-foreground font-medium"}`} style={{ fontSize: look.timeText }}>{line().time}</Text>
          </View>
          <View class="justify-center items-start" style={{ width: look.level, height: 20 }}><Badge label={line().level} tone={line().tone} /></View>
          <Text class="flex-1 text-foreground" style={{ fontSize: look.text, lineHeight: 20, userSelect: "text" }}>{line().message}</Text>
        </View>
      }
    </List>
  </View>;
}
