import { cleanup, platform, signal, Text, View } from "nsh";
import { Button } from "nsh/base";
import { AlertDialog, Progress } from "nsh/base";
import { common, translate, type Language } from "../shared/strings/feedback";
import { Action } from "./Controls";
import type { Skin } from "./skin";

export async function confirmAction(language: Language, title: string, description: string, label: string, destructive = true) {
  const result = await AlertDialog.show({ title, description, closeOnEscape: true, closeOnBackdropPress: false,
    actions: [{ id: "cancel", label: translate(language, common.cancel), role: "cancel" },
      { id: "confirm", label, role: destructive ? "destructive" : "default" }] });
  return result.action === "confirm";
}

type Notice = { message: string; undo?: () => void; error?: boolean; busy?: boolean };

export function createFeedback() {
  const notice = signal<Notice | null>(null);
  let timer: ReturnType<typeof setTimeout>;
  cleanup(() => clearTimeout(timer));
  function dismiss() {
    clearTimeout(timer);
    notice.set(null);
  }
  function show(next: Notice) {
    clearTimeout(timer);
    notice.set(next);
    if (!next.error && !next.busy) timer = setTimeout(dismiss, next.undo ? 8000 : 2000);
  }
  return { notice, show, dismiss };
}

export function Feedback(props: { skin: Skin; state: ReturnType<typeof createFeedback>; language: Language }) {
  const { notice, dismiss } = props.state;
  const inverse = !!props.skin.mobile || !!props.skin.header;
  if (platform.os === "android" && props.skin.mobile) return <Snackbar {...props} />;
  return <If when={notice()}>
    <View class={`mx-3 mb-3 px-4 py-2 gap-2 ${inverse ? "bg-foreground" : "bg-card border border-border"}`}
      style={{ borderRadius: props.skin.mobile ? 8 : props.skin.control, glassEffect: props.skin.glass ? "regular" : undefined }}>
      <View class="flex-row gap-2 items-center">
        <Text accessibilityLiveRegion="polite" class={`flex-1 ${inverse ? "text-background" : notice()?.error ? "text-destructive" : "text-foreground"}`}>{notice()?.message}</Text>
        <If when={notice()?.undo || notice()?.error}>
          <View class="rounded-full bg-card"><Action label={translate(props.language, notice()?.undo ? common.undo : common.dismiss)}
            onPress={() => { const undo = notice()?.undo; dismiss(); undo?.(); }} /></View>
        </If>
      </View>
      <If when={notice()?.busy}><Progress indeterminate accessibilityLabel={notice()?.message} trackClass="h-1 bg-muted" indicatorClass="h-1 w-1/3 bg-primary" /></If>
    </View>
  </If>;
}

function Snackbar(props: { state: ReturnType<typeof createFeedback>; language: Language }) {
  const { notice, dismiss } = props.state;
  return <If when={notice()}>
    <View class="mx-3 mb-3 min-h-12 rounded-[4px] bg-foreground overflow-hidden" android={{ elevation: 3 }}>
      <View class="flex-row items-center gap-2 pl-4 pr-2 py-1 min-h-12">
        <Text accessibilityLiveRegion="polite" class="flex-1 text-background text-[14px] leading-5 py-2">{notice()?.message}</Text>
        <If when={notice()?.undo || notice()?.error}>
          <Button accessibilityLabel={translate(props.language, notice()?.undo ? common.undo : common.dismiss)} android={{ ripple: {} }}
            onPress={() => { const undo = notice()?.undo; dismiss(); undo?.(); }} class="h-10 px-3 rounded-full items-center justify-center">
            <Text class="text-accent text-[14px] font-medium">{translate(props.language, notice()?.undo ? common.undo : common.dismiss)}</Text>
          </Button>
        </If>
      </View>
      <If when={notice()?.busy}><Progress indeterminate accessibilityLabel={notice()?.message} trackClass="h-1 bg-muted" indicatorClass="h-1 w-1/3 bg-primary" /></If>
    </View>
  </If>;
}
