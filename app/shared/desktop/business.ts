import { localeSettings } from "nsh";
import type * as Api from "../api/types";
import { openBusinessLayer } from "../business";

export interface DesktopModule extends Api.Desktop {
  open(uiLanguages: string[]): Promise<void>;
  versions(): Promise<Api.Versions>;
  service(action: "status" | "enable" | "disable" | "restart" | "uninstall"): Promise<boolean>;
  clearReports(): Promise<void>;
  setTrayAvailable(available: boolean): void;
}

export type { RoutingModule, MeshNetwork, NetworksModule } from "../api/types";

export type DesktopBusiness = Api.MSeek & { Desktop: DesktopModule };

export async function openDesktopBusinessLayer(): Promise<DesktopBusiness> {
  const native = await import("mseek");
  await native.Desktop.open([...localeSettings().languages]);
  return { ...await openBusinessLayer(), Desktop: native.Desktop } as DesktopBusiness;
}
