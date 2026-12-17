use super::*;
use jiff::{Span, Timestamp, tz::TimeZone};
use std::collections::BTreeSet;
use store::ProfileKind;
use uuid::Uuid;

#[derive(Clone)]
pub struct Reconciliation {
    pub profiles: ProfileList,
    pub stored: BTreeMap<ProfileId, RemoteSubscription>,
    pub added: Vec<ProfileId>,
    pub renamed: Vec<ProfileId>,
    pub changed: Vec<ProfileId>,
    pub missing: Vec<ProfileId>,
    pub refresh: Vec<ProfileId>,
}

pub fn checked(
    subscriptions: &[RemoteSubscription],
    user_id: &str,
) -> Result<Vec<RemoteSubscription>, ProviderError> {
    let bad = |message: &str| ProviderError {
        code: ProviderCode::BadResponse,
        message: message.into(),
        retry_after: None,
    };
    if subscriptions.len() > 128 {
        return Err(bad("more than 128 subscriptions"));
    }
    if subscriptions
        .iter()
        .any(|sub| sub.user_id != user_id || sub.user_id.is_empty())
    {
        return Err(bad("subscription owner mismatch"));
    }
    let mut ordered = subscriptions.to_vec();
    ordered.sort_unstable_by_key(|sub| sub.id);
    if ordered.windows(2).any(|pair| pair[0].id == pair[1].id) {
        return Err(bad("duplicate subscription ids"));
    }
    Ok(ordered)
}

pub fn names(subscriptions: &[RemoteSubscription]) -> BTreeMap<i64, String> {
    let mut titles = BTreeMap::new();
    for sub in subscriptions {
        let title = [sub.plan_name.trim(), sub.plan_id.trim()]
            .into_iter()
            .find(|name| !name.is_empty())
            .map_or_else(|| format!("#{}", sub.id), str::to_owned);
        titles.insert(sub.id, title);
    }
    let mut seen = BTreeSet::new();
    let mut repeated = BTreeSet::new();
    for title in titles.values() {
        if !seen.insert(title) {
            repeated.insert(title.clone());
        }
    }
    for (id, title) in &mut titles {
        if repeated.contains(title) {
            title.push_str(&format!(" · #{id}"));
        }
    }
    titles
}

pub fn blocked(subscription: &RemoteSubscription, now: f64) -> Option<ProviderCode> {
    match subscription.status.as_str() {
        "disabled" => Some(ProviderCode::SubscriptionDisabled),
        "expired" => Some(ProviderCode::SubscriptionExpired),
        _ if subscription.usable => None,
        _ if subscription.expire_at.is_some_and(|end| end <= now) => {
            Some(ProviderCode::SubscriptionExpired)
        }
        _ => Some(ProviderCode::SubscriptionUnusable),
    }
}

pub fn most_left(subscriptions: &[RemoteSubscription], now: f64) -> Option<&RemoteSubscription> {
    let rank = |sub: &RemoteSubscription| {
        let remaining = sub.total.map(|total| {
            total
                .saturating_sub(sub.upload)
                .saturating_sub(sub.download)
        });
        (sub.total.is_none(), remaining)
    };
    subscriptions
        .iter()
        .filter(|sub| blocked(sub, now).is_none())
        .max_by(|left, right| {
            rank(left)
                .cmp(&rank(right))
                .then_with(|| {
                    left.expire_at
                        .unwrap_or(f64::INFINITY)
                        .total_cmp(&right.expire_at.unwrap_or(f64::INFINITY))
                })
                .then_with(|| right.id.cmp(&left.id))
        })
}

fn profile_id(provider: &str, remote: i64, taken: &mut BTreeSet<ProfileId>) -> ProfileId {
    const NAMESPACE: Uuid = Uuid::from_u128(0x5f0c2a5e_8f3b_4d0e_9c41_6a7f0e2b9d13);
    let mut key = format!("{provider}:{remote}");
    loop {
        let uuid = Uuid::new_v5(&NAMESPACE, key.as_bytes());
        if let Ok(id) = ProfileId::new(uuid.simple().to_string())
            && taken.insert(id.clone())
        {
            return id;
        }
        key.push(':');
    }
}

fn config_key(sub: &RemoteSubscription) -> (&str, &str, bool, f64, &str) {
    (
        &sub.plan_id,
        &sub.status,
        sub.usable,
        sub.updated_at,
        &sub.access,
    )
}

