const zh = {
  expiring: "3 天后到期", disabled: "已停用", reauth: "需要重新登录", refreshing: "正在刷新…", directory: "内置服务商", intro: "登录服务商，订阅和流量会同步到这里", attempts: (count: number) => `还可以再试 ${count} 次`,
  title: "账号", add: "添加服务商", current: "当前订阅", usage: "本期流量", reset: "下次重置", expiry: "到期", devices: "设备", online: "台在线",
  all: "此账户的订阅", active: "使用中", valid: "有效", high: "流量已用 94%", expired: "已到期", use: "使用", later: "稍后",
  security: "账户与安全", profile: "用户中心", passwordSettings: "密码与两步验证", sessions: "登录设备", external: "这些页面在服务商的网站上打开",
  logout: "退出登录", confirm: (name: string) => `退出「${name}」？`, remove: (email: string, count: number) => `${email} 的 ${count} 个订阅会从这台设备移除，服务商那边的订阅不受影响。`,
  cancel: "取消", back: "上一步", login: "登录服务商", search: "搜索服务商名称或地址", added: "已添加", manual: "手动输入服务商地址", address: "服务商地址",
  loading: "正在获取服务商列表…", failed: "服务商列表暂时获取不到，可以直接填写服务商地址", retry: "重试", validate: "验证服务商", verifying: "正在验证服务商…",
  invalid: "无法验证服务商，请检查地址", none: "没有匹配的服务商", link: "从链接导入订阅", web: "此服务商只支持网页登录，请从链接导入", openFailed: "无法打开服务商网站",
  password: "密码", emailCode: "邮箱验证码", email: "邮箱", code: "验证码", show: "显示密码", hide: "隐藏密码", forgot: "忘记密码", submit: "登录", busy: "正在登录…",
  send: "发送验证码", sent: "验证码已发到这个邮箱，10 分钟内有效", resend: "重新发送", sendFailed: "验证码发送失败，请重试", badEmail: "邮箱格式不对，请检查邮箱地址", badPassword: "邮箱或密码不正确", badCode: "验证码不正确或已过期", two: "两步验证", hint: "输入验证器 App 中的 6 位数字", recovery: "改用恢复码", recover: "恢复码", authenticator: "改用验证器", verify: "验证", badRecovery: "恢复码不正确",
  choose: "选择要使用的订阅", empty: "这个账户还没有订阅", emptyHint: "有了订阅后会自动出现在这里", refresh: "刷新", names: ["专业版", "基础版", "基础版 · 试用"],
};

const en: typeof zh = {
  expiring: "Expires in 3 days", disabled: "Disabled", reauth: "Sign in again", refreshing: "Refreshing…", directory: "Providers", intro: "Sign in to sync subscriptions and usage.", attempts: count => `${count} attempts remaining`,
  title: "Account", add: "Add provider", current: "Current subscription", usage: "Usage", reset: "Next reset", expiry: "Expires", devices: "Devices", online: "online",
  all: "Account subscriptions", active: "In use", valid: "Active", high: "94% used", expired: "Expired", use: "Use", later: "Later",
  security: "Account and security", profile: "User center", passwordSettings: "Password and two-factor authentication", sessions: "Signed-in devices", external: "These pages open on the provider’s website",
  logout: "Sign out", confirm: name => `Sign out of ${name}?`,
  remove: (email, count) => `${count === 1 ? "1 subscription" : `${count} subscriptions`} for ${email} will be removed from this device. Your subscriptions with the provider are not affected.`,
  cancel: "Cancel", back: "Back", login: "Sign in to a provider", search: "Search by name or address", added: "Already added", manual: "Enter provider address", address: "Provider address",
  loading: "Fetching providers…", failed: "Provider list unavailable. Enter an address instead.", retry: "Retry", validate: "Verify provider", verifying: "Verifying provider…",
  invalid: "Could not verify provider. Check the address.", none: "No matching providers", link: "Import subscription from link", web: "This provider only supports web sign-in. Import a link instead.", openFailed: "Could not open provider website",
  password: "Password", emailCode: "Email code", email: "Email", code: "Code", show: "Show password", hide: "Hide password", forgot: "Forgot password", submit: "Sign in", busy: "Signing in…",
  send: "Send code", sent: "Code sent. Valid for 10 minutes.", resend: "Resend", sendFailed: "Could not send code. Try again.", badEmail: "Check your email address", badPassword: "Incorrect email or password", badCode: "Invalid or expired code", two: "Two-factor authentication", hint: "Enter the six digits from your authenticator app", recovery: "Use a recovery code", recover: "Recovery code", authenticator: "Use authenticator", verify: "Verify", badRecovery: "Invalid recovery code",
  choose: "Choose a subscription", empty: "This account has no subscriptions", emptyHint: "New subscriptions will appear here automatically", refresh: "Refresh", names: ["Pro", "Basic", "Basic · Trial"],
};

