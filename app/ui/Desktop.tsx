import { context, Scroll, signal, Text, token, View, windowSize, type JSX, type ViewStyle } from "nsh";
import { Button as Pressable, Dialog as BaseDialog, Input, Radio, RadioGroup, Select as BaseSelect, Switch, TitleBar } from "nsh/base";
import { Menu, type MenuItem } from "nsh/desktop";
import { Glyph } from "./Controls";
import type { createFeedback } from "./Feedback";
import { paths, type IconName } from "./icons";
import { look, type Look } from "./look";
import { spoken } from "../shared/strings/feedback";

export type Os = Look;
export const os: Os = look;

const scale = {
  macos: { body: 13, small: 11, section: 11, title: 15, heading: 20, row: 36, tall: 44, control: 24, large: 32, radius: 10, round: 6, inset: 12, page: 24, gap: 20 },
  windows: { body: 14, small: 12, section: 14, title: 28, heading: 20, row: 52, tall: 68, control: 32, large: 40, radius: 4, round: 4, inset: 16, page: 36, gap: 24 },
  linux: { body: 15, small: 13, section: 15, title: 15, heading: 20, row: 52, tall: 60, control: 34, large: 42, radius: 12, round: 6, inset: 14, page: 24, gap: 24 },
}[os];
export const metrics = scale;

const wash = "hover:bg-foreground/5 active:bg-foreground/10 focus-visible:ring-2 focus-visible:ring-ring transition-colors duration-150 motion-reduce:transition-none";

export function glass(radius: number): ViewStyle {
  return { borderRadius: radius, borderCurve: "continuous", glassEffect: "regular", backdropFilter: "blur(20px) saturate(1.6)" };
}

export type Place = "body" | "toolbar" | "group";
const place = context<Place>("body");
export const placeOf = (): Place => place();
export const bar = { capsule: 32, inner: 28 };
const grouped = {
  macos: { height: bar.inner, radius: 999, fill: wash, pad: 12 },
  linux: { height: 34, radius: 0, fill: `bg-foreground/10 hover:bg-foreground/15 active:bg-foreground/20 focus-visible:ring-2 focus-visible:ring-ring transition-colors duration-150 motion-reduce:transition-none`, pad: 14 },
  windows: { height: 32, radius: 4, fill: wash, pad: 12 },
}[os];

export function ToolbarGroup(props: { children: JSX.Element }) {
  const group = <place.Provider value="group">{props.children}</place.Provider>;
  if (os === "linux") return <View class="flex-row items-center overflow-hidden" style={{ borderRadius: scale.round, gap: 1 }}>{group}</View>;
  if (os === "windows") return <View class="flex-row items-center" style={{ gap: 2 }}>{group}</View>;
  return <View class="flex-row items-center" style={{ ...glass(999), height: bar.capsule, paddingHorizontal: 2 }}>{group}</View>;
}

export type Tone = "foreground" | "muted" | "accent" | "primary" | "destructive" | "success" | "warning" | "info" | "inverse";
const colors: Record<Tone, () => string> = {
  foreground: () => token("foreground"), muted: () => token("muted-foreground"), accent: () => token("accent-foreground"),
  primary: () => token("primary"), destructive: () => token("destructive"), success: () => token("success"),
  warning: () => token("warning"), info: () => token("info"), inverse: () => token("primary-foreground"),
};

export function Icon(props: { name: IconName; size?: number; tone?: Tone; weight?: number }) {
  return <Glyph path={paths[props.name]} size={props.size ?? 16} color={colors[props.tone ?? "foreground"]()}
    weight={props.weight ?? (props.name === "more" || props.name === "grip" || props.name === "grid" ? 2.6 : 1.7)} />;
}

export function Label(props: { children: JSX.Element; size?: "body" | "small" | "section" | "title" | "heading"; tone?: Tone; weight?: "regular" | "medium" | "bold";
  lines?: number; class?: string; selectable?: boolean; mono?: boolean; role?: "header" }) {
  const tone = () => props.tone ?? "foreground";
  const toneClass = () => ({ foreground: "text-foreground", muted: "text-muted-foreground", accent: "text-accent-foreground", primary: "text-primary",
    destructive: "text-destructive", success: "text-success", warning: "text-warning", info: "text-info", inverse: "text-primary-foreground" })[tone()];
  const weight = () => props.weight === "bold" ? (os === "linux" ? "font-bold" : "font-semibold") : props.weight === "medium" ? "font-medium" : "";
  return <Text role={props.role} class={`${toneClass()} ${weight()} ${props.mono ? "font-mono" : ""} ${props.class ?? ""}`}
    style={{ fontSize: scale[props.size ?? "body"], numberOfLines: props.lines, userSelect: props.selectable ? "text" : undefined }}>{props.children}</Text>;
}

export type ButtonVariant = "primary" | "secondary" | "ghost" | "danger" | "stop";

