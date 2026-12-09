#![allow(dead_code)]

#[path = "../src/models/data_link.rs"]
pub mod data_link;
mod models {
    pub use crate::data_link;
}
#[path = "../src/services/connection_credential_service.rs"]
mod connection_credential_service;
#[path = "../src/services/connection_profile_service.rs"]
mod connection_profile_service;

use connection_credential_service::*;
use connection_profile_service::*;
use data_link::*;
use std::cell::RefCell;

#[derive(Default)]
struct Vault(RefCell<std::collections::HashMap<String, String>>);
impl CredentialVault for Vault {
    fn read(&self, key: &str) -> Result<Option<String>, DataLinkError> {
        Ok(self.0.borrow().get(key).cloned())
    }
    fn write(&self, key: &str, password: &str) -> Result<(), DataLinkError> {
        self.0.borrow_mut().insert(key.into(), password.into());
        Ok(())
    }
    fn delete(&self, key: &str) -> Result<(), DataLinkError> {
        self.0.borrow_mut().remove(key);
        Ok(())
    }
}

fn profile() -> ConnectionProfile {
    serde_json::from_value(serde_json::json!({
        "id":"e71b8517-a012-45c5-87fa-ecbb20304182","revision":1,"name":"Fixture",
        "username":"reader", "definition":{"connector":"postgresql","host":"fixture","port":5432,
            "database":"measurements","authenticationType":"usernamePassword",
            "tlsMode":"verifyFull","connectTimeoutSeconds":10}
    }))
    .unwrap()
}

#[test]
fn opt_in_resolution_requires_matching_profile_and_never_changes_manual_input() {
    let profile = profile();
    let vault = Vault::default();
    let mut credentials: ConnectionCredentials = serde_json::from_value(serde_json::json!({
        "username":"reader","password":"","profileId":profile.id,"useStoredPassword":true
    }))
    .unwrap();
    let error = resolve_with_profile(
        &profile.definition,
        credentials.clone(),
        Some(&profile),
        &vault,
    )
    .err()
    .unwrap();
    assert_eq!(error.code.as_deref(), Some("credentialMissing"));
    vault
        .write(&credential_target(&profile).unwrap(), "sentinel-secret")
        .unwrap();
    assert_eq!(
        resolve_with_profile(
            &profile.definition,
            credentials.clone(),
            Some(&profile),
            &vault
        )
        .unwrap()
        .password,
        "sentinel-secret"
    );
    let mut changed = profile.definition.clone();
    changed.host = "different-server".into();
    assert_eq!(
        resolve_with_profile(&changed, credentials.clone(), Some(&profile), &vault)
            .err()
            .unwrap()
            .code
            .as_deref(),
        Some("profileMismatch")
    );
    assert_eq!(
        resolve_with_profile(&profile.definition, credentials.clone(), None, &vault)
            .err()
            .unwrap()
            .code
            .as_deref(),
        Some("profileMissing")
    );
    credentials.password = "manual".into();
    assert_eq!(
        resolve_with_profile(&profile.definition, credentials, None, &vault)
            .unwrap()
            .password,
        "manual"
    );
}

#[test]
fn identity_change_does_not_reuse_password_but_rename_does() {
    let profile = profile();
    let mut changed = profile.clone();
    changed.name = "Renamed".into();
    changed.revision += 1;
    assert_eq!(
        credential_target(&profile).unwrap(),
        credential_target(&changed).unwrap()
    );
    changed.username = "other-reader".into();
    assert_ne!(
        credential_target(&profile).unwrap(),
        credential_target(&changed).unwrap()
    );
    changed = profile.clone();
    changed.definition.host = "another-host".into();
    assert_ne!(
        credential_target(&profile).unwrap(),
        credential_target(&changed).unwrap()
    );
}

#[test]
fn legacy_reentry_and_integrated_auth_never_read_vault() {
    struct Unavailable;
    impl CredentialVault for Unavailable {
        fn read(&self, _: &str) -> Result<Option<String>, DataLinkError> {
            panic!("no vault access")
        }
        fn write(&self, _: &str, _: &str) -> Result<(), DataLinkError> {
            panic!("no vault access")
        }
        fn delete(&self, _: &str) -> Result<(), DataLinkError> {
            panic!("no vault access")
        }
    }

    let mut profile = profile();
    let legacy: ConnectionCredentials =
        serde_json::from_value(serde_json::json!({"username":"reader","password":""})).unwrap();
    assert!(
        resolve_with_profile(&profile.definition, legacy.clone(), None, &Unavailable)
            .unwrap()
            .password
            .is_empty()
    );
    profile.definition.authentication_type = AuthenticationType::Windows;
    assert!(
        resolve_with_profile(&profile.definition, legacy, None, &Unavailable)
            .unwrap()
            .password
            .is_empty()
    );
}

#[test]
fn password_replacement_removal_and_stale_writes_keep_metadata() {
    let home = tempfile::tempdir().unwrap();
    let service = ConnectionProfileService::new(home.path().to_path_buf());
    let original = profile();
    let profile = service
        .save(ProfileWrite {
            id: None,
            expected_revision: None,
            name: original.name,
            definition: original.definition,
            username: original.username,
        })
        .unwrap();
    let vault = Vault::default();
    save_password(&service, &vault, &profile.id, profile.revision, "first").unwrap();
    save_password(
        &service,
        &vault,
        &profile.id,
        profile.revision,
        "replacement",
    )
    .unwrap();
    assert_eq!(
        vault
            .read(&credential_target(&profile).unwrap())
            .unwrap()
            .as_deref(),
        Some("replacement")
    );
    remove_password(&service, &vault, &profile.id, profile.revision).unwrap();
    assert!(vault
        .read(&credential_target(&profile).unwrap())
        .unwrap()
        .is_none());
    assert_eq!(service.get(&profile.id).unwrap(), profile);
    assert_eq!(
        save_password(&service, &vault, &profile.id, profile.revision + 1, "stale")
            .unwrap_err()
            .code
            .as_deref(),
        Some("profileStale")
    );
    struct Offline;
    impl CredentialVault for Offline {
        fn read(&self, _: &str) -> Result<Option<String>, DataLinkError> {
            Err(credential_error(
                "credentialUnavailable",
                "Fixture vault unavailable",
            ))
        }
        fn write(&self, _: &str, _: &str) -> Result<(), DataLinkError> {
            Err(credential_error(
                "credentialUnavailable",
                "Fixture vault unavailable",
            ))
        }
        fn delete(&self, _: &str) -> Result<(), DataLinkError> {
            Err(credential_error(
                "credentialUnavailable",
                "Fixture vault unavailable",
            ))
        }
    }
    let error = save_password(
        &service,
        &Offline,
        &profile.id,
        profile.revision,
        "never-return-this",
    )
    .unwrap_err();
    assert_eq!(error.code.as_deref(), Some("credentialUnavailable"));
    assert!(!serde_json::to_string(&error)
        .unwrap()
        .contains("never-return-this"));
    assert_eq!(service.get(&profile.id).unwrap(), profile);
}
