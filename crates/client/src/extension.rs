use super::*;
#[cfg(all(test, target_os = "macos", not(feature = "apple-manager")))]
#[path = "apple.rs"]
mod apple;
#[cfg(any(test, all(feature = "apple-manager", target_os = "macos")))]
pub(crate) mod abi {
    macro_rules! codes {
        ($($name:ident = $value:literal,)+) => {
            $(pub(crate) const $name: i32 = $value;)+
            #[test]
            fn result_codes_match_the_header() {
                use std::collections::BTreeMap;
                let header = std::fs::read_to_string(concat!(
                    env!("CARGO_MANIFEST_DIR"), "/../../apple/Manager/MSeekManager.h"
                )).unwrap();
                let declared: BTreeMap<_, _> = header.lines()
                    .filter_map(|line| line.trim().strip_prefix("MSEEK_")?.strip_suffix(',')?.split_once(" = "))
                    .map(|(key, value)| (key, value.parse::<i32>().unwrap()))
                    .collect();
                assert_eq!(declared, BTreeMap::from([$( (stringify!($name), $name), )+]));
            }
        }
    }
    codes! {
        MANAGER_OK = 0,
        MANAGER_FAILED = 1,
        MANAGER_TIMED_OUT = 2,
        MANAGER_NOT_CONFIGURED = 3,
        MANAGER_NOT_CONNECTED = 4,
        MANAGER_NEEDS_APPROVAL = 5,
        MANAGER_NEEDS_REBOOT = 6,
        MANAGER_NOT_SIGNED_IN = 7,
        MANAGER_NOT_FOUND = 8,
        MANAGER_QUOTA_EXCEEDED = 9,
        MANAGER_UNREACHABLE = 10,
        MANAGER_BUSY = 11,
        MANAGER_CANCELLED = 12,
        TUNNEL_NOT_CONFIGURED = 0,
        TUNNEL_INVALID = 1,
        TUNNEL_DISCONNECTED = 2,
        TUNNEL_CONNECTING = 3,
        TUNNEL_CONNECTED = 4,
        TUNNEL_REASSERTING = 5,
        TUNNEL_DISCONNECTING = 6,
        ICLOUD_UNSUPPORTED = 0,
        ICLOUD_AVAILABLE = 1,
        ICLOUD_NO_ACCOUNT = 2,
        ICLOUD_RESTRICTED = 3,
        ICLOUD_TEMPORARILY_UNAVAILABLE = 4,
        ICLOUD_COULD_NOT_DETERMINE = 5,
    }
}
use prost::Message;
use protocol::{
    budget::{request_timeout, stamp_deadline},
    pb::{self, event::Payload, request::Method, response::Result as Reply},
};
use std::sync::{
    RwLock,
    atomic::{AtomicBool, AtomicU64, Ordering},
};
use tokio::{
    sync::{Mutex, OwnedMutexGuard},
    time::{Instant, timeout, timeout_at},
};

const ACTIVATE: Duration = Duration::from_secs(60);
const CONNECT: Duration = Duration::from_secs(30);
const STOP: Duration = Duration::from_secs(15);
const VERSION: u32 = product::PROTOCOL_VERSION as u32;
#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum TunnelStatus {
    NotConfigured,
    Invalid,
    Disconnected,
    Connecting,
    Connected,
    Reasserting,
    Disconnecting,
}

#[derive(Debug, Clone)]
pub enum TransportError {
    NotConfigured,
    NotConnected,
    Timeout,
    Cancelled,
    Failed(KernelError),
}
impl TransportError {
    pub fn code(&self) -> &str {
        match self {
            Self::NotConfigured => "not_configured",
            Self::NotConnected => "not_connected",
            Self::Timeout => "timeout",
            Self::Cancelled => "cancelled",
            Self::Failed(error) => error.code(),
        }
    }

    fn down(&self) -> bool {
        matches!(self, Self::NotConfigured | Self::NotConnected)
    }

    fn kernel(self) -> KernelError {
        match self {
            Self::Failed(error) => error,
            Self::Timeout => failure(ErrorCode::Timeout, "operation timed out", true),
            Self::Cancelled => failure(ErrorCode::Cancelled, "operation cancelled", false),
            Self::NotConfigured | Self::NotConnected => {
                failure(ErrorCode::NotRunning, "tunnel is not connected", false)
            }
        }
    }
}

#[async_trait::async_trait]
pub trait MessageTransport: Send + Sync {
    async fn send(&self, request: Vec<u8>, timeout: Duration) -> Result<Vec<u8>, TransportError>;
}

#[async_trait::async_trait]
pub trait TunnelController: Send + Sync {
    async fn activate(&self, t: Duration) -> Result<(), TransportError>;
    async fn start(&self, t: Duration, o: &PlatformTunnelOptions) -> Result<(), TransportError>;
    async fn stop(&self, t: Duration) -> Result<(), TransportError>;
    async fn status(&self) -> Result<TunnelStatus, TransportError>;
    async fn deactivate(&self, t: Duration) -> Result<(), TransportError>;
}

fn failure(code: ErrorCode, message: &str, retryable: bool) -> KernelError {
    KernelError {
        code,
        message: message.into(),
        retryable,
    }
}
fn unexpected() -> KernelError {
    failure(
        ErrorCode::InvalidRequest,
        "unexpected control response",
        false,
    )
}
fn remaining(deadline: Instant, limit: Duration) -> Result<Duration, KernelError> {
    deadline
        .checked_duration_since(Instant::now())
        .filter(|time| !time.is_zero())
        .map(|time| time.min(limit))
        .ok_or_else(|| TransportError::Timeout.kernel())
}
async fn bounded<T>(
    limit: Duration,
    operation: impl Future<Output = Result<T, TransportError>>,
) -> Result<T, KernelError> {
    timeout(limit, operation)
        .await
        .unwrap_or(Err(TransportError::Timeout))
        .map_err(TransportError::kernel)
}

