use std::{
    fs::{self, File, OpenOptions},
    io::{ErrorKind, Write},
    path::PathBuf,
};

use serde::{Deserialize, Serialize};

use crate::models::data_link::{
    AuthenticationType, ConnectionDefinition, ConnectorKind, DataLinkError, DataLinkErrorCategory,
};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConnectionProfile {
    pub id: String,
    pub revision: u64,
    pub name: String,
    pub definition: ConnectionDefinition,
    pub username: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProfileWrite {
    pub id: Option<String>,
    pub expected_revision: Option<u64>,
    pub name: String,
    pub definition: ConnectionDefinition,
    pub username: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProfileFile {
    version: u8,
    profiles: Vec<ConnectionProfile>,
}

pub struct ConnectionProfileService {
    directory: PathBuf,
}

pub fn profile_error(code: &str, message: &str) -> DataLinkError {
    DataLinkError::coded(DataLinkErrorCategory::Storage, code, message)
}

pub fn validate_definition(
    definition: &ConnectionDefinition,
    username: &str,
) -> Result<(), DataLinkError> {
    if !(1..=300).contains(&definition.connect_timeout_seconds)
        || definition
            .tls_root_certificate_pem
            .as_ref()
            .is_some_and(|pem| pem.len() > 262144)
        || username.len() > 1024
    {
        return Err(profile_error(
            "profileInvalid",
            "Invalid connection settings",
        ));
    }
    if definition.connector == ConnectorKind::Odbc {
        let dsn = definition
            .odbc_dsn
            .as_ref()
            .ok_or_else(|| profile_error("dsnMissing", "Select an existing Windows ODBC DSN"))?;
        if dsn.name.trim().is_empty()
            || dsn.name.len() > 1024
            || dsn.name.contains('\0')
            || dsn.driver.len() > 1024
            || dsn.driver.contains('\0')
            || definition.authentication_type == AuthenticationType::EntraId
        {
            return Err(profile_error(
                "profileInvalid",
                "Invalid ODBC connection settings",
            ));
        }
    } else if !matches!(
        definition.connector,
        ConnectorKind::PostgreSql | ConnectorKind::MySql
    ) || definition.host.trim().is_empty()
        || definition.host.len() > 4096
        || definition.database.trim().is_empty()
        || definition.database.len() > 4096
        || definition.port == 0
        || definition.odbc_dsn.is_some()
        || definition.authentication_type != AuthenticationType::UsernamePassword
    {
        return Err(profile_error(
            "profileInvalid",
            "Invalid server connection settings",
        ));
    }
    if definition.authentication_type == AuthenticationType::UsernamePassword
        && username.trim().is_empty()
    {
        return Err(profile_error("profileInvalid", "A username is required"));
    }
    Ok(())
}

impl ConnectionProfileService {
    pub fn new(home: PathBuf) -> Self {
        Self {
            directory: home.join(".statsplayground"),
        }
    }

    pub fn for_current_user() -> Result<Self, DataLinkError> {
        std::env::home_dir().map(Self::new).ok_or_else(|| {
            profile_error(
                "profileUnavailable",
                "User connection storage is unavailable",
            )
        })
    }

    pub fn list(&self) -> Result<Vec<ConnectionProfile>, DataLinkError> {
        let bytes = match fs::read(self.directory.join("connections.json")) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(_) => {
                return Err(profile_error(
                    "profileUnavailable",
                    "Cannot read saved connections",
                ))
            }
        };
        let file: ProfileFile = serde_json::from_slice(&bytes)
            .map_err(|_| profile_error("profileInvalid", "Saved connections file is invalid"))?;
        if file.version != 1 {
            return Err(profile_error(
                "profileVersionUnsupported",
                "Saved connections version is unsupported",
            ));
        }
        let mut ids = std::collections::HashSet::new();
        let mut names = std::collections::HashSet::new();
        for profile in &file.profiles {
            Self::validate_profile(profile)?;
            if !ids.insert(&profile.id) || !names.insert(profile.name.to_lowercase()) {
                return Err(profile_error(
                    "profileInvalid",
                    "Saved connections contain duplicate identities",
                ));
            }
        }
        Ok(file.profiles)
    }

    pub fn get(&self, id: &str) -> Result<ConnectionProfile, DataLinkError> {
        self.list()?
            .into_iter()
            .find(|profile| profile.id == id)
            .ok_or_else(|| {
                profile_error(
                    "profileMissing",
                    "Saved connection is missing. Relink it or reenter the password.",
                )
            })
    }

    pub fn save(&self, input: ProfileWrite) -> Result<ConnectionProfile, DataLinkError> {
        self.save_with(input, |_, _| Ok(()))
    }

    pub fn save_with(
        &self,
        input: ProfileWrite,
        before_write: impl FnOnce(
            Option<&ConnectionProfile>,
            &ConnectionProfile,
        ) -> Result<(), DataLinkError>,
    ) -> Result<ConnectionProfile, DataLinkError> {
        let _lock = self.lock()?;
        let mut profiles = self.list()?;
        let existing = input
            .id
            .as_ref()
            .and_then(|id| profiles.iter().position(|profile| &profile.id == id));
        if input.id.is_some() && existing.is_none() {
            return Err(profile_error(
                "profileMissing",
                "Saved connection no longer exists",
            ));
        }
        if existing.map(|index| profiles[index].revision) != input.expected_revision {
            return Err(profile_error(
                "profileStale",
                "Saved connection changed. Reload before saving.",
            ));
        }
        let profile = ConnectionProfile {
            id: input.id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
            revision: input
                .expected_revision
                .unwrap_or(0)
                .checked_add(1)
                .ok_or_else(|| {
                    profile_error("profileInvalid", "Connection revision is exhausted")
                })?,
            name: input.name.trim().into(),
            definition: input.definition,
            username: input.username,
        };
        Self::validate_profile(&profile)?;
        if profiles.iter().any(|other| {
            other.id != profile.id && other.name.to_lowercase() == profile.name.to_lowercase()
        }) {
            return Err(profile_error(
                "profileNameExists",
                "A connection with this name already exists",
            ));
        }
        before_write(existing.map(|index| &profiles[index]), &profile)?;
        if let Some(index) = existing {
            profiles[index] = profile.clone();
        } else {
            profiles.push(profile.clone());
        }
        self.write(profiles)?;
        Ok(profile)
    }

    pub fn delete(&self, id: &str, expected_revision: u64) -> Result<(), DataLinkError> {
        self.delete_with(id, expected_revision, |_| Ok(()))
    }

    pub fn delete_with(
        &self,
        id: &str,
        expected_revision: u64,
        before_write: impl FnOnce(&ConnectionProfile) -> Result<(), DataLinkError>,
    ) -> Result<(), DataLinkError> {
        let _lock = self.lock()?;
        let mut profiles = self.list()?;
        let index = profiles
            .iter()
            .position(|profile| profile.id == id)
            .ok_or_else(|| profile_error("profileMissing", "Saved connection no longer exists"))?;
        if profiles[index].revision != expected_revision {
            return Err(profile_error(
                "profileStale",
                "Saved connection changed. Reload before deleting.",
            ));
        }
        before_write(&profiles[index])?;
        profiles.remove(index);
        self.write(profiles)
    }

    pub fn with_profile<T>(
        &self,
        id: &str,
        expected_revision: u64,
        action: impl FnOnce(&ConnectionProfile) -> Result<T, DataLinkError>,
    ) -> Result<T, DataLinkError> {
        let _lock = self.lock()?;
        let profile = self.get(id)?;
        if profile.revision != expected_revision {
            return Err(profile_error(
                "profileStale",
                "Saved connection changed. Reload before updating its password.",
            ));
        }
        action(&profile)
    }

    fn validate_profile(profile: &ConnectionProfile) -> Result<(), DataLinkError> {
        if uuid::Uuid::parse_str(&profile.id).is_err()
            || profile.revision == 0
            || profile.name.trim().is_empty()
            || profile.name.len() > 256
            || profile.name.contains('\0')
        {
            return Err(profile_error(
                "profileInvalid",
                "Invalid saved connection identity",
            ));
        }
        validate_definition(&profile.definition, &profile.username)
    }

    fn lock(&self) -> Result<File, DataLinkError> {
        fs::create_dir_all(&self.directory)
            .map_err(|_| profile_error("profileUnavailable", "Cannot create connection storage"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&self.directory, fs::Permissions::from_mode(0o700)).map_err(
                |_| profile_error("profileUnavailable", "Cannot secure connection storage"),
            )?;
        }
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.directory.join("connections.lock"))
            .map_err(|_| profile_error("profileUnavailable", "Cannot lock connection storage"))?;
        fs2::FileExt::lock_exclusive(&file)
            .map_err(|_| profile_error("profileUnavailable", "Cannot lock connection storage"))?;
        Ok(file)
    }

    fn write(&self, profiles: Vec<ConnectionProfile>) -> Result<(), DataLinkError> {
        let bytes = serde_json::to_vec_pretty(&ProfileFile {
            version: 1,
            profiles,
        })
        .map_err(|_| profile_error("profileInvalid", "Cannot encode saved connections"))?;
        let mut temporary = tempfile::NamedTempFile::new_in(&self.directory)
            .map_err(|_| profile_error("profileUnavailable", "Cannot save connections"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            temporary
                .as_file()
                .set_permissions(fs::Permissions::from_mode(0o600))
                .map_err(|_| {
                    profile_error("profileUnavailable", "Cannot secure saved connections")
                })?;
        }
        temporary
            .write_all(&bytes)
            .and_then(|_| temporary.as_file().sync_all())
            .map_err(|_| profile_error("profileUnavailable", "Cannot write saved connections"))?;
        temporary
            .persist(self.directory.join("connections.json"))
            .map_err(|_| profile_error("profileUnavailable", "Cannot replace saved connections"))?;
        Ok(())
    }
}
