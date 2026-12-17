use super::*;
#[cfg(test)]
pub(crate) mod tests;
use client::{ErrorCode, HostStatus, RecoveryState, RunState, TrafficSample};
use std::sync::{
    Weak,
    atomic::{AtomicBool, AtomicU64, Ordering},
};
use tokio::{
    sync::{Mutex, Notify},
    time::{Duration, Instant, sleep, timeout},
};

const EMPTY: Traffic = Traffic {
    up: 0,
    down: 0,
    up_total: 0,
    down_total: 0,
};
const BLANK: History = History {
    up: [0; 40],
    down: [0; 40],
};

pub fn saved_mode(settings: &store::Settings) -> Mode {
    match settings.mode.as_str() {
        "global" => Mode::Global,
        "direct" => Mode::Direct,
        _ => Mode::Rule,
    }
}

pub async fn change_mode(
    settings: &store::SettingsStore,
    running: Option<&dyn KernelBackend>,
    mode: Mode,
) -> Result<(), AppError> {
    if let Some(backend) = running {
        backend.set_mode(mode).await?;
    }
    let value = match mode {
        Mode::Rule => "rule",
        Mode::Global => "global",
        Mode::Direct => "direct",
    };
    settings.update(store::SettingsPatch {
        mode: Some(value.into()),
        ..Default::default()
    })?;
    Ok(())
}

fn phase(status: &HostStatus) -> Phase {
    match status.recovery_state {
        RecoveryState::Failed => Phase::RecoveryFailed,
        RecoveryState::None => match status.state {
            RunState::Starting => Phase::Connecting,
            RunState::Running => Phase::Connected,
            RunState::Stopping => Phase::Disconnecting,
            _ => Phase::Idle,
        },
        _ => Phase::Recovering,
    }
}

fn pace(visible: bool, phase: Phase, login: bool) -> Duration {
    Duration::from_secs(
        if visible
            || login
            || matches!(
                phase,
                Phase::Connecting | Phase::Disconnecting | Phase::Recovering
            )
        {
            1
        } else {
            30
        },
    )
}

impl TunnelState {
    fn sample(&mut self, sample: Option<TrafficSample>) {
        self.traffic = sample.map_or(EMPTY, |sample| Traffic {
            up: sample.up_bps,
            down: sample.down_bps,
            up_total: sample.up_total,
            down_total: sample.down_total,
        });
        self.history.up.rotate_left(1);
        self.history.down.rotate_left(1);
        self.history.up[39] = self.traffic.up;
        self.history.down[39] = self.traffic.down;
    }
}

pub(super) struct Session {
    pub panel: PolicyPanel,
    state: watch::Sender<TunnelState>,
    backend: Arc<dyn KernelBackend>,
    helper: bool,
    settings: store::SettingsStore,
    visible: watch::Receiver<bool>,
    reads: Mutex<Result<(), AppError>>,
    generation: AtomicU64,
    action: Mutex<()>,
    login: AtomicBool,
    wake: Notify,
}

impl Session {
    pub(super) fn subscribe_state(&self) -> watch::Receiver<TunnelState> {
        self.state.subscribe()
    }

    fn publish(&self, state: TunnelState) {
        self.state
            .send_if_modified(|current| std::mem::replace(current, state) != *current);
    }

    async fn read(&self, groups_due: bool) -> Result<(), AppError> {
        let status = self.backend.get_status().await?;
        let mut state = self.state.borrow().clone();
        let was_connected = state.phase == Phase::Connected;
        let (tun, system_proxy, saved) = self
            .settings
            .with(|s| (s.tun, s.system_proxy, saved_mode(s)));
        let running = status.state == RunState::Running;
        if !matches!(state.phase, Phase::NeedsApproval | Phase::NeedsReboot)
            || phase(&status) != Phase::Idle
        {
            if matches!(
                state.phase,
                Phase::Unavailable
                    | Phase::OtherUser
                    | Phase::RecoveryFailed
                    | Phase::NeedsApproval
                    | Phase::NeedsReboot
            ) {
                state.last_error = None;
            }
            state.phase = phase(&status);
        }
        if state.phase == Phase::RecoveryFailed {
            state.last_error = Some(AppError::new(
                "recovery_failed",
                &status.recovery_error,
                true,
            ));
        }
        if status.state != RunState::Stopped || status.recovery_state != RecoveryState::None {
            self.login.store(false, Ordering::Release);
        }
        state.can_take_over = false;
        state.core_available = self.backend.core_available();
        state.tun_enabled = if running { status.tun_enabled } else { tun };
        state.system_proxy_enabled = if running {
            status.system_proxy_enabled
        } else {
            system_proxy
        };
        let started = state.started_at_ms != status.started_at_unix_ms;
        let mode = if state.phase == Phase::Connected && was_connected && !started {
            status.mode
        } else {
            if state.phase == Phase::Connected && status.mode != saved {
                self.backend.set_mode(saved).await?;
            }
            saved
        };
        let changed = state.mode != mode || started;
        state.mode = mode;
        state.started_at_ms = status.started_at_unix_ms;
        let mut fetch = false;
        if !*self.visible.borrow() {
            state.history = BLANK;
            state.traffic = EMPTY;
        } else if state.phase == Phase::Connected {
            for sample in self.backend.poll_traffic().await? {
                state.sample(Some(sample));
            }
            if groups_due || changed || !was_connected {
                fetch = true;
            }
        } else {
            state.sample(None);
        }
        match self.panel.refresh(state.mode, running, fetch).await {
            Err(error) if error.code() == "busy" => {}
            result => result?,
        }
        self.publish(state);
        Ok(())
    }

