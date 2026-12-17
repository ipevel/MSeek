use super::{HttpClient, Method, NetError, Policy, Redirects, Request, Url};
use serde::Deserialize;
use std::{
    net::IpAddr,
    time::{Duration, SystemTime},
};
use tokio::{
    sync::{Mutex, watch},
    time::Instant,
};

const ENDPOINT: &str = "https://free.freeipapi.com/api/v1/json";

#[cfg(test)]
mod tests;

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    #[serde(rename = "ipAddress")]
    pub ip: Option<IpAddr>,
    #[serde(rename = "cityName")]
    pub city: Option<String>,
    #[serde(rename = "regionName")]
    pub region: Option<String>,
    pub country_code: Option<String>,
    #[serde(rename = "asnOrganization")]
    pub isp: Option<String>,
    pub longitude: Option<f64>,
    pub latitude: Option<f64>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum PlaceError {
    RateLimited(Duration),
    Network(NetError),
    Status(u16),
    InvalidResponse,
}

pub struct LocalPlace {
    next: Mutex<Option<Instant>>,
    current: watch::Sender<Option<Place>>,
    updated: watch::Sender<Option<SystemTime>>,
    client: HttpClient,
    platform: product::ClientPlatform,
}

impl LocalPlace {
    pub fn new(platform: product::ClientPlatform) -> Self {
        Self {
            next: Mutex::new(None),
            current: watch::Sender::new(None),
            updated: watch::Sender::new(None),
            client: direct(reqwest::Client::builder()),
            platform,
        }
    }

    pub fn subscribe(&self) -> watch::Receiver<Option<Place>> {
        self.current.subscribe()
    }

    pub fn updated_at(&self) -> Option<SystemTime> {
        *self.updated.borrow()
    }

    pub async fn refresh(&self) -> Result<Place, PlaceError> {
        let mut next = self.next.lock().await;
        let now = Instant::now();
        if let Some(deadline) = *next
            && deadline > now
        {
            return Err(PlaceError::RateLimited(deadline - now));
        }
        *next = Some(now + Duration::from_secs(60));
        drop(next);
        let place = request(
            &self.client,
            Url::parse(ENDPOINT).expect("static endpoint"),
            product::config_user_agent(self.platform),
        )
        .await?;
        self.updated.send_replace(Some(SystemTime::now()));
        self.current.send_if_modified(|current| {
            if current.as_ref() == Some(&place) {
                return false;
            }
            *current = Some(place.clone());
            true
        });
        Ok(place)
    }
}

fn direct(builder: reqwest::ClientBuilder) -> HttpClient {
    HttpClient {
        client: builder
            .use_rustls_tls()
            .no_proxy()
            .pool_max_idle_per_host(0)
            .retry(reqwest::retry::never())
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .ok(),
        #[cfg(any(test, feature = "testing"))]
        mock: None,
    }
}

async fn request(client: &HttpClient, url: Url, user_agent: String) -> Result<Place, PlaceError> {
    let response = client
        .send(
            Request::new(Method::GET, url),
            &Policy {
                user_agent,
                timeout: Duration::from_secs(5),
                max_body: 32 * 1024,
                redirects: Redirects::Never,
                headers: vec![],
                scrub: vec![],
            },
        )
        .await
        .map_err(PlaceError::Network)?;
    if !(200..300).contains(&response.status) {
        return Err(PlaceError::Status(response.status));
    }
    let mut place: Place =
        serde_json::from_slice(&response.body).map_err(|_| PlaceError::InvalidResponse)?;
    for field in [
        &mut place.city,
        &mut place.region,
        &mut place.country_code,
        &mut place.isp,
    ] {
        if field.as_ref().is_some_and(|value| value.trim().is_empty()) {
            *field = None;
        }
    }
    if response.truncated
        || place == Place::default()
        || place
            .latitude
            .is_some_and(|value| !(-90.0..=90.0).contains(&value))
        || place
            .longitude
            .is_some_and(|value| !(-180.0..=180.0).contains(&value))
    {
        return Err(PlaceError::InvalidResponse);
    }
    Ok(place)
}
