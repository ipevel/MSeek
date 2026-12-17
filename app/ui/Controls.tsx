import { Canvas, createMotion, effect, Path2D, Text, token, View } from "nsh";
import { Button } from "nsh/base";
import { say } from "../shared/strings/feedback";
import { Badge } from "./Desktop";
import { feedback, type Skin } from "./skin";
import { Flag } from "./Flag";
import { icons } from "./tabIcons";

export { icons };

export const markPath = "M15.56 54.92L15.56 34.01Q15.56 32.042 17.036 30.566L30.566 17.036Q32.042 15.56 34.01 15.56L65.99 15.56Q67.958 15.56 69.434 17.036L83.456 31.058Q85.178 32.78 82.718 32.78L62.054 32.78Q59.348 32.78 57.134 34.871L39.176 52.829Q37.085 54.92 34.256 54.92ZM84.44 45.08L84.44 65.99Q84.44 67.958 82.964 69.434L69.434 82.964Q67.958 84.44 65.99 84.44L34.01 84.44Q32.042 84.44 30.566 82.964L16.544 68.942Q14.822 67.22 17.282 67.22L37.946 67.22Q40.652 67.22 42.866 65.129L60.824 47.171Q62.915 45.08 65.744 45.08Z";

export function Mark(props: { size: number; tile?: boolean }) {
  return <Canvas classList={{ "bg-primary rounded-md": !!props.tile }} style={{ width: props.size, height: props.size }} draw={(context, size) => {
    context.scale(size.width / 100, size.height / 100);
    context.fillStyle = token(props.tile ? "primary-foreground" : "foreground");
    context.fill(new Path2D(markPath));
  }} />;
}

export function Glyph(props: { path: string; active?: boolean; size?: number; color?: string; weight?: number; fill?: boolean; box?: number }) {
  return <Canvas style={{ width: props.size ?? 18, height: props.size ?? 18 }} draw={(context, size) => {
    const box = props.box ?? 24;
    context.scale(size.width / box, size.height / box);
    const color = props.color ?? token(props.active ? "accent-foreground" : "foreground");
    if (props.fill) {
      context.fillStyle = color;
      context.fill(new Path2D(props.path));
      return;
    }
    context.strokeStyle = color;
    context.lineWidth = props.weight ?? 1.8;
    context.lineJoin = "round";
    context.lineCap = "round";
    context.stroke(new Path2D(props.path));
  }} />;
}

export function Action(props: { label: string; onPress: () => void; disabled?: boolean; icon?: string }) {
  return <Button accessibilityLabel={props.label} onPress={props.onPress} disabled={props.disabled}
    android={{ ripple: {} }} class={`px-3 min-h-8 android:min-h-12 justify-center rounded-lg ${feedback}`}>
    <If when={props.icon} else={<Text class="text-accent-foreground font-medium">{props.label}</Text>}>
      <Glyph path={props.icon!} />
    </If>
  </Button>;
}

export function Status(props: { label: string; tone: string; skin: Skin; busy: boolean; protected: boolean; failed: boolean }) {
  const skin = props.skin;
  const motion = createMotion();
  effect(() => {
    if (props.busy) motion.play("spin");
    else motion.reset();
  });
  function path() {
    if (props.busy) return "M12 3a9 9 0 1 1-9 9";
    if (props.protected) return icons[0] + " M8.5 12l2.5 2.5 4.5-5";
    if (skin.rail) return icons[0] + " M4 4l16 16";
    if (skin.mobile) return icons[0] + " M9.5 9.5l5 5 M14.5 9.5l-5 5";
    return props.failed ? "M12 21a9 9 0 1 0 0-18a9 9 0 1 0 0 18 M9 9l6 6 M15 9l-6 6" : icons[0];
  }
  return <View class="flex-row items-center gap-2.5 self-start">
    <View style={motion.style}><Glyph path={path()} color={props.tone} size={skin.mobile ? 32 : skin.title} /></View>
    <Text class={skin.header ? "font-extrabold" : skin.rail ? "font-bold" : "font-semibold"} style={{ color: props.tone, fontSize: skin.title }}>{props.label}</Text>
  </View>;
}

