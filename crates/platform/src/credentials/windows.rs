use super::*;
use windows_sys::Win32::{
    Foundation::{ERROR_ACCESS_DENIED, ERROR_NOT_FOUND, GetLastError},
    Security::Credentials::*,
};

fn failure(missing_ok: bool) -> Reply {
    match unsafe { GetLastError() } {
        ERROR_NOT_FOUND if missing_ok => Ok(None),
        ERROR_ACCESS_DENIED => Err(CredentialError::Denied),
        _ => Err(Unavailable),
    }
}

pub(super) fn access(key: &str, operation: Operation<'_>) -> Reply {
    let mut target: Vec<_> = format!("{}:{key}\0", product::DISPLAY_NAME)
        .encode_utf16()
        .collect();
    match operation {
        Operation::Read => {
            let mut raw = std::ptr::null_mut();
            if unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut raw) } == 0 {
                return failure(true);
            }
            let entry = unsafe { &*raw };
            let size = entry.CredentialBlobSize as usize;
            let bytes = if size == 0 {
                &[][..]
            } else {
                unsafe { std::slice::from_raw_parts(entry.CredentialBlob, size) }
            };
            let words: Vec<_> = bytes
                .chunks_exact(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect();
            unsafe { CredFree(raw.cast()) };
            if !size.is_multiple_of(2) {
                return Err(Failed("invalid credential length".into()));
            }
            String::from_utf16(&words)
                .map(|text| Some(Secret::new(text)))
                .map_err(|_| Failed("invalid credential encoding".into()))
        }
        Operation::Write(value) => {
            let mut blob: Vec<_> = value.encode_utf16().collect();
            if blob.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize / 2 {
                return Err(Failed("credential too large".into()));
            }
            let mut username: Vec<_> = key.encode_utf16().chain([0]).collect();
            let entry = CREDENTIALW {
                Type: CRED_TYPE_GENERIC,
                TargetName: target.as_mut_ptr(),
                UserName: username.as_mut_ptr(),
                CredentialBlob: blob.as_mut_ptr().cast(),
                CredentialBlobSize: (blob.len() * 2) as u32,
                Persist: CRED_PERSIST_LOCAL_MACHINE,
                ..Default::default()
            };
            if unsafe { CredWriteW(&entry, 0) } == 0 {
                return failure(false);
            }
            Ok(None)
        }
        Operation::Delete => {
            if unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) } == 0 {
                return failure(true);
            }
            Ok(None)
        }
    }
}
