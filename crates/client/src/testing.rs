use super::*;
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, STANDARD_NO_PAD},
};
use regex::Regex;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{Mutex, MutexGuard},
};

type Result<T> = std::result::Result<T, KernelError>;

fn error(code: ErrorCode, message: impl Into<String>) -> KernelError {
    KernelError {
        code,
        message: message.into(),
        retryable: false,
    }
}

fn invalid(message: impl Into<String>) -> KernelError {
    error(ErrorCode::InvalidConfig, message)
}

const BUILTINS: [&str; 6] = [
    "DIRECT",
    "REJECT",
    "REJECT-DROP",
    "PASS",
    "COMPATIBLE",
    "GLOBAL",
];
const REGIONS: [(&str, &str, &str, &str); 6] = [
    (
        "HK",
        "🇭🇰 香港",
        "🇭🇰 Hong Kong",
        "🇭🇰|香港|hong kong|hongkong",
    ),
    ("TW", "🇹🇼 台湾", "🇹🇼 Taiwan", "🇹🇼|台湾|臺灣|taiwan"),
    ("JP", "🇯🇵 日本", "🇯🇵 Japan", "🇯🇵|日本|东京|大阪|japan|tokyo"),
    ("SG", "🇸🇬 新加坡", "🇸🇬 Singapore", "🇸🇬|新加坡|singapore"),
    (
        "US",
        "🇺🇸 美国",
        "🇺🇸 United States",
        "🇺🇸|美国|united states|unitedstates",
    ),
    ("ZZ", "🌐 其他地区", "🌐 Other regions", ""),
];

fn region(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    for (code, _, _, aliases) in REGIONS {
        if aliases.split('|').any(|alias| lower.contains(alias))
            || name
                .split(|ch: char| !ch.is_ascii_alphabetic())
                .any(|word| word == code)
        {
            return code;
        }
    }
    "ZZ"
}

fn fragment(name: &str) -> String {
    let mut bytes = name.as_bytes().iter();
    let mut output = Vec::new();
    while let Some(&byte) = bytes.next() {
        if byte == b'%'
            && let Some(pair) = bytes.as_slice().get(..2)
            && let Ok(hex) = std::str::from_utf8(pair)
            && let Ok(value) = u8::from_str_radix(hex, 16)
        {
            bytes.nth(1);
            output.push(value);
        } else {
            output.push(byte);
        }
    }
    String::from_utf8_lossy(&output).into_owned()
}

fn links(text: &str, warnings: &mut Vec<SourceWarning>) -> Result<Value> {
    let compact: String = text.split_whitespace().collect();
    let decoded = STANDARD
        .decode(&compact)
        .or_else(|_| STANDARD_NO_PAD.decode(&compact))
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok());
    let mut proxies = vec![];
    for line in decoded.as_deref().unwrap_or(text).lines() {
        let Some((scheme, rest)) = line.trim().split_once("://") else {
            continue;
        };
        let scheme = scheme.to_ascii_lowercase();
        if !scheme.starts_with(|ch: char| ch.is_ascii_alphabetic())
            || !scheme
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || "+-.".contains(ch))
        {
            continue;
        }
        if matches!(
            scheme.as_str(),
            "ss" | "vmess" | "vless" | "trojan" | "hy2" | "hysteria2"
        ) && let Some((_, name)) = rest.split_once('#')
            && !name.is_empty()
        {
            proxies.push(json!({"name":fragment(name),"type":scheme}));
        } else if scheme == "tg" {
            warnings.push(SourceWarning {
                code: "unsupported_option".into(),
                detail: "tg link: a Telegram proxy, which only Telegram uses".into(),
            });
        } else {
            warnings.push(SourceWarning {
                code: "unsupported_proxy".into(),
                detail: format!("{scheme} link: scheme {scheme}"),
            });
        }
    }
    if proxies.is_empty() {
        if text.is_empty() {
            return Err(invalid("the subscription is empty"));
        }
        if text == "{}"
            || text.chars().count() > 4096
            || (text.len() >= 32
                && text
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"+/=_-\r\n".contains(&byte)))
        {
            return Err(invalid(
                "neither a mihomo profile nor share links, nor another subscription format the core reads",
            ));
        }
        let line = text.lines().next().unwrap_or_default().trim();
        let message = if line.chars().count() > 120 {
            format!("{}...", line.chars().take(117).collect::<String>())
        } else {
            line.to_owned()
        };
        return Err(invalid(format!("a message, not a subscription: {message}")));
    }
    Ok(json!({"proxies":proxies}))
}

