import { signal, Text, View, type JSX } from "nsh";
import { Button as Pressable, Collapsible, NumberInput, Radio, RadioGroup } from "nsh/base";
import { Mark } from "./Controls";
import { Icon, metrics, os, Row, type Option } from "./Desktop";
import type { IconName } from "./icons";

const wash = "hover:bg-foreground/5 active:bg-foreground/10 focus-visible:ring-2 focus-visible:ring-ring transition-colors duration-150 motion-reduce:transition-none";

export function Expander(props: { title: string; subtitle?: string; icon?: IconName; trailing?: JSX.Element; children: JSX.Element;
  defaultOpen?: boolean; id?: string }) {
  const open = signal(props.defaultOpen ?? false);
  const card = os === "windows";
  const header = <View class="flex-row items-center" style={{ paddingLeft: metrics.inset, paddingRight: os === "macos" ? 10 : metrics.inset,
    paddingVertical: os === "macos" ? 7 : 8, minHeight: props.subtitle || card ? metrics.tall : metrics.row, gap: card ? 16 : 12 }}>
    <If when={!card}><View class="absolute top-0 h-px bg-foreground/10" style={{ left: os === "macos" ? metrics.inset : 0, right: os === "macos" ? metrics.inset : 0 }} /></If>
    <If when={props.icon && os !== "macos"}>
      <View class="items-center" style={{ width: card ? 20 : 16 }}><Icon name={props.icon!} size={card ? 18 : 16} /></View>
    </If>
    <View class="flex-1 min-w-0" style={{ gap: os === "macos" ? 1 : 2 }}>
      <Text class="text-foreground" style={{ fontSize: metrics.body }}>{props.title}</Text>
      <If when={props.subtitle}><Text class="text-muted-foreground" style={{ fontSize: metrics.small }}>{props.subtitle}</Text></If>
    </View>
    <If when={props.trailing}><View class="flex-row items-center gap-2 shrink-0">{props.trailing}</View></If>
    <Pressable testID={props.id} accessibilityLabel={props.title} expanded={open()} onPress={() => open.update(value => !value)}
      class={`items-center justify-center ${wash}`} style={{ width: card ? 32 : 34, height: card ? 32 : 34, borderRadius: metrics.round }}>
      <View class="transition-transform duration-200 motion-reduce:transition-none" classList={{ "rotate-180": open() }}>
        <Icon name="chevronDown" size={card ? 14 : 16} tone={card ? "foreground" : "muted"} />
      </View>
    </Pressable>
  </View>;
  return <View class={card ? "bg-card border border-foreground/10 rounded overflow-hidden" : ""}>
    <Collapsible open={open()} reveal content={card
      ? <View class="border-t border-foreground/10" style={{ marginHorizontal: -1, marginBottom: -1 }}>{props.children}</View>
      : <View class="bg-foreground/5" style={{ paddingLeft: props.icon && os !== "macos" ? 28 : 0 }}>
        <View class="absolute top-0 h-px bg-foreground/10" style={{ left: os === "macos" ? metrics.inset : 0, right: os === "macos" ? metrics.inset : 0 }} />
        {props.children}
      </View>}>
      {header}
    </Collapsible>
  </View>;
}