export function Button(props: { label: string; onPress: () => void; variant?: ButtonVariant; size?: "small" | "medium" | "large";
  icon?: IconName; disabled?: boolean; busy?: boolean; wide?: boolean; id?: string; caption?: string; describe?: string }) {
  const at = place();
  const variant = () => props.variant ?? "secondary";
  const height = () => at === "toolbar" ? bar.capsule : at === "group" ? grouped.height
    : props.size === "large" ? scale.large : props.size === "small" ? (os === "macos" ? 22 : os === "windows" ? 28 : 30) : scale.control;
  const radius = () => at === "toolbar" ? 999 : at === "group" ? grouped.radius : props.size === "large" ? (os === "windows" ? 4 : 999) : scale.round;
  const red = () => variant() === "danger" && os !== "windows";
  const fill = () => variant() === "primary" ? "bg-primary active:opacity-90" : at === "toolbar" ? "active:opacity-80" : at === "group" ? grouped.fill
    : red() && os === "linux" ? "bg-destructive-fill active:opacity-90"
    : variant() === "ghost" ? wash : os === "windows" ? "bg-foreground/5 border border-foreground/10 hover:bg-foreground/10 active:bg-foreground/5"
    : "bg-foreground/10 hover:bg-foreground/15 active:bg-foreground/20";
  const text = (): Tone => variant() === "primary" || (red() && os === "linux") ? "inverse" : red() || variant() === "stop" ? "destructive"
    : variant() === "ghost" && at === "body" ? "accent" : "foreground";
  return <Pressable testID={props.id} accessibilityLabel={props.describe ?? props.label} disabled={props.disabled || props.busy} onPress={props.onPress}
    class={`flex-row items-center justify-center gap-1.5 disabled:opacity-50 focus-visible:ring-2 focus-visible:ring-ring transition-colors duration-150 motion-reduce:transition-none ${fill()}`}
    classList={{ "flex-1": !!props.wide }}
    style={{ ...(at === "toolbar" && variant() !== "primary" ? glass(999) : {}),
      height: height(), borderRadius: radius(), paddingHorizontal: at === "toolbar" ? 12 : at === "group" ? grouped.pad : props.size === "large" ? 20 : os === "linux" ? 14 : os === "windows" ? 12 : 10 }}>
    <If when={props.icon}><Icon name={props.icon!} size={os === "macos" ? 13 : 16} tone={text()} /></If>
    <Text class={os === "linux" || props.size === "large" ? "font-semibold" : "font-medium"}
      style={{ fontSize: props.size === "large" && os === "linux" ? 15 : os === "macos" ? 13 : 14, color: colors[text()]() }}>{props.caption ?? props.label}</Text>
  </Pressable>;
}

export function IconButton(props: { label: string; icon: IconName; onPress: () => void; disabled?: boolean; tone?: Tone; id?: string; selected?: boolean; size?: number }) {
  const at = place();
  const side = () => at === "toolbar" ? bar.capsule : at === "group" ? grouped.height : props.size ?? (os === "windows" ? 32 : os === "linux" ? 34 : 28);
  return <Pressable testID={props.id} accessibilityLabel={props.label} disabled={props.disabled} onPress={props.onPress} selected={props.selected}
    class={`items-center justify-center disabled:opacity-40 ${at === "toolbar" ? "active:opacity-80 focus-visible:ring-2 focus-visible:ring-ring" : at === "group" ? grouped.fill : wash}`}
    classList={{ "bg-foreground/10": !!props.selected }}
    style={{ ...(at === "toolbar" ? glass(999) : {}), width: at === "group" ? Math.max(side(), 34) : side(), height: side(),
      borderRadius: at === "toolbar" ? 999 : at === "group" ? grouped.radius : scale.round }}>
    <Icon name={props.icon} size={os === "macos" ? 15 : 16} tone={props.tone ?? "foreground"} />
  </Pressable>;
}

export function MenuButton(props: { label: string; items: () => readonly (MenuItem | false | null | undefined)[]; icon?: IconName; caption?: string;
  variant?: ButtonVariant; disabled?: boolean; iconOnly?: boolean; id?: string }) {
  let anchor: { x: number; y: number; height: number } | null = null;
  let ref: { measure(): Promise<{ bounds: { size: { height: number } }; pagePosition: { x: number; y: number } } | null> } | undefined;
  async function open() {
    const place = await ref?.measure();
    anchor = place ? { x: place.pagePosition.x, y: place.pagePosition.y, height: place.bounds.size.height } : null;
    await Menu.popup(props.items(), anchor ? { x: anchor.x, y: anchor.y + anchor.height + 4 } : undefined);
  }
  return <View ref={(node: typeof ref) => { ref = node; }}>
    <If when={props.iconOnly} else={
      <MenuTrigger label={props.label} caption={props.caption} icon={props.icon} variant={props.variant} disabled={props.disabled} id={props.id} onPress={open} />
    }><IconButton id={props.id} label={props.label} icon={props.icon ?? "more"} disabled={props.disabled} onPress={open} /></If>
  </View>;
}

function MenuTrigger(props: { label: string; caption?: string; icon?: IconName; variant?: ButtonVariant; disabled?: boolean; id?: string; onPress: () => void }) {
  const at = place();
  const primary = () => props.variant === "primary";
  const tone = (): Tone => primary() ? "inverse" : "foreground";
  const fill = () => primary() ? "bg-primary active:opacity-90" : at === "toolbar" ? "active:opacity-80" : at === "group" ? grouped.fill
    : os === "windows" ? "bg-foreground/5 border border-foreground/10 hover:bg-foreground/10" : "bg-foreground/10 hover:bg-foreground/15 active:bg-foreground/20";
  return <Pressable testID={props.id} accessibilityLabel={props.label} disabled={props.disabled} onPress={props.onPress}
    class={`flex-row items-center gap-1.5 disabled:opacity-50 focus-visible:ring-2 focus-visible:ring-ring transition-colors duration-150 ${fill()}`}
    style={{ ...(at === "toolbar" && !primary() ? glass(999) : {}),
      height: at === "toolbar" ? bar.capsule : at === "group" ? grouped.height : scale.control,
      borderRadius: at === "toolbar" ? 999 : at === "group" ? grouped.radius : scale.round,
      paddingHorizontal: at === "toolbar" ? 12 : at === "group" ? grouped.pad : os === "macos" ? 10 : 12 }}>
    <If when={props.icon}><Icon name={props.icon!} size={os === "macos" ? 13 : 16} tone={tone()} /></If>
    <Text class={os === "linux" ? "font-semibold" : "font-medium"} style={{ fontSize: os === "macos" ? 13 : 14, color: colors[tone()]() }}>{props.caption ?? props.label}</Text>
    <Icon name="chevronDown" size={12} tone={tone()} />
  </Pressable>;
}

