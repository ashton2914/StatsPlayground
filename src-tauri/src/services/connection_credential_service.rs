use sha2::{Digest, Sha256};

use super::connection_profile_service::{ConnectionProfile, ConnectionProfileService};
use crate::models::data_link::{
    AuthenticationType, ConnectionCredentials, ConnectionDefinition, DataLinkError,
    DataLinkErrorCategory,
};

pub trait CredentialVault {
    fn read(&self, target: &str) -> Result<Option<String>, DataLinkError>;
    fn write(&self, target: &str, password: &str) -> Result<(), DataLinkError>;
    fn delete(&self, target: &str) -> Result<(), DataLinkError>;
}

pub fn credential_error(code: &str, message: &str) -> DataLinkError {
    DataLinkError::coded(DataLinkErrorCategory::Authentication, code, message)
}

pub fn credential_target(profile: &ConnectionProfile) -> Result<String, DataLinkError> {
    let identity = serde_json::to_vec(&(&profile.definition, &profile.username))
        .map_err(|_| credential_error("profileInvalid", "Invalid connection identity"))?;
    Ok(format!(
        "StatsPlayground/DataLink/{}/{:x}",
        profile.id,
        Sha256::digest(identity)
    ))
}

pub fn resolve_with_profile(
    definition: &ConnectionDefinition,
    mut credentials: ConnectionCredentials,
    profile: Option<&ConnectionProfile>,
    vault: &dyn CredentialVault,
) -> Result<ConnectionCredentials, DataLinkError> {
    if definition.authentication_type != AuthenticationType::UsernamePassword
        || !credentials.password.is_empty()
        || !credentials.use_stored_password
    {
        return Ok(credentials);
    }
    let profile = profile.ok_or_else(|| {
        credential_error(
            "profileMissing",
            "Saved connection is missing. Relink it or reenter the password.",
        )
    })?;
    if credentials.profile_id.as_deref() != Some(&profile.id)
        || &profile.definition != definition
        || profile.username != credentials.username
    {
        return Err(credential_error(
            "profileMismatch",
            "Connection settings differ from the saved profile. Relink it or reenter the password.",
        ));
    }
    credentials.password = vault.read(&credential_target(profile)?)?.ok_or_else(|| {
        credential_error(
            "credentialMissing",
            "No stored password is available. Reenter the password.",
        )
    })?;
    Ok(credentials)
}

pub fn resolve_credentials(
    definition: &ConnectionDefinition,
    credentials: ConnectionCredentials,
) -> Result<ConnectionCredentials, DataLinkError> {
    if !credentials.password.is_empty()
        || !credentials.use_stored_password
        || definition.authentication_type != AuthenticationType::UsernamePassword
    {
        return Ok(credentials);
    }
    let id = credentials.profile_id.as_deref().ok_or_else(|| {
        credential_error(
            "profileMissing",
            "Choose a saved connection or reenter the password.",
        )
    })?;
    let profile = ConnectionProfileService::for_current_user()?.get(id)?;
    resolve_with_profile(
        definition,
        credentials,
        Some(&profile),
        &WindowsCredentialVault,
    )
}

pub struct WindowsCredentialVault;

pub fn save_password(
    service: &ConnectionProfileService,
    vault: &dyn CredentialVault,
    id: &str,
    expected_revision: u64,
    password: &str,
) -> Result<(), DataLinkError> {
    if password.is_empty() || password.len() > 2560 {
        return Err(credential_error(
            "credentialInvalid",
            "Password must contain 1 to 2560 UTF-8 bytes",
        ));
    }
    service.with_profile(id, expected_revision, |profile| {
        if profile.definition.authentication_type != AuthenticationType::UsernamePassword {
            return Err(credential_error(
                "credentialInvalid",
                "Integrated authentication does not store a password",
            ));
        }
        vault.write(&credential_target(profile)?, password)
    })
}

pub fn remove_password(
    service: &ConnectionProfileService,
    vault: &dyn CredentialVault,
    id: &str,
    expected_revision: u64,
) -> Result<(), DataLinkError> {
    service.with_profile(id, expected_revision, |profile| {
        vault.delete(&credential_target(profile)?)
    })
}

