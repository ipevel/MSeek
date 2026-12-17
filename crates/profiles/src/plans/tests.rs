use super::*;
use std::collections::HashSet;

fn document(plan: &Plan, locale: &str) -> Value {
    serde_json::from_str(&plan_json(plan, locale)).unwrap()
}

#[test]
fn the_default_template() {
    let plan = default_plan("日常");
    let projected = document(&plan, "zh");
    assert!(
        projected["groups"]
            .as_array()
            .unwrap()
            .iter()
            .all(|group| { group["members"].get("node_order").is_none() })
    );
    assert_eq!(plan.id, "default");
    assert_eq!(plan.fallback, "🐟 Others");
    assert_eq!(projected["rule_providers"]["AdBlock"]["behavior"], "domain");
    assert_eq!(
        plan.rules
            .iter()
            .map(|rule| &rule.id)
            .collect::<HashSet<_>>()
            .len(),
        plan.rules.len()
    );
}

#[test]
fn a_copy_gets_ids_of_its_own() {
    let plan = default_plan("日常");
    let copy = copy_plan(plan.clone(), "日常 副本");
    assert_ne!(copy.id, plan.id);
    assert_eq!(copy.name, "日常 副本");
    assert_eq!(copy.fallback, plan.fallback);
    assert_eq!(
        document(&copy, "zh")["groups"],
        document(&plan, "zh")["groups"]
    );
    assert_eq!(copy.rules.len(), plan.rules.len());
    for (original, copied) in plan.rules.iter().zip(copy.rules) {
        assert!(!plan.rules.iter().any(|rule| rule.id == copied.id));
        assert_eq!(original.content, copied.content);
    }
}

fn rule(id: &str, kind: &str, content: Value, target: &str) -> PlanRule {
    PlanRule {
        id: id.into(),
        kind: kind.into(),
        content,
        target: target.into(),
        enabled: true,
    }
}

#[test]
fn plan_json_expands_every_kind_of_entry() {
    let mut plan = default_plan("日常");
    plan.fallback = "auto".into();
    plan.groups = vec![builtin("proxy", "select"), builtin("auto", "url-test")];
    plan.groups[1] = PlanGroup {
        kind: "region".into(),
        hidden: true,
        conditions: json!({"regions":["JP"]}),
        ..builtin("region:JP", "select")
    };
    plan.rules = vec![
        rule("tg", "service", json!({"service":"telegram"}), "region:JP"),
        rule(
            "site",
            "category",
            json!({"type":"GEOSITE","value":"cn"}),
            "DIRECT",
        ),
        rule(
            "ip-cat",
            "category",
            json!({"type":"GEOIP","value":"cn"}),
            "DIRECT",
        ),
        rule(
            "dom",
            "domain",
            json!({"items":["example.com","=a.example.org","~ads"]}),
            "REJECT",
        ),
        rule(
            "ip",
            "ip",
            json!({"items":["10.0.0.0/8","2001:db8::/32"],"no_resolve":false}),
            "DIRECT",
        ),
        PlanRule {
            enabled: false,
            ..rule("off", "service", json!({"service":"ads"}), "REJECT")
        },
        rule(
            "gone",
            "service",
            json!({"service":"no-such-service"}),
            "proxy",
        ),
    ];
    let doc = document(&plan, "en");
    assert_eq!(doc["version"], 1);
    assert_eq!(doc["locale"], "en");
    assert_eq!(doc["fallback"], "auto");
    assert_eq!(
        doc["groups"],
        json!([{"id":"proxy","kind":"builtin","type":"select"},{"id":"region:JP","kind":"region","type":"select","hidden":true}])
    );
    let rules = doc["rules"].as_array().unwrap();
    assert_eq!(
        rules
            .iter()
            .map(|entry| entry["id"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["tg", "site", "ip-cat", "dom", "ip", "off"]
    );
    assert_eq!(
        rules[0],
        json!({"id":"tg","kind":"service","enabled":true,"items":[{"type":"GEOSITE","value":"telegram"},{"type":"GEOIP","value":"telegram","no_resolve":true}],"target":"region:JP","service":"telegram"})
    );
    assert_eq!(rules[1]["items"], json!([{"type":"GEOSITE","value":"cn"}]));
    assert_eq!(
        rules[2]["items"],
        json!([{"type":"GEOIP","value":"cn","no_resolve":true}])
    );
    assert_eq!(
        rules[3]["items"],
        json!([{"type":"DOMAIN-SUFFIX","value":"example.com"},{"type":"DOMAIN","value":"a.example.org"},{"type":"DOMAIN-KEYWORD","value":"ads"}])
    );
    assert_eq!(
        rules[4]["items"],
        json!([{"type":"IP-CIDR","value":"10.0.0.0/8"},{"type":"IP-CIDR6","value":"2001:db8::/32"}])
    );
    assert_eq!(rules[5]["enabled"], false);
}

#[test]
fn custom_groups_carry_their_name_and_members() {
    let mut plan = default_plan("日常");
    plan.groups = vec![PlanGroup {
        kind: "custom".into(),
        name: "低倍率".into(),
        conditions: json!({"regions":["HK"]}),
        options: json!({"interval":600}),
        ..builtin("g", "url-test")
    }];
    assert_eq!(
        document(&plan, "zh")["groups"],
        json!([{"id":"g","kind":"custom","type":"url-test","name":"低倍率","members":{"regions":["HK"]},"options":{"interval":600}}])
    );
}

#[test]
fn restored_entries_preserve_raw_items_and_only_enabled_exits() {
    let mut plan = default_plan("restored");
    plan.egress = json!({"warp":{"enabled":false},"vpngate":{"enabled":true,"countries":["hk",null,"bad"],"count":14}});
    plan.rules = vec![
        rule("bad", "category", Value::Null, "DIRECT"),
        rule("empty", "domain", json!({}), "proxy"),
        rule(
            "raw",
            "raw",
            json!({"items":[{"type":"NETWORK","value":"tcp"}]}),
            "proxy",
        ),
    ];
    let doc = document(&plan, "en");
    assert_eq!(doc["rules"].as_array().unwrap().len(), 1);
    assert_eq!(doc["rules"][0]["items"], plan.rules[2].content["items"]);
    assert_eq!(
        doc["egress"],
        json!({"vpngate":{"countries":["HK"],"via":"proxy","count":10,"mode":"per-site"}})
    );
}