fn unique(taken: &mut HashSet<String>, original: &str, suffix: &str) -> String {
    let mut name = original.to_owned();
    if !taken.insert(name.clone()) {
        let base = format!("{original}{suffix}");
        name = base.clone();
        let mut number = 2;
        while !taken.insert(name.clone()) {
            name = format!("{base} {number}");
            number += 1;
        }
    }
    name
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}
fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}
fn filter(pattern: &str) -> Result<Option<Regex>> {
    if pattern.is_empty() {
        return Ok(None);
    }
    Regex::new(pattern)
        .map(Some)
        .map_err(|err| invalid(format!("info filter: {err}")))
}

fn subscription(input: &str, filter: Option<&Regex>) -> Result<(SourceInspection, Value)> {
    let mut warnings = vec![];
    let mut document = match serde_yaml_ng::from_str::<Value>(&input.replace("\n\t", "\n  ")) {
        Ok(value)
            if [
                "proxies",
                "proxy-groups",
                "rules",
                "proxy-providers",
                "rule-providers",
            ]
            .iter()
            .any(|key| value.get(key).is_some()) =>
        {
            value
        }
        _ => links(input.trim(), &mut warnings)?,
    };
    for key in ["proxies", "proxy-groups", "rules"] {
        if document[key].is_null() {
            document[key] = json!([]);
        }
        if !document[key].is_array() {
            return Err(invalid(format!("{key} must be a list")));
        }
    }
    let mut taken = HashSet::new();
    let mut nodes = vec![];
    if let Some(proxies) = document["proxies"].as_array_mut() {
        proxies.retain_mut(|proxy| {
            let original = text(&proxy["name"]);
            if original.is_empty() || proxy["port"] == 0 {
                return false;
            }
            let name = unique(&mut taken, original, "");
            if name != original {
                warnings.push(SourceWarning {
                    code: "renamed".into(),
                    detail: format!("{original}: renamed {name}"),
                });
            }
            let kind = text(&proxy["type"]);
            nodes.push(SourceNode {
                region: region(&name).into(),
                info: filter.is_some_and(|regex| regex.is_match(&name)),
                mesh: matches!(kind, "tailscale" | "zerotier" | "easytier"),
                kind: adapter(kind).into(),
                name: name.clone(),
            });
            proxy["name"] = Value::String(name);
            true
        });
    }
    let rule_count = list(&document["rules"]).len() as u32;
    Ok((
        SourceInspection {
            nodes,
            warnings,
            rule_count,
            has_rules: rule_count > 0,
            routing_json: (rule_count > 0).then(|| json!({"proxy-groups":document["proxy-groups"],"rules":document["rules"],"rule-providers":document["rule-providers"]}).to_string()),
            group_count: list(&document["proxy-groups"]).len() as u32,
        },
        document,
    ))
}