export function Badge(props: { label: string; tone?: "ok" | "warn" | "bad" | "idle" | "info" | "plain" }) {
  const tone = () => props.tone ?? "idle";
  const dot = () => ({ ok: "bg-success", warn: "bg-warning", bad: "bg-destructive", idle: "bg-muted-foreground", info: "bg-info", plain: "" })[tone()];
  return <View class="flex-row items-center gap-1.5 rounded-full px-2 self-center" classList={{ "bg-foreground/10": tone() !== "plain", "bg-accent": tone() === "plain" }}
    style={{ height: os === "linux" ? 22 : os === "windows" ? 20 : 18 }}>
    <If when={tone() !== "plain"}><View class={dot()} style={{ width: 6, height: 6, borderRadius: 3 }} /></If>
    <Text class={tone() === "plain" ? "text-accent-foreground font-medium" : "text-foreground font-medium"} style={{ fontSize: os === "macos" ? 11 : 12 }}>{props.label}</Text>
  </View>;
}

export interface Crumb { label: string; onPress: () => void }

export function Page(props: {
  title: string; caption?: string; parents?: Crumb[]; actions?: JSX.Element; children: JSX.Element;
  switcher?: JSX.Element;
  width?: "form" | "wide" | "full";
  fixed?: boolean; footer?: JSX.Element; id?: string;
}) {
  const limit = () => props.width === "full" ? undefined : props.width === "wide" ? (os === "windows" ? 1000 : 880) : (os === "windows" ? 1000 : os === "linux" ? 640 : 680);
  const back = () => props.parents?.[props.parents.length - 1];
  const body = () => <View class="w-full self-center" style={{ maxWidth: limit(), gap: scale.gap, paddingHorizontal: os === "windows" ? scale.page : props.width === "full" ? 0 : 20,
    paddingTop: os === "windows" ? 8 : 18, paddingBottom: 28 }}>{props.children}</View>;
  const caption = () => <View class="w-full self-center" style={{ maxWidth: limit(), paddingHorizontal: 20, paddingTop: 14 }}><Label size="small" tone="muted">{props.caption}</Label></View>;
  if (os === "macos") return <MacPage {...props} back={back()} caption={props.caption ? caption() : undefined} body={body()} />;
  return <View testID={props.id} class="flex-1 min-w-0 bg-background">
    <If when={os === "linux"}>
      <TitleBar class="flex-row items-center gap-1.5 px-1.5 shrink-0 bg-muted border-b border-foreground/10" style={{ height: 47 }}>
        <View class="flex-row items-center" style={{ minWidth: 120 }}>
          <If when={back()}><IconButton label={back()!.label} icon="chevronLeft" onPress={() => back()!.onPress()} /></If>
        </View>
        <View class="flex-1 items-center justify-center">
          <If when={props.switcher} else={<Text role="header" class="text-foreground font-bold" style={{ fontSize: 15, numberOfLines: 1 }}>{props.title}</Text>}>{props.switcher}</If>
        </View>
        <View class="flex-row items-center gap-1.5 justify-end" style={{ minWidth: 120 }}>{props.actions}</View>
      </TitleBar>
    </If>
    <If when={os === "windows"}>
      <View class="shrink-0 gap-1" style={{ paddingHorizontal: scale.page, paddingTop: 28, paddingBottom: props.switcher ? 0 : 12 }}>
        <View class="flex-row items-center gap-2" style={{ minHeight: 40 }}>
          <View class="flex-1 flex-row items-center gap-2 min-w-0">
            <Each of={props.parents ?? []}>{crumb => <>
              <Pressable accessibilityLabel={crumb().label} onPress={() => crumb().onPress()} class={`rounded px-1 ${wash}`}>
                <Text class="text-muted-foreground font-semibold" style={{ fontSize: 28 }}>{crumb().label}</Text>
              </Pressable>
              <Icon name="chevronRight" size={16} tone="muted" />
            </>}</Each>
            <Text role="header" class="text-foreground font-semibold" style={{ fontSize: 28, numberOfLines: 1 }}>{props.title}</Text>
          </View>
          <View class="flex-row items-center gap-2">{props.actions}</View>
        </View>
        <If when={props.caption}><Label size="small" tone="muted">{props.caption}</Label></If>
        <If when={props.switcher}><View class="flex-row mt-2">{props.switcher}</View></If>
      </View>
    </If>
    <If when={props.caption && os !== "windows"}>
      <View class="w-full self-center" style={{ maxWidth: limit(), paddingHorizontal: 20, paddingTop: 14 }}><Label size="small" tone="muted">{props.caption}</Label></View>
    </If>
    <If when={props.fixed} else={<Scroll class="flex-1">{body()}</Scroll>}>
      <View class="flex-1 min-h-0">{props.children}</View>
    </If>
    {props.footer}
  </View>;
}

