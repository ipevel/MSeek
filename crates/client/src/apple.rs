use super::*;
use crate::extension::abi::*;
use std::{
    ffi::{CStr, CString, c_char, c_void},
    os::unix::ffi::OsStrExt,
    path::Path,
    ptr::null_mut,
};

type ErrorOut = *mut *mut c_char;
type BufferOut = *mut *mut u8;
type Action = unsafe extern "C" fn(f64, ErrorOut) -> i32;
type Free = unsafe extern "C" fn(*mut c_void);
type ResultOf<T> = Result<T, TransportError>;

unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    fn dlclose(handle: *mut c_void) -> i32;
    fn uuid_generate_random(bytes: *mut u8);
}
struct Library(*mut c_void);
unsafe impl Send for Library {}
unsafe impl Sync for Library {}
impl Drop for Library {
    fn drop(&mut self) {
        unsafe {
            dlclose(self.0);
        }
    }
}
impl Library {
    fn symbol(&self, name: &CStr) -> ResultOf<*mut c_void> {
        let address = unsafe { dlsym(self.0, name.as_ptr()) };
        if address.is_null() {
            Err(invalid("missing manager symbol"))
        } else {
            Ok(address)
        }
    }
}
macro_rules! bindings {
    ($($name:ident: $ty:ty),+ $(,)?) => {
        struct Bindings { $($name: $ty,)+ _library: Library }
        impl Bindings {
            fn load(library: Library) -> ResultOf<Self> {
                Ok(Self {
                    $($name: {
                        let bytes = concat!("mseek_manager_", stringify!($name), "\0").as_bytes();
                        let name = CStr::from_bytes_with_nul(bytes).map_err(|_| invalid("invalid symbol"))?;
                        let address = library.symbol(name)?;
                        unsafe { std::mem::transmute::<*mut c_void, $ty>(address) }
                    },)+
                    _library: library,
                })
            }
        }
    }
}
bindings! {
    activate:Action,deactivate:Action,stop:Action,
    start:unsafe extern "C" fn(f64,bool,ErrorOut)->i32,
    status:unsafe extern "C" fn(*mut i32,ErrorOut)->i32,
    send:unsafe extern "C" fn(*const u8,usize,f64,BufferOut,*mut usize,ErrorOut)->i32,
    icloud_status:unsafe extern "C" fn(f64,*mut i32,ErrorOut)->i32,
    icloud_save:unsafe extern "C" fn(*const c_char,*const c_char,*const u8,usize,f64,ErrorOut)->i32,
    icloud_list:unsafe extern "C" fn(f64,ErrorOut,ErrorOut)->i32,
    icloud_download:unsafe extern "C" fn(*const c_char,f64,BufferOut,*mut usize,ErrorOut)->i32,
    icloud_delete:unsafe extern "C" fn(*const c_char,f64,ErrorOut)->i32,
    free:Free,
}
fn invalid(message: &str) -> TransportError {
    TransportError::Failed(KernelError {
        code: ErrorCode::OperationFailed,
        message: message.into(),
        retryable: false,
    })
}
fn name(id: &str) -> ResultOf<CString> {
    if id.is_empty() || id.len() > 255 || !id.is_ascii() {
        return Err(invalid("invalid snapshot id"));
    }
    CString::new(id).map_err(|_| invalid("invalid snapshot id"))
}
struct Output<T> {
    ptr: *mut T,
    free: Free,
}
impl<T> Drop for Output<T> {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe { (self.free)(self.ptr.cast()) }
        }
    }
}
impl Output<c_char> {
    fn text(&self) -> ResultOf<&str> {
        if self.ptr.is_null() {
            return Err(invalid("missing manager string"));
        }
        unsafe { CStr::from_ptr(self.ptr) }
            .to_str()
            .map_err(|_| invalid("invalid manager string"))
    }
}
impl Bindings {
    fn output<T>(&self) -> Output<T> {
        Output {
            ptr: null_mut(),
            free: self.free,
        }
    }
    fn check(&self, default: ErrorCode, call: impl FnOnce(ErrorOut) -> i32) -> ResultOf<()> {
        let mut error = self.output();
        let result = call(&mut error.ptr);
        let (code, retryable) = match result {
            MANAGER_OK => return Ok(()),
            MANAGER_NOT_CONFIGURED => return Err(TransportError::NotConfigured),
            MANAGER_NOT_CONNECTED => return Err(TransportError::NotConnected),
            MANAGER_TIMED_OUT => return Err(TransportError::Timeout),
            MANAGER_CANCELLED => return Err(TransportError::Cancelled),
            MANAGER_NEEDS_APPROVAL => (ErrorCode::ExtensionNeedsApproval, true),
            MANAGER_NEEDS_REBOOT => (ErrorCode::ExtensionNeedsReboot, false),
            MANAGER_BUSY => (ErrorCode::ExtensionBusy, true),
            MANAGER_NOT_SIGNED_IN => (ErrorCode::Other("not_signed_in".into()), false),
            MANAGER_NOT_FOUND => (ErrorCode::Other("backup_missing".into()), false),
            MANAGER_QUOTA_EXCEEDED => (ErrorCode::Other("cloud_full".into()), false),
            MANAGER_UNREACHABLE => (ErrorCode::Other("cloud_unreachable".into()), true),
            MANAGER_FAILED => (default, true),
            _ => (default, true),
        };
        Err(TransportError::Failed(KernelError {
            code,
            retryable,
            message: error.text().unwrap_or("manager operation failed").into(),
        }))
    }
    fn bytes(
        &self,
        default: ErrorCode,
        call: impl FnOnce(BufferOut, *mut usize, ErrorOut) -> i32,
    ) -> ResultOf<Vec<u8>> {
        let mut buffer = self.output();
        let mut len = 0;
        self.check(default, |error| call(&mut buffer.ptr, &mut len, error))?;
        if len == 0 {
            return Ok(Vec::new());
        }
        if buffer.ptr.is_null() || len > isize::MAX as usize {
            return Err(invalid("invalid manager buffer"));
        }
        Ok(unsafe { std::slice::from_raw_parts(buffer.ptr, len) }.to_vec())
    }
}

