use super::*;
use libloading::Library;
use std::{
    ffi::{CStr, CString, c_char, c_void},
    ptr::{null, null_mut},
    sync::OnceLock,
};

type Object = *mut c_void;
type Text = *const c_char;
type Schema = unsafe extern "C" fn(Text, i32, ...) -> Object;
type Release = unsafe extern "C" fn(Object);
type Lookup = unsafe extern "C" fn(Object, Object, *mut Object, ...) -> *mut c_char;
type Store = unsafe extern "C" fn(Object, Text, Text, Text, Object, *mut Object, ...) -> i32;
type Clear = unsafe extern "C" fn(Object, Object, *mut Object, ...) -> i32;
static LIBRARY: OnceLock<Option<Library>> = OnceLock::new();

pub(super) fn access(key: &str, operation: Operation<'_>) -> Reply {
    secret_service(crate::session_bus_address(), || {
        access_service(key, operation)
    })
}

fn access_service(key: &str, operation: Operation<'_>) -> Reply {
    let library = LIBRARY
        .get_or_init(|| unsafe { Library::new("libsecret-1.so.0").ok() })
        .as_ref()
        .ok_or(Unavailable)?;
    let account = CString::new(key).map_err(|_| Unavailable)?;
    let name = CString::new(product::BUNDLE_ID).map_err(|_| Unavailable)?;
    let label = CString::new(product::DISPLAY_NAME).map_err(|_| Unavailable)?;
    let value = match operation {
        Operation::Write(text) => Some(CString::new(text).map_err(|_| Unavailable)?),
        _ => None,
    };
    let attribute = c"account".as_ptr();
    let end = null::<c_char>();
    let mut error = null_mut();
    unsafe {
        let create = library
            .get::<Schema>(b"secret_schema_new")
            .map_err(|_| Unavailable)?;
        let release = library
            .get::<Release>(b"secret_schema_unref")
            .map_err(|_| Unavailable)?;
        let lookup = library
            .get::<Lookup>(b"secret_password_lookup_sync")
            .map_err(|_| Unavailable)?;
        let store = library
            .get::<Store>(b"secret_password_store_sync")
            .map_err(|_| Unavailable)?;
        let clear = library
            .get::<Clear>(b"secret_password_clear_sync")
            .map_err(|_| Unavailable)?;
        let free = library
            .get::<unsafe extern "C" fn(*mut c_char)>(b"secret_password_free")
            .map_err(|_| Unavailable)?;
        let free_error = library
            .get::<Release>(b"g_error_free")
            .map_err(|_| Unavailable)?;
        let schema = create(name.as_ptr(), 0, attribute, 0i32, end);
        if schema.is_null() {
            return Err(Unavailable);
        }
        let result = match operation {
            Operation::Read => {
                let password = lookup(
                    schema,
                    null_mut(),
                    &mut error,
                    attribute,
                    account.as_ptr(),
                    end,
                );
                if password.is_null() {
                    Ok(None)
                } else {
                    let secret = CStr::from_ptr(password)
                        .to_str()
                        .map(|text| Some(Secret::new(text.into())))
                        .map_err(|_| Failed("invalid credential encoding".into()));
                    free(password);
                    secret
                }
            }
            Operation::Write(_) => (store(
                schema,
                end,
                label.as_ptr(),
                value.as_ref().unwrap().as_ptr(),
                null_mut(),
                &mut error,
                attribute,
                account.as_ptr(),
                end,
            ) != 0)
                .then_some(None)
                .ok_or(Unavailable),
            Operation::Delete => {
                clear(
                    schema,
                    null_mut(),
                    &mut error,
                    attribute,
                    account.as_ptr(),
                    end,
                );
                Ok(None)
            }
        };
        release(schema);
        if !error.is_null() {
            free_error(error);
            return Err(Unavailable);
        }
        result
    }
}
