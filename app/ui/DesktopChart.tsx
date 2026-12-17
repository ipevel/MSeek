import { Text, View } from "nsh";
import { Area, Line, Plot } from "nsh/base/plot";
import { Icon, Label, os } from "./Desktop";
import { spoken } from "../shared/strings/feedback";

export interface RateSample { down: number; up: number }

export function RateCard(props: { title: string; caption: string; down: string; up: string; downLabel: string; upLabel: string; samples: RateSample[]; id?: string }) {
  const rows = () => props.samples.map((sample, index) => ({ index, ...sample }));
  const top = () => Math.max(1, ...props.samples.map(sample => Math.max(sample.down, sample.up))) * 1.15;
  const chart = (height: number) => <Plot data={rows()} x="index" interactive={false} accessibilityLabel={spoken(props.title, props.caption)}
    yScale={{ type: "linear", domain: [0, top()] }} class="flex-1" style={{ height }}>
    <Area x="index" y1="down" y0={0} class="fill-primary/20 stroke-primary stroke-[1.5]" />
    <Line x="index" y="up" class={os === "macos" ? "stroke-success stroke-[1.5]" : "stroke-muted-foreground stroke-[1.5]"} />
  </Plot>;
  return <View testID={props.id} class="bg-card border border-foreground/10 shrink-0"
    style={{ borderRadius: os === "windows" ? 8 : os === "linux" ? 12 : 10, paddingHorizontal: os === "macos" ? 14 : 16, paddingVertical: 12 }}>
    <If when={os === "macos"} else={
      <View style={{ gap: 8 }}>
        <View class="flex-row items-center" style={{ gap: 14 }}>
          <Label weight="bold">{props.title}</Label>
          <View accessibilityLabel={`${props.downLabel} ${props.down}`} class="flex-row items-center gap-1">
            <Icon name="arrowDown" size={14} tone="accent" /><Text class="text-foreground tabular-nums" style={{ fontSize: 14 }}>{props.down}</Text>
          </View>
          <View accessibilityLabel={`${props.upLabel} ${props.up}`} class="flex-row items-center gap-1">
            <Icon name="arrowUp" size={14} tone="muted" /><Text class="text-muted-foreground tabular-nums" style={{ fontSize: 14 }}>{props.up}</Text>
          </View>
          <View class="flex-1" />
          <Label size="small" tone="muted">{props.caption}</Label>
        </View>
        <View class="flex-row">{chart(64)}</View>
      </View>
    }>
      <View class="flex-row items-center" style={{ gap: 18 }}>
        <View style={{ width: 150, gap: 3 }}>
          <Label size="small" tone="muted">{`${props.title} · ${props.caption}`}</Label>
          <View accessibilityLabel={`${props.downLabel} ${props.down}`} class="flex-row items-center gap-1">
            <Icon name="arrowDown" size={15} tone="accent" weight={2.2} />
            <Text class="text-accent-foreground font-bold tabular-nums" style={{ fontSize: 17 }}>{props.down}</Text>
          </View>
          <View accessibilityLabel={`${props.upLabel} ${props.up}`} class="flex-row items-center gap-1">
            <Icon name="arrowUp" size={12} tone="success" weight={2.2} />
            <Text class="text-success font-bold tabular-nums" style={{ fontSize: 13 }}>{props.up}</Text>
          </View>
        </View>
        {chart(56)}
      </View>
    </If>
  </View>;
}
