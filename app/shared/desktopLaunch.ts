import { cleanup, UrlScheme } from "nsh";
import { Application, currentWindow } from "nsh/desktop";
import fixture from "./api";
import { business } from "./live";

const api = () => business() ?? fixture;

export function listenForDesktopLaunches(follow?: (url: string) => void, open?: (paths: string[]) => void) {
  const main = currentWindow();
  const show = () => { main.show(); main.focus(); };
  cleanup(Application.on("reopen", show));
  cleanup(UrlScheme.on("open", ({ url }) => { api().App.handleLink(url); follow?.(url); }));
  cleanup(Application.on("openFiles", ({ paths }) => { show(); open?.(paths); }));
  cleanup(Application.on("secondInstance", async ({ args }) => {
    if (args.length === 1 && args[0] === "--quit" && await api().App.quit("user") === "quit") {
      Application.quit();
      return;
    }
    show();
    for (const arg of args) if (/^[a-z][a-z0-9+.-]*:\/\//i.test(arg)) { api().App.handleLink(arg); follow?.(arg); }
  }));
}