fn compose(source: &Composition) -> Result<(CompositionReport, Value)> {
    let plan: Value =
        serde_json::from_str(&source.plan_json).map_err(|err| invalid(format!("plan: {err}")))?;
    if plan["version"] != 1 {
        return Err(invalid(format!(
            "plan: plan version {} is not supported; this core reads version 1",
            plan["version"]
        )));
    }
    if !plan["rules"].is_null() && !plan["rules"].is_array() {
        return Err(invalid("plan: rules must be a list"));
    }
    let filter = filter(&source.info_filter)?;
    let english = plan["locale"] == "en";
    let (proxy, auto) = if english {
        ("Proxy", "Auto")
    } else {
        ("节点选择", "自动选择")
    };
    let mut taken: HashSet<_> = BUILTINS
        .into_iter()
        .chain([proxy, auto])
        .map(String::from)
        .collect();
    let mut groups = vec![];
    for (id, name) in [("proxy", proxy), ("auto", auto)] {
        groups.push(ComposedGroup {
            id: id.into(),
            name: name.into(),
            kind: "builtin".into(),
            region: String::new(),
            node_count: 0,
        });
    }
    for (code, zh, en, _) in REGIONS {
        let name = if english { en } else { zh };
        taken.insert(name.into());
        groups.push(ComposedGroup {
            id: format!("region:{code}"),
            name: name.into(),
            kind: "region".into(),
            region: code.into(),
            node_count: 0,
        });
    }
    let mut nodes = vec![];
    for sub in &source.sources {
        let (inspection, _) = subscription(&sub.yaml, filter.as_ref())
            .map_err(|err| invalid(format!("subscription '{}': {}", sub.name, err.message)))?;
        for node in inspection
            .nodes
            .into_iter()
            .filter(|node| !node.info && !node.mesh)
        {
            let name = unique(&mut taken, &node.name, &format!(" · {}", sub.name));
            nodes.push(PoolNode {
                name,
                original_name: node.name,
                source_id: sub.id.clone(),
                kind: node.kind,
                region: node.region,
            });
        }
    }
    let mut runtime = vec![];
    groups.retain_mut(|group| {
        if group.id == "proxy" {
            return true;
        }
        let mut members: Vec<_> = nodes
            .iter()
            .filter(|node| group.id == "auto" || node.region == group.region)
            .map(|node| node.name.as_str())
            .collect();
        group.node_count = members.len() as u32;
        if members.is_empty() {
            if group.id != "auto" {
                return false;
            }
            members.push("DIRECT");
        }
        runtime.push(json!({"name":group.name,"type":"url-test","proxies":members}));
        true
    });
    let members: Vec<_> = groups
        .iter()
        .skip(1)
        .map(|group| group.name.as_str())
        .chain(["DIRECT"])
        .collect();
    runtime.insert(0, json!({"name":proxy,"type":"select","proxies":members}));
    let entries = list(&plan["groups"]);
    if !entries.is_empty() {
        groups.clear();
        runtime.clear();
        for entry in entries {
            let conditions = &entry["members"];
            let mut members: Vec<_> = list(&conditions["others"])
                .iter()
                .map(|id| {
                    entries
                        .iter()
                        .find(|g| g["id"] == *id)
                        .and_then(|g| g["name"].as_str())
                        .unwrap_or_else(|| text(id))
                })
                .collect();
            let others = members.len();
            members.extend(
                nodes
                    .iter()
                    .filter(|node| {
                        conditions["all"] == true
                            || list(&conditions["regions"])
                                .iter()
                                .any(|region| region == &node.region)
                            || list(&conditions["nodes"]).iter().any(|n| {
                                n["source"] == node.source_id && n["name"] == node.original_name
                            })
                    })
                    .map(|node| node.name.as_str()),
            );
            let name = entry["name"].as_str().unwrap_or_else(|| text(&entry["id"]));
            groups.push(ComposedGroup {
                id: text(&entry["id"]).into(),
                name: name.into(),
                kind: text(&entry["kind"]).into(),
                region: String::new(),
                node_count: (members.len() - others) as u32,
            });
            if members.is_empty() {
                members.push("DIRECT");
            }
            runtime.push(json!({"name":name,"type":entry["type"],"proxies":members}));
        }
    }
    let mut warnings = vec![];
    let mut resolve = |entry: &str, target: &str| -> String {
        if BUILTINS.contains(&target) {
            return target.into();
        }
        if let Some(group) = groups.iter().find(|group| group.id == target) {
            return group.name.clone();
        }
        let reason = if target.starts_with("region:") {
            "region_empty"
        } else {
            "group_empty"
        };
        warnings.push(CompositionWarning {
            entry_id: entry.into(),
            reason: reason.into(),
            target: target.into(),
        });
        proxy.into()
    };
    let mut rules = vec![];
    for entry in list(&plan["rules"]) {
        if entry["enabled"] == false {
            continue;
        }
        let id = text(&entry["id"]);
        let wanted = text(&entry["target"]);
        if id.is_empty() || wanted.is_empty() || !entry["items"].is_array() {
            return Err(invalid("plan: a rule needs an id, target and items"));
        }
        let target = resolve(id, wanted);
        for item in list(&entry["items"]) {
            if text(&item["type"]).is_empty() || !item["value"].is_string() {
                return Err(invalid(format!("plan: invalid rule item in {id}")));
            }
            rules.push(Rule {
                entry_id: id.into(),
                kind: text(&item["type"]).to_ascii_uppercase(),
                payload: text(&item["value"]).into(),
                proxy: target.clone(),
            });
        }
    }
    let fallback = plan["fallback"]
        .as_str()
        .filter(|name| !name.is_empty())
        .unwrap_or("proxy");
    rules.push(Rule {
        kind: "MATCH".into(),
        payload: String::new(),
        proxy: resolve("fallback", fallback),
        entry_id: "fallback".into(),
    });
    let proxies: Vec<_> = nodes
        .iter()
        .map(|node| json!({"name":node.name,"type":node.kind}))
        .collect();
    let lines: Vec<_> = rules
        .iter()
        .map(|rule| {
            if rule.kind == "MATCH" {
                format!("MATCH,{}", rule.proxy)
            } else {
                format!("{},{},{}", rule.kind, rule.payload, rule.proxy)
            }
        })
        .collect();
    Ok((
        CompositionReport {
            nodes,
            groups,
            rules,
            warnings,
            mesh: vec![],
        },
        json!({"proxies":proxies,"proxy-groups":runtime,"rules":lines}),
    ))
}

