import { effect, safeArea, Text, token, View, type JSX } from "nsh";
import { BackHandler } from "nsh/mobile";
import { Glyph, icons } from "../../ui/Controls";
import { floating, NavigationRail, PaneSelection, type RailItem } from "../../ui/Material";
import { DetailRoot, Surface } from "../../ui/Mobile";
import { LiveGroupPage, LiveNodes } from "../home/LiveNodes";
import { MobileNodes, NodeGroupPage } from "../home/MobileNodes";
import type { HomeState } from "../state";
import { say } from "../strings/feedback";
import { zh } from "../zh";
import { detailWidth, listWidth, paneGap, panelGap, railWidth, type WindowLayout } from "./layout";
import type { Choice } from "../../ui/Mobile";

const words = {
  navigation: ["主导航", "Navigation"],
  rules: ["选择一个分流方案查看它的规则", "Choose a routing plan to see its rules"],
  subscriptions: ["选择一个订阅或服务商查看详情", "Choose a subscription or provider to see its details"],
  settings: ["选择一项设置", "Choose a setting"],
} as const;

const gear = icons[5].replace(/^M12 15a3 3 0 1 0 0-6a3 3 0 1 0 0 6 /, "");
const selected: Record<number, RailItem["selected"]> = {
  0: { fill: icons[0] },
  1: { stroke: "M6 3v12 M18 9a9 9 0 0 1-9 9", fill: "M21 6a3 3 0 1 1-6 0a3 3 0 1 1 6 0z M9 18a3 3 0 1 1-6 0a3 3 0 1 1 6 0z" },
  4: { stroke: icons[4] },
  5: { fill: `${gear} M12 16.2a4.2 4.2 0 1 0 0-8.4a4.2 4.2 0 1 0 0 8.4`, evenodd: true },
};
export const railItems = (tabs: number[]): RailItem[] => tabs.map(index => ({ title: zh.tabs[index], outline: icons[index], selected: selected[index] ?? { stroke: icons[index] } }));

export const contentStart = (layout: WindowLayout) => layout.rail ? railWidth + safeArea().left : 0;

export function AdaptiveFrame(props: {
  layout: WindowLayout | null; tab: number; tabs: number[]; select: (index: number) => void;
  list: () => JSX.Element;
  picked: () => string | null; pick: (title: string) => void;
  children: JSX.Element;
}) {
  return <If when={props.layout} else={<View class="flex-1">{props.children}</View>}>
    <Frame {...props} layout={props.layout!} />
  </If>;
}

function Frame(props: Parameters<typeof AdaptiveFrame>[0] & { layout: WindowLayout }) {
  const split = () => props.layout.panes && props.tab !== 0;
  const listSize = () => props.layout.split !== null ? props.layout.split - contentStart(props.layout) : listWidth;
  return <View class="flex-1 flex-row bg-background">
    <If when={props.layout.rail}>
      <NavigationRail testID="phone-rail" label={say(words.navigation)} items={railItems(props.tabs)} selected={Math.max(0, props.tabs.indexOf(props.tab))}
        onChange={index => props.select(index)} top={safeArea().top} left={safeArea().left} />
    </If>
    <If when={split()}>
      <View class="h-full" style={{ width: listSize() }}>
        <PaneSelection.Provider value={{ chosen: props.picked, choose: props.pick }}>{props.list()}</PaneSelection.Provider>
      </View>
      <If when={props.layout.split === null}><View style={{ width: paneGap }} /></If>
    </If>
    <View class="flex-1 h-full" style={{ maxWidth: split() ? detailWidth : undefined, paddingRight: props.tab === 0 ? 0 : safeArea().right }}>
      {props.children}
    </View>
  </View>;
}

export function DetailPlaceholder(props: { tab: number }) {
  const text = () => say(props.tab === 1 ? words.rules : props.tab === 4 ? words.subscriptions : words.settings);
  return <View class="flex-1 items-center justify-center gap-4 px-8 bg-background">
    <View class="size-[72px] rounded-full bg-list items-center justify-center">
      <Glyph path={icons[props.tab] ?? icons[5]} size={32} weight={1.8} color={token("muted-foreground")} />
    </View>
    <Text class="text-muted-foreground text-[16px] leading-6 text-center max-w-[320px]">{text()}</Text>
  </View>;
}

export function NodePanel(props: {
  home: HomeState; width: number; top: number; bottom: number; group: () => number | string | null; open: (group: number | string | null) => void;
  choose: (request: Choice) => void; subscriptions: () => void;
}) {
  const home = props.home;
  const close = () => props.open(null);
  effect(() => { if (props.group() !== null) BackHandler.on("press", () => { close(); return true; }); });
  return <View testID="node-panel" class="absolute overflow-hidden" style={{ ...floating(28), left: panelGap, top: props.top, bottom: props.bottom, width: props.width }}>
    <View class="absolute left-0 right-0 bottom-0" style={{ top: -safeArea().top }}>
      <Surface.Provider value="glass">
        <If when={home.isLive()} else={
          <If when={typeof props.group() === "number"} else={
            <DetailRoot.Provider value={() => true}>
              <MobileNodes home={home} back={() => {}} bottom={16} choose={props.choose} subscriptions={props.subscriptions} openGroup={group => props.open(group)} />
            </DetailRoot.Provider>
          }>
            <NodeGroupPage home={home} group={props.group() as number} back={close} bottom={16} />
          </If>
        }>
          <If when={typeof props.group() === "string"} else={
            <DetailRoot.Provider value={() => true}><LiveNodes home={home} back={() => {}} bottom={16} openGroup={name => props.open(name)} /></DetailRoot.Provider>
          }>
            <LiveGroupPage home={home} name={props.group() as string} back={close} bottom={16} />
          </If>
        </If>
      </Surface.Provider>
    </View>
  </View>;
}

export function panelRoom(layout: WindowLayout) {
  const lead = layout.split !== null ? layout.split - contentStart(layout) : (layout.short ? 320 : listWidth) + 2 * panelGap;
  return { lead, width: lead - 2 * panelGap };
}
