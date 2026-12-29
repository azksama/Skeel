//! Windows credentials are scoped to this Windows user and Skeel data directory.
//! Only the account name is retained for GitHub CLI. Its own credentials stay in gh.
use super::*;
use sha2::{Digest, Sha256};
use windows_sys::Win32::{
    Foundation::ERROR_NOT_FOUND,
    Security::Credentials::{
        CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
        CRED_TYPE_GENERIC,
    },
};
use zeroize::Zeroizing;

fn target(root: &Path) -> Vec<u16> {
    let digest = Sha256::digest(root.to_string_lossy().to_lowercase().as_bytes());
    format!("Skeel/github.com/{}\0", source::hex(&digest))
        .encode_utf16()
        .collect()
}

fn failure() -> AppError {
    AppError::internal("Gestionnaire d’identifiants Windows indisponible.")
}

pub(super) fn read(root: &Path) -> AppResult<Option<Zeroizing<String>>> {
    let name = target(root);
    let mut entry = std::ptr::null_mut();
    // SAFETY: name is NUL-terminated, entry receives a system-allocated credential.
    if unsafe { CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut entry) } == 0 {
        return if std::io::Error::last_os_error().raw_os_error() == Some(ERROR_NOT_FOUND as i32) {
            Ok(None)
        } else {
            Err(failure())
        };
    }
    // SAFETY: the blob is valid until CredFree. Copy only its reported length.
    let result = unsafe {
        let c = &*entry;
        let data = if c.CredentialBlob.is_null() || c.CredentialBlobSize == 0 {
            Err(failure())
        } else {
            let bytes = std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize);
            std::str::from_utf8(bytes)
                .map(|s| Some(Zeroizing::new(s.to_owned())))
                .map_err(|_| failure())
        };
        CredFree(entry.cast());
        data
    };
    result
}

pub(super) fn save(root: &Path, value: &str) -> AppResult<()> {
    let mut name = target(root);
    let cred = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: name.as_mut_ptr(),
        CredentialBlob: value.as_ptr().cast_mut(),
        CredentialBlobSize: value.len() as u32,
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    // SAFETY: name and blob remain valid throughout this synchronous copy.
    if unsafe { CredWriteW(&cred, 0) } == 0 {
        return Err(failure());
    }
    Ok(())
}

pub(super) fn clear(root: &Path) -> AppResult<()> {
    let name = target(root);
    // SAFETY: name is a NUL-terminated target in Skeel's own namespace.
    if unsafe { CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) } == 0
        && std::io::Error::last_os_error().raw_os_error() != Some(ERROR_NOT_FOUND as i32)
    {
        return Err(failure());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn isolated_credential_lifecycle() {
        let d = tempfile::tempdir().unwrap();
        let other = d.path().join("another");
        let p = d.path();
        assert!(read(p).unwrap().is_none());
        save(p, "gh:sample").unwrap();
        let first = read(p);
        let another = read(&other);
        clear(p).unwrap();
        assert_eq!(first.unwrap().unwrap().as_str(), "gh:sample");
        assert!(another.unwrap().is_none());
        assert!(read(p).unwrap().is_none());
        clear(p).unwrap();
    }
}
