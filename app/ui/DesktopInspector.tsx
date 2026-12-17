import { createMotion, Scroll, Text, View, type JSX } from "nsh";
import { IconButton, Label, os } from "./Desktop";
import { spoken } from "../shared/strings/feedback";

const look = {
  macos: { width: 300, pad: 12, radius: 10, label: 13, value: 13, row: 36 },
  windows: { width: 264, pad: 16, radius: 8, label: 12, value: 13, row: 28 },
  linux: { width: 300, pad: 14, radius: 12, label: 12, value: 14, row: 46 },
}[os];

export function Inspector(props: { title: string; subtitle?: string; closeLabel: string; onClose: () => void; children: JSX.Element; footer?: JSX.Element; id?: string }) {
  const motion = createMotion({ enter: "fadeInRight", duration: 180 });
  return <View testID={props.id} accessibilityLabel={props.title} class="shrink-0 min-h-0"
    classList={{ "bg-card border border-foreground/10": os !== "linux", "bg-muted border-l border-foreground/10": os === "linux" }}
    style={{ ...motion.style, width: look.width, borderRadius: os === "linux" ? 0 : look.radius, padding: look.pad, gap: os === "windows" ? 4 : 10 }}>
    <View class="flex-row items-start gap-2">
      <View class="flex-1 min-w-0" style={{ gap: 2 }}>
        <Text role="header" class="text-foreground font-semibold" style={{ fontSize: os === "linux" ? 15 : os === "windows" ? 14 : 13, numberOfLines: 2 }}>{props.title}</Text>
        <If when={props.subtitle}><Label size="small" tone="muted" lines={1}>{props.subtitle}</Label></If>
      </View>
      <IconButton label={props.closeLabel} icon="x" size={os === "windows" ? 28 : 26} onPress={props.onClose} />
    </View>
    <Scroll class="flex-1 min-h-0"><View style={{ gap: 10 }}>{props.children}</View></Scroll>
    <If when={props.footer}><View class="shrink-0" style={{ gap: 8, paddingTop: os === "windows" ? 8 : 0 }}>{props.footer}</View></If>
  </View>;
}

export function Facts(props: { children: JSX.Element; boxed?: boolean }) {
  const card = () => os !== "windows" || !!props.boxed;
  return <View classList={{ "bg-card border border-foreground/10 overflow-hidden": card() }}
    style={{ borderRadius: os === "windows" ? (card() ? 4 : 0) : os === "linux" ? 12 : 8, paddingHorizontal: os === "windows" && card() ? 16 : 0,
      paddingVertical: os === "windows" && card() ? 8 : 0 }}>
    <View style={{ marginTop: os === "windows" ? 0 : -1 }}>{props.children}</View>
  </View>;
}

export function Fact(props: { label: string; value: string; mono?: boolean }) {
  return <If when={os === "windows"} else={
    <View accessibilityLabel={spoken(props.label, props.value)} class="border-t border-foreground/10"
      classList={{ "flex-row items-center justify-between gap-3": os === "macos" }}
      style={{ minHeight: look.row, paddingHorizontal: os === "macos" ? 12 : 12, paddingVertical: os === "macos" ? 8 : 6, gap: os === "linux" ? 1 : 12 }}>
      <Text class="text-muted-foreground" style={{ fontSize: look.label }}>{props.label}</Text>
      <Text class={`text-foreground ${props.mono ? "tabular-nums" : ""}`} style={{ fontSize: look.value, userSelect: "text", textAlign: os === "macos" ? "right" : "left", flexShrink: 1 }}>{props.value}</Text>
    </View>
  }>
    <View accessibilityLabel={spoken(props.label, props.value)} class="flex-row items-start" style={{ minHeight: look.row, paddingVertical: 5, gap: 12 }}>
      <Text class="text-muted-foreground" style={{ fontSize: look.label, width: 56, lineHeight: 18 }}>{props.label}</Text>
      <Text class={`flex-1 text-foreground ${props.mono ? "tabular-nums" : ""}`} style={{ fontSize: look.value, lineHeight: 18, userSelect: "text" }}>{props.value}</Text>
    </View>
  </If>;
}
