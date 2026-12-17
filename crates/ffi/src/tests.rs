use super::*;
use std::{sync::Mutex, time::Duration};
use tokio::sync::mpsc;

#[derive(Default)]
struct Android(Mutex<Vec<&'static str>>);

#[async_trait::async_trait]
impl ForeignTunnelController for Android {
    async fn activate(&self, timeout_ms: u32) -> Result<(), FfiError> {
        assert!(timeout_ms > 0);
        self.0.lock().unwrap().push("activate");
        Ok(())
    }
    async fn start(&self, timeout_ms: u32, options: PlatformTunnelOptions) -> Result<(), FfiError> {
        assert!(timeout_ms > 0);
        assert!(options.include_all_networks);
        assert!(
            matches!(options.per_app, Some(PerAppProxy::Exclude { packages }) if packages == ["org.example.app"])
        );
        self.0.lock().unwrap().push("start");
        Ok(())
    }
    async fn stop(&self, timeout_ms: u32) -> Result<(), FfiError> {
        assert!(timeout_ms > 0);
        self.0.lock().unwrap().push("stop");
        Ok(())
    }
    async fn status(&self) -> Result<TunnelStatus, FfiError> {
        Ok(TunnelStatus::Disconnected)
    }
    async fn deactivate(&self, timeout_ms: u32) -> Result<(), FfiError> {
        assert!(timeout_ms > 0 && timeout_ms <= 1000);
        self.0.lock().unwrap().push("deactivate");
        Ok(())
    }
}

#[async_trait::async_trait]
impl ForeignMessageTransport for Android {
    async fn send(&self, req: Vec<u8>, timeout_ms: u32) -> Result<Vec<u8>, FfiError> {
        assert!(!req.is_empty() && timeout_ms > 0);
        Err(FfiError::NotConnected)
    }
}

impl Android {
    fn bridge(self: &Arc<Self>) -> PlatformBridge {
        PlatformBridge {
            tunnel: Some(self.clone()),
            transport: Some(self.clone()),
            credentials: None,
            icloud: None,
            oauth: None,
            ui_languages: vec!["en".into()],
        }
    }
}

#[tokio::test]
async fn disconnected_android_is_stopped_and_empty() {
    let android = Arc::new(Android::default());
    let mut bridge = android.bridge();
    let backend = bridge.backend().unwrap().unwrap();
    bridge.transport = None;
    assert!(matches!(bridge.backend(), Err(FfiError::NotConfigured)));
    assert_eq!(
        backend.get_info().await.unwrap().state,
        client::RunState::Stopped
    );
    assert_eq!(
        backend.get_status().await.unwrap().state,
        client::RunState::Stopped
    );
    assert!(backend.list_groups().await.unwrap().is_empty());
    assert!(backend.poll_traffic().await.unwrap().is_empty());
    assert!(backend.poll_connections().await.unwrap().is_empty());
    backend
        .prepare_start(&client::RunOptions {
            tun_enabled: true,
            system_proxy_enabled: false,
            mixed_port: 7890,
            allow_lan: false,
            tun_stack: client::TunStack::Profile,
            platform: client::PlatformTunnelOptions {
                include_all_networks: true,
                per_app: Some(client::PerAppProxy::Exclude(vec!["org.example.app".into()])),
            },
        })
        .await
        .unwrap();
    backend.stop().await.unwrap();
    backend
        .deactivate_extension(Duration::from_secs(1))
        .await
        .unwrap();
    assert_eq!(
        *android.0.lock().unwrap(),
        ["activate", "start", "stop", "deactivate"]
    );
}

struct Observer(mpsc::UnboundedSender<&'static str>);
impl StateObserver for Observer {
    fn tunnel(&self, state: TunnelState) {
        assert_eq!(state.history.up.len(), 40);
        let _ = self.0.send("state");
    }
    fn event(&self, event: AppEventFfi) {
        if matches!(
            event,
            AppEventFfi::LinkReceived {
                action: LinkActionFfi::Install { .. }
            }
        ) {
            let _ = self.0.send("install");
        }
    }
}

#[tokio::test]
async fn exports_share_the_app_and_observation_ends_on_drop() {
    let dir = tempfile::tempdir().unwrap();
    let android = Arc::new(Android::default());
    let open = || {
        open_app(
            dir.path().to_str().unwrap().into(),
            Platform::Android,
            android.bridge(),
        )
        .unwrap()
    };
    let handle = open();
    assert!(Arc::ptr_eq(&handle.app, &open().app));
    assert!(Arc::ptr_eq(&handle.app, &app::App::global()));
    handle.set_foreground(true);
    assert_eq!(handle.tunnel_state().history.down.len(), 40);
    let (send, mut receive) = mpsc::unbounded_channel();
    let subscription = handle.observe(Arc::new(Observer(send)));
    tokio::time::timeout(Duration::from_secs(5), async {
        assert_eq!(receive.recv().await, Some("state"));
        let url = "mseek://install-config?url=https%3A%2F%2Fexample.org%2Fsecret&name=test";
        let action = handle.handle_link(url.into());
        assert!(matches!(action, LinkActionFfi::Install { handle, name }
            if !handle.contains("secret") && name == "test"));
        let mut next = receive.recv().await;
        while next == Some("state") {
            next = receive.recv().await;
        }
        assert_eq!(next, Some("install"));
        drop(subscription);
        while receive.recv().await.is_some() {}
    })
    .await
    .unwrap();
    assert!(handle.set_mode(Mode::Direct).await.is_ok());
    assert!(handle.connect().await.is_err());
    assert!(handle.toggle().await.is_err());
    handle.disconnect().await.unwrap();
    handle.set_foreground(false);
}