#[derive(Default)]
struct Lifecycle {
    activated: bool,
    prepared: bool,
}
#[derive(Default)]
struct Topic {
    id: Option<u64>,
    level: Option<LogLevel>,
    snapshot: Vec<Connection>,
}
#[derive(Default)]
struct Session {
    answered: AtomicBool,
    traffic: Mutex<Topic>,
    connections: Mutex<Topic>,
    logs: Mutex<Topic>,
}
struct Native {
    controller: Arc<dyn TunnelController>,
    lifecycle: Arc<Mutex<Lifecycle>>,
    session: RwLock<Arc<Session>>,
}
impl Native {
    fn current(&self) -> Arc<Session> {
        self.session
            .read()
            .unwrap_or_else(|err| err.into_inner())
            .clone()
    }
    fn forget(&self, previous: &Arc<Session>) {
        let mut current = self.session.write().unwrap_or_else(|err| err.into_inner());
        if Arc::ptr_eq(previous, &current) {
            *current = Arc::default();
        }
    }
    async fn lock(&self, deadline: Instant) -> Result<OwnedMutexGuard<Lifecycle>, KernelError> {
        timeout_at(deadline, self.lifecycle.clone().lock_owned())
            .await
            .map_err(|_| TransportError::Timeout.kernel())
    }
    async fn prepare(
        &self,
        state: &mut Lifecycle,
        options: &RunOptions,
        deadline: Instant,
    ) -> Result<(), KernelError> {
        if !state.activated {
            let limit = remaining(deadline, ACTIVATE)?;
            bounded(limit, self.controller.activate(limit)).await?;
            state.activated = true;
        }
        state.prepared = false;
        let limit = remaining(deadline, CONNECT)?;
        bounded(limit, self.controller.start(limit, &options.platform)).await?;
        state.prepared = true;
        self.current().answered.store(true, Ordering::Release);
        Ok(())
    }
    async fn stop(&self, state: &mut Lifecycle, deadline: Instant) -> Result<(), KernelError> {
        state.prepared = false;
        let limit = remaining(deadline, STOP)?;
        bounded(limit, self.controller.stop(limit)).await?;
        self.forget(&self.current());
        Ok(())
    }
    async fn status(&self) -> TunnelStatus {
        bounded(Duration::from_secs(5), self.controller.status())
            .await
            .unwrap_or(TunnelStatus::Invalid)
    }
    async fn down_state(&self) -> pb::RunState {
        match self.status().await {
            TunnelStatus::Connecting | TunnelStatus::Connected | TunnelStatus::Reasserting => {
                pb::RunState::Starting
            }
            TunnelStatus::Disconnecting => pb::RunState::Stopping,
            _ => pb::RunState::Stopped,
        }
    }
}

struct PendingStart {
    runtime: tokio::runtime::Handle,
    native: Arc<Native>,
    guard: Option<OwnedMutexGuard<Lifecycle>>,
}
impl PendingStart {
    fn cleanup(&mut self) -> Option<tokio::task::JoinHandle<()>> {
        let mut guard = self.guard.take()?;
        let native = self.native.clone();
        Some(self.runtime.spawn(async move {
            let _ = native.stop(&mut guard, Instant::now() + STOP).await;
        }))
    }
}
impl Drop for PendingStart {
    fn drop(&mut self) {
        self.cleanup();
    }
}

