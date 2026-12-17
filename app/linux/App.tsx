import { host, View, windowSize } from "nsh";
import { currentWindow } from "nsh/desktop";
import { TitleBar } from "nsh/base";
import { createDesktop } from "../shared/desktop/app";
import { Content, useSystem } from "../shared/desktop/Shell";
import { startDesktop } from "../shared/desktop/start";
import { HomeMap } from "../shared/Home";
import { ServerHeader } from "../shared/Servers";
import { Sidebar } from "../shared/Sidebar";
import { linux } from "../ui/skins/linux";

function App() {
  currentWindow().set({ minSize: { width: 640, height: 540 }, titleBar: { style: "hidden", height: 47 } });
  const app = createDesktop();
  useSystem(app);
  const compact = () => windowSize().width < 900;
  const side = () => compact() ? 64 : 220;
  const home = () => app.home.tab() === 0 && !host.params.gallery;
  return <View class="flex-1 flex-row bg-background">
    <If when={home()}><HomeMap app={app} skin={linux} lead={side() + 1} top={48} /></If>
    <View class="border-r border-foreground/10" classList={{ "bg-muted/90": home() }} style={{ width: side() }}>
      <Sidebar home={app.home} skin={linux} compact={compact()} app={app} overlay={home()} />
    </View>
    <View class="flex-1 min-w-0" style={home() ? { pointerEvents: "box-none" } : undefined}>
      <If when={home()}>
        <TitleBar class="h-[47px] bg-muted/90 border-b border-foreground/10"><ServerHeader home={app.home} header /></TitleBar>
      </If>
      <Content app={app} skin={linux} />
    </View>
  </View>;
}

startDesktop(App);
