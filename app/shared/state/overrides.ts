import { signal } from "nsh";

export const GLOBAL = "global";

export function check(text: string): { line: number; reason: "tab" | "mapping" } | null {
  const lines = text.split("\n");
  for (let index = 0; index < lines.length; index++) {
    const line = lines[index];
    if (/^\s*\t/.test(line)) return { line: index + 1, reason: "tab" };
    if (!line.trim() || /^\s/.test(line) || line.startsWith("#")) continue;
    if (!/^["']?[+\w.-]+["']?\s*:(\s|$)/.test(line)) return { line: index + 1, reason: "mapping" };
  }
  return null;
}

export function createOverrides() {
  const texts = signal<Record<string, string>>({});
  return {
    read: (scope: string) => texts()[scope] ?? "",
    has: (scope: string) => !!texts()[scope]?.trim(),
    write(scope: string, text: string) {
      if (text.trim() && check(text)) return false;
      texts.update(all => {
        const next = { ...all };
        if (text.trim()) next[scope] = text;
        else delete next[scope];
        return next;
      });
      return true;
    },
  };
}

export const overrideStore = createOverrides();
