use super::*;
use client::{ErrorCode, KernelError};

#[cfg(all(feature = "apple-manager", target_os = "macos"))]
struct ManagerCloud(Arc<client::ManagerLibrary>);

#[cfg(all(feature = "apple-manager", target_os = "macos"))]
#[async_trait::async_trait]
impl ICloudLibrary for ManagerCloud {
    async fn status(&self) -> Result<Option<String>, backup::BackupError> {
        self.0
            .icloud_status()
            .await
            .map_err(|_| backup::BackupError::Unavailable)
    }
    async fn save(&self, data: Vec<u8>) -> Result<String, backup::BackupError> {
        let info = backup::Snapshot::decode(&data)?.info();
        let metadata = serde_json::json!({"size": data.len(), "createdAt": info.created_at, "appVersion": info.app_version, "device": info.device, "profiles": info.counts.profiles, "plans": info.counts.plans});
        self.0
            .icloud_save_with_info(data, metadata.to_string())
            .await
            .map_err(|_| backup::BackupError::Unavailable)
    }
    async fn list(&self) -> Result<Vec<backup::BackupEntry>, backup::BackupError> {
        let records = self
            .0
            .icloud_records()
            .await
            .map_err(|_| backup::BackupError::Unavailable)?;
        let mut entries = Vec::new();
        for (id, metadata) in records {
            let value: serde_json::Value = serde_json::from_str(&metadata).unwrap_or_default();
            let (size, info) = if let (Some(size), Some(created_at)) =
                (value["size"].as_u64(), value["createdAt"].as_f64())
            {
                (
                    size,
                    backup::SnapshotInfo {
                        created_at,
                        device: value["device"].as_str().unwrap_or_default().into(),
                        app_version: value["appVersion"].as_str().unwrap_or_default().into(),
                        counts: backup::Counts {
                            profiles: value["profiles"].as_u64().unwrap_or_default(),
                            plans: value["plans"].as_u64().unwrap_or_default(),
                        },
                    },
                )
            } else {
                let bytes = self.download(&id).await?;
                (bytes.len() as u64, backup::Snapshot::decode(&bytes)?.info())
            };
            entries.push(backup::BackupEntry { id, size, info });
        }
        Ok(entries)
    }
    async fn download(&self, id: &str) -> Result<Vec<u8>, backup::BackupError> {
        self.0
            .icloud_download(id)
            .await
            .map_err(|_| backup::BackupError::Unavailable)
    }
    async fn delete(&self, id: &str) -> Result<(), backup::BackupError> {
        self.0
            .icloud_delete(id)
            .await
            .map_err(|_| backup::BackupError::Unavailable)
    }
}

fn unavailable(message: impl Into<String>) -> KernelError {
    KernelError {
        code: ErrorCode::ServiceUnavailable,
        message: message.into(),
        retryable: true,
    }
}

pub(super) fn connect_default(
    config: &mut AppConfig,
) -> Result<Arc<dyn KernelBackend>, KernelError> {
    match config.platform {
        #[cfg(feature = "control")]
        platform @ (ClientPlatform::Windows | ClientPlatform::MacOs | ClientPlatform::Linux) => {
            let executable = std::env::current_exe().ok();
            desktop::select(
                platform,
                std::env::var_os(desktop::DEV_SOCKET),
                executable.as_deref(),
            )
            .connect(&mut config.icloud)
        }
        _ => Err(unavailable("This platform requires an injected backend")),
    }
}

#[cfg(feature = "control")]
mod desktop {
    use super::*;
    use client::{ControlBackend, DuplexStream, StreamTransport};
    #[cfg(any(target_os = "linux", target_os = "macos", test))]
    use std::io;
    use std::{ffi::OsString, path::Path, pin::Pin};

    pub(super) const DEV_SOCKET: &str = "MSEEK_DEV_SOCKET";

    #[derive(Debug, PartialEq)]
    pub(super) enum Host {
        Pipe,
        Development(PathBuf),
        Release,
        Manager(PathBuf),
        Unavailable,
    }

    pub(super) fn select(
        platform: ClientPlatform,
        development: Option<OsString>,
        executable: Option<&Path>,
    ) -> Host {
        if platform == ClientPlatform::Windows {
            return Host::Pipe;
        }
        if let Some(path) = development.filter(|value| !value.is_empty()) {
            return Host::Development(path.into());
        }
        let Some(directory) = executable
            .and_then(|path| path.canonicalize().ok())
            .and_then(|path| path.parent().map(Path::to_owned))
        else {
            return Host::Unavailable;
        };
        match platform {
            ClientPlatform::Linux => {
                if let Ok(marker) = std::fs::read_to_string(directory.join("package-format"))
                    && matches!(marker.trim_ascii(), "deb" | "rpm")
                {
                    return Host::Release;
                }
            }
            ClientPlatform::MacOs => {
                if let Some(contents) = directory.parent() {
                    let manager = contents.join("Frameworks/MSeekManager.dylib");
                    if manager.is_file() {
                        return Host::Manager(manager);
                    }
                }
            }
            _ => {}
        }
        Host::Unavailable
    }

