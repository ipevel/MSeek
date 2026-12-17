import { placed } from "../geo";
import { type AnimatedNode, type AnimatedValue, Canvas, Path2D, token } from "nsh";
import type { Region } from "../fixtures/home";
import { land } from "../fixtures/land";
import { zh } from "../zh";

export const strip = { height: 360, zoom: 2.65, right: 53.8, y: 58.5 };

const world = { width: 960, height: 740 };
export const tile = { width: world.width * strip.zoom, height: world.height * strip.zoom };

export function wrap(offset: number, size: number) {
  return offset - Math.round(offset / size) * size;
}

export function project(region: { point: number[] }, anchor: { point: number[] }, focus: { x: number; y: number }) {
  return {
    x: focus.x + (region.point[0] - anchor.point[0]) * strip.zoom,
    y: focus.y + (region.point[1] - anchor.point[1]) * strip.zoom,
  };
}

const shapes = land.map(data => new Path2D(data));

export function StripMap(props: {
  regions: Region[];
  focus: { x: number; y: number };
  anchor: { point: number[] }; lit: Region[]; tone: string;
  here?: { point: number[] } | null;
  pan: { x: AnimatedValue; y: AnimatedValue }; onPanStart: () => void; onPanEnd: () => void;
  pinch: AnimatedValue; scale: AnimatedNode; onPinchStart: () => void; onPinchEnd: () => void;
}) {
  return <Canvas class="absolute inset-0" accessibilityLabel={zh.map}
    pan={props.pan} onPanStart={props.onPanStart} onPanEnd={props.onPanEnd}
    pinch={{ scale: props.pinch }} onPinchStart={props.onPinchStart} onPinchEnd={props.onPinchEnd}
    draw={context => {
      const zoom = strip.zoom;
      const anchor = props.anchor;
      const lit = props.lit;
      const fixed = (length: number) => props.scale.mul(0).add(length / zoom).div(props.scale);
      context.save();
      context.translate(props.pan.x, props.pan.y);
      context.translate(props.focus.x, props.focus.y);
      context.scale(props.scale, props.scale);
      context.translate(-props.focus.x, -props.focus.y);
      context.translate(props.focus.x - anchor.point[0] * zoom, props.focus.y - anchor.point[1] * zoom);
      context.scale(zoom, zoom);
      function drawWorld() {
        const base = token("land");
        context.strokeStyle = token("boundary");
        context.lineWidth = fixed(0.8);
        context.lineJoin = "round";
        for (let index = 0; index < shapes.length; index++) {
          context.fillStyle = base;
          context.fill(shapes[index]);
          context.stroke(shapes[index]);
        }
        function dot(region: Region, radius: number, fill: string, stroke?: string, width = 1) {
          context.beginPath();
          context.arc(region.point[0], region.point[1], fixed(radius), 0, Math.PI * 2);
          context.fillStyle = fill;
          context.fill();
          if (stroke) {
            context.strokeStyle = stroke;
            context.lineWidth = fixed(width);
            context.stroke();
          }
        }
        for (const region of props.regions) {
          if (lit.includes(region) || !placed(region.point)) continue;
          dot(region, 4, token("node-dot"), token("node-ring"));
        }
        if (props.here) {
          dot(props.here as Region, 12, props.tone + "33");
          dot(props.here as Region, 5, props.tone, token("exit-ring"), 2);
        }
        for (const region of lit) {
          if (!placed(region.point)) continue;
          dot(region, 14, props.tone + "2E");
          dot(region, 5.5, props.tone, token("exit-ring"), 2);
        }
      }
      for (const dy of [-world.height, 0, world.height]) {
        for (const dx of [-world.width, 0, world.width]) {
          context.save();
          context.translate(dx, dy);
          drawWorld();
          context.restore();
        }
      }
      context.restore();
    }} />;
}
