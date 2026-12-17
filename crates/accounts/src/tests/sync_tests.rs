use super::*;
use jiff::tz::TimeZone;

fn profile(key: &str, remote_id: i64) -> Profile {
    Profile {
        id: ProfileId::new(key.into()).unwrap(),
        name: "专业版".into(),
        kind: ProfileKind::Provider {
            provider_id: "p1".into(),
            remote_id,
        },
        auto_update_hours: 12,
        updated_at: NOW - DAY,
        usage: None,
        proxy_count: None,
        has_override: false,
        in_pool: true,
        has_rules: None,
        unread: false,
        website: String::new(),
        support: String::new(),
    }
}

fn local() -> Profile {
    Profile {
        kind: ProfileKind::File {
            path: Some("/tmp/c.yaml".into()),
        },
        name: "本地".into(),
        ..profile("local", 0)
    }
}

fn other() -> Profile {
    Profile {
        kind: ProfileKind::Provider {
            provider_id: "p2".into(),
            remote_id: 7,
        },
        name: "别家".into(),
        ..profile("other", 7)
    }
}

fn list(profiles: Vec<Profile>) -> ProfileList {
    ProfileList {
        active: profiles.last().map(|profile| profile.id.clone()),
        profiles,
        update_failed: Default::default(),
        has_global_override: true,
    }
}

fn ids(profiles: &ProfileList) -> Vec<&str> {
    profiles
        .profiles
        .iter()
        .map(|profile| profile.id.as_str())
        .collect()
}

#[test]
fn a_list_of_the_users_own_comes_ordered_by_id() {
    let ordered = sync::checked(&[subscription(9), subscription(7)], "user-1").unwrap();
    assert_eq!(ordered.iter().map(|sub| sub.id).collect::<Vec<_>>(), [7, 9]);
    assert!(sync::checked(&[], "user-1").unwrap().is_empty());
    assert!(sync::checked(&(1..=128).map(subscription).collect::<Vec<_>>(), "user-1").is_ok());
}

#[test]
fn a_list_that_is_not_the_users_own_is_refused() {
    for subs in [
        vec![RemoteSubscription {
            user_id: "user-2".into(),
            ..subscription(7)
        }],
        vec![RemoteSubscription {
            user_id: String::new(),
            ..subscription(7)
        }],
        vec![subscription(7), subscription(7)],
        (1..=129).map(subscription).collect(),
    ] {
        let error = sync::checked(&subs, "user-1").unwrap_err();
        assert_eq!(error.code, ProviderCode::BadResponse);
        assert!(!error.to_string().contains("://"));
    }
}

#[test]
fn names_are_the_plans_numbered_only_when_shared() {
    let names = sync::names(&[
        subscription(7),
        RemoteSubscription {
            plan_name: "基础版".into(),
            ..subscription(9)
        },
        subscription(11),
        RemoteSubscription {
            plan_name: String::new(),
            plan_id: " team ".into(),
            ..subscription(12)
        },
        RemoteSubscription {
            plan_name: "  ".into(),
            ..subscription(13)
        },
        RemoteSubscription {
            plan_name: String::new(),
            plan_id: String::new(),
            ..subscription(14)
        },
    ]);
    assert_eq!(
        names,
        BTreeMap::from([
            (7, "专业版 · #7".into()),
            (9, "基础版".into()),
            (11, "专业版 · #11".into()),
            (12, "team".into()),
            (13, "pro".into()),
            (14, "#14".into())
        ])
    );
}

#[test]
fn what_blocks_a_download() {
    use ProviderCode::*;
    let mut sub = subscription(7);
    assert_eq!(sync::blocked(&sub, NOW), None);
    sub.total = None;
    sub.expire_at = None;
    assert_eq!(sync::blocked(&sub, NOW), None);
    sub.expire_at = Some(NOW - DAY);
    assert_eq!(sync::blocked(&sub, NOW), None);
    sub.usable = false;
    assert_eq!(sync::blocked(&sub, NOW), Some(SubscriptionExpired));
    sub.status = "disabled".into();
    assert_eq!(sync::blocked(&sub, NOW), Some(SubscriptionDisabled));
    sub.status = "expired".into();
    sub.expire_at = None;
    assert_eq!(sync::blocked(&sub, NOW), Some(SubscriptionExpired));
    for sub in [
        RemoteSubscription {
            usable: false,
            download: 99 * GIB,
            ..subscription(7)
        },
        RemoteSubscription {
            usable: false,
            start_at: NOW + DAY,
            ..subscription(7)
        },
    ] {
        assert_eq!(sync::blocked(&sub, NOW), Some(SubscriptionUnusable));
    }
}

