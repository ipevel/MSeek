use super::*;
use client::{Composition, ConfigSource, Proxy, TunnelConfig};
use serde_json::{Value, json};
use std::collections::HashSet;

#[derive(Default)]
pub(super) struct Configuration {
    pub groups: Vec<ProxyGroup>,
    pub endpoints: HashMap<String, (String, u16)>,
    pub regions: HashMap<String, String>,
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn yaml(input: &str) -> Value {
    serde_yaml_ng::from_str(input).unwrap_or_default()
}

fn members(plan: &Value, entry: &Value, nodes: &[Value]) -> Vec<String> {
    let conditions = &entry["members"];
    let mut names: Vec<_> = list(&conditions["others"])
        .iter()
        .map(|id| {
            list(&plan["groups"])
                .iter()
                .find(|g| g["id"] == *id)
                .and_then(|g| g["name"].as_str())
                .unwrap_or_else(|| text(id))
                .to_owned()
        })
        .collect();
    for node in nodes {
        let name = text(&node["name"]);
        let region = node["region"].as_str().unwrap_or_else(|| region_of(name));
        if conditions["all"] == true
            || list(&conditions["regions"]).iter().any(|r| r == region)
            || list(&conditions["nodes"])
                .iter()
                .any(|n| n["source"] == node["source"] && n["name"] == node["original"])
        {
            names.push(name.to_owned());
        }
    }
    if names.is_empty() {
        names.push("DIRECT".into());
    }
    names
}

async fn composed(
    backend: &dyn KernelBackend,
    config: &TunnelConfig,
    source: &Composition,
) -> Value {
    let mut nodes = Vec::new();
    let plan: Value = serde_json::from_str(&source.plan_json).unwrap_or_default();
    let mut groups = Vec::new();
    let mut originals = HashMap::new();
    for input in &source.sources {
        let document = yaml(&input.yaml);
        for node in list(&document["proxies"])
            .iter()
            .filter(|node| node.is_object())
        {
            originals.insert(
                (input.id.as_str(), text(&node["name"]).to_owned()),
                nodes.len(),
            );
            let mut node = node.clone();
            node["source"] = json!(input.id);
            node["original"] = node["name"].clone();
            nodes.push(node);
        }
        if !document["proxies"].is_array()
            && backend.core_available()
            && let Ok(read) = backend
                .inspect_source(&input.yaml, &source.info_filter)
                .await
        {
            nodes.extend(
                read.nodes
                    .into_iter()
                    .filter(|item| !item.info && !item.mesh)
                    .map(|node| json!({"name":node.name,"type":node.kind,"region":node.region})),
            );
        }
    }
    if backend.core_available()
        && let Ok(Some(report)) = backend.validate(config).await
        && !report.groups.is_empty()
    {
        let raw_nodes = std::mem::take(&mut nodes);
        let mut known = HashSet::new();
        let mut pool_node = |node: &client::PoolNode| {
            if !known.insert(node.name.clone()) {
                return None;
            }
            let original = originals
                .get(&(node.source_id.as_str(), node.original_name.clone()))
                .map_or(&Value::Null, |index| &raw_nodes[*index]);
            Some(
                json!({"name":node.name, "type":node.kind, "region":node.region,
                "source":node.source_id, "original":node.original_name,
                "server":original["server"], "port":original["port"]}),
            )
        };
        nodes.extend(report.nodes.iter().filter_map(&mut pool_node));
        nodes.extend(
            report
                .mesh
                .iter()
                .map(|mesh| json!({"name":mesh.name,"type":mesh.kind})),
        );
        let mut previews = vec![];
        for group in &report.groups {
            let kind = list(&plan["groups"])
                .iter()
                .find(|entry| entry["id"] == group.id)
                .and_then(|entry| entry["type"].as_str())
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| match group.kind.as_str() {
                    "select" | "url-test" | "fallback" | "load-balance" => &group.kind,
                    _ if group.id == "proxy" => "select",
                    _ => "url-test",
                });
            let mut members: Vec<String> =
                if let Some(entry) = list(&plan["groups"]).iter().find(|g| g["id"] == group.id) {
                    members(&plan, entry, &nodes)
                } else if group.id == "proxy" {
                    report
                        .groups
                        .iter()
                        .filter(|item| item.id != "proxy")
                        .map(|item| item.name.clone())
                        .chain(["DIRECT".into()])
                        .collect()
                } else {
                    report
                        .nodes
                        .iter()
                        .filter(|node| group.region.is_empty() || node.region == group.region)
                        .map(|node| node.name.clone())
                        .collect()
                };
            if members.is_empty() {
                members.push("DIRECT".into());
            }
            previews.push(json!({"name":group.name,"type":kind,"proxies":members}));
        }
        groups = previews;
    } else {
        for entry in list(&plan["groups"]) {
            groups.push(json!({"name":entry["name"],"type":entry["type"],"proxies":members(&plan,entry,&nodes)}));
        }
    }
    json!({"proxies":nodes,"proxy-groups":groups})
}