pub struct ExtensionBackend {
    native: Arc<Native>,
    transport: Arc<dyn MessageTransport>,
    next_id: AtomicU64,
    core_version: RwLock<String>,
}
impl ExtensionBackend {
    pub fn new(
        transport: Arc<dyn MessageTransport>,
        controller: Arc<dyn TunnelController>,
    ) -> Self {
        Self {
            native: Arc::new(Native {
                controller,
                lifecycle: Arc::default(),
                session: RwLock::default(),
            }),
            transport,
            next_id: AtomicU64::new(1),
            core_version: RwLock::default(),
        }
    }
    async fn call(&self, method: Method) -> Result<Reply, TransportError> {
        self.exchange(&self.native.current(), method, None).await
    }
    async fn exchange(
        &self,
        session: &Arc<Session>,
        method: Method,
        deadline: Option<Instant>,
    ) -> Result<Reply, TransportError> {
        if !Arc::ptr_eq(session, &self.native.current()) {
            return Err(TransportError::NotConnected);
        }
        let mut request = pb::Request {
            method: Some(method),
            protocol_version: VERSION,
            id: self.next_id.fetch_add(1, Ordering::Relaxed),
            ..Default::default()
        };
        let budget = request_timeout(
            protocol::method_of(&request).ok_or_else(|| TransportError::Failed(unexpected()))?,
        );
        let end = Instant::now() + budget;
        let end = deadline.map_or(end, |deadline| deadline.min(end));
        let limit = end.saturating_duration_since(Instant::now());
        stamp_deadline(&mut request, limit).map_err(|_| TransportError::Timeout)?;
        let bytes = timeout_at(end, self.transport.send(request.encode_to_vec(), limit))
            .await
            .map_err(|_| TransportError::Timeout)?
            .inspect_err(|err| {
                if err.down() {
                    self.native.forget(session)
                }
            })?;
        if !Arc::ptr_eq(session, &self.native.current()) {
            return Err(TransportError::NotConnected);
        }
        session.answered.store(true, Ordering::Release);
        let closed = || {
            TransportError::Failed(failure(
                ErrorCode::ConnectionClosed,
                "invalid or mismatched extension response",
                true,
            ))
        };
        let response = pb::Response::decode(bytes.as_slice()).map_err(|_| closed())?;
        if response.protocol_version != VERSION {
            return Err(TransportError::Failed(failure(
                ErrorCode::UnsupportedProtocolVersion,
                "unsupported extension protocol version",
                false,
            )));
        }
        if let Some(Reply::Error(error)) = response.result {
            if response.id == 0 && error.code == "not_running" {
                self.native.forget(session);
                return Err(TransportError::NotConnected);
            }
            return Err(TransportError::Failed(error.into()));
        }
        if response.id != request.id {
            return Err(closed());
        }
        response
            .result
            .ok_or_else(|| TransportError::Failed(unexpected()))
    }
    async fn empty(&self, method: Method) -> Result<(), KernelError> {
        match self.call(method).await.map_err(TransportError::kernel)? {
            Reply::Empty(_) => Ok(()),
            _ => Err(unexpected()),
        }
    }
    async fn configure(
        &self,
        method: Method,
        deadline: Option<Instant>,
    ) -> Result<Option<CompositionReport>, KernelError> {
        match self
            .exchange(&self.native.current(), method, deadline)
            .await
            .map_err(TransportError::kernel)?
        {
            Reply::Empty(_) => Ok(None),
            Reply::Composition(report) => Ok(Some(report.into())),
            _ => Err(unexpected()),
        }
    }
    async fn cleanup_idle(&self) -> bool {
        let Ok(mut guard) = self.native.lifecycle.try_lock() else {
            return false;
        };
        if guard.prepared
            || !matches!(
                self.native.status().await,
                TunnelStatus::Connected | TunnelStatus::Reasserting
            )
        {
            return false;
        }
        let end = Instant::now() + STOP;
        let Ok(Reply::GetStatus(status)) = self
            .exchange(
                &self.native.current(),
                Method::GetStatus(Default::default()),
                Some(end),
            )
            .await
        else {
            return false;
        };
        matches!(status.state(), pb::RunState::Stopped | pb::RunState::Failed)
            && self.native.stop(&mut guard, end).await.is_ok()
    }
    async fn poll(
        &self,
        session: &Arc<Session>,
        topic: &mut Topic,
        subscribe: Method,
    ) -> Result<Vec<pb::Event>, TransportError> {
        let mut retried = false;
        loop {
            let subscription_id = if let Some(id) = topic.id {
                id
            } else {
                let Reply::Subscribe(reply) =
                    self.exchange(session, subscribe.clone(), None).await?
                else {
                    return Err(TransportError::Failed(unexpected()));
                };
                topic.id = Some(reply.subscription_id);
                reply.subscription_id
            };
            let method = Method::PollEvents(pb::PollEventsRequest {
                subscription_id,
                ..Default::default()
            });
            match self.exchange(session, method, None).await {
                Ok(Reply::PollEvents(reply)) => return Ok(reply.events),
                Ok(_) => return Err(TransportError::Failed(unexpected())),
                Err(err) if err.code() == "unknown_subscription" => {
                    topic.id = None;
                    if retried {
                        return Err(err);
                    }
                    retried = true;
                }
                Err(err) => return Err(err),
            }
        }
    }
}
fn idle<T: Default>(result: Result<T, TransportError>) -> Result<T, KernelError> {
    match result {
        Err(err) if err.down() || err.code() == "not_claimed" => Ok(T::default()),
        other => other.map_err(TransportError::kernel),
    }
}
#[async_trait::async_trait]
impl RoutingBackend for ExtensionBackend {
    async fn list_rules(&self) -> Result<Vec<Rule>, KernelError> {
        idle(
            self.call(Method::ListRules(Default::default()))
                .await
                .and_then(|response| match response {
                    Reply::ListRules(list) => Ok(list.rules.into_iter().map(Into::into).collect()),
                    _ => Err(TransportError::Failed(unexpected())),
                }),
        )
    }
    async fn match_rule(
        &self,
        config: &TunnelConfig,
        host: &str,
        port: u16,
        network: &str,
    ) -> Result<RuleMatch, KernelError> {
        let response = self
            .call(Method::MatchRule(pb::MatchRuleRequest {
                source: Some((&config.source).into()),
                overrides: config.overrides.clone(),
                host: host.into(),
                port: port.into(),
                network: network.into(),
            }))
            .await
            .map_err(TransportError::kernel)?;
        match response {
            Reply::MatchRule(found) => Ok(found.into()),
            _ => Err(unexpected()),
        }
    }
}

#[async_trait::async_trait]
impl MeshBackend for ExtensionBackend {
    async fn get_mesh_status(&self) -> Result<Vec<MeshStatus>, KernelError> {
        idle(
            self.call(Method::GetMeshStatus(Default::default()))
                .await
                .and_then(|response| match response {
                    Reply::GetMeshStatus(list) => {
                        Ok(list.networks.into_iter().map(Into::into).collect())
                    }
                    _ => Err(TransportError::Failed(unexpected())),
                }),
        )
    }
    async fn login_mesh(&self, name: &str) -> Result<String, KernelError> {
        match self
            .call(Method::LoginMesh(pb::LoginMeshRequest {
                name: name.into(),
            }))
            .await
            .map_err(TransportError::kernel)?
        {
            Reply::LoginMesh(login) => Ok(login.login_url),
            _ => Err(unexpected()),
        }
    }
}