function MacPage(props: { title: string; back?: Crumb; actions?: JSX.Element; switcher?: JSX.Element; fixed?: boolean; footer?: JSX.Element; id?: string;
  caption?: JSX.Element; body: JSX.Element; children: JSX.Element }) {
  const toolbar = () => <TitleBar class="flex-row items-center gap-2 px-3 shrink-0" style={{ height: 52 }}>
    <place.Provider value="toolbar">
      <If when={props.back}><IconButton id="page-back" label={props.back!.label} icon="chevronLeft" onPress={() => props.back!.onPress()} /></If>
    </place.Provider>
    <Text role="header" class="text-foreground font-bold" style={{ fontSize: 15, numberOfLines: 1, marginLeft: props.back ? 2 : 6 }}>{props.title}</Text>
    <View class="flex-1 items-center">{props.switcher}</View>
    <View class="flex-row items-center gap-2"><place.Provider value="toolbar">{props.actions}</place.Provider></View>
  </TitleBar>;
  const edge = (): ViewStyle => ({ height: 64, backdropFilter: "blur(8px)", maskImage: "linear-gradient(to bottom, black 50%, transparent)",
    backgroundImage: `linear-gradient(to bottom, ${token("background").slice(0, 7)}E6 0%, ${token("background").slice(0, 7)}B3 55%, ${token("background").slice(0, 7)}00 100%)` });
  return <View testID={props.id} class="flex-1 min-w-0">
    <If when={props.fixed} else={<>
      <Scroll class="flex-1"><View style={{ paddingTop: 52 }}>{props.caption}{props.body}</View></Scroll>
      <View class="absolute top-0 left-0 right-0" style={{ pointerEvents: "box-none" }}>
        <View class="absolute top-0 left-0 right-0" style={{ ...edge(), pointerEvents: "none" }} />
        {toolbar()}
      </View>
    </>}>
      {toolbar()}
      {props.caption}
      <View class="flex-1 min-h-0">{props.children}</View>
    </If>
    {props.footer}
  </View>;
}

export function Switcher<Value extends string>(props: { label: string; options: { value: Value; label: string; icon?: IconName }[]; value: Value; onChange: (value: Value) => void }) {
  return <RadioGroup axis="horizontal" accessibilityLabel={props.label} class="flex-row"
    classList={{ "p-0.5 gap-0.5": os === "macos", "gap-1": os !== "macos" }} style={os === "macos" ? { ...glass(999), height: bar.capsule } : undefined}>
    <Each of={props.options}>{option => {
      const on = () => props.value === option().value;
      return <Radio checked={on()} accessibilityLabel={option().label} onChange={() => props.onChange(option().value)}
        class={`flex-row items-center justify-center gap-1.5 focus-visible:ring-2 focus-visible:ring-ring transition-colors duration-150 motion-reduce:transition-none ${on() ? "" : wash}`}
        classList={{ "bg-foreground/10": on() && (os === "macos" || os === "linux") }}
        style={{ height: os === "windows" ? 40 : os === "linux" ? 34 : bar.inner, paddingHorizontal: os === "macos" ? 14 : 12, borderRadius: os === "macos" ? 999 : scale.round }}>
        <If when={option().icon && os === "macos"}><Icon name={option().icon!} size={13} tone={on() ? "accent" : "foreground"} /></If>
        <Text class={on() || os === "linux" ? "text-foreground font-semibold" : "text-foreground"} style={{ fontSize: os === "macos" ? 13 : 14 }}>{option().label}</Text>
        <If when={on() && os === "windows"}><View class="absolute bottom-0 h-[3px] w-4 rounded-full bg-accent-foreground" /></If>
      </Radio>;
    }}</Each>
  </RadioGroup>;
}

export function Section(props: { title?: string; note?: string; actions?: JSX.Element; children: JSX.Element; id?: string;
  list?: boolean }) {
  const cards = () => os === "windows" && !props.list;
  return <View testID={props.id} style={{ gap: os === "macos" ? 6 : os === "windows" ? 8 : 10 }}>
    <If when={props.title || props.actions}>
      <View class="flex-row items-end gap-2" style={{ paddingHorizontal: os === "macos" ? 4 : 0, marginTop: os === "windows" ? 8 : 0 }}>
        <View class="flex-1 gap-0.5">
          <Text role="header" class={os === "macos" ? "text-muted-foreground font-medium" : os === "linux" ? "text-foreground font-bold" : "text-foreground font-semibold"}
            style={{ fontSize: scale.section }}>{props.title ?? ""}</Text>
          <If when={os === "linux" && props.note}><Label size="small" tone="muted">{props.note}</Label></If>
        </View>
        {props.actions}
      </View>
    </If>
    <If when={cards()} else={
      <View class="overflow-hidden bg-card border border-foreground/10" style={{ borderRadius: os === "windows" ? 4 : scale.radius }}>
        <View class="overflow-hidden"><View style={{ marginTop: -1 }}>{props.children}</View></View>
      </View>
    }>
      <View style={{ gap: 4 }}>{props.children}</View>
    </If>
    <If when={props.note && (os !== "linux" || !(props.title || props.actions))}><View style={{ paddingHorizontal: os === "macos" ? 4 : 0 }}><Label size="small" tone="muted">{props.note}</Label></View></If>
  </View>;
}