pub struct ManagerLibrary {
    bindings: Arc<Bindings>,
}
impl ManagerLibrary {
    pub fn load(path: &Path) -> ResultOf<Self> {
        let path = CString::new(path.as_os_str().as_bytes())
            .map_err(|_| invalid("invalid manager path"))?;
        const RTLD_NOW_LOCAL: i32 = 2 | 4;
        let handle = unsafe { dlopen(path.as_ptr(), RTLD_NOW_LOCAL) };
        if handle.is_null() {
            return Err(invalid("could not load manager library"));
        }
        Ok(Self {
            bindings: Arc::new(Bindings::load(Library(handle))?),
        })
    }
    async fn run<T: Send + 'static>(
        &self,
        call: impl FnOnce(&Bindings) -> ResultOf<T> + Send + 'static,
    ) -> ResultOf<T> {
        let bindings = self.bindings.clone();
        tokio::task::spawn_blocking(move || call(&bindings))
            .await
            .map_err(|_| invalid("manager worker failed"))?
    }
    async fn action(&self, action: Action, limit: Duration) -> ResultOf<()> {
        self.run(move |api| {
            api.check(ErrorCode::TunnelFailed, |error| unsafe {
                action(limit.as_secs_f64(), error)
            })
        })
        .await
    }
    pub async fn icloud_status(&self) -> ResultOf<Option<String>> {
        self.run(|api| {
            let mut status = 0;
            api.check(ErrorCode::OperationFailed, |error| unsafe {
                (api.icloud_status)(15., &mut status, error)
            })?;
            match status {
                ICLOUD_AVAILABLE => Ok(Some("iCloud".into())),
                ICLOUD_UNSUPPORTED
                | ICLOUD_NO_ACCOUNT
                | ICLOUD_RESTRICTED
                | ICLOUD_TEMPORARILY_UNAVAILABLE
                | ICLOUD_COULD_NOT_DETERMINE => Ok(None),
                _ => Err(invalid("unknown cloud status")),
            }
        })
        .await
    }
    pub async fn icloud_save(&self, data: Vec<u8>) -> ResultOf<String> {
        let info = format!(r#"{{"size":{}}}"#, data.len());
        self.icloud_save_with_info(data, info).await
    }
    pub async fn icloud_save_with_info(&self, data: Vec<u8>, info: String) -> ResultOf<String> {
        self.run(move |api| {
            let mut uuid = [0; 16];
            unsafe { uuid_generate_random(uuid.as_mut_ptr()) };
            let id = format!("mseek-backup-{:032x}", u128::from_be_bytes(uuid));
            let record = name(&id)?;
            let info = CString::new(info).map_err(|_| invalid("invalid snapshot metadata"))?;
            api.check(ErrorCode::OperationFailed, |error| unsafe {
                (api.icloud_save)(
                    record.as_ptr(),
                    info.as_ptr(),
                    data.as_ptr(),
                    data.len(),
                    120.,
                    error,
                )
            })?;
            Ok(id)
        })
        .await
    }
    pub async fn icloud_list(&self) -> ResultOf<Vec<String>> {
        Ok(self
            .icloud_records()
            .await?
            .into_iter()
            .map(|(id, _)| id)
            .collect())
    }
    pub async fn icloud_records(&self) -> ResultOf<Vec<(String, String)>> {
        self.run(|api| {
            let mut list = api.output();
            api.check(ErrorCode::OperationFailed, |error| unsafe {
                (api.icloud_list)(120., &mut list.ptr, error)
            })?;
            snapshot_ids(list.text()?).ok_or_else(|| invalid("invalid snapshot list"))
        })
        .await
    }
    pub async fn icloud_download(&self, id: &str) -> ResultOf<Vec<u8>> {
        let record = name(id)?;
        self.run(move |api| {
            api.bytes(ErrorCode::OperationFailed, |out, len, error| unsafe {
                (api.icloud_download)(record.as_ptr(), 120., out, len, error)
            })
        })
        .await
    }
    pub async fn icloud_delete(&self, id: &str) -> ResultOf<()> {
        let record = name(id)?;
        self.run(move |api| {
            api.check(ErrorCode::OperationFailed, |error| unsafe {
                (api.icloud_delete)(record.as_ptr(), 120., error)
            })
        })
        .await
    }
}

