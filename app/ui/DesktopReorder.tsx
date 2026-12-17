import { batch, cleanup, PanResponder, signal, View, type JSX, type ScrollRef } from "nsh";
import type { TouchProps } from "nsh/types";
import { Button as Pressable } from "nsh/base";
import { Icon, os } from "./Desktop";

type Measurable = { measure(): Promise<{ bounds: { size: { height: number } }; pagePosition: { y: number } } | null> };

export function createScroller() {
  let view: ScrollRef | undefined;
  const offset = signal(0);
  return {
    ref: (node: ScrollRef) => { view = node; },
    onScroll: (e: { offset: { y: number } }) => offset.set(e.offset.y),
    offset: () => offset(),
    async edges() {
      const place = await (view as unknown as Measurable | undefined)?.measure();
      return place ? { top: place.pagePosition.y, bottom: place.pagePosition.y + place.bounds.size.height } : null;
    },
    by: (dy: number) => view?.scrollTo({ y: Math.max(0, offset() + dy), animated: false }),
    to: (y: number) => view?.scrollTo({ y: Math.max(0, y), animated: true }),
  };
}
export type Scroller = ReturnType<typeof createScroller>;

export function createReorder(options: { height: () => number; count: () => number; move: (from: number, to: number) => void;
  scroller?: Scroller; enabled?: () => boolean }) {
  const drag = signal<{ from: number; dy: number } | null>(null);
  let pointer = { from: 0, dy: 0, y: 0, start: 0 };
  let edges: { top: number; bottom: number } | null = null;
  let timer: ReturnType<typeof setInterval> | undefined;
  cleanup(() => clearInterval(timer));
  const zone = 48;
  const target = () => {
    const current = drag();
    return current ? Math.max(0, Math.min(options.count() - 1, current.from + Math.round(current.dy / options.height()))) : null;
  };
  function follow() {
    const scroller = options.scroller;
    if (scroller && edges) {
      const speed = pointer.y < edges.top + zone ? -Math.min(1, (edges.top + zone - pointer.y) / zone)
        : pointer.y > edges.bottom - zone ? Math.min(1, (pointer.y - (edges.bottom - zone)) / zone) : 0;
      if (speed !== 0) scroller.by(speed * 12);
    }
    drag.set({ from: pointer.from, dy: pointer.dy + (scroller?.offset() ?? 0) - pointer.start });
  }
  const stop = () => { clearInterval(timer); timer = undefined; drag.set(null); edges = null; };
  const allowed = () => options.enabled?.() !== false;
  return {
    dragging: () => drag() !== null,
    lifted: (index: number) => drag()?.from === index,
    offset: (index: number) => {
      const current = drag();
      const to = target();
      if (!current || to === null) return 0;
      if (index === current.from) return current.dy;
      if (current.from < to && index > current.from && index <= to) return -options.height();
      if (current.from > to && index >= to && index < current.from) return options.height();
      return 0;
    },
    handle: (at: () => number): TouchProps => PanResponder.create({
      onStartShouldSetPanResponder: allowed,
      onMoveShouldSetPanResponder: allowed,
      onPanResponderTerminationRequest: () => false,
      onPanResponderGrant: (_, gesture) => {
        const from = at();
        pointer = { from, dy: 0, y: gesture.y0, start: options.scroller?.offset() ?? 0 };
        drag.set({ from, dy: 0 });
        void options.scroller?.edges().then(place => { edges = place; });
        clearInterval(timer);
        timer = setInterval(follow, 16);
      },
      onPanResponderMove: (_, gesture) => {
        pointer = { ...pointer, dy: gesture.dy, y: gesture.moveY };
        follow();
      },
      onPanResponderRelease: () => {
        const to = target();
        const from = pointer.from;
        batch(() => { stop(); if (to !== null && to !== from) options.move(from, to); });
      },
      onPanResponderTerminate: stop,
    }).panHandlers,
  };
}
export type Reorder = ReturnType<typeof createReorder>;

export const tableRow = { macos: 44, windows: 46, linux: 52 }[os];

export function TableRow(props: {
  children: JSX.Element; label: string; onPress?: () => void; onContextMenu?: (e: { pagePosition: { x: number; y: number } }) => void;
  trailing?: JSX.Element; height?: number; grip?: TouchProps; gripLabel?: string; fixed?: JSX.Element; lifted?: boolean; offset?: number;
  animate?: boolean; hit?: boolean; disabled?: boolean; id?: string;
}) {
  const content = "flex-1 self-stretch flex-row items-center min-w-0";
  const gap = os === "windows" ? 10 : 12;
  return <View class="flex-row items-center bg-card transition-colors duration-150 motion-reduce:transition-none"
    classList={{ "z-10 shadow-lg": !!props.lifted, "transition-transform": !!props.animate && !props.lifted, "hover:bg-foreground/5": !!props.onPress && !props.lifted,
      "bg-accent": !!props.hit && !props.lifted }}
    style={{ height: props.height ?? tableRow, translate: [0, props.offset ?? 0], paddingRight: os === "macos" ? 8 : 10, paddingLeft: props.grip || props.fixed ? 0 : 14 }}
    onContextMenu={props.onContextMenu}>
    <If when={!props.lifted}>
      <View class="absolute top-0 h-px bg-foreground/10" style={{ left: os === "macos" ? 12 : 0, right: os === "macos" ? 12 : 0 }} />
    </If>
    <If when={props.grip || props.fixed}>
      <View class="items-center justify-center self-stretch" style={{ width: os === "macos" ? 28 : 32 }}>
        <If when={props.grip} else={<View style={{ opacity: 0.6 }}>{props.fixed}</View>}>
          <View {...props.grip!} accessibilityLabel={props.gripLabel} class="self-stretch items-center justify-center" style={{ width: 24, cursor: props.lifted ? "grabbing" : "grab" }}>
            <Icon name="grip" size={14} tone="muted" />
          </View>
        </If>
      </View>
    </If>
    <If when={props.onPress} else={<View testID={props.id} accessible accessibilityLabel={props.label} class={content} style={{ gap }}>{props.children}</View>}>
      <Pressable testID={props.id} accessibilityLabel={props.label} disabled={props.disabled} selected={!!props.hit} onPress={() => props.onPress?.()}
        class={`${content} rounded active:bg-foreground/5 focus-visible:ring-2 focus-visible:ring-ring`} style={{ gap, paddingRight: 8 }}>
        {props.children}
      </Pressable>
    </If>
    <If when={props.trailing}><View class="flex-row items-center gap-1.5 shrink-0">{props.trailing}</View></If>
  </View>;
}
