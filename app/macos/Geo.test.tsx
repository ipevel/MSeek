import { expect, test } from "nsh/test";
import { landMiddle, mapFocus, mapPoint, placed, standing } from "../shared/geo";

test("geo: a point without a place isn't drawn, and the map centres on the local place instead", () => {
  const exit = mapPoint(139.69, 35.69);
  const local = mapPoint(121.47, 31.23);
  expect(placed(exit)).toBe(true);
  for (const point of [[], [Number.NaN, 1], [1, Number.POSITIVE_INFINITY], mapPoint(Number.NaN, Number.NaN)]) expect(placed(point)).toBe(false);
  expect(mapFocus(true, exit, local)).toEqual(exit);
  expect(mapFocus(true, [], local)).toEqual(local);
  expect(mapFocus(false, exit, local)).toEqual(local);
});

test("geo: a place west of the Atlantic sits on the Americas", () => {
  expect(mapPoint(-118.24, 34.05).map(Math.round)).toEqual([686, 343]);
  expect(mapPoint(-0.13, 51.5)[0]).toBeLessThan(0);
});

test("geo: with no local place the map centres on an exit, where it was, a region, or the land's middle", () => {
  const tokyo = mapPoint(139.69, 35.69);
  const hongKong = mapPoint(114.17, 22.32);
  expect(mapFocus(true, [], [], { exits: [[], tokyo] })).toEqual(tokyo);
  expect(mapFocus(true, [], [], { exits: [[]], last: hongKong, regions: [tokyo] })).toEqual(hongKong);
  expect(mapFocus(false, tokyo, [], { regions: [[], tokyo] })).toEqual(tokyo);
  expect(mapFocus(false, [], [], {})).toEqual(landMiddle);
  expect(standing(true, [], [], [[]])).toBe(null);
  expect(standing(false, tokyo, hongKong)).toEqual(hongKong);
});