fn snapshot_ids(mut input: &str) -> Option<Vec<(String, String)>> {
    fn token(input: &mut &str, expected: char) -> Option<()> {
        *input = input.trim_start().strip_prefix(expected)?;
        Some(())
    }
    fn string(input: &mut &str) -> Option<String> {
        token(input, '"')?;
        let mut chars = input.chars();
        let mut value = String::new();
        loop {
            match chars.next()? {
                '"' => {
                    *input = chars.as_str();
                    return Some(value);
                }
                '\\' => value.push(match chars.next()? {
                    escape @ ('"' | '\\' | '/') => escape,
                    'b' => '\x08',
                    'f' => '\x0c',
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    'u' => {
                        let mut number = 0;
                        for _ in 0..4 {
                            number = number * 16 + chars.next()?.to_digit(16)?;
                        }
                        char::from_u32(number).unwrap_or(char::REPLACEMENT_CHARACTER)
                    }
                    _ => return None,
                }),
                '\0'..='\x1f' => return None,
                other => value.push(other),
            }
        }
    }
    token(&mut input, '[')?;
    let mut ids = Vec::new();
    if token(&mut input, ']').is_none() {
        loop {
            token(&mut input, '{')?;
            let mut id = None;
            let mut info = String::new();
            loop {
                let key = string(&mut input)?;
                token(&mut input, ':')?;
                let value = string(&mut input)?;
                if key == "name" {
                    name(&value).ok()?;
                    id = Some(value);
                } else if key == "info" {
                    info = value;
                }
                if token(&mut input, '}').is_some() {
                    break;
                }
                token(&mut input, ',')?;
            }
            ids.push((id?, info));
            if token(&mut input, ']').is_some() {
                break;
            }
            token(&mut input, ',')?;
        }
    }
    input.trim().is_empty().then_some(ids)
}

