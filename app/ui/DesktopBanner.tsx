import { createMotion, Text, View } from "nsh";
import { Button, Icon, Label, os } from "./Desktop";

export function StateBar(props: { title: string; body?: string; action?: { label: string; onPress: () => void }; id?: string }) {
  const motion = createMotion({ enter: "fadeInDown", duration: 180 });
  return <If when={os === "linux"} else={
    <View testID={props.id} accessibilityLiveRegion="polite" class="flex-row items-center gap-2.5 shrink-0 bg-foreground/5 border border-foreground/10"
      style={{ ...motion.style, minHeight: 40, borderRadius: os === "windows" ? 4 : 8, paddingLeft: 14, paddingRight: 8, paddingVertical: 6 }}>
      <Icon name="info" size={16} tone="accent" />
      <View class="flex-1 flex-row items-center flex-wrap" style={{ columnGap: 8 }}>
        <Label weight="bold">{props.title}</Label>
        <If when={props.body}><Label tone="muted">{props.body}</Label></If>
      </View>
      <If when={props.action}><Button size="small" label={props.action!.label} onPress={() => props.action!.onPress()} /></If>
    </View>
  }>
    <View testID={props.id} accessibilityLiveRegion="polite" class="flex-row items-center justify-center gap-3 shrink-0 bg-accent" style={{ ...motion.style, minHeight: 46, paddingHorizontal: 12 }}>
      <Text class="text-foreground font-semibold" style={{ fontSize: 15 }}>{props.body ? `${props.title} · ${props.body}` : props.title}</Text>
      <If when={props.action}><Button label={props.action!.label} onPress={() => props.action!.onPress()} /></If>
    </View>
  </If>;
}