fn names(document: &Value) -> HashSet<String> {
    BUILTINS
        .into_iter()
        .chain(
            ["proxies", "proxy-groups"]
                .into_iter()
                .flat_map(|key| list(&document[key]))
                .filter_map(|item| item["name"].as_str()),
        )
        .map(String::from)
        .collect()
}

fn rule_target(line: &str) -> Option<&str> {
    let mut parts = line.split(',').map(str::trim);
    match parts.next()? {
        "AND" | "OR" | "NOT" | "SUB-RULE" => None,
        "MATCH" => Some(parts.next().unwrap_or_default()),
        _ => Some(parts.nth(1).unwrap_or_default()),
    }
}

fn repair(document: &mut Value) {
    loop {
        let known = names(document);
        let Some(groups) = document["proxy-groups"].as_array_mut() else {
            break;
        };
        let before = groups.len();
        groups.retain_mut(|group| {
            if let Some(members) = group.get_mut("proxies").and_then(Value::as_array_mut) {
                members.retain(|member| known.contains(text(member)));
                if !members.is_empty() {
                    return true;
                }
            }
            !list(&group["use"]).is_empty() || group["include-all"] == true
        });
        if before == groups.len() {
            if let Some(rules) = document["rules"].as_array_mut() {
                rules.retain(|line| {
                    rule_target(text(line)).is_none_or(|target| known.contains(target))
                });
            }
            break;
        }
    }
}

fn configured(config: &TunnelConfig) -> Result<(Option<CompositionReport>, Vec<ProxyGroup>)> {
    let (report, mut document) = match &config.source {
        ConfigSource::Yaml(input) => {
            if input.trim().is_empty() {
                return Err(invalid("the configuration is empty"));
            }
            let (_, mut document) = subscription(input, None)?;
            repair(&mut document);
            (None, document)
        }
        ConfigSource::Composition(source) => {
            let (report, document) = compose(source)?;
            (Some(report), document)
        }
    };
    for (index, input) in config.overrides.iter().enumerate() {
        let label = format!("override {}: ", index + 1);
        let patch: Value =
            serde_yaml_ng::from_str(input).map_err(|err| invalid(format!("{label}{err}")))?;
        if patch.is_null() {
            continue;
        }
        if !patch.is_object() {
            return Err(invalid(format!("{label}not a YAML mapping")));
        }
        for key in ["rules", "proxies", "proxy-groups"] {
            if let Some(replacement) = patch.get(key) {
                document[key] = replacement.clone();
            }
            for prefix in ["prepend", "append"] {
                let insert = format!("{prefix}-{key}");
                if let Some(items) = patch.get(&insert) {
                    let (Some(items), Some(current)) =
                        (items.as_array(), document[key].as_array_mut())
                    else {
                        return Err(invalid(format!("{label}{insert} and {key} must be lists")));
                    };
                    let position = if prefix == "prepend" {
                        0
                    } else {
                        current.len()
                    };
                    current.splice(position..position, items.iter().cloned());
                }
            }
            if !document[key].is_array() {
                return Err(invalid(format!("{label}{key} must be a list")));
            }
        }
    }
    let known = names(&document);
    let nodes = list(&document["proxies"]);
    let definitions = list(&document["proxy-groups"]);
    let kinds: HashMap<_, _> = nodes
        .iter()
        .chain(definitions)
        .map(|item| (text(&item["name"]), adapter(text(&item["type"]))))
        .collect();
    let proxy = |name: &str| Proxy {
        name: name.into(),
        kind: kinds
            .get(name)
            .copied()
            .unwrap_or(match name {
                "DIRECT" => "Direct",
                "REJECT" => "Reject",
                _ => name,
            })
            .into(),
        delay_ms: None,
        tcp_delay_ms: None,
    };
    let mut groups = vec![];
    for (index, group) in definitions.iter().enumerate() {
        let name = text(&group["name"]);
        if name.is_empty() || (!group["proxies"].is_null() && !group["proxies"].is_array()) {
            return Err(invalid(format!("invalid proxy group[{index}]")));
        }
        let mut proxies = vec![];
        for member in list(&group["proxies"]).iter().map(text) {
            if !known.contains(member) {
                return Err(invalid(format!(
                    "proxy group[{index}]: {name}: '{member}' not found"
                )));
            }
            proxies.push(proxy(member));
        }
        if group["include-all"] == true {
            proxies.extend(nodes.iter().map(|node| proxy(text(&node["name"]))));
        }
        groups.push(ProxyGroup {
            name: name.into(),
            kind: adapter(text(&group["type"])).into(),
            now: proxies
                .first()
                .map(|member| member.name.clone())
                .unwrap_or_default(),
            proxies,
        });
    }
    for (index, line) in list(&document["rules"]).iter().enumerate() {
        let line = text(line);
        if let Some(target) = rule_target(line)
            && !known.contains(target)
        {
            return Err(invalid(format!(
                "rules[{index}] [{line}] error: proxy [{target}] not found"
            )));
        }
    }
    let proxies = std::iter::once(proxy("DIRECT"))
        .chain(
            definitions
                .iter()
                .chain(nodes)
                .map(|item| proxy(text(&item["name"]))),
        )
        .collect();
    groups.push(ProxyGroup {
        name: "GLOBAL".into(),
        kind: "Selector".into(),
        now: "DIRECT".into(),
        proxies,
    });
    Ok((report, groups))
}