#[test]
fn the_statuses_shown() {
    use Condition::*;
    let mut sub = subscription(7);
    assert_eq!(sub.condition(NOW), Active);
    sub.expire_at = Some(NOW + 3.0 * DAY);
    assert_eq!(sub.condition(NOW), Expiring);
    sub.expire_at = Some(NOW + 3.0 * DAY + 1.0);
    assert_eq!(sub.condition(NOW), Active);
    sub.download = 89 * GIB;
    assert_eq!(sub.condition(NOW), TrafficLow);
    sub.download -= 1;
    sub.trial = true;
    assert_eq!(sub.condition(NOW), Active);
    assert!(sub.trial);
    sub.usable = false;
    sub.start_at = NOW + DAY;
    assert_eq!(sub.condition(NOW), NotStarted);
    sub.download = 99 * GIB;
    assert_eq!(sub.condition(NOW), TrafficUsedUp);
    sub.status = "expired".into();
    assert_eq!(sub.condition(NOW), Expired);
    sub.status = "disabled".into();
    assert_eq!(sub.condition(NOW), Disabled);
}

#[test]
fn a_first_sync_adds_a_profile_for_each_subscription_at_the_end() {
    let original = list(vec![local()]);
    let subs = [
        subscription(7),
        RemoteSubscription {
            usable: false,
            plan_name: "基础版".into(),
            ..subscription(9)
        },
    ];
    let result = sync::reconcile(&original, &provider(), &subs, NOW);
    assert_eq!(result.profiles.active, original.active);
    assert!(result.profiles.has_global_override);
    assert_eq!(
        ids(&result.profiles),
        [
            "local",
            "8c13763276495cf78c5fb2690cb7351b",
            result.added[1].as_str()
        ]
    );
    let seven = &result.profiles.profiles[1];
    let nine = &result.profiles.profiles[2];
    assert_eq!(seven.name, "专业版");
    assert_eq!(nine.name, "基础版");
    assert!(
        matches!(&seven.kind,ProfileKind::Provider {provider_id,remote_id:7} if provider_id=="p1")
    );
    assert!(matches!(
        nine.kind,
        ProfileKind::Provider { remote_id: 9, .. }
    ));
    assert_eq!((seven.auto_update_hours, seven.updated_at), (12, 0.0));
    let usage = seven.usage.as_ref().unwrap();
    assert_eq!(
        (usage.upload, usage.download, usage.total, usage.expire),
        (GIB, 9 * GIB, 100 * GIB, (NOW + 30.0 * DAY) as u64)
    );
    assert_eq!(result.added, [seven.id.clone(), nine.id.clone()]);
    assert_eq!(result.changed, result.added);
    assert_eq!(result.refresh, result.added[..1]);
    for (id, sub) in result.added.iter().zip(subs) {
        assert_eq!(result.stored[id].record(), sub.record());
    }
    assert!(result.missing.is_empty() && result.renamed.is_empty());
}

#[test]
fn new_ids_do_not_replace_unrelated_profiles() {
    let mut existing = local();
    existing.id = ProfileId::new("8c13763276495cf78c5fb2690cb7351b".into()).unwrap();
    let original = list(vec![existing]);
    let subs = [subscription(7)];
    let first = sync::reconcile(&original, &provider(), &subs, NOW);
    assert_ne!(first.added[0], original.profiles[0].id);
    assert_eq!(first.profiles.active, original.active);
    let second = sync::reconcile_with_stored(&first.profiles, &provider(), &subs, &subs, NOW);
    assert!(second.added.is_empty());
    assert_eq!(second.refresh, first.added);
}

#[test]
fn quota_comparisons_do_not_overflow_or_round() {
    let mut sub = RemoteSubscription {
        upload: u64::MAX,
        download: u64::MAX,
        total: Some(u64::MAX),
        ..subscription(7)
    };
    assert_eq!(sub.condition(NOW), Condition::TrafficLow);
    sub.usable = false;
    assert_eq!(sub.condition(NOW), Condition::TrafficUsedUp);
    let mut larger = RemoteSubscription {
        upload: 0,
        download: 0,
        total: Some(u64::MAX),
        ..subscription(9)
    };
    let smaller = RemoteSubscription {
        id: 7,
        upload: 1,
        ..larger.clone()
    };
    assert_eq!(
        sync::most_left(&[smaller, larger.clone()], NOW).unwrap().id,
        9
    );
    larger.total = None;
    let forever = RemoteSubscription {
        id: 10,
        expire_at: None,
        ..larger.clone()
    };
    assert_eq!(sync::most_left(&[larger, forever], NOW).unwrap().id, 10);
}

