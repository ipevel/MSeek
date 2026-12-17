use super::*;
use net::place::{LocalPlace, PlaceError};

impl HomeService {
    pub fn local_place(&self) -> Option<Place> {
        self.local.subscribe().borrow().clone()
    }

    pub fn local_place_updated_at(&self) -> Option<std::time::SystemTime> {
        self.local.updated_at()
    }

    pub fn watch_local_place(&self) -> watch::Receiver<Option<Place>> {
        self.local.subscribe()
    }

    pub fn network_changed(&self) {
        self.network.send_replace(());
    }

    pub async fn refresh_local_place(&self) -> Result<Place, AppError> {
        let session = self.tunnel.session.clone();
        let local = self.local.clone();
        self.tunnel
            ._shared
            .run(async move {
                session.refresh().await?;
                refresh(&local, session.subscribe_state()).await
            })
            .await
    }
}

async fn refresh(
    local: &LocalPlace,
    mut state: watch::Receiver<TunnelState>,
) -> Result<Place, AppError> {
    tokio::select! {
        biased;
        _ = state.wait_for(|state| state.phase != Phase::Idle) => Err(AppError::new("place_not_direct", "Tunnel is not idle", true)),
        result = local.refresh() => result.map_err(|error| match error {
            PlaceError::RateLimited(delay) => AppError {
                retry_after_s: Some(delay.as_secs_f64()),
                ..AppError::new("place_rate_limited", "Local place recently requested", true)
            },
            PlaceError::Network(error) => AppError::new(error.code(), "Local place request failed", true),
            PlaceError::Status(status) => AppError::new("place_http", format!("Local place returned HTTP {status}"), true),
            PlaceError::InvalidResponse => AppError::new("place_invalid", "Invalid local place response", false),
        }),
    }
}

pub(super) async fn monitor(
    session: Arc<tunnel::Session>,
    local: Arc<LocalPlace>,
    changes: watch::Receiver<()>,
) {
    let _ = session.refresh().await;
    monitor_idle(session.subscribe_state(), changes, |state| {
        refresh(&local, state)
    })
    .await;
}

pub(super) async fn monitor_idle<F: Future<Output = Result<Place, AppError>>>(
    mut state: watch::Receiver<TunnelState>,
    mut changes: watch::Receiver<()>,
    mut lookup: impl FnMut(watch::Receiver<TunnelState>) -> F,
) {
    use std::time::Duration;
    let mut backoff = 30;
    while state
        .wait_for(|state| state.phase == Phase::Idle)
        .await
        .is_ok()
    {
        changes.borrow_and_update();
        let result = lookup(state.clone()).await;
        let retry = async {
            let Err(error) = result else {
                return std::future::pending().await;
            };
            let delay = error
                .retry_after_s
                .map(Duration::from_secs_f64)
                .unwrap_or_else(|| {
                    let delay = Duration::from_secs(backoff);
                    backoff = (backoff * 2).min(1800);
                    delay
                });
            tokio::time::sleep(delay).await;
        };
        tokio::select! {
            _ = retry => continue,
            result = state.wait_for(|state| state.phase != Phase::Idle) => if result.is_err() { return; },
            result = changes.changed() => if result.is_err() { return; },
        }
        backoff = 30;
    }
}

pub struct PlaceNamesZh {
    pub city: Option<String>,
    pub region: Option<String>,
    pub country: Option<String>,
    pub isp: Option<String>,
}

impl HomeService {
    pub fn place_names_zh(place: &Place) -> PlaceNamesZh {
        fn present(s: &Option<String>) -> Option<&str> {
            s.as_deref().filter(|v| !v.trim().is_empty())
        }
        let region = present(&place.region).and_then(i18n::city_name_zh);
        let country = present(&place.country_code).and_then(|code| {
            let name = i18n::country_name(i18n::Lang::Zh, code);
            (name != code).then_some(name)
        });
        let english = present(&place.city);
        let city = english
            .and_then(|name| i18n::city_in_region_zh(name, region))
            .or(region)
            .or(country)
            .or(english);
        let isp = present(&place.isp).map(|org| i18n::isp_name_zh(org).unwrap_or(org));
        PlaceNamesZh {
            city: city.map(str::to_owned),
            region: region.map(str::to_owned),
            country: country.map(str::to_owned),
            isp: isp.map(str::to_owned),
        }
    }
}
