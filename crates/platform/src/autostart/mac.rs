use super::*;

trait Service: Send + Sync {
    fn state(&self) -> isize;
    fn register(&self, on: bool) -> Result<(), PlatformError>;
    fn open(&self);
}

struct MainApp<T>(T);
impl<T: Service> LoginItem for MainApp<T> {
    fn available(&self) -> bool {
        true
    }
    fn status(&self) -> Result<LoginItemStatus, PlatformError> {
        let state = self.0.state();
        Ok(LoginItemStatus {
            enabled: matches!(state, 1 | 2),
            needs_approval: state == 2,
        })
    }
    fn set_enabled(&self, on: bool) -> Result<LoginItemStatus, PlatformError> {
        if on || self.status()?.enabled {
            self.0.register(on)?;
        }
        self.status()
    }
    fn open_settings(&self) {
        self.0.open();
    }
}

#[cfg(target_os = "macos")]
pub(super) fn installed(exe: &Path) -> Option<impl LoginItem + use<>> {
    let macos = exe.parent()?;
    let contents = macos.parent()?;
    (macos.ends_with("MacOS")
        && contents.ends_with("Contents")
        && contents.parent()?.extension()? == "app"
        && native::Manager::available())
    .then_some(MainApp(native::Manager))
}

#[cfg(target_os = "macos")]
mod native {
    use super::*;
    use std::ffi::{CStr, c_char, c_void};
    type Object = *mut c_void;
    #[link(name = "ServiceManagement", kind = "framework")]
    #[link(name = "objc")]
    unsafe extern "C" {
        fn objc_getClass(name: *const c_char) -> Object;
        fn sel_registerName(name: *const c_char) -> Object;
        fn objc_msgSend();
        fn objc_autoreleasePoolPush() -> Object;
        fn objc_autoreleasePoolPop(pool: Object);
    }
    fn selector(name: &CStr) -> Object {
        unsafe { sel_registerName(name.as_ptr()) }
    }
    fn class() -> Object {
        unsafe { objc_getClass(c"SMAppService".as_ptr()) }
    }
    pub(super) struct Manager;
    impl Manager {
        pub(super) fn available() -> bool {
            !class().is_null()
        }
        fn with_service<Output>(call: impl FnOnce(Object) -> Output) -> Output {
            unsafe {
                let pool = objc_autoreleasePoolPush();
                let send: unsafe extern "C" fn(Object, Object) -> Object =
                    std::mem::transmute(objc_msgSend as *const ());
                let result = call(send(class(), selector(c"mainAppService")));
                objc_autoreleasePoolPop(pool);
                result
            }
        }
    }
    impl Service for Manager {
        fn state(&self) -> isize {
            Self::with_service(|service| unsafe {
                let send: unsafe extern "C" fn(Object, Object) -> isize =
                    std::mem::transmute(objc_msgSend as *const ());
                send(service, selector(c"status"))
            })
        }
        fn register(&self, on: bool) -> Result<(), PlatformError> {
            Self::with_service(|service| unsafe {
                let method = if on {
                    c"registerAndReturnError:"
                } else {
                    c"unregisterAndReturnError:"
                };
                let send: unsafe extern "C" fn(Object, Object, *mut Object) -> i8 =
                    std::mem::transmute(objc_msgSend as *const ());
                if send(service, selector(method), std::ptr::null_mut()) == 0 {
                    Err(PlatformError::Failed("SMAppService failed".into()))
                } else {
                    Ok(())
                }
            })
        }
        fn open(&self) {
            unsafe {
                let send: unsafe extern "C" fn(Object, Object) =
                    std::mem::transmute(objc_msgSend as *const ());
                send(class(), selector(c"openSystemSettingsLoginItems"));
            }
        }
    }
}

#[test]
fn main_app_login_item() {
    use std::sync::atomic::{AtomicIsize, Ordering};
    struct Fake(AtomicIsize, isize);
    impl Service for Fake {
        fn state(&self) -> isize {
            self.0.load(Ordering::Relaxed)
        }
        fn register(&self, on: bool) -> Result<(), PlatformError> {
            self.0.store(if on { self.1 } else { 0 }, Ordering::Relaxed);
            Ok(())
        }
        fn open(&self) {}
    }
    for state in [1, 2] {
        let item = MainApp(Fake(3.into(), state));
        assert!(!item.status().unwrap().enabled);
        let result = item.set_enabled(true).unwrap();
        assert!(result.enabled);
        assert_eq!(result.needs_approval, state == 2);
        assert!(!item.set_enabled(false).unwrap().enabled);
    }
}