export const accountStrings = { zh, en };

const phoneZh = {
  settings: "设置", providers: "服务商", add: "添加服务商", login: "登录服务商", profile: "用户中心", logout: "退出登录",
  pair: (first: string, second: string) => `${first}，${second}`,
  high: (percent: number) => `流量已用 ${percent}%`,
  allCount: (count: number) => `此账户的订阅（${count}）`,
  used: (used: number, total: number, expires: string) => `${used} / ${total} GB · ${expires} 到期`,
  trial: (expires: string) => `试用 · ${expires} 到期`, expires: (date: string) => `${date} 到期`,
  builtin: (count: number) => `内置服务商 · ${count}`,
  listNote: "列表在线获取，新服务商不用更新 App；没有标志的服务商显示名称首字", missing: "列表里没有？",
  address: "服务商地址", manual: "手动输入服务商地址", validate: "验证服务商", verifying: "正在验证服务商…",
  link: "从链接导入订阅", noAccount: "没有账号也能用：在「订阅」里从链接导入",
  signInTo: (name: string) => `登录 ${name}`, via: (host: string) => `${host} · 名称和 Logo 来自面板`,
  emailCode: "邮箱验证码", send: "发送验证码", forgot: "忘记密码", submit: "登录", busy: "正在登录…",
  two: "两步验证", recovery: "改用恢复码", authenticator: "改用验证器", factorNote: "验证码 30 秒更新一次；凭证只存在本机钥匙串，不会上传",
  choose: "选择要使用的订阅", chooseNote: (name: string, count: number) => `${name} 账户下有 ${count} 个订阅，之后可以在「账号」里切换`,
  unusable: "不可用的订阅没有单选圈，只显示状态",
  signInAgain: "重新登录", signInAgainNote: "这个账户的登录已失效；重新登录后继续同步订阅和流量。",
  replaceTitle: "换成这个账户？", replace: "替换",
  replaceMessage: (old: string, now: string) => `这个服务商已登录 ${old}。继续后改用 ${now}，${old} 会在这台设备上退出登录，它的订阅一并移除。`,
};

const phoneEn: typeof phoneZh = {
  settings: "Settings", providers: "Providers", add: "Add Provider", login: "Sign In to a Provider", profile: "User Center", logout: "Sign Out",
  pair: (first, second) => `${first}, ${second}`,
  high: percent => `${percent}% used`,
  allCount: count => `Subscriptions (${count})`,
  used: (used, total, expires) => `${used} / ${total} GB · Expires ${expires}`,
  trial: expires => `Trial · Expires ${expires}`, expires: date => `Expires ${date}`,
  builtin: count => `Providers · ${count}`,
  listNote: "The list is fetched online, so new providers appear without an app update. Providers without a logo show their initial.", missing: "Not Listed?",
  address: "Provider Address", manual: "Enter Provider Address", validate: "Verify Provider", verifying: "Verifying…",
  link: "Import Subscription from Link", noAccount: "No account? You can still import a link in Subscriptions.",
  signInTo: name => `Sign In to ${name}`, via: host => `${host} · Name and logo from the panel`,
  emailCode: "Email Code", send: "Send Code", forgot: "Forgot Password?", submit: "Sign In", busy: "Signing In…",
  two: "Two-Factor Authentication", recovery: "Use Recovery Code", authenticator: "Use Authenticator App",
  factorNote: "Codes change every 30 seconds. Credentials stay in this device’s keychain and are never uploaded.",
  choose: "Choose a Subscription",
  chooseNote: (name, count) => `Your ${name} account has ${count === 1 ? "1 subscription" : `${count} subscriptions`}. You can switch later in Account.`,
  unusable: "Subscriptions that can’t be used have no selection circle and show only their status.",
  signInAgain: "Sign In Again", signInAgainNote: "This account's sign-in has expired. Sign in again to keep its subscriptions and usage in sync.",
  replaceTitle: "Switch to This Account?", replace: "Replace",
  replaceMessage: (old, now) => `${old} is signed in to this provider. Continuing uses ${now} instead; ${old} is signed out on this device and its subscriptions are removed.`,
};

export const phoneAccountStrings = { zh: phoneZh, en: phoneEn };