#[derive(Default)]
pub struct Recorder(Mutex<Vec<String>>);
impl Recorder {
    pub fn calls(&self) -> Vec<String> {
        lock(&self.0).clone()
    }
    fn record(&self, name: &str) {
        lock(&self.0).push(name.into());
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poison| poison.into_inner())
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Op {
    RegisterWarp,
    ListVpnGate,
    GetInfo,
    GetStatus,
    PrepareStart,
    Validate,
    Start,
    Reload,
    Stop,
    SetMode,
    SetSystemProxy,
    InspectSource,
    ListGroups,
    SelectProxy,
    HealthCheck,
    PollTraffic,
    PollConnections,
    CloseConnection,
    CloseAllConnections,
    PollLogs,
    Claim,
    TakeOver,
    DeactivateExtension,
}

impl Op {
    fn name(self) -> &'static str {
        match self {
            Self::RegisterWarp => "register_warp",
            Self::ListVpnGate => "list_vpn_gate",
            Self::GetInfo => "get_info",
            Self::GetStatus => "get_status",
            Self::PrepareStart => "prepare_start",
            Self::Validate => "validate",
            Self::Start => "start",
            Self::Reload => "reload",
            Self::Stop => "stop",
            Self::SetMode => "set_mode",
            Self::SetSystemProxy => "set_system_proxy",
            Self::InspectSource => "inspect_source",
            Self::ListGroups => "list_groups",
            Self::SelectProxy => "select_proxy",
            Self::HealthCheck => "health_check",
            Self::PollTraffic => "poll_traffic",
            Self::PollConnections => "poll_connections",
            Self::CloseConnection => "close_connection",
            Self::CloseAllConnections => "close_all_connections",
            Self::PollLogs => "poll_logs",
            Self::Claim => "claim",
            Self::TakeOver => "take_over",
            Self::DeactivateExtension => "deactivate_extension",
        }
    }
}

pub struct FakeKernel {
    recorder: Recorder,
    state: Mutex<State>,
}

struct State {
    status: HostStatus,
    takeover: Takeover,
    available: bool,
    prepared: bool,
    ownership: Ownership,
    failures: HashMap<Op, VecDeque<KernelError>>,
    groups: Vec<ProxyGroup>,
    connections: Vec<Connection>,
    logs: Vec<LogEntry>,
    log_level: Option<LogLevel>,
    seed: u64,
    now: u64,
    uploaded: u64,
    downloaded: u64,
}

