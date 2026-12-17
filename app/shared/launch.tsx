import { appInfo, mount, signal, Text, View } from "nsh";
import type { JSX } from "nsh/types";
import { Action } from "../ui/Controls";
import type { MSeek } from "./api/types";
import { useBusinessLayer } from "./live";
import { samples } from "./samples";
import { say } from "./strings/feedback";

const words = {
  title: ["MSeek 无法启动", "MSeek couldn't start"],
  retry: ["重试", "Try Again"],
} as const;

export function mountOnBusinessLayer(App: () => JSX.Element, open?: () => Promise<MSeek>) {
  const ready = signal(samples || !open);
  const failure = signal<string | null>(null);
  let starting = false;
  function start() {
    if (starting) return;
    starting = true;
    failure.set(null);
    open!().then(useBusinessLayer).then(() => ready.set(true), error => {
      console.warn(`business layer unavailable: ${String(error)}`);
      if (appInfo().development) ready.set(true);
      else failure.set(error && typeof error === "object" && "message" in error ? String(error.message) : String(error));
    }).finally(() => { starting = false; });
  }
  if (!ready()) start();
  mount(() => <If when={ready()} else={
    <View class="flex-1 bg-background items-center justify-center gap-3 p-8">
      <If when={failure() !== null}>
        <Text class="text-foreground text-lg font-semibold text-center" role="header">{say(words.title)}</Text>
        <Text class="text-muted-foreground text-center">{failure()!}</Text>
        <Action label={say(words.retry)} onPress={start} />
      </If>
    </View>
  }><App /></If>);
}
