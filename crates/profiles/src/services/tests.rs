use super::*;
use crate::regions::CODES;
use serde_json::{Value, json};
use std::collections::HashSet;

#[test]
fn every_category_named_is_in_the_shipped_geo_data() {
    let geo: Value = serde_json::from_str(include_str!("geo.json")).unwrap();
    for entry in SERVICES.iter() {
        for clause in &entry.matches {
            assert!(
                geo[&clause.kind]
                    .as_array()
                    .unwrap()
                    .contains(&json!(clause.value)),
                "{}: {} {}",
                entry.id,
                clause.kind,
                clause.value
            );
        }
    }
}

#[test]
fn services_are_unique_grouped_and_cover_every_category() {
    let mut ids = HashSet::new();
    let mut categories = Vec::new();
    let mut basic = Vec::new();
    for entry in SERVICES.iter() {
        assert!(ids.insert(&entry.id));
        assert!(!matches!(entry.id.as_str(), "ai" | "streaming" | "media"));
        categories.push(entry.category.as_str());
        if entry.category == "basic" {
            basic.push(entry.id.as_str());
        }
    }
    categories.dedup();
    assert_eq!(
        categories,
        [
            "basic",
            "ai",
            "streaming",
            "social",
            "games",
            "developer",
            "apple",
            "microsoft",
            "google"
        ]
    );
    assert_eq!(basic, ["private", "cn", "ads"]);
}

#[test]
fn ip_categories_do_not_resolve_names() {
    for entry in SERVICES.iter() {
        for clause in &entry.matches {
            assert!(matches!(clause.kind.as_str(), "GEOSITE" | "GEOIP"));
            assert_eq!(clause.no_resolve, clause.kind == "GEOIP", "{}", entry.id);
        }
    }
    let matches = &service("telegram").unwrap().matches;
    assert_eq!(
        matches
            .iter()
            .map(|clause| (clause.kind.as_str(), clause.value.as_str()))
            .collect::<Vec<_>>(),
        [("GEOSITE", "telegram"), ("GEOIP", "telegram")]
    );
}

#[test]
fn suggested_targets_are_regions_or_outbounds() {
    for entry in SERVICES.iter() {
        let target = entry.suggested.as_str();
        assert!(CODES.contains(&target) || matches!(target, "proxy" | "DIRECT" | "REJECT"));
        assert!(!entry.name_zh.is_empty() && !entry.name_en.is_empty());
    }
    assert_eq!(service("openai").unwrap().suggested, "US");
    assert_eq!(service("ads").unwrap().suggested, "REJECT");
    assert!(service("gone").is_none());
}
