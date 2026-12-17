import type { Usage } from "../api/types";
import { usageOf } from "../traffic";
export interface Source {
  id: string;
  name: string;
  kind: "link" | "file" | "text";
  url?: string;
  filename?: string;
  nodes: number;
  usage?: string;
  expires?: string;
  traffic?: Usage;
  active?: boolean;
  nameKey?: number;
  autoUpdate?: boolean;
  inPool?: boolean;
  updated: number;
  updatedAt?: number;
  hours?: number;
  droppedEdits?: number;
  state: "ready" | "updating" | "warning" | "broken";
}

export const sources: Source[] = [
  { id: "main", name: "", nameKey: 0, kind: "link", hours: 6, url: "https://sub.example.com/s/7f3a", nodes: 24, usage: "38.2 / 200 GB", expires: "2026-12-31", traffic: usageOf(4.06, 34.14, 200, "2026-12-31"), active: true, updated: 0, state: "ready" },
  { id: "backup", name: "", nameKey: 1, kind: "link", hours: 6, url: "https://nodes.example.org/s/backup", nodes: 9, usage: "63.0 GB / ∞", traffic: usageOf(6.21, 56.79, 0), updated: 1, state: "warning" },
  { id: "nas", name: "", nameKey: 2, kind: "file", filename: "config.yaml", nodes: 18, inPool: false, updated: 2, state: "ready" },
];
