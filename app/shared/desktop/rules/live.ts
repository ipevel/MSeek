import { Clipboard, openUrl } from "nsh";
import { business, errorText } from "../../live";
import { networkStore, type Network } from "../../state/networks";
import { t } from "./strings";
import type { DesktopBusiness } from "../business";

export function networkAction(network: Network): "signIn" | "copyId" | null {
  if (network.status !== "waiting") return null;
  if (network.kind === "tailscale") return "signIn";
  return network.kind === "zerotier" && network.address ? "copyId" : null;
}

export async function takeNetworkAction(network: Network): Promise<{ message: string; error?: boolean }> {
  if (networkAction(network) === "copyId") {
    const done = await Clipboard.writeText(network.address ?? "").catch(() => "failed");
    return done === "failed" ? { message: t.copyFailed, error: true } : { message: t.nodeIdCopied };
  }
  const api = (business() as Partial<DesktopBusiness> | null)?.Networks;
  if (!api) {
    networkStore.signIn(network.id);
    return { message: t.signInOpened };
  }
  try {
    const url = await api.login(network.name);
    const { opened } = await openUrl(url).catch(() => ({ opened: false }));
    return opened ? { message: t.signInOpened } : { message: t.signInBlocked, error: true };
  } catch (error) { return { message: errorText(error), error: true }; }
}
