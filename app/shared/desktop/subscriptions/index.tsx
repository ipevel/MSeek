import { effect, keymap, signal, untracked, View } from "nsh";
import { Notice, os, type Crumb } from "../../../ui/Desktop";
import { accountStore } from "../../state/account";
import { subscriptionStore } from "../../state/subscriptions";
import { accountStrings } from "../../strings/account";
import { bilingual, common, say } from "../../strings/feedback";
import type { DesktopApp, Route } from "../app";
import { createSubscriptionsUi, sourceName } from "./controller";
import { Dialogs } from "./Dialogs";
import { SubscriptionList } from "./List";
import { NodeForm, resolveNode } from "./NodeForm";
import { ProviderPage } from "./Provider";
import { SignInPage } from "./SignIn";
import { SourcePage } from "./Source";
import { s } from "./strings";

const w = bilingual(accountStrings);
let loaded = false;

export function SubscriptionsTab(props: { app: DesktopApp }) {
  const ui = createSubscriptionsUi(props.app);
  const nav = ui.nav;
  const loading = signal(!loaded);
  if (!loaded) void subscriptionStore.load().then(() => { loaded = true; loading.set(false); });

  effect(() => {
    const request = props.app.pending();
    if (!request || (request.kind !== "import" && request.kind !== "provider" && request.kind !== "file")) return;
    untracked(() => {
      props.app.pending.set(null);
      if (request.kind === "import") void ui.openLink(request.url ? { url: request.url, name: request.name } : undefined);
      else if (request.kind === "provider") { nav.reset(); nav.push("signin", request.url || undefined); }
      else void ui.openFile(request.path);
    });
  });

  const keys = os === "macos" ? { link: "mod+n", file: "mod+o", text: "mod+shift+v" } : { link: "ctrl+l", file: "ctrl+o", text: "ctrl+shift+v" };
  keymap.bind(keys.link, () => void ui.openLink(), { when: "notEditing" });
  keymap.bind(keys.file, () => void ui.importFile(), { when: "notEditing" });
  keymap.bind(keys.text, () => ui.nodesDialog.set(true), { when: "notEditing" });

  function label(route: Route) {
    if (route.id === "root") return s.title;
    if (route.id === "source") { const row = subscriptionStore.listSubscriptions().find(item => item.id === route.arg); return row ? sourceName(row) : s.details; }
    if (route.id === "provider") return accountStore.listAccounts().find(item => item.provider.host === route.arg)?.provider.name ?? s.providers;
    if (route.id === "node") { const node = resolveNode(route.arg ?? "").node; return node ? node.name : s.node; }
    return w.login;
  }
  const crumbs = (): Crumb[] => nav.stack().slice(0, -1).map((route, index) => ({ label: label(route), onPress: () => nav.popTo(index + 1) }));

  return <View class="flex-1 min-w-0">
    <Each of={[nav.top()]} key={route => `${route.id}\u0000${route.arg ?? ""}`}>{route => {
      const page = untracked(route);
      if (page.id === "provider") return <ProviderPage ui={ui} host={page.arg ?? ""} />;
      if (page.id === "signin") return <SignInPage ui={ui} address={page.arg} />;
      if (page.id === "source") return <SourcePage ui={ui} id={page.arg ?? ""} />;
      if (page.id === "node") return <NodeForm ui={ui} arg={page.arg ?? ""} parents={crumbs()} />;
      return <SubscriptionList ui={ui} loading={loading()} />;
    }}</Each>
    <Dialogs ui={ui} />
    <Notice state={ui.feedback} undo={say(common.undo)} dismiss={say(common.dismiss)} />
  </View>;
}
