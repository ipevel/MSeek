use super::*;
#[async_trait::async_trait]
pub trait KernelBackend: Send + Sync + 'static {
    fn capabilities(&self) -> Capabilities;
    fn core_available(&self) -> bool;
    async fn get_info(&self) -> Result<HostInfo, KernelError>;
    async fn get_status(&self) -> Result<HostStatus, KernelError>;
    async fn prepare_start(&self, options: &RunOptions) -> Result<(), KernelError>;
    async fn validate(
        &self,
        config: &TunnelConfig,
    ) -> Result<Option<CompositionReport>, KernelError>;
    async fn start(&self, config: &TunnelConfig) -> Result<Option<CompositionReport>, KernelError>;
    async fn reload(&self, config: &TunnelConfig)
    -> Result<Option<CompositionReport>, KernelError>;
    async fn stop(&self) -> Result<(), KernelError>;
    async fn set_mode(&self, mode: Mode) -> Result<(), KernelError>;
    async fn set_system_proxy(&self, on: bool) -> Result<(), KernelError>;
    async fn inspect_source(
        &self,
        yaml: &str,
        info_filter: &str,
    ) -> Result<SourceInspection, KernelError>;
    async fn list_groups(&self) -> Result<Vec<ProxyGroup>, KernelError>;
    async fn select_proxy(&self, group: &str, proxy: &str) -> Result<(), KernelError>;
    async fn health_check(&self, group: &str, test: DelayTest) -> Result<(), KernelError>;
    async fn poll_traffic(&self) -> Result<Vec<TrafficSample>, KernelError>;
    async fn poll_connections(&self) -> Result<Vec<Connection>, KernelError>;
    async fn close_connection(&self, id: &str) -> Result<(), KernelError>;
    async fn close_all_connections(&self) -> Result<(), KernelError>;
    async fn poll_logs(&self, level: LogLevel) -> Result<Vec<LogEntry>, KernelError>;
    async fn claim(&self) -> Result<(), KernelError> {
        Err(KernelError {
            code: ErrorCode::UnsupportedMethod,
            message: "claim is not supported by this backend".into(),
            retryable: false,
        })
    }
    async fn take_over(&self, _helper: &dyn ElevatedHelper) -> Result<(), KernelError> {
        Err(KernelError {
            code: ErrorCode::UnsupportedMethod,
            message: "take_over is not supported by this backend".into(),
            retryable: false,
        })
    }
    async fn extension_active(&self, _activate: bool) -> Result<bool, KernelError> {
        Err(KernelError {
            code: ErrorCode::UnsupportedMethod,
            message: "No system extension".into(),
            retryable: false,
        })
    }
    async fn deactivate_extension(&self, _timeout: Duration) -> Result<(), KernelError> {
        Err(KernelError {
            code: ErrorCode::UnsupportedMethod,
            message: "deactivate_extension is not supported by this backend".into(),
            retryable: false,
        })
    }
    fn routing(&self) -> Option<&dyn RoutingBackend> {
        None
    }
    fn exits(&self) -> Option<&dyn ExitsBackend> {
        None
    }
    fn mesh(&self) -> Option<&dyn MeshBackend> {
        None
    }
    async fn close(&self);
}

#[async_trait::async_trait]
pub trait ElevatedHelper: Send + Sync {
    async fn run(&self) -> Result<(), KernelError>;
}

#[async_trait::async_trait]
pub trait RoutingBackend: Send + Sync {
    async fn list_rules(&self) -> Result<Vec<Rule>, KernelError>;
    async fn match_rule(
        &self,
        config: &TunnelConfig,
        host: &str,
        port: u16,
        network: &str,
    ) -> Result<RuleMatch, KernelError>;
}

#[async_trait::async_trait]
pub trait ExitsBackend: Send + Sync {
    async fn register_warp(
        &self,
        via: &str,
        protocol: WarpProtocol,
        account: Option<&WarpAccount>,
    ) -> Result<WarpAccount, KernelError>;
    async fn list_vpn_gate(&self, via: &str) -> Result<Vec<VpnGateServer>, KernelError>;
}

#[async_trait::async_trait]
pub trait MeshBackend: Send + Sync {
    async fn get_mesh_status(&self) -> Result<Vec<MeshStatus>, KernelError>;
    async fn login_mesh(&self, name: &str) -> Result<String, KernelError>;
}
