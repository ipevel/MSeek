import { signal } from "nsh";
import type * as Api from "../api/types";
import { mapPoint } from "../geo";
import { business, watched } from "../live";

export interface Place {
  ip: string;
  city: readonly [string, string];
  isp: readonly [string, string];
  longitude: number;
  latitude: number;
}

export const localPlace = signal<Place>({
  ip: "198.51.100.23", city: ["上海", "Shanghai"], isp: ["电信", "China Telecom"], longitude: 121.47, latitude: 31.23,
});

const looked = watched(api => api.Home.localPlace(), null as Api.LocalPlace | null);
function fromBusiness(): Place | null {
  const found = looked();
  if (!found?.ip) return null;
  const city = found.city || found.region || "";
  const isp = found.isp || "";
  return { ip: found.ip, city: [found.cityZh ?? city, city], isp: [found.ispZh ?? isp, isp], longitude: found.longitude ?? Number.NaN, latitude: found.latitude ?? Number.NaN };
}

export const knownPlace = (): Place | null => business() ? fromBusiness() : localPlace();

const located = (place: Place | null) => !!place && Number.isFinite(place.longitude) && Number.isFinite(place.latitude);
export const localPoint = (): { point: number[] } => {
  const place = knownPlace();
  return { point: located(place) ? mapPoint(place!.longitude, place!.latitude) : [] };
};
export const knownPoint = () => located(knownPlace()) ? localPoint() : null;
