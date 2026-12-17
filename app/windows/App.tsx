import { host, signal, Text, View, windowSize } from "nsh";
import { currentWindow } from "nsh/desktop";
import { TitleBar } from "nsh/base";
import { createDesktop } from "../shared/desktop/app";
import { Content, useSystem } from "../shared/desktop/Shell";
import { startDesktop } from "../shared/desktop/start";
import { HomeMap } from "../shared/Home";
import { shell } from "../shared/desktop/strings";
import { Sidebar } from "../shared/Sidebar";
import { zh } from "../shared/zh";
import { Mark } from "../ui/Controls";
import { IconButton } from "../ui/Desktop";
import { windows } from "../ui/skins/windows";

function NavigationView() {
  currentWindow().set({ minSize: { width: 640, height: 540 }, backdrop: "window", titleBar: { style: "hidden", height: 48 } });
  const app = createDesktop();
  useSystem(app);
  const toggled = signal(false);
  const compact = () => (windowSize().width < 1008) !== toggled();
  const pane = () => compact() ? 52 : 216;
  const home = () => app.home.tab() === 0 && !host.params.gallery;
  const blur = { backdropFilter: "blur(30px) saturate(1.2)" };
  return <View class="flex-1 bg-muted">
    <If when={home()}><HomeMap app={app} skin={windows} lead={pane()} top={48} /></If>
    <TitleBar class="flex-row items-center gap-1 h-12 px-1" classList={{ "bg-muted/80": home() }} style={home() ? blur : undefined}>
      <IconButton label={shell.back} icon="chevronLeft" disabled={!app.canGoBack()} onPress={app.back} />
      <IconButton label={shell.toggleSidebar} icon="menu" onPress={() => toggled.set(!toggled())} />
      <View class="ml-2 mr-1"><Mark size={16} tile /></View>
      <Text class="text-foreground text-xs">{zh.brand}</Text>
    </TitleBar>
    <View class="flex-1 flex-row">
      <View classList={{ "bg-muted/80": home() }} style={{ width: pane(), ...(home() ? blur : {}) }}>
        <Sidebar home={app.home} skin={windows} compact={compact()} app={app} overlay={home()} />
      </View>
      <View class="flex-1 min-w-0" classList={{ "rounded-tl-lg overflow-hidden border-t border-l border-foreground/10 bg-background": !home() }}
        style={home() ? { pointerEvents: "box-none" } : undefined}><Content app={app} skin={windows} /></View>
    </View>
  </View>;
}

startDesktop(NavigationView);
