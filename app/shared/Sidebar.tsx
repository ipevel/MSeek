import { Text, View } from "nsh";
import { Button } from "nsh/base";
import { Menu } from "nsh/desktop";
import { Glyph, icons, Mark } from "../ui/Controls";
import { IconButton } from "../ui/Desktop";
import { feedback, type Skin } from "../ui/skin";
import { entries, type DesktopApp } from "./desktop/app";
import { shell } from "./desktop/strings";
import type { HomeState } from "./state";
import { zh } from "./zh";

function mainMenu(app: DesktopApp) {
  const look = app.settings.prefs().appearance;
  const choose = (appearance: "system" | "light" | "dark") => app.settings.save({ appearance });
  void Menu.popup([
    { label: shell.system, checked: look === "system", onSelect: () => choose("system") },
    { label: shell.light, checked: look === "light", onSelect: () => choose("light") },
    { label: shell.dark, checked: look === "dark", onSelect: () => choose("dark") },
    { type: "separator" },
    { label: shell.about, onSelect: () => app.go(5, "about") },
  ]);
}

export function Sidebar(props: { home: HomeState; skin: Skin; compact?: boolean; app?: DesktopApp;
  overlay?: boolean }) {
  const skin = props.skin;
  const rail = skin.rail;
  return <View class="flex-1" classList={{ "bg-muted": !skin.glass && !props.overlay }} style={{ paddingHorizontal: rail ? 8 : skin.fluent ? 4 : 6,
    paddingTop: skin.fluent ? 4 : 0, paddingBottom: rail ? 10 : skin.fluent ? 8 : 6, gap: skin.fluent ? 4 : 2 }}>
    <If when={rail}><View class="self-center mt-1 mb-2.5"><Mark size={36} /></View></If>
    <If when={skin.header}>
      <View class="flex-row items-center gap-2 h-[47px] mb-1" classList={{ "px-1.5": !props.compact, "justify-center": !!props.compact }}>
        <If when={!props.compact}><Mark size={24} tile /><Text class="flex-1 text-foreground font-bold">{zh.brand}</Text></If>
        <If when={props.app}><IconButton label={shell.mainMenu} icon="menu" onPress={() => mainMenu(props.app!)} /></If>
      </View>
    </If>
    <Each of={[...entries]}>{entry => {
      const active = () => props.home.tab() === entry();
      const title = () => zh.tabs[entry()];
      return <Button accessibilityLabel={title()} onPress={() => props.home.tab.set(entry())} selected={active()}
        class={`${rail ? "gap-1 justify-center" : skin.fluent ? "flex-row gap-4 px-3" : "flex-row gap-3 px-3"} items-center ${feedback}`}
        style={{ minHeight: rail ? 51 : skin.fluent ? 36 : 40, borderRadius: rail ? 10 : skin.fluent ? 4 : 6 }}
        classList={{ "mt-auto": entry() === 5, "bg-foreground/10": active(), "justify-center": !!props.compact }}>
        <If when={skin.fluent && active()}><View class="absolute left-0 h-4 w-[3px] rounded-full bg-accent-foreground" /></If>
        <Glyph path={icons[entry()]} active={rail || active()} size={rail ? 19 : skin.fluent ? 18 : 16} />
        <If when={!props.compact}><Text class={active() ? "text-foreground font-semibold" : rail ? "text-muted-foreground" : "text-foreground"}
          adjustsFontSizeToFit minimumFontScale={0.75} style={{ fontSize: rail ? 11 : 14, numberOfLines: 1 }}>{title()}</Text></If>
      </Button>;
    }}</Each>
  </View>;
}