    async fn poll(&self, groups: bool) -> Result<(), AppError> {
        self.generation.fetch_add(1, Ordering::Release);
        let result = self.read(groups).await;
        if let Err(error) = &result {
            let mut state = self.state.borrow().clone();
            let other = error.code() == "owned_by_other_user";
            if other {
                self.login.store(false, Ordering::Release);
            }
            state.phase = if other {
                Phase::OtherUser
            } else {
                Phase::Unavailable
            };
            state.can_take_over = other && self.helper && self.backend.capabilities().can_take_over;
            state.core_available = false;
            state.mode = self.settings.with(saved_mode);
            state.started_at_ms = 0;
            state.last_error = Some(error.clone());
            state.traffic = EMPTY;
            state.history = BLANK;
            let _ = self.panel.refresh(state.mode, false, false).await;
            self.publish(state);
        }
        result
    }

    pub async fn refresh(&self) -> Result<(), AppError> {
        let before = self.generation.load(Ordering::Acquire);
        let mut last = self.reads.lock().await;
        if before == self.generation.load(Ordering::Acquire) {
            *last = self.poll(true).await;
        }
        last.clone()
    }

    async fn monitor(
        self: Arc<Self>,
        mut previous: store::Settings,
        mut preferences: watch::Receiver<store::Settings>,
        mut library: watch::Receiver<profiles::LibraryState>,
    ) {
        let mut visible = self.visible.clone();
        let mut ticks = 0;
        let mut immediate = *visible.borrow_and_update() || self.login.load(Ordering::Acquire);
        let mut edits = self.panel.edits();
        library.mark_changed();
        loop {
            if !immediate {
                let interval = pace(
                    *visible.borrow(),
                    self.state.borrow().phase,
                    self.login.load(Ordering::Acquire),
                );
                tokio::select! {
                    changed = edits.changed() => {
                        if changed.is_err() { return; }
                        library.mark_changed();
                        continue;
                    },
                    changed = library.changed() => {
                        if changed.is_err() { return; }
                        let _guard = self.reads.lock().await;
                        let state = self.state.borrow().clone();
                        let live = state.phase == Phase::Connected;
                        let fetch = !live || *self.visible.borrow();
                        let _ = self.panel.refresh(state.mode, live, fetch).await;
                        continue;
                    },
                    _ = sleep(interval) => {},
                    _ = self.wake.notified() => ticks = 0,
                    changed = visible.changed() => {
                        if changed.is_err() { return; }
                        ticks = 0;
                    },
                    changed = preferences.changed() => {
                        if changed.is_err() { return; }
                        let next = preferences.borrow_and_update().clone();
                        previous.mode.clone_from(&next.mode);
                        if previous == next { continue; }
                        if previous.launch_at_login && !next.launch_at_login {
                            self.login.store(false, Ordering::Release);
                        }
                        previous = next;
                        ticks = 0;
                    }
                }
            }
            immediate = false;
            let mut last = self.reads.lock().await;
            *last = self.poll(ticks == 0).await;
            ticks = (ticks + 1) % 5;
        }
    }
}

#[derive(Clone, Copy)]
enum Action {
    Connect,
    Disconnect,
    Toggle,
    Mode(Mode),
    Tun(bool),
    Proxy(bool),
    TakeOver,
    Deactivate,
    Login,
}

#[derive(Clone)]
pub struct TunnelService {
    pub(super) _shared: Arc<Shared>,
    pub(super) session: Arc<Session>,
}

