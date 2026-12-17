import { signal, View, type InputRef } from "nsh";
import { Button as Pressable, Input } from "nsh/base";
import { bar, glass, Icon, os, placeOf } from "./Desktop";
import type { IconName } from "./icons";

export function SearchField(props: { label: string; clearLabel: string; value: string; onChange: (value: string) => void; placeholder?: string;
  width?: number; id?: string; ref?: (input: InputRef) => void; icon?: IconName; mono?: boolean; onSubmit?: () => void }) {
  const focused = signal(false);
  const toolbar = os === "macos" && placeOf() !== "body";
  const height = os === "windows" ? 32 : os === "linux" ? 34 : toolbar ? bar.capsule : 26;
  return <View class={`flex-row items-center ${os === "windows" ? "bg-foreground/5 border border-foreground/10" : toolbar ? "" : "bg-foreground/10"}`}
    classList={{ "ring-2 ring-ring": focused() && os !== "windows", "border-b-primary": focused() && os === "windows", "flex-1": !props.width }}
    style={{ ...(toolbar ? glass(999) : {}), width: props.width, height, borderRadius: os === "macos" ? (toolbar ? 999 : 8) : os === "windows" ? 4 : 6,
      paddingLeft: os === "windows" ? 11 : toolbar ? 11 : 8, paddingRight: 4, gap: 6,
      borderBottomWidth: os === "windows" ? (focused() ? 2 : 1) : undefined }}>
    <If when={os !== "windows" || (props.icon && props.icon !== "search")}><Icon name={props.icon ?? "search"} size={os === "macos" ? 13 : 15} tone="muted" /></If>
    <Input testID={props.id ?? `search-${props.label}`} ref={props.ref} accessibilityLabel={props.label} value={props.value} placeholder={props.placeholder}
      autoCapitalize="none" onChange={({ value }) => props.onChange(value)} onFocus={() => focused.set(true)} onBlur={() => focused.set(false)}
      onSubmit={props.onSubmit} class={`flex-1 text-foreground bg-transparent ${props.mono ? "font-mono" : ""}`}
      style={{ height: height - 2, fontSize: (os === "macos" ? 13 : 14) - (props.mono ? 1 : 0) }} />
    <If when={props.value} else={<If when={os === "windows" && (!props.icon || props.icon === "search")}><View class="items-center justify-center" style={{ width: 24, height: 24 }}><Icon name="search" size={14} tone="muted" /></View></If>}>
      <Pressable accessibilityLabel={props.clearLabel} onPress={() => props.onChange("")}
        class="items-center justify-center rounded hover:bg-foreground/10 active:bg-foreground/15 focus-visible:ring-2 focus-visible:ring-ring" style={{ width: 22, height: 22 }}>
        <Icon name="x" size={12} tone="muted" />
      </Pressable>
    </If>
  </View>;
}
