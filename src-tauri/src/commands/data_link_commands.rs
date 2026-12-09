use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::diagnostic_log::OperationLog;
use crate::error::AppError;
use crate::models::data_link::{
    ConnectionCredentials, ConnectionDefinition, ConnectorKind, DataLinkError,
    DataLinkErrorCategory, ImportSummary, ImportTableSummary, PreviewResult, SourceColumn,
    SourceObject, SourceObjectRef, SqliteImportSelection,
};
use crate::models::project_persistence::ProjectMutationResult;
use crate::services::data_link_service::DataLinkService;
use crate::services::io_service::IoService;
use crate::state::AppState;
use crate::services::{
    connection_profile_service::{ConnectionProfile, ConnectionProfileService, ProfileWrite},
    connection_credential_service::{credential_target, CredentialVault, WindowsCredentialVault},
};

#[tauri::command(async)]
pub async fn list_project_data_links(
    app: AppHandle, epoch: u64,
) -> Result<crate::models::data_link::DataLinkListResult, AppError> {
    tokio::task::spawn_blocking(move || {
        let state = app.state::<AppState>();
        crate::services::project_native_service::NativeProjectService::new(state.inner())
            .database(epoch)?.list_data_links(epoch)
    }).await.map_err(|_| AppError::Database("datalink_list_worker_failed".into()))?
}

#[tauri::command(async)]
pub async fn refresh_project_data_link(
    app: AppHandle,
    context: crate::models::project_persistence::ProjectWriteContext,
    request: crate::models::data_link::DataLinkRefreshRequest,
    credentials: Option<ConnectionCredentials>,
    transfer_id: Option<String>,
) -> Result<crate::models::project_persistence::ProjectCommit<crate::models::data_link::DataLinkRefreshOutcome>, AppError> {
    let table_id = request.table_id.clone();
    let log = OperationLog::start("datalink", "refresh_saved", "saved");
    let result = tokio::task::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let token = transfer_id.as_deref().map(|id| state.project_group_requests.register(id)).transpose()?;
        if let Some(id) = &transfer_id {
            app.emit("project-group-started", serde_json::json!({"transferId":id}))
                .map_err(|_| AppError::Database("datalink_cancellation_registration_failed".into()))?;
        }
        let database = crate::services::project_native_service::NativeProjectService::new(state.inner()).database(context.expected_epoch)?;
        let commit = crate::services::data_link_refresh::refresh_saved(&database, &context, &request, credentials,
            ||token.as_ref().is_some_and(|token|token.cancelled()),
            ||token.as_ref().map(|token|token.begin_publication()).transpose())?;
        if app.emit("project-committed", &commit).is_err() { eprintln!("project_commit_event_delivery_failed"); }
        Ok(commit)
    }).await.map_err(|_| AppError::Database("datalink_refresh_worker_failed".into()))
        .and_then(|result: Result<_, AppError>| result);
    log.finish(result.as_ref().err().map(app_error_category));
    result.map_err(|error| AppError::DataLinkRefresh(crate::services::data_link_refresh::failure(table_id, &error)))
}

#[tauri::command(async)]
pub async fn list_connection_profiles() -> Result<Vec<ConnectionProfile>, DataLinkError> {
    tokio::task::spawn_blocking(|| ConnectionProfileService::for_current_user()?.list())
        .await.map_err(|_| server_worker_error())?
}

#[tauri::command(async)]
pub async fn save_connection_profile(profile: ProfileWrite) -> Result<ConnectionProfile, DataLinkError> {
    tokio::task::spawn_blocking(move || {
        let service = ConnectionProfileService::for_current_user()?;
        service.save_with(profile, |old, new| {
            if let Some(old) = old {
                if cfg!(windows) && (old.definition != new.definition || old.username != new.username) {
                    WindowsCredentialVault.delete(&credential_target(old)?)?;
                }
            }
            Ok(())
        })
    }).await.map_err(|_| server_worker_error())?
}

#[tauri::command(async)]
pub async fn delete_connection_profile(profile_id: String, expected_revision: u64) -> Result<(), DataLinkError> {
    tokio::task::spawn_blocking(move || {
        let service = ConnectionProfileService::for_current_user()?;
        service.delete_with(&profile_id, expected_revision, |profile| {
            if cfg!(windows) { WindowsCredentialVault.delete(&credential_target(profile)?)?; }
            Ok(())
        })
    }).await.map_err(|_| server_worker_error())?
}

