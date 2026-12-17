use super::*;
use std::sync::LazyLock;

pub(super) fn resource() -> &'static Value {
    static TEMPLATE: LazyLock<Value> = LazyLock::new(|| {
        serde_yaml_ng::from_str(
            &include_str!("../../../../resources/routing/template.yaml").replace(
                "{rules}",
                "https://raw.githubusercontent.com/openweir/subconv/rules",
            ),
        )
        .expect("bundled routing template")
    });
    &TEMPLATE
}

pub(super) fn template(name: &str) -> Plan {
    parse_template(name, resource()).expect("valid template")
}

pub(crate) fn parse_template(name: &str, data: &Value) -> Option<Plan> {
    let bundled = resource()["proxy-groups"].as_array()?;
    for group in data["proxy-groups"].as_array()? {
        if let Some(url) = group.get("url")
            && !bundled.iter().any(|known| known.get("url") == Some(url))
        {
            return None;
        }
    }
    parse_routing(name, data, &[])
}

pub(crate) fn extract(
    profile: &store::Profile,
    inspection: &client::SourceInspection,
) -> Option<Plan> {
    if !inspection.has_rules || inspection.template() {
        return None;
    }
    let data: Value = serde_json::from_str(inspection.routing_json.as_deref()?).ok()?;
    let mut plan = parse_routing(&profile.name, &data, &inspection.nodes)?;
    plan.id = new_id("p");
    plan.source_id = Some(profile.id.as_str().into());
    Some(plan)
}

fn parse_routing(name: &str, data: &Value, nodes: &[client::SourceNode]) -> Option<Plan> {
    let names: std::collections::HashMap<_, _> = nodes
        .iter()
        .map(|n| (n.name.as_str(), crate::regions::region_of(&n.name)))
        .collect();
    let groups: Vec<_> = data["proxy-groups"]
        .as_array()
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .map(|group| {
            let mut settings = json!({});
            for key in [
                "interval",
                "url",
                "tolerance",
                "timeout",
                "lazy",
                "strategy",
            ] {
                if let Some(value) = group.get(key) {
                    settings[key] = value.clone();
                }
            }
            let mut members = json!({});
            if let Some(pattern) = group.get("exclude-filter") {
                members["exclude"] = json!({"mode": "regex", "pattern": pattern});
            }
            let mut all = group["include-all"] == true || group["include-all-proxies"] == true;
            let mut options = Vec::new();
            let mut node_order = Vec::new();
            let mut regions = std::collections::HashSet::new();
            for member in group["proxies"].as_array().into_iter().flatten() {
                if let Some(&region) = member.as_str().and_then(|name| names.get(name)) {
                    regions.insert(region);
                    node_order.push(json!({"name": member, "after": options.len()}));
                } else {
                    options.push(member);
                }
            }
            if !regions.is_empty() {
                members["node_order"] = json!(node_order);
                if regions.len() == 1 && !regions.contains("ZZ") && !all {
                    members["regions"] = json!(regions);
                } else {
                    all = true;
                }
            }
            if let Some(pattern) = group
                .get("filter")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                && regions.is_empty()
            {
                members["name"] = json!({"mode":"regex","pattern":pattern});
                all = false;
            }
            json!({
                "name": group["name"], "type": group["type"],
                "options": options,
                "nodes": all, "members": members, "settings": settings
            })
        })
        .collect();
    let mut rules = Vec::new();
    for line in data["rules"].as_array()? {
        let line = line.as_str()?.trim();
        let body = line.strip_suffix(",no-resolve").unwrap_or(line);
        let (clause, target) = body.rsplit_once(',')?;
        let (kind, value) = if clause == "MATCH" {
            ("MATCH", "")
        } else {
            clause.split_once(',')?
        };
        rules.push(json!({"kind":kind.trim(),"value":value,"target":target.trim(),"noResolve":body != line}));
    }
    from_view(
        "default",
        name,
        &json!({"groups":groups,"rules":rules}),
        json!({}),
        data["rule-providers"]
            .as_object()
            .cloned()
            .unwrap_or_default(),
    )
}

