import { AnimatedValue, Canvas, cleanup, Path2D, reduceMotion, token } from "nsh";
import type { Skin } from "../ui/skin";
import type { Region } from "./fixtures/home";
import { mapFocus, placed, standing } from "./geo";
import { land } from "./fixtures/land";
import { knownPlace, localPoint } from "./state/place";
import type { HomeState } from "./state";
import { say, spoken } from "./strings/feedback";
import { zh } from "./zh";

export interface MapRoom { left: number; top: number; right: number; bottom: number }

let parsedLand: Path2D[] | undefined;
const landShapes = () => parsedLand ??= land.map(data => new Path2D(data));

export function ExitMap(props: { home: HomeState; skin: Skin; tone: string; waiting?: boolean;
  inset?: number; top?: number;
  trailing?: number;
  room?: MapRoom | null }) {
  const skin = props.skin;
  const shapes = landShapes();
  const horizontal = new AnimatedValue(0);
  const vertical = new AnimatedValue(0);
  let timer: ReturnType<typeof setTimeout>;
  cleanup(() => clearTimeout(timer));
  function recenter() {
    timer = setTimeout(() => {
      const duration = reduceMotion() ? 0 : 700;
      horizontal.timing(0, { duration });
      vertical.timing(0, { duration });
    }, 5000);
  }
  const home = props.home;
  let rested: readonly number[] | null = null;
  const carrying = () => (home.phase() === "on" || home.phase() === "connecting") && !home.bypass() && !props.waiting;
  const lit = (): Region[] => (!carrying() || home.phase() !== "on" ? [] : home.mode() === "smart" ? home.exits() : [home.node().region])
    .filter(region => placed(region.point));
  const count = (region: Region) => home.nodes().filter(server => server.region === region).length;
  const label = () => {
    if (!carrying()) { const place = knownPlace(); return place?.city[0] ? spoken(zh.map, say(place.city)) : zh.map; }
    return lit().map(region => zh.mapRegion(region.name, count(region))).join("；") || zh.map;
  };
  return <Canvas class="absolute inset-0 bg-sea" accessibilityLabel={label()}
    pan={{ x: horizontal, y: vertical }} onPanStart={() => clearTimeout(timer)} onPanEnd={recenter}
    draw={(context, size) => {
      const zoom = skin.mapZoom * 1.4;
      const exits = lit();
      const others = exits.map(region => region.point), local = localPoint().point;
      const focus = mapFocus(carrying(), home.node().region.point, local, { exits: others, last: rested, regions: home.regions().map(region => region.point) });
      rested = standing(carrying(), home.node().region.point, local, others) ?? rested;
      const inset = props.inset ?? 0;
      const top = props.top ?? 0;
      const room = props.room && props.room.right > props.room.left && props.room.bottom > props.room.top ? props.room : null;
      const centerX = room ? (room.left + room.right) / 2 : inset + (size.width - inset - (props.trailing ?? 0)) / 2;
      const centerY = room ? (room.top + room.bottom) / 2 : top + Math.max(140, (120 + (size.height - top - 190)) / 2);
      context.save();
      context.translate(horizontal, vertical);
      context.save();
      context.translate(centerX - focus[0] * zoom, centerY - focus[1] * zoom);
      context.scale(zoom, zoom);
      const base = token("land");
      context.strokeStyle = token("boundary");
      context.lineWidth = 0.8 / zoom;
      for (let index = 0; index < shapes.length; index++) {
        context.fillStyle = base;
        context.fill(shapes[index]);
        context.stroke(shapes[index]);
      }
      function dot(point: readonly number[], radius: number, color: string) {
        context.beginPath();
        context.arc(point[0], point[1], radius / zoom, 0, Math.PI * 2);
        context.fillStyle = color;
        context.fill();
      }
      for (const region of home.regions()) {
        if (!placed(region.point)) continue;
        if (exits.includes(region)) {
          dot(region.point, 14, props.tone + "30");
          dot(region.point, 6.5, token("primary-foreground"));
          dot(region.point, 4.5, props.tone);
        } else dot(region.point, 3.5, token("node-dot"));
      }
      const here = localPoint().point;
      if (!carrying() && placed(here)) {
        dot(here, 12, token("primary") + "30");
        dot(here, 6, token("primary-foreground"));
        dot(here, 4, token("primary"));
      }
      context.restore();
      context.font = `600 ${skin.header ? 13 : 12}px system-ui`;
      for (const region of exits) {
        const x = centerX + (region.point[0] - focus[0]) * zoom;
        const y = centerY + (region.point[1] - focus[1]) * zoom;
        const viaRegion = home.isLive() ? home.regionsChosen().includes(region)
          : home.mode() === "global" ? home.chosenRegion() === region.index : [0, 1, 2, 3].some(group => home.chosenRegion(group) === region.index);
        const fixed = (home.mode() === "smart" ? home.groupNodes() : [home.node()]).find(server => server.region === region);
        const text = viaRegion || !fixed ? `${region.name} · ${zh.count(count(region))}` : fixed.name;
        const width = context.measureText(text).width + 16;
        const left = x + width + 18 > size.width ? x - width - 14 : x + 14;
        context.fillStyle = token("card").slice(0, 7) + "E6";
        context.beginPath();
        context.roundRect(left, y - 12, width, 24, 12);
        context.fill();
        context.fillStyle = token("foreground");
        context.fillText(text, left + 8, y + 4.5);
      }
      context.restore();
      const glow = context.createLinearGradient(0, 0, 0, skin.band);
      glow.addColorStop(0, props.tone + (skin.band === 300 ? "47" : "42"));
      glow.addColorStop(1, props.tone + "00");
      context.fillStyle = glow;
      context.fillRect(0, 0, size.width, skin.band);
    }} />;
}