#[tauri::command(async)]
pub async fn save_connection_profile_password(profile_id: String, expected_revision: u64, password: String) -> Result<(), DataLinkError> {
    tokio::task::spawn_blocking(move || crate::services::connection_credential_service::save_password(
        &ConnectionProfileService::for_current_user()?, &WindowsCredentialVault, &profile_id, expected_revision, &password))
        .await.map_err(|_| server_worker_error())?
}

#[tauri::command(async)]
pub async fn remove_connection_profile_password(profile_id: String, expected_revision: u64) -> Result<(), DataLinkError> {
    tokio::task::spawn_blocking(move || crate::services::connection_credential_service::remove_password(
        &ConnectionProfileService::for_current_user()?, &WindowsCredentialVault, &profile_id, expected_revision))
        .await.map_err(|_| server_worker_error())?
}

#[tauri::command]
pub fn connection_storage_capabilities() -> bool { cfg!(windows) }

#[tauri::command(async)]
pub async fn list_odbc_data_sources() -> Result<Vec<crate::models::data_link::OdbcDataSource>, DataLinkError> {
    tokio::task::spawn_blocking(crate::services::odbc_service::list_data_sources)
        .await.map_err(|_| server_worker_error())?
}

fn connector_name(connector: &ConnectorKind) -> &'static str {
    match connector {
        ConnectorKind::Sqlite => "sqlite",
        ConnectorKind::PostgreSql => "postgresql",
        ConnectorKind::MySql => "mysql",
        ConnectorKind::SqlServer => "sql_server",
        ConnectorKind::Odbc => "odbc",
    }
}

fn data_link_error_category(error: &DataLinkError) -> &'static str {
    match error.category {
        DataLinkErrorCategory::Network => "network",
        DataLinkErrorCategory::Authentication => "authentication",
        DataLinkErrorCategory::Tls => "tls",
        DataLinkErrorCategory::Permission => "permission",
        DataLinkErrorCategory::Query => "query",
        DataLinkErrorCategory::Conversion => "conversion",
        DataLinkErrorCategory::Storage => "storage",
        DataLinkErrorCategory::Cancelled => "cancelled",
    }
}

fn app_error_category(error: &AppError) -> &'static str {
    match error {
        AppError::Database(_) => "database",
        AppError::DataLinkDatabase(error) => data_link_error_category(error),
        AppError::FileIO(_) => "file_io",
        AppError::InvalidParam(_) => "invalid_parameter",
        AppError::Busy(_) => "busy",
        AppError::ReadOnly(_) => "read_only",
        AppError::Cancelled(_) => "cancelled",
        _ => "application",
    }
}

fn import_error_category(
    result: &Result<ProjectMutationResult<ImportSummary>, AppError>,
) -> Option<&'static str> {
    let summary = match result {
        Ok(ProjectMutationResult::Legacy(summary)) => summary,
        Ok(ProjectMutationResult::Committed(commit)) => &commit.value,
        Err(error) => return Some(app_error_category(error)),
    };
    match summary.status.as_str() {
        "cancelled" => Some("cancelled"),
        "failed" => Some("import_failed"),
        _ => None,
    }
}

#[derive(Clone, Serialize)]
struct ImportProgress {
    table_name: String,
    table_index: usize,
    table_total: usize,
    rows_done: usize,
    rows_total: usize,
}

fn active_imports() -> &'static Mutex<HashMap<String, Arc<AtomicBool>>> {
    static ACTIVE_IMPORTS: OnceLock<Mutex<HashMap<String, Arc<AtomicBool>>>> = OnceLock::new();
    ACTIVE_IMPORTS.get_or_init(|| Mutex::new(HashMap::new()))
}

struct ActiveSqliteRequest {
    id: String,
    cancellation: Arc<AtomicBool>,
}
impl ActiveSqliteRequest {
    fn register(id: &str) -> Result<Self, AppError> {
        if id.trim().is_empty() {
            return Err(AppError::InvalidParam(
                "Import request ID is required".into(),
            ));
        }
        let mut imports = active_imports()
            .lock()
            .map_err(|error| AppError::Database(error.to_string()))?;
        if imports.contains_key(id) {
            return Err(AppError::InvalidParam(format!(
                "Duplicate import request ID: {id}"
            )));
        }
        let cancellation = Arc::new(AtomicBool::new(false));
        imports.insert(id.into(), Arc::clone(&cancellation));
        Ok(Self {
            id: id.into(),
            cancellation,
        })
    }
}
impl Drop for ActiveSqliteRequest {
    fn drop(&mut self) {
        if let Ok(mut imports) = active_imports().lock() {
            imports.remove(&self.id);
        }
    }
}