#[cfg(not(windows))]
impl CredentialVault for WindowsCredentialVault {
    fn read(&self, _: &str) -> Result<Option<String>, DataLinkError> {
        Err(unsupported())
    }
    fn write(&self, _: &str, _: &str) -> Result<(), DataLinkError> {
        Err(unsupported())
    }
    fn delete(&self, _: &str) -> Result<(), DataLinkError> {
        Err(unsupported())
    }
}

#[cfg(not(windows))]
fn unsupported() -> DataLinkError {
    credential_error(
        "unsupportedPlatform",
        "Stored passwords require Windows Credential Manager. Reenter the password.",
    )
}

#[cfg(windows)]
mod windows {
    use super::*;
    use windows_sys::Win32::{
        Foundation::{GetLastError, ERROR_NOT_FOUND},
        Security::Credentials::{
            CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
            CRED_TYPE_GENERIC,
        },
    };

    fn wide(value: &str) -> Result<Vec<u16>, DataLinkError> {
        if value.contains('\0') {
            return Err(credential_error(
                "profileInvalid",
                "Invalid credential identity",
            ));
        }
        Ok(value.encode_utf16().chain(Some(0)).collect())
    }

    fn unavailable() -> DataLinkError {
        credential_error(
            "credentialUnavailable",
            "Windows Credential Manager is unavailable. Reenter the password.",
        )
    }

    struct Credential(*mut CREDENTIALW);
    impl Drop for Credential {
        fn drop(&mut self) {
            // CredReadW owns this allocation until CredFree.
            unsafe { CredFree(self.0.cast()) };
        }
    }

    impl CredentialVault for WindowsCredentialVault {
        fn read(&self, target: &str) -> Result<Option<String>, DataLinkError> {
            let target = wide(target)?;
            let mut raw = std::ptr::null_mut();
            // Both the terminated target and output pointer are valid for this call.
            if unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut raw) } == 0 {
                return if unsafe { GetLastError() } == ERROR_NOT_FOUND {
                    Ok(None)
                } else {
                    Err(unavailable())
                };
            }
            if raw.is_null() {
                return Err(unavailable());
            }
            let owner = Credential(raw);
            let entry = unsafe { &*owner.0 };
            if entry.CredentialBlobSize == 0
                || entry.CredentialBlobSize > 2560
                || entry.CredentialBlob.is_null()
            {
                return Err(unavailable());
            }
            let bytes = unsafe {
                std::slice::from_raw_parts(entry.CredentialBlob, entry.CredentialBlobSize as usize)
            };
            String::from_utf8(bytes.to_vec())
                .map(Some)
                .map_err(|_| unavailable())
        }

        fn write(&self, target: &str, password: &str) -> Result<(), DataLinkError> {
            if password.is_empty() || password.len() > 2560 {
                return Err(credential_error(
                    "credentialInvalid",
                    "Password must contain 1 to 2560 UTF-8 bytes",
                ));
            }
            let mut target = wide(target)?;
            let mut blob = password.as_bytes().to_vec();
            // CREDENTIALW has only POD fields; pointers below remain alive until CredWriteW returns.
            let mut entry: CREDENTIALW = unsafe { std::mem::zeroed() };
            entry.Type = CRED_TYPE_GENERIC;
            entry.TargetName = target.as_mut_ptr();
            entry.CredentialBlobSize = blob.len() as u32;
            entry.CredentialBlob = blob.as_mut_ptr();
            entry.Persist = CRED_PERSIST_LOCAL_MACHINE;
            let result = unsafe { CredWriteW(&entry, 0) };
            blob.fill(0);
            if result == 0 {
                Err(unavailable())
            } else {
                Ok(())
            }
        }

        fn delete(&self, target: &str) -> Result<(), DataLinkError> {
            let target = wide(target)?;
            if unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) } != 0
                || unsafe { GetLastError() } == ERROR_NOT_FOUND
            {
                Ok(())
            } else {
                Err(unavailable())
            }
        }
    }
}
