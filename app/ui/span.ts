import { platform, reservedRegions, safeArea, windowSize } from "nsh";

export const readableWidth = 720;
export function besideFolds(start: number, end: number) {
  for (const region of reservedRegions()) {
    const { origin, size } = region.bounds;
    if (region.kind !== "division" || size.width >= size.height) continue;
    const from = origin.x, to = origin.x + size.width;
    if (to <= start || from >= end) continue;
    if (from - start >= end - to) end = from; else start = to;
  }
  return { start, end };
}
export const railWidth = 68;

export function verticalBar(): { side: "left" | "right"; inset: number } | null {
  if (platform.os !== "ios") return null;
  const safe = safeArea();
  if (safe.top > 0 || (safe.left > 0) === (safe.right > 0)) return null;
  return safe.right > 0 ? { side: "right", inset: safe.right } : { side: "left", inset: safe.left };
}
export function contentEdges() {
  const safe = safeArea();
  return { left: safe.left, right: safe.right };
}
export function contentSpan() {
  const edges = contentEdges();
  return besideFolds(edges.left, windowSize().width - edges.right);
}
export function readableSpan() {
  const { start, end } = contentSpan();
  const room = Math.max(0, (end - start - readableWidth) / 2);
  return { start: start + room, end: end - room };
}

export const firstRow = () => Math.max(safeArea().top + 8, 24);