impl Default for FakeKernel {
    fn default() -> Self {
        Self::new()
    }
}
impl FakeKernel {
    pub fn new() -> Self {
        Self::seeded(1)
    }
    pub fn seeded(seed: u64) -> Self {
        Self {
            recorder: Recorder::default(),
            state: Mutex::new(State {
                status: HostStatus {
                    state: RunState::Stopped,
                    mode: Mode::Rule,
                    started_at_unix_ms: 0,
                    memory_bytes: 0,
                    connection_count: 0,
                    tun_enabled: false,
                    system_proxy_enabled: false,
                    recovery_state: RecoveryState::None,
                    recovery_error: String::new(),
                },
                takeover: Takeover::Settings,
                available: true,
                prepared: false,
                ownership: Ownership::Available,
                failures: HashMap::new(),
                groups: vec![],
                connections: vec![],
                logs: vec![],
                log_level: None,
                seed,
                now: 1_700_000_000_000,
                uploaded: 0,
                downloaded: 0,
            }),
        }
    }
    pub fn recorder(&self) -> &Recorder {
        &self.recorder
    }
    pub fn fail_next(&self, op: Op, error: KernelError) {
        lock(&self.state)
            .failures
            .entry(op)
            .or_default()
            .push_back(error);
    }
    pub fn set_core_available(&self, available: bool) {
        let mut state = lock(&self.state);
        state.available = available;
        state.prepared = false;
    }
    pub fn set_takeover(&self, takeover: Takeover) {
        lock(&self.state).takeover = takeover;
    }
    fn operation(&self, op: Op) -> Result<MutexGuard<'_, State>> {
        let mut state = lock(&self.state);
        self.recorder.record(op.name());
        if let Some(err) = state.failures.get_mut(&op).and_then(VecDeque::pop_front) {
            if op == Op::Start
                && !state.running()
                && matches!(err.code, ErrorCode::ApplyFailed | ErrorCode::InboundFailed)
            {
                state.status.state = RunState::Failed;
            }
            return Err(err);
        }
        Ok(state)
    }
}

impl State {
    fn running(&self) -> bool {
        self.status.state == RunState::Running
    }
    fn require_running(&self) -> Result<()> {
        if self.running() {
            Ok(())
        } else {
            Err(error(ErrorCode::NotRunning, "the core is not running"))
        }
    }
    fn require_core(&self) -> Result<()> {
        if self.available || self.prepared {
            Ok(())
        } else {
            Err(error(ErrorCode::NotRunning, "the tunnel is not connected"))
        }
    }
    fn random(&mut self) -> u64 {
        self.seed = self
            .seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.seed >> 32
    }
    fn apply(&mut self, config: &TunnelConfig) -> Result<Option<CompositionReport>> {
        let (report, mut groups) = configured(config)?;
        for group in &mut groups {
            if let Some(previous) = self
                .groups
                .iter()
                .find(|old| old.name == group.name && old.selectable())
                && group
                    .proxies
                    .iter()
                    .any(|member| member.name == previous.now)
            {
                group.now.clone_from(&previous.now);
            }
        }
        self.groups = groups;
        let options = taken_over(&config.options, self.takeover);
        self.status.tun_enabled = options.tun_enabled;
        self.status.system_proxy_enabled = options.system_proxy_enabled;
        self.logs.push(LogEntry {
            level: LogLevel::Info,
            message: "Configuration loaded".into(),
            time_unix_ms: self.now,
        });
        Ok(report)
    }
    fn chain(&self) -> Vec<String> {
        let mut next = match self.status.mode {
            Mode::Global => "GLOBAL",
            Mode::Direct => "DIRECT",
            Mode::Rule => self
                .groups
                .first()
                .filter(|group| group.name != "GLOBAL")
                .map_or("DIRECT", |group| &group.name),
        };
        let mut chain = vec![];
        while !next.is_empty() && !chain.iter().any(|name| name == next) {
            chain.push(next.to_owned());
            let Some(group) = self.groups.iter().find(|group| group.name == next) else {
                break;
            };
            next = &group.now;
        }
        chain
    }
    fn open(&mut self) {
        let number = self.random() % 200 + 1;
        let source = if self.status.tun_enabled {
            "198.18.0.1"
        } else {
            "127.0.0.1"
        };
        self.connections.push(Connection {
            id: format!("{}-{number}", self.now),
            host: format!("node{number}.example.net"),
            network: "tcp".into(),
            rule: "MATCH".into(),
            chains: self.chain(),
            process: "browser".into(),
            upload: 100 * number,
            download: 1000 * number,
            started_at_unix_ms: self.now,
            source: format!("{source}:{}", 50000 + number),
            destination: format!("192.0.2.{number}:443"),
            rule_entry_id: "fallback".into(),
        });
    }
}

