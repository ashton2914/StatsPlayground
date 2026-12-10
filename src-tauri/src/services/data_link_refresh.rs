use crate::diagnostic_log::FailureDetail;
use crate::engine::duckdb_engine::DuckDbEngine;
use crate::error::AppError;
use crate::models::data_link::*;
use crate::models::project_persistence::*;
use crate::models::table::DatasetMeta;
use crate::services::{
    project_catalog::ProjectCatalog, project_database::ProjectDatabase,
    project_transaction::CommitEffects,
};

pub(crate) fn success_time(engine: &DuckDbEngine) -> Result<String, AppError> {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| AppError::Database("datalink_refresh_clock_invalid".into()))?
        .as_secs_f64();
    Ok(engine.conn().query_row(
        "SELECT replace(CAST(to_timestamp(?) AT TIME ZONE 'UTC' AS VARCHAR), ' ', 'T') || 'Z'",
        [seconds],
        |row| row.get(0),
    )?)
}

pub(crate) fn replace_snapshot(
    engine: &DuckDbEngine,
    current: &DatasetMeta,
    staged: &DatasetMeta,
) -> Result<DatasetMeta, AppError> {
    let previous = engine.get_archive_column_plans(&current.id)?;
    let incoming = engine.get_archive_column_plans(&staged.id)?;
    if previous.len() != incoming.len()
        || !previous
            .iter()
            .zip(&incoming)
            .all(|(old, new)| old.name == new.name && old.sql_type == new.sql_type)
    {
        return Err(AppError::InvalidParam(
            "datalink_incompatible_schema".into(),
        ));
    }
    let meta = engine.replace_dataset_atomically_in_transaction(
        &current.id,
        &staged.id,
        &current.name,
        current.generation,
    )?;
    // Schema compatibility above establishes a one-to-one identity mapping.
    let mut columns = engine.get_archive_column_plans(&meta.id)?;
    for (column, old) in columns.iter_mut().zip(previous) {
        column.column_id = old.column_id;
    }
    engine.replace_archive_column_ids(&meta.id, &columns)?;
    Ok(meta)
}

impl ProjectDatabase {
    pub(crate) fn list_data_links(&self, epoch: u64) -> Result<DataLinkListResult, AppError> {
        self.with_reader(epoch, |engine| {
            let revision = crate::services::project_schema::read_header(engine.conn(), true)?
                .committed_revision;
            let mut query = engine.conn().prepare(
                "SELECT d.id,s.revision,s.value_json FROM _project_directory d
                 JOIN _project_settings s ON s.key='datalink:'||d.id
                 WHERE d.kind='table' AND s.value_json <> 'null' ORDER BY d.id LIMIT 1001",
            )?;
            let rows = query
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, u64>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            if rows.len() > 1000 {
                return Err(AppError::InvalidParam(
                    "datalink_refresh_limit_exceeded".into(),
                ));
            }
            let items = rows
                .into_iter()
                .map(|(table_id, link_revision, json)| {
                    let link: SavedDataLink = serde_json::from_str(&json)
                        .map_err(|_| AppError::InvalidParam("project_datalink_invalid".into()))?;
                    let table = engine.get_dataset_meta(&table_id)?;
                    Ok(DataLinkListItem {
                        table_id,
                        link_revision,
                        name: link.name,
                        table_name: table.name,
                        generation: table.generation,
                        locally_modified: table.generation != link.imported_generation,
                        last_successful_refresh_at: link.last_successful_refresh_at,
                    })
                })
                .collect::<Result<Vec<_>, AppError>>()?;
            Ok(DataLinkListResult {
                items,
                project_revision: revision,
            })
        })
    }

