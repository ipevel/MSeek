use crate::services::service;
use serde_json::{Value, json};
use store::{Plan, PlanGroup, PlanRule};
use uuid::Uuid;

fn new_id(prefix: &str) -> String {
    format!("{prefix}-{}", &Uuid::new_v4().simple().to_string()[..12])
}

#[cfg(test)]
fn builtin(id: &str, group_type: &str) -> PlanGroup {
    PlanGroup {
        id: id.into(),
        kind: "builtin".into(),
        group_type: group_type.into(),
        name: String::new(),
        conditions: json!({}),
        options: json!({}),
        hidden: false,
    }
}

pub(crate) fn blank(mut plan: Plan) -> Plan {
    let mut needed = std::collections::BTreeSet::from([plan.fallback.clone()]);
    loop {
        let count = needed.len();
        for group in &plan.groups {
            if needed.contains(&group.id) {
                needed.extend(
                    group.conditions["others"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .map(str::to_owned),
                );
            }
        }
        if count == needed.len() {
            break;
        }
    }
    plan.groups.retain(|group| needed.contains(&group.id));
    plan.rules.clear();
    plan.rule_providers.clear();
    plan
}

pub(crate) fn copy_plan(mut plan: Plan, name: &str) -> Plan {
    plan.id = new_id("p");
    plan.source_id = None;
    plan.name = name.into();
    for rule in &mut plan.rules {
        rule.id = new_id("r");
    }
    plan
}

mod editor;
pub(crate) use editor::{extract, from_view, parse_template, view};
pub fn default_plan(name: &str) -> Plan {
    editor::template(name)
}

fn group_entry(group: &PlanGroup) -> Value {
    let mut entry = json!({"id": group.id, "kind": group.kind, "type": group.group_type});
    if group.kind != "region" && !group.name.is_empty() {
        entry["name"] = json!(group.name);
    }
    if group.hidden {
        entry["hidden"] = Value::Bool(true);
    }
    if group.kind != "region"
        && group
            .conditions
            .as_object()
            .is_some_and(|members| !members.is_empty())
    {
        entry["members"] = group.conditions.clone();
    }
    if group
        .options
        .as_object()
        .is_some_and(|options| !options.is_empty())
    {
        entry["options"] = group.options.clone();
    }
    entry
}

fn item(kind: &str, value: &str, no_resolve: bool) -> Value {
    let mut result = json!({"type": kind, "value": value});
    if no_resolve {
        result["no_resolve"] = Value::Bool(true);
    }
    result
}

fn domain(written: &str) -> Value {
    if let Some(value) = written.strip_prefix('=') {
        item("DOMAIN", value, false)
    } else if let Some(value) = written.strip_prefix('~') {
        item("DOMAIN-KEYWORD", value, false)
    } else {
        item("DOMAIN-SUFFIX", written, false)
    }
}

fn rule_entry(rule: &PlanRule) -> Option<Value> {
    let content = &rule.content;
    let no_resolve = content["no_resolve"].as_bool().unwrap_or(true);
    let items: Vec<Value> = match rule.kind.as_str() {
        "service" => service(content["service"].as_str()?)?
            .matches
            .iter()
            .map(|clause| item(&clause.kind, &clause.value, clause.no_resolve))
            .collect(),
        "category" => {
            let kind = content["type"].as_str()?;
            vec![item(
                kind,
                content["value"].as_str()?,
                kind == "GEOIP" && no_resolve,
            )]
        }
        kind => content["items"]
            .as_array()?
            .iter()
            .filter_map(|entry| match kind {
                "domain" => entry.as_str().map(domain),
                "ip" => {
                    let cidr = entry.as_str()?;
                    let family = if cidr.contains(':') {
                        "IP-CIDR6"
                    } else {
                        "IP-CIDR"
                    };
                    Some(item(family, cidr, no_resolve))
                }
                _ => entry.is_object().then(|| entry.clone()),
            })
            .collect(),
    };
    if items.is_empty() {
        return None;
    }
    let mut entry =
        json!({"id": rule.id, "kind": rule.kind, "enabled": rule.enabled, "target": rule.target});
    entry["items"] = Value::Array(items);
    if rule.kind == "service" {
        entry["service"] = content["service"].clone();
    }
    Some(entry)
}

fn project_egress(stored: &Value) -> serde_json::Map<String, Value> {
    let mut result = serde_json::Map::new();
    for key in ["warp", "vpngate"] {
        let exit = &stored[key];
        if exit["enabled"] != true {
            continue;
        }
        let via = exit["via"]
            .as_str()
            .filter(|via| !via.is_empty())
            .unwrap_or("proxy");
        let mut projected = json!({"via": via});
        if key == "vpngate" {
            let countries = exit["countries"].as_array().map_or_else(
                || vec!["JP".into()],
                |codes| {
                    codes
                        .iter()
                        .filter_map(Value::as_str)
                        .filter(|code| code.chars().count() == 2)
                        .map(str::to_uppercase)
                        .collect()
                },
            );
            projected["countries"] = json!(countries);
            projected["count"] = json!(exit["count"].as_i64().unwrap_or(5).clamp(1, 10));
            projected["mode"] = json!(if exit["mode"] == "single" {
                "single"
            } else {
                "per-site"
            });
        }
        result.insert(key.into(), projected);
    }
    result
}

pub fn plan_json(plan: &Plan, locale: &str) -> String {
    let mut document = json!({"version": 1, "locale": locale, "fallback": plan.fallback});
    document["groups"] = Value::Array(plan.groups.iter().map(group_entry).collect());
    document["rules"] = Value::Array(plan.rules.iter().filter_map(rule_entry).collect());
    let mut providers = serde_json::Map::new();
    for entry in document["rules"].as_array().unwrap() {
        for item in entry["items"].as_array().unwrap() {
            if item["type"] == "RULE-SET"
                && let Some(name) = item["value"].as_str()
                && let Some(provider) = editor::resource()["rule-providers"].get(name)
            {
                providers.insert(name.into(), provider.clone());
            }
        }
    }
    providers.extend(plan.rule_providers.clone());
    if !providers.is_empty() {
        document["rule_providers"] = Value::Object(providers);
    }
    let egress = project_egress(&plan.egress);
    if !egress.is_empty() {
        document["egress"] = Value::Object(egress);
    }
    document.to_string()
}

#[cfg(test)]
mod tests;
