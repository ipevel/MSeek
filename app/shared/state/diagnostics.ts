import { signal } from "nsh";
import { business } from "../live";
import { samples } from "../samples";

export type LogLevel = "debug" | "info" | "warning" | "error";

export interface Reclaim {
  at: string;
  level: "warning" | "critical";
  closed: number;
  freed: number;
}

export function createDiagnostics() {
  const guard = signal(true);
  const level = signal<LogLevel>("info");
  const memory = signal<{ used: number; peak: number; limit: number } | null>(samples ? { used: 18.4, peak: 31.2, limit: 50 } : null);
  const last = signal<Reclaim | null>(samples ? { at: "12:03", level: "warning", closed: 23, freed: 9.6 } : null);
  return {
    guard: () => guard(),
    setGuard: (on: boolean) => guard.set(on),
    level: () => level(),
    setLevel: (value: LogLevel) => {
      level.set(value);
      void business()?.Activity.setLogLevel(value).catch(error => console.error(String(error)));
    },
    reset: () => { guard.set(true); level.set("info"); },
    memory: () => memory(),
    last: () => last(),
  };
}

export const diagnosticsStore = createDiagnostics();
