use std::{collections::BTreeMap, env, fs, path::PathBuf};

fn catalog(path: &str) -> BTreeMap<String, (String, String)> {
    println!("cargo:rerun-if-changed={path}");
    let source = fs::read_to_string(path).unwrap();
    let mut lines = source.lines();
    let mut messages = BTreeMap::new();
    while let Some(line) = lines.next() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = line.split_once(" = ").unwrap();
        let patterns = if value == "{ $count ->" {
            let one = lines.next().unwrap().trim().strip_prefix("[one] ").unwrap();
            let other = lines
                .next()
                .unwrap()
                .trim()
                .strip_prefix("*[other] ")
                .unwrap();
            assert_eq!(lines.next().unwrap().trim(), "}");
            (one.into(), other.into())
        } else {
            assert!(!value.is_empty() && !value.contains("->"));
            (value.into(), value.into())
        };
        assert!(
            messages.insert(key.into(), patterns).is_none(),
            "duplicate {key}"
        );
    }
    messages
}

fn main() {
    let zh = catalog("zh.ftl");
    let en = catalog("en.ftl");
    assert!(zh.keys().eq(en.keys()));
    let entries: Vec<_> = zh
        .iter()
        .map(|(key, value)| (key, value, &en[key]))
        .collect();
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("catalog.rs"),
        format!("&{entries:?}"),
    )
    .unwrap();
}
