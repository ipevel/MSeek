import { Scroll, Text, View, type JSX } from "nsh";
import { Checkbox as BaseCheckbox } from "nsh/base";
import { Button, Icon, IconButton, metrics, os } from "./Desktop";
import type { IconName } from "./icons";

export function Checkbox(props: { label: string; checked: boolean; onChange: (checked: boolean) => void; disabled?: boolean; id?: string; note?: string }) {
  const side = os === "windows" ? 20 : os === "linux" ? 18 : 14;
  return <BaseCheckbox testID={props.id} accessibilityLabel={props.label} checked={props.checked} disabled={props.disabled}
    onChange={({ checked }) => props.onChange(checked)}
    class="flex-row items-center gap-2 rounded focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50 self-start"
    indicatorClass={`items-center justify-center transition-colors duration-150 motion-reduce:transition-none checked:bg-primary checked:border-primary ${os === "windows" ? "border border-foreground/60" : "border border-foreground/25 bg-card"}`}
    indicatorStyle={{ width: side, height: side, borderRadius: os === "macos" ? 4 : os === "linux" ? 5 : 4 }}
    indicator={<If when={props.checked}><Icon name="check" size={side - 4} tone="inverse" weight={2.6} /></If>}>
    <View class="gap-0.5">
      <Text class="text-foreground" style={{ fontSize: metrics.body }}>{props.label}</Text>
      <If when={props.note}><Text class="text-muted-foreground" style={{ fontSize: metrics.small }}>{props.note}</Text></If>
    </View>
  </BaseCheckbox>;
}

export function CheckList(props: { label: string; options: { value: string; label: string }[]; chosen: string[]; toggle: (value: string) => void; maxHeight?: number }) {
  return <Scroll accessibilityLabel={props.label} class="border border-foreground/10" style={{ borderRadius: os === "linux" ? 12 : os === "windows" ? 4 : 8, maxHeight: props.maxHeight ?? 188 }}>
    <View class="py-2 px-3 gap-2">
      <Each of={props.options} key={option => option.value}>{option =>
        <Checkbox label={option().label} checked={props.chosen.includes(option().value)} onChange={() => props.toggle(option().value)} />
      }</Each>
    </View>
  </Scroll>;
}

export function Banner(props: { tone?: "info" | "warn" | "bad" | "ok"; title?: string; children?: JSX.Element; action?: { label: string; onPress: () => void };
  onClose?: () => void; close?: string; id?: string }) {
  const tone = () => props.tone ?? "info";
  const tint = () => ({ info: "bg-info/10 border-info/25", warn: "bg-warning/10 border-warning/30", bad: "bg-destructive/10 border-destructive/30", ok: "bg-success/10 border-success/25" })[tone()];
  const glyph = (): { name: IconName; tone: "info" | "warning" | "destructive" | "success" } => ({
    info: { name: "info" as const, tone: "info" as const }, warn: { name: "alert" as const, tone: "warning" as const },
    bad: { name: "alert" as const, tone: "destructive" as const }, ok: { name: "check" as const, tone: "success" as const } })[tone()];
  return <View testID={props.id} accessibilityLiveRegion="polite" class={`flex-row items-center border ${tint()}`}
    style={{ borderRadius: os === "windows" ? 4 : os === "linux" ? 12 : 8, paddingLeft: os === "windows" ? 14 : 12, paddingRight: props.onClose ? 4 : 12,
      paddingVertical: os === "windows" ? 10 : 8, gap: 10, minHeight: os === "windows" ? 40 : 34 }}>
    <Icon name={glyph().name} size={16} tone={glyph().tone} />
    <View class="flex-1 gap-0.5 min-w-0">
      <If when={props.title}><Text class="text-foreground font-semibold" style={{ fontSize: metrics.body }}>{props.title}</Text></If>
      {props.children}
    </View>
    <If when={props.action}><Button size="small" label={props.action!.label} onPress={() => props.action!.onPress()} /></If>
    <If when={props.onClose}><IconButton label={props.close ?? ""} icon="x" size={28} tone="muted" onPress={() => props.onClose!()} /></If>
  </View>;
}

export function BannerText(props: { children: JSX.Element; mono?: boolean }) {
  return <Text class={`text-foreground ${props.mono ? "font-mono" : ""}`} style={{ fontSize: metrics.body }}>{props.children}</Text>;
}
