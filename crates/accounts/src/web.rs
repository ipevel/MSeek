use super::{Origin, Url};

pub fn security(origin: &Origin) -> Url {
    origin.page("/settings/security")
}

pub fn devices(origin: &Origin) -> Url {
    origin.page("/settings/devices")
}
