use super::*;

const CORE: &str = include_str!("../../../../core/internal/compose/regions.go");

#[test]
fn regions_follow_the_core_table() {
    let codes = CORE
        .lines()
        .filter_map(|line| line.trim().strip_prefix("{Code: "))
        .map(|row| row.split_once(',').unwrap().0.trim_matches('"'))
        .map(|code| if code == "OtherRegion" { OTHER } else { code })
        .collect::<Vec<_>>();
    assert_eq!(codes, CODES);
    assert!(CORE.contains(&format!("const OtherRegion = \"{OTHER}\"")));
}

#[test]
fn region_patterns_follow_the_core_table() {
    let rows = CORE.split("{Code: \"").skip(1).collect::<Vec<_>>();
    assert_eq!(rows.len(), PATTERNS.len());
    for (row, &(code, pattern)) in rows.into_iter().zip(PATTERNS) {
        let (row_code, fields) = row.split_once('"').unwrap();
        assert_eq!(row_code, code);
        let expression = fields
            .split_once("Pattern: ")
            .unwrap()
            .1
            .split_once("},")
            .unwrap()
            .0;
        let mut expected = String::new();
        for part in expression.split('+').map(str::trim) {
            if let Some(aliases) = part
                .strip_prefix("code(\"")
                .and_then(|rest| rest.strip_suffix("\")"))
            {
                expected.push_str(&format!("(?<![A-Za-z])(?:{aliases})(?![A-Za-z])"));
            } else {
                expected.push_str(part.trim_matches('`'));
            }
        }
        assert_eq!(pattern, expected, "{code}");
    }
}

#[test]
fn region_of_a_node_name() {
    for (name, code) in [
        ("🇯🇵 东京 03", "JP"),
        ("HK01", "HK"),
        ("中国香港 IPLC", "HK"),
        ("印度尼西亚 01", "ID"),
        ("Los Angeles 01", "US"),
        ("RUSSIA", "RU"),
        ("plus", OTHER),
        ("剩余 12 GB", OTHER),
        ("CN2 GIA", OTHER),
    ] {
        assert_eq!(region_of(name), code, "{name}");
    }
}

#[test]
fn every_region_has_a_place_on_the_map() {
    for &code in CODES {
        assert_eq!(place(code).is_some(), code != OTHER, "{code}");
    }
    assert_eq!(place("HK"), Some((114.17, 22.32)));
    assert_eq!(place("unknown"), None);
}

#[test]
fn region_of_matches_go_vectors() {
    for line in include_str!("vectors.jsonl").lines() {
        let [name, code]: [String; 2] = serde_json::from_str(line).unwrap();
        assert_eq!(region_of(&name), code, "{name}");
        assert_eq!(region_of(&name), classify(&name), "{name}");
    }
}

#[test]
fn repeated_region_reads() {
    let names: Vec<_> = (0..500)
        .map(|i| {
            format!(
                "{} {i:03}",
                ["HK", "Tokyo", "Seattle", "Sydney", "Transit"][i % 5]
            )
        })
        .collect();
    let start = std::time::Instant::now();
    let known = names
        .iter()
        .cycle()
        .take(10000)
        .filter(|name| region_of(name) != OTHER)
        .count();
    println!("regions {:?}", start.elapsed());
    assert_eq!(known, 8000);
}
