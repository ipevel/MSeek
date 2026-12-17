import { platform, Text, View } from "nsh";

const android = platform.os === "android";

export type ChipTone = "ok" | "warn" | "bad" | "plain";

export function Chip(props: { label: string; tone?: ChipTone; small?: boolean }) {
  const dot = () => ({ ok: "bg-success", warn: "bg-warning", bad: "bg-destructive", plain: "" })[props.tone ?? "plain"];
  return <View class="rounded-full bg-field flex-row items-center gap-1" classList={{ "h-5 px-2": !props.small || android, "h-4 px-1.5": !!props.small && !android }}>
    <If when={props.tone && props.tone !== "plain"}><View class={`size-1.5 rounded-full ${dot()}`} /></If>
    <Text class="font-medium" classList={{ "text-foreground text-[12px]": !props.small, "text-muted-foreground": !!props.small }}
      style={props.small ? { fontSize: android ? 11 : 10 } : undefined}>{props.label}</Text>
  </View>;
}
