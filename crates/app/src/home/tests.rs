use super::*;
use crate::tunnel::tests::fixture;
use crate::{
    tests::TempDir,
    tunnel::tests::{Host, config},
};
use client::{DelayTest, Proxy};

async fn offline(app: &App) -> HomePanel {
    offline_group(app, |_| true).await
}

async fn offline_group(app: &App, matches: impl Fn(&str) -> bool) -> HomePanel {
    let mut panel = app.home.panel();
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        panel
            .wait_for(|value| {
                value.source == PanelSource::Configuration
                    && value
                        .groups
                        .first()
                        .is_some_and(|group| matches(&group.name))
            })
            .await
            .unwrap()
            .clone()
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn stopped_composition_matches_the_started_plan() {
    let dir = TempDir::new();
    let host = Arc::new(Host::default());
    let app = App::open(config(&dir, host.clone())).unwrap();
    let path = dir.file(
        "pool.yaml",
        "proxies: [{name: Tokyo, type: ss}, {name: Hong Kong, type: vmess}]\n",
    );
    app.shared
        ._library
        .profiles
        .import_file(&path)
        .await
        .unwrap();
    let mut preview = offline(&app).await;
    assert_eq!(host.count("start"), 0);
    assert_eq!(host.count("list_groups"), 0);
    assert!(preview.groups[0].selectable);
    assert_eq!(preview.groups.last().unwrap().kind, "URLTest");
    assert_eq!(preview.groups.last().unwrap().regions.len(), 2);
    assert!(preview.groups[0].others.iter().any(|name| name == "DIRECT"));
    app.set_foreground(true);
    app.tunnel.connect().await.unwrap();
    preview.source = PanelSource::Kernel;
    assert_eq!(preview, *app.home.panel().borrow());
    app.tunnel.disconnect().await.unwrap();
    let routing = store::Routing(&app.shared._library.dependencies().db);
    let mut plan = routing.plans().unwrap().remove(0);
    plan.groups
        .iter_mut()
        .find(|group| group.id == "auto")
        .unwrap()
        .group_type = "fallback".into();
    routing.put_plan(&plan).unwrap();
    let mut panel = app.home.panel();
    let updated = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        panel.wait_for(|value| {
            value.source == PanelSource::Configuration
                && value
                    .groups
                    .last()
                    .is_some_and(|group| group.kind == "Fallback")
        }),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(!updated.groups.last().unwrap().selectable);
}

#[tokio::test]
async fn choices_survive_reopening_and_replay_only_manual_groups() {
    let (dir, host, app) = fixture().await;
    let preview = offline_group(&app, |name| name == "Pick").await;
    assert_eq!(preview.groups[0].now, "Auto");
    app.home
        .select_proxy("Pick".into(), "Hong Kong".into())
        .await
        .unwrap();
    app.home
        .select_proxy("Auto".into(), "Tokyo".into())
        .await
        .unwrap();
    assert_eq!(app.home.panel().borrow().groups[0].now, "Hong Kong");
    assert_eq!(host.count("select_proxy"), 0);
    drop(app);
    let app = App::open(config(&dir, host.clone())).unwrap();
    assert_eq!(offline(&app).await.groups[0].now, "Hong Kong");
    app.set_foreground(true);
    app.tunnel.connect().await.unwrap();
    assert_eq!(host.count("select_proxy"), 1);
    assert_eq!(host.list_groups().await.unwrap()[0].now, "Hong Kong");
    app.home
        .select_proxy("Pick".into(), "Auto".into())
        .await
        .unwrap();
    app.tunnel.disconnect().await.unwrap();
    assert_eq!(offline(&app).await.groups[0].now, "Auto");
    app.tunnel.connect().await.unwrap();
    assert_eq!(host.list_groups().await.unwrap()[0].now, "Auto");
}

#[tokio::test]
async fn offline_choices_follow_the_plan_and_overrides_refresh_the_watch() {
    let (dir, _, app) = fixture().await;
    let library = &app.shared._library;
    let first = library.state().borrow().list.active.clone().unwrap();
    offline_group(&app, |name| name == "Pick").await;
    app.home
        .select_proxy("Pick".into(), "Hong Kong".into())
        .await
        .unwrap();
    let path = dir.file(
        "other.yaml",
        "proxies: [{name: Tokyo, type: ss}, {name: Hong Kong, type: ss}]
proxy-groups: [{name: Pick, type: select, proxies: [Tokyo, Hong Kong]}]
rules: ['MATCH,Pick']\n",
    );
    let list = library.profiles.import_file(&path).await.unwrap();
    let second = &list
        .profiles
        .iter()
        .find(|item| item.id != first)
        .unwrap()
        .id;
    let mut panel = app.home.panel();
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        library.profiles.activate(second).await.unwrap();
        panel
            .wait_for(|view| view.resolved_name("Pick") == Some("Hong Kong"))
            .await
            .unwrap();
        library.profiles.activate(&first).await.unwrap();
        panel
            .wait_for(|view| view.resolved_name("Pick") == Some("Hong Kong"))
            .await
            .unwrap();
        store::Profiles(&library.dependencies().db)
            .write_override(
                None,
                "proxy-groups: [{name: New, type: fallback, proxies: [DIRECT, REJECT]}]",
            )
            .unwrap();
        let view = panel
            .wait_for(|view| view.groups.first().is_some_and(|item| item.name == "New"))
            .await
            .unwrap();
        assert!(!view.groups[0].selectable);
        assert_eq!(view.groups[0].others, ["DIRECT", "REJECT"]);
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn an_unread_profile_can_be_previewed_without_a_core() {
    let dir = TempDir::new();
    let host = Arc::new(Host::default());
    host.inner.set_core_available(false);
    let app = App::open(config(&dir, host.clone())).unwrap();
    let path = dir.file(
        "unread.yaml",
        "proxies: [{name: Tokyo, type: ss}]
proxy-groups: [{name: Pick, type: select, proxies: [Tokyo, DIRECT]}]
rules: ['MATCH,Pick']\n",
    );
    app.shared
        ._library
        .profiles
        .import_file(&path)
        .await
        .unwrap();
    assert_eq!(
        offline(&app).await.groups[0].regions[0].nodes[0].kind,
        "Shadowsocks"
    );
    let group = offline(&app).await.groups[0].name.clone();
    app.home.select_proxy(group, "DIRECT".into()).await.unwrap();
    assert_eq!(app.home.panel().borrow().groups[0].now, "DIRECT");
    assert_eq!(host.count("select_proxy"), 0);
}

#[tokio::test]
async fn disconnected_tcp_distinguishes_a_listener_from_a_closed_port() {
    let dir = TempDir::new();
    let host = Arc::new(Host::default());
    let app = App::open(config(&dir, host.clone())).unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let open = listener.local_addr().unwrap().port();
    let closed = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let path = dir.file(
        "ports.yaml",
        &format!(
            "proxies:
  - {{name: Tokyo A, type: ss, server: 127.0.0.1, port: {open}}}
  - {{name: Tokyo B, type: ss, server: 127.0.0.1, port: {closed}}}
proxy-groups: [{{name: Pick, type: select, proxies: [Tokyo A, Tokyo B]}}]
rules: ['MATCH,Pick']\n"
        ),
    );
    app.shared
        ._library
        .profiles
        .import_file(&path)
        .await
        .unwrap();
    offline(&app).await;
    assert_eq!(
        *app.home.delay_progress().borrow(),
        DelayProgress::default()
    );
    let result = app.home.test_delays(None).await.unwrap();
    assert_eq!(result.method, "tcp");
    assert!(result.fallback);
    assert_eq!(
        *app.home.delay_progress().borrow(),
        DelayProgress { done: 2, total: 2 }
    );
    let view = offline(&app).await;
    let nodes = &view.groups[0].regions[0].nodes;
    assert!(nodes[0].delay_ms.unwrap() > 0);
    assert_eq!(nodes[1].delay_ms, Some(0));
    assert_eq!(host.count("health_check"), 0);
    app.tunnel.set_mode(Mode::Global).await.unwrap();
    assert_eq!(app.home.panel().borrow().groups[0].name, "GLOBAL");
    app.tunnel.set_mode(Mode::Rule).await.unwrap();
    assert_eq!(view, *app.home.panel().borrow());
}

#[tokio::test]
async fn local_place_rejects_an_active_tunnel() {
    let (_dir, _host, app) = fixture().await;
    app.tunnel.connect().await.unwrap();
    let changes = app.home.watch_local_place();
    assert_eq!(
        app.home.refresh_local_place().await.unwrap_err().code,
        "place_not_direct"
    );
    assert!(app.home.local_place().is_none());
    assert!(app.home.local_place_updated_at().is_none());
    assert!(!changes.has_changed().unwrap());
}

fn group(name: &str, kind: &str, now: &str, members: &[(&str, &str)]) -> ProxyGroup {
    ProxyGroup {
        name: name.into(),
        kind: kind.into(),
        now: now.into(),
        proxies: members
            .iter()
            .map(|&(name, kind)| Proxy {
                name: name.into(),
                kind: kind.into(),
                delay_ms: Some(68),
                tcp_delay_ms: None,
            })
            .collect(),
    }
}
fn groups() -> Vec<ProxyGroup> {
    vec![
        group(
            "Pick",
            "Selector",
            "Auto",
            &[
                ("Auto", "URLTest"),
                ("Tokyo", "ss"),
                ("香港 01", "ss"),
                ("DIRECT", "Direct"),
            ],
        ),
        group(
            "Auto",
            "URLTest",
            "香港 01",
            &[("香港 01", "ss"), ("Tokyo", "ss")],
        ),
        group("Video", "Selector", "Tokyo", &[("Tokyo", "ss")]),
        group("GLOBAL", "Selector", "Pick", &[("Pick", "Selector")]),
    ]
}
fn smart() -> HomePanel {
    panel(Mode::Rule, &groups(), DelayTest::Http)
}
#[test]
fn nested_groups_resolve_to_the_final_proxy() {
    let mut view = smart();
    assert_eq!(view.resolved_name("Pick"), Some("香港 01"));
    view.groups[1].now = "Pick".into();
    assert_eq!(view.resolved_name("Pick"), None);
    assert_eq!(view.resolved_name("unknown"), None);
}
#[test]
fn smart_lists_the_groups_with_the_node_each_uses() {
    let view = smart();
    assert_eq!(
        view.groups
            .iter()
            .map(|group| group.name.as_str())
            .collect::<Vec<_>>(),
        ["Pick", "Auto", "Video"]
    );
    assert_eq!(view.resolved_name("Video"), Some("Tokyo"));
    assert!(!view.groups[1].selectable);
    assert!(view.groups[1].regions[0].nodes[0].selected);
    assert_eq!(view.groups[0].others, ["DIRECT"]);
}
#[tokio::test]
async fn a_node_is_chosen_in_its_group() {
    let (_dir, host, app) = fixture().await;
    app.set_foreground(true);
    app.tunnel.connect().await.unwrap();
    app.home
        .select_proxy("Pick".into(), "Hong Kong".into())
        .await
        .unwrap();
    assert_eq!(
        app.home.panel().borrow().resolved_name("Pick"),
        Some("Hong Kong")
    );
    assert_eq!(host.count("select_proxy"), 1);
}
#[test]
fn search_and_region_chips_filter_across_groups() {
    let view = smart();
    assert_eq!(view.filtered("TOKYO", "").groups.len(), 3);
    let filtered = view.filtered("", "HK");
    assert_eq!(filtered.groups.len(), 2);
    assert!(
        filtered
            .groups
            .iter()
            .all(|group| group.regions.len() == 1 && group.regions[0].code == "HK")
    );
    assert!(view.filtered("Tokyo", "HK").groups.is_empty());
    assert_eq!(view.filtered("pick", "").groups[0].regions.len(), 2);
}
#[tokio::test]
async fn the_automatic_member_is_a_switch_in_its_group() {
    let (_dir, host, app) = fixture().await;
    app.set_foreground(true);
    app.tunnel.connect().await.unwrap();
    let panel = app.home.panel();
    assert_eq!(panel.borrow().groups[0].now, "Auto");
    app.home
        .select_proxy("Pick".into(), "Hong Kong".into())
        .await
        .unwrap();
    assert_eq!(panel.borrow().groups[0].now, "Hong Kong");
    let auto = panel.borrow().groups[0].auto_member.clone().unwrap();
    app.home.select_proxy("Pick".into(), auto).await.unwrap();
    assert_eq!(panel.borrow().groups[0].now, "Auto");
    let target = panel.borrow().resolved_name("Pick").unwrap().to_owned();
    assert_eq!(target, "Tokyo");
    app.home.select_proxy("Pick".into(), target).await.unwrap();
    assert_eq!(panel.borrow().groups[0].now, "Tokyo");
    assert_eq!(host.count("select_proxy"), 3);
}
#[test]
fn the_panel_follows_the_mode() {
    assert!(
        panel(Mode::Direct, &groups(), DelayTest::Http)
            .groups
            .is_empty()
    );
    let global = panel(Mode::Global, &groups(), DelayTest::Http);
    assert_eq!(global.groups.len(), 1);
    assert_eq!(global.groups[0].name, "GLOBAL");
    assert_eq!(smart().groups.len(), 3);
}
#[tokio::test]
async fn selecting_a_node_updates_both_screens() {
    let (_dir, _, app) = fixture().await;
    app.set_foreground(true);
    app.tunnel.connect().await.unwrap();
    let overview = app.home.panel();
    let choices = app.home.panel();
    app.home
        .select_proxy("Pick".into(), "Hong Kong".into())
        .await
        .unwrap();
    assert_eq!(overview.borrow().resolved_name("Pick"), Some("Hong Kong"));
    assert!(
        choices
            .borrow()
            .groups
            .iter()
            .find(|group| group.name == "Pick")
            .unwrap()
            .regions
            .iter()
            .flat_map(|region| &region.nodes)
            .any(|node| node.name == "Hong Kong" && node.selected)
    );
}
#[tokio::test]
async fn tcp_delay_tests() {
    let (_dir, host, app) = fixture().await;
    app.set_foreground(true);
    app.tunnel.connect().await.unwrap();
    app.shared
        ._settings
        .update(store::SettingsPatch {
            delay_test: Some("tcp".into()),
            ..Default::default()
        })
        .unwrap();
    app.home.test_delays(Some("Pick".into())).await.unwrap();
    assert_eq!(host.count("health_check"), 1);
    let raw = host.list_groups().await.unwrap();
    let pick = raw.iter().find(|group| group.name == "Pick").unwrap();
    assert!(pick.proxies[0].tcp_delay_ms.is_some());
    assert_eq!(
        *app.home.panel().borrow(),
        panel(Mode::Rule, &raw, DelayTest::Tcp)
    );
    assert_eq!(
        panel(Mode::Rule, &groups(), DelayTest::Tcp).groups[0].regions[0].nodes[0].delay_ms,
        None
    );
}

#[test]
fn local_city_falls_back_through_region_country_and_original() {
    let mut place = Place {
        city: Some("Hangzhou".into()),
        region: Some("Zhejiang Province".into()),
        country_code: Some("CN".into()),
        isp: Some("Comcast Cable".into()),
        ..Default::default()
    };
    let names = HomeService::place_names_zh(&place);
    assert_eq!(names.city.as_deref(), Some("杭州"));
    assert_eq!(names.region.as_deref(), Some("浙江"));
    assert_eq!(names.country.as_deref(), Some("中国"));
    assert_eq!(names.isp, place.isp);
    place.city = Some("Springfield".into());
    assert_eq!(
        HomeService::place_names_zh(&place).city.as_deref(),
        Some("浙江")
    );
    place.region = None;
    assert_eq!(
        HomeService::place_names_zh(&place).city.as_deref(),
        Some("中国")
    );
    place.country_code = Some("XX".into());
    assert_eq!(HomeService::place_names_zh(&place).city, place.city);
    place.city = None;
    assert_eq!(HomeService::place_names_zh(&place).city, None);
}

#[tokio::test(start_paused = true)]
async fn local_place_retries_failures_and_refreshes_on_return_to_idle() {
    use tokio::time::{Duration, Instant};
    let (_dir, _, app) = fixture().await;
    let (state, receiver) = watch::channel(app.tunnel.state().borrow().clone());
    let (_network, changes) = watch::channel(());
    let (attempts, mut calls) = tokio::sync::mpsc::unbounded_channel();
    let mut count = 0;
    tokio::spawn(local::monitor_idle(receiver, changes, move |_| {
        count += 1;
        attempts.send(Instant::now()).unwrap();
        async move {
            if count < 3 {
                Err(AppError::new("network", "offline", true))
            } else {
                Ok(Place::default())
            }
        }
    }));
    let first = calls.recv().await.unwrap();
    assert_eq!(calls.recv().await.unwrap() - first, Duration::from_secs(30));
    assert_eq!(calls.recv().await.unwrap() - first, Duration::from_secs(90));
    state.send_modify(|s| s.phase = Phase::Connected);
    tokio::time::advance(Duration::from_secs(3600)).await;
    tokio::task::yield_now().await;
    assert!(calls.try_recv().is_err());
    state.send_modify(|s| s.phase = Phase::Idle);
    let now = Instant::now();
    assert_eq!(calls.recv().await.unwrap(), now);
}
