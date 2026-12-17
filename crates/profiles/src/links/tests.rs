use super::{Link, SCHEMES, is_link, parse as parse_link};

const SUBSCRIPTION: &str = "https://sub.example.com/api/v1/client/subscribe?token=abc&flag=clash";
const ENCODED: &str =
    "https%3A%2F%2Fsub.example.com%2Fapi%2Fv1%2Fclient%2Fsubscribe%3Ftoken%3Dabc%26flag%3Dclash";

fn assert_install(link: &str, expected_name: &str) {
    let Some(Link::Install { url, name }) = parse_link(link) else {
        panic!("expected install link");
    };
    assert_eq!(url.as_str(), SUBSCRIPTION);
    assert_eq!(name, expected_name);
}

#[test]
fn parse() {
    for (link, name) in [
        (
            "mseek://install-config?url={url}&name=%E6%9C%BA%E5%9C%BA",
            "机场",
        ),
        ("clash://install-config?url={url}", ""),
        ("CLASH://Install-Config/?url={url}&name=Hi", "Hi"),
        ("mihomo://install-config?url={url}&name=Party", "Party"),
        (
            "clashmeta://install-config?url={url}&name=%E6%9C%BA%E5%9C%BA",
            "机场",
        ),
        ("MiHoMo://INSTALL-CONFIG/?url={url}", ""),
        ("ClashMeta://install-config/?name=Meta&url={url}", "Meta"),
        (
            "mseek://install-config?name=+%20Spaced%20+&url={url}",
            "Spaced",
        ),
        ("mseek://install-config?url={url}&name=a%0Ab%09c", "abc"),
        (
            "clash://install-config?url=&url={url}&name=&name=a+\u{200b}b\u{e000}&name=c",
            "a b",
        ),
    ] {
        assert_install(&link.replace("{url}", ENCODED), name);
    }
    let prefix = format!("mseek://install-config?url={ENCODED}&name=");
    assert_install(&format!("{prefix}{}", "x".repeat(150)), &"x".repeat(100));
    assert_install(&format!("{prefix}{}+y", "界".repeat(99)), &"界".repeat(99));
}

#[test]
fn parse_refuses() {
    for link in [
        "https://install-config?url={url}",
        "mseek://import?url={url}",
        "mseek://install-config/more?url={url}",
        "mseek://install-config?name=only",
        "mseek://install-config?url={url}&url={url}",
        "mseek://install-config?url=file%3A%2F%2F%2Fetc%2Fpasswd",
        "mseek://install-config?url=javascript%3Aalert(1)",
        "clash://install-config?url=ftp%3A%2F%2Fexample.com%2Fsub",
        "mihomo://install-config?name=only",
        "clashmeta://install-config",
        "clashmeta://install-config/",
        "mihomo://install-config/more?url={url}",
        "clashmeta://import?url={url}",
        "meta://install-config?url={url}",
        "clash-meta://install-config?url={url}",
        "clashmetax://install-config?url={url}",
        "clashmeta:",
        "mseek:",
        "",
    ] {
        assert!(
            parse_link(&link.replace("{url}", ENCODED)).is_none(),
            "{link}"
        );
    }
    assert!(
        parse_link(&format!(
            "mseek://install-config?url={ENCODED}&name={}",
            "x".repeat(9000)
        ))
        .is_none()
    );
}

