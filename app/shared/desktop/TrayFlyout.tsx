import { Text, token, View } from "nsh";
import { Window } from "nsh/desktop";
import { Mark, Status } from "../../ui/Controls";
import { Button, IconButton, Label, Segmented } from "../../ui/Desktop";
import { windows as skin } from "../../ui/skins/windows";
import type { Mode } from "../state";
import { zh } from "../zh";
import type { DesktopApp } from "./app";
import { shell } from "./strings";

const size = { width: 320, height: 214 };

export function openTrayFlyout(app: DesktopApp, at: { origin: { x: number; y: number }; size: { width: number; height: number } } | null, show: () => void) {
  const x = at ? Math.round(at.origin.x + at.size.width / 2 - size.width / 2) : undefined;
  const y = at ? Math.round(at.origin.y - size.height - 12) : undefined;
  Window.open(() => <Flyout app={app} show={show} />, {
    id: "tray-flyout", kind: "popup", frame: "none", backdrop: "popover", closeOnBlur: true, closeOnEscape: true, taskbar: false, resizable: false,
    level: "floating", defaultSize: size, defaultPosition: x !== undefined && y !== undefined ? { x, y } : "center",
  });
}

function Flyout(props: { app: DesktopApp; show: () => void }) {
  const home = props.app.home;
  const phase = () => home.phase();
  const on = () => phase() === "on";
  const busy = () => phase() === "connecting" || phase() === "disconnecting";
  const tone = () => token(on() ? "success" : busy() ? "info" : "destructive").slice(0, 7);
  const detail = () => home.mode() === "smart" ? shell.byRules : home.mode() === "direct" ? shell.direct : `${home.node().region.name} · ${home.node().name}`;
  const open = () => { Window.get("tray-flyout")?.close(); props.show(); };
  return <View class="flex-1 bg-card/80 p-4 gap-3">
    <View class="flex-row items-center gap-2">
      <Mark size={16} tile />
      <Text class="flex-1 text-foreground" style={{ fontSize: 12 }}>{zh.brand}</Text>
      <Label size="small" tone={on() ? "success" : "muted"}>{zh.title[phase()]}</Label>
    </View>
    <View class="gap-0.5">
      <Status label={on() && home.mode() === "direct" ? zh.modes.direct : zh.title[phase()]} tone={tone()} skin={skin} busy={busy()} protected={on()} failed={phase() === "failed"} />
      <Label size="small" tone="muted">{on() || phase() === "connecting" ? detail() : zh.unprotected}</Label>
    </View>
    <Segmented wide label={zh.mode} options={(Object.keys(zh.modes) as Mode[]).map(mode => ({ value: mode, label: zh.modes[mode] }))}
      value={home.mode()} onChange={mode => home.mode.set(mode)} />
    <View class="flex-row items-center gap-2">
      <View class="flex-1"><Button wide variant={on() ? "stop" : "primary"} icon="power" label={on() ? shell.disconnect : zh.action[phase()]}
        disabled={phase() === "disconnecting"} onPress={home.activate} /></View>
      <IconButton label={shell.showWindow} icon="external" onPress={open} />
      <IconButton label={zh.tabs[5]} icon="gear" onPress={() => { props.app.go(5); open(); }} />
    </View>
  </View>;
}
