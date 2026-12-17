import { View } from "nsh";
import { Cell, CollapsingPage, Group, RadioMark, Toggle } from "../../ui/Mobile";
import { feel } from "../../ui/feel";
import { type PerAppMode, perAppStore } from "../state/apps";
import { bilingual } from "../strings/feedback";

const t = bilingual({
  zh: {
    title: "分应用代理",
    modes: { all: "全部应用", only: "仅所选应用", except: "所选应用以外" } as Record<string, string>,
    note: "改动在重新连接后生效。MSeek 自己的连接始终不经过隧道。",
    apps: "应用", picked: (count: number) => `应用 · 已选 ${count} 个`, system: "显示系统应用",
    summary: { all: "全部应用", only: (count: number) => `仅 ${count} 个应用`, except: (count: number) => `${count} 个应用以外` },
  },
  en: {
    title: "Per-App Proxy",
    modes: { all: "All Apps", only: "Only Chosen Apps", except: "All but Chosen Apps" },
    note: "A change applies once the tunnel reconnects. MSeek's own connections never go through it.",
    apps: "Apps", picked: (count: number) => `Apps · ${count} chosen`, system: "Show System Apps",
    summary: { all: "All apps", only: (count: number) => `Only ${count} apps`, except: (count: number) => `All but ${count} apps` },
  },
});

export const perAppSummary = () => {
  const mode = perAppStore.mode();
  return mode === "all" ? t.summary.all : t.summary[mode](perAppStore.picked().length);
};

export function PerAppPage(props: { back: () => void; bottom: number }) {
  const store = perAppStore;
  const modes: PerAppMode[] = ["all", "only", "except"];
  return <View class="flex-1 bg-background">
    <CollapsingPage title={t.title} back={props.back} bottom={props.bottom}>
      <Group note={t.note}>
        <Each of={modes}>{(mode, index) =>
          <Cell title={t.modes[mode()]} divider={index() > 0} selected={store.mode() === mode()}
            mark={<RadioMark checked={store.mode() === mode()} />} onPress={() => { feel.select(); store.setMode(mode()); }} />
        }</Each>
      </Group>
      <If when={store.mode() !== "all"}>
        <Group>
          <Cell title={t.system} trailing={<Toggle checked={store.system()} label={t.system} onChange={on => store.showSystem(on)} />} />
        </Group>
        <Group title={store.picked().length ? t.picked(store.picked().length) : t.apps}>
          <Each of={store.apps()} key={app => app.id}>{(app, index) => {
            const on = () => store.picked().includes(app().id);
            return <Cell title={app().name} note={app().id} divider={index() > 0} selected={on()}
              mark={<RadioMark checked={on()} multiple />} onPress={() => { feel.select(); store.toggle(app().id); }} />;
          }}</Each>
        </Group>
      </If>
    </CollapsingPage>
  </View>;
}