pub(crate) fn from_view(
    id: &str,
    name: &str,
    data: &Value,
    egress: Value,
    rule_providers: serde_json::Map<String, Value>,
) -> Option<Plan> {
    let mut groups = Vec::new();
    for group in data["groups"].as_array()? {
        let label = group["name"].as_str()?;
        let kind = group["type"].as_str()?;
        if label.trim().is_empty()
            || label.contains([',', '\n', '\r'])
            || matches!(
                label,
                "DIRECT" | "REJECT" | "GLOBAL" | "REJECT-DROP" | "PASS" | "COMPATIBLE"
            )
            || groups.iter().any(|old: &PlanGroup| old.name == label)
            || !matches!(kind, "select" | "url-test" | "fallback" | "load-balance")
        {
            return None;
        }
        let mut members = group.get("members").cloned().unwrap_or(json!({}));
        let mut options = group.get("settings").cloned().unwrap_or(json!({}));
        if !members.is_object() || !options.is_object() {
            return None;
        }
        members["all"] = json!(group["nodes"].as_bool()?);
        members["others"] = json!(group["options"].as_array()?);
        for key in [
            "url",
            "interval",
            "strategy",
            "tolerance",
            "timeout",
            "lazy",
        ] {
            if let Some(value) = group.get(key) {
                options[key] = value.clone();
            }
        }
        options["key"] = json!(
            group["key"]
                .as_str()
                .unwrap_or_else(|| label.trim_start_matches(|ch: char| !ch.is_alphanumeric()))
        );
        let builtin = match options["key"].as_str() {
            Some("Proxy") => Some("proxy"),
            Some("Auto") => Some("auto"),
            _ => None,
        };
        let gid = if let Some(id) = builtin {
            id.to_owned()
        } else if matches!(label, "proxy" | "auto") || label.starts_with("region:") {
            format!("custom:{label}")
        } else {
            label.to_owned()
        };
        groups.push(PlanGroup {
            id: gid,
            name: label.into(),
            kind: if builtin.is_some() {
                "builtin"
            } else {
                "custom"
            }
            .into(),
            group_type: kind.into(),
            conditions: members,
            options,
            hidden: false,
        });
    }
    let ids: std::collections::HashMap<_, _> = groups
        .iter()
        .map(|group| (group.name.clone(), group.id.clone()))
        .collect();
    let target = |label: &str| {
        ids.get(label).cloned().or_else(|| {
            (matches!(
                label,
                "DIRECT" | "REJECT" | "REJECT-DROP" | "proxy" | "auto"
            ) || label.starts_with("mesh:")
                || label.starts_with("egress:")
                || label.starts_with("region:"))
            .then(|| label.to_owned())
        })
    };
    for group in &mut groups {
        for other in group.conditions["others"].as_array_mut()? {
            *other = json!(target(other.as_str()?)?);
        }
    }
    let (last, entries) = data["rules"].as_array()?.split_last()?;
    if last["kind"] != "MATCH" {
        return None;
    }
    let mut rules = Vec::new();
    for entry in entries {
        let kind = entry["kind"].as_str()?;
        let value = entry["value"].as_str()?.trim();
        if kind == "MATCH"
            || kind.is_empty()
            || value.is_empty()
            || value.contains(['\r', '\n'])
            || (kind == "RULE-SET"
                && !rule_providers.contains_key(value)
                && resource()["rule-providers"].get(value).is_none())
        {
            return None;
        }
        rules.push(PlanRule {
            id: new_id("r"),
            kind: "raw".into(),
            enabled: true,
            target: target(entry["target"].as_str()?)?,
            content: json!({"items":[item(kind,value,entry["noResolve"]==true)]}),
        });
    }
    Some(Plan {
        id: id.into(),
        name: name.into(),
        fallback: target(last["target"].as_str()?)?,
        groups,
        rules,
        egress,
        source_id: None,
        rule_providers,
    })
}

pub(crate) fn view(plan: &Plan) -> Value {
    let label = |id: &str| {
        plan.groups
            .iter()
            .find(|group| group.id == id && !group.name.is_empty())
            .map_or_else(|| id.to_owned(), |group| group.name.clone())
    };
    let groups: Vec<_> = plan
        .groups
        .iter()
        .map(|group| {
            let options: Vec<_> = group.conditions["others"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(label)
                .collect();
            json!({
                "name": label(&group.id), "key": group.options["key"].as_str().unwrap_or(&group.id),
                "type": group.group_type, "nodes": group.conditions["all"] == true,
                "options": options, "members": group.conditions, "settings": group.options
            })
        })
        .collect();
    let mut rules = Vec::new();
    for entry in plan
        .rules
        .iter()
        .filter(|rule| rule.enabled)
        .filter_map(rule_entry)
    {
        for clause in entry["items"].as_array().unwrap() {
            let mut rule = json!({"kind":clause["type"],"value":clause["value"],"target":label(entry["target"].as_str().unwrap())});
            if clause["no_resolve"] == true {
                rule["noResolve"] = json!(true);
            }
            if clause["type"] == "RULE-SET" {
                let key = clause["value"].as_str().unwrap_or_default();
                rule["behavior"] = plan
                    .rule_providers
                    .get(key)
                    .unwrap_or(&resource()["rule-providers"][key])["behavior"]
                    .clone();
            }
            rules.push(rule);
        }
    }
    rules.push(json!({"kind":"MATCH","value":"","target":label(&plan.fallback)}));
    json!({"id":plan.id,"name":if plan.id=="default"{""}else{&plan.name},"builtin":plan.id=="default","groups":groups,"rules":rules})
}
