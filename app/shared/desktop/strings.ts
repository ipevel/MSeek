import { desktopName, look } from "../../ui/look";
import { bilingual } from "../strings/feedback";

export const shell = bilingual({
  zh: {
    about: `关于 ${desktopName}`, settings: "设置…", hide: `隐藏 ${desktopName}`, quit: `退出 ${desktopName}`, edit: "编辑", view: "显示",
    connection: "连接", window: "窗口", help: "帮助", connect: "快速连接", disconnect: "断开", cancel: "取消连接", retry: "重试",
    showWindow: "显示主窗口", back: "返回", releaseNotes: "发布说明",
    mainMenu: "主菜单", appearance: "外观", system: "跟随系统", light: "浅色", dark: "深色", toggleSidebar: "打开或关闭导航",
    byRules: "按规则分流", direct: "直连 · 不经过代理", groups: (count: number) => `智能分流 · ${count} 个策略组`,
    trayTitle: (status: string, detail: string) => `${status} · ${detail}`, switchWords: ["开", "关"] as [string, string],
  },
  en: {
    about: `About ${desktopName}`, settings: "Settings…", hide: `Hide ${desktopName}`, quit: `Quit ${desktopName}`, edit: "Edit", view: "View",
    connection: "Connection", window: "Window", help: "Help", connect: "Quick Connect", disconnect: "Disconnect", cancel: "Cancel Connecting", retry: "Retry",
    showWindow: "Show Main Window", back: "Back", releaseNotes: "Release Notes",
    mainMenu: "Main Menu", appearance: "Appearance", system: "System", light: "Light", dark: "Dark", toggleSidebar: "Open or Close Navigation",
    byRules: "Routing by rules", direct: "Direct · Bypasses the proxy", groups: (count: number) => `Smart Routing · ${count} policy groups`,
    trayTitle: (status: string, detail: string) => `${status} · ${detail}`, switchWords: ["On", "Off"] as [string, string],
  },
});

const authorization = {
  macos: { body: ["允许网络扩展后继续连接", "Allow the network extension to go on"], hint: ["允许网络扩展后继续连接", "Allow the network extension to go on"] },
  windows: { body: ["允许 MSeek 服务后继续连接", "Allow the MSeek service to go on"], hint: ["在「用户账户控制」里选「是」", "Choose Yes in User Account Control"] },
  linux: { body: ["允许 MSeek 创建 TUN 设备后继续连接", "Allow MSeek to create its TUN device to go on"], hint: ["在系统的认证窗口里输入密码", "Enter your password in the system's prompt"] },
} as const;
const why = {
  macos: ["macOS 用网络扩展接管全部流量：第一次连接前要在系统设置里允许它。", "macOS routes all traffic through a network extension, which you allow once in System Settings."],
  windows: ["TUN 模式需要一个 Windows 服务来创建虚拟网卡并接管全部流量。安装时 Windows 会请求一次管理员权限；之后连接不再询问。", "TUN mode needs a Windows service to create the virtual adapter and carry all traffic. Windows asks for administrator permission once, when it is installed; later connections don't ask."],
  linux: ["Linux 的 TUN 设备由 mseek 服务创建：第一次连接时系统会请求管理员认证；之后连接不再询问。", "On Linux the mseek service creates the TUN device: the system asks for administrator authentication the first time you connect, and not again."],
} as const;

export const home = bilingual({
  zh: {
    authorizing: "等待授权", get authBody() { return authorization[look].body[0]; }, get authHint() { return authorization[look].hint[0]; },
    waitingAuth: "等待授权…", guide: "安装指引…", why: "为什么需要？", whyTitle: "为什么需要授权", get whyBody() { return why[look][0]; }, close: "好",
    offlineTitle: look === "macos" ? "正在恢复连接" : "等待网络", offlineBody: look === "macos" ? "等待网络恢复，可关闭连接取消" : "网络恢复后自动连接",
    offlineBanner: "网络已断开，连上后自动连接", networkSettings: "网络设置", directLine: "直连 · 不经过代理",
    measured: (name: string, ms: number) => `${name} 刚测速 ${ms} ms`, useInstead: (name: string) => `改用「${name}」`,
    guideTitle: "允许 MSeek 的网络扩展", guideIntro: "连接前，需要先在 macOS 中允许 MSeek 的网络扩展。", continue: "继续连接", openSystemSettings: "打开系统设置",
    steps: [["打开「登录项与扩展」", "系统设置 › 通用 › 登录项与扩展"], ["允许 MSeek", "在「网络扩展」右侧点击信息按钮，打开 MSeek，并按系统提示确认。"],
      ["返回这里继续连接", "点击「继续连接」。如果 macOS 询问是否允许添加 VPN 配置，请选择「允许」。"]] as [string, string][],
    manage: "管理订阅…", useIn: (group: string) => `在「${group}」里使用`, measure: "测速", copyName: "复制节点名", copied: "已复制节点名",
  },
  en: {
    authorizing: "Waiting for Permission", get authBody() { return authorization[look].body[1]; }, get authHint() { return authorization[look].hint[1]; },
    waitingAuth: "Waiting for Permission…", guide: "Setup Guide…", why: "Why?", whyTitle: "Why Permission Is Needed", get whyBody() { return why[look][1]; }, close: "OK",
    offlineTitle: look === "macos" ? "Reconnecting" : "Waiting for Network", offlineBody: look === "macos" ? "Waiting for the network. Close the connection to stop." : "Connects again once the network is back",
    offlineBanner: "The network is down. MSeek connects again once it's back.", networkSettings: "Network Settings", directLine: "Direct · Bypasses the proxy",
    measured: (name: string, ms: number) => `${name} just tested at ${ms} ms`, useInstead: (name: string) => `Use “${name}”`,
    guideTitle: "Allow MSeek's Network Extension", guideIntro: "Before connecting, allow MSeek's network extension in macOS.", continue: "Continue", openSystemSettings: "Open System Settings",
    steps: [["Open Login Items & Extensions", "System Settings › General › Login Items & Extensions"], ["Allow MSeek", "Click the info button beside Network Extensions, turn on MSeek and confirm."],
      ["Come back and connect", "Click Continue. If macOS asks to add VPN configurations, choose Allow."]] as [string, string][],
    manage: "Manage Subscriptions…", useIn: (group: string) => `Use in “${group}”`, measure: "Test Latency", copyName: "Copy Node Name", copied: "Node name copied",
  },
});