function Frame(props: { children: JSX.Element; tall?: boolean; nested?: boolean }) {
  return <>
    <If when={os !== "windows" || props.nested}>
      <View class="absolute top-0 h-px bg-foreground/10" style={{ left: os === "macos" ? scale.inset : 0, right: os === "macos" ? scale.inset : 0 }} />
    </If>
    {props.children}
  </>;
}

function RowBody(props: { icon?: IconName; title: string; subtitle?: string; subtitleTone?: Tone; trailing?: JSX.Element; disabled?: boolean; tone?: Tone; lines?: number; leading?: JSX.Element }) {
  return <>
    <If when={props.leading}>{props.leading}</If>
    <If when={props.icon && os !== "macos"}><View class="items-center" style={{ width: os === "windows" ? 20 : 16 }}><Icon name={props.icon!} size={os === "windows" ? 18 : 16} /></View></If>
    <View class="flex-1 min-w-0" style={{ gap: os === "macos" ? 1 : 2, opacity: props.disabled ? 0.5 : 1 }}>
      <Text class={props.tone === "destructive" ? "text-destructive" : props.tone === "accent" ? "text-accent-foreground font-medium" : "text-foreground"}
        style={{ fontSize: scale.body, numberOfLines: props.lines }}>{props.title}</Text>
      <If when={props.subtitle}><Text class={props.subtitleTone === "warning" ? "text-warning" : props.subtitleTone === "destructive" ? "text-destructive" : "text-muted-foreground"}
        style={{ fontSize: scale.small }}>{props.subtitle}</Text></If>
    </View>
    <If when={props.trailing}><View class="flex-row items-center gap-2 shrink-0">{props.trailing}</View></If>
  </>;
}

const rowClass = () => os === "windows" ? "bg-card border border-foreground/10 rounded" : "";
const rowPad = (tall: boolean) => ({ paddingLeft: scale.inset, paddingRight: os === "macos" ? 10 : scale.inset, paddingVertical: os === "macos" ? 7 : 8,
  minHeight: tall ? scale.tall : scale.row, gap: os === "windows" ? 16 : 12 });

export function Row(props: {
  title: string; subtitle?: string; subtitleTone?: Tone; icon?: IconName; value?: string; children?: JSX.Element; onPress?: () => void; chevron?: boolean;
  disabled?: boolean; tone?: Tone; id?: string; selected?: boolean; leading?: JSX.Element; describe?: string; onContextMenu?: () => void; nested?: boolean;
}) {
  const tall = () => !!props.subtitle || (os === "windows" && !!props.icon);
  const trailing = () => <>
    <If when={props.value !== undefined}><Text class="text-muted-foreground" style={{ fontSize: scale.body }}>{props.value}</Text></If>
    {props.children}
    <If when={props.chevron}><Icon name="chevronRight" size={os === "linux" ? 16 : 13} tone="muted" /></If>
  </>;
  return <If when={props.onPress} else={
    <View testID={props.id} class={`flex-row items-center ${rowClass()}`} classList={{ "bg-foreground/5": !!props.nested && os !== "windows" }}
      style={rowPad(tall())} onContextMenu={props.onContextMenu}>
      <Frame nested={props.nested}><RowBody icon={props.icon} title={props.title} subtitle={props.subtitle} subtitleTone={props.subtitleTone} disabled={props.disabled}
        tone={props.tone} leading={props.leading} trailing={trailing()} /></Frame>
    </View>
  }>
    <Pressable testID={props.id} accessibilityLabel={props.describe ?? [props.title, props.subtitle, props.value].filter(Boolean).join("，")} disabled={props.disabled}
      selected={props.selected} onPress={() => props.onPress?.()} onContextMenu={props.onContextMenu}
      class={`flex-row items-center ${rowClass()} ${wash}`} classList={{ "bg-accent hover:bg-accent": !!props.selected }} style={rowPad(tall())}>
      <Frame nested={props.nested}><RowBody icon={props.icon} title={props.title} subtitle={props.subtitle} subtitleTone={props.subtitleTone} disabled={props.disabled}
        tone={props.tone} leading={props.leading} trailing={trailing()} /></Frame>
    </Pressable>
  </If>;
}

function Toggle(props: { label: string; checked: boolean; onChange: (checked: boolean) => void; disabled?: boolean; on: string; off: string; id?: string }) {
  const size = { macos: { w: 32, h: 18, knob: 14, travel: "checked:translate-x-[14px]" }, windows: { w: 40, h: 20, knob: 12, travel: "checked:translate-x-[20px]" },
    linux: { w: 46, h: 26, knob: 20, travel: "checked:translate-x-[20px]" } }[os];
  return <Switch testID={props.id} accessibilityLabel={props.label} checked={props.checked} disabled={props.disabled} onChange={({ checked }) => props.onChange(checked)}
    class="flex-row items-center gap-3 rounded-full focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50"
    trackClass={`rounded-full flex-row items-center transition-colors duration-150 motion-reduce:transition-none checked:bg-primary ${os === "windows" ? "border border-foreground/60 checked:border-primary" : "bg-foreground/20"}`}
    trackStyle={{ width: size.w, height: size.h, paddingHorizontal: (size.h - size.knob) / 2 - (os === "windows" ? 1 : 0) }}
    thumbClass={`rounded-full transition-transform duration-150 motion-reduce:transition-none ${size.travel} ${os === "windows" ? "bg-foreground/80 checked:bg-primary-foreground" : "bg-white shadow-sm"}`}
    thumbStyle={{ width: size.knob, height: size.knob }}>
    <If when={os === "windows"}><Text class="text-foreground" style={{ fontSize: 14, minWidth: 14 }}>{props.checked ? props.on : props.off}</Text></If>
  </Switch>;
}

