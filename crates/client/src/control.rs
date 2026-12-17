mod map;
#[cfg(test)]
mod tests;

use super::*;
use protocol::{
    budget::request_timeout,
    pb,
    pb::{event::Payload, request::Method, response::Result as Reply},
};
use tokio::{
    sync::{Mutex, watch},
    time::{Instant, sleep, timeout_at},
};

const CLAIM_TIMEOUT: Duration = Duration::from_secs(20);
const RETRY_DELAY: Duration = Duration::from_millis(500);

struct Subscription {
    id: u64,
    closed: watch::Receiver<bool>,
}

#[derive(Default)]
struct Connections {
    subscription: Option<Subscription>,
    snapshot_session: Option<watch::Receiver<bool>>,
    snapshot: Vec<Connection>,
}

#[derive(Default)]
struct Logs {
    subscription: Option<Subscription>,
    level: Option<LogLevel>,
}

fn request(method: Method) -> pb::Request {
    pb::Request {
        method: Some(method),
        ..Default::default()
    }
}

fn unexpected() -> KernelError {
    KernelError {
        code: ErrorCode::InvalidRequest,
        message: "unexpected control response".into(),
        retryable: false,
    }
}

fn timeout_error() -> KernelError {
    KernelError {
        code: ErrorCode::Timeout,
        message: "request timed out".into(),
        retryable: true,
    }
}

fn retry_claim(error: KernelError, deadline: Instant) -> Result<(), KernelError> {
    if !matches!(
        error.code,
        ErrorCode::ServiceRestarting | ErrorCode::ConnectionClosed | ErrorCode::ServiceUnavailable
    ) {
        return Err(error);
    }
    if Instant::now() >= deadline {
        return Err(timeout_error());
    }
    Ok(())
}

fn idle<T: Default>(result: Result<T, KernelError>) -> Result<T, KernelError> {
    match result {
        Err(error) if error.code == ErrorCode::NotClaimed => Ok(T::default()),
        other => other,
    }
}

fn empty(response: pb::Response) -> Result<(), KernelError> {
    match response.result {
        Some(Reply::Empty(_)) => Ok(()),
        _ => Err(unexpected()),
    }
}

fn budget(request: &pb::Request) -> Result<Duration, KernelError> {
    protocol::method_of(request)
        .map(request_timeout)
        .ok_or_else(unexpected)
}

pub struct ControlBackend {
    connection: FramedConnection,
    takeover: Takeover,
    traffic: Mutex<Option<Subscription>>,
    connections: Mutex<Connections>,
    logs: Mutex<Logs>,
}
impl ControlBackend {
    pub fn new(transport: Arc<dyn StreamTransport>, takeover: Takeover) -> Self {
        Self {
            connection: FramedConnection::new(transport),
            takeover,
            traffic: Mutex::default(),
            connections: Mutex::default(),
            logs: Mutex::default(),
        }
    }

    async fn read(&self, method: Method) -> Result<pb::Response, KernelError> {
        let request = request(method);
        let budget = budget(&request)?;
        self.connection.call(request, budget).await
    }

    async fn act(&self, build: impl Fn() -> Method) -> Result<pb::Response, KernelError> {
        let first = request(build());
        let budget = budget(&first)?;
        let deadline = Instant::now() + budget;
        match self.connection.call(first, budget).await {
            Err(error) if error.code == ErrorCode::NotClaimed => {
                self.claim_until(deadline.min(Instant::now() + CLAIM_TIMEOUT))
                    .await?;
                self.connection
                    .call(
                        request(build()),
                        deadline.saturating_duration_since(Instant::now()),
                    )
                    .await
            }
            other => other,
        }
    }

    async fn claim_until(&self, deadline: Instant) -> Result<(), KernelError> {
        timeout_at(deadline, async {
            loop {
                let remaining = deadline
                    .checked_duration_since(Instant::now())
                    .filter(|time| !time.is_zero())
                    .ok_or_else(timeout_error)?;
                match self
                    .connection
                    .call(request(Method::Claim(Default::default())), remaining)
                    .await
                {
                    Err(error) => {
                        retry_claim(error, deadline)?;
                        self.close().await;
                        sleep(RETRY_DELAY).await;
                    }
                    Ok(response) => return empty(response),
                }
            }
        })
        .await
        .map_err(|_| timeout_error())?
    }