fn validate_selections(selections: &[SqliteImportSelection]) -> Result<(), AppError> {
    if selections.is_empty() {
        return Err(AppError::InvalidParam(
            "Select at least one SQLite table".to_string(),
        ));
    }

    let mut source_names = HashSet::new();
    let mut target_names = HashSet::new();
    for selection in selections {
        if selection.action != "create"
            && selection.action != "append"
            && selection.action != "skip"
        {
            return Err(AppError::InvalidParam(format!(
                "Unsupported SQLite import action: {}",
                selection.action
            )));
        }
        if !source_names.insert(selection.source_name.to_lowercase()) {
            return Err(AppError::InvalidParam(format!(
                "SQLite table selected more than once: {}",
                selection.source_name
            )));
        }
        if selection.action == "create"
            && !target_names.insert(selection.target_name.to_lowercase())
        {
            return Err(AppError::InvalidParam(format!(
                "Duplicate target dataset name: {}",
                selection.target_name
            )));
        }
    }
    Ok(())
}

#[tauri::command(async)]
pub async fn test_server_connection(
    definition: ConnectionDefinition,
    credentials: ConnectionCredentials,
) -> Result<(), DataLinkError> {
    let log = OperationLog::start(
        "datalink",
        "test_connection",
        connector_name(&definition.connector),
    );
    let result = tokio::task::spawn_blocking(move || {
        DataLinkService::test_server_connection(definition, credentials)
    })
    .await
    .unwrap_or_else(|_| Err(server_worker_error()));
    log.finish(result.as_ref().err().map(data_link_error_category));
    result
}

#[tauri::command(async)]
pub async fn list_server_source_objects(
    definition: ConnectionDefinition,
    credentials: ConnectionCredentials,
) -> Result<Vec<SourceObjectRef>, DataLinkError> {
    let log = OperationLog::start(
        "datalink",
        "list_objects",
        connector_name(&definition.connector),
    );
    let result = tokio::task::spawn_blocking(move || {
        DataLinkService::list_server_objects(definition, credentials)
    })
    .await
    .unwrap_or_else(|_| Err(server_worker_error()));
    log.finish(result.as_ref().err().map(data_link_error_category));
    result
}

#[tauri::command(async)]
pub async fn get_server_source_schema(
    definition: ConnectionDefinition,
    credentials: ConnectionCredentials,
    object: SourceObjectRef,
) -> Result<Vec<SourceColumn>, DataLinkError> {
    let log = OperationLog::start(
        "datalink",
        "read_schema",
        connector_name(&definition.connector),
    );
    let result = tokio::task::spawn_blocking(move || {
        DataLinkService::get_server_schema(definition, credentials, object)
    })
    .await
    .unwrap_or_else(|_| Err(server_worker_error()));
    log.finish(result.as_ref().err().map(data_link_error_category));
    result
}

#[tauri::command(async)]
pub async fn preview_server_source_object(
    definition: ConnectionDefinition,
    credentials: ConnectionCredentials,
    object: SourceObjectRef,
    limit: usize,
) -> Result<PreviewResult, DataLinkError> {
    let log = OperationLog::start("datalink", "preview", connector_name(&definition.connector));
    let result = tokio::task::spawn_blocking(move || {
        DataLinkService::preview_server_object(definition, credentials, object, limit)
    })
    .await
    .unwrap_or_else(|_| Err(server_worker_error()));
    log.finish(result.as_ref().err().map(data_link_error_category));
    result
}

