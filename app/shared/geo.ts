export function mapPoint(longitude: number, latitude: number): [number, number] {
  const mercator = (degrees: number) => Math.log(Math.tan(Math.PI / 4 + degrees * Math.PI / 360));
  const east = longitude < -17 ? longitude + 360 : longitude;
  return [252.2 + (east - 114.17) * 3.398, 388.8 - (mercator(latitude) - mercator(22.32)) * 194.7];
}

export const placed = (point: readonly number[]): boolean => point.length >= 2 && Number.isFinite(point[0]) && Number.isFinite(point[1]);

export const landMiddle: readonly number[] = [418.7, 314.1];

export interface MapRest {
  exits?: readonly (readonly number[])[];
  last?: readonly number[] | null;
  regions?: readonly (readonly number[])[];
}

export function standing(carrying: boolean, exit: readonly number[], local: readonly number[], exits: readonly (readonly number[])[] = []): readonly number[] | null {
  if (carrying) {
    if (placed(exit)) return exit;
    const other = exits.find(placed);
    if (other) return other;
  }
  return placed(local) ? local : null;
}

export function mapFocus(carrying: boolean, exit: readonly number[], local: readonly number[], rest: MapRest = {}): readonly number[] {
  return standing(carrying, exit, local, rest.exits) ?? (rest.last && placed(rest.last) ? rest.last : null)
    ?? (rest.regions ?? []).find(placed) ?? landMiddle;
}
