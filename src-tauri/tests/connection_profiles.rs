#![allow(dead_code)]

#[path = "../src/models/data_link.rs"]
pub mod data_link;
mod models {
    pub use crate::data_link;
}
#[path = "../src/services/connection_profile_service.rs"]
mod connection_profile_service;

use connection_profile_service::*;

fn input(name: &str) -> ProfileWrite {
    ProfileWrite {
        id: None,
        expected_revision: None,
        name: name.into(),
        definition: serde_json::from_value(serde_json::json!({
            "connector":"postgresql","host":"fixture","port":5432,"database":"measurements",
            "authenticationType":"usernamePassword","tlsMode":"verifyFull","connectTimeoutSeconds":10
        })).unwrap(),
        username: "reader".into(),
    }
}

#[test]
fn profile_reload_preserves_identity_and_optimistic_edits() {
    let home = tempfile::tempdir().unwrap();
    let service = ConnectionProfileService::new(home.path().to_path_buf());
    assert!(service.list().unwrap().is_empty());
    let profile = service.save(input(" Local measurements ")).unwrap();
    assert_eq!(profile.name, "Local measurements");
    let reloaded = ConnectionProfileService::new(home.path().to_path_buf());
    assert_eq!(reloaded.list().unwrap()[0], profile);
    let mut renamed = input("Renamed");
    renamed.id = Some(profile.id.clone());
    renamed.expected_revision = Some(profile.revision);
    let edited = reloaded.save(renamed.clone()).unwrap();
    assert_eq!(edited.id, profile.id);
    assert!(
        reloaded.save(renamed).is_err(),
        "stale edits must not overwrite"
    );
    assert!(reloaded.delete(&profile.id, profile.revision).is_err());
    reloaded.delete(&edited.id, edited.revision).unwrap();
    assert!(reloaded.list().unwrap().is_empty());
}

#[test]
fn profiles_reject_duplicate_names_and_never_serialize_passwords() {
    let home = tempfile::tempdir().unwrap();
    let service = ConnectionProfileService::new(home.path().to_path_buf());
    service.save(input("Measurements")).unwrap();
    assert!(service.save(input(" measurements ")).is_err());
    let json = std::fs::read_to_string(
        home.path()
            .join(".statsplayground")
            .join("connections.json"),
    )
    .unwrap();
    assert!(!json.contains("password"));
    let mut secret = serde_json::to_value(input("Other")).unwrap();
    secret["password"] = serde_json::json!("must-not-save");
    assert!(serde_json::from_value::<ProfileWrite>(secret).is_err());
}

#[test]
fn corrupt_and_unknown_version_files_are_not_silently_overwritten() {
    let home = tempfile::tempdir().unwrap();
    let directory = home.path().join(".statsplayground");
    std::fs::create_dir(&directory).unwrap();
    let file = directory.join("connections.json");
    let service = ConnectionProfileService::new(home.path().to_path_buf());
    for contents in ["{bad json", r#"{"version":99,"profiles":[]}"#] {
        std::fs::write(&file, contents).unwrap();
        assert!(service.list().is_err());
        assert!(service.save(input("Should not replace")).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), contents);
    }
}