#[async_trait::async_trait]
impl KernelBackend for ExtensionBackend {
    fn routing(&self) -> Option<&dyn RoutingBackend> {
        Some(self)
    }
    fn mesh(&self) -> Option<&dyn MeshBackend> {
        Some(self)
    }
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            takeover: Takeover::Tun,
            claims_owner: false,
            can_take_over: false,
            can_manage_extension: true,
            core_always_available: false,
        }
    }
    fn core_available(&self) -> bool {
        self.native.current().answered.load(Ordering::Acquire)
    }
    async fn get_info(&self) -> Result<HostInfo, KernelError> {
        match self.call(Method::GetInfo(Default::default())).await {
            Ok(Reply::GetInfo(info)) => {
                self.core_version
                    .write()
                    .unwrap_or_else(|err| err.into_inner())
                    .clone_from(&info.core_version);
                Ok(info.into())
            }
            Ok(_) => Err(unexpected()),
            Err(err) if err.down() => Ok(pb::GetInfoResponse {
                protocol_version: VERSION,
                service_version: product::version().into(),
                state: self.native.down_state().await.into(),
                core_version: self
                    .core_version
                    .read()
                    .unwrap_or_else(|err| err.into_inner())
                    .clone(),
                ..Default::default()
            }
            .into()),
            Err(err) => Err(err.kernel()),
        }
    }
    async fn get_status(&self) -> Result<HostStatus, KernelError> {
        match self.call(Method::GetStatus(Default::default())).await {
            Ok(Reply::GetStatus(status)) => {
                if !matches!(status.state(), pb::RunState::Stopped | pb::RunState::Failed)
                    || !self.cleanup_idle().await
                {
                    return Ok(status.into());
                }
            }
            Ok(_) => return Err(unexpected()),
            Err(err) if !err.down() && err.code() != "not_claimed" => return Err(err.kernel()),
            _ => {}
        }
        Ok(pb::GetStatusResponse {
            state: self.native.down_state().await.into(),
            mode: pb::Mode::Rule.into(),
            ..Default::default()
        }
        .into())
    }
    async fn prepare_start(&self, options: &RunOptions) -> Result<(), KernelError> {
        let end = Instant::now() + ACTIVATE + CONNECT;
        let mut guard = self.native.lock(end).await?;
        self.native.prepare(&mut guard, options, end).await
    }
    async fn validate(
        &self,
        config: &TunnelConfig,
    ) -> Result<Option<CompositionReport>, KernelError> {
        self.configure(Method::Validate(config.into()), None).await
    }
    async fn start(&self, config: &TunnelConfig) -> Result<Option<CompositionReport>, KernelError> {
        let end = Instant::now() + ACTIVATE + CONNECT + request_timeout(protocol::Method::Start);
        let mut guard = self.native.lock(end).await?;
        if !guard.prepared {
            self.native
                .prepare(&mut guard, &config.options, end)
                .await?;
        }
        guard.prepared = false;
        let mut pending = PendingStart {
            runtime: tokio::runtime::Handle::current(),
            native: self.native.clone(),
            guard: Some(guard),
        };
        let result = self
            .configure(
                Method::Start(pb::StartRequest {
                    options: Some((&taken_over(&config.options, Takeover::Tun)).into()),
                    ..config.into()
                }),
                Some(end),
            )
            .await;
        if result
            .as_ref()
            .is_err_and(|err| err.code != ErrorCode::AlreadyRunning)
        {
            if let Some(cleanup) = pending.cleanup() {
                let _ = cleanup.await;
            }
        } else {
            pending.guard = None;
        }
        result
    }
    async fn reload(
        &self,
        config: &TunnelConfig,
    ) -> Result<Option<CompositionReport>, KernelError> {
        self.configure(
            Method::Reload(pb::ReloadRequest {
                options: Some((&taken_over(&config.options, Takeover::Tun)).into()),
                ..config.into()
            }),
            None,
        )
        .await
    }
    async fn stop(&self) -> Result<(), KernelError> {
        let end = Instant::now() + STOP;
        let mut guard = self.native.lock(end).await?;
        self.native.stop(&mut guard, end).await
    }
    async fn extension_active(&self, activate: bool) -> Result<bool, KernelError> {
        let end = Instant::now() + ACTIVATE;
        let mut guard = self.native.lock(end).await?;
        if activate {
            let limit = remaining(end, ACTIVATE)?;
            bounded(limit, self.native.controller.activate(limit)).await?;
            guard.activated = true;
        }
        Ok(guard.activated
            || !matches!(
                bounded(remaining(end, ACTIVATE)?, self.native.controller.status()).await?,
                TunnelStatus::Invalid | TunnelStatus::NotConfigured
            ))
    }
    async fn deactivate_extension(&self, limit: Duration) -> Result<(), KernelError> {
        let end = Instant::now() + limit.min(ACTIVATE);
        let mut guard = self.native.lock(end).await?;
        let limit = remaining(end, ACTIVATE)?;
        *guard = Lifecycle::default();
        self.native.forget(&self.native.current());
        let result = bounded(limit, self.native.controller.deactivate(limit)).await;
        self.native.forget(&self.native.current());
        result.map_err(|mut err| {
            if matches!(
                err.code,
                ErrorCode::ExtensionNeedsApproval | ErrorCode::ExtensionNeedsReboot
            ) {
                err.code = ErrorCode::ExtensionDeactivationPending;
                err.retryable = true;
            }
            err
        })
    }
    async fn set_mode(&self, mode: Mode) -> Result<(), KernelError> {
        self.empty(Method::SetMode(pb::SetModeRequest {
            mode: pb::Mode::from(mode).into(),
        }))
        .await
    }
    async fn set_system_proxy(&self, on: bool) -> Result<(), KernelError> {
        self.empty(Method::SetSystemProxy(pb::SetSystemProxyRequest {
            enabled: on,
        }))
        .await
    }
    async fn inspect_source(
        &self,
        yaml: &str,
        info_filter: &str,
    ) -> Result<SourceInspection, KernelError> {
        match self
            .call(Method::InspectSource(pb::InspectSourceRequest {
                yaml: yaml.into(),
                info_filter: info_filter.into(),
            }))
            .await
            .map_err(TransportError::kernel)?
        {
            Reply::InspectSource(reply) => Ok(reply.into()),
            _ => Err(unexpected()),
        }
    }
    async fn list_groups(&self) -> Result<Vec<ProxyGroup>, KernelError> {
        idle(
            self.call(Method::ListGroups(Default::default()))
                .await
                .and_then(|reply| match reply {
                    Reply::ListGroups(list) => {
                        Ok(list.groups.into_iter().map(Into::into).collect())
                    }
                    _ => Err(TransportError::Failed(unexpected())),
                }),
        )
    }
    async fn select_proxy(&self, group: &str, proxy: &str) -> Result<(), KernelError> {
        self.empty(Method::SelectProxy(pb::SelectProxyRequest {
            group: group.into(),
            proxy: proxy.into(),
        }))
        .await
    }
    async fn health_check(&self, group: &str, test: DelayTest) -> Result<(), KernelError> {
        self.empty(Method::HealthCheck(pb::HealthCheckRequest {
            group: group.into(),
            test: pb::DelayTest::from(test).into(),
        }))
        .await
    }
    async fn poll_traffic(&self) -> Result<Vec<TrafficSample>, KernelError> {
        let session = self.native.current();
        let mut topic = session.traffic.lock().await;
        Ok(idle(
            self.poll(
                &session,
                &mut topic,
                Method::SubscribeTraffic(Default::default()),
            )
            .await,
        )?
        .into_iter()
        .filter_map(|event| match event.payload {
            Some(Payload::Traffic(sample)) => Some(sample.into()),
            _ => None,
        })
        .collect())
    }
    async fn poll_connections(&self) -> Result<Vec<Connection>, KernelError> {
        let session = self.native.current();
        let mut topic = session.connections.lock().await;
        let events = self
            .poll(
                &session,
                &mut topic,
                Method::SubscribeConnections(Default::default()),
            )
            .await;
        let events = match events {
            Ok(events) => events,
            Err(error) => {
                topic.snapshot.clear();
                return idle(Err(error));
            }
        };
        if let Some(snapshot) = events
            .into_iter()
            .rev()
            .find_map(|event| match event.payload {
                Some(Payload::Connections(snapshot)) => Some(snapshot),
                _ => None,
            })
        {
            topic.snapshot = snapshot.connections.into_iter().map(Into::into).collect();
        }
        Ok(topic.snapshot.clone())
    }
    async fn close_connection(&self, id: &str) -> Result<(), KernelError> {
        match self
            .empty(Method::CloseConnection(pb::CloseConnectionRequest {
                id: id.into(),
            }))
            .await
        {
            Err(err) if matches!(err.code, ErrorCode::InvalidRequest | ErrorCode::NotClaimed) => {
                Ok(())
            }
            other => other,
        }
    }
    async fn close_all_connections(&self) -> Result<(), KernelError> {
        self.empty(Method::CloseAllConnections(Default::default()))
            .await
    }
    async fn poll_logs(&self, level: LogLevel) -> Result<Vec<LogEntry>, KernelError> {
        let session = self.native.current();
        let mut topic = session.logs.lock().await;
        if topic.level != Some(level) {
            if let Some(subscription_id) = topic.id.take() {
                match self
                    .exchange(
                        &session,
                        Method::Unsubscribe(pb::UnsubscribeRequest { subscription_id }),
                        None,
                    )
                    .await
                {
                    Ok(Reply::Empty(_)) => {}
                    Ok(_) => return Err(unexpected()),
                    Err(err) if err.code() == "unknown_subscription" => {}
                    Err(err) => return idle(Err(err)),
                }
            }
            topic.level = Some(level);
        }
        let subscribe = Method::SubscribeLogs(pb::SubscribeLogsRequest {
            level: pb::LogLevel::from(level).into(),
        });
        Ok(idle(self.poll(&session, &mut topic, subscribe).await)?
            .into_iter()
            .filter_map(|event| match event.payload {
                Some(Payload::Log(entry)) => Some(entry.into()),
                _ => None,
            })
            .collect())
    }
    async fn close(&self) {
        self.native.forget(&self.native.current());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::VecDeque, sync::Mutex as StdMutex};
    use tokio::sync::Notify;

    struct State {
        tunnel: TunnelStatus,
        calls: Vec<&'static str>,
        requests: Vec<pb::Request>,
        all: Vec<bool>,
        replies: VecDeque<Reply>,
        response_id: Option<u64>,
        failure: Option<(&'static str, TransportError)>,
        block: Option<&'static str>,
    }
    struct Fake {
        state: StdMutex<State>,
        entered: Notify,
        release: Notify,
    }
    impl Fake {
        fn state(&self) -> std::sync::MutexGuard<'_, State> {
            self.state.lock().unwrap()
        }
        async fn record(&self, method: &'static str) -> Result<(), TransportError> {
            let block = {
                let mut state = self.state();
                state.calls.push(method);
                if state
                    .failure
                    .as_ref()
                    .is_some_and(|(key, _)| *key == method)
                {
                    return Err(state.failure.take().unwrap().1);
                }
                if state.block == Some(method) {
                    state.block = None;
                    true
                } else {
                    false
                }
            };
            if block {
                self.entered.notify_one();
                self.release.notified().await;
            }
            Ok(())
        }
    }
    #[async_trait::async_trait]
    impl TunnelController for Fake {
        async fn activate(&self, limit: Duration) -> Result<(), TransportError> {
            assert!(limit <= ACTIVATE);
            self.record("activate").await
        }
        async fn start(
            &self,
            limit: Duration,
            options: &PlatformTunnelOptions,
        ) -> Result<(), TransportError> {
            assert!(limit <= CONNECT);
            self.record("start").await?;
            let mut state = self.state();
            state.all.push(options.include_all_networks);
            state.tunnel = TunnelStatus::Connected;
            Ok(())
        }
        async fn stop(&self, limit: Duration) -> Result<(), TransportError> {
            assert!(!limit.is_zero() && limit <= STOP);
            self.record("stop").await?;
            self.state().tunnel = TunnelStatus::Disconnected;
            Ok(())
        }
        async fn status(&self) -> Result<TunnelStatus, TransportError> {
            self.record("status").await?;
            Ok(self.state().tunnel)
        }
        async fn deactivate(&self, limit: Duration) -> Result<(), TransportError> {
            assert!(limit <= ACTIVATE);
            self.record("deactivate").await?;
            self.state().tunnel = TunnelStatus::NotConfigured;
            Ok(())
        }
    }
    #[async_trait::async_trait]
    impl MessageTransport for Fake {
        async fn send(&self, bytes: Vec<u8>, limit: Duration) -> Result<Vec<u8>, TransportError> {
            self.record("send").await?;
            let mut state = self.state();
            let still_answering =
                state.tunnel == TunnelStatus::Disconnecting && !state.replies.is_empty();
            if !still_answering
                && !matches!(
                    state.tunnel,
                    TunnelStatus::Connected | TunnelStatus::Reasserting
                )
            {
                return Err(TransportError::NotConnected);
            }
            let request = pb::Request::decode(bytes.as_slice()).unwrap();
            assert_eq!(request.protocol_version, VERSION);
            assert!(
                request.deadline_unix_ms > 0
                    && request.timeout_ms > 0
                    && u128::from(request.timeout_ms) <= limit.as_millis()
            );
            let id = state.response_id.unwrap_or(request.id);
            state.requests.push(request);
            let reply = state.replies.pop_front().unwrap_or_else(ok);
            Ok(pb::Response {
                protocol_version: VERSION,
                id,
                result: Some(reply),
            }
            .encode_to_vec())
        }
    }
    fn setup(replies: impl IntoIterator<Item = Reply>) -> (Arc<ExtensionBackend>, Arc<Fake>) {
        let fake = Arc::new(Fake {
            state: StdMutex::new(State {
                tunnel: TunnelStatus::Connected,
                calls: Vec::new(),
                requests: Vec::new(),
                all: Vec::new(),
                replies: replies.into_iter().collect(),
                response_id: None,
                failure: None,
                block: None,
            }),
            entered: Notify::new(),
            release: Notify::new(),
        });
        (
            Arc::new(ExtensionBackend::new(fake.clone(), fake.clone())),
            fake,
        )
    }
    fn status(state: pb::RunState) -> Reply {
        Reply::GetStatus(pb::GetStatusResponse {
            state: state.into(),
            mode: pb::Mode::Global.into(),
            tun_enabled: true,
            ..Default::default()
        })
    }
    fn failed(code: ErrorCode, retryable: bool) -> TransportError {
        TransportError::Failed(failure(code, "manager failure", retryable))
    }
    fn start(host: Arc<ExtensionBackend>) -> tokio::task::JoinHandle<Result<(), KernelError>> {
        tokio::spawn(async move { host.start(&config()).await.map(|_| ()) })
    }
    fn ok() -> Reply {
        Reply::Empty(pb::Empty {})
    }
    fn error(code: &str) -> Reply {
        Reply::Error(pb::Error {
            code: code.into(),
            ..Default::default()
        })
    }
    fn subscribed(subscription_id: u64) -> Reply {
        Reply::Subscribe(pb::SubscribeResponse { subscription_id })
    }
    fn events(payloads: Vec<Payload>) -> Reply {
        Reply::PollEvents(pb::PollEventsResponse {
            events: payloads
                .into_iter()
                .map(|payload| pb::Event {
                    payload: Some(payload),
                })
                .collect(),
            dropped: 0,
        })
    }
    fn traffic(rate: u64) -> Reply {
        events(vec![Payload::Traffic(pb::TrafficSample {
            up_bytes_per_second: 1,
            down_bytes_per_second: rate,
            ..Default::default()
        })])
    }
    #[tokio::test]
    async fn extension_forwards_rules_and_mesh() {
        let (backend, _) = setup([
            Reply::ListRules(Default::default()),
            Reply::MatchRule(Default::default()),
            Reply::GetMeshStatus(Default::default()),
            Reply::LoginMesh(Default::default()),
        ]);
        let routing = backend.routing().unwrap();
        assert!(routing.list_rules().await.unwrap().is_empty());
        assert!(
            !routing
                .match_rule(&config(), "example.org", 443, "tcp")
                .await
                .unwrap()
                .matched
        );
        let mesh = backend.mesh().unwrap();
        assert!(mesh.get_mesh_status().await.unwrap().is_empty());
        assert!(mesh.login_mesh("test").await.unwrap().is_empty());
    }
    fn config() -> TunnelConfig {
        TunnelConfig {
            source: ConfigSource::Yaml("proxies: []\n".into()),
            overrides: vec![
                "mode: global\n".into(),
                "prepend-rules: [MATCH,DIRECT]\n".into(),
            ],
            options: RunOptions {
                tun_enabled: false,
                system_proxy_enabled: true,
                mixed_port: 7735,
                allow_lan: false,
                tun_stack: TunStack::Gvisor,
                platform: PlatformTunnelOptions {
                    include_all_networks: true,
                    per_app: None,
                },
            },
        }
    }

    #[tokio::test(start_paused = true)]
    async fn provider_message_timeout_does_not_wait_for_a_stuck_native_call() {
        let (host, fake) = setup([]);
        fake.state().block = Some("send");
        let before = Instant::now();
        assert_eq!(
            host.get_info().await.err().unwrap().code,
            ErrorCode::Timeout
        );
        assert_eq!(before.elapsed(), Duration::from_secs(15));
    }
    #[tokio::test]
    async fn explicit_activation_does_not_start_a_tunnel() {
        let (host, fake) = setup([]);
        assert!(host.extension_active(true).await.unwrap());
        assert!(host.extension_active(false).await.unwrap());
        assert_eq!(fake.state().calls, ["activate"]);
    }
    #[tokio::test]
    async fn deactivation_forgets_the_old_tunnel_and_next_connect_activates_again() {
        let (host, fake) = setup([]);
        host.start(&config()).await.unwrap();
        assert!(host.core_available());
        let session = host.native.current();
        session.traffic.lock().await.id = Some(42);
        host.deactivate_extension(ACTIVATE).await.unwrap();
        assert!(!host.core_available());
        assert!(host.native.current().traffic.lock().await.id.is_none());
        host.start(&config()).await.unwrap();
        assert_eq!(
            fake.state().calls,
            [
                "activate",
                "start",
                "send",
                "deactivate",
                "activate",
                "start",
                "send"
            ]
        );
    }
    #[tokio::test]
    async fn deactivation_pending_is_not_reported_as_success_and_can_be_retried() {
        for code in [
            ErrorCode::ExtensionNeedsApproval,
            ErrorCode::ExtensionNeedsReboot,
        ] {
            let (host, fake) = setup([]);
            fake.state().failure = Some(("deactivate", failed(code, false)));
            let err = host.deactivate_extension(ACTIVATE).await.unwrap_err();
            assert_eq!(err.code, ErrorCode::ExtensionDeactivationPending);
            assert!(err.retryable);
            assert!(!host.core_available());
            host.deactivate_extension(ACTIVATE).await.unwrap();
            assert_eq!(fake.state().calls, ["deactivate", "deactivate"]);
        }
    }
    #[tokio::test]
    async fn connect_cannot_overtake_deactivation() {
        let (host, fake) = setup([]);
        fake.state().block = Some("deactivate");
        let other = host.clone();
        let task = tokio::spawn(async move { other.deactivate_extension(ACTIVATE).await });
        fake.entered.notified().await;
        let connecting = start(host);
        tokio::task::yield_now().await;
        assert_eq!(fake.state().calls, ["deactivate"]);
        fake.release.notify_one();
        task.await.unwrap().unwrap();
        connecting.await.unwrap().unwrap();
        assert_eq!(
            fake.state().calls,
            ["deactivate", "activate", "start", "send"]
        );
    }
    #[tokio::test]
    async fn without_a_tunnel_the_host_reports_stopped_and_empty() {
        let (host, fake) = setup([]);
        fake.state().tunnel = TunnelStatus::Disconnected;
        let info = host.get_info().await.unwrap();
        assert_eq!(info.state, RunState::Stopped);
        assert_eq!(info.service_version, product::version());
        assert_eq!(info.protocol_version, VERSION);
        let status = host.get_status().await.unwrap();
        assert_eq!(status.mode, Mode::Rule);
        assert_eq!(status.state, RunState::Stopped);
        assert!(!status.tun_enabled);
        assert!(host.list_groups().await.unwrap().is_empty());
        assert!(host.poll_traffic().await.unwrap().is_empty());
        assert!(host.poll_connections().await.unwrap().is_empty());
        assert!(host.poll_logs(LogLevel::Info).await.unwrap().is_empty());
        for err in [
            host.validate(&config()).await.err(),
            host.inspect_source("yaml", "").await.err(),
            host.reload(&config()).await.err(),
            host.set_mode(Mode::Global).await.err(),
        ] {
            assert_eq!(err.unwrap().code, ErrorCode::NotRunning);
        }
        host.close().await;
        assert!(!fake.state().calls.contains(&"stop"));
        assert!(fake.state().requests.is_empty());
    }
    #[tokio::test]
    async fn a_tunnel_that_comes_up_or_goes_down_reads_as_starting_or_stopping() {
        let (host, fake) = setup([]);
        for (tunnel, expected) in [
            (TunnelStatus::Connecting, RunState::Starting),
            (TunnelStatus::Disconnecting, RunState::Stopping),
        ] {
            fake.state().tunnel = tunnel;
            assert_eq!(host.get_status().await.unwrap().state, expected);
        }
    }
    #[tokio::test]
    async fn start_activates_connects_and_sends_the_config() {
        let (host, fake) = setup([
            ok(),
            status(pb::RunState::Running),
            Reply::GetInfo(pb::GetInfoResponse {
                core_version: "v1.19.33".into(),
                ..Default::default()
            }),
        ]);
        let mut config = config();
        config.options.platform.include_all_networks = false;
        host.start(&config).await.unwrap();
        assert_eq!(host.get_status().await.unwrap().state, RunState::Running);
        assert_eq!(host.get_info().await.unwrap().core_version, "v1.19.33");
        host.reload(&config).await.unwrap();
        host.stop().await.unwrap();
        config.options.platform.include_all_networks = true;
        host.start(&config).await.unwrap();
        let state = fake.state();
        assert_eq!(state.all, [false, true]);
        assert_eq!(
            state.calls,
            [
                "activate", "start", "send", "send", "send", "send", "stop", "start", "send"
            ]
        );
        for (index, request) in state.requests.iter().enumerate() {
            assert_eq!(request.id, index as u64 + 1);
            let options = match request.method.as_ref().unwrap() {
                Method::Start(start) => {
                    assert_eq!(start.overrides, config.overrides);
                    assert!(matches!(&start.source, Some(pb::start_request::Source::ConfigYaml(yaml)) if yaml == "proxies: []\n"));
                    start.options.as_ref()
                }
                Method::Reload(reload) => reload.options.as_ref(),
                _ => continue,
            }.unwrap();
            assert!(options.tun_enabled && !options.system_proxy_enabled);
            assert_eq!(options.tun_stack(), pb::TunStack::Gvisor);
        }
    }
    #[tokio::test]
    async fn a_config_the_core_refuses_takes_the_tunnel_down_again() {
        let (host, fake) = setup([error("invalid_config")]);
        assert_eq!(
            host.start(&config()).await.err().unwrap().code,
            ErrorCode::InvalidConfig
        );
        assert_eq!(fake.state().tunnel, TunnelStatus::Disconnected);
        assert!(!host.core_available());
    }
    #[tokio::test]
    async fn prepare_start_brings_the_tunnel_up_for_the_core_to_answer() {
        let (host, fake) = setup([]);
        assert!(!host.core_available());
        host.prepare_start(&config().options).await.unwrap();
        assert!(host.core_available());
        host.validate(&config()).await.unwrap();
        host.start(&config()).await.unwrap();
        assert!(host.core_available());
        host.stop().await.unwrap();
        assert!(!host.core_available());
        assert_eq!(
            fake.state().calls,
            ["activate", "start", "send", "send", "stop"]
        );
    }
    #[tokio::test]
    async fn a_tunnel_left_up_without_a_configuration_goes_down_at_the_next_status() {
        for state in [pb::RunState::Stopped, pb::RunState::Failed] {
            let (host, fake) = setup([status(state), status(state)]);
            assert_eq!(host.get_status().await.unwrap().state, RunState::Stopped);
            assert_eq!(
                fake.state().calls,
                ["send", "status", "send", "stop", "status"]
            );
            assert!(!host.core_available());
        }
    }
    #[tokio::test]
    async fn a_running_core_or_a_tunnel_on_its_way_down_is_left_alone() {
        let (host, fake) = setup([status(pb::RunState::Running), status(pb::RunState::Stopped)]);
        assert_eq!(host.get_status().await.unwrap().state, RunState::Running);
        fake.state().tunnel = TunnelStatus::Disconnecting;
        assert_eq!(host.get_status().await.unwrap().state, RunState::Stopped);
        assert!(!fake.state().calls.contains(&"stop"));
    }
    #[tokio::test]
    async fn the_tunnel_this_process_prepares_for_start_stays_up() {
        let (host, fake) = setup([status(pb::RunState::Stopped)]);
        host.prepare_start(&config().options).await.unwrap();
        assert_eq!(host.get_status().await.unwrap().state, RunState::Stopped);
        host.start(&config()).await.unwrap();
        assert_eq!(fake.state().calls, ["activate", "start", "send", "send"]);
    }
    #[tokio::test]
    async fn a_status_read_while_start_runs_leaves_the_tunnel_up() {
        let (host, fake) = setup([status(pb::RunState::Stopped)]);
        fake.state().block = Some("send");
        let task = start(host.clone());
        fake.entered.notified().await;
        assert_eq!(host.get_status().await.unwrap().state, RunState::Stopped);
        fake.release.notify_one();
        task.await.unwrap().unwrap();
        assert!(!fake.state().calls.contains(&"stop"));
    }
    #[tokio::test(start_paused = true)]
    async fn a_start_that_spent_its_budget_still_takes_the_tunnel_down() {
        let (host, fake) = setup([]);
        fake.state().block = Some("send");
        let guard = host.native.lifecycle.lock().await;
        let task = start(host.clone());
        tokio::task::yield_now().await;
        tokio::time::advance(Duration::from_secs(145)).await;
        drop(guard);
        let before = Instant::now();
        assert_eq!(task.await.unwrap().unwrap_err().code, ErrorCode::Timeout);
        assert_eq!(before.elapsed(), Duration::from_secs(5));
        assert_eq!(fake.state().tunnel, TunnelStatus::Disconnected);
    }
    #[tokio::test]
    async fn a_cancelled_start_takes_the_tunnel_down_before_it_ends() {
        let (host, fake) = setup([]);
        fake.state().block = Some("send");
        let task = start(host.clone());
        fake.entered.notified().await;
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());
        let _guard = host.native.lifecycle.lock().await;
        assert_eq!(fake.state().calls, ["activate", "start", "send", "stop"]);
        assert_eq!(fake.state().tunnel, TunnelStatus::Disconnected);
    }
    #[tokio::test]
    async fn pending_activation_is_asked_again_on_the_next_start() {
        for (code, retryable) in [
            (ErrorCode::ExtensionNeedsApproval, true),
            (ErrorCode::ExtensionNeedsReboot, false),
        ] {
            let (host, fake) = setup([]);
            for _ in 0..2 {
                fake.state().failure = Some(("activate", failed(code.clone(), retryable)));
                let err = host.start(&config()).await.err().unwrap();
                assert_eq!(err.code, code);
                assert_eq!(err.retryable, retryable);
            }
            host.start(&config()).await.unwrap();
            assert_eq!(
                fake.state().calls,
                ["activate", "activate", "activate", "start", "send"]
            );
        }
    }
    #[tokio::test]
    async fn lifecycle_failures_become_host_errors() {
        for (code, retryable) in [
            (ErrorCode::TunnelFailed, true),
            (ErrorCode::Timeout, true),
            (ErrorCode::ExtensionNeedsReboot, false),
            (ErrorCode::ExtensionBusy, true),
            (ErrorCode::Cancelled, false),
        ] {
            let (host, fake) = setup([]);
            fake.state().failure = Some(("start", failed(code.clone(), retryable)));
            let err = host.start(&config()).await.err().unwrap();
            assert_eq!(err.code, code);
            assert_eq!(err.retryable, retryable);
            assert_eq!(err.message, "manager failure");
        }
    }
    #[tokio::test]
    async fn send_failures_become_host_errors() {
        for err in [
            failed(ErrorCode::ConnectionClosed, true),
            TransportError::Timeout,
        ] {
            let (host, fake) = setup([]);
            fake.state().failure = Some(("send", err.clone()));
            let result = host.get_status().await.err().unwrap();
            assert_eq!(result.code(), err.code());
            assert!(result.retryable);
        }
    }
    #[tokio::test]
    async fn an_extension_without_a_tunnel_attached_reads_as_starting() {
        let (host, fake) = setup([error("not_running"), error("not_running")]);
        fake.state().response_id = Some(0);
        assert_eq!(
            host.reload(&config()).await.err().unwrap().code,
            ErrorCode::NotRunning
        );
        assert_eq!(host.get_status().await.unwrap().state, RunState::Starting);
        assert!(!host.core_available());
    }
    #[tokio::test]
    async fn core_errors_and_mismatched_answers_raise() {
        let (host, fake) = setup([error("not_running"), status(pb::RunState::Running)]);
        assert_eq!(
            host.get_status().await.err().unwrap().code,
            ErrorCode::NotRunning
        );
        fake.state().response_id = Some(99);
        assert_eq!(
            host.get_status().await.err().unwrap().code,
            ErrorCode::ConnectionClosed
        );
    }
    #[tokio::test]
    async fn subscriptions_start_again_after_the_tunnel_went_down() {
        let (host, fake) = setup([subscribed(10), traffic(2), subscribed(11), traffic(3)]);
        assert_eq!(host.poll_traffic().await.unwrap().len(), 1);
        fake.state().tunnel = TunnelStatus::Disconnected;
        assert!(host.poll_traffic().await.unwrap().is_empty());
        fake.state().tunnel = TunnelStatus::Connected;
        assert_eq!(host.poll_traffic().await.unwrap().len(), 1);
        let state = fake.state();
        let ids: Vec<_> = state
            .requests
            .iter()
            .filter_map(|request| match &request.method {
                Some(Method::PollEvents(poll)) => Some(poll.subscription_id),
                _ => None,
            })
            .collect();
        assert_eq!(ids, [10, 11]);
    }
}
