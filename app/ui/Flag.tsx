import { Canvas, Text, View } from "nsh";

export type FlagCode = "HK" | "JP" | "SG" | "TW" | "US";

type Context = Parameters<NonNullable<Parameters<typeof Canvas>[0]["draw"]>>[0];

function disc(context: Context, x: number, y: number, radius: number, color: string) {
  context.beginPath();
  context.arc(x, y, radius, 0, Math.PI * 2);
  context.fillStyle = color;
  context.fill();
}

const painters: Record<FlagCode, (context: Context, s: number) => void> = {
  JP(context, s) {
    context.fillStyle = "#FFFFFF";
    context.fillRect(0, 0, s, s);
    disc(context, s / 2, s / 2, 0.205 * s, "#BC002D");
  },
  HK(context, s) {
    const red = "#DE2910";
    context.fillStyle = red;
    context.fillRect(0, 0, s, s);
    const inner = 0.0778 * s;
    const outer = 0.2758 * s;
    for (let petal = 0; petal < 5; petal++) {
      const from = ((10 + petal * 72 - 90) * Math.PI) / 180;
      const to = from + (40 * Math.PI) / 180;
      context.beginPath();
      context.arc(s / 2, s / 2, outer, from, to);
      context.arc(s / 2, s / 2, inner, to, from, true);
      context.closePath();
      context.fillStyle = "#FFFFFF";
      context.fill();
    }
    disc(context, s / 2, s / 2, 0.0707 * s, red);
  },
  SG(context, s) {
    context.fillStyle = "#FFFFFF";
    context.fillRect(0, 0, s, s);
    context.fillStyle = "#EF3340";
    context.fillRect(0, 0, s, s / 2);
    disc(context, 0.3 * s, 0.27 * s, 0.162 * s, "#FFFFFF");
    disc(context, 0.37 * s, 0.27 * s, 0.125 * s, "#EF3340");
    for (const [x, y, r] of [[0.5, 0.18, 0.038], [0.58, 0.3, 0.036], [0.46, 0.38, 0.033]]) disc(context, x * s, y * s, r * s, "#FFFFFF");
  },
  US(context, s) {
    const band = 0.077 * s;
    context.fillStyle = "#FFFFFF";
    context.fillRect(0, 0, s, s);
    context.fillStyle = "#B22234";
    for (let y = 0; y < s; y += band * 2) context.fillRect(0, y, s, band);
    context.fillStyle = "#3C3B6E";
    context.fillRect(0, 0, s * 0.5, s * 0.54);
  },
  TW(context, s) {
    context.fillStyle = "#FE0000";
    context.fillRect(0, 0, s, s);
    context.fillStyle = "#000095";
    context.fillRect(0, 0, s / 2, s / 2);
    disc(context, s / 4, s / 4, 0.106 * s, "#FFFFFF");
  },
};

export function Flag(props: { code: string; size: number; ring?: string }) {
  const painter = () => painters[props.code as FlagCode] as ((context: Context, s: number) => void) | undefined;
  return <View class="rounded-full overflow-hidden" style={{ width: props.size, height: props.size }}>
    <If when={painter()} else={<View class="flex-1 items-center justify-center bg-field">
      <Text class="text-muted-foreground font-semibold" style={{ fontSize: Math.round(props.size * 0.38) }}>{props.code}</Text>
    </View>}>
      <Canvas style={{ width: props.size, height: props.size }} draw={(context, size) => painter()!(context, size.width)} />
    </If>
    <View class="absolute inset-0 rounded-full border" style={{ borderColor: props.ring ?? "#80808052" }} />
  </View>;
}
