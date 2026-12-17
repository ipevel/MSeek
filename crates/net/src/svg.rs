use std::collections::HashMap;

const MAX_DRAWN: usize = 2000;

pub fn drawable(body: &[u8], max_bytes: usize) -> bool {
    if body.is_empty() || body.len() > max_bytes {
        return false;
    }
    let Ok(text) = std::str::from_utf8(body) else {
        return false;
    };
    if !text.trim_start().starts_with("<svg") || text.contains("<!") || text.contains("<?") {
        return false;
    }
    let options = roxmltree::ParsingOptions {
        nodes_limit: (MAX_DRAWN * 2 + 2) as u32,
        ..Default::default()
    };
    let Ok(doc) = roxmltree::Document::parse_with_options(text, options) else {
        return false;
    };
    if doc.root_element().tag_name().name() != "svg" {
        return false;
    }
    let mut ids = HashMap::new();
    let mut edges = HashMap::new();
    for node in doc.descendants().filter(|node| node.is_element()) {
        if !matches!(
            node.tag_name().namespace(),
            None | Some("http://www.w3.org/2000/svg")
        ) || !matches!(
            node.tag_name().name(),
            "svg"
                | "g"
                | "defs"
                | "use"
                | "symbol"
                | "path"
                | "rect"
                | "circle"
                | "ellipse"
                | "line"
                | "polyline"
                | "polygon"
                | "mask"
                | "clipPath"
                | "linearGradient"
                | "radialGradient"
                | "stop"
                | "title"
                | "desc"
                | "pattern"
                | "marker"
                | "a"
        ) {
            return false;
        }
        if let Some(id) = node.attribute("id").filter(|id| !id.is_empty())
            && ids.insert(id, node.id()).is_some()
        {
            return false;
        }
        let children: Vec<_> = node
            .children()
            .filter(|child| child.is_element())
            .map(|child| child.id())
            .collect();
        edges.insert(node.id(), children);
    }
    for node in doc.descendants().filter(|node| node.is_element()) {
        let Some(children) = edges.get_mut(&node.id()) else {
            return false;
        };
        for attr in node.attributes() {
            let name = attr.name().to_ascii_lowercase();
            let value = attr.value();
            if name.starts_with("on")
                || name == "base"
                || value.contains(['\\', '@'])
                || value.contains("/*")
            {
                return false;
            }
            if name == "href" {
                let Some(id) = value.trim().strip_prefix('#') else {
                    return false;
                };
                children.extend(ids.get(id));
            }
            let lower = value.to_ascii_lowercase();
            let mut rest = lower.as_str();
            while let Some((_, after)) = rest.split_once("url(") {
                let Some((part, tail)) = after.split_once(')') else {
                    return false;
                };
                let start = value.len() - after.len();
                let reference = value[start..start + part.len()]
                    .trim()
                    .trim_matches(['\'', '"'])
                    .trim();
                let Some(id) = reference.strip_prefix('#') else {
                    return false;
                };
                children.extend(ids.get(id));
                rest = tail;
            }
        }
    }
    let mut pending = vec![doc.root_element().id()];
    for remaining in (0..MAX_DRAWN).rev() {
        let Some(id) = pending.pop() else { return true };
        let children = &edges[&id];
        if pending.len() + children.len() > remaining {
            return false;
        }
        pending.extend(children);
    }
    pending.is_empty()
}