    impl Host {
        pub(super) fn connect(
            self,
            _cloud: &mut Option<Arc<dyn ICloudLibrary>>,
        ) -> Result<Arc<dyn KernelBackend>, KernelError> {
            let (transport, takeover): (Arc<dyn StreamTransport>, _) = match self {
                #[cfg(windows)]
                Self::Pipe => (
                    Arc::new(client::NamedPipe(product::PIPE_NAME.into())),
                    Takeover::Settings,
                ),
                #[cfg(any(target_os = "linux", target_os = "macos"))]
                Self::Development(path) => (Arc::new(client::UnixSocket(path)), Takeover::None),
                #[cfg(any(target_os = "linux", target_os = "macos"))]
                Self::Release => (Arc::new(LocalService::Release), Takeover::Settings),
                #[cfg(all(feature = "apple-manager", target_os = "macos"))]
                Self::Manager(path) => {
                    let manager = Arc::new(client::ManagerLibrary::load(&path).map_err(
                        |error| match error {
                            client::TransportError::Failed(error) => error,
                            _ => unavailable("Cannot load the bundled manager"),
                        },
                    )?);
                    _cloud.get_or_insert_with(|| Arc::new(super::ManagerCloud(manager.clone())));
                    return Ok(Arc::new(client::ExtensionBackend::new(
                        manager.clone(),
                        manager,
                    )));
                }
                _ => (Arc::new(LocalService::Unavailable), Takeover::None),
            };
            Ok(Arc::new(ControlBackend::new(transport, takeover)))
        }
    }

    enum LocalService {
        Unavailable,
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        Release,
    }

    #[cfg(any(target_os = "linux", target_os = "macos", test))]
    fn release_error(error: io::Error) -> KernelError {
        if error.kind() == io::ErrorKind::NotFound {
            unavailable(format!(
                "{} does not exist: enable the {}.socket unit",
                product::LINUX_SOCKET,
                product::LINUX_UNIT
            ))
        } else {
            unavailable(error.kind().to_string())
        }
    }

    impl StreamTransport for LocalService {
        fn open<'this, 'task>(
            &'this self,
        ) -> Pin<Box<dyn Future<Output = Result<Box<dyn DuplexStream>, KernelError>> + Send + 'task>>
        where
            'this: 'task,
            Self: 'task,
        {
            Box::pin(async move {
                match self {
                    Self::Unavailable => Err(unavailable(format!(
                        "no installed service; set {DEV_SOCKET} to a development service's socket"
                    ))),
                    #[cfg(any(target_os = "linux", target_os = "macos"))]
                    Self::Release => tokio::net::UnixStream::connect(product::LINUX_SOCKET)
                        .await
                        .map(|stream| Box::new(stream) as Box<dyn DuplexStream>)
                        .map_err(release_error),
                }
            })
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::tests::TempDir;

        #[test]
        fn the_development_socket_wins() {
            let dir = TempDir::new();
            let executable = dir.file("mseek", "");
            dir.file("package-format", "deb\n");
            let socket = dir.0.join("dev.sock");
            let choose =
                |platform| select(platform, Some(socket.clone().into()), Some(&executable));
            assert_eq!(choose(ClientPlatform::Windows), Host::Pipe);
            for platform in [ClientPlatform::Linux, ClientPlatform::MacOs] {
                let host = choose(platform);
                assert_eq!(host, Host::Development(socket.clone()));
                assert_eq!(
                    host.connect(&mut None).unwrap().capabilities().takeover,
                    Takeover::None
                );
            }
        }

        #[test]
        fn bundled_manager_is_selected_only_without_a_development_socket() {
            let dir = TempDir::new();
            std::fs::create_dir(dir.0.join("MacOS")).unwrap();
            std::fs::create_dir(dir.0.join("Frameworks")).unwrap();
            let executable = dir.file("MacOS/mseek", "");
            let choose = |socket| select(ClientPlatform::MacOs, socket, Some(&executable));
            assert_eq!(choose(None), Host::Unavailable);
            let manager = dir.file("Frameworks/MSeekManager.dylib", "");
            assert_eq!(choose(None), Host::Manager(manager.canonicalize().unwrap()));
            assert_eq!(
                choose(Some("dev.sock".into())),
                Host::Development("dev.sock".into())
            );
        }

        #[test]
        fn an_installed_package_talks_to_the_release_service() {
            let dir = TempDir::new();
            let executable = dir.file("mseek", "");
            for marker in ["deb\n", "rpm"] {
                dir.file("package-format", marker);
                let host = select(
                    ClientPlatform::Linux,
                    Some(OsString::new()),
                    Some(&executable),
                );
                assert_eq!(host, Host::Release);
                #[cfg(any(target_os = "linux", target_os = "macos"))]
                assert_eq!(
                    host.connect(&mut None).unwrap().capabilities().takeover,
                    Takeover::Settings
                );
            }
        }

        #[test]
        fn a_run_from_source_has_no_service_to_talk_to() {
            let dir = TempDir::new();
            let executable = dir.file("mseek", "");
            let choose = || select(ClientPlatform::Linux, None, Some(&executable));
            let backend = choose().connect(&mut None).unwrap();
            assert_eq!(backend.capabilities().takeover, Takeover::None);
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            let error = runtime.block_on(backend.get_info()).err().unwrap();
            assert_eq!(error.code(), "service_unavailable");
            assert!(error.message.contains(DEV_SOCKET));
            dir.file("package-format", "tar");
            assert_eq!(choose(), Host::Unavailable);
        }

        #[test]
        fn a_missing_socket_names_the_unit() {
            let error = release_error(io::ErrorKind::NotFound.into());
            assert_eq!(error.code(), "service_unavailable");
            assert!(error.retryable);
            assert!(error.message.contains("mseek.socket"));
        }

        #[test]
        fn other_failures_to_connect_pass_through() {
            let kind = io::ErrorKind::ConnectionRefused;
            assert_eq!(release_error(kind.into()).message, kind.to_string());
        }
    }
}
