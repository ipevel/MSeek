import { locale, signal } from "nsh";
import { setLocale } from "nsh/i18n";

export type Language = "zh" | "en" | "system";
export function translate(language: Language, pair: readonly [string, string]) {
  return pair[language === "en" || (language === "system" && !locale().startsWith("zh")) ? 1 : 0];
}

export const language = signal<Language>("system");

export function chooseLanguage(value: Language) {
  language.set(value);
  setLocale(value === "system" ? null : value === "zh" ? "zh-CN" : "en");
}

export const shown = (): "zh" | "en" => locale().toLowerCase().startsWith("zh") ? "zh" : "en";

export function say(pair: readonly [string, string]) {
  return pair[shown() === "zh" ? 0 : 1];
}

export function spoken(...parts: string[]) {
  return parts.join(say(["，", ", "]));
}

export function bilingual<T extends object>(tables: { zh: T; en: T }): T {
  return new Proxy(tables.zh, {
    get: (_, key) => Reflect.get(tables[shown()], key),
    has: (_, key) => Reflect.has(tables[shown()], key),
    ownKeys: () => Reflect.ownKeys(tables[shown()]),
    getOwnPropertyDescriptor: (_, key) => Reflect.getOwnPropertyDescriptor(tables[shown()], key),
  });
}

export const common = {
  cancel: ["取消", "Cancel"], done: ["完成", "Done"], undo: ["撤销", "Undo"], retry: ["重试", "Retry"],
  loading: ["正在加载…", "Loading…"], working: ["正在处理…", "Working…"], failed: ["操作失败，请重试", "Operation failed. Try again."],
  dismiss: ["关闭提示", "Dismiss"], clear: ["清空", "Clear"], export: ["导出…", "Export…"],
  exported: ["已导出", "Exported"],
  unsupported: ["此平台不支持", "Not supported on this platform"],
  on: ["开", "On"], off: ["关", "Off"], duplicateNode: ["已有同名节点", "A node with this name already exists"],
} as const;