#[test]
fn new_profiles_go_after_the_providers_last_one() {
    let mid = Profile {
        kind: ProfileKind::Subscription { url: LINK.into() },
        ..profile("mid", 0)
    };
    let original = list(vec![profile("a", 7), mid, profile("b", 9), other()]);
    let result = sync::reconcile(
        &original,
        &provider(),
        &[subscription(7), subscription(9), subscription(12)],
        NOW,
    );
    assert_eq!(
        ids(&result.profiles),
        ["a", "mid", "b", result.added[0].as_str(), "other"]
    );
}

#[test]
fn an_unchanged_subscription_with_a_config_is_left_alone() {
    let original = list(vec![Profile {
        usage: Some(subscription(7).usage()),
        ..profile("a", 7)
    }]);
    let current = RemoteSubscription {
        upload: 2 * GIB,
        ..subscription(7)
    };
    let result =
        sync::reconcile_with_stored(&original, &provider(), &[current], &[subscription(7)], NOW);
    assert_eq!(
        result.profiles.profiles[0].usage.as_ref().unwrap().upload,
        2 * GIB
    );
    assert_eq!(original.profiles[0].usage.as_ref().unwrap().upload, GIB);
    assert!(
        result.changed.is_empty()
            && result.refresh.is_empty()
            && result.renamed.is_empty()
            && result.added.is_empty()
    );
}

#[test]
fn a_changed_subscription_is_updated_when_usable() {
    let original = list(vec![profile("a", 7)]);
    for (current, refresh) in [
        (
            RemoteSubscription {
                plan_id: "max".into(),
                ..subscription(7)
            },
            true,
        ),
        (
            RemoteSubscription {
                status: "expired".into(),
                ..subscription(7)
            },
            false,
        ),
        (
            RemoteSubscription {
                usable: false,
                ..subscription(7)
            },
            false,
        ),
        (
            RemoteSubscription {
                updated_at: NOW,
                ..subscription(7)
            },
            true,
        ),
        (
            RemoteSubscription {
                access: "link".into(),
                ..subscription(7)
            },
            true,
        ),
    ] {
        let result = sync::reconcile_with_stored(
            &original,
            &provider(),
            &[current],
            &[subscription(7)],
            NOW,
        );
        assert_eq!(result.changed, [original.profiles[0].id.clone()]);
        assert_eq!(result.refresh, result.changed[..usize::from(refresh)]);
    }
}

#[test]
fn a_usable_profile_without_a_config_is_downloaded() {
    let original = list(vec![Profile {
        updated_at: 0.0,
        ..profile("a", 7)
    }]);
    let result = sync::reconcile_with_stored(
        &original,
        &provider(),
        &[subscription(7)],
        &[subscription(7)],
        NOW,
    );
    assert!(result.changed.is_empty());
    assert_eq!(result.refresh, [original.profiles[0].id.clone()]);
}

#[test]
fn names_follow_billing() {
    let original = list(vec![
        Profile {
            name: "Pro".into(),
            ..profile("a", 7)
        },
        profile("b", 9),
    ]);
    let subs = [subscription(7), subscription(9)];
    let result = sync::reconcile_with_stored(&original, &provider(), &subs, &subs, NOW);
    assert_eq!(
        result
            .renamed
            .iter()
            .map(ProfileId::as_str)
            .collect::<Vec<_>>(),
        ["a", "b"]
    );
    assert_eq!(result.profiles.profiles[0].name, "专业版 · #7");
    assert_eq!(result.profiles.profiles[1].name, "专业版 · #9");
    assert!(result.refresh.is_empty());
}

#[test]
fn a_subscription_no_longer_listed_is_missing_and_kept() {
    let original = list(vec![
        profile("a", 7),
        Profile {
            name: "基础版".into(),
            ..profile("b", 9)
        },
    ]);
    let result = sync::reconcile_with_stored(
        &original,
        &provider(),
        &[subscription(7)],
        &[subscription(7), subscription(9)],
        NOW,
    );
    let missing = &original.profiles[1].id;
    assert_eq!(result.missing, std::slice::from_ref(missing));
    assert!(!result.stored.contains_key(missing));
    assert_eq!(result.profiles.active, original.active);
    assert_eq!(result.profiles.profiles[1].name, "基础版");
    assert_eq!(result.profiles.profiles[1].updated_at, NOW - DAY);
}