    async fn configure(
        &self,
        build: impl Fn() -> Method,
    ) -> Result<Option<CompositionReport>, KernelError> {
        let response = self.act(build).await?;
        match response.result {
            Some(Reply::Empty(_) | Reply::Composition(_)) => Ok(map::report(response)),
            _ => Err(unexpected()),
        }
    }

    async fn poll(
        &self,
        held: &mut Option<Subscription>,
        subscribe: Method,
    ) -> Result<Vec<pb::Event>, KernelError> {
        let mut retried = false;
        loop {
            let subscription = match held {
                Some(current) if !*current.closed.borrow() => current,
                _ => {
                    let request = request(subscribe.clone());
                    let duration = budget(&request)?;
                    let (response, closed) =
                        self.connection.call_scoped(request, duration, None).await?;
                    let Some(Reply::Subscribe(reply)) = response.result else {
                        return Err(unexpected());
                    };
                    held.insert(Subscription {
                        id: reply.subscription_id,
                        closed,
                    })
                }
            };
            let poll = request(Method::PollEvents(pb::PollEventsRequest {
                subscription_id: subscription.id,
                ..Default::default()
            }));
            let duration = budget(&poll)?;
            match self
                .connection
                .call_scoped(poll, duration, Some(&subscription.closed))
                .await
            {
                Err(error) if error.code == ErrorCode::UnknownSubscription => {
                    *held = None;
                    if retried {
                        return Err(error);
                    }
                    retried = true;
                }
                result => {
                    return match result?.0.result {
                        Some(Reply::PollEvents(reply)) => Ok(reply.events),
                        _ => Err(unexpected()),
                    };
                }
            }
        }
    }