#[async_trait::async_trait]
impl MessageTransport for ManagerLibrary {
    async fn send(&self, request: Vec<u8>, timeout: Duration) -> ResultOf<Vec<u8>> {
        self.run(move |api| {
            api.bytes(ErrorCode::ConnectionClosed, |out, len, error| unsafe {
                (api.send)(
                    request.as_ptr(),
                    request.len(),
                    timeout.as_secs_f64(),
                    out,
                    len,
                    error,
                )
            })
        })
        .await
    }
}
#[async_trait::async_trait]
impl TunnelController for ManagerLibrary {
    async fn activate(&self, limit: Duration) -> ResultOf<()> {
        self.action(self.bindings.activate, limit).await
    }
    async fn start(&self, limit: Duration, options: &PlatformTunnelOptions) -> ResultOf<()> {
        let all = options.include_all_networks;
        self.run(move |api| {
            api.check(ErrorCode::TunnelFailed, |error| unsafe {
                (api.start)(limit.as_secs_f64(), all, error)
            })
        })
        .await
    }
    async fn stop(&self, limit: Duration) -> ResultOf<()> {
        self.action(self.bindings.stop, limit).await
    }
    async fn status(&self) -> ResultOf<TunnelStatus> {
        self.run(|api| {
            let mut status = 0;
            api.check(ErrorCode::TunnelFailed, |error| unsafe {
                (api.status)(&mut status, error)
            })?;
            Ok(match status {
                TUNNEL_NOT_CONFIGURED => TunnelStatus::NotConfigured,
                TUNNEL_INVALID => TunnelStatus::Invalid,
                TUNNEL_DISCONNECTED => TunnelStatus::Disconnected,
                TUNNEL_CONNECTING => TunnelStatus::Connecting,
                TUNNEL_CONNECTED => TunnelStatus::Connected,
                TUNNEL_REASSERTING => TunnelStatus::Reasserting,
                TUNNEL_DISCONNECTING => TunnelStatus::Disconnecting,
                _ => return Err(invalid("unknown tunnel status")),
            })
        })
        .await
    }
    async fn deactivate(&self, limit: Duration) -> ResultOf<()> {
        self.action(self.bindings.deactivate, limit).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf, process::Command};
    const STUB: &str = r#"
#include <pthread.h>
static pthread_t worker;
static int reused=1;
int fake_reused(void){ return reused; }
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "MSeekManager.h"

static int outstanding;
static MSeekManagerResult next_result;
static double last_timeout;
static int last_include_all_networks = -1;

static void *allocate(size_t size) {
  outstanding++;
  return malloc(size ? size : 1);
}

static MSeekManagerResult finish(char **error) {
  MSeekManagerResult result = next_result;
  next_result = MSEEK_MANAGER_OK;
  *error = NULL;
  if (result != MSEEK_MANAGER_OK) {
    *error = allocate(32);
    snprintf(*error, 32, "fake failure %d", (int)result);
  }
  return result;
}

void fake_fail_next(MSeekManagerResult result) { next_result = result; }
int fake_outstanding(void) { return outstanding; }
double fake_last_timeout(void) { return last_timeout; }
int fake_last_include_all_networks(void) { return last_include_all_networks; }

MSeekManagerResult mseek_manager_activate(double timeout_seconds, char **error) {
  last_timeout = timeout_seconds;
  return finish(error);
}

MSeekManagerResult mseek_manager_deactivate(double timeout_seconds, char **error) {
  last_timeout = timeout_seconds;
  return finish(error);
}

MSeekManagerResult mseek_manager_configure(bool include_all_networks, char **error) {
  last_include_all_networks = include_all_networks;
  return finish(error);
}

MSeekManagerResult mseek_manager_start(double timeout_seconds, bool include_all_networks,
                                           char **error) {
  last_timeout = timeout_seconds;
  last_include_all_networks = include_all_networks;
  return finish(error);
}

MSeekManagerResult mseek_manager_stop(double timeout_seconds, char **error) {
  last_timeout = timeout_seconds;
  return finish(error);
}

MSeekManagerResult mseek_manager_status(MSeekTunnelStatus *status, char **error) {
  *status = MSEEK_TUNNEL_REASSERTING;
  return finish(error);
}

MSeekManagerResult mseek_manager_send(const uint8_t *request, size_t request_length,
                                          double timeout_seconds, uint8_t **response,
                                          size_t *response_length, char **error) {
  last_timeout = timeout_seconds;
  *response = NULL;
  if (pthread_main_np() || (worker && !pthread_equal(worker,pthread_self()))) reused=0;
  worker=pthread_self();
  *response_length = 0;
  MSeekManagerResult result = finish(error);
  if (result != MSEEK_MANAGER_OK) return result;
  uint8_t *reply = allocate(request_length);
  for (size_t i = 0; i < request_length; i++) reply[request_length - 1 - i] = request[i];
  *response = reply;
  *response_length = request_length;
  return result;
}

MSeekManagerResult mseek_manager_icloud_status(double timeout_seconds,
                                                   MSeekICloudStatus *status, char **error) {
  last_timeout = timeout_seconds;
  *status = MSEEK_ICLOUD_NO_ACCOUNT;
  return finish(error);
}

static char saved_name[256];
static char saved_info[256];
static uint8_t saved[256];
static size_t saved_length;

const char *fake_saved_info(void) { return saved_info; }

MSeekManagerResult mseek_manager_icloud_save(const char *name, const char *info,
                                                 const uint8_t *snapshot, size_t snapshot_length,
                                                 double timeout_seconds, char **error) {
  last_timeout = timeout_seconds;
  snprintf(saved_name, sizeof saved_name, "%s", name);
  snprintf(saved_info, sizeof saved_info, "%s", info);
  saved_length = snapshot_length < sizeof saved ? snapshot_length : sizeof saved;
  memcpy(saved, snapshot, saved_length);
  return finish(error);
}

MSeekManagerResult mseek_manager_icloud_list(double timeout_seconds, char **list,
                                                 char **error) {
  last_timeout = timeout_seconds;
  *list = NULL;
  MSeekManagerResult result = finish(error);
  if (result != MSEEK_MANAGER_OK) return result;
  *list = allocate(512);
  snprintf(*list, 512, "[{\"name\":\"%s\",\"info\":\"%zu bytes\"}]", saved_name,
           saved_length);
  return result;
}

MSeekManagerResult mseek_manager_icloud_download(const char *name, double timeout_seconds,
                                                     uint8_t **snapshot, size_t *snapshot_length,
                                                     char **error) {
  last_timeout = timeout_seconds;
  *snapshot = NULL;
  *snapshot_length = 0;
  if (saved_name[0] == 0 || strcmp(name, saved_name) != 0) next_result = MSEEK_MANAGER_NOT_FOUND;
  MSeekManagerResult result = finish(error);
  if (result != MSEEK_MANAGER_OK) return result;
  *snapshot = allocate(saved_length);
  memcpy(*snapshot, saved, saved_length);
  *snapshot_length = saved_length;
  return result;
}

MSeekManagerResult mseek_manager_icloud_delete(const char *name, double timeout_seconds,
                                                   char **error) {
  last_timeout = timeout_seconds;
  if (strcmp(name, saved_name) == 0) saved_name[0] = 0;
  return finish(error);
}

void mseek_manager_free(void *pointer) {
  if (pointer == NULL) return;
  outstanding--;
  free(pointer);
}
"#;
    struct Bundle(PathBuf);
    impl Drop for Bundle {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    impl Bundle {
        fn new() -> Self {
            let mut uuid = [0; 16];
            unsafe { uuid_generate_random(uuid.as_mut_ptr()) };
            let root =
                std::env::temp_dir().join(format!("manager-{:032x}", u128::from_be_bytes(uuid)));
            fs::create_dir(&root).unwrap();
            Self(root)
        }
        fn path(&self) -> PathBuf {
            self.0
                .join("MSeek.app/Contents/Frameworks/MSeekManager.dylib")
        }
        fn build(&self) -> ManagerLibrary {
            let source = self.0.join("fake.c");
            fs::write(&source, STUB).unwrap();
            let path = self.path();
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            assert!(
                Command::new("xcrun")
                    .args([
                        "clang",
                        "-dynamiclib",
                        "-I",
                        concat!(env!("CARGO_MANIFEST_DIR"), "/../../apple/Manager")
                    ])
                    .arg(source)
                    .arg("-o")
                    .arg(&path)
                    .status()
                    .unwrap()
                    .success()
            );
            ManagerLibrary::load(&path).unwrap()
        }
    }
    impl ManagerLibrary {
        fn stub(&self, symbol: &CStr) -> *mut c_void {
            self.bindings._library.symbol(symbol).unwrap()
        }
        fn fail_next(&self, code: i32) {
            unsafe {
                std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32)>(
                    self.stub(c"fake_fail_next"),
                )(code)
            }
        }
        fn integer(&self, symbol: &CStr) -> i32 {
            unsafe {
                std::mem::transmute::<*mut c_void, unsafe extern "C" fn() -> i32>(self.stub(symbol))(
                )
            }
        }
        fn last_timeout(&self) -> f64 {
            unsafe {
                std::mem::transmute::<*mut c_void, unsafe extern "C" fn() -> f64>(
                    self.stub(c"fake_last_timeout"),
                )()
            }
        }
    }
    #[test]
    fn provider_messages_reuse_the_worker_threads() {
        let bundle = Bundle::new();
        let manager = bundle.build();
        tokio::runtime::Builder::new_current_thread()
            .max_blocking_threads(1)
            .build()
            .unwrap()
            .block_on(async {
                for _ in 0..20 {
                    assert_eq!(
                        manager
                            .send(vec![1, 2], Duration::from_secs(1))
                            .await
                            .unwrap(),
                        [2, 1]
                    );
                }
                assert_eq!(manager.integer(c"fake_reused"), 1);
            });
    }
    #[tokio::test]
    async fn manager_library_calls_and_releases_every_buffer() {
        let bundle = Bundle::new();
        let manager = bundle.build();
        let limit = Duration::from_secs(30);
        assert_eq!(
            manager
                .send(vec![0, 1, 255, 0], Duration::from_millis(2500))
                .await
                .unwrap(),
            [0, 255, 1, 0]
        );
        assert_eq!(manager.last_timeout(), 2.5);
        assert!(manager.send(vec![], limit).await.unwrap().is_empty());
        assert_eq!(manager.status().await.unwrap(), TunnelStatus::Reasserting);
        manager.activate(limit).await.unwrap();
        manager.deactivate(Duration::from_secs(60)).await.unwrap();
        assert_eq!(manager.last_timeout(), 60.);
        let mut options = PlatformTunnelOptions {
            include_all_networks: false,
            per_app: None,
        };
        for all in [false, true] {
            options.include_all_networks = all;
            manager.start(limit, &options).await.unwrap();
            assert_eq!(
                manager.integer(c"fake_last_include_all_networks"),
                i32::from(all)
            );
            assert_eq!(manager.last_timeout(), 30.);
        }
        manager.stop(Duration::from_secs(15)).await.unwrap();
        assert_eq!(manager.last_timeout(), 15.);
        for (result, code) in [
            (MANAGER_NOT_CONNECTED, "not_connected"),
            (MANAGER_NOT_CONFIGURED, "not_configured"),
            (MANAGER_TIMED_OUT, "timeout"),
            (MANAGER_CANCELLED, "cancelled"),
            (MANAGER_BUSY, "extension_busy"),
            (MANAGER_NEEDS_APPROVAL, "extension_needs_approval"),
            (MANAGER_NEEDS_REBOOT, "extension_needs_reboot"),
            (MANAGER_FAILED, "tunnel_failed"),
        ] {
            manager.fail_next(result);
            assert_eq!(
                manager.start(limit, &options).await.unwrap_err().code(),
                code
            );
            manager.fail_next(result);
            assert_eq!(
                manager.send(vec![1], limit).await.unwrap_err().code(),
                if result == MANAGER_FAILED {
                    "connection_closed"
                } else {
                    code
                }
            );
        }
        assert_eq!(manager.integer(c"fake_outstanding"), 0);
    }
    #[tokio::test]
    async fn manager_library_calls_icloud_and_releases_every_buffer() {
        let bundle = Bundle::new();
        let manager = bundle.build();
        assert_eq!(manager.icloud_status().await.unwrap(), None);
        assert_eq!(manager.last_timeout(), 15.);
        let data = b"\0snap\xff".to_vec();
        let id = manager.icloud_save(data.clone()).await.unwrap();
        assert_eq!(manager.last_timeout(), 120.);
        assert_eq!(
            manager.icloud_list().await.unwrap(),
            std::slice::from_ref(&id)
        );
        assert_eq!(manager.icloud_download(&id).await.unwrap(), data);
        manager.icloud_delete(&id).await.unwrap();
        for missing in [&id, "missing"] {
            assert_eq!(
                manager.icloud_download(missing).await.unwrap_err().code(),
                "backup_missing"
            );
        }
        manager.fail_next(MANAGER_UNREACHABLE);
        assert_eq!(
            manager.icloud_list().await.unwrap_err().code(),
            "cloud_unreachable"
        );
        manager.fail_next(MANAGER_UNREACHABLE);
        assert_eq!(
            manager.icloud_save(vec![]).await.unwrap_err().code(),
            "cloud_unreachable"
        );
        assert_eq!(manager.integer(c"fake_outstanding"), 0);
    }
    #[tokio::test]
    async fn bundled_provider_needs_the_manager_in_the_bundle() {
        let bundle = Bundle::new();
        assert!(ManagerLibrary::load(&bundle.path()).is_err());
        assert_eq!(bundle.build().icloud_status().await.unwrap(), None);
    }
    #[tokio::test]
    async fn bundled_host_needs_the_manager_in_the_bundle() {
        let bundle = Bundle::new();
        assert!(ManagerLibrary::load(&bundle.path()).is_err());
        let manager = Arc::new(bundle.build());
        manager.fail_next(MANAGER_NOT_CONNECTED);
        let host = ExtensionBackend::new(manager.clone(), manager);
        assert_eq!(host.get_info().await.unwrap().state, RunState::Starting);
    }
}
