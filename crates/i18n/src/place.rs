mod china;
mod cldr;

use crate::Lang;
use std::{collections::HashMap, sync::LazyLock};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

pub fn country_name(lang: Lang, code: &str) -> &str {
    let key = code.trim().to_ascii_uppercase();
    match cldr::COUNTRIES.binary_search_by_key(&key.as_str(), |row| row.0) {
        Ok(i) => {
            let (_, en, zh) = cldr::COUNTRIES[i];
            match lang {
                Lang::Zh => zh,
                Lang::En => en,
            }
        }
        Err(_) => code,
    }
}

fn key(name: &str) -> String {
    let mut s = name
        .trim()
        .nfd()
        .filter(|&c| !is_combining_mark(c) && !matches!(c, '\'' | '’' | '‘' | 'ʼ'))
        .flat_map(char::to_lowercase)
        .collect::<String>();
    if s.starts_with("st. ") || s.starts_with("st.-") {
        s.replace_range(..3, "saint");
    }
    while let Some((base, "city" | "shi" | "province" | "sheng" | "municipality" | "sar")) =
        s.rsplit_once(' ')
    {
        s.truncate(base.trim_end().len());
    }
    s
}

static CITIES: LazyLock<HashMap<String, &'static str>> = LazyLock::new(|| {
    let mut names = HashMap::new();
    for &(en, zh) in china::PROVINCES
        .iter()
        .chain(china::PREFECTURES)
        .chain(china::ALIASES)
        .chain(cldr::CITIES)
    {
        names.entry(key(en)).or_insert(zh);
    }
    names
});

pub fn city_name_zh(english: &str) -> Option<&'static str> {
    CITIES.get(&key(english)).copied()
}

pub fn city_in_region_zh(english: &str, region_zh: Option<&str>) -> Option<&'static str> {
    let name = key(english);
    match (name.as_str(), region_zh) {
        ("suzhou", Some("安徽")) => Some("宿州"),
        ("taizhou", Some("浙江")) => Some("台州"),
        ("yichun", Some("江西")) => Some("宜春"),
        ("fuzhou", Some("江西")) => Some("抚州"),
        ("yulin", Some("陕西")) => Some("榆林"),
        _ => CITIES.get(&name).copied(),
    }
}

pub fn isp_name_zh(english: &str) -> Option<&'static str> {
    let name = english.to_ascii_lowercase();
    [
        ("china telecom", "电信"),
        ("chinanet", "电信"),
        ("china unicom", "联通"),
        ("cnc group", "联通"),
        ("china netcom", "联通"),
        ("china mobile", "移动"),
        ("cmnet", "移动"),
        ("china broadnet", "广电"),
        ("china broadcasting", "广电"),
        ("cernet", "教育网"),
        ("china education and research network", "教育网"),
        ("china tietong", "铁通"),
    ]
    .into_iter()
    .find_map(|(pattern, zh)| name.contains(pattern).then_some(zh))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn place_names() {
        for (en, zh) in [
            ("Shanghai", "上海"),
            ("Hangzhou", "杭州"),
            ("Xi'an", "西安"),
            ("Urumqi", "乌鲁木齐"),
            ("Ürümqi", "乌鲁木齐"),
            ("Hong Kong", "香港"),
            ("Tokyo", "东京"),
            ("HÁNGZHŌU Shi", "杭州"),
            ("Xi’An City", "西安"),
            ("Hong Kong SAR", "香港"),
            ("Saint John’s", "圣约翰斯"),
            ("Mexico City", "墨西哥城"),
        ] {
            assert_eq!(city_name_zh(en), Some(zh), "{en}");
        }
        assert_eq!(city_name_zh("Springfield"), None);
        assert_eq!(city_in_region_zh("Suzhou", Some("安徽")), Some("宿州"));
        assert_eq!(city_in_region_zh("Suzhou", Some("江苏")), Some("苏州"));
        assert_eq!(country_name(Lang::Zh, "JP"), "日本");
        assert_eq!(country_name(Lang::Zh, "US"), "美国");
        assert_eq!(country_name(Lang::Zh, "XK"), "科索沃");
        assert_eq!(country_name(Lang::En, "jp"), "Japan");
        assert_eq!(country_name(Lang::Zh, "XX"), "XX");
    }

    #[test]
    fn carriers() {
        assert_eq!(
            isp_name_zh("China Unicom Guangdong province network"),
            Some("联通")
        );
        assert_eq!(isp_name_zh("CHINANET-BACKBONE"), Some("电信"));
        assert_eq!(isp_name_zh("Comcast Cable"), None);
    }
}