pub(super) async fn read(library: &profiles::Library) -> Result<Configuration, AppError> {
    let config = library.tunnel.preview_config()?;
    let backend = library.dependencies().backend.as_ref();
    let document = match &config.source {
        ConfigSource::Yaml(input) => yaml(input),
        ConfigSource::Composition(source) => composed(backend, &config, source).await,
    };
    let mut nodes = list(&document["proxies"]).to_vec();
    let mut groups = list(&document["proxy-groups"]).to_vec();
    for patch in config.overrides {
        let patch = yaml(&patch);
        for (key, items) in [("proxies", &mut nodes), ("proxy-groups", &mut groups)] {
            if let Some(replacement) = patch[key].as_array() {
                items.clone_from(replacement);
            }
            items.splice(..0, list(&patch[format!("prepend-{key}")]).iter().cloned());
            items.extend_from_slice(list(&patch[format!("append-{key}")]));
        }
    }
    if groups.is_empty()
        && !nodes.is_empty()
        && matches!(config.source, ConfigSource::Composition(_))
    {
        groups.push(json!({"name":"Proxy","type":"select","include-all":true}));
    }
    let mut result = Configuration::default();
    for node in &nodes {
        let name = text(&node["name"]);
        let region = text(&node["region"]);
        if CODES.contains(&region) {
            result.regions.insert(name.into(), region.into());
        }
        if let Some(server) = node["server"].as_str()
            && let Some(port) = node["port"]
                .as_u64()
                .and_then(|port| u16::try_from(port).ok())
                .or_else(|| text(&node["port"]).parse().ok())
        {
            result.endpoints.insert(name.into(), (server.into(), port));
        }
    }
    let global: Vec<_> = std::iter::once("DIRECT")
        .chain(groups.iter().chain(&nodes).map(|item| text(&item["name"])))
        .collect();
    if !global.contains(&"GLOBAL") {
        groups.push(json!({"name":"GLOBAL","type":"select","proxies":global}));
    }
    let mut kinds: HashMap<_, _> = nodes
        .iter()
        .chain(&groups)
        .map(|item| (text(&item["name"]), client::adapter(text(&item["type"]))))
        .collect();
    kinds.extend([("DIRECT", "Direct"), ("REJECT", "Reject")]);
    for group in &groups {
        let mut members: Vec<_> = list(&group["proxies"])
            .iter()
            .filter_map(Value::as_str)
            .collect();
        if group["include-all"] == true || group["include-all-proxies"] == true {
            members.extend(nodes.iter().map(|node| text(&node["name"])));
        }
        let proxies: Vec<_> = members
            .into_iter()
            .filter_map(|name| {
                Some(Proxy {
                    name: name.into(),
                    kind: (*kinds.get(name)?).into(),
                    delay_ms: None,
                    tcp_delay_ms: None,
                })
            })
            .collect();
        result.groups.push(ProxyGroup {
            name: text(&group["name"]).into(),
            kind: client::adapter(text(&group["type"])).into(),
            now: proxies
                .first()
                .map(|proxy| proxy.name.clone())
                .unwrap_or_default(),
            proxies,
        });
    }
    Ok(result)
}