    async fn unsubscribe(&self, subscription: Subscription) -> Result<(), KernelError> {
        if *subscription.closed.borrow() {
            return Ok(());
        }
        let request = request(Method::Unsubscribe(pb::UnsubscribeRequest {
            subscription_id: subscription.id,
        }));
        let duration = budget(&request)?;
        match self
            .connection
            .call_scoped(request, duration, Some(&subscription.closed))
            .await
        {
            Err(error) if error.code == ErrorCode::UnknownSubscription => Ok(()),
            result => empty(result?.0),
        }
    }
}
#[async_trait::async_trait]
impl KernelBackend for ControlBackend {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            takeover: self.takeover,
            claims_owner: true,
            can_take_over: true,
            can_manage_extension: false,
            core_always_available: true,
        }
    }
    fn core_available(&self) -> bool {
        true
    }
    async fn get_info(&self) -> Result<HostInfo, KernelError> {
        match self.read(Method::GetInfo(Default::default())).await?.result {
            Some(Reply::GetInfo(info)) => Ok(info.into()),
            _ => Err(unexpected()),
        }
    }
    async fn get_status(&self) -> Result<HostStatus, KernelError> {
        match self.read(Method::GetStatus(Default::default())).await {
            Err(error) if error.code == ErrorCode::NotClaimed => Ok(pb::GetStatusResponse {
                state: pb::RunState::Stopped.into(),
                mode: pb::Mode::Rule.into(),
                ..Default::default()
            }
            .into()),
            result => match result?.result {
                Some(Reply::GetStatus(status)) => Ok(status.into()),
                _ => Err(unexpected()),
            },
        }
    }
    async fn prepare_start(&self, _options: &RunOptions) -> Result<(), KernelError> {
        Ok(())
    }
    async fn validate(
        &self,
        config: &TunnelConfig,
    ) -> Result<Option<CompositionReport>, KernelError> {
        self.configure(|| Method::Validate(config.into())).await
    }
    async fn start(&self, config: &TunnelConfig) -> Result<Option<CompositionReport>, KernelError> {
        self.configure(|| {
            Method::Start(pb::StartRequest {
                options: Some((&taken_over(&config.options, self.takeover)).into()),
                ..config.into()
            })
        })
        .await
    }
    async fn reload(
        &self,
        config: &TunnelConfig,
    ) -> Result<Option<CompositionReport>, KernelError> {
        self.configure(|| {
            Method::Reload(pb::ReloadRequest {
                options: Some((&taken_over(&config.options, self.takeover)).into()),
                ..config.into()
            })
        })
        .await
    }
    async fn stop(&self) -> Result<(), KernelError> {
        idle(
            self.read(Method::Stop(Default::default()))
                .await
                .and_then(empty),
        )
    }
    async fn set_mode(&self, mode: Mode) -> Result<(), KernelError> {
        empty(
            self.act(|| {
                Method::SetMode(pb::SetModeRequest {
                    mode: pb::Mode::from(mode).into(),
                })
            })
            .await?,
        )
    }
    async fn set_system_proxy(&self, on: bool) -> Result<(), KernelError> {
        empty(
            self.act(|| Method::SetSystemProxy(pb::SetSystemProxyRequest { enabled: on }))
                .await?,
        )
    }
    async fn inspect_source(
        &self,
        yaml: &str,
        info_filter: &str,
    ) -> Result<SourceInspection, KernelError> {
        match self
            .act(|| {
                Method::InspectSource(pb::InspectSourceRequest {
                    yaml: yaml.into(),
                    info_filter: info_filter.into(),
                })
            })
            .await?
            .result
        {
            Some(Reply::InspectSource(inspection)) => Ok(inspection.into()),
            _ => Err(unexpected()),
        }
    }
    async fn list_groups(&self) -> Result<Vec<ProxyGroup>, KernelError> {
        idle(
            self.read(Method::ListGroups(Default::default()))
                .await
                .and_then(|response| match response.result {
                    Some(Reply::ListGroups(list)) => {
                        Ok(list.groups.into_iter().map(Into::into).collect())
                    }
                    _ => Err(unexpected()),
                }),
        )
    }
    async fn select_proxy(&self, group: &str, proxy: &str) -> Result<(), KernelError> {
        empty(
            self.act(|| {
                Method::SelectProxy(pb::SelectProxyRequest {
                    group: group.into(),
                    proxy: proxy.into(),
                })
            })
            .await?,
        )
    }
    async fn health_check(&self, group: &str, test: DelayTest) -> Result<(), KernelError> {
        empty(
            self.act(|| {
                Method::HealthCheck(pb::HealthCheckRequest {
                    group: group.into(),
                    test: pb::DelayTest::from(test).into(),
                })
            })
            .await?,
        )
    }
    async fn poll_traffic(&self) -> Result<Vec<TrafficSample>, KernelError> {
        let mut held = self.traffic.lock().await;
        let events = idle(
            self.poll(&mut held, Method::SubscribeTraffic(Default::default()))
                .await,
        )?;
        Ok(events
            .into_iter()
            .filter_map(|event| match event.payload {
                Some(Payload::Traffic(sample)) => Some(sample.into()),
                _ => None,
            })
            .collect())
    }
    async fn poll_connections(&self) -> Result<Vec<Connection>, KernelError> {
        let mut state = self.connections.lock().await;
        let events = self
            .poll(
                &mut state.subscription,
                Method::SubscribeConnections(Default::default()),
            )
            .await;
        if state
            .snapshot_session
            .as_ref()
            .is_some_and(|closed| *closed.borrow())
            || matches!(&events, Err(error) if error.code == ErrorCode::NotClaimed)
        {
            state.snapshot.clear();
        }
        if let Some(snapshot) =
            idle(events)?
                .into_iter()
                .rev()
                .find_map(|event| match event.payload {
                    Some(Payload::Connections(snapshot)) => Some(snapshot),
                    _ => None,
                })
        {
            state.snapshot = snapshot.connections.into_iter().map(Into::into).collect();
            state.snapshot_session = state.subscription.as_ref().map(|held| held.closed.clone());
        }
        Ok(state.snapshot.clone())
    }
    async fn close_connection(&self, id: &str) -> Result<(), KernelError> {
        let result = self
            .read(Method::CloseConnection(pb::CloseConnectionRequest {
                id: id.into(),
            }))
            .await;
        match result {
            Err(error) if error.code == ErrorCode::InvalidRequest => Ok(()),
            other => idle(other.and_then(empty)),
        }
    }
    async fn close_all_connections(&self) -> Result<(), KernelError> {
        idle(
            self.read(Method::CloseAllConnections(Default::default()))
                .await
                .and_then(empty),
        )
    }
    async fn poll_logs(&self, level: LogLevel) -> Result<Vec<LogEntry>, KernelError> {
        let mut logs = self.logs.lock().await;
        if logs.level != Some(level) {
            if let Some(old) = logs.subscription.take() {
                self.unsubscribe(old).await?;
            }
            logs.level = Some(level);
        }
        let subscribe = Method::SubscribeLogs(pb::SubscribeLogsRequest {
            level: pb::LogLevel::from(level).into(),
        });
        let events = idle(self.poll(&mut logs.subscription, subscribe).await)?;
        Ok(events
            .into_iter()
            .filter_map(|event| match event.payload {
                Some(Payload::Log(entry)) => Some(entry.into()),
                _ => None,
            })
            .collect())
    }
    async fn claim(&self) -> Result<(), KernelError> {
        self.claim_until(Instant::now() + CLAIM_TIMEOUT).await
    }
    async fn take_over(&self, helper: &dyn ElevatedHelper) -> Result<(), KernelError> {
        helper.run().await?;
        self.close().await;
        self.claim().await
    }
    fn routing(&self) -> Option<&dyn RoutingBackend> {
        Some(self)
    }
    fn exits(&self) -> Option<&dyn ExitsBackend> {
        Some(self)
    }
    fn mesh(&self) -> Option<&dyn MeshBackend> {
        Some(self)
    }
    async fn close(&self) {
        self.connection.close().await;
    }
}