impl TunnelService {
    pub(super) fn new(shared: Arc<Shared>) -> Self {
        let capabilities = shared.backend.capabilities();
        let settings = shared._settings.current();
        let login = shared.config.launched_at_login
            && matches!(
                shared.config.platform,
                ClientPlatform::Windows | ClientPlatform::Linux
            )
            && shared.config.login_item.available();
        let session = Arc::new(Session {
            panel: PolicyPanel::new(shared._library.clone()),
            state: watch::Sender::new(TunnelState {
                phase: Phase::Idle,
                mode: saved_mode(&settings),
                started_at_ms: 0,
                tun_enabled: settings.tun,
                system_proxy_enabled: settings.system_proxy,
                takeover: capabilities.takeover,
                can_take_over: false,
                core_available: shared.backend.core_available(),
                traffic: EMPTY,
                history: BLANK,
                last_error: None,
            }),
            backend: shared.backend.clone(),
            helper: shared.config.elevated_helper.is_some(),
            settings: shared._settings.clone(),
            visible: shared.foreground.subscribe(),
            reads: Mutex::new(Ok(())),
            generation: AtomicU64::new(0),
            action: Mutex::new(()),
            login: AtomicBool::new(login),
            wake: Notify::new(),
        });
        shared.handle.spawn(session.clone().monitor(
            settings,
            shared._settings.subscribe(),
            shared._library.state(),
        ));
        if login {
            shared.handle.spawn(Self::login_at_launch(
                Arc::downgrade(&shared),
                session.clone(),
                shared.config.login_item.clone(),
                Instant::now() + Duration::from_secs(60),
            ));
        }
        Self {
            _shared: shared,
            session,
        }
    }

    async fn login_at_launch(
        shared: Weak<Shared>,
        session: Arc<Session>,
        item: Arc<dyn LoginItem>,
        deadline: Instant,
    ) {
        let attempt = async {
            let result = tokio::task::spawn_blocking(move || item.status()).await;
            match result {
                Ok(Ok(status)) if status.enabled && !status.needs_approval => (),
                Ok(Ok(_)) => return false,
                _ => {
                    if session.login.swap(false, Ordering::AcqRel) {
                        session.state.send_modify(|state| {
                            state.last_error = Some(AppError::new(
                                "login_item_failed",
                                "Cannot read login item",
                                false,
                            ));
                        });
                    }
                    return false;
                }
            }
            if !session.login.load(Ordering::Acquire) {
                return false;
            }
            if session.refresh().await.is_err() {
                let mut state = session.state.subscribe();
                let _ = state
                    .wait_for(|snapshot| snapshot.phase != Phase::Unavailable)
                    .await;
            }
            true
        };
        if matches!(tokio::time::timeout_at(deadline, attempt).await, Ok(true))
            && session.login.load(Ordering::Acquire)
            && let Some(_shared) = shared.upgrade()
        {
            let service = Self {
                _shared,
                session: session.clone(),
            };
            let _ = service.perform(Action::Login).await;
        }
        session.login.store(false, Ordering::Release);
    }
    pub fn state(&self) -> watch::Receiver<TunnelState> {
        let receiver = self.session.state.subscribe();
        if !*self.session.visible.borrow() {
            self.session.wake.notify_one();
        }
        receiver
    }

    pub async fn refresh(&self) -> Result<(), AppError> {
        let session = self.session.clone();
        self._shared
            .run(async move { session.refresh().await })
            .await
    }

    pub(super) async fn quit(&self, reason: QuitReason) -> QuitOutcome {
        self.session.login.store(false, Ordering::Release);
        self._shared.quit(reason, self.session.clone()).await
    }

    async fn command(&self, action: Action) -> Result<(), AppError> {
        if matches!(
            action,
            Action::Connect | Action::Disconnect | Action::Toggle | Action::Deactivate
        ) {
            self.session.login.store(false, Ordering::Release);
        }
        let service = self.clone();
        self._shared
            .run(async move { service.perform(action).await })
            .await
    }

    async fn perform(&self, action: Action) -> Result<(), AppError> {
        let session = &self.session;
        let busy = session
            .action
            .try_lock()
            .map_err(|_| AppError::new("extension_busy", "Tunnel operation in progress", true))?;
        let mut last = session.reads.lock().await;
        if matches!(action, Action::Disconnect | Action::Toggle)
            && session.generation.load(Ordering::Acquire) == 0
        {
            *last = session.poll(true).await;
            last.clone()?;
        }
        let previous = session.state.borrow().clone();
        if let Action::Mode(mode) = action {
            let live = previous.phase == Phase::Connected;
            let backend = live.then_some(session.backend.as_ref());
            change_mode(&session.settings, backend, mode).await?;
            session.state.send_modify(|state| state.mode = mode);
            session.panel.show_mode(mode).await;
            return Ok(());
        }
        let on = matches!(previous.phase, Phase::Connected | Phase::Recovering);
        let action = match action {
            Action::Login
                if !session.login.swap(false, Ordering::AcqRel)
                    || previous.phase != Phase::Idle =>
            {
                return Ok(());
            }
            Action::Login => Action::Connect,
            Action::Toggle if on => Action::Disconnect,
            Action::Toggle => Action::Connect,
            other => other,
        };
        if matches!(action, Action::Connect | Action::Disconnect)
            && (matches!(
                previous.phase,
                Phase::OtherUser | Phase::Connecting | Phase::Disconnecting
            ) || matches!(action, Action::Connect) == on)
        {
            return Ok(());
        }
        session.state.send_modify(|state| {
            state.last_error = None;
            state.phase = match action {
                Action::Connect => Phase::Connecting,
                Action::Disconnect => Phase::Disconnecting,
                _ => state.phase,
            };
        });
        let result = self.apply(action, previous.can_take_over).await;
        drop(busy);
        if let Err(error) = result {
            let mut state = previous;
            state.phase = match error.code() {
                "extension_needs_approval" => Phase::NeedsApproval,
                "extension_needs_reboot" => Phase::NeedsReboot,
                _ => state.phase,
            };
            state.last_error = Some(error.clone());
            session.publish(state);
            return Err(error);
        }
        *last = session.poll(true).await;
        last.clone()
    }