pub fn reconcile(
    list: &ProfileList,
    provider: &ProviderRecord,
    subs: &[RemoteSubscription],
    now: f64,
) -> Reconciliation {
    reconcile_with_stored(list, provider, subs, &[], now)
}

pub fn reconcile_with_stored(
    list: &ProfileList,
    provider: &ProviderRecord,
    subs: &[RemoteSubscription],
    stored: &[RemoteSubscription],
    now: f64,
) -> Reconciliation {
    let previous: BTreeMap<_, _> = stored.iter().map(|sub| (sub.id, config_key(sub))).collect();
    let mut titles = names(subs);
    let mut own = BTreeMap::new();
    let mut taken = BTreeSet::new();
    let mut insert_at = list.profiles.len();
    let mut result = Reconciliation {
        profiles: list.clone(),
        stored: BTreeMap::new(),
        added: vec![],
        renamed: vec![],
        changed: vec![],
        missing: vec![],
        refresh: vec![],
    };
    for (index, profile) in list.profiles.iter().enumerate() {
        taken.insert(profile.id.clone());
        if let ProfileKind::Provider {
            provider_id,
            remote_id,
        } = &profile.kind
            && provider_id == &provider.id
        {
            insert_at = index + 1;
            let first = own.entry(*remote_id).or_insert(index);
            if *first == index && !titles.contains_key(remote_id) {
                result.missing.push(profile.id.clone());
            }
        }
    }
    let mut added = Vec::new();
    for sub in subs {
        let Some(name) = titles.remove(&sub.id) else {
            continue;
        };
        let (id, has_config) = if let Some(&index) = own.get(&sub.id) {
            let profile = &mut result.profiles.profiles[index];
            if profile.name != name {
                result.renamed.push(profile.id.clone());
                profile.name = name;
            }
            profile.usage = Some(sub.usage());
            (profile.id.clone(), profile.updated_at > 0.0)
        } else {
            let id = profile_id(&provider.id, sub.id, &mut taken);
            result.added.push(id.clone());
            added.push(Profile {
                id: id.clone(),
                name,
                kind: ProfileKind::Provider {
                    provider_id: provider.id.clone(),
                    remote_id: sub.id,
                },
                auto_update_hours: 12,
                updated_at: 0.0,
                usage: Some(sub.usage()),
                proxy_count: None,
                has_override: false,
                in_pool: true,
                has_rules: None,
                unread: false,
                website: String::new(),
                support: String::new(),
            });
            (id, false)
        };
        let changed = previous.get(&sub.id) != Some(&config_key(sub));
        if changed {
            result.changed.push(id.clone());
        }
        if (changed || !has_config) && blocked(sub, now).is_none() {
            result.refresh.push(id.clone());
        }
        result.stored.insert(id, sub.clone());
    }
    result.profiles.profiles.splice(insert_at..insert_at, added);
    result
}

fn date(seconds: f64) -> Option<Timestamp> {
    if !seconds.is_finite() || seconds <= 0.0 {
        return None;
    }
    Timestamp::from_microsecond((seconds * 1_000_000.0).round() as i64).ok()
}

pub fn next_reset(subscription: &RemoteSubscription, zone: TimeZone) -> Option<f64> {
    let period = date(subscription.period_start)?;
    match subscription.reset_mode.as_str() {
        "purchase_day" => {
            let start = date(subscription.start_at)?.to_zoned(TimeZone::UTC);
            let period = period.to_zoned(TimeZone::UTC);
            let months = i32::from(period.year() - start.year()) * 12
                + i32::from(period.month() - start.month());
            let count = months.max(1);
            let anniversary =
                |months: i32| start.checked_add(Span::new().try_months(months).ok()?).ok();
            let mut next = anniversary(count)?;
            if next <= period {
                next = anniversary(count + 1)?;
            }
            Some(next.timestamp().as_microsecond() as f64 / 1_000_000.0)
        }
        "month_start" => {
            let local = period.to_zoned(zone.clone());
            let first = local
                .date()
                .first_of_month()
                .checked_add(Span::new().months(1))
                .ok()?;
            let next = first.at(0, 0, 0, 0).to_zoned(zone).ok()?;
            Some(next.timestamp().as_second() as f64)
        }
        _ => None,
    }
}
