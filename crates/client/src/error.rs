macro_rules! error_codes {
    ($($variant:ident => $code:literal),+ $(,)?) => {
        #[derive(Debug, Clone, PartialEq, Eq)]
        pub enum ErrorCode {
            $($variant,)+
            Other(String),
        }

        impl From<String> for ErrorCode {
            fn from(code: String) -> Self {
                match code.as_str() {
                    $($code => Self::$variant,)+
                    _ => Self::Other(code),
                }
            }
        }

        impl KernelError {
            pub fn code(&self) -> &str {
                match &self.code {
                    $(ErrorCode::$variant => $code,)+
                    ErrorCode::Other(code) => code,
                }
            }
        }
    };
}

error_codes! {
    InvalidRequest => "invalid_request",
    UnsupportedProtocolVersion => "unsupported_protocol_version",
    UnsupportedMethod => "unsupported_method",
    NotImplemented => "not_implemented",
    NotClaimed => "not_claimed",
    OwnedByOtherUser => "owned_by_other_user",
    ServiceRestarting => "service_restarting",
    InvalidConfig => "invalid_config",
    NotRunning => "not_running",
    AlreadyRunning => "already_running",
    ApplyFailed => "apply_failed",
    InboundFailed => "inbound_failed",
    SystemProxyFailed => "system_proxy_failed",
    SystemProxyUnavailable => "system_proxy_unavailable",
    StartedWithoutSystemProxy => "started_without_system_proxy",
    ProviderUpdateFailed => "provider_update_failed",
    MeshLoginFailed => "mesh_login_failed",
    ClaimFailed => "claim_failed",
    TakeOverFailed => "take_over_failed",
    UnknownSubscription => "unknown_subscription",
    TooManySubscriptions => "too_many_subscriptions",
    OperationFailed => "operation_failed",
    Timeout => "timeout",
    Cancelled => "cancelled",
    CoreUnresponsive => "core_unresponsive",
    ResponseTooLarge => "response_too_large",
    InternalError => "internal_error",
    ServiceUnavailable => "service_unavailable",
    ConnectionClosed => "connection_closed",
    ExtensionNeedsApproval => "extension_needs_approval",
    ExtensionNeedsReboot => "extension_needs_reboot",
    ExtensionBusy => "extension_busy",
    ExtensionDeactivationPending => "extension_deactivation_pending",
    TunnelFailed => "tunnel_failed",
    NotAuthorized => "not_authorized",
}

#[derive(Clone, Debug)]
pub struct KernelError {
    pub code: ErrorCode,
    pub message: String,
    pub retryable: bool,
}

impl KernelError {
    pub fn system_proxy_unavailable(&self) -> bool {
        self.code == ErrorCode::SystemProxyUnavailable
            || (self.code == ErrorCode::StartedWithoutSystemProxy
                && self
                    .message
                    .contains("the desktop keeps no proxy settings MSeek can set"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_proxy_unavailable() {
        let mut error = KernelError {
            code: ErrorCode::SystemProxyUnavailable,
            message: String::new(),
            retryable: false,
        };
        assert!(error.system_proxy_unavailable());
        error.code = ErrorCode::StartedWithoutSystemProxy;
        assert!(!error.system_proxy_unavailable());
        error.message =
            "proxy: the desktop keeps no proxy settings MSeek can set (unsupported)".into();
        assert!(error.system_proxy_unavailable());
        error.code = ErrorCode::SystemProxyFailed;
        assert!(!error.system_proxy_unavailable());
    }
}