export function SwitchRow(props: { title: string; subtitle?: string; subtitleTone?: Tone; icon?: IconName; checked: boolean; onChange: (checked: boolean) => void; disabled?: boolean; id?: string; nested?: boolean }) {
  return <Row title={props.title} subtitle={props.subtitle} subtitleTone={props.subtitleTone} icon={props.icon} disabled={props.disabled} nested={props.nested}>
    <Toggle id={props.id} label={props.title} checked={props.checked} disabled={props.disabled} onChange={props.onChange} on={onOff()[0]} off={onOff()[1]} />
  </Row>;
}
let onOff = () => ["开", "关"];
export function setSwitchWords(words: () => [string, string]) { onOff = words; }

export interface Option<Value extends string> { value: Value; label: string }

export function Select<Value extends string>(props: { label: string; options: Option<Value>[]; value: Value; onChange: (value: Value) => void; disabled?: boolean; id?: string; width?: number }) {
  const current = () => props.options.find(option => option.value === props.value)?.label ?? "";
  return <BaseSelect testID={props.id} accessibilityLabel={props.label} value={props.value} disabled={props.disabled}
    items={props.options.map(option => ({ value: option.value, title: option.label }))}
    onChange={({ value }) => { if (value !== null) props.onChange(value as Value); }}
    popupClass={os === "macos" ? "p-1 shadow-lg" : "rounded-lg border border-foreground/10 bg-card p-1 shadow-lg"} popupStyle={os === "macos" ? glass(12) : undefined}
    itemClass={`text-foreground px-2.5 py-1.5 rounded-md selected:bg-primary selected:text-primary-foreground ${wash}`}
    itemStyle={{ fontSize: scale.body }}
    trigger={<View class={`flex-row items-center gap-1.5 justify-between ${os === "linux" ? wash : os === "windows" ? "bg-foreground/5 border border-foreground/10 hover:bg-foreground/10" : "bg-foreground/10 hover:bg-foreground/15"}`}
      style={{ height: os === "linux" ? 34 : scale.control, borderRadius: scale.round, paddingLeft: os === "windows" ? 11 : 8, paddingRight: os === "windows" ? 10 : 6, minWidth: props.width ?? (os === "windows" ? 140 : undefined) }}>
      <Text class={os === "linux" ? "text-muted-foreground" : "text-foreground"} style={{ fontSize: scale.body }}>{current()}</Text>
      <Icon name={os === "macos" ? "chevronsUpDown" : "chevronDown"} size={os === "macos" ? 11 : 13} tone={os === "linux" ? "muted" : "foreground"} />
    </View>} />;
}

export function SelectRow<Value extends string>(props: { title: string; subtitle?: string; icon?: IconName; options: Option<Value>[]; value: Value;
  onChange: (value: Value) => void; disabled?: boolean; id?: string; nested?: boolean }) {
  return <Row title={props.title} subtitle={props.subtitle} icon={props.icon} disabled={props.disabled} nested={props.nested}>
    <Select id={props.id} label={props.title} options={props.options} value={props.value} onChange={props.onChange} disabled={props.disabled} />
  </Row>;
}

export function Segmented<Value extends string>(props: { label: string; options: Option<Value>[]; value: Value; onChange: (value: Value) => void; disabled?: boolean; wide?: boolean }) {
  const toolbar = os === "macos" && place() !== "body";
  return <RadioGroup axis="horizontal" accessibilityLabel={props.label} class="flex-row" classList={{ "bg-foreground/10": !toolbar, "opacity-50": !!props.disabled, "flex-1": !!props.wide }}
    style={{ ...(toolbar ? glass(999) : {}), height: toolbar ? bar.capsule : undefined, borderRadius: os === "linux" ? 9 : os === "windows" ? 6 : 999,
      padding: os === "linux" ? 3 : 2, gap: os === "linux" ? 3 : 2 }}>
    <Each of={props.options}>{option => {
      const on = () => props.value === option().value;
      return <Radio checked={on()} disabled={props.disabled} accessibilityLabel={option().label} onChange={() => props.onChange(option().value)}
        class={`items-center justify-center focus-visible:ring-2 focus-visible:ring-ring transition-colors duration-150 motion-reduce:transition-none ${on() ? "" : wash}`}
        classList={{ "bg-card shadow-sm": on() && !toolbar, "bg-foreground/10": on() && toolbar, "flex-1": !!props.wide }}
        style={{ height: os === "linux" ? 30 : os === "windows" ? 28 : toolbar ? bar.inner : 24, paddingHorizontal: 12, borderRadius: os === "linux" ? 6 : os === "windows" ? 4 : 999 }}>
        <Text class={on() || os === "linux" ? "text-foreground font-semibold" : "text-foreground"} style={{ fontSize: os === "macos" ? 12 : 14 }}>{option().label}</Text>
        <If when={on() && os === "windows"}><View class="absolute bottom-0 h-[3px] w-4 rounded-full bg-accent-foreground" /></If>
      </Radio>;
    }}</Each>
  </RadioGroup>;
}

export function SegmentRow<Value extends string>(props: { title: string; subtitle?: string; icon?: IconName; options: Option<Value>[]; value: Value; onChange: (value: Value) => void; disabled?: boolean }) {
  return <Row title={props.title} subtitle={props.subtitle} icon={props.icon} disabled={props.disabled}>
    <Segmented label={props.title} options={props.options} value={props.value} onChange={props.onChange} disabled={props.disabled} />
  </Row>;
}