#[tauri::command(async)]
pub async fn import_server_snapshot(
    app: AppHandle,
    definition: ConnectionDefinition,
    credentials: ConnectionCredentials,
    object: SourceObjectRef,
    target_name: String,
    link_name: Option<String>,
    source_draft_id: Option<String>,
    refresh: Option<crate::models::data_link::DataLinkRefresh>,
    context: Option<crate::models::project_persistence::ProjectWriteContext>,
) -> Result<crate::models::project_persistence::ProjectMutationResult<ImportSummary>, AppError> {
    let operation = if refresh.is_some() {
        "refresh"
    } else {
        "import"
    };
    let log = OperationLog::start("datalink", operation, connector_name(&definition.connector));
    let result = async {
        if context.is_none() && (link_name.is_some() || source_draft_id.is_some() || refresh.is_some()) {
            return Err(AppError::InvalidParam(
                "Saved DataLinks require a native project".into(),
            ));
        }
        if target_name.trim().is_empty() {
            return Err(AppError::InvalidParam(
                "Target dataset name is required".into(),
            ));
        }
        tokio::task::spawn_blocking(move || {
            let state = app.state::<AppState>();
            if let Some(context) = context {
                let commit = crate::services::project_native_service::NativeProjectService::new(
                    state.inner(),
                )
                .import_server_with_link(
                    &context,
                    definition,
                    credentials,
                    object,
                    &target_name,
                    link_name,
                    source_draft_id,
                    refresh,
                    |_, _| {},
                    || false,
                )?;
                if app.emit("project-committed", &commit).is_err() {
                    eprintln!("project_commit_event_delivery_failed");
                }
                return Ok(
                    crate::models::project_persistence::ProjectMutationResult::Committed(commit),
                );
            }
            let _permit = crate::commands::io_commands::acquire_mutation_permit(state.inner())?;
            IoService::new(state.inner())
                .import_server_snapshot(
                    definition,
                    credentials,
                    object,
                    target_name.trim(),
                    |_, _| {},
                    || false,
                )
                .map(crate::models::project_persistence::ProjectMutationResult::Legacy)
        })
        .await
        .map_err(|_| AppError::Database("Database import worker failed".into()))?
    }
    .await;
    log.finish(import_error_category(&result));
    result
}

#[tauri::command(async)]
pub async fn update_project_data_link(
    app: AppHandle,
    context: crate::models::project_persistence::ProjectWriteContext,
    table_id: String,
    expected_revision: u64,
    link: crate::models::data_link::SavedDataLink,
) -> Result<crate::models::project_persistence::ProjectCommit<()>, AppError> {
    let log = OperationLog::start(
        "datalink",
        "update_link",
        connector_name(&link.definition.connector),
    );
    let result = async {
        use crate::models::project_persistence::{ProjectRecordPatch, ProjectSettingWrite};
        tokio::task::spawn_blocking(move || {
            let state = app.state::<AppState>();
            let patch = ProjectRecordPatch {
                settings: vec![ProjectSettingWrite {
                    key: format!("datalink:{table_id}"),
                    expected_revision: Some(expected_revision),
                    value: serde_json::to_value(link)
                        .map_err(|error| AppError::InvalidParam(error.to_string()))?,
                }],
                ..Default::default()
            };
            let commit =
                crate::services::project_native_service::NativeProjectService::new(state.inner())
                    .commit_records(&context, &patch)?;
            if app.emit("project-committed", &commit).is_err() {
                eprintln!("project_commit_event_delivery_failed");
            }
            Ok(commit)
        })
        .await
        .map_err(|_| AppError::Database("DataLink update worker failed".into()))?
    }
    .await;
    log.finish(result.as_ref().err().map(app_error_category));
    result
}

fn server_worker_error() -> DataLinkError {
    DataLinkError::new(
        DataLinkErrorCategory::Query,
        "Database operation could not be completed",
    )
}

#[tauri::command]
pub fn validate_postgres_query(
    query: crate::models::data_link::PostgresQueryDefinition,
) -> Result<crate::models::data_link::PostgresQueryDefinition, DataLinkError> {
    let log = OperationLog::start("datalink", "validate_query", "postgresql");
    let result = DataLinkService::validate_postgres_query(query);
    log.finish(result.as_ref().err().map(data_link_error_category));
    result
}

#[tauri::command(async)]
pub async fn describe_postgres_query(
    definition: ConnectionDefinition,
    credentials: ConnectionCredentials,
    object: SourceObjectRef,
    limit: usize,
) -> Result<crate::models::data_link::PostgresQueryDescription, DataLinkError> {
    let log = OperationLog::start("datalink", "describe_query", "postgresql");
    let result = tokio::task::spawn_blocking(move || {
        DataLinkService::describe_postgres_query(definition, credentials, object, limit)
    }).await.unwrap_or_else(|_| Err(server_worker_error()));
    log.finish(result.as_ref().err().map(data_link_error_category));
    result
}