export function NodeRow(props: {
  skin: Skin; name: string; detail?: string; latency?: number | null; timeout: string; selected?: boolean; flag?: string; glyph?: string;
  expanded?: boolean; inset?: number; disabled?: boolean; stacked?: boolean; trailing?: string; onPress: () => void; onContextMenu?: (at: { x: number; y: number }) => void;
  onToggle?: () => void; toggleLabel?: string;
  chosenLabel?: string;
}) {
  const tag = () => props.chosenLabel ?? say(["已选", "Selected"]);
  const badge = () => <If when={props.selected}>
    <If when={props.skin.mobile} else={<Badge label={tag()} tone="ok" />}>
      <View class="rounded-full bg-foreground/10 flex-row items-center gap-1 px-1.5" style={{ height: 16 }}>
        <View class="rounded-full bg-success" style={{ width: 6, height: 6 }} />
        <Text class="text-muted-foreground font-medium" style={{ fontSize: 10 }}>{tag()}</Text>
      </View>
    </If>
  </If>;
  const delay = () => props.latency === null ? props.timeout : props.latency === undefined ? "" : `${props.latency} ms`;
  const tone = () => props.latency === null || (props.latency ?? 0) > 300 ? "text-destructive" : (props.latency ?? 0) >= 100 ? "text-warning" : "text-success";
  const chevron = () => <Glyph size={12} path={props.expanded ? "M6 9l6 6 6-6" : "M9 6l6 6-6 6"} color={token("muted-foreground")} weight={2} />;
  const row = (inset: number, lead: boolean) => <Button accessibilityLabel={[props.name, props.detail, props.trailing, delay()].filter(Boolean).join("，")}
    selected={props.selected} expanded={props.onToggle ? undefined : props.expanded} disabled={props.disabled} onPress={props.onPress} android={{ ripple: {} }}
    onContextMenu={event => props.onContextMenu?.(event.pagePosition)}
    class={`flex-row items-center rounded-md gap-2 pr-2 ${feedback}`} classList={{ "flex-1": !lead }}
    style={{ minHeight: props.stacked ? props.skin.row + 6 : props.skin.row, paddingLeft: inset }}>
    <If when={lead}>
      <View class="items-center" style={{ width: 14 }}>
        <If when={props.expanded !== undefined}>{chevron()}</If>
      </View>
    </If>
    <If when={props.flag}><Flag code={props.flag!} size={18} /></If>
    <If when={props.glyph}><View class="items-center justify-center rounded-md bg-primary" style={{ width: 20, height: 20 }}><Glyph size={13} path={props.glyph!} color={token("primary-foreground")} weight={2} /></View></If>
    <If when={props.stacked} else={<>
      <Text class="text-foreground font-medium shrink line-clamp-1" style={{ fontSize: props.skin.header ? 14 : 13 }}>{props.name}</Text>
      {badge()}
      <Text class="text-muted-foreground flex-1" style={{ fontSize: props.skin.header ? 13 : 11 }}>{props.detail ?? ""}</Text>
    </>}>
      <View class="flex-1 gap-0.5">
        <View class="flex-row items-center gap-1.5">
          <Text class="text-foreground shrink line-clamp-1" style={{ fontSize: props.skin.header ? 14 : 13 }}>{props.name}</Text>
          {badge()}
        </View>
        <Text class="text-muted-foreground" style={{ fontSize: props.skin.header ? 12 : 11 }}>{props.detail ?? ""}</Text>
      </View>
    </If>
    <If when={props.trailing}><Text class="text-muted-foreground" style={{ fontSize: props.skin.header ? 13 : 12 }}>{props.trailing}</Text></If>
    <Text class={`${tone()} font-medium`} style={{ fontSize: props.skin.header ? 13 : 12 }}>{delay()}</Text>
  </Button>;
  return <If when={props.onToggle} else={row(6 + (props.inset ?? 0), true)}>
    <View class="flex-row items-stretch gap-0.5" style={{ paddingLeft: props.inset ?? 0 }}>
      <Button accessibilityLabel={props.toggleLabel ?? props.name} expanded={props.expanded} onPress={() => props.onToggle?.()} android={{ ripple: {} }}
        class={`items-center justify-center rounded-md ${feedback}`} style={{ width: 22 }}>{chevron()}</Button>
      {row(4, false)}
    </View>
  </If>;
}