export function TextField(props: { label: string; value: string; onChange: (value: string) => void; placeholder?: string; onSubmit?: () => void; onBlur?: () => void;
  masked?: boolean; multiline?: boolean; mono?: boolean; invalid?: boolean; disabled?: boolean; id?: string; width?: number; height?: number; align?: "left" | "right" }) {
  return <Input testID={props.id ?? `field-${props.label}`} accessibilityLabel={props.label} value={props.value} placeholder={props.placeholder} masked={props.masked}
    autoCapitalize="none" multiline={props.multiline} readonly={props.disabled} onSubmit={props.onSubmit} onBlur={props.onBlur}
    onChange={({ value }) => props.onChange(value)}
    class={`text-foreground focus-visible:ring-2 focus-visible:ring-ring ${os === "windows" ? "bg-foreground/5 border border-foreground/10 border-b-2 focus:border-b-primary" : os === "linux" ? "bg-foreground/10" : "bg-card border border-foreground/15"} ${props.mono ? "font-mono" : ""}`}
    classList={{ "border-destructive": !!props.invalid, "ring-1 ring-destructive": !!props.invalid && os === "linux", "opacity-60": !!props.disabled }}
    style={{ height: props.multiline ? props.height ?? 120 : os === "linux" ? 34 : scale.control, borderRadius: scale.round, paddingHorizontal: os === "macos" ? 8 : 11,
      paddingVertical: props.multiline ? 8 : 0, fontSize: props.mono ? scale.body - 1 : scale.body, width: props.width, textAlign: props.align }} />;
}

export function FieldRow(props: { title: string; subtitle?: string; icon?: IconName; label?: string; value: string; onChange: (value: string) => void; onSubmit?: () => void;
  onBlur?: () => void; placeholder?: string; invalid?: boolean; error?: string; width?: number; masked?: boolean; id?: string }) {
  return <Row title={props.title} subtitle={props.error ?? props.subtitle} subtitleTone={props.error ? "destructive" : undefined} icon={props.icon}>
    <TextField id={props.id} label={props.label ?? props.title} value={props.value} onChange={props.onChange} onSubmit={props.onSubmit} onBlur={props.onBlur}
      placeholder={props.placeholder} invalid={props.invalid} width={props.width ?? 160} masked={props.masked} align={os === "macos" ? "right" : "left"} />
  </Row>;
}

export function Field(props: { label: string; help?: string; error?: string; children: JSX.Element }) {
  return <View class="gap-1.5">
    <Label size={os === "linux" ? "small" : "body"} tone={os === "linux" ? "muted" : "foreground"} weight={os === "linux" ? "bold" : "regular"}>{props.label}</Label>
    {props.children}
    <If when={props.error} else={<If when={props.help}><Label size="small" tone="muted">{props.help}</Label></If>}>
      <Text accessibilityLiveRegion="polite" class="text-destructive" style={{ fontSize: scale.small }}>{props.error}</Text>
    </If>
  </View>;
}

export function RadioList<Value extends string>(props: { label: string; options: (Option<Value> & { note?: string })[]; value: Value; onChange: (value: Value) => void }) {
  return <RadioGroup accessibilityLabel={props.label}>
    <Each of={props.options}>{option => {
      const on = () => props.value === option().value;
      return <Radio checked={on()} accessibilityLabel={option().label} onChange={() => props.onChange(option().value)}
        class={`flex-row items-center ${rowClass()} ${wash}`} style={rowPad(!!option().note)}>
        <Frame><View class="items-center justify-center rounded-full border" classList={{ "border-primary bg-primary": on(), "border-foreground/40": !on() }}
          style={{ width: os === "macos" ? 16 : 20, height: os === "macos" ? 16 : 20 }}>
          <If when={on()}><View class="rounded-full bg-white" style={{ width: os === "macos" ? 6 : 8, height: os === "macos" ? 6 : 8 }} /></If>
        </View>
        <View class="flex-1 gap-0.5">
          <Text class="text-foreground" style={{ fontSize: scale.body }}>{option().label}</Text>
          <If when={option().note}><Text class="text-muted-foreground" style={{ fontSize: scale.small }}>{option().note}</Text></If>
        </View></Frame>
      </Radio>;
    }}</Each>
  </RadioGroup>;
}

export function ActionRow(props: { title: string; subtitle?: string; icon?: IconName; label: string; onPress: () => void; variant?: ButtonVariant; disabled?: boolean; id?: string; children?: JSX.Element }) {
  return <Row title={props.title} subtitle={props.subtitle} icon={props.icon}>
    {props.children}
    <Button id={props.id} label={props.label} variant={props.variant} disabled={props.disabled} onPress={props.onPress} size={os === "macos" ? "small" : "medium"}
      describe={props.label === props.title ? props.label : spoken(props.title, props.label)} />
  </Row>;
}

export function Empty(props: { icon: IconName; title: string; body?: string; children?: JSX.Element; id?: string }) {
  return <View testID={props.id} class="items-center justify-center gap-3 py-12 px-6">
    <View class="items-center justify-center rounded-full bg-foreground/5" style={{ width: 64, height: 64 }}><Icon name={props.icon} size={28} tone="muted" /></View>
    <Label size="heading" weight="bold" class="text-center">{props.title}</Label>
    <If when={props.body}><View style={{ maxWidth: 420 }}><Label tone="muted" class="text-center">{props.body}</Label></View></If>
    <If when={props.children}><View class="flex-row gap-2 mt-2 flex-wrap justify-center">{props.children}</View></If>
  </View>;
}