#[tauri::command(async)]
pub async fn test_postgres_connection(
    definition: ConnectionDefinition,
    credentials: ConnectionCredentials,
) -> Result<(), DataLinkError> {
    let log = OperationLog::start(
        "datalink",
        "test_connection",
        connector_name(&definition.connector),
    );
    let result = tokio::task::spawn_blocking(move || {
        DataLinkService::test_postgres_connection(definition, credentials)
    })
    .await
    .unwrap_or_else(|_| Err(postgres_worker_error()));
    log.finish(result.as_ref().err().map(data_link_error_category));
    result
}

#[tauri::command(async)]
pub async fn list_postgres_source_objects(
    definition: ConnectionDefinition,
    credentials: ConnectionCredentials,
) -> Result<Vec<SourceObjectRef>, DataLinkError> {
    let log = OperationLog::start(
        "datalink",
        "list_objects",
        connector_name(&definition.connector),
    );
    let result = tokio::task::spawn_blocking(move || {
        DataLinkService::list_postgres_objects(definition, credentials)
    })
    .await
    .unwrap_or_else(|_| Err(postgres_worker_error()));
    log.finish(result.as_ref().err().map(data_link_error_category));
    result
}

#[tauri::command(async)]
pub async fn get_postgres_source_schema(
    definition: ConnectionDefinition,
    credentials: ConnectionCredentials,
    object: SourceObjectRef,
) -> Result<Vec<SourceColumn>, DataLinkError> {
    let log = OperationLog::start(
        "datalink",
        "read_schema",
        connector_name(&definition.connector),
    );
    let result = tokio::task::spawn_blocking(move || {
        DataLinkService::get_postgres_schema(definition, credentials, object)
    })
    .await
    .unwrap_or_else(|_| Err(postgres_worker_error()));
    log.finish(result.as_ref().err().map(data_link_error_category));
    result
}

#[tauri::command(async)]
pub async fn preview_postgres_source_object(
    definition: ConnectionDefinition,
    credentials: ConnectionCredentials,
    object: SourceObjectRef,
    limit: usize,
) -> Result<PreviewResult, DataLinkError> {
    let log = OperationLog::start("datalink", "preview", connector_name(&definition.connector));
    let result = tokio::task::spawn_blocking(move || {
        DataLinkService::preview_postgres_object(definition, credentials, object, limit)
    })
    .await
    .unwrap_or_else(|_| Err(postgres_worker_error()));
    log.finish(result.as_ref().err().map(data_link_error_category));
    result
}

#[tauri::command(async)]
pub async fn import_postgres_snapshot(
    app: AppHandle,
    definition: ConnectionDefinition,
    credentials: ConnectionCredentials,
    object: SourceObjectRef,
    target_name: String,
    context: Option<crate::models::project_persistence::ProjectWriteContext>,
) -> Result<crate::models::project_persistence::ProjectMutationResult<ImportSummary>, AppError> {
    let log = OperationLog::start("datalink", "import", connector_name(&definition.connector));
    let result = async {
        if target_name.trim().is_empty() {
            return Err(AppError::InvalidParam(
                "PostgreSQL target dataset name is required".to_string(),
            ));
        }
        tokio::task::spawn_blocking(move || {
            let state = app.state::<AppState>();
            if let Some(context) = context {
                let commit = crate::services::project_native_service::NativeProjectService::new(
                    state.inner(),
                )
                .import_server(
                    &context,
                    definition,
                    credentials,
                    object,
                    &target_name,
                    |_, _| {},
                    || false,
                )?;
                if app.emit("project-committed", &commit).is_err() {
                    eprintln!("project_commit_event_delivery_failed");
                }
                return Ok(
                    crate::models::project_persistence::ProjectMutationResult::Committed(commit),
                );
            }
            let _permit = crate::commands::io_commands::acquire_mutation_permit(state.inner())?;
            IoService::new(state.inner())
                .import_postgres_snapshot(
                    definition,
                    credentials,
                    object,
                    target_name.trim(),
                    |_, _| {},
                    || false,
                )
                .map(crate::models::project_persistence::ProjectMutationResult::Legacy)
        })
        .await
        .map_err(|_| AppError::Database("PostgreSQL import worker failed".to_string()))?
    }
    .await;
    log.finish(import_error_category(&result));
    result
}

