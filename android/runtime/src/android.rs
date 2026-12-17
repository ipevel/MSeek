use crate::{decode_reply, encode_options};
use embedding::jni::{
    JNIEnv,
    objects::{GlobalRef, JByteArray, JObject, JString, JValue},
};
use nsh_bindings::ffi::{
    self, FfiError, ForeignMessageTransport, ForeignTunnelController, PlatformTunnelOptions,
    TunnelStatus,
};
use platform::credentials::{AndroidCredentials, CredentialError, ForeignKeystore, Secret};
use std::sync::{Arc, OnceLock};

struct Host(GlobalRef);

impl Host {
    async fn exchange(
        &self,
        operation: &'static str,
        data: Vec<u8>,
        timeout: u32,
    ) -> Result<Vec<u8>, FfiError> {
        let host = self.0.clone();
        tokio::task::spawn_blocking(move || {
            embedding::with_env(|env| {
                let name = env.new_string(operation)?;
                let bytes = env.byte_array_from_slice(&data)?;
                let reply = env
                    .call_method(
                        host.as_obj(),
                        "exchange",
                        "(Ljava/lang/String;[BI)[B",
                        &[
                            JValue::Object(&name),
                            JValue::Object(&bytes),
                            JValue::Int(timeout.min(i32::MAX as u32) as i32),
                        ],
                    )?
                    .l()?;
                if reply.is_null() {
                    return Ok(Err(FfiError::NotConnected));
                }
                let answer = env.convert_byte_array(JByteArray::from(reply))?;
                Ok(decode_reply(answer))
            })
            .map_err(|_| FfiError::NotConnected)?
        })
        .await
        .map_err(|_| FfiError::Cancelled)?
    }

    fn credential(
        &self,
        operation: &str,
        key: &str,
        value: &str,
    ) -> Result<Option<Secret>, CredentialError> {
        embedding::with_env(|env| {
            let operation = env.new_string(operation)?;
            let key = env.new_string(key)?;
            let value = env.new_string(value)?;
            let result = env
                .call_method(
                    self.0.as_obj(),
                    "credential",
                    "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
                    &[
                        JValue::Object(&operation),
                        JValue::Object(&key),
                        JValue::Object(&value),
                    ],
                )?
                .l()?;
            if result.is_null() {
                return Ok(None);
            }
            Ok(Some(Secret::new(
                env.get_string(&JString::from(result))?.into(),
            )))
        })
        .map_err(|_| CredentialError::Unavailable)
    }
}

impl ForeignKeystore for Host {
    fn read(&self, key: &str) -> Result<Option<Secret>, CredentialError> {
        self.credential("read", key, "")
    }
    fn write(&self, key: &str, value: &str) -> Result<(), CredentialError> {
        self.credential("write", key, value).map(drop)
    }
    fn delete(&self, key: &str) -> Result<(), CredentialError> {
        self.credential("delete", key, "").map(drop)
    }
}

#[async_trait::async_trait]
impl ForeignMessageTransport for Host {
    async fn send(&self, req: Vec<u8>, timeout_ms: u32) -> Result<Vec<u8>, FfiError> {
        self.exchange("request", req, timeout_ms).await
    }
}

#[async_trait::async_trait]
impl ForeignTunnelController for Host {
    async fn activate(&self, _: u32) -> Result<(), FfiError> {
        Ok(())
    }
    async fn start(&self, timeout_ms: u32, options: PlatformTunnelOptions) -> Result<(), FfiError> {
        self.exchange("prepare", encode_options(options), timeout_ms)
            .await
            .map(drop)
    }
    async fn stop(&self, timeout_ms: u32) -> Result<(), FfiError> {
        self.exchange("stop", vec![], timeout_ms).await.map(drop)
    }
    async fn status(&self) -> Result<TunnelStatus, FfiError> {
        match self.exchange("attached", vec![], 5000).await {
            Ok(_) => Ok(TunnelStatus::Connected),
            Err(FfiError::NotConnected) => Ok(TunnelStatus::Disconnected),
            Err(error) => Err(error),
        }
    }
    async fn deactivate(&self, timeout_ms: u32) -> Result<(), FfiError> {
        self.stop(timeout_ms).await
    }
}

fn start(host: GlobalRef, directory: String, languages: &str) -> Result<(), String> {
    let host = Arc::new(Host(host));
    let bridge = ffi::PlatformBridge {
        tunnel: Some(host.clone()),
        transport: Some(host.clone()),
        credentials: None,
        icloud: None,
        oauth: None,
        ui_languages: languages.split(',').map(String::from).collect(),
    };
    let application = app::App::open(app::AppConfig {
        data_dir: directory.into(),
        platform: app::ClientPlatform::Android,
        backend: bridge.backend().map_err(|error| error.to_string())?,
        credentials: Arc::new(AndroidCredentials(host)),
        login_item: platform::autostart::system().into(),
        icloud: None,
        oauth: None,
        ui_languages: bridge.ui_languages,
        launched_at_login: false,
        elevated_helper: None,
    })
    .map_err(|error| error.to_string())?;
    let (runtime, library) = application.binding_handles();
    let deps = library.dependencies();
    nsh_bindings::install_services(nsh_bindings::Services {
        runtime,
        backend: deps.backend.clone(),
        settings: deps.settings.clone(),
        db: deps.db.clone(),
        provider: deps.provider_api.clone(),
        library,
    })?;
    nsh_bindings::install_versions(nsh_bindings::Versions {
        app: product::version().into(),
        core: option_env!("CORE_VERSION").unwrap_or("unknown").into(),
        service: product::version().into(),
    })?;
    app::App::install_global(application);
    embedding::set_ui_sets(vec![nsh_base::registry(), nsh_bindings::registry()]);
    Ok(())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_org_mseek_app_Business_start(
    mut env: JNIEnv,
    host: JObject,
    directory: JString,
    languages: JString,
) {
    static START: OnceLock<Result<(), String>> = OnceLock::new();
    let result = START.get_or_init(|| {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let host = env
                .new_global_ref(host)
                .map_err(|error| error.to_string())?;
            let directory = env
                .get_string(&directory)
                .map_err(|error| error.to_string())?
                .into();
            let languages: String = env
                .get_string(&languages)
                .map_err(|error| error.to_string())?
                .into();
            start(host, directory, &languages)
        }))
        .unwrap_or_else(|_| Err("Business initialization failed".into()))
    });
    if let Err(message) = result {
        let _ = env.throw_new("java/lang/IllegalStateException", message);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_org_mseek_app_Business_setForeground(
    _: JNIEnv,
    _: JObject,
    visible: bool,
) {
    if let Some(application) = app::App::try_global() {
        application.set_foreground(visible);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_org_mseek_app_Business_setConnected(
    mut env: JNIEnv,
    _: JObject,
    connect: bool,
) {
    let Some(application) = app::App::try_global() else {
        return;
    };
    let (runtime, _) = application.binding_handles();
    let result = runtime.block_on(async {
        if connect {
            application.tunnel.connect().await
        } else {
            application.tunnel.disconnect().await
        }
    });
    if let Err(error) = result {
        let _ = env.throw_new("java/lang/IllegalStateException", error.to_string());
    }
}
