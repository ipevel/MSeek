use super::*;

macro_rules! translate {
    ($from:ty => $to:ty, $($variant:ident),+) => {
        impl From<$from> for $to {
            fn from(value: $from) -> Self {
                match value { $(<$from>::$variant => Self::$variant,)+ }
            }
        }
    };
}
translate!(Platform => app::ClientPlatform, MacOs, Windows, Linux, Android, Ios);
translate!(Mode => app::Mode, Rule, Global, Direct);
translate!(app::Mode => Mode, Rule, Global, Direct);
translate!(app::Takeover => Takeover, Settings, Tun, None);
translate!(app::Phase => Phase, Idle, Connecting, Connected, Disconnecting, Recovering, RecoveryFailed, OtherUser, Unavailable, NeedsApproval, NeedsReboot);
#[cfg(feature = "foreign")]
translate!(TunnelStatus => client::TunnelStatus, NotConfigured, Invalid, Disconnected, Connecting, Connected, Reasserting, Disconnecting);

impl From<app::AppError> for FfiError {
    fn from(error: app::AppError) -> Self {
        match error.code.as_str() {
            "timeout" => Self::Timeout,
            "cancelled" => Self::Cancelled,
            "not_configured" => Self::NotConfigured,
            "not_connected" => Self::NotConnected,
            _ => Self::Failed {
                detail: error.code.clone(),
                code: error.code,
                retryable: error.retryable,
                retry_after_s: error.retry_after_s,
            },
        }
    }
}
impl From<app::TunnelState> for TunnelState {
    fn from(state: app::TunnelState) -> Self {
        let traffic = state.traffic;
        Self {
            phase: state.phase.into(),
            mode: state.mode.into(),
            started_at_ms: state.started_at_ms,
            tun_enabled: state.tun_enabled,
            system_proxy_enabled: state.system_proxy_enabled,
            takeover: state.takeover.into(),
            can_take_over: state.can_take_over,
            core_available: state.core_available,
            traffic: Traffic {
                up: traffic.up,
                down: traffic.down,
                up_total: traffic.up_total,
                down_total: traffic.down_total,
            },
            history: History {
                up: state.history.up.into(),
                down: state.history.down.into(),
            },
            last_error: state.last_error.map(|error| error.code),
        }
    }
}
impl From<app::LinkAction> for LinkActionFfi {
    fn from(action: app::LinkAction) -> Self {
        match (action.kind, action.handle, action.origin) {
            (app::LinkKind::Install, Some(handle), _) => Self::Install {
                handle,
                name: action.name.unwrap_or_default(),
            },
            (app::LinkKind::Provider, _, Some(origin)) => Self::Provider { origin },
            _ => Self::Ignored,
        }
    }
}
impl From<app::AppEvent> for AppEventFfi {
    fn from(event: app::AppEvent) -> Self {
        match event {
            app::AppEvent::LinkReceived(action) => Self::LinkReceived {
                action: action.into(),
            },
            app::AppEvent::RestoreCompleted => Self::RestoreCompleted,
            app::AppEvent::ShowWindow => Self::ShowWindow,
            app::AppEvent::SystemProxyUnavailable => Self::SystemProxyUnavailable,
        }
    }
}
