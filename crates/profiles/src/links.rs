use super::{Origin, Url, subscription};
use icu_properties::{
    CodePointMapData,
    props::{GeneralCategory, GeneralCategoryGroup},
};
use url::form_urlencoded;

const OWN_SCHEME: &str = "mseek";
const SCHEMES: [&str; 4] = [OWN_SCHEME, "clash", "mihomo", "clashmeta"];
const MAX_LINK: usize = 8192;
const MAX_NAME: usize = 100;

pub enum Link {
    Install { url: Url, name: String },
    Provider { origin: Origin },
}

pub fn is_link(text: &str) -> bool {
    text.split_once(':').is_some_and(|(scheme, _)| {
        SCHEMES
            .iter()
            .any(|known| scheme.eq_ignore_ascii_case(known))
    })
}

fn within_limit(text: &str) -> bool {
    text.chars().nth(MAX_LINK).is_none()
}

pub fn parse(text: &str) -> Option<Link> {
    if !within_limit(text) || !is_link(text) {
        return None;
    }
    let text = text.trim_end().replace(['\r', '\n', '\t'], "");
    let (scheme, rest) = text.split_once("://")?;
    let (action, query) = rest.split('#').next()?.split_once('?')?;
    let action = action.strip_suffix('/').unwrap_or(action);
    let mut target = None;
    let mut name = None;
    for (key, value) in form_urlencoded::parse(query.as_bytes()) {
        if value.is_empty() {
            continue;
        }
        match key.as_ref() {
            "url" if target.is_some() => return None,
            "url" => target = Some(value),
            "name" if name.is_none() => name = Some(value),
            _ => (),
        }
    }
    let target = target?.into_owned();
    if action.eq_ignore_ascii_case("install-config") {
        let url = subscription::check_url(&target).ok()?;
        let categories = CodePointMapData::<GeneralCategory>::new();
        let clean: String = name
            .unwrap_or_default()
            .chars()
            .filter(|ch| !GeneralCategoryGroup::Other.contains(categories.get(*ch)))
            .collect();
        let name: String = clean.trim().chars().take(MAX_NAME).collect();
        return Some(Link::Install {
            url,
            name: name.trim_end().into(),
        });
    }
    if !scheme.eq_ignore_ascii_case(OWN_SCHEME) || !action.eq_ignore_ascii_case("provider") {
        return None;
    }
    let address = target.trim();
    let (scheme, rest) = address.split_once("://")?;
    let authority = rest.strip_suffix('/').unwrap_or(rest);
    if !scheme.eq_ignore_ascii_case("https") || authority.contains(['/', '?', '#']) {
        return None;
    }
    accounts::origin(address)
        .ok()
        .map(|origin| Link::Provider { origin })
}

#[cfg(test)]
mod tests;