#[async_trait::async_trait]
impl ExitsBackend for FakeKernel {
    async fn register_warp(
        &self,
        _via: &str,
        protocol: WarpProtocol,
        account: Option<&WarpAccount>,
    ) -> Result<WarpAccount> {
        self.operation(Op::RegisterWarp)?.require_running()?;
        Ok(WarpAccount {
            device_id: account.map_or_else(|| "device".into(), |old| old.device_id.clone()),
            token: "token".into(),
            protocol,
            private_key: "private".into(),
            peer_public_key: "peer".into(),
            endpoint: "example.org:443".into(),
            address_v4: "192.0.2.1".into(),
            address_v6: String::new(),
            client_id: String::new(),
            registered_at_unix_ms: 1234,
        })
    }
    async fn list_vpn_gate(&self, _via: &str) -> Result<Vec<VpnGateServer>> {
        self.operation(Op::ListVpnGate)?.require_running()?;
        Ok(["KR", "JP", "US"]
            .into_iter()
            .map(|country| VpnGateServer {
                host_name: format!("vpn-{country}"),
                country: country.into(),
                ping_ms: 42,
                openvpn: OpenVpnOptions {
                    key: "vpn-key".into(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .collect())
    }
}

#[async_trait::async_trait]
impl KernelBackend for FakeKernel {
    fn exits(&self) -> Option<&dyn ExitsBackend> {
        Some(self)
    }
    fn capabilities(&self) -> Capabilities {
        let state = lock(&self.state);
        Capabilities {
            takeover: state.takeover,
            claims_owner: true,
            can_take_over: true,
            can_manage_extension: false,
            core_always_available: state.available,
        }
    }
    fn core_available(&self) -> bool {
        let state = lock(&self.state);
        state.available || state.prepared
    }
    async fn get_info(&self) -> Result<HostInfo> {
        let state = self.operation(Op::GetInfo)?;
        Ok(HostInfo {
            protocol_version: 1,
            service_version: "simulated".into(),
            core_version: "simulated".into(),
            state: state.status.state,
            ownership: state.ownership,
        })
    }
    async fn get_status(&self) -> Result<HostStatus> {
        let state = self.operation(Op::GetStatus)?;
        Ok(HostStatus {
            connection_count: state.connections.len() as u32,
            ..state.status.clone()
        })
    }
    async fn prepare_start(&self, _options: &RunOptions) -> Result<()> {
        self.operation(Op::PrepareStart)?.prepared = true;
        Ok(())
    }
    async fn validate(&self, config: &TunnelConfig) -> Result<Option<CompositionReport>> {
        self.operation(Op::Validate)?.require_core()?;
        configured(config).map(|(report, _)| report)
    }
    async fn start(&self, config: &TunnelConfig) -> Result<Option<CompositionReport>> {
        let mut state = self.operation(Op::Start)?;
        if state.running() {
            return Err(error(
                ErrorCode::AlreadyRunning,
                "the core is already running",
            ));
        }
        let report = state.apply(config)?;
        state.prepared = true;
        state.status.state = RunState::Running;
        state.status.started_at_unix_ms = state.now;
        state.status.memory_bytes = 48 * 1024 * 1024;
        state.uploaded = 0;
        state.downloaded = 0;
        for _ in 0..3 {
            state.now += 1;
            state.open();
        }
        Ok(report)
    }
    async fn reload(&self, config: &TunnelConfig) -> Result<Option<CompositionReport>> {
        let mut state = self.operation(Op::Reload)?;
        state.require_running()?;
        state.apply(config)
    }
    async fn stop(&self) -> Result<()> {
        let mut state = self.operation(Op::Stop)?;
        state.prepared = false;
        state.status.state = RunState::Stopped;
        state.status.started_at_unix_ms = 0;
        state.status.memory_bytes = 0;
        state.status.tun_enabled = false;
        state.status.system_proxy_enabled = false;
        state.connections.clear();
        state.groups.clear();
        state.logs.clear();
        state.log_level = None;
        Ok(())
    }
    async fn set_mode(&self, mode: Mode) -> Result<()> {
        self.operation(Op::SetMode)?.status.mode = mode;
        Ok(())
    }
    async fn set_system_proxy(&self, on: bool) -> Result<()> {
        self.operation(Op::SetSystemProxy)?
            .status
            .system_proxy_enabled = on;
        Ok(())
    }
    async fn inspect_source(&self, yaml: &str, info_filter: &str) -> Result<SourceInspection> {
        self.operation(Op::InspectSource)?.require_core()?;
        subscription(yaml, filter(info_filter)?.as_ref()).map(|(inspection, _)| inspection)
    }
    async fn list_groups(&self) -> Result<Vec<ProxyGroup>> {
        Ok(self.operation(Op::ListGroups)?.groups.clone())
    }
    async fn select_proxy(&self, group: &str, proxy: &str) -> Result<()> {
        let mut state = self.operation(Op::SelectProxy)?;
        let target = state
            .groups
            .iter_mut()
            .find(|item| item.name == group && item.selectable())
            .ok_or_else(|| {
                error(
                    ErrorCode::InvalidRequest,
                    format!("{group} is not a selector group"),
                )
            })?;
        if !target.proxies.iter().any(|member| member.name == proxy) {
            return Err(error(
                ErrorCode::InvalidRequest,
                format!("{proxy} is not in {group}"),
            ));
        }
        target.now = proxy.into();
        Ok(())
    }
    async fn health_check(&self, group: &str, test: DelayTest) -> Result<()> {
        let mut state = self.operation(Op::HealthCheck)?;
        let members = state
            .groups
            .iter()
            .find(|item| item.name == group)
            .ok_or_else(|| error(ErrorCode::InvalidRequest, format!("unknown group {group}")))?
            .proxies
            .clone();
        let mut delays = HashMap::new();
        for member in members {
            delays.insert(member.name, (state.random() % 200 + 20) as u32);
        }
        for item in &mut state.groups {
            for member in &mut item.proxies {
                if let Some(delay) = delays.get(&member.name) {
                    match test {
                        DelayTest::Http => member.delay_ms = Some(*delay),
                        DelayTest::Tcp => member.tcp_delay_ms = Some(delay / 3),
                    }
                }
            }
            if test == DelayTest::Http
                && item.kind == "URLTest"
                && let Some(best) = item
                    .proxies
                    .iter()
                    .filter(|member| member.delay_ms.is_some())
                    .min_by_key(|member| member.delay_ms)
            {
                item.now.clone_from(&best.name);
            }
        }
        Ok(())
    }
    async fn poll_traffic(&self) -> Result<Vec<TrafficSample>> {
        let mut state = self.operation(Op::PollTraffic)?;
        if !state.running() {
            return Ok(vec![]);
        }
        state.now += 1000;
        let up_bps = 60000 + state.random() % 1940000;
        let down_bps = 400000 + state.random() % 13600000;
        state.uploaded += up_bps;
        state.downloaded += down_bps;
        if state.connections.len() < 8 {
            state.open();
        }
        Ok(vec![TrafficSample {
            up_bps,
            down_bps,
            up_total: state.uploaded,
            down_total: state.downloaded,
        }])
    }
    async fn poll_connections(&self) -> Result<Vec<Connection>> {
        let mut state = self.operation(Op::PollConnections)?;
        let chain = state.chain();
        for flow in &mut state.connections {
            flow.chains.clone_from(&chain);
            flow.upload += 100;
            flow.download += 1000;
        }
        Ok(state.connections.clone())
    }
    async fn close_connection(&self, id: &str) -> Result<()> {
        let mut state = self.operation(Op::CloseConnection)?;
        state.require_running()?;
        state.connections.retain(|flow| flow.id != id);
        Ok(())
    }
    async fn close_all_connections(&self) -> Result<()> {
        let mut state = self.operation(Op::CloseAllConnections)?;
        state.require_running()?;
        state.connections.clear();
        Ok(())
    }
    async fn poll_logs(&self, level: LogLevel) -> Result<Vec<LogEntry>> {
        let mut state = self.operation(Op::PollLogs)?;
        if state
            .log_level
            .replace(level)
            .is_some_and(|old| old != level)
        {
            state.logs.clear();
            return Ok(vec![]);
        }
        if state.running() {
            let number = state.random() % 200 + 1;
            let time_unix_ms = state.now;
            state.logs.push(LogEntry {
                level: if number % 5 == 0 {
                    LogLevel::Warning
                } else {
                    LogLevel::Info
                },
                message: format!("[TCP] node{number}.example.net:443"),
                time_unix_ms,
            });
        }
        Ok(state
            .logs
            .drain(..)
            .filter(|entry| entry.level as u8 >= level as u8)
            .collect())
    }
    async fn claim(&self) -> Result<()> {
        self.operation(Op::Claim)?.ownership = Ownership::Caller;
        Ok(())
    }
    async fn take_over(&self, _helper: &dyn ElevatedHelper) -> Result<()> {
        self.operation(Op::TakeOver)?.ownership = Ownership::Caller;
        Ok(())
    }
    async fn deactivate_extension(&self, _timeout: Duration) -> Result<()> {
        drop(self.operation(Op::DeactivateExtension)?);
        Err(error(
            ErrorCode::UnsupportedMethod,
            "this host has no system extension",
        ))
    }
    async fn close(&self) {
        self.recorder.record("close");
    }
}