export function NumberField(props: { label: string; value: number | null; onChange: (value: number | null) => void; onCommit: () => void;
  min?: number; max?: number; step?: number; invalid?: boolean; disabled?: boolean; id?: string; width?: number }) {
  const step = (by: number) => {
    const low = props.min ?? -Infinity;
    const high = props.max ?? Infinity;
    props.onChange(Math.min(high, Math.max(low, (props.value ?? (by > 0 ? low : high)) + by)));
    props.onCommit();
  };
  const size = props.step ?? 1;
  const box = os === "windows" ? "bg-foreground/5 border border-foreground/10 border-b-2"
    : os === "linux" ? "hover:bg-foreground/5 focus-within:bg-foreground/10" : "bg-card border border-foreground/15";
  const width = () => props.width ?? (os === "macos" ? 80 : os === "windows" ? 150 : 76);
  return <View class="flex-row items-center gap-2">
    <NumberInput testID={props.id} accessibilityLabel={props.label} value={props.value} step={size} disabled={props.disabled}
      onChange={({ value }) => props.onChange(value)} onSubmit={() => props.onCommit()} onBlur={() => props.onCommit()}
      decrementButtonClass="hidden" incrementButtonClass="hidden"
      class={`flex-row items-center focus-within:ring-2 focus-within:ring-ring ${box}`}
      classList={{ "border-destructive": !!props.invalid && os !== "linux", "opacity-60": !!props.disabled }}
      style={{ height: os === "linux" ? 34 : metrics.control, width: width(), borderRadius: metrics.round }}
      inputClass="flex-1 text-foreground"
      inputStyle={{ fontSize: metrics.body, textAlign: os === "windows" ? "left" : "right", paddingHorizontal: os === "macos" ? 8 : os === "linux" ? 6 : 11 }}
      suffix={os === "windows" ? <View class="pr-1" style={{ gap: 0 }}>
        <Pressable accessibilityLabel={`${props.label} +${size}`} disabled={props.disabled} onPress={() => step(size)} class={`items-center justify-center rounded-sm ${wash}`} style={{ width: 20, height: 13 }}>
          <Icon name="chevronUp" size={10} tone="muted" />
        </Pressable>
        <Pressable accessibilityLabel={`${props.label} −${size}`} disabled={props.disabled} onPress={() => step(-size)} class={`items-center justify-center rounded-sm ${wash}`} style={{ width: 20, height: 13 }}>
          <Icon name="chevronDown" size={10} tone="muted" />
        </Pressable>
      </View> : undefined} />
    <If when={os === "linux"}>
      <Pressable accessibilityLabel={`${props.label} −${size}`} disabled={props.disabled || (props.min !== undefined && (props.value ?? 0) <= props.min)} onPress={() => step(-size)}
        class="items-center justify-center rounded-full bg-foreground/10 hover:bg-foreground/15 active:bg-foreground/20 disabled:opacity-40 focus-visible:ring-2 focus-visible:ring-ring transition-colors duration-150"
        style={{ width: 34, height: 34 }}><Icon name="minus" size={16} /></Pressable>
      <Pressable accessibilityLabel={`${props.label} +${size}`} disabled={props.disabled || (props.max !== undefined && (props.value ?? 0) >= props.max)} onPress={() => step(size)}
        class="items-center justify-center rounded-full bg-foreground/10 hover:bg-foreground/15 active:bg-foreground/20 disabled:opacity-40 focus-visible:ring-2 focus-visible:ring-ring transition-colors duration-150"
        style={{ width: 34, height: 34 }}><Icon name="plus" size={16} /></Pressable>
    </If>
  </View>;
}

export function NumberRow(props: { title: string; subtitle?: string; icon?: IconName; value: number | null; onChange: (value: number | null) => void;
  onCommit: () => void; error?: string; min?: number; max?: number; step?: number; id?: string; width?: number; disabled?: boolean }) {
  return <Row title={props.title} subtitle={props.error ?? props.subtitle} subtitleTone={props.error ? "destructive" : undefined} icon={props.icon} disabled={props.disabled}>
    <NumberField id={props.id} label={props.title} value={props.value} onChange={props.onChange} onCommit={props.onCommit} min={props.min} max={props.max}
      step={props.step} invalid={!!props.error} disabled={props.disabled} width={props.width} />
  </Row>;
}

export type Swatch = "system" | "light" | "dark";

export function Swatches<Value extends Swatch>(props: { label: string; options: Option<Value>[]; value: Value; onChange: (value: Value) => void }) {
  return <RadioGroup axis="horizontal" accessibilityLabel={props.label} class="flex-row" style={{ paddingHorizontal: 14, paddingVertical: 12 }}>
    <Each of={props.options}>{option => {
      const on = () => props.value === option().value;
      return <Radio checked={on()} accessibilityLabel={option().label} onChange={() => props.onChange(option().value)}
        class="flex-1 items-center gap-1.5 rounded-lg py-1 focus-visible:ring-2 focus-visible:ring-ring">
        <View class="items-center justify-center rounded-full border-2 transition-colors duration-150 motion-reduce:transition-none"
          classList={{ "border-primary": on(), "border-transparent hover:border-foreground/20": !on() }} style={{ width: 46, height: 46 }}>
          <View class="rounded-full border border-foreground/15" classList={{ "bg-white": option().value === "light", "bg-neutral-800": option().value !== "light" }}
            style={{ width: 38, height: 38 }}>
            <If when={option().value === "system"}><View class="absolute left-0 top-0 bottom-0 rounded-l-full bg-white" style={{ width: 18 }} /></If>
          </View>
        </View>
        <Text class={on() ? "text-foreground font-semibold" : "text-foreground"} style={{ fontSize: metrics.small }}>{option().label}</Text>
      </Radio>;
    }}</Each>
  </RadioGroup>;
}

export function StatusDot(props: { tone: "ok" | "warn" | "bad" | "idle" }) {
  const fill = () => ({ ok: "bg-success", warn: "bg-warning", bad: "bg-destructive", idle: "bg-muted-foreground" })[props.tone];
  return <View class={fill()} style={{ width: 8, height: 8, borderRadius: 4 }} />;
}

export function AppIcon(props: { size: number }) {
  return <View class="overflow-hidden shadow-sm" style={{ width: props.size, height: props.size, borderCurve: "continuous",
    borderRadius: props.size * (os === "macos" ? 0.225 : os === "linux" ? 0.25 : 0.18) }}>
    <Mark size={props.size} tile />
  </View>;
}
