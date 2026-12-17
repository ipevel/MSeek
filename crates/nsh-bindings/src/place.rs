//! Where the local IP is (D81, D82, D157): the business layer's FreeIPAPI lookup, watched.
use super::bridge;
use nsh_core::prelude::{JsObject, Signal, module, signal};

/// The local IP's address, place and network; all empty until the first lookup succeeds.
#[derive(Clone, Default, PartialEq, JsObject)]
pub struct LocalPlace {
    pub ip: Option<String>,
    pub city: Option<String>,
    pub city_zh: Option<String>,
    pub region: Option<String>,
    pub region_zh: Option<String>,
    pub country_code: Option<String>,
    pub country_zh: Option<String>,
    pub isp: Option<String>,
    pub isp_zh: Option<String>,
    pub longitude: Option<f64>,
    pub latitude: Option<f64>,
}

impl LocalPlace {
    fn read(place: &Option<app::Place>) -> Self {
        let Some(place) = place else {
            return Self::default();
        };
        let zh = app::HomeService::place_names_zh(place);
        Self {
            ip: place.ip.map(|ip| ip.to_string()),
            city: place.city.clone(),
            city_zh: zh.city,
            region: place.region.clone(),
            region_zh: zh.region,
            country_code: place.country_code.clone(),
            country_zh: zh.country,
            isp: place.isp.clone(),
            isp_zh: zh.isp,
            longitude: place.longitude,
            latitude: place.latitude,
        }
    }
}

/// Place native API.
#[module]
pub struct Place;
#[module]
impl Place {
    /// Watch the local IP's place: looked up at launch, when the network changes and on demand.
    pub async fn local() -> Signal<LocalPlace> {
        match app::App::try_global() {
            Some(app) => bridge(app.home.watch_local_place(), LocalPlace::read),
            None => signal(LocalPlace::default()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_place_preserves_provider_names_alongside_translations() {
        assert!(LocalPlace::read(&None) == LocalPlace::default());
        let place = LocalPlace::read(&Some(app::Place {
            city: Some("Shanghai".into()),
            region: Some("Shanghai Municipality".into()),
            country_code: Some("CN".into()),
            isp: Some("China Telecom".into()),
            ..Default::default()
        }));
        assert_eq!(place.city.as_deref(), Some("Shanghai"));
        assert_eq!(place.city_zh.as_deref(), Some("上海"));
        assert_eq!(place.region_zh.as_deref(), Some("上海"));
        assert_eq!(place.country_zh.as_deref(), Some("中国"));
        assert_eq!(place.isp.as_deref(), Some("China Telecom"));
        assert_eq!(place.isp_zh.as_deref(), Some("电信"));
    }
}
