use super::*;
use client::{Rule, RuleMatch};
use serde_json::Value;
use std::net::IpAddr;

fn parse(line: &str) -> Option<Rule> {
    let (kind, rest) = line.split_once(',')?;
    let kind = kind.trim().to_ascii_uppercase();
    let rest = rest.strip_suffix(",no-resolve").unwrap_or(rest);
    let (payload, proxy) = if kind == "MATCH" {
        ("", rest)
    } else {
        rest.rsplit_once(',')?
    };
    Some(Rule {
        kind,
        payload: payload.trim().into(),
        proxy: proxy.trim().into(),
        entry_id: "configuration".into(),
    })
}

fn lines(value: &Value) -> Vec<Rule> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter_map(parse)
        .collect()
}

impl Tunnel {
    pub(super) async fn configured_rules(&self, config: TunnelConfig) -> Vec<Rule> {
        let yaml = |text: &str| serde_yaml_ng::from_str::<Value>(text).unwrap_or_default();
        let mut rules = match &config.source {
            ConfigSource::Yaml(text) => lines(&yaml(text)["rules"]),
            ConfigSource::Composition(source) => {
                let backend = &self.core.deps.backend;
                if backend.core_available()
                    && let Ok(Some(report)) = backend.validate(&config).await
                    && !report.rules.is_empty()
                {
                    return report.rules;
                }
                let plan: Value = serde_json::from_str(&source.plan_json).unwrap_or_default();
                let label = |id: &Value| {
                    plan["groups"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .find(|group| group["id"] == *id)
                        .and_then(|group| group["name"].as_str())
                        .or_else(|| id.as_str())
                        .unwrap_or_default()
                        .to_owned()
                };
                let mut rules = Vec::new();
                for entry in plan["rules"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|entry| entry["enabled"] != false)
                {
                    for clause in entry["items"].as_array().into_iter().flatten() {
                        rules.push(Rule {
                            kind: clause["type"].as_str().unwrap_or_default().into(),
                            payload: clause["value"].as_str().unwrap_or_default().into(),
                            proxy: label(&entry["target"]),
                            entry_id: "configuration".into(),
                        });
                    }
                }
                rules.push(Rule {
                    kind: "MATCH".into(),
                    payload: String::new(),
                    proxy: label(&plan["fallback"]),
                    entry_id: "configuration".into(),
                });
                rules
            }
        };
        for text in &config.overrides {
            let patch = yaml(text);
            if patch["rules"].is_array() {
                rules = lines(&patch["rules"]);
            }
            rules.splice(..0, lines(&patch["prepend-rules"]));
            rules.extend(lines(&patch["append-rules"]));
        }
        rules
    }
}

pub(super) fn test(
    rules: Vec<Rule>,
    host: &str,
    port: u16,
    network: &str,
    stack: IpStack,
) -> RuleMatch {
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    let address = host.parse::<IpAddr>().ok();
    if stack == IpStack::Ipv4 && address.is_some_and(|ip| ip.to_canonical().is_ipv6()) {
        return RuleMatch {
            matched: false,
            index: 0,
            rule: None,
            chain: vec!["REJECT".into()],
            resolved_ip: String::new(),
        };
    }
    let port = if port == 0 { 443 } else { port };
    let mut uncertain = None;
    for (index, rule) in rules.into_iter().enumerate() {
        let value = rule.payload.to_ascii_lowercase();
        let matches = match rule.kind.as_str() {
            "DOMAIN" => host == value,
            "DOMAIN-SUFFIX" => host == value || host.ends_with(&format!(".{value}")),
            "DOMAIN-KEYWORD" => host.contains(&value),
            "DOMAIN-REGEX" => fancy_regex::Regex::new(&rule.payload)
                .is_ok_and(|pattern| pattern.is_match(&host).unwrap_or(false)),
            "DOMAIN-WILDCARD" => {
                let pattern = fancy_regex::escape(&value)
                    .replace("\\*", ".*")
                    .replace("\\?", ".");
                fancy_regex::Regex::new(&format!("^{pattern}$"))
                    .is_ok_and(|pattern| pattern.is_match(&host).unwrap_or(false))
            }
            "IP-CIDR" | "IP-CIDR6" => address.is_some_and(|ip| {
                value
                    .parse::<ipnet::IpNet>()
                    .is_ok_and(|net| net.contains(&ip))
            }),
            "NETWORK" => value.eq_ignore_ascii_case(network),
            "DST-PORT" => value == port.to_string(),
            "GEOIP" | "GEOSITE" | "RULE-SET" => {
                if host == value || host == format!("{}:{value}", rule.kind.to_ascii_lowercase()) {
                    true
                } else {
                    uncertain.get_or_insert((index, rule));
                    continue;
                }
            }
            "MATCH" => true,
            _ => false,
        };
        if matches {
            if rule.kind == "MATCH" && uncertain.is_some() {
                break;
            }
            let needs = matches!(rule.kind.as_str(), "GEOIP" | "GEOSITE");
            return result(index, Some(rule), needs);
        }
    }
    if let Some((index, rule)) = uncertain {
        return result(index, Some(rule), true);
    }
    result(0, None, false)
}

fn result(index: usize, rule: Option<Rule>, needs: bool) -> RuleMatch {
    RuleMatch {
        matched: rule.is_some() && !needs,
        index: index as u32,
        rule,
        chain: vec![
            if needs {
                "configuration: needs the kernel"
            } else {
                "configuration"
            }
            .into(),
        ],
        resolved_ip: String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ordered_configuration_rules() {
        let run = |host| {
            test(
                [
                    "DOMAIN-SUFFIX,example.org,DIRECT",
                    "IP-CIDR6,2001:db8::/32,REJECT,no-resolve",
                    "MATCH,Proxy",
                ]
                .into_iter()
                .filter_map(parse)
                .collect(),
                host,
                0,
                "tcp",
                IpStack::Auto,
            )
        };
        assert_eq!(run("A.example.org").index, 0);
        assert_eq!(run("2001:db8::1").index, 1);
        assert_eq!(run("nonexample.org").index, 2);
        let geo = test(
            vec![parse("GEOIP,CN,DIRECT").unwrap()],
            "1.2.3.4",
            0,
            "tcp",
            IpStack::Auto,
        );
        assert!(!geo.matched && geo.chain[0].contains("needs the kernel"));
    }

    #[test]
    fn ipv4_only_rejects_ipv6_before_the_rules() {
        let rules = || {
            ["IP-CIDR6,2001:db8::/32,DIRECT,no-resolve", "MATCH,Proxy"]
                .into_iter()
                .filter_map(parse)
                .collect()
        };
        for stack in [IpStack::Auto, IpStack::PreferIpv6] {
            let found = test(rules(), "2001:db8::1", 0, "tcp", stack);
            assert_eq!((found.matched, found.index), (true, 0));
        }
        let rejected = test(rules(), "2001:db8::1", 0, "tcp", IpStack::Ipv4);
        assert!(!rejected.matched && rejected.rule.is_none());
        assert_eq!(rejected.chain, ["REJECT"]);
        for host in ["example.org", "192.0.2.1", "::ffff:192.0.2.1"] {
            let found = test(rules(), host, 0, "tcp", IpStack::Ipv4);
            assert_eq!((found.matched, found.index), (true, 1), "{host}");
        }
    }
}