export function FormDialog(props: { title: string; open: boolean; onClose: () => void; submit?: { label: string; onPress: () => void; disabled?: boolean; danger?: boolean };
  cancel: string; busy?: boolean; width?: number; children: JSX.Element; id?: string; extra?: JSX.Element }) {
  const width = () => Math.min(props.width ?? (os === "windows" ? 448 : 460), windowSize().width - 32);
  const submit = () => props.submit;
  return <BaseDialog testID={props.id} open={props.open} accessibilityLabel={props.title} animation="fade" closeOnBackdropPress={!props.busy} closeOnEscape={!props.busy}
    onOpenChange={({ open }) => { if (!open) props.onClose(); }} backdropClass="bg-black/30"
    class={`shadow-lg m-auto overflow-hidden max-h-[92%] ${os === "macos" ? "" : "bg-card border border-foreground/10"}`}
    style={{ ...(os === "macos" ? glass(22) : {}), width: width(), borderRadius: os === "linux" ? 14 : os === "windows" ? 8 : 22 }}>
    <If when={os === "linux"}>
      <View class="flex-row items-center px-1.5" style={{ height: 47 }}>
        <View style={{ minWidth: 90 }}><Button label={props.cancel} variant="secondary" disabled={props.busy} onPress={props.onClose} /></View>
        <Text role="header" class="flex-1 text-center text-foreground font-bold" style={{ fontSize: 15, numberOfLines: 1 }}>{props.title}</Text>
        <View class="items-end" style={{ minWidth: 90 }}>
          <If when={submit()}><Button id="dialog-submit" label={submit()!.label} variant={submit()!.danger ? "danger" : "primary"} disabled={submit()!.disabled} busy={props.busy} onPress={() => submit()!.onPress()} /></If>
        </View>
      </View>
    </If>
    <Scroll class="shrink">
      <View style={{ padding: os === "windows" ? 24 : os === "linux" ? 18 : 20, paddingTop: os === "linux" ? 4 : undefined, gap: os === "windows" ? 12 : 16 }}>
        <If when={os !== "linux"}><Text role="header" class="text-foreground font-semibold" style={{ fontSize: os === "windows" ? 20 : 15 }}>{props.title}</Text></If>
        {props.children}
      </View>
    </Scroll>
    <If when={os === "windows"}>
      <View class="flex-row gap-2 bg-background border-t border-foreground/10" style={{ padding: 24 }}>
        {props.extra}
        <If when={submit()}><Button id="dialog-submit" wide label={submit()!.label} variant={submit()!.danger ? "secondary" : "primary"} disabled={submit()!.disabled} busy={props.busy} onPress={() => submit()!.onPress()} /></If>
        <Button wide label={props.cancel} disabled={props.busy} onPress={props.onClose} />
      </View>
    </If>
    <If when={os === "macos"}>
      <View class="flex-row gap-2 justify-end items-center" style={{ paddingHorizontal: 20, paddingBottom: 18 }}>
        <View class="flex-1 flex-row">{props.extra}</View>
        <Button label={props.cancel} disabled={props.busy} onPress={props.onClose} />
        <If when={submit()}><Button id="dialog-submit" label={submit()!.label} variant={submit()!.danger ? "danger" : "primary"} disabled={submit()!.disabled} busy={props.busy} onPress={() => submit()!.onPress()} /></If>
      </View>
    </If>
    <If when={os === "linux" && props.extra}><View class="flex-row px-4 pb-4">{props.extra}</View></If>
  </BaseDialog>;
}

export function Notice(props: { state: ReturnType<typeof createFeedback>; undo: string; dismiss: string }) {
  const notice = () => props.state.notice();
  const inverse = os === "linux";
  return <If when={notice()}>
    <View class="absolute left-0 right-0 bottom-4 items-center" style={{ pointerEvents: "box-none" }}>
      <View class={`flex-row items-center gap-3 shadow-lg ${inverse ? "bg-foreground" : os === "macos" ? "" : "bg-card border border-foreground/10"}`}
        style={{ ...(os === "macos" ? glass(999) : {}), minHeight: os === "linux" ? 44 : 40, borderRadius: os === "linux" || os === "macos" ? 999 : 8, paddingLeft: 18, paddingRight: 6, maxWidth: 560 }}>
        <Text accessibilityLiveRegion="polite" class={inverse ? "text-background" : notice()?.error ? "text-destructive" : "text-foreground"}
          style={{ fontSize: scale.body }}>{notice()?.message}</Text>
        <If when={notice()?.undo || notice()?.error}>
          <Button size="small" variant="ghost" label={notice()?.undo ? props.undo : props.dismiss}
            onPress={() => { const undo = notice()?.undo; props.state.dismiss(); undo?.(); }} />
        </If>
        <If when={!notice()?.undo && !notice()?.error}><View style={{ width: 12 }} /></If>
      </View>
    </View>
  </If>;
}

export function Mono(props: { children: JSX.Element; size?: number }) {
  return <Text class="text-foreground font-mono" style={{ fontSize: props.size ?? scale.body - 1, userSelect: "text" }}>{props.children}</Text>;
}

export const narrow = () => windowSize().width < (os === "windows" ? 1008 : 900);
export { signal };
