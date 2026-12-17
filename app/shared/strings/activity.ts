export const activity = {
  title: ["活动", "Activity"], connections: ["连接", "Connections"], logs: ["日志", "Logs"],
  started: ["开始时间", "Started"], time: ["时间", "Time"], severity: ["级别", "Level"], message: ["内容", "Message"],
  search: ["搜索主机、进程或规则", "Search host, process or rule"], all: ["全部", "All"],
  protocol: ["网络", "Protocol"], host: ["主机", "Host"], rule: ["规则", "Rule"], route: ["链路", "Route"],
  process: ["进程", "Process"], rate: ["速率", "Rate"], volume: ["流量", "Traffic"], duration: ["时长", "Duration"],
  source: ["来源", "Source"], target: ["目标", "Destination"], down: ["下载", "Download"], up: ["上传", "Upload"],
  speed: ["实时速率 · 最近 40 秒", "Live rates · last 40 seconds"], mobileSpeed: ["最近 60 秒", "Last 60 seconds"],
  close: ["关闭连接", "Close connection"], closeAll: ["全部关闭", "Close all"],
  question: ["关闭全部连接？", "Close all connections?"], one: ["关闭此连接？", "Close this connection?"],
  impact: ["进行中的传输会中断。不会断开代理。", "Transfers will stop. The proxy will stay connected."],
  closed: ["已关闭连接", "Connection closed"], closedAll: ["已关闭全部连接", "All connections closed"],
  none: ["暂无连接", "No active connections"], empty: ["暂无日志", "No log entries"], noMatch: ["没有匹配的结果", "No matches"],
  error: ["无法读取活动", "Could not load activity"], searchLogs: ["搜索日志", "Search logs"],
  level: ["最低日志级别", "Minimum level"], debug: ["调试", "Debug"], info: ["信息", "Info"], warn: ["警告", "Warning"], errorLevel: ["错误", "Error"],
  pause: ["暂停", "Pause"], resume: ["继续", "Resume"], paused: ["已暂停 · 新记录", "Paused · new entries"],
  copy: ["复制", "Copy"], copied: ["已复制日志", "Logs copied"], redact: ["订阅链接、密码和凭证自动打码", "Subscription URLs, passwords and credentials are masked"],
  cleared: ["已清空显示", "View cleared"], sort: ["排序", "Sort by"],
} as const;

const phoneZh = {
  connectionsTab: "连接", addRule: "为这个域名添加规则", addRuleIp: "为这个地址添加规则", addRuleNote: "新规则放在最前面，只需选它的去向。", addRuleLocked: "正在使用的方案来自订阅，不能添加；先在「分流」里复制一份，或换成别的方案。",
  toAscending: "改为从低到高", toDescending: "改为从高到低",
  offline: "未连接", offlineTitle: "未连接", offlineBody: "连接后，这里会实时显示每条连接和速率。",
  live: "实时滚动", paused: "已暂停 · 新记录", count: (count: number, route: string) => `${count} 个连接 · ${route}`, smart: "智能分流", direct: "直连",
  more: "查看", filter: "筛选主机或规则", sort: "排序", descending: "从高到低",
  none: "没有匹配的连接", copyHost: "复制主机", close: "关闭连接", closeAll: "全部关闭", dismiss: "关闭",
  connected: (protocol: string) => `${protocol} · 已连接`, lasted: (started: string, duration: string) => `${started} · 已持续 ${duration}`,
  pair: (first: string, second: string) => `${first}，${second}`,
  level: "最低日志级别", atLeast: (level: string) => `${level}及以上`, pending: (count: number) => `已暂停 · 新记录 ${count}`, noLogs: "没有日志",
};

const phoneEn: typeof phoneZh = {
  connectionsTab: "Live", addRule: "Add a Rule for This Domain", addRuleIp: "Add a Rule for This Address", addRuleNote: "The new rule goes first; only where it goes is left to choose.", addRuleLocked: "The plan in use comes from a subscription and can’t be added to. Copy it, or switch to another plan, in Routing first.",
  toAscending: "Sort Low to High", toDescending: "Sort High to Low",
  offline: "Not connected", offlineTitle: "Not Connected", offlineBody: "Once you connect, each connection and the speed show here live.",
  live: "Live", paused: "Paused", count: (count, route) => `${count === 1 ? "1 connection" : `${count} connections`} · ${route}`, smart: "Smart Routing", direct: "Direct",
  more: "More", filter: "Filter by host or rule", sort: "Sort By", descending: "High to Low",
  none: "No matching connections", copyHost: "Copy Host", close: "Close Connection", closeAll: "Close All", dismiss: "Close",
  connected: protocol => `${protocol} · Connected`, lasted: (started, duration) => `${started} · ${duration} elapsed`,
  pair: (first, second) => `${first}, ${second}`,
  level: "Minimum Level", atLeast: level => `${level} and Above`, pending: count => `Paused · ${count} new ${count === 1 ? "entry" : "entries"}`, noLogs: "No log entries",
};

export const phoneActivityStrings = { zh: phoneZh, en: phoneEn };