    pub(crate) fn refresh_data_link_with_source<G>(
        &self,
        context: &ProjectWriteContext,
        request: &DataLinkRefreshRequest,
        cancelled: impl Fn() -> bool,
        publish: impl FnOnce() -> Result<G, AppError>,
        source: impl FnOnce(&DuckDbEngine, &SavedDataLink) -> Result<(DatasetMeta, usize), AppError>,
    ) -> Result<ProjectCommit<DataLinkRefreshOutcome>, AppError> {
        if request.expected_project_revision != context.expected_revision {
            return Err(AppError::InvalidParam("project_revision_stale".into()));
        }
        self.commit_with_effects_guarded(
            context,
            &("refresh_data_link", request),
            |engine| {
                if cancelled() {
                    return Err(AppError::Cancelled("datalink_refresh_cancelled".into()));
                }
                let catalog = ProjectCatalog::new(engine);
                let key = format!("datalink:{}", request.table_id);
                let (revision, saved) = catalog
                    .get_setting(&key)?
                    .ok_or_else(|| AppError::InvalidParam("datalink_not_found".into()))?;
                let mut link: SavedDataLink = serde_json::from_value(saved)
                    .map_err(|_| AppError::InvalidParam("project_datalink_invalid".into()))?;
                let current = engine.get_dataset_meta(&request.table_id)?;
                if revision != request.expected_link_revision
                    || current.generation != request.expected_generation
                {
                    return Err(AppError::InvalidParam(
                        "project_setting_revision_stale".into(),
                    ));
                }
                if current.generation != link.imported_generation && !request.replace_modified {
                    return Err(AppError::InvalidParam("datalink_local_changes".into()));
                }
                let (staged, written) = source(engine, &link)?;
                if cancelled() {
                    return Err(AppError::Cancelled("datalink_refresh_cancelled".into()));
                }
                let meta = replace_snapshot(engine, &current, &staged).map_err(|error| {
                    error.with_data_link_diagnostic(FailureDetail::at(
                        "replace_snapshot",
                        "destination_write_failed",
                    ))
                })?;
                link.imported_generation = meta.generation;
                link.last_successful_refresh_at = Some(success_time(engine)?);
                catalog.apply_import_patch(&ProjectRecordPatch {
                    settings: vec![ProjectSettingWrite {
                        key: key.clone(),
                        expected_revision: Some(revision),
                        value: serde_json::to_value(&link)
                            .map_err(|_| AppError::Database("project_datalink_invalid".into()))?,
                    }],
                    ..Default::default()
                })?;
                Ok(CommitEffects {
                    value: DataLinkRefreshOutcome {
                        table_id: meta.id.clone(),
                        status: "refreshed".into(),
                        rows_written: Some(written),
                        last_successful_refresh_at: link.last_successful_refresh_at,
                    },
                    dataset_ids: vec![meta.id],
                    document_ids: vec![],
                    setting_ids: vec![key],
                })
            },
            || {
                if cancelled() {
                    return Err(AppError::Cancelled("datalink_refresh_cancelled".into()));
                }
                publish()
            },
        )
    }
}

pub(crate) fn refresh_saved<G>(
    db: &ProjectDatabase,
    context: &ProjectWriteContext,
    request: &DataLinkRefreshRequest,
    manual: Option<ConnectionCredentials>,
    mut on_connector: impl FnMut(&ConnectorKind),
    cancelled: impl Fn() -> bool,
    publish: impl FnOnce() -> Result<G, AppError>,
) -> Result<ProjectCommit<DataLinkRefreshOutcome>, AppError> {
    db.refresh_data_link_with_source(context, request, &cancelled, publish, |engine, link| {
        on_connector(&link.definition.connector);
        let credentials = if let Some(credentials) = manual {
            if credentials.username != link.username {
                return Err(AppError::InvalidParam(
                    "datalink_profile_relink_required".into(),
                ));
            }
            credentials
        } else {
            if link.definition.authentication_type == AuthenticationType::UsernamePassword
                && link.connection_profile_id.is_none()
            {
                return Err(
                    crate::services::connection_credential_service::credential_error(
                        "credentialMissing",
                        "Reenter credentials in the DataLink workspace.",
                    )
                    .into(),
                );
            }
            ConnectionCredentials {
                username: link.username.clone(),
                password: String::new(),
                profile_id: link.connection_profile_id.clone(),
                use_stored_password: true,
            }
        };
        let connector =
            crate::connectors::ServerConnector::new(link.definition.clone(), credentials)?;
        engine.import_server_snapshot_in_transaction(
            &connector,
            &link.object,
            &format!("DataLink staging {}", uuid::Uuid::new_v4()),
            "DataLink",
            &|_, _| {},
            &cancelled,
        )
    })
}

pub(crate) fn failure(table_id: String, error: &AppError) -> DataLinkRefreshOutcome {
    let status = match error.without_data_link_diagnostic() {
        AppError::Cancelled(_) => "cancelled",
        AppError::ReadOnly(_) => "read_only",
        AppError::DataLinkDatabase(error) => match error.code.as_deref() {
            Some("profileMissing" | "profileMismatch") => "profile_relink_required",
            Some("credentialMissing" | "credentialUnavailable" | "unsupportedPlatform") => {
                "credential_required"
            }
            _ => "failed",
        },
        AppError::InvalidParam(code) if code == "datalink_local_changes" => "local_changes",
        AppError::InvalidParam(code) if code == "datalink_incompatible_schema" => {
            "incompatible_schema"
        }
        AppError::InvalidParam(code) if code == "datalink_profile_relink_required" => {
            "profile_relink_required"
        }
        AppError::InvalidParam(code) if code.ends_with("_stale") => "revision_conflict",
        _ => "failed",
    };
    DataLinkRefreshOutcome {
        table_id,
        status: status.into(),
        rows_written: None,
        last_successful_refresh_at: None,
    }
}