fn postgres_worker_error() -> DataLinkError {
    DataLinkError::new(
        DataLinkErrorCategory::Query,
        "PostgreSQL operation could not be completed",
    )
}

#[tauri::command(async)]
pub async fn list_sqlite_source_objects(file_path: String) -> Result<Vec<SourceObject>, AppError> {
    let log = OperationLog::start("datalink", "list_objects", "sqlite");
    let result =
        tokio::task::spawn_blocking(move || DataLinkService::list_sqlite_objects(&file_path))
            .await
            .unwrap_or_else(|error| {
                Err(AppError::Database(format!(
                    "DataLink worker failed: {error}"
                )))
            });
    log.finish(result.as_ref().err().map(app_error_category));
    result
}

#[tauri::command(async)]
pub async fn preview_sqlite_source_object(
    file_path: String,
    object_name: String,
    limit: usize,
) -> Result<PreviewResult, AppError> {
    let log = OperationLog::start("datalink", "preview", "sqlite");
    let result = tokio::task::spawn_blocking(move || {
        DataLinkService::preview_sqlite_object(&file_path, &object_name, limit)
    })
    .await
    .unwrap_or_else(|error| {
        Err(AppError::Database(format!(
            "DataLink worker failed: {error}"
        )))
    });
    log.finish(result.as_ref().err().map(app_error_category));
    result
}

#[tauri::command(async)]
pub fn import_selected_sqlite(
    app: AppHandle,
    state: State<'_, AppState>,
    file_path: String,
    request_id: String,
    selections: Vec<SqliteImportSelection>,
    context: Option<crate::models::project_persistence::ProjectWriteContext>,
) -> Result<crate::models::project_persistence::ProjectMutationResult<ImportSummary>, AppError> {
    let log = OperationLog::start("datalink", "import", "sqlite");
    let mut legacy_error_category = None;
    let result = (|| {
        if let Some(context) = context {
            validate_selections(&selections)?;
            let active = ActiveSqliteRequest::register(&request_id)?;
            let commit = crate::services::project_native_service::NativeProjectService::new(&state)
                .import_sqlite(
                    &context,
                    &file_path,
                    &selections,
                    |table_name, table_index, table_total, rows_done, rows_total| {
                        let _ = app.emit(
                            "import-progress",
                            ImportProgress {
                                table_name: table_name.into(),
                                table_index,
                                table_total,
                                rows_done,
                                rows_total,
                            },
                        );
                    },
                    || active.cancellation.load(Ordering::Relaxed),
                )?;
            if app.emit("project-committed", &commit).is_err() {
                eprintln!("project_commit_event_delivery_failed");
            }
            return Ok(
                crate::models::project_persistence::ProjectMutationResult::Committed(commit),
            );
        }
        validate_selections(&selections)?;

        if request_id.trim().is_empty() {
            return Err(AppError::InvalidParam(
                "Import request ID is required".to_string(),
            ));
        }
        let _permit = crate::commands::io_commands::acquire_mutation_permit(state.inner())?;
        let cancellation = Arc::new(AtomicBool::new(false));
        {
            let mut imports = active_imports()
                .lock()
                .map_err(|error| AppError::Database(error.to_string()))?;
            if imports.contains_key(&request_id) {
                return Err(AppError::InvalidParam(format!(
                    "Duplicate import request ID: {request_id}"
                )));
            }
            imports.insert(request_id.clone(), Arc::clone(&cancellation));
        }

        let failed_table = Arc::new(Mutex::new(None::<String>));
        let progress_table = Arc::clone(&failed_table);
        let skipped = selections
            .iter()
            .filter(|selection| selection.action == "skip")
            .map(|selection| ImportTableSummary {
                source_name: selection.source_name.clone(),
                target_name: selection.target_name.clone(),
                action: selection.action.clone(),
                rows_written: 0,
            })
            .collect::<Vec<_>>();
        let result = IoService::new(state.inner()).import_selected_sqlite(
            &file_path,
            &selections,
            |table_name, table_index, table_total, rows_done, rows_total| {
                if let Ok(mut current_table) = progress_table.lock() {
                    *current_table = Some(table_name.to_string());
                }
                let _ = app.emit(
                    "import-progress",
                    ImportProgress {
                        table_name: table_name.to_string(),
                        table_index,
                        table_total,
                        rows_done,
                        rows_total,
                    },
                );
            },
            || cancellation.load(Ordering::Relaxed),
        );
        if let Ok(mut imports) = active_imports().lock() {
            imports.remove(&request_id);
        }
        legacy_error_category = result.as_ref().err().map(app_error_category);
        let summary = match result {
            Ok(summary) => Ok(summary),
            Err(AppError::Cancelled(error)) => Ok(ImportSummary {
                status: "cancelled".to_string(),
                imported: Vec::new(),
                skipped: skipped.clone(),
                failed_table: failed_table.lock().ok().and_then(|table| table.clone()),
                error: Some(error),
                total_rows_written: 0,
            }),
            Err(error) => Ok(ImportSummary {
                status: "failed".to_string(),
                imported: Vec::new(),
                skipped,
                failed_table: failed_table.lock().ok().and_then(|table| table.clone()),
                error: Some(error.to_string()),
                total_rows_written: 0,
            }),
        };
        summary.map(crate::models::project_persistence::ProjectMutationResult::Legacy)
    })();
    log.finish(legacy_error_category.or_else(|| import_error_category(&result)));
    result
}