#[test]
fn other_providers_and_other_kinds_are_untouched() {
    let original = list(vec![other(), local()]);
    let result = sync::reconcile(&original, &provider(), &[], NOW);
    assert_eq!(ids(&result.profiles), ["other", "local"]);
    assert!(result.missing.is_empty());
    assert_eq!(result.profiles.profiles[0].name, "别家");
    assert_eq!(result.profiles.profiles[1].name, "本地");
}

fn at(text: &str) -> f64 {
    text.parse::<jiff::Timestamp>().unwrap().as_second() as f64
}

#[test]
fn the_next_reset_on_the_purchase_day() {
    let january = "2026-01-31T23:30:00Z";
    let february = "2026-02-28T23:30:00Z";
    let march = "2026-03-31T23:30:00Z";
    for (start, period, next) in [
        (january, february, march),
        (january, "2026-03-15T12:00:00Z", march),
        (january, january, february),
        (
            "2027-12-15T08:00:00Z",
            "2027-12-15T08:00:00Z",
            "2028-01-15T08:00:00Z",
        ),
        (
            "2028-01-30T00:00:00Z",
            "2028-01-30T00:00:00Z",
            "2028-02-29T00:00:00Z",
        ),
    ] {
        let sub = RemoteSubscription {
            start_at: at(start),
            period_start: at(period),
            ..subscription(7)
        };
        assert_eq!(
            sync::next_reset(&sub, TimeZone::get("Asia/Shanghai").unwrap()),
            Some(at(next))
        );
    }
}

#[test]
fn the_next_reset_at_the_start_of_a_month() {
    let mut sub = RemoteSubscription {
        reset_mode: "month_start".into(),
        period_start: at("2026-11-01T00:05:00+08:00"),
        ..subscription(7)
    };
    assert_eq!(
        sync::next_reset(&sub, TimeZone::get("Asia/Shanghai").unwrap()),
        Some(at("2026-12-01T00:00:00+08:00"))
    );
    sub.period_start = at("2026-12-01T00:05:00+08:00");
    assert_eq!(
        sync::next_reset(&sub, TimeZone::get("Asia/Shanghai").unwrap()),
        Some(at("2027-01-01T00:00:00+08:00"))
    );
    sub.period_start = at("2026-03-02T00:00:00-08:00");
    assert_eq!(
        sync::next_reset(&sub, TimeZone::get("America/Los_Angeles").unwrap()),
        Some(at("2026-04-01T00:00:00-07:00"))
    );
}

#[test]
fn no_reset_without_one_or_without_dates() {
    let mut sub = subscription(7);
    sub.reset_mode = "none".into();
    assert_eq!(sync::next_reset(&sub, TimeZone::UTC), None);
    sub.reset_mode = "purchase_day".into();
    sub.start_at = 0.0;
    assert_eq!(sync::next_reset(&sub, TimeZone::UTC), None);
    sub.reset_mode = "month_start".into();
    for invalid in [0.0, f64::NAN, f64::MAX] {
        sub.period_start = invalid;
        assert_eq!(sync::next_reset(&sub, TimeZone::UTC), None);
    }
}

#[test]
fn the_usable_one_with_most_traffic_left_is_suggested() {
    let small = RemoteSubscription {
        total: Some(10 * GIB),
        download: 0,
        upload: 0,
        ..subscription(7)
    };
    let large = RemoteSubscription {
        total: Some(500 * GIB),
        ..subscription(9)
    };
    let short = RemoteSubscription {
        total: None,
        expire_at: Some(NOW + DAY),
        ..subscription(11)
    };
    let long = RemoteSubscription {
        total: None,
        expire_at: Some(NOW + 9.0 * DAY),
        ..subscription(12)
    };
    let expired = RemoteSubscription {
        total: None,
        status: "expired".into(),
        usable: false,
        ..subscription(13)
    };
    let choices = [small, large, short, long, expired];
    let pick = |subs: &[RemoteSubscription]| sync::most_left(subs, NOW).map(|sub| sub.id);
    assert_eq!(pick(&choices[..2]), Some(9));
    assert_eq!(pick(&choices), Some(12));
    assert_eq!(pick(&choices[4..]), None);
    assert_eq!(pick(&[]), None);
    assert_eq!(pick(&[subscription(9), subscription(7)]), Some(7));
}