#[test]
fn a_provider_link_names_an_https_origin() {
    let example = "https://example.com";
    for (link, expected) in [
        ("mseek://provider?url=https%3A%2F%2Fexample.com", example),
        (
            "mseek://provider?url=https%3A%2F%2Fexample.com%2F",
            example,
        ),
        ("mseek://provider/?url=https://example.com", example),
        (
            "MSeek://Provider?url=HTTPS%3A%2F%2FPanel.Example.COM",
            "https://panel.example.com",
        ),
        (
            "mseek://provider?url=https%3A%2F%2Fexample.com%3A8443",
            "https://example.com:8443",
        ),
        (
            "mseek://provider?url=https%3A%2F%2Fexample.com%3A443",
            example,
        ),
        (
            "mseek://provider?url=%20https%3A%2F%2Fexample.com%20",
            example,
        ),
        (
            "mseek://provider?url=https%3A%2F%2F%E4%BE%8B%E5%AD%90.%E6%B5%8B%E8%AF%95",
            "https://xn--fsqu00a.xn--0zwm56d",
        ),
        (
            "mseek://provider?url=https%3A%2F%2Fexample.com&utm_source=x",
            example,
        ),
    ] {
        assert!(is_link(link));
        let Some(Link::Provider { origin }) = parse_link(link) else {
            panic!("expected provider link: {link}");
        };
        assert_eq!(origin.as_str(), expected);
    }
}

#[test]
fn a_provider_link_refuses_anything_but_an_https_origin() {
    for link in [
        "mseek://provider?url=http%3A%2F%2Fexample.com",
        "mseek://provider?url=http%3A%2F%2F127.0.0.1%3A8080",
        "mseek://provider?url=example.com",
        "mseek://provider?url=https%3A%2F%2Fexample.com%2Flogin",
        "mseek://provider?url=https%3A%2F%2Fexample.com%2F%3Fnext%3D1",
        "mseek://provider?url=https%3A%2F%2Fexample.com%23top",
        "mseek://provider?url=https%3A%2F%2Fexample.com%3F",
        "mseek://provider?url=https://example.com%23",
        "mseek://provider?url=https://example.com/login/..",
        "mseek://provider?url=https%3A%2F%2Fuser%40example.com",
        "mseek://provider?url=https%3A%2F%2Fexample.com%3A0",
        "mseek://provider?url=https%3A%2F%2F",
        "mseek://provider?url=javascript%3Aalert(1)",
        "mseek://provider?url=https%3A%2F%2Fa.com&url=https%3A%2F%2Fb.com",
        "mseek://provider",
        "mseek://provider?name=x",
        "mseek://provider/more?url=https%3A%2F%2Fexample.com",
        "clash://provider?url=https%3A%2F%2Fexample.com",
        "mihomo://provider?url=https%3A%2F%2Fexample.com",
        "clashmeta://provider?url=https%3A%2F%2Fexample.com",
    ] {
        assert!(parse_link(link).is_none(), "{link}");
    }
    assert!(
        parse_link(&format!(
            "mseek://provider?url=https%3A%2F%2F{}.com",
            "x".repeat(9000)
        ))
        .is_none()
    );
}

#[test]
fn unencoded_ampersands_cut_the_link() {
    let Some(Link::Install { url, .. }) =
        parse_link(&format!("clash://install-config?url={SUBSCRIPTION}"))
    else {
        panic!("expected install link");
    };
    assert_eq!(
        url.as_str(),
        "https://sub.example.com/api/v1/client/subscribe?token=abc"
    );
}

#[test]
fn every_scheme_in_any_case_is_a_link() -> Result<(), serde_json::Error> {
    let product: serde_json::Value =
        serde_json::from_str(include_str!("../../../../product.json"))?;
    assert_eq!(product["urlSchemes"], serde_json::json!(SCHEMES));
    for scheme in SCHEMES {
        let mut capitalized = scheme.to_string();
        capitalized[..1].make_ascii_uppercase();
        for spelling in [scheme.to_string(), scheme.to_ascii_uppercase(), capitalized] {
            let link = format!("{spelling}://install-config?url={ENCODED}");
            assert!(is_link(&link));
            assert_install(&link, "");
        }
    }
    assert!(!is_link(&format!("install-config?url={ENCODED}")));
    Ok(())
}

#[test]
fn link_limit_counts_characters_before_trimming() {
    let prefix = format!("clash://install-config?url={ENCODED}&name=");
    let link = format!("{prefix}{}", "界".repeat(8192 - prefix.len()));
    assert_install(&link, &"界".repeat(100));
    let long = format!("{link} ");
    assert!(parse_link(&long).is_none());
}