#[tauri::command]
pub fn cancel_sqlite_import(request_id: String) -> Result<(), AppError> {
    let imports = active_imports()
        .lock()
        .map_err(|error| AppError::Database(error.to_string()))?;
    if let Some(cancellation) = imports.get(&request_id) {
        cancellation.store(true, Ordering::Relaxed);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn selection(source_name: &str, target_name: &str) -> SqliteImportSelection {
        SqliteImportSelection {
            source_name: source_name.to_string(),
            target_name: target_name.to_string(),
            action: "create".to_string(),
        }
    }

    #[test]
    fn native_sqlite_cancellation_registration_is_released_for_retry() {
        let id = uuid::Uuid::new_v4().to_string();
        let active = ActiveSqliteRequest::register(&id).unwrap();
        assert!(ActiveSqliteRequest::register(&id).is_err());
        cancel_sqlite_import(id.clone()).unwrap();
        assert!(active.cancellation.load(Ordering::Relaxed));
        drop(active);
        let retry = ActiveSqliteRequest::register(&id).unwrap();
        assert!(!retry.cancellation.load(Ordering::Relaxed));
        drop(retry);
        assert!(!active_imports().lock().unwrap().contains_key(&id));
    }

    #[test]
    fn rejects_duplicate_source_and_target_names_case_insensitively() {
        let duplicate_source = validate_selections(&[
            selection("People", "People 1"),
            selection("people", "People 2"),
        ])
        .expect_err("reject duplicate source");
        assert!(duplicate_source
            .to_string()
            .contains("selected more than once"));

        let duplicate_target = validate_selections(&[
            selection("People", "Imported"),
            selection("Orders", "imported"),
        ])
        .expect_err("reject duplicate target");
        assert!(duplicate_target
            .to_string()
            .contains("Duplicate target dataset name"));
    }
}

#[cfg(test)]
mod logging_tests {
    use super::*;

    #[test]
    fn driver_errors_keep_their_category_and_exclude_raw_messages() {
        let home = tempfile::tempdir().expect("temporary home");
        let log = OperationLog::start_in(home.path(), "datalink", "test_connection", "postgresql");
        let error = DataLinkError::new(
            DataLinkErrorCategory::Authentication,
            "password=private-token\nforged log line",
        );
        let result: Result<(), _> = Err(error.clone());
        log.finish(result.as_ref().err().map(data_link_error_category));
        assert_eq!(result, Err(error.clone()));
        let import_error = AppError::from(error);
        assert_eq!(app_error_category(&import_error), "authentication");
        assert_eq!(
            serde_json::to_value(&import_error).expect("serialize error"),
            "Database error: password=private-token\nforged log line"
        );

        let path = home.path().join(".statsplayground/datalink.log");
        let contents = std::fs::read_to_string(path).expect("read diagnostic log");
        let entries = contents
            .lines()
            .map(|line| serde_json::from_str::<serde_json::Value>(line).expect("JSON log entry"))
            .collect::<Vec<_>>();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0]["status"], "started");
        assert_eq!(entries[1]["status"], "failed");
        assert_eq!(entries[1]["error_category"], "authentication");
        assert_eq!(entries[0]["operation_id"], entries[1]["operation_id"]);
        assert!(entries[1]["elapsed_ms"].is_number());
        assert!(!contents.contains("private-token"));
        assert!(!contents.contains("forged log line"));
    }
}
