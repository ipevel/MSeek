import { signal } from "nsh";

export type LatencyMethod = "url" | "connect" | "tcp" | "icmp";

export interface LatencySettings {
  method: LatencyMethod;
  url: string;
  timeout: number;
  concurrency: number;
}

export const latencyDefaults: LatencySettings = { method: "url", url: "https://www.gstatic.com/generate_204", timeout: 5, concurrency: 8 };

export function createLatency() {
  const value = signal<LatencySettings>({ ...latencyDefaults });
  return {
    value: () => value(),
    set: (patch: Partial<LatencySettings>) => value.update(item => ({ ...item, ...patch })),
    reset: () => value.set({ ...latencyDefaults }),
  };
}

export const latencyStore = createLatency();