    async fn apply(&self, action: Action, can_take_over: bool) -> Result<(), AppError> {
        let shared = &self._shared;
        let tunnel = &shared._library.tunnel;
        let mut unavailable = tunnel.system_proxy_unavailable();
        let result: Result<(), AppError> = async {
            match action {
                Action::Connect => tunnel.start().await?,
                Action::Disconnect => tunnel.stop().await?,
                Action::Tun(on) => {
                    tunnel.set_tun(on).await?;
                    shared._settings.update(store::SettingsPatch {
                        tun: Some(on),
                        ..Default::default()
                    })?;
                }
                Action::Proxy(on) => {
                    tunnel.set_system_proxy(on).await?;
                    shared._settings.update(store::SettingsPatch {
                        system_proxy: Some(on),
                        ..Default::default()
                    })?;
                }
                Action::TakeOver => {
                    let helper = shared
                        .config
                        .elevated_helper
                        .as_deref()
                        .filter(|_| can_take_over)
                        .ok_or_else(|| {
                            AppError::new("not_authorized", "Takeover unavailable", false)
                        })?;
                    if let Err(error) = shared.backend.take_over(helper).await
                        && error.code != ErrorCode::Cancelled
                    {
                        return Err(error.into());
                    }
                }
                Action::Deactivate => {
                    if !shared.backend.capabilities().can_manage_extension {
                        return Err(AppError::new(
                            "unsupported_method",
                            "No system extension",
                            false,
                        ));
                    }
                    tunnel.deactivate_extension().await?;
                }
                Action::Toggle | Action::Login | Action::Mode(_) => unreachable!(),
            }
            Ok(())
        }
        .await;
        if unavailable.has_changed().unwrap_or(false) && *unavailable.borrow_and_update() {
            let _ = shared.events.send(AppEvent::SystemProxyUnavailable);
        }
        result
    }

    pub async fn connect(&self) -> Result<(), AppError> {
        self.command(Action::Connect).await
    }
    pub async fn disconnect(&self) -> Result<(), AppError> {
        self.command(Action::Disconnect).await
    }
    pub async fn toggle(&self) -> Result<(), AppError> {
        self.command(Action::Toggle).await
    }
    pub async fn set_mode(&self, mode: Mode) -> Result<(), AppError> {
        self.command(Action::Mode(mode)).await
    }
    pub async fn set_tun(&self, on: bool) -> Result<(), AppError> {
        self.command(Action::Tun(on)).await
    }
    pub async fn set_system_proxy(&self, on: bool) -> Result<(), AppError> {
        self.command(Action::Proxy(on)).await
    }
    pub async fn take_over(&self) -> Result<(), AppError> {
        self.command(Action::TakeOver).await
    }
    pub async fn deactivate_extension(&self) -> Result<(), AppError> {
        self.command(Action::Deactivate).await
    }
}

pub(super) async fn disconnect_to_quit(
    session: &Session,
) -> Result<tokio::sync::MutexGuard<'_, ()>, AppError> {
    timeout(Duration::from_secs(10), async {
        let guard = session.action.lock().await;
        let backend = &session.backend;
        let stop = session.state.borrow().phase == Phase::Connecting
            || match backend.get_status().await {
                Ok(status) => {
                    status.state != RunState::Stopped
                        || status.recovery_state != RecoveryState::None
                }
                Err(error) => !matches!(
                    error.code,
                    ErrorCode::OwnedByOtherUser | ErrorCode::ServiceUnavailable
                ),
            };
        if stop {
            backend.stop().await?;
        }
        Ok(guard)
    })
    .await
    .map_err(|_| AppError::new("timeout", "Disconnect timed out", true))?
}