#[async_trait::async_trait]
impl RoutingBackend for ControlBackend {
    async fn list_rules(&self) -> Result<Vec<Rule>, KernelError> {
        idle(
            self.read(Method::ListRules(Default::default()))
                .await
                .and_then(|response| match response.result {
                    Some(Reply::ListRules(list)) => {
                        Ok(list.rules.into_iter().map(Into::into).collect())
                    }
                    _ => Err(unexpected()),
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
            .read(Method::MatchRule(pb::MatchRuleRequest {
                source: Some((&config.source).into()),
                overrides: config.overrides.clone(),
                host: host.into(),
                port: port.into(),
                network: network.into(),
            }))
            .await?;
        match response.result {
            Some(Reply::MatchRule(found)) => Ok(found.into()),
            _ => Err(unexpected()),
        }
    }
}

#[async_trait::async_trait]
impl ExitsBackend for ControlBackend {
    async fn register_warp(
        &self,
        via: &str,
        protocol: WarpProtocol,
        account: Option<&WarpAccount>,
    ) -> Result<WarpAccount, KernelError> {
        let request = pb::RegisterWarpRequest {
            via: via.into(),
            protocol: pb::WarpProtocol::from(protocol) as i32,
            device_id: account.map(|old| old.device_id.clone()).unwrap_or_default(),
            token: account.map(|old| old.token.clone()).unwrap_or_default(),
        };
        match self.read(Method::RegisterWarp(request)).await?.result {
            Some(Reply::RegisterWarp(reply)) => {
                reply.account.map(Into::into).ok_or_else(unexpected)
            }
            _ => Err(unexpected()),
        }
    }

    async fn list_vpn_gate(&self, via: &str) -> Result<Vec<VpnGateServer>, KernelError> {
        match self
            .read(Method::ListVpnGate(pb::ListVpnGateRequest {
                via: via.into(),
            }))
            .await?
            .result
        {
            Some(Reply::ListVpnGate(reply)) => {
                Ok(reply.servers.into_iter().map(Into::into).collect())
            }
            _ => Err(unexpected()),
        }
    }
}

#[async_trait::async_trait]
impl MeshBackend for ControlBackend {
    async fn get_mesh_status(&self) -> Result<Vec<MeshStatus>, KernelError> {
        idle(
            self.read(Method::GetMeshStatus(Default::default()))
                .await
                .and_then(|response| match response.result {
                    Some(Reply::GetMeshStatus(list)) => {
                        Ok(list.networks.into_iter().map(Into::into).collect())
                    }
                    _ => Err(unexpected()),
                }),
        )
    }
    async fn login_mesh(&self, name: &str) -> Result<String, KernelError> {
        match self
            .read(Method::LoginMesh(pb::LoginMeshRequest {
                name: name.into(),
            }))
            .await?
            .result
        {
            Some(Reply::LoginMesh(login)) => Ok(login.login_url),
            _ => Err(unexpected()),
        }
    }
}
