use crate::engine::duckdb_engine::{ArchiveColumnPlan, DuckDbEngine, UserColumnDescriptor};
use crate::error::AppError;
use crate::models::calculated_column::{
    definition_fingerprint, remap_definition, ArchivedCalculatedColumn,
    ArchivedCalculatedColumnState, CalculatedColumnDefinitionV1, CalculatedColumnStatus,
    CalculatedOutputTypeV1,
};
use crate::models::project::{DatasetNameMigration, DocumentNameMigration, ProjectInfo};
use crate::models::save::{
    SaveProgressCallback, SaveProjectRequest, SaveSnapshot, SaveWriteResult,
};
use crate::services::archive_cell::{archive_cell_to_json, archive_export_expression};
use crate::services::calculated_column_expression::{
    compile_formula_sql, FormulaSqlColumn, TypedCalculatedExpression, TypedCalculatedOutput,
};
use crate::services::project_table_restore::{
    ProjectTableRestorePerfMetrics, ProjectTableRestoreSession,
};
use crate::services::spprj_archive::{
    self, project_archive_table_columns, DatasetFilters, GraphDoc, ProjectArchiveTableSink,
    ProjectBundle, TableColumn, TableDoc, TableEntryRef,
};
use crate::services::streaming_project_writer::StreamingProjectWriter;
#[cfg(not(any(test, feature = "perf-harness")))]
use crate::services::streaming_table_reader::stream_table_rows;
use crate::services::streaming_table_reader::StreamedTableHeader;
#[cfg(any(test, feature = "perf-harness"))]
use crate::services::streaming_table_reader::{stream_table_rows_profiled, TableStreamPerfMetrics};
use crate::services::table_transform_domain::TableTransformDefinition;
use crate::services::table_transform_service::TableTransformProjectBinding;
use crate::services::workflow_domain::{
    LogicalFolder, ProjectLineageGraph, WorkflowDefinition, WorkflowRun,
};
use crate::services::workflow_executor::{document_commit_id, WorkflowRunCommitPacket};
use crate::state::AppState;
use duckdb::types::Value as DuckValue;
use std::io::{Read, Write};

#[cfg(test)]
thread_local! {
    static STREAMING_TABLE_READER_COUNTS: std::cell::Cell<(usize, usize)> =
        const { std::cell::Cell::new((0, 0)) };
}

#[cfg(test)]
fn reset_streaming_table_reader_counters() {
    STREAMING_TABLE_READER_COUNTS.with(|counts| counts.set((0, 0)));
}

#[cfg(test)]
fn streamed_table_count() -> usize {
    STREAMING_TABLE_READER_COUNTS.with(|counts| counts.get().0)
}

#[cfg(test)]
fn buffered_compatibility_table_count() -> usize {
    STREAMING_TABLE_READER_COUNTS.with(|counts| counts.get().1)
}

#[cfg(test)]
fn record_streamed_table() {
    STREAMING_TABLE_READER_COUNTS.with(|counts| {
        let (streamed, buffered) = counts.get();
        counts.set((streamed + 1, buffered));
    });
}

#[cfg(test)]
fn record_buffered_compatibility_table() {
    STREAMING_TABLE_READER_COUNTS.with(|counts| {
        let (streamed, buffered) = counts.get();
        counts.set((streamed, buffered + 1));
    });
}

pub struct ProjectService<'a> {
    state: &'a AppState,
}

struct StagedProjectTableSink<'a> {
    state: &'a AppState,
    progress: Option<&'a dyn Fn(usize, usize, &str, usize, usize)>,
    table_index: usize,
    table_total: usize,
    perf_metrics: &'a mut OpenTableRestorePerfMetrics,
}

impl ProjectArchiveTableSink for StagedProjectTableSink<'_> {
    fn restore_streamed(
        &mut self,
        entry: &TableEntryRef,
        header: &StreamedTableHeader,
        archive_header: &StreamedTableHeader,
        reader: &mut dyn Read,
    ) -> Result<(), AppError> {
        if let Some(progress) = self.progress {
            progress(self.table_index, self.table_total, &header.name, 0, 0);
        }
        let row_progress = |rows_done, rows_total| {
            if let Some(progress) = self.progress {
                progress(
                    self.table_index,
                    self.table_total,
                    &header.name,
                    rows_done,
                    rows_total,
                );
            }
        };
        #[cfg(not(any(test, feature = "perf-harness")))]
        let mut session = ProjectTableRestoreSession::begin(
            self.state,
            header.clone(),
            None,
            Some(&row_progress),
        )?;
        #[cfg(any(test, feature = "perf-harness"))]
        let mut session = ProjectTableRestoreSession::begin_profiled(
            self.state,
            header.clone(),
            None,
            Some(&row_progress),
        )?;
        #[cfg(not(any(test, feature = "perf-harness")))]
        if let Err(error) = stream_table_rows(reader, archive_header, &mut session) {
            return Err(session.abort(error));
        }
        #[cfg(any(test, feature = "perf-harness"))]
        let mut stream_metrics = TableStreamPerfMetrics::default();
        #[cfg(any(test, feature = "perf-harness"))]
        if let Err(error) =
            stream_table_rows_profiled(reader, archive_header, &mut session, &mut stream_metrics)
        {
            return Err(session.abort(error));
        }
        #[cfg(any(test, feature = "perf-harness"))]
        let restore_metrics = session.perf_metrics();
        #[cfg(any(test, feature = "perf-harness"))]
        let finish_started = std::time::Instant::now();
        let restored_id = session.finish()?;
        #[cfg(any(test, feature = "perf-harness"))]
        {
            self.perf_metrics.json_parse_ns = self
                .perf_metrics
                .json_parse_ns
                .saturating_add(stream_metrics.json_parse_ns);
            self.perf_metrics.rows = self.perf_metrics.rows.saturating_add(stream_metrics.rows);
            self.perf_metrics.add_restore(restore_metrics);
            self.perf_metrics.finalize_ns = self
                .perf_metrics
                .finalize_ns
                .saturating_add(finish_started.elapsed().as_nanos());
        }
        if restored_id != entry.id {
            return Err(AppError::FileIO(format!(
                "Restored table id mismatch: expected {}, got {restored_id}",
                entry.id
            )));
        }
        #[cfg(test)]
        record_streamed_table();
        self.table_index += 1;
        Ok(())
    }

    fn restore_buffered(&mut self, entry: &TableEntryRef, doc: &TableDoc) -> Result<(), AppError> {
        if let Some(progress) = self.progress {
            progress(
                self.table_index,
                self.table_total,
                &doc.name,
                0,
                doc.rows.len(),
            );
        }
        let row_progress = |rows_done, rows_total| {
            if let Some(progress) = self.progress {
                progress(
                    self.table_index,
                    self.table_total,
                    &doc.name,
                    rows_done,
                    rows_total,
                );
            }
        };
        let restored_id = ProjectService::new(self.state)
            .restore_table_doc_with_progress(doc, Some(&row_progress))?;
        if restored_id != entry.id {
            return Err(AppError::FileIO(format!(
                "Restored table id mismatch: expected {}, got {restored_id}",
                entry.id
            )));
        }
        #[cfg(test)]
        record_buffered_compatibility_table();
        self.table_index += 1;
        Ok(())
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct OpenTableRestorePerfMetrics {
    pub json_parse_ns: u128,
    pub validation_conversion_ns: u128,
    pub appender_create_ns: u128,
    pub appender_append_ns: u128,
    pub appender_flush_ns: u128,
    pub finalize_ns: u128,
    pub appender_create_count: usize,
    pub rows: usize,
}

impl OpenTableRestorePerfMetrics {
    fn add_restore(&mut self, metrics: ProjectTableRestorePerfMetrics) {
        self.validation_conversion_ns = self
            .validation_conversion_ns
            .saturating_add(metrics.validation_conversion_ns);
        self.appender_create_ns = self
            .appender_create_ns
            .saturating_add(metrics.appender_create_ns);
        self.appender_append_ns = self
            .appender_append_ns
            .saturating_add(metrics.appender_append_ns);
        self.appender_flush_ns = self
            .appender_flush_ns
            .saturating_add(metrics.appender_flush_ns);
        self.appender_create_count = self
            .appender_create_count
            .saturating_add(metrics.appender_create_count);
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct OpenPerfMetrics {
    pub total_ms: u128,
    pub archive_read_parse_ms: u128,
    pub table_restore_ms: u128,
    pub finalize_ms: u128,
    pub table_restore_detail: OpenTableRestorePerfMetrics,
}

#[cfg(any(test, feature = "perf-harness"))]
type OpenPerfObserver = Box<dyn FnMut(OpenPerfMetrics)>;

#[cfg(any(test, feature = "perf-harness"))]
thread_local! {
    static OPEN_PERF_OBSERVER: std::cell::RefCell<Option<OpenPerfObserver>> =
        std::cell::RefCell::new(None);
}

#[cfg(any(test, feature = "perf-harness"))]
struct OpenPerfObserverGuard {
    previous: Option<OpenPerfObserver>,
}

#[cfg(any(test, feature = "perf-harness"))]
impl OpenPerfObserverGuard {
    fn install(observer: OpenPerfObserver) -> Self {
        let previous = OPEN_PERF_OBSERVER.with(|slot| slot.borrow_mut().replace(observer));
        Self { previous }
    }
}

#[cfg(any(test, feature = "perf-harness"))]
impl Drop for OpenPerfObserverGuard {
    fn drop(&mut self) {
        OPEN_PERF_OBSERVER.with(|slot| {
            *slot.borrow_mut() = self.previous.take();
        });
    }
}

#[cfg(any(test, feature = "perf-harness"))]
pub(crate) fn with_open_perf_observer<T, FObserve, FRun>(observer: FObserve, run: FRun) -> T
where
    FObserve: FnMut(OpenPerfMetrics) + 'static,
    FRun: FnOnce() -> T,
{
    let _guard = OpenPerfObserverGuard::install(Box::new(observer));
    run()
}

#[cfg(not(any(test, feature = "perf-harness")))]
pub(crate) fn with_open_perf_observer<T, FObserve, FRun>(_observer: FObserve, run: FRun) -> T
where
    FObserve: FnMut(OpenPerfMetrics) + 'static,
    FRun: FnOnce() -> T,
{
    run()
}

#[cfg(any(test, feature = "perf-harness"))]
fn notify_open_perf_observer(metrics: OpenPerfMetrics) {
    OPEN_PERF_OBSERVER.with(|slot| {
        if let Some(observer) = slot.borrow_mut().as_mut() {
            observer(metrics);
        }
    });
}

#[cfg(not(any(test, feature = "perf-harness")))]
fn notify_open_perf_observer(_metrics: OpenPerfMetrics) {}

fn reconcile_archived_history(
    history: Vec<serde_json::Value>,
    retained_change_sets: &std::collections::HashMap<String, (String, u64)>,
) -> Vec<serde_json::Value> {
    history
        .into_iter()
        .map(|mut entry| {
            let change_set_id = entry
                .pointer("/action/kind")
                .and_then(serde_json::Value::as_str)
                .filter(|kind| *kind == "changeSet")
                .and_then(|_| entry.pointer("/action/changeSetId"))
                .and_then(serde_json::Value::as_str)
                .map(str::to_string);
            if let Some(change_set_id) = change_set_id {
                if let Some((dataset_id, generation)) = retained_change_sets.get(&change_set_id) {
                    if let Some(action) = entry.get_mut("action").and_then(serde_json::Value::as_object_mut) {
                        action.insert("datasetId".into(), serde_json::Value::String(dataset_id.clone()));
                        action.insert("generation".into(), serde_json::Value::from(*generation));
                    }
                } else {
                    if let Some(object) = entry.as_object_mut() {
                        object.remove("action");
                        object.insert("replayable".into(), serde_json::Value::Bool(false));
                        object.insert(
                            "migrationError".into(),
                            serde_json::Value::String(
                                "This table change predates unified history archival and cannot be replayed"
                                    .into(),
                            ),
                        );
                        object.insert(
                            "unavailableChangeSetId".into(),
                            serde_json::Value::String(change_set_id),
                        );
                    }
                }
            }
            entry
        })
        .collect()
}

fn archived_history_current_idx(
    history: &[serde_json::Value],
    timeline: Option<&crate::services::table_history_archive::HistoryTimelineArchive>,
) -> Result<i64, AppError> {
    if history.is_empty() {
        return Ok(-1);
    }
    let Some(timeline) = timeline else {
        return Ok(0);
    };
    let applied_by_id = timeline
        .entries
        .iter()
        .map(|entry| (entry.change_set_id.as_str(), entry.applied))
        .collect::<std::collections::HashMap<_, _>>();
    let mut current_idx = 0_i64;
    let mut saw_applied = false;
    for (index, entry) in history.iter().enumerate() {
        let change_set_id = entry
            .pointer("/action/kind")
            .and_then(serde_json::Value::as_str)
            .filter(|kind| *kind == "changeSet")
            .and_then(|_| entry.pointer("/action/changeSetId"))
            .and_then(serde_json::Value::as_str);
        let Some(applied) = change_set_id.and_then(|id| applied_by_id.get(id)).copied() else {
            continue;
        };
        if applied {
            saw_applied = true;
        } else {
            if saw_applied {
                return Err(AppError::FileIO(
                    "Frontend history order disagrees with backend applied cursor".into(),
                ));
            }
            current_idx = i64::try_from(index + 1)
                .map_err(|_| AppError::FileIO("Frontend history cursor is too large".into()))?;
        }
    }
    Ok(current_idx)
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ImportedTableTransform {
    pub definition: TableTransformDefinition,
    pub binding: TableTransformProjectBinding,
}

/// Result of opening a project, including restored history/snapshot data,
/// graph builder configurations, and folder layout. Field names mirror the
/// frontend API shape so this refactor is transparent to TypeScript callers.
#[derive(serde::Serialize, serde::Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct OpenProjectResult {
    pub project: ProjectInfo,
    #[serde(default)]
    pub history: Vec<serde_json::Value>,
    #[serde(default)]
    pub history_current_idx: i64,
    #[serde(default)]
    pub snapshots: Vec<serde_json::Value>,
    #[serde(default)]
    pub graph_builders: Vec<serde_json::Value>,
    #[serde(default)]
    pub graph_builders_new: Vec<serde_json::Value>,
    #[serde(default)]
    pub graph_new_folders: std::collections::HashMap<String, String>,
    #[serde(default)]
    pub fit_y_by_x: Vec<serde_json::Value>,
    #[serde(default)]
    pub fit_models: Vec<serde_json::Value>,
    #[serde(default)]
    pub reports: Vec<serde_json::Value>,
    #[serde(default)]
    pub distributions: Vec<serde_json::Value>,
    #[serde(default)]
    pub analyses: Vec<serde_json::Value>,
    #[serde(default)]
    pub tabulates: Vec<serde_json::Value>,
    /// All folder paths that exist in the project (including empty ones).
    #[serde(default)]
    pub folders: Vec<String>,
    /// `datasetId -> folder path` (root datasets are simply absent from the map).
    #[serde(default)]
    pub table_folders: std::collections::HashMap<String, String>,
    /// `graphId -> folder path`.
    #[serde(default)]
    pub graph_folders: std::collections::HashMap<String, String>,
    #[serde(default)]
    pub fit_y_by_x_folders: std::collections::HashMap<String, String>,
    #[serde(default)]
    pub fit_model_folders: std::collections::HashMap<String, String>,
    #[serde(default)]
    pub report_folders: std::collections::HashMap<String, String>,
    #[serde(default)]
    pub distribution_folders: std::collections::HashMap<String, String>,
    #[serde(default)]
    pub analysis_folders: std::collections::HashMap<String, String>,
    #[serde(default)]
    pub document_name_migrations: Vec<DocumentNameMigration>,
    #[serde(default)]
    pub dataset_name_migrations: Vec<DatasetNameMigration>,
    #[serde(default)]
    pub requires_migration: bool,
    #[serde(default)]
    pub dataset_filters: DatasetFilters,
    #[serde(default)]
    pub dataset_filter_migration_conflicts: Vec<String>,
    /// `tabulateId -> folder path`.
    #[serde(default)]
    pub tabulate_folders: std::collections::HashMap<String, String>,
    #[serde(default)]
    pub workflows: Vec<WorkflowDefinition>,
    #[serde(default)]
    pub logical_folders: Vec<LogicalFolder>,
    #[serde(default)]
    pub workflow_runs: Vec<WorkflowRun>,
    #[serde(default)]
    pub lineage_graph: ProjectLineageGraph,
    #[serde(default)]
    pub table_transforms: Vec<TableTransformDefinition>,
    #[serde(default)]
    pub table_transform_bindings: Vec<TableTransformProjectBinding>,
    #[serde(default)]
    pub recovered_workflow_packets: Vec<WorkflowRunCommitPacket>,
}

#[cfg(test)]
mod native_graph_persistence_tests {
    use super::*;

    #[test]
    fn native_graph_persistence_roundtrip_preserves_two_documents_and_legacy_graph() {
        let state = AppState::new().unwrap();
        let path = std::env::temp_dir().join(format!(
            "native_graph_persistence_{}.spprj",
            uuid::Uuid::new_v4()
        ));
        let service = ProjectService::new(&state);
        service
            .create_project("Native Graphs", path.to_str().unwrap())
            .unwrap();
        let documents = serde_json::json!([
            {
                "version": 1, "id": "native-1", "name": "Native Trend",
                "datasetId": "missing-dataset", "xColumnId": "column-x", "yColumnId": "column-y",
                "showMean": true, "xMode": "time", "rawMode": "pointsLine",
                "camera": { "xMin": 1.0, "xMax": 3.0, "yMin": -2.0, "yMax": 4.0 }
            },
            {
                "version": 1, "id": "native-2", "name": "Native Scatter",
                "datasetId": "missing-dataset", "xColumnId": null, "yColumnId": null,
                "showMean": false, "xMode": "auto", "rawMode": "scatter", "camera": null
            }
        ]);
        let folders = serde_json::json!({"native-1": "Graphs", "native-2": "Graphs/Nested"});
        let legacy = serde_json::json!([{"id": "legacy-1", "name": "Legacy Graph", "graphType": "line", "custom": {"retained": true}}]);
        let request: SaveProjectRequest = serde_json::from_value(serde_json::json!({
            "history": [{"kind": "edit"}], "snapshots": [], "reports": [], "tabulates": [],
            "graphBuilders": legacy, "graphBuildersNew": documents, "graphNewFolders": folders,
            "folders": ["Graphs", "Graphs/Nested"], "tableFolders": {}, "graphFolders": {},
            "reportFolders": {}, "tabulateFolders": {}
        }))
        .unwrap();
        service.save_project(request.clone(), None).unwrap();
        let saved_bytes = std::fs::read(&path).unwrap();
        let mut invalid_request = request;
        invalid_request.graph_builders_new[0]["version"] = serde_json::json!(2);
        assert!(service.save_project(invalid_request, None).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), saved_bytes);
        let reopened_state = AppState::new().unwrap();
        let reopened = ProjectService::new(&reopened_state)
            .open_project(path.to_str().unwrap(), None)
            .unwrap();
        let result = serde_json::to_value(reopened).unwrap();
        assert_eq!(result["graphBuildersNew"], documents);
        assert_eq!(result["graphNewFolders"], folders);
        assert_eq!(result["graphBuilders"], legacy);
        assert_eq!(result["history"], serde_json::json!([{"kind": "edit"}]));
        std::fs::remove_file(path).unwrap();
    }
}

const SPPRJ_VERSION: &str = "4.0.0";
const SPPRJ_MAJOR_VERSION: u32 = 4;

#[cfg(any(test, feature = "perf-harness"))]
pub(crate) fn seed_save_project(
    state: &AppState,
    rows: usize,
    columns: usize,
) -> Result<String, AppError> {
    let archive_path = std::env::temp_dir().join(format!(
        "stats_playground_save_current_{}.spprj",
        uuid::Uuid::new_v4()
    ));
    let archive_path_string = archive_path.to_string_lossy().to_string();

    ProjectService::new(state).create_project("Save Current Baseline", &archive_path_string)?;
    state
        .db
        .lock()
        .map_err(|e| AppError::Database(e.to_string()))?
        .seed_benchmark_table(
            "save-current-baseline",
            "Save Current Baseline",
            rows,
            columns,
        )?;

    Ok(archive_path_string)
}

#[cfg(any(test, feature = "perf-harness"))]
pub(crate) fn seed_project_persistence_stress_project(
    state: &AppState,
    rows: usize,
    string_bytes: usize,
) -> Result<String, AppError> {
    let archive_path = std::env::temp_dir().join(format!(
        "stats_playground_save_current_{}.spprj",
        uuid::Uuid::new_v4()
    ));
    let archive_path_string = archive_path.to_string_lossy().to_string();

    ProjectService::new(state)
        .create_project("Project Persistence String Stress", &archive_path_string)?;
    state
        .db
        .lock()
        .map_err(|error| AppError::Database(error.to_string()))?
        .seed_project_persistence_stress_table("save-current-baseline", rows, string_bytes)?;

    Ok(archive_path_string)
}

impl<'a> ProjectService<'a> {
    pub fn new(state: &'a AppState) -> Self {
        Self { state }
    }

    pub fn open_project_v5(&self,file_path:&str,read_only:bool) -> Result<crate::models::project_persistence::ProjectOpenSummary,AppError> {
        crate::services::project_native_service::NativeProjectService::new(self.state).open(std::path::Path::new(file_path),read_only)
    }

    /// Initialize a new in-memory project (no file on disk)
    pub fn init_project(&self) -> Result<ProjectInfo, AppError> {
        self.state.reset_db()?;

        let now = chrono_now();
        let project = ProjectInfo {
            name: "Untitled Project".to_string(),
            file_path: String::new(),
            created_at: now,
        };

        let mut proj = self
            .state
            .project
            .write()
            .map_err(|e| AppError::Database(e.to_string()))?;
        *proj = Some(project.clone());

        Ok(project)
    }

    /// Create a new project at the specified path. Writes an empty archive to
    /// disk so the file exists for subsequent saves.
    pub fn create_project(&self, name: &str, file_path: &str) -> Result<ProjectInfo, AppError> {
        self.state.reset_db()?;

        let now = chrono_now();
        let project = ProjectInfo {
            name: name.to_string(),
            file_path: file_path.to_string(),
            created_at: now.clone(),
        };

        let empty_folders: std::collections::HashMap<String, String> =
            std::collections::HashMap::new();
        let bundle = spprj_archive::build_bundle(
            name.to_string(),
            SPPRJ_VERSION.to_string(),
            now,
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            &empty_folders,
            &empty_folders,
            &empty_folders,
            &empty_folders,
            &empty_folders,
            &empty_folders,
            &empty_folders,
            Vec::new(),
            Vec::new(),
        )?;
        spprj_archive::write_project_archive(&bundle, file_path)?;

        let mut proj = self
            .state
            .project
            .write()
            .map_err(|e| AppError::Database(e.to_string()))?;
        *proj = Some(project.clone());

        Ok(project)
    }

    /// Open an existing `.spprj` file. Auto-detects the new ZIP container vs
    /// the legacy single-file JSON format.
    pub fn open_project(
        &self,
        file_path: &str,
        progress_cb: Option<&dyn Fn(usize, usize, &str, usize, usize)>,
    ) -> Result<OpenProjectResult, AppError> {
        self.state.save_coordinator.ensure_legacy_project()?;
        let open_started = std::time::Instant::now();
        let archive_started = std::time::Instant::now();
        let mut archive = spprj_archive::OpenProjectArchive::open(file_path)?;
        let (
            requires_migration,
            document_name_migrations,
            dataset_name_migrations,
            dataset_filter_migration_conflicts,
        ) = {
            let bundle = &mut archive.bundle;
            if is_future_project_format(&bundle.manifest.version) {
                return Err(AppError::InvalidParam(format!(
                    "Unsupported project format version: {}",
                    bundle.manifest.version
                )));
            }
            let filter_migration = spprj_archive::migrate_legacy_graph_filters(
                &bundle.manifest.dataset_filters,
                &mut bundle.graphs,
            )?;
            bundle.manifest.dataset_filters = filter_migration.dataset_filters;
            let graph_requires_migration = spprj_archive::refresh_project_lineage_graph(bundle)?;
            let requires_migration = requires_archive_migration(&bundle.manifest.version)
                || graph_requires_migration
                || filter_migration.changed;
            let document_name_migrations = if requires_migration {
                normalize_visible_document_names(bundle)
            } else {
                Vec::new()
            };
            let dataset_name_migrations = document_name_migrations
                .iter()
                .filter(|migration| migration.kind == "table")
                .map(|migration| DatasetNameMigration {
                    dataset_id: migration.id.clone(),
                    old_name: migration.old_name.clone(),
                    new_name: migration.new_name.clone(),
                })
                .collect();
            (
                requires_migration,
                document_name_migrations,
                dataset_name_migrations,
                filter_migration.conflicts,
            )
        };
        let archive_read_parse_ms = archive_started.elapsed().as_millis();

        let recovery_entries = self
            .state
            .workflow_run_journal
            .lock()
            .map_err(|error| AppError::Database(error.to_string()))?
            .values()
            .filter(|entry| entry.project_path == file_path)
            .cloned()
            .collect::<Vec<_>>();
        let mut recovered_workflow_packets = recovery_entries
            .iter()
            .filter_map(|entry| entry.packet.clone())
            .collect::<Vec<_>>();
        recovered_workflow_packets.sort_by(|left, right| {
            left.run
                .completed_at
                .cmp(&right.run.completed_at)
                .then_with(|| left.run.id.cmp(&right.run.id))
        });
        let recovered_table_ids = recovered_workflow_packets
            .iter()
            .flat_map(|packet| {
                let document_ids = packet
                    .documents
                    .iter()
                    .map(|document| document_commit_id(document).to_string())
                    .collect::<std::collections::HashSet<_>>();
                packet
                    .run
                    .output_bindings
                    .iter()
                    .filter(move |binding| !document_ids.contains(&binding.artifact_document_id))
                    .map(|binding| binding.artifact_document_id.clone())
            })
            .collect::<std::collections::HashSet<_>>();
        let recovered_tables = recovered_table_ids
            .iter()
            .map(|table_id| self.compose_table_doc(table_id))
            .collect::<Result<Vec<_>, AppError>>()?;
        {
            let engine = self
                .state
                .db
                .lock()
                .map_err(|error| AppError::Database(error.to_string()))?;
            for entry in &recovery_entries {
                for staging_id in &entry.staging_ids {
                    let _ = engine.delete_dataset(staging_id);
                }
            }
        }

        let staged_state = AppState::new()?;
        let total = archive.bundle.tables.len();
        let table_restore_started = std::time::Instant::now();
        let mut table_restore_detail = OpenTableRestorePerfMetrics::default();
        {
            let staged_service = ProjectService::new(&staged_state);
            let mut staged_table_sink = StagedProjectTableSink {
                state: &staged_state,
                progress: progress_cb,
                table_index: 0,
                table_total: total,
                perf_metrics: &mut table_restore_detail,
            };
            archive.restore_tables(&mut staged_table_sink)?;
            for doc in &recovered_tables {
                let _ = staged_state
                    .db
                    .lock()
                    .map_err(|error| AppError::Database(error.to_string()))?
                    .delete_dataset(&doc.id);
                staged_service.restore_table_doc(doc)?;
            }
        }
        let table_restore_ms = table_restore_started.elapsed().as_millis();
        let bundle = archive.bundle;
        {
            {
                let db = staged_state
                    .db
                    .lock()
                    .map_err(|error| AppError::Database(error.to_string()))?;
                let mut generations = bundle
                    .manifest
                    .dataset_generations
                    .clone()
                    .unwrap_or_default();
                if bundle.manifest.dataset_generations.is_none() {
                    if let Some(history_timeline) = &bundle.history_timeline {
                        for cursor in &history_timeline.metadata.datasets {
                            generations
                                .insert(cursor.dataset_id.clone(), cursor.current_generation);
                        }
                    } else if let Some(delta_history) = &bundle.delta_history {
                        for change_set in &delta_history.metadata.change_sets {
                            let restored_generation = db
                                .get_dataset_generation(&change_set.dataset_id)
                                .map_err(|_| {
                                    AppError::FileIO(format!(
                                        "Delta history references unknown dataset {}",
                                        change_set.dataset_id
                                    ))
                                })?;
                            let required_generation = change_set
                                .generation
                                .max(change_set.before_generation)
                                .max(change_set.after_generation)
                                .max(restored_generation);
                            generations
                                .entry(change_set.dataset_id.clone())
                                .and_modify(|generation| {
                                    *generation = (*generation).max(required_generation)
                                })
                                .or_insert(required_generation);
                        }
                    }
                }
                for (dataset_id, generation) in &generations {
                    db.get_dataset_meta(dataset_id).map_err(|_| {
                        AppError::FileIO(format!(
                            "Project generation references unknown dataset {dataset_id}"
                        ))
                    })?;
                    db.conn().execute(
                        "UPDATE _meta_datasets SET generation = ? WHERE id = ?",
                        duckdb::params![generation, dataset_id],
                    )?;
                    db.rebuild_natural_anchors(dataset_id, *generation)?;
                }
            }
            if let Some(delta_history) = &bundle.delta_history {
                let mut temporary_snapshots = Vec::with_capacity(delta_history.snapshots.len());
                let mut restore_snapshots = Vec::with_capacity(delta_history.snapshots.len());
                for (descriptor, bytes) in &delta_history.snapshots {
                    let mut file = tempfile::Builder::new()
                        .prefix(".statsplayground-open-history-")
                        .suffix(".parquet")
                        .tempfile()?;
                    file.write_all(bytes)?;
                    file.as_file_mut().sync_all()?;
                    restore_snapshots.push((descriptor.clone(), file.path().to_path_buf()));
                    temporary_snapshots.push(file);
                }
                staged_state
                    .db
                    .lock()
                    .map_err(|error| AppError::Database(error.to_string()))?
                    .restore_delta_history(&delta_history.metadata, &restore_snapshots)?;
                drop(temporary_snapshots);
            }
            if let Some(history_timeline) = &bundle.history_timeline {
                let parent = std::path::Path::new(file_path).parent().ok_or_else(|| {
                    AppError::FileIO("Project archive has no parent directory".into())
                })?;
                let mut temporary_snapshots = Vec::with_capacity(history_timeline.snapshots.len());
                let mut restore_snapshots = Vec::with_capacity(history_timeline.snapshots.len());
                for (change_set_id, descriptor, bytes) in &history_timeline.snapshots {
                    let mut file = tempfile::Builder::new()
                        .prefix(".statsplayground-open-history-v2-")
                        .suffix(".parquet")
                        .tempfile_in(parent)?;
                    file.write_all(bytes)?;
                    file.as_file_mut().sync_all()?;
                    restore_snapshots.push((
                        change_set_id.clone(),
                        descriptor.clone(),
                        file.path().to_path_buf(),
                    ));
                    temporary_snapshots.push(file);
                }
                staged_state
                    .db
                    .lock()
                    .map_err(|error| AppError::Database(error.to_string()))?
                    .restore_unified_history(&history_timeline.metadata, &restore_snapshots)?;
                drop(temporary_snapshots);
            }
        }

        let project = ProjectInfo {
            name: bundle.manifest.name.clone(),
            file_path: file_path.to_string(),
            created_at: bundle.manifest.created_at.clone(),
        };

        let table_folders = match &bundle.manifest.table_folders {
            Some(assignments) => assignments.clone(),
            None => derive_folders_from_entries(&bundle.manifest.tables, "tables"),
        };
        let graph_folders = match &bundle.manifest.graph_folders {
            Some(assignments) => assignments.clone(),
            None => derive_folders_from_entries(&bundle.manifest.graphs, "graphs"),
        };
        let fit_y_by_x_folders = bundle.manifest.fit_y_by_x_folders.clone();
        let fit_model_folders = bundle.manifest.fit_model_folders.clone();
        let distribution_folders = bundle.manifest.distribution_folders.clone();
        let analysis_folders = bundle.manifest.analysis_folders.clone();
        let tabulate_folders = bundle.manifest.tabulate_folders.clone();
        let folders = bundle.manifest.folders.clone();
        let workflows = bundle.workflows.clone();
        let logical_folders = bundle.manifest.logical_folders.clone();
        let workflow_runs = bundle.manifest.workflow_runs.clone();
        let lineage_graph = bundle.manifest.lineage_graph.clone();

        // Re-pack graph docs into the opaque JSON shape the frontend
        // understands. The body map stored on disk no longer carries named
        // keys (they live on GraphDoc itself to avoid duplicate JSON keys),
        // so re-inject `id` / `name`. Folder is intentionally NOT injected
        // into the body — it flows via the separate `graphFolders` map.
        let graph_builders = bundle
            .graphs
            .into_iter()
            .map(|mut g| {
                g.body
                    .insert("id".to_string(), serde_json::Value::String(g.id.clone()));
                if !g.name.is_empty() {
                    g.body.insert(
                        "name".to_string(),
                        serde_json::Value::String(g.name.clone()),
                    );
                }
                serde_json::Value::Object(g.body)
            })
            .collect();

        let retained_change_sets = {
            let db = staged_state
                .db
                .lock()
                .map_err(|error| AppError::Database(error.to_string()))?;
            db.conn()
                .prepare("SELECT id, dataset_id, generation FROM _history_change_sets")?
                .query_map([], |row| Ok((row.get(0)?, (row.get(1)?, row.get(2)?))))?
                .collect::<Result<std::collections::HashMap<_, _>, _>>()?
        };
        let restored_history = reconcile_archived_history(bundle.history, &retained_change_sets);
        let history_current_idx = archived_history_current_idx(
            &restored_history,
            bundle
                .history_timeline
                .as_ref()
                .map(|timeline| &timeline.metadata),
        )?;
        let staged_db = staged_state
            .db
            .into_inner()
            .map_err(|e| AppError::Database(e.to_string()))?;
        let staged_navigation = staged_state
            .table_navigation
            .into_inner()
            .map_err(|e| AppError::Database(e.to_string()))?;
        let staged_tabulate = staged_state
            .tabulate_sessions
            .into_inner()
            .map_err(|e| AppError::Database(e.to_string()))?;
        let staged_display = staged_state
            .column_display
            .into_inner()
            .map_err(|e| AppError::Database(e.to_string()))?;
        let mut live_db = self
            .state
            .db
            .lock()
            .map_err(|e| AppError::Database(e.to_string()))?;
        let mut live_navigation = self
            .state
            .table_navigation
            .write()
            .map_err(|e| AppError::Database(e.to_string()))?;
        let mut live_tabulate = self
            .state
            .tabulate_sessions
            .write()
            .map_err(|e| AppError::Database(e.to_string()))?;
        let mut live_display = self
            .state
            .column_display
            .lock()
            .map_err(|e| AppError::Database(e.to_string()))?;
        let mut live_project = self
            .state
            .project
            .write()
            .map_err(|e| AppError::Database(e.to_string()))?;
        live_tabulate.shutdown()?;
        live_db.replace_temporary(staged_db)?;
        *live_navigation = staged_navigation;
        *live_tabulate = staged_tabulate;
        *live_display = staged_display;
        *live_project = Some(project.clone());
        self.state
            .graph_new_epoch
            .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        self.state.msa_emp_shift.invalidate()?;
        if let Some(cb) = &progress_cb {
            cb(total, total, "完成", 0, 0);
        }

        let total_ms = open_started.elapsed().as_millis();
        notify_open_perf_observer(OpenPerfMetrics {
            total_ms,
            archive_read_parse_ms,
            table_restore_ms,
            finalize_ms: total_ms
                .saturating_sub(archive_read_parse_ms)
                .saturating_sub(table_restore_ms),
            table_restore_detail,
        });

        Ok(OpenProjectResult {
            project,
            history: restored_history,
            history_current_idx,
            snapshots: bundle.snapshots,
            graph_builders,
            graph_builders_new: bundle.graph_builders_new,
            graph_new_folders: bundle.manifest.graph_new_folders,
            fit_y_by_x: bundle.fit_y_by_x,
            fit_models: bundle.fit_models,
            reports: bundle.reports,
            distributions: bundle.distributions,
            analyses: bundle.analyses,
            tabulates: bundle.tabulates,
            folders,
            table_folders,
            graph_folders,
            fit_y_by_x_folders,
            fit_model_folders,
            report_folders: bundle.manifest.report_folders,
            distribution_folders,
            analysis_folders,
            document_name_migrations,
            dataset_name_migrations,
            requires_migration,
            dataset_filters: bundle.manifest.dataset_filters.clone(),
            dataset_filter_migration_conflicts,
            tabulate_folders,
            workflows,
            logical_folders,
            workflow_runs,
            lineage_graph,
            table_transforms: bundle.table_transforms,
            table_transform_bindings: bundle.manifest.table_transform_bindings,
            recovered_workflow_packets,
        })
    }

    /// Save the current project state to disk as a ZIP archive using the
    /// streaming writer pipeline.
    pub fn save_project(
        &self,
        request: SaveProjectRequest,
        progress_cb: Option<&SaveProgressCallback<'_>>,
    ) -> Result<ProjectInfo, AppError> {
        self.save_project_with_write_impl(
            request,
            progress_cb,
            |snapshot, destination_path, progress_cb, save_guard| {
                let writer = StreamingProjectWriter::new(self.state, save_guard);
                writer.write(snapshot, destination_path, progress_cb)
            },
        )
    }

    fn save_project_with_write_impl<F>(
        &self,
        request: SaveProjectRequest,
        progress_cb: Option<&SaveProgressCallback<'_>>,
        write_impl: F,
    ) -> Result<ProjectInfo, AppError>
    where
        F: FnOnce(
            &SaveSnapshot,
            &std::path::Path,
            Option<&SaveProgressCallback<'_>>,
            &crate::services::save_coordinator::SaveGuard<'_>,
        ) -> Result<SaveWriteResult, AppError>,
    {
        self.state.save_coordinator.ensure_legacy_project()?;
        let save_guard = self.state.save_coordinator.begin_save()?;
        self.state.save_coordinator.ensure_legacy_project()?;

        let current_project = self
            .state
            .project
            .read()
            .map_err(|e| AppError::Database(e.to_string()))?
            .clone()
            .ok_or_else(|| AppError::InvalidParam("No project is open".into()))?;

        let destination_path_string = request
            .file_path
            .clone()
            .unwrap_or_else(|| current_project.file_path.clone());
        if destination_path_string.is_empty() {
            return Err(AppError::InvalidParam("Project has no file path".into()));
        }

        let snapshot = self.capture_save_snapshot(current_project.clone(), request.clone())?;
        write_impl(
            &snapshot,
            &snapshot.destination_path,
            progress_cb,
            &save_guard,
        )?;

        let mut project_guard = self
            .state
            .project
            .write()
            .map_err(|e| AppError::Database(e.to_string()))?;
        let project = project_guard
            .as_mut()
            .ok_or_else(|| AppError::InvalidParam("No project is open".into()))?;

        if request.file_path.is_some() {
            project.file_path = snapshot.destination_path.to_string_lossy().to_string();
            project.name = snapshot.destination_name;
        }

        Ok(project.clone())
    }

    fn capture_save_snapshot(
        &self,
        current_project: ProjectInfo,
        request: SaveProjectRequest,
    ) -> Result<SaveSnapshot, AppError> {
        let destination_path_string = request
            .file_path
            .clone()
            .unwrap_or_else(|| current_project.file_path.clone());
        let destination_path = std::path::PathBuf::from(destination_path_string);
        let destination_name = if request.file_path.is_some() {
            destination_path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .map(|stem| stem.to_string())
                .unwrap_or_else(|| current_project.name.clone())
        } else {
            current_project.name.clone()
        };

        let (datasets, dataset_generations) = {
            let db = self
                .state
                .db
                .lock()
                .map_err(|e| AppError::Database(e.to_string()))?;
            let datasets = db.list_datasets()?;
            let mut dataset_generations = std::collections::HashMap::with_capacity(datasets.len());
            for dataset in &datasets {
                dataset_generations
                    .insert(dataset.id.clone(), db.get_dataset_generation(&dataset.id)?);
            }
            (datasets, dataset_generations)
        };
        let column_display = self
            .state
            .column_display
            .lock()
            .map_err(|e| AppError::Database(e.to_string()))?
            .clone();

        Ok(SaveSnapshot {
            current_project,
            destination_path,
            destination_name,
            datasets,
            dataset_generations,
            column_display,
            request,
        })
    }

    /// Get current project info
    pub fn get_current_project(&self) -> Result<Option<ProjectInfo>, AppError> {
        let proj = self
            .state
            .project
            .read()
            .map_err(|e| AppError::Database(e.to_string()))?;
        Ok(proj.clone())
    }

    // ------------------------------------------------------------------
    // Per-dataset compose / restore — used by both project save/load AND
    // the standalone export/import commands. Centralizing these here keeps
    // the on-disk shape of a `.sptb` file in lock-step with what's stored
    // inside the project archive.
    // ------------------------------------------------------------------

    /// Build a `TableDoc` snapshot of a single dataset from the live DB +
    /// in-memory display props.
    pub fn compose_table_doc(&self, dataset_id: &str) -> Result<TableDoc, AppError> {
        let native=self.state.project_database.read().map_err(|error|AppError::Database(error.to_string()))?.is_some();
        let db = self
            .state
            .db
            .lock()
            .map_err(|e| AppError::Database(e.to_string()))?;
        let display=if native {crate::services::project_column_settings::read(&db,dataset_id)?}else {
            self.state.column_display.lock().map_err(|error|AppError::Database(error.to_string()))?.get(dataset_id).cloned().unwrap_or_default()
        };

        let meta = db.get_dataset_meta(dataset_id)?;
        let table_name = format!("dataset_{}", dataset_id.replace('-', "_"));
        let archive_columns = db.get_archive_column_plans(dataset_id)?;
        let columns = project_archive_table_columns(
            &archive_columns,
            Some(display.as_slice()),
        );

        // SELECT _row_id + every visible column. _row_id stays at index 0 in
        // the saved row arrays so restore can write it back verbatim.
        let select_cols = std::iter::once("\"_row_id\"".to_string())
            .chain(
                archive_columns
                    .iter()
                    .map(|column| archive_export_expression(&column.name, &column.sql_type)),
            )
            .collect::<Vec<_>>()
            .join(", ");
        let order=if native {format!("{}, \"_row_id\"",crate::engine::duckdb_engine::NATURAL_ORDER_SQL)}else{"\"_row_id\"".into()};
        let query = format!(
            "SELECT {} FROM \"{}\" ORDER BY {order}",
            select_cols, table_name
        );
        let mut stmt = db.conn().prepare(&query)?;
        let total_cols = 1 + archive_columns.len();

        let mut rows: Vec<Vec<serde_json::Value>> = Vec::new();
        let mut result_rows = stmt.query([])?;
        while let Some(row) = result_rows.next()? {
            let mut row_values = Vec::with_capacity(total_cols);
            let row_id: DuckValue = row.get(0)?;
            row_values.push(archive_cell_to_json(&row_id, "BIGINT")?);
            for (column_index, column) in columns.iter().enumerate() {
                let value: DuckValue = row.get(column_index + 1)?;
                row_values.push(archive_cell_to_json(&value, &column.col_type)?);
            }
            rows.push(row_values);
        }

        Ok(TableDoc {
            id: dataset_id.to_string(),
            name: meta.name,
            source_type: meta.source_type,
            version: "3".to_string(),
            columns,
            rows,
        })
    }

    /// Insert (or skip if already present) a `TableDoc` into the live DB and
    /// register its column display props. Returns the dataset id actually used
    /// (caller may want a fresh id when importing — see `import_table`).
    pub fn restore_table_doc(&self, doc: &TableDoc) -> Result<String, AppError> {
        self.restore_table_doc_with_progress(doc, None)
    }

    pub fn restore_table_doc_with_progress(
        &self,
        doc: &TableDoc,
        progress_cb: Option<&dyn Fn(usize, usize)>,
    ) -> Result<String, AppError> {
        let header = StreamedTableHeader {
            id: doc.id.clone(),
            name: doc.name.clone(),
            source_type: doc.source_type.clone(),
            version: doc.version.clone(),
            columns: doc.columns.clone(),
        };
        let mut session = ProjectTableRestoreSession::begin(
            self.state,
            header,
            Some(doc.rows.len()),
            progress_cb,
        )?;
        for rows in doc.rows.chunks(5_000) {
            if let Err(error) = session.append_rows(rows) {
                return Err(session.abort(error));
            }
        }
        session.finish()
    }

    // ------------------------------------------------------------------
    // Standalone .sptb / .spgh IO — for "share / export single table",
    // "import a .sptb into the current project", etc.
    // ------------------------------------------------------------------

    fn require_standalone_table_export(&self,dataset_ids:&[String])->Result<(),AppError>{
        let active=self.state.project_database.read().map_err(|e|AppError::Database(e.to_string()))?.clone();
        if let Some(database)=active {
            database.with_reader(database.epoch(),|engine|{
                let topology=super::project_topology::read_topology(engine,database.epoch())?;
                for id in dataset_ids {
                    let scope=topology.preview(id,crate::models::project_topology::ProjectActionScope::Component)?;
                    if scope.table_ids.len()!=1||!scope.transform_ids.is_empty()||!scope.owned_document_ids.is_empty(){return Err(AppError::InvalidParam("project_table_export_requires_group".into()));}
                }Ok(())
            })?;
        }Ok(())
    }

    /// Export a standalone table; linked native objects use a complete group file.
    pub fn export_table(&self, dataset_id: &str, file_path: &str) -> Result<(), AppError> {
        self.require_standalone_table_export(&[dataset_id.to_string()])?;
        let doc = self.compose_table_doc(dataset_id)?;
        spprj_archive::write_table_file(&doc, file_path)
    }

    /// Export multiple datasets as `.sptb` files packaged into a ZIP archive.
    /// Each entry in `archive_paths` maps a dataset id to the `.sptb` file's
    /// path inside the zip (the `.sptb` extension is added automatically and
    /// duplicates are auto-suffixed with ` (2)`, ` (3)`, …). Datasets not
    /// present in the map fall back to the dataset's plain name at the zip
    /// root. Per issue #7 the `.sptb` body itself carries no folder info —
    /// the folder is encoded purely by the file's path inside the zip.
    pub fn export_tables_sptb_zip(
        &self,
        dataset_ids: &[String],
        archive_paths: &std::collections::HashMap<String, String>,
        output_path: &str,
    ) -> Result<(), AppError> {
        use std::io::Write;

        if dataset_ids.is_empty() {
            return Err(AppError::InvalidParam("没有可导出的数据表".to_string()));
        }
        self.require_standalone_table_export(dataset_ids)?;
        let file = std::fs::File::create(output_path)?;
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let mut used: std::collections::HashSet<String> = std::collections::HashSet::new();

        for id in dataset_ids {
            // Skip silently if the id no longer exists rather than aborting
            // the whole export — a half-stale UI list shouldn't lose the
            // rest of the bundle.
            let doc = match self.compose_table_doc(id) {
                Ok(d) => d,
                Err(_) => continue,
            };
            let bytes =
                serde_json::to_vec_pretty(&doc).map_err(|e| AppError::FileIO(e.to_string()))?;
            let raw = archive_paths
                .get(id)
                .cloned()
                .unwrap_or_else(|| doc.name.clone());
            let safe = sanitize_zip_path(&raw);
            let entry = dedupe_zip_path(&safe, "sptb", &mut used);
            zip.start_file(&entry, options)
                .map_err(|e| AppError::FileIO(e.to_string()))?;
            zip.write_all(&bytes)
                .map_err(|e| AppError::FileIO(e.to_string()))?;
        }
        zip.finish().map_err(|e| AppError::FileIO(e.to_string()))?;
        Ok(())
    }

    /// Import a `.sptb` file from disk into the current project. Always
    /// allocates a fresh dataset id to avoid colliding with anything already
    /// loaded; returns the new id. Per issue #7 the `.sptb` body carries no
    /// folder info — the caller decides where to place the imported table
    /// (defaults to project root).
    pub fn import_table(&self, file_path: &str) -> Result<String, AppError> {
        let mut doc = spprj_archive::read_table_file(file_path)?;
        doc = remap_imported_table_doc(&doc)?;
        let new_id = doc.id.clone();
        self.restore_table_doc(&doc)?;
        Ok(new_id)
    }

    /// Read a `.spgh` file off disk and return its body as the same opaque
    /// JSON shape the frontend uses for graph_builders. `id` and `name` are
    /// re-injected into the body for frontend convenience; folder is NOT
    /// (the imported graph lands wherever the caller decides).
    pub fn import_graph(&self, file_path: &str) -> Result<serde_json::Value, AppError> {
        let doc = spprj_archive::read_graph_file(file_path)?;
        let mut body = doc.body;
        body.insert("id".to_string(), serde_json::Value::String(doc.id));
        if !doc.name.is_empty() {
            body.insert("name".to_string(), serde_json::Value::String(doc.name));
        }
        Ok(serde_json::Value::Object(body))
    }

    pub fn export_table_transform(
        &self,
        definition: &TableTransformDefinition,
        file_path: &str,
    ) -> Result<(), AppError> {
        spprj_archive::write_table_transform_file(definition, file_path)
    }

    pub fn import_table_transform(
        &self,
        file_path: &str,
    ) -> Result<ImportedTableTransform, AppError> {
        let mut definition = spprj_archive::read_table_transform_file(file_path)?;
        definition.id = uuid::Uuid::new_v4().to_string();
        definition.output.table_document_id = uuid::Uuid::new_v4().to_string();
        let binding = TableTransformProjectBinding {
            definition_id: definition.id.clone(),
            definition_revision: definition.revision,
            inputs: Vec::new(),
            output_generation: 0,
        };
        Ok(ImportedTableTransform {
            definition,
            binding,
        })
    }
}

// ----------------------------------------------------------------------------
// Helpers
// ----------------------------------------------------------------------------

fn quote_identifier(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

pub(crate) fn table_doc_is_v3(version: &str) -> bool {
    version.split('.').next() == Some("3")
}

pub(crate) fn table_doc_to_archive_column_plans(
    doc: &TableDoc,
    validated_calculated_columns_by_id: Option<
        &std::collections::HashMap<String, ArchivedCalculatedColumn>,
    >,
) -> Result<Vec<ArchiveColumnPlan>, AppError> {
    doc.columns
        .iter()
        .map(|column| {
            let column_id = column.column_id.clone().ok_or_else(|| {
                AppError::InvalidParam("V3 table columns must include a column id".into())
            })?;
            let calculated = validated_calculated_columns_by_id
                .and_then(|calculated_columns_by_id| {
                    calculated_columns_by_id.get(&column_id).cloned()
                })
                .or_else(|| column.calculated.clone());
            Ok(ArchiveColumnPlan {
                column_id,
                name: column.name.clone(),
                sql_type: column.col_type.clone(),
                calculated,
            })
        })
        .collect()
}

pub(crate) fn remap_imported_table_doc(doc: &TableDoc) -> Result<TableDoc, AppError> {
    let new_dataset_id = uuid::Uuid::new_v4().to_string();
    if !table_doc_is_v3(&doc.version) {
        let mut remapped = doc.clone();
        remapped.id = new_dataset_id;
        return Ok(remapped);
    }

    let validation = spprj_archive::validate_table_doc_structure(doc)?;

    let column_id_map = doc
        .columns
        .iter()
        .map(|column| {
            let source_column_id = column.column_id.as_ref().ok_or_else(|| {
                AppError::InvalidParam("V3 table columns must include a column id".into())
            })?;
            Ok((source_column_id.clone(), uuid::Uuid::new_v4().to_string()))
        })
        .collect::<Result<std::collections::HashMap<_, _>, AppError>>()?;

    let columns = doc
        .columns
        .iter()
        .map(|column| {
            let source_column_id = column.column_id.as_ref().ok_or_else(|| {
                AppError::InvalidParam("V3 table columns must include a column id".into())
            })?;
            let target_column_id = column_id_map.get(source_column_id).ok_or_else(|| {
                AppError::InvalidParam(format!(
                    "missing remap target for column id {source_column_id}"
                ))
            })?;
            let calculated = match validation.calculated_columns_by_id.get(source_column_id) {
                Some(ArchivedCalculatedColumn::Ready { definition, .. }) => {
                    if definition.schema_version != "1" {
                        return Err(AppError::InvalidParam(format!(
                            "ready calculated column uses unsupported schema {}",
                            definition.schema_version
                        )));
                    }
                    Some(ArchivedCalculatedColumn::Ready {
                        definition: remap_definition(
                            definition,
                            uuid::Uuid::new_v4().to_string(),
                            target_column_id.clone(),
                            &column_id_map,
                        )
                        .map_err(|diagnostic| {
                            AppError::InvalidParam(format!(
                                "failed to remap imported calculated column: {}: {}",
                                diagnostic.code, diagnostic.message
                            ))
                        })?,
                        state: ArchivedCalculatedColumnState::default(),
                    })
                }
                Some(ArchivedCalculatedColumn::Preserved { definition }) => {
                    return Err(AppError::InvalidParam(format!(
                        "cannot safely remap preserved calculated column schema {} during import",
                        definition.schema_version
                    )));
                }
                None => None,
            };
            Ok(TableColumn {
                column_id: Some(target_column_id.clone()),
                name: column.name.clone(),
                col_type: column.col_type.clone(),
                width: column.width,
                format: column.format.clone(),
                extras: column.extras.clone(),
                calculated,
            })
        })
        .collect::<Result<Vec<_>, AppError>>()?;

    let remapped = TableDoc {
        id: new_dataset_id,
        name: doc.name.clone(),
        source_type: doc.source_type.clone(),
        version: doc.version.clone(),
        columns,
        rows: doc.rows.clone(),
    };
    spprj_archive::validate_table_doc_structure(&remapped)?;
    Ok(remapped)
}

pub(crate) fn json_to_duckdb_param(
    value: &serde_json::Value,
    decode_v2_tag: bool,
    column_type: Option<&str>,
) -> Result<DuckValue, AppError> {
    match value {
        serde_json::Value::Null => Ok(DuckValue::Null),
        serde_json::Value::Bool(value) => Ok(DuckValue::Boolean(*value)),
        serde_json::Value::Number(value) => {
            if let Some(value) = value.as_i64() {
                Ok(DuckValue::BigInt(value))
            } else if let Some(value) = value.as_u64() {
                Ok(DuckValue::UBigInt(value))
            } else {
                Ok(DuckValue::Double(value.as_f64().unwrap_or_default()))
            }
        }
        serde_json::Value::String(value) => archive_string_param(value, column_type),
        serde_json::Value::Object(object) if decode_v2_tag && object.len() == 1 => {
            if let Some(value) = object
                .get("$duckdbValue")
                .and_then(serde_json::Value::as_str)
            {
                archive_string_param(value, column_type)
            } else {
                Ok(DuckValue::Text(value.to_string()))
            }
        }
        serde_json::Value::Array(_) | serde_json::Value::Object(_) => {
            Ok(DuckValue::Text(value.to_string()))
        }
    }
}

fn archive_string_param(value: &str, column_type: Option<&str>) -> Result<DuckValue, AppError> {
    if column_type.is_some_and(|column_type| column_type.trim().eq_ignore_ascii_case("BLOB")) {
        if !value.len().is_multiple_of(2) {
            return Err(AppError::InvalidParam(
                "archived BLOB hex has odd length".into(),
            ));
        }
        let bytes = (0..value.len())
            .step_by(2)
            .map(|index| {
                u8::from_str_radix(&value[index..index + 2], 16).map_err(|_| {
                    AppError::InvalidParam("archived BLOB contains invalid hex".into())
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(DuckValue::Blob(bytes))
    } else {
        Ok(DuckValue::Text(value.to_string()))
    }
}

/// Convert a list of opaque graph-builder JSON objects (frontend shape) into
/// `GraphDoc`s suitable for the archive. Ensures every doc has a stable id
/// and preserves the display name so the writer can place files at the right
/// paths inside the archive. Folder routing is handled OUT-OF-BAND via the
/// `graph_folders` map (issue #7) — any legacy in-body `folder` field is
/// silently stripped by `lift_graph_meta`.
fn compose_graph_docs(raw: Vec<serde_json::Value>) -> Vec<GraphDoc> {
    raw.into_iter()
        .enumerate()
        .map(|(idx, value)| {
            let (id, name, body) = lift_graph_meta(value);
            let id = if id.is_empty() {
                format!("graph_{}", idx)
            } else {
                id
            };
            GraphDoc {
                id,
                name,
                version: "1".to_string(),
                body,
            }
        })
        .collect()
}

/// Pull `id` (or `builderId`) and `name` out of an opaque graph-builder
/// object. id / name / version / folder are *removed* from the returned body
/// so the GraphDoc that flattens it won't emit duplicate JSON keys on
/// serialization, and so legacy in-body folder hints can never override the
/// path-derived folder.
fn lift_graph_meta(
    raw: serde_json::Value,
) -> (String, String, serde_json::Map<String, serde_json::Value>) {
    let mut map = match raw {
        serde_json::Value::Object(m) => m,
        _ => serde_json::Map::new(),
    };
    let id = map
        .remove("id")
        .and_then(|v| v.as_str().map(String::from))
        .or_else(|| {
            map.remove("builderId")
                .and_then(|v| v.as_str().map(String::from))
        })
        .unwrap_or_default();
    let name = map
        .remove("name")
        .and_then(|v| v.as_str().map(String::from))
        .unwrap_or_default();
    map.remove("version");
    map.remove("folder"); // issue #7: folder lives only on archive paths.
    (id, name, map)
}

fn derive_folders_from_entries<T>(
    entries: &[T],
    container_prefix: &str,
) -> std::collections::HashMap<String, String>
where
    T: EntryFolderRef,
{
    let mut folders = std::collections::HashMap::new();
    for entry in entries {
        if let Some(folder) = folder_from_entry_path(entry.file(), container_prefix) {
            folders.insert(entry.id().to_string(), folder);
        }
    }
    folders
}

fn folder_from_entry_path(file: &str, container_prefix: &str) -> Option<String> {
    let parent = spprj_archive::parent_folder(file)?;
    if parent == container_prefix {
        None
    } else if parent.starts_with(&format!("{}/", container_prefix)) {
        let stripped = &parent[container_prefix.len() + 1..];
        if stripped.is_empty() {
            None
        } else {
            Some(stripped.to_string())
        }
    } else if parent.is_empty() {
        None
    } else {
        Some(parent)
    }
}

trait EntryFolderRef {
    fn id(&self) -> &str;
    fn file(&self) -> &str;
}

impl EntryFolderRef for spprj_archive::TableEntryRef {
    fn id(&self) -> &str {
        &self.id
    }
    fn file(&self) -> &str {
        &self.file
    }
}

impl EntryFolderRef for spprj_archive::GraphEntryRef {
    fn id(&self) -> &str {
        &self.id
    }
    fn file(&self) -> &str {
        &self.file
    }
}

fn chrono_now() -> String {
    // Simple UTC timestamp without chrono dependency
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| format!("{}", d.as_secs()))
        .unwrap_or_default()
}

// Mark the bundle type as used: `ProjectBundle` is constructed exclusively via
// `spprj_archive::build_bundle` and consumed by `write_project_archive` /
// `read_project_file`, so it's referenced here only to silence dead-code
// analysis when the export commands are pruned by feature flags.
#[allow(dead_code)]
fn _bundle_compile_check(_b: ProjectBundle) {}

/// Sanitize a path destined for a ZIP archive. Forward slashes are kept as
/// folder separators; per-segment characters illegal on Windows are replaced
/// with `_`; leading/trailing dots and whitespace are trimmed per segment.
fn sanitize_zip_path(raw: &str) -> String {
    let parts: Vec<String> = raw
        .split('/')
        .map(|seg| {
            seg.replace(['\\', ':', '*', '?', '"', '<', '>', '|'], "_")
                .trim()
                .trim_matches('.')
                .to_string()
        })
        .filter(|s| !s.is_empty())
        .collect();
    if parts.is_empty() {
        "Untitled".to_string()
    } else {
        parts.join("/")
    }
}

/// Suffix `base.ext` with ` (2)`, ` (3)`, … until unique within `used`.
fn dedupe_zip_path(base: &str, ext: &str, used: &mut std::collections::HashSet<String>) -> String {
    let mut candidate = format!("{}.{}", base, ext);
    let mut n = 2;
    while used.contains(&candidate) {
        candidate = format!("{} ({}).{}", base, n, ext);
        n += 1;
    }
    used.insert(candidate.clone());
    candidate
}

const FORBIDDEN_NAME_CHARS: &[char] = &['/', '\\', ':', '*', '?', '"', '<', '>', '|'];

const WINDOWS_RESERVED_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

fn requires_archive_migration(version: &str) -> bool {
    version
        .split('.')
        .next()
        .and_then(|major| major.parse::<u32>().ok())
        .map(|major| major < SPPRJ_MAJOR_VERSION)
        .unwrap_or(true)
}

pub(crate) fn is_future_project_format(version: &str) -> bool {
    version
        .split('.')
        .next()
        .and_then(|major| major.parse::<u32>().ok())
        .map(|major| major > SPPRJ_MAJOR_VERSION)
        .unwrap_or(false)
}

fn sanitize_portable_basename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|ch| {
            if ch.is_control() || FORBIDDEN_NAME_CHARS.contains(&ch) {
                '_'
            } else {
                ch
            }
        })
        .collect();
    cleaned
        .trim_matches(|ch: char| ch.is_whitespace() || ch == '.')
        .to_string()
}

fn normalize_legacy_basename(name: &str, fallback: &str) -> String {
    let fallback_name = sanitize_portable_basename(fallback);
    let mut base = sanitize_portable_basename(name);
    if base.is_empty() {
        base = if fallback_name.is_empty() {
            "Untitled".to_string()
        } else {
            fallback_name
        };
    }

    let stem_upper = base
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    if WINDOWS_RESERVED_NAMES.contains(&stem_upper.as_str()) {
        base.push('_');
    }
    base
}

fn allocate_case_insensitive_name(
    requested_name: &str,
    fallback_id: &str,
    used_names: &mut std::collections::HashSet<String>,
) -> String {
    let base = normalize_legacy_basename(requested_name, fallback_id);
    let mut suffix = 1usize;
    loop {
        let candidate = if suffix == 1 {
            base.clone()
        } else {
            format!("{}-{}", base, suffix)
        };
        let key = candidate.to_ascii_lowercase();
        if used_names.insert(key) {
            return candidate;
        }
        suffix = suffix.saturating_add(1);
    }
}

fn value_id(value: &serde_json::Value, fallback_prefix: &str, index: usize) -> String {
    value
        .get("id")
        .and_then(serde_json::Value::as_str)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("{}-{}", fallback_prefix, index + 1))
}

fn value_name_or_id(value: &serde_json::Value, fallback_id: &str) -> String {
    value
        .get("name")
        .and_then(serde_json::Value::as_str)
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| fallback_id.to_string())
}

fn set_object_name(value: &mut serde_json::Value, new_name: &str) {
    if let Some(map) = value.as_object_mut() {
        map.insert(
            "name".to_string(),
            serde_json::Value::String(new_name.to_string()),
        );
    }
}

pub(crate) fn formula_archive_inconsistent(message: impl Into<String>) -> AppError {
    AppError::InvalidParam(format!("formula_archive_inconsistent:{}", message.into()))
}

pub(crate) fn validate_restored_ready_calculated_columns(
    db: &DuckDbEngine,
    doc: &TableDoc,
    calculated_columns_by_id: &std::collections::HashMap<String, ArchivedCalculatedColumn>,
) -> Result<(), AppError> {
    let ready_definitions_by_output = calculated_columns_by_id
        .values()
        .filter_map(
            |calculated| match (calculated.ready_definition(), calculated.ready_state()) {
                (Some(definition), Some(state))
                    if state.status == CalculatedColumnStatus::Ready =>
                {
                    Some(definition)
                }
                _ => None,
            },
        )
        .map(|definition| (definition.output_column_id.clone(), definition.clone()))
        .collect::<std::collections::BTreeMap<_, _>>();
    if ready_definitions_by_output.is_empty() {
        return Ok(());
    }

    let ordered_output_ids = topological_calculated_outputs(&ready_definitions_by_output);
    let table_name =
        DuckDbEngine::quote_identifier(&format!("dataset_{}", doc.id.replace('-', "_")));
    let current_columns = db.get_user_column_descriptors(&doc.id)?;
    if current_columns.len() != doc.columns.len() {
        return Err(formula_archive_inconsistent(format!(
            "restored schema column count mismatch for dataset {}",
            doc.id
        )));
    }
    let columns_by_archive_id =
        doc.columns
            .iter()
            .zip(current_columns.iter())
            .map(|(archived_column, restored_column)| {
                let column_id = archived_column.column_id.clone().ok_or_else(|| {
                    formula_archive_inconsistent("validated V3 column id is missing")
                })?;
                Ok((column_id, restored_column))
            })
            .collect::<Result<std::collections::HashMap<_, _>, AppError>>()?;
    let sql_columns = doc
        .columns
        .iter()
        .zip(current_columns.iter())
        .map(|(archived_column, restored_column)| {
            Ok(FormulaSqlColumn {
                column_id: archived_column.column_id.clone().ok_or_else(|| {
                    formula_archive_inconsistent("validated V3 column id is missing")
                })?,
                sql_type: restored_column.sql_type.clone(),
                physical_name: restored_column.name.clone(),
            })
        })
        .collect::<Result<Vec<_>, AppError>>()?;

    for output_column_id in ordered_output_ids {
        let definition = ready_definitions_by_output
            .get(&output_column_id)
            .ok_or_else(|| {
                formula_archive_inconsistent(format!(
                    "missing ready definition for output column {output_column_id}"
                ))
            })?;
        let output_column = columns_by_archive_id
            .get(&output_column_id)
            .ok_or_else(|| {
                formula_archive_inconsistent(format!(
                    "definition {} output column {} is missing from the restored schema",
                    definition.formula_id, output_column_id
                ))
            })?;
        validate_restored_calculated_column_type(output_column, definition)?;

        let typed_expression = typed_expression_from_definition(definition)?;
        let compiled = compile_formula_sql(&typed_expression, &sql_columns).map_err(|error| {
            formula_archive_inconsistent(format!(
                "definition {} could not compile during restore: {:?}",
                definition.formula_id, error
            ))
        })?;
        let output_identifier = DuckDbEngine::quote_identifier(&output_column.name);
        let mismatch_count: i64 = db.conn().query_row(
            &format!(
                "SELECT COUNT(*) FROM {table_name} WHERE {output_identifier} IS DISTINCT FROM {}",
                compiled.value_sql
            ),
            [],
            |row| row.get(0),
        )?;
        if mismatch_count > 0 {
            return Err(formula_archive_inconsistent(format!(
                "definition {} materialized values differ from the archived formula for {} row(s)",
                definition.formula_id, mismatch_count
            )));
        }

        db.conn().execute(
            &format!(
                "UPDATE {table_name} SET {output_identifier} = {}",
                compiled.value_sql
            ),
            [],
        )?;
    }

    Ok(())
}

fn validate_restored_calculated_column_type(
    output_column: &UserColumnDescriptor,
    definition: &CalculatedColumnDefinitionV1,
) -> Result<(), AppError> {
    let expected_sql_type =
        sql_type_for_output(&definition.inferred_output_type).ok_or_else(|| {
            formula_archive_inconsistent(format!(
                "definition {} uses unsupported output type {} during restore",
                definition.formula_id,
                definition.inferred_output_type.as_str()
            ))
        })?;
    if output_column
        .sql_type
        .eq_ignore_ascii_case(expected_sql_type)
    {
        return Ok(());
    }

    Err(formula_archive_inconsistent(format!(
        "definition {} output type mismatch: expected {}, found {}",
        definition.formula_id, expected_sql_type, output_column.sql_type
    )))
}

fn typed_expression_from_definition(
    definition: &CalculatedColumnDefinitionV1,
) -> Result<TypedCalculatedExpression, AppError> {
    let output_type = match definition.inferred_output_type {
        CalculatedOutputTypeV1::Boolean => TypedCalculatedOutput::Boolean,
        CalculatedOutputTypeV1::Continuous => TypedCalculatedOutput::Double,
        CalculatedOutputTypeV1::Integer => TypedCalculatedOutput::BigInt,
        CalculatedOutputTypeV1::Null => TypedCalculatedOutput::Null,
        CalculatedOutputTypeV1::Text | CalculatedOutputTypeV1::Unknown => {
            return Err(formula_archive_inconsistent(format!(
                "definition {} uses unsupported output type {} during restore",
                definition.formula_id,
                definition.inferred_output_type.as_str()
            )));
        }
    };
    if definition.fingerprint != definition_fingerprint(definition) {
        return Err(formula_archive_inconsistent(format!(
            "definition {} fingerprint does not match its canonical form",
            definition.formula_id
        )));
    }

    Ok(TypedCalculatedExpression {
        expression: definition.expression.clone(),
        output_type,
    })
}

fn sql_type_for_output(output_type: &CalculatedOutputTypeV1) -> Option<&'static str> {
    match output_type {
        CalculatedOutputTypeV1::Boolean => Some("BOOLEAN"),
        CalculatedOutputTypeV1::Integer => Some("BIGINT"),
        CalculatedOutputTypeV1::Continuous | CalculatedOutputTypeV1::Null => Some("DOUBLE"),
        CalculatedOutputTypeV1::Text | CalculatedOutputTypeV1::Unknown => None,
    }
}

fn topological_calculated_outputs(
    definitions_by_output: &std::collections::BTreeMap<String, CalculatedColumnDefinitionV1>,
) -> Vec<String> {
    fn visit(
        output_id: &str,
        definitions_by_output: &std::collections::BTreeMap<String, CalculatedColumnDefinitionV1>,
        seen: &mut std::collections::HashSet<String>,
        ordered: &mut Vec<String>,
    ) {
        if !seen.insert(output_id.to_string()) {
            return;
        }
        if let Some(definition) = definitions_by_output.get(output_id) {
            for dependency_column_id in &definition.dependency_column_ids {
                if definitions_by_output.contains_key(dependency_column_id) {
                    visit(dependency_column_id, definitions_by_output, seen, ordered);
                }
            }
        }
        ordered.push(output_id.to_string());
    }

    let mut seen = std::collections::HashSet::new();
    let mut ordered = Vec::new();
    for output_id in definitions_by_output.keys() {
        visit(output_id, definitions_by_output, &mut seen, &mut ordered);
    }
    ordered
}

pub(crate) fn normalize_visible_document_names(bundle: &mut ProjectBundle) -> Vec<DocumentNameMigration> {
    let mut migrations = Vec::new();

    let mut table_names = std::collections::HashSet::new();
    for table in &mut bundle.tables {
        let old_name = table.name.clone();
        let new_name = allocate_case_insensitive_name(&old_name, &table.id, &mut table_names);
        if new_name != old_name {
            table.name = new_name.clone();
            migrations.push(DocumentNameMigration {
                id: table.id.clone(),
                kind: "table".to_string(),
                old_name,
                new_name,
            });
        }
    }

    let mut graph_names = std::collections::HashSet::new();
    for graph in &mut bundle.graphs {
        let old_name = graph.name.clone();
        let new_name = allocate_case_insensitive_name(&old_name, &graph.id, &mut graph_names);
        if new_name != old_name {
            graph.name = new_name.clone();
            migrations.push(DocumentNameMigration {
                id: graph.id.clone(),
                kind: "graph".to_string(),
                old_name,
                new_name,
            });
        }
    }

    let mut active_spf_names = std::collections::HashSet::new();
    for (index, fit) in bundle.fit_y_by_x.iter_mut().enumerate() {
        let fit_id = value_id(fit, "fitYByX", index);
        let old_name = value_name_or_id(fit, &fit_id);
        let new_name = allocate_case_insensitive_name(&old_name, &fit_id, &mut active_spf_names);
        if new_name != old_name {
            set_object_name(fit, &new_name);
            migrations.push(DocumentNameMigration {
                id: fit_id,
                kind: "fitYByX".to_string(),
                old_name,
                new_name,
            });
        }
    }
    for (index, tabulate) in bundle.tabulates.iter_mut().enumerate() {
        let tabulate_id = value_id(tabulate, "tabulate", index);
        let old_name = value_name_or_id(tabulate, &tabulate_id);
        let new_name =
            allocate_case_insensitive_name(&old_name, &tabulate_id, &mut active_spf_names);
        if new_name != old_name {
            set_object_name(tabulate, &new_name);
            migrations.push(DocumentNameMigration {
                id: tabulate_id,
                kind: "tabulate".to_string(),
                old_name,
                new_name,
            });
        }
    }

    let mut snapshot_names = std::collections::HashSet::new();
    for (index, snapshot) in bundle.snapshots.iter_mut().enumerate() {
        let snapshot_id = value_id(snapshot, "snapshot", index);
        let old_name = value_name_or_id(snapshot, &snapshot_id);
        let new_name = allocate_case_insensitive_name(&old_name, &snapshot_id, &mut snapshot_names);
        if new_name != old_name {
            set_object_name(snapshot, &new_name);
            migrations.push(DocumentNameMigration {
                id: snapshot_id,
                kind: "snapshot".to_string(),
                old_name,
                new_name,
            });
        }
    }

    migrations
}

#[cfg(test)]
fn normalize_duplicate_dataset_names(docs: &mut [TableDoc]) -> Vec<DatasetNameMigration> {
    let mut used_names: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut migrations = Vec::new();

    for doc in docs.iter_mut() {
        let old_name = doc.name.clone();
        let new_name = allocate_case_insensitive_name(&old_name, &doc.id, &mut used_names);
        if new_name != old_name {
            doc.name = new_name.clone();
            migrations.push(DatasetNameMigration {
                dataset_id: doc.id.clone(),
                old_name,
                new_name,
            });
        }
    }

    migrations
}

#[cfg(test)]
mod tests {
    use super::{
        buffered_compatibility_table_count, folder_from_entry_path,
        normalize_duplicate_dataset_names, reconcile_archived_history,
        reset_streaming_table_reader_counters, streamed_table_count, with_open_perf_observer,
        OpenPerfMetrics, ProjectService,
    };
    use crate::engine::duckdb_engine::NATURAL_ORDER_SQL;
    use crate::error::AppError;
    use crate::models::calculated_column::{
        definition_fingerprint, expression_dependency_ids, ArchivedCalculatedColumn,
        ArchivedCalculatedColumnState, CalculatedBinaryOperatorV1, CalculatedColumnDefinitionV1,
        CalculatedExpressionV1, CalculatedNumber, CalculatedOutputTypeV1,
    };
    use crate::models::project::ProjectInfo;
    use crate::models::save::SaveProjectRequest;
    use crate::models::table::{ColumnDisplayProps, ColumnFormatInfo};
    use crate::models::table::{CreateTableFromRowsRequest, TableNavigationRequest};
    use crate::models::tabulate::{StatisticKind, TabulateSessionRequest, TabulateStatistic};
    use crate::services::data_service::DataService;
    use crate::services::project_table_restore::{
        completed_append_count, reset_completed_append_count,
    };
    use crate::services::spprj_archive::{
        self, GraphEntryRef, ProjectManifest, TableColumn, TableDoc, TableEntryRef,
    };
    use crate::services::table_transform_domain::TableTransformDefinition;
    use crate::state::AppState;
    use std::cell::RefCell;
    use std::collections::{BTreeMap, BTreeSet, HashMap};
    use std::io::{Read, Write};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    #[test]
    fn open_perf_observer_is_removed_during_panic_unwinding() {
        let calls = Arc::new(AtomicUsize::new(0));
        let observer_calls = Arc::clone(&calls);

        let panic = std::panic::catch_unwind(|| {
            with_open_perf_observer(
                move |_| {
                    observer_calls.fetch_add(1, Ordering::SeqCst);
                },
                || panic!("observer scope panic"),
            );
        });

        assert!(panic.is_err());
        super::notify_open_perf_observer(OpenPerfMetrics::default());
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn nested_open_perf_observer_restores_outer_observer() {
        let outer_calls = Arc::new(AtomicUsize::new(0));
        let inner_calls = Arc::new(AtomicUsize::new(0));
        let outer_observer_calls = Arc::clone(&outer_calls);
        let inner_observer_calls = Arc::clone(&inner_calls);

        with_open_perf_observer(
            move |_| {
                outer_observer_calls.fetch_add(1, Ordering::SeqCst);
            },
            || {
                with_open_perf_observer(
                    move |_| {
                        inner_observer_calls.fetch_add(1, Ordering::SeqCst);
                    },
                    || super::notify_open_perf_observer(OpenPerfMetrics::default()),
                );
                super::notify_open_perf_observer(OpenPerfMetrics::default());
            },
        );
        super::notify_open_perf_observer(OpenPerfMetrics::default());

        assert_eq!(inner_calls.load(Ordering::SeqCst), 1);
        assert_eq!(outer_calls.load(Ordering::SeqCst), 1);
    }

    fn source_between(source: &str, start: &str, end: &str) -> String {
        let start_idx = source
            .find(start)
            .unwrap_or_else(|| panic!("missing start marker: {start}"));
        let rest = &source[start_idx..];
        let end_idx = rest
            .find(end)
            .unwrap_or_else(|| panic!("missing end marker: {end}"));
        rest[..end_idx].to_string()
    }

    fn table_doc(id: &str, name: &str) -> TableDoc {
        TableDoc {
            id: id.into(),
            name: name.into(),
            source_type: "manual".into(),
            version: "1".into(),
            columns: vec![],
            rows: vec![],
        }
    }

    fn save_request(
        file_path: Option<String>,
        history: Vec<serde_json::Value>,
        snapshots: Vec<serde_json::Value>,
        graph_builders: Vec<serde_json::Value>,
        fit_y_by_x: Vec<serde_json::Value>,
        reports: Vec<serde_json::Value>,
        analyses: Vec<serde_json::Value>,
        tabulates: Vec<serde_json::Value>,
        folders: Vec<String>,
        table_folders: HashMap<String, String>,
        graph_folders: HashMap<String, String>,
        fit_y_by_x_folders: HashMap<String, String>,
        report_folders: HashMap<String, String>,
        analysis_folders: HashMap<String, String>,
        tabulate_folders: HashMap<String, String>,
    ) -> SaveProjectRequest {
        SaveProjectRequest {
            file_path,
            graph_builders_new: Vec::new(),
            graph_new_folders: HashMap::new(),
            history,
            snapshots,
            graph_builders,
            fit_y_by_x,
            fit_models: Vec::new(),
            reports,
            distributions: Vec::new(),
            analyses,
            tabulates,
            folders,
            table_folders,
            graph_folders,
            fit_y_by_x_folders,
            fit_model_folders: HashMap::new(),
            report_folders,
            distribution_folders: HashMap::new(),
            analysis_folders,
            tabulate_folders,
            dataset_filters: HashMap::new(),
            workflows: Vec::new(),
            logical_folders: Vec::new(),
            workflow_runs: Vec::new(),
            table_transforms: Vec::new(),
            table_transform_bindings: Vec::new(),
        }
    }

    fn empty_save_request(file_path: Option<String>) -> SaveProjectRequest {
        save_request(
            file_path,
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            HashMap::new(),
            HashMap::new(),
            HashMap::new(),
            HashMap::new(),
            HashMap::new(),
            HashMap::new(),
        )
    }

    fn save_named_project_fixture(
        dataset_id: &str,
        rows: usize,
        columns: usize,
    ) -> tempfile::TempPath {
        let state = AppState::new().unwrap();
        let path = tempfile::NamedTempFile::new().unwrap().into_temp_path();
        state
            .db
            .lock()
            .unwrap()
            .seed_benchmark_table(dataset_id, "Fixture Table", rows, columns)
            .unwrap();
        *state.project.write().unwrap() = Some(ProjectInfo {
            name: "Fixture Project".into(),
            file_path: path.to_string_lossy().into_owned(),
            created_at: "2026-09-21T00:00:00Z".into(),
        });
        ProjectService::new(&state)
            .save_project(
                empty_save_request(Some(path.to_string_lossy().into_owned())),
                None,
            )
            .unwrap();
        path
    }

    fn save_project_fixture(rows: usize, columns: usize) -> tempfile::TempPath {
        save_named_project_fixture("fixture-table", rows, columns)
    }

    fn rows_first_v4_project() -> tempfile::TempPath {
        let path = save_named_project_fixture("table-1", 2, 1);
        rewrite_project_entries(
            &path,
            |name, bytes| {
                if !name.ends_with(".sptb") {
                    return bytes;
                }
                let doc: TableDoc = serde_json::from_slice(&bytes).unwrap();
                format!(
                    r#"{{"rows":{},"id":{},"name":{},"sourceType":{},"version":{},"columns":{}}}"#,
                    serde_json::to_string(&doc.rows).unwrap(),
                    serde_json::to_string(&doc.id).unwrap(),
                    serde_json::to_string(&doc.name).unwrap(),
                    serde_json::to_string(&doc.source_type).unwrap(),
                    serde_json::to_string(&doc.version).unwrap(),
                    serde_json::to_string(&doc.columns).unwrap(),
                )
                .into_bytes()
            },
            Vec::new(),
        );
        path
    }

    fn seeded_live_project() -> AppState {
        let state = AppState::new().unwrap();
        state
            .db
            .lock()
            .unwrap()
            .seed_benchmark_table("live-table", "Live Table", 10, 2)
            .unwrap();
        *state.project.write().unwrap() = Some(ProjectInfo {
            name: "Live Project".into(),
            file_path: "live-project.spprj".into(),
            created_at: "2026-09-20T00:00:00Z".into(),
        });
        state
    }

    fn v4_project_with_duplicate_row_id_after_first_batch() -> tempfile::TempPath {
        let path = save_named_project_fixture("rejected-table", 5_002, 1);
        rewrite_project_entries(
            &path,
            |name, bytes| {
                if !name.ends_with(".sptb") {
                    return bytes;
                }
                let mut doc: TableDoc = serde_json::from_slice(&bytes).unwrap();
                doc.columns[0].col_type = "VARCHAR".into();
                let large_value = "x".repeat(1_024);
                for row in &mut doc.rows {
                    row[1] = serde_json::Value::String(large_value.clone());
                }
                doc.rows[5_001][0] = serde_json::json!(1);
                serde_json::to_vec(&doc).unwrap()
            },
            Vec::new(),
        );
        path
    }

    fn dataset_row_count(state: &AppState, dataset_id: &str) -> i64 {
        state
            .db
            .lock()
            .unwrap()
            .get_dataset_meta(dataset_id)
            .unwrap()
            .row_count
    }

    fn assert_live_project_unchanged(state: &AppState) {
        let project = state.project.read().unwrap().clone().unwrap();
        assert_eq!(project.name, "Live Project");
        assert_eq!(project.file_path, "live-project.spprj");
        assert_eq!(project.created_at, "2026-09-20T00:00:00Z");

        let db = state.db.lock().unwrap();
        let datasets = db.list_datasets().unwrap();
        assert_eq!(
            datasets
                .iter()
                .map(|dataset| dataset.id.as_str())
                .collect::<Vec<_>>(),
            vec!["live-table"]
        );
        assert_eq!(datasets[0].row_count, 10);
        let values = db
            .conn()
            .query_row(
                "SELECT first(value_1 ORDER BY _row_id), last(value_1 ORDER BY _row_id) \
                 FROM dataset_live_table",
                [],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
            )
            .unwrap();
        assert_eq!(values, (1, 10));
    }

    #[test]
    fn open_project_streams_canonical_v4_tables() {
        let path = save_project_fixture(12_000, 6);
        reset_streaming_table_reader_counters();
        let state = AppState::new().unwrap();

        ProjectService::new(&state)
            .open_project(path.to_str().unwrap(), None)
            .unwrap();

        assert_eq!(dataset_row_count(&state, "fixture-table"), 12_000);
        assert_eq!(streamed_table_count(), 1);
        assert_eq!(buffered_compatibility_table_count(), 0);
    }

    #[test]
    fn open_project_rebinds_navigation_readers_to_restored_database() {
        let path = save_project_fixture(750, 2);
        let state = AppState::new().unwrap();

        ProjectService::new(&state)
            .open_project(path.to_str().unwrap(), None)
            .unwrap();

        let service = DataService::new(&state);
        let meta = state
            .db
            .lock()
            .unwrap()
            .get_dataset_meta("fixture-table")
            .unwrap();
        let column_ids = service
            .get_column_descriptors("fixture-table")
            .unwrap()
            .into_iter()
            .map(|column| column.column_id)
            .collect();
        let result = service
            .query_table_navigation_window(&TableNavigationRequest {
                version: 1,
                request_id: "post-open-row-501".into(),
                dataset_id: "fixture-table".into(),
                generation: meta.generation,
                start: 500,
                count: 1,
                column_ids,
                sort: None,
                filters: Vec::new(),
                session_id: None,
                include_transport_diagnostics: false,
            })
            .unwrap();

        assert_eq!(result.start, 500);
        assert_eq!(result.rows.len(), 1);
        assert_eq!(result.rows[0][0], serde_json::json!(501));
    }

    #[test]
    fn open_project_rebinds_tabulate_sessions_to_restored_database() {
        let path = save_project_fixture(10, 2);
        let state = AppState::new().unwrap();

        ProjectService::new(&state)
            .open_project(path.to_str().unwrap(), None)
            .unwrap();

        let generation = state
            .db
            .lock()
            .unwrap()
            .get_dataset_generation("fixture-table")
            .unwrap();
        let tabulate = state.tabulate_sessions.read().unwrap().clone();
        let status = tabulate
            .prepare(&TabulateSessionRequest {
                dataset_id: "fixture-table".into(),
                source_generation: generation,
                row_fields: vec!["value_1".into()],
                column_fields: Vec::new(),
                statistics: vec![TabulateStatistic {
                    id: "count".into(),
                    field: "value_2".into(),
                    kind: StatisticKind::Count,
                    quantile: None,
                }],
                include_row_totals: false,
                include_column_totals: false,
            })
            .unwrap();

        assert_eq!(status.source_generation, generation);
    }

    #[test]
    fn open_project_advances_graph_runtime_epoch() {
        let path = save_project_fixture(1, 1);
        let state = AppState::new().unwrap();
        let previous_epoch = state.graph_new_epoch.load(Ordering::Acquire);

        ProjectService::new(&state)
            .open_project(path.to_str().unwrap(), None)
            .unwrap();

        assert_eq!(
            state.graph_new_epoch.load(Ordering::Acquire),
            previous_epoch + 1
        );
    }

    #[test]
    fn open_project_uses_buffered_compatibility_for_rows_first_table() {
        let path = rows_first_v4_project();
        reset_streaming_table_reader_counters();
        let state = AppState::new().unwrap();

        ProjectService::new(&state)
            .open_project(path.to_str().unwrap(), None)
            .unwrap();

        assert_eq!(dataset_row_count(&state, "table-1"), 2);
        assert_eq!(streamed_table_count(), 0);
        assert_eq!(buffered_compatibility_table_count(), 1);
    }

    #[test]
    fn streamed_open_failure_preserves_live_project() {
        let state = seeded_live_project();
        let rejected = v4_project_with_duplicate_row_id_after_first_batch();
        reset_completed_append_count();

        let error = match ProjectService::new(&state).open_project(rejected.to_str().unwrap(), None)
        {
            Ok(_) => panic!("duplicate row ID should reject project open"),
            Err(error) => error,
        };

        assert!(matches!(error, AppError::InvalidParam(_)));
        assert!(
            completed_append_count() >= 1,
            "at least one bounded append must complete before rejection"
        );
        assert_live_project_unchanged(&state);
    }

    fn rewrite_project_manifest(path: &std::path::Path, edit: impl FnOnce(&mut serde_json::Value)) {
        let file = std::fs::File::open(path).unwrap();
        let mut archive = zip::ZipArchive::new(file).unwrap();
        let mut entries = Vec::with_capacity(archive.len());
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).unwrap();
            let name = entry.name().to_string();
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            entries.push((name, bytes));
        }
        drop(archive);

        let mut edit = Some(edit);
        let file = std::fs::File::create(path).unwrap();
        let mut writer = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, mut bytes) in entries {
            if name == "manifest.json" {
                let mut manifest: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
                edit.take().unwrap()(&mut manifest);
                bytes = serde_json::to_vec(&manifest).unwrap();
            }
            writer.start_file(name, options).unwrap();
            writer.write_all(&bytes).unwrap();
        }
        writer.finish().unwrap();
    }

    fn rewrite_project_entries(
        path: &std::path::Path,
        mut edit: impl FnMut(&str, Vec<u8>) -> Vec<u8>,
        additions: Vec<(String, Vec<u8>)>,
    ) {
        let file = std::fs::File::open(path).unwrap();
        let mut archive = zip::ZipArchive::new(file).unwrap();
        let mut entries = Vec::with_capacity(archive.len());
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).unwrap();
            let name = entry.name().to_string();
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            entries.push((name, bytes));
        }
        drop(archive);

        let file = std::fs::File::create(path).unwrap();
        let mut writer = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, bytes) in entries {
            writer.start_file(&name, options).unwrap();
            writer.write_all(&edit(&name, bytes)).unwrap();
        }
        for (name, bytes) in additions {
            writer.start_file(name, options).unwrap();
            writer.write_all(&bytes).unwrap();
        }
        writer.finish().unwrap();
    }

    fn read_project_json_entry(path: &std::path::Path, name: &str) -> serde_json::Value {
        let file = std::fs::File::open(path).unwrap();
        let mut archive = zip::ZipArchive::new(file).unwrap();
        let mut entry = archive.by_name(name).unwrap();
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).unwrap();
        serde_json::from_slice(&bytes).unwrap()
    }

    fn replace_canonical_history_keys_with_legacy_numbers(bytes: Vec<u8>) -> Vec<u8> {
        let mut json = String::from_utf8(bytes).unwrap();
        for value in [
            "18446744073709551616",
            "-170141183460469231731687303715884105728",
            "170141183460469231731687303715884105727",
        ] {
            let canonical = format!(":\"{value}\"");
            assert!(json.contains(&canonical), "missing canonical key {value}");
            json = json.replace(&canonical, &format!(":{value}"));
        }
        json.into_bytes()
    }

    #[test]
    fn delta_history_archive_round_trips_row_and_column_replay() {
        let path = std::env::current_dir().unwrap().join(format!(
            ".task5-delta-history-{}.spprj",
            uuid::Uuid::new_v4()
        ));
        let path_string = path.to_string_lossy().to_string();
        let state = AppState::new().unwrap();
        let service = ProjectService::new(&state);
        service
            .create_project("History".into(), &path_string)
            .unwrap();
        let (row_change_set, column_change_set) = {
            let db = state.db.lock().unwrap();
            db.seed_benchmark_table("archive-history", "Archive History", 4, 2)
                .unwrap();
            let row = crate::services::table_delta_mutation::delete_rows_compact(
                &db,
                "archive-history",
                &[2],
                0,
            )
            .unwrap();
            let column = db.get_user_column_descriptors("archive-history").unwrap()[0].clone();
            let column = crate::services::table_delta_mutation::delete_columns_compact(
                &db,
                "archive-history",
                &[column],
                1,
            )
            .unwrap();
            (row.change_set_id, column.change_set_id)
        };
        let mut request = empty_save_request(None);
        request.history = vec![
            serde_json::json!({"action": {"kind": "changeSet", "changeSetId": column_change_set}}),
            serde_json::json!({"action": {"kind": "changeSet", "changeSetId": row_change_set}}),
        ];
        service.save_project(request, None).unwrap();

        let reopened_state = AppState::new().unwrap();
        let result = ProjectService::new(&reopened_state)
            .open_project(&path_string, None)
            .unwrap();
        assert_eq!(result.history.len(), 2);
        let db = reopened_state.db.lock().unwrap();
        db.apply_change_set(&column_change_set, true).unwrap();
        db.apply_change_set(&row_change_set, true).unwrap();
        assert_eq!(db.get_dataset_meta("archive-history").unwrap().row_count, 4);
        assert_eq!(db.get_user_columns("archive-history").unwrap().len(), 2);
        db.apply_change_set(&row_change_set, false).unwrap();
        db.apply_change_set(&column_change_set, false).unwrap();
        assert_eq!(db.get_dataset_meta("archive-history").unwrap().row_count, 3);
        assert_eq!(db.get_user_columns("archive-history").unwrap().len(), 1);

        drop(db);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn unified_history_archive_round_trips_interleaved_delta_and_legacy_replay() {
        let path = std::env::current_dir().unwrap().join(format!(
            ".task5-unified-history-{}.spprj",
            uuid::Uuid::new_v4()
        ));
        let path_string = path.to_string_lossy().to_string();
        let state = AppState::new().unwrap();
        let service = ProjectService::new(&state);
        service
            .create_project("Unified History".into(), &path_string)
            .unwrap();
        let (row_id, legacy_id, column_id) = {
            let db = state.db.lock().unwrap();
            db.seed_benchmark_table("unified-archive", "Unified Archive", 4, 2)
                .unwrap();
            let row = crate::services::table_delta_mutation::delete_rows_compact(
                &db,
                "unified-archive",
                &[2],
                0,
            )
            .unwrap();
            let legacy = db
                .paste_at_position_with_change_set(
                    "unified-archive",
                    0,
                    0,
                    &[vec!["19".into()]],
                    None,
                    &["DOUBLE".into()],
                    Some(1),
                )
                .unwrap();
            let column = db.get_user_column_descriptors("unified-archive").unwrap()[0].clone();
            let column = crate::services::table_delta_mutation::delete_columns_compact(
                &db,
                "unified-archive",
                &[column],
                2,
            )
            .unwrap();
            (row.change_set_id, legacy, column.change_set_id)
        };
        state
            .db
            .lock()
            .unwrap()
            .apply_change_set(&column_id, true)
            .unwrap();
        let mut request = empty_save_request(None);
        request.history = vec![
            serde_json::json!({"action": {"kind": "changeSet", "changeSetId": column_id}}),
            serde_json::json!({"action": {"kind": "changeSet", "changeSetId": legacy_id}}),
            serde_json::json!({"action": {"kind": "changeSet", "changeSetId": row_id}}),
        ];
        service.save_project(request, None).unwrap();

        let reopened_state = AppState::new().unwrap();
        let opened = ProjectService::new(&reopened_state)
            .open_project(&path_string, None)
            .unwrap();
        assert_eq!(opened.history_current_idx, 1);
        let db = reopened_state.db.lock().unwrap();
        db.apply_change_set(&legacy_id, true).unwrap();
        db.apply_change_set(&row_id, true).unwrap();
        assert_eq!(db.get_dataset_meta("unified-archive").unwrap().row_count, 4);
        assert_eq!(db.get_user_columns("unified-archive").unwrap().len(), 2);
        db.apply_change_set(&row_id, false).unwrap();
        db.apply_change_set(&legacy_id, false).unwrap();
        db.apply_change_set(&column_id, false).unwrap();
        assert_eq!(db.get_dataset_meta("unified-archive").unwrap().row_count, 3);
        assert_eq!(db.get_user_columns("unified-archive").unwrap().len(), 1);

        drop(db);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn unified_history_archive_reopens_gapped_partial_cursor_at_first_unapplied_before_schema() {
        let path = std::env::current_dir().unwrap().join(format!(
            ".task5-gapped-cursor-{}.spprj",
            uuid::Uuid::new_v4()
        ));
        let path_string = path.to_string_lossy().to_string();
        let state = AppState::new().unwrap();
        let service = ProjectService::new(&state);
        service
            .create_project("Gapped Cursor".into(), &path_string)
            .unwrap();
        let (first_id, pruned_id, last_id) = {
            let db = state.db.lock().unwrap();
            db.seed_benchmark_table("gapped-cursor", "Gapped Cursor", 3, 1)
                .unwrap();
            let first = crate::services::table_delta_mutation::add_rows_compact(
                &db,
                "gapped-cursor",
                1,
                None,
                0,
            )
            .unwrap();
            let added = crate::engine::duckdb_engine::UserColumnDescriptor {
                column_id: uuid::Uuid::new_v4().to_string(),
                col_index: 1,
                name: "added_between".into(),
                sql_type: "BIGINT".into(),
            };
            let pruned = crate::services::table_delta_mutation::add_columns_compact(
                &db,
                "gapped-cursor",
                &[added],
                1,
                1,
            )
            .unwrap();
            let last = crate::services::table_delta_mutation::add_rows_compact(
                &db,
                "gapped-cursor",
                1,
                None,
                2,
            )
            .unwrap();
            db.apply_change_set(&last.change_set_id, true).unwrap();
            db.drop_change_set(&pruned.change_set_id).unwrap();
            (
                first.change_set_id,
                pruned.change_set_id,
                last.change_set_id,
            )
        };
        let mut request = empty_save_request(None);
        request.history = vec![
            serde_json::json!({
                "id": "last",
                "action": {
                    "kind": "changeSet",
                    "datasetId": "gapped-cursor",
                    "changeSetId": last_id
                }
            }),
            serde_json::json!({
                "id": "first",
                "action": {
                    "kind": "changeSet",
                    "datasetId": "gapped-cursor",
                    "changeSetId": first_id
                }
            }),
        ];
        service.save_project(request, None).unwrap();

        let reopened_state = AppState::new().unwrap();
        let opened = ProjectService::new(&reopened_state)
            .open_project(&path_string, None)
            .expect("gapped partial cursor must reopen");
        assert_eq!(opened.history_current_idx, 1);
        assert_eq!(
            opened.history[0].pointer("/action/changeSetId"),
            Some(&serde_json::Value::String(last_id.clone()))
        );
        assert_eq!(
            opened.history[1].pointer("/action/changeSetId"),
            Some(&serde_json::Value::String(first_id))
        );
        let db = reopened_state.db.lock().unwrap();
        let retained = db
            .archive_unified_history()
            .unwrap()
            .entries
            .into_iter()
            .map(|entry| (entry.history_ordinal, entry.applied))
            .collect::<Vec<_>>();
        assert_eq!(retained, vec![(0, true), (2, false)]);
        db.apply_change_set(&last_id, false).unwrap();
        db.apply_change_set(&last_id, true).unwrap();
        drop(db);

        assert_ne!(pruned_id, last_id);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn unified_history_archive_reopens_all_applied_schema_change_at_last_after_schema() {
        let path = std::env::current_dir().unwrap().join(format!(
            ".task5-all-applied-schema-{}.spprj",
            uuid::Uuid::new_v4()
        ));
        let path_string = path.to_string_lossy().to_string();
        let state = AppState::new().unwrap();
        let service = ProjectService::new(&state);
        service
            .create_project("All Applied Schema".into(), &path_string)
            .unwrap();
        let change_set_id = {
            let db = state.db.lock().unwrap();
            db.seed_benchmark_table("all-applied-schema", "All Applied Schema", 2, 1)
                .unwrap();
            crate::services::table_delta_mutation::add_columns_compact(
                &db,
                "all-applied-schema",
                &[crate::engine::duckdb_engine::UserColumnDescriptor {
                    column_id: uuid::Uuid::new_v4().to_string(),
                    col_index: 1,
                    name: "applied_column".into(),
                    sql_type: "BIGINT".into(),
                }],
                1,
                0,
            )
            .unwrap()
            .change_set_id
        };
        let mut request = empty_save_request(None);
        request.history = vec![serde_json::json!({
            "id": "applied",
            "action": {
                "kind": "changeSet",
                "datasetId": "all-applied-schema",
                "changeSetId": change_set_id
            }
        })];
        service.save_project(request, None).unwrap();

        let reopened_state = AppState::new().unwrap();
        let opened = ProjectService::new(&reopened_state)
            .open_project(&path_string, None)
            .unwrap();
        assert_eq!(opened.history_current_idx, 0);
        assert_eq!(
            reopened_state
                .db
                .lock()
                .unwrap()
                .get_user_columns("all-applied-schema")
                .unwrap()
                .len(),
            2
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn unified_history_archive_reopens_allocator_only_state_without_inventing_schema() {
        let path = std::env::current_dir().unwrap().join(format!(
            ".task5-allocator-only-{}.spprj",
            uuid::Uuid::new_v4()
        ));
        let path_string = path.to_string_lossy().to_string();
        let state = AppState::new().unwrap();
        let service = ProjectService::new(&state);
        service
            .create_project("Allocator Only".into(), &path_string)
            .unwrap();
        {
            let db = state.db.lock().unwrap();
            db.seed_benchmark_table("allocator-only", "Allocator Only", 2, 1)
                .unwrap();
            let change = crate::services::table_delta_mutation::add_rows_compact(
                &db,
                "allocator-only",
                1,
                None,
                0,
            )
            .unwrap();
            db.drop_change_set(&change.change_set_id).unwrap();
        }
        service
            .save_project(empty_save_request(None), None)
            .unwrap();

        let reopened_state = AppState::new().unwrap();
        let opened = ProjectService::new(&reopened_state)
            .open_project(&path_string, None)
            .unwrap();
        assert_eq!(opened.history_current_idx, -1);
        let db = reopened_state.db.lock().unwrap();
        let next = crate::services::table_delta_mutation::add_rows_compact(
            &db,
            "allocator-only",
            1,
            None,
            1,
        )
        .unwrap();
        let ordinal: u64 = db
            .conn()
            .query_row(
                "SELECT history_ordinal FROM _history_timeline WHERE change_set_id = ?",
                duckdb::params![next.change_set_id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(ordinal, 1);
        drop(db);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn unified_history_archive_round_trips_nullable_hugeint_extrema() {
        let path = std::env::current_dir().unwrap().join(format!(
            ".task5-unified-hugeint-{}.spprj",
            uuid::Uuid::new_v4()
        ));
        let path_string = path.to_string_lossy().to_string();
        let state = AppState::new().unwrap();
        let service = ProjectService::new(&state);
        service
            .create_project("Unified Hugeint".into(), &path_string)
            .unwrap();
        let change_set_id = {
            let db = state.db.lock().unwrap();
            db.create_empty_table(
                "unified-hugeint",
                "Unified Hugeint",
                &["value".into()],
                &["HUGEINT".into()],
            )
            .unwrap();
            for (row_id, value, row_order) in [
                (1_i64, None, Some(i128::MIN)),
                (2, Some(i128::MIN), Some(-1)),
                (3, Some(i128::MAX), Some(1)),
                (4, Some(42), Some(i128::MAX)),
            ] {
                db.conn()
                    .execute(
                        "INSERT INTO dataset_unified_hugeint (_row_id, value, _row_order)
                         VALUES (?, ?, ?)",
                        duckdb::params![row_id, value, row_order],
                    )
                    .unwrap();
            }
            db.conn()
                .execute(
                    "UPDATE _meta_datasets SET row_count = 4, next_row_id = 5
                     WHERE id = 'unified-hugeint'",
                    [],
                )
                .unwrap();
            db.rebuild_natural_anchors("unified-hugeint", 0).unwrap();
            crate::services::table_delta_mutation::delete_rows_compact(
                &db,
                "unified-hugeint",
                &[1, 2, 3, 4],
                0,
            )
            .unwrap()
            .change_set_id
        };
        service
            .save_project(empty_save_request(None), None)
            .unwrap();

        let reopened = AppState::new().unwrap();
        ProjectService::new(&reopened)
            .open_project(&path_string, None)
            .unwrap();
        let db = reopened.db.lock().unwrap();
        db.apply_change_set(&change_set_id, true).unwrap();
        let rows = db
            .conn()
            .prepare("SELECT value, _row_order FROM dataset_unified_hugeint ORDER BY _row_id")
            .unwrap()
            .query_map([], |row| {
                Ok((
                    row.get::<_, Option<i128>>(0)?,
                    row.get::<_, Option<i128>>(1)?,
                ))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(
            rows,
            vec![
                (None, Some(i128::MIN)),
                (Some(i128::MIN), Some(-1)),
                (Some(i128::MAX), Some(1)),
                (Some(42), Some(i128::MAX)),
            ]
        );
        drop(db);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn unified_history_archive_restores_legacy_numeric_rebalance_keys_and_replays() {
        let path = std::env::current_dir().unwrap().join(format!(
            ".review-unified-legacy-numeric-rebalance-{}.spprj",
            uuid::Uuid::new_v4()
        ));
        let path_string = path.to_string_lossy().to_string();
        let state = AppState::new().unwrap();
        let service = ProjectService::new(&state);
        service
            .create_project("Legacy numeric rebalance".into(), &path_string)
            .unwrap();
        let change_set_id = {
            let db = state.db.lock().unwrap();
            db.seed_benchmark_table("legacy-numeric-rebalance", "Legacy numeric rebalance", 2, 1)
                .unwrap();
            let added = crate::services::table_delta_mutation::add_rows_compact(
                &db,
                "legacy-numeric-rebalance",
                1,
                None,
                0,
            )
            .unwrap();
            db.conn()
                .execute(
                    "UPDATE dataset_legacy_numeric_rebalance
                     SET _row_order = CASE _row_id
                         WHEN 1 THEN ?
                         WHEN 2 THEN ?
                         WHEN 3 THEN ?
                     END",
                    duckdb::params![i128::MIN, i128::MAX, 1_i128 << 64],
                )
                .unwrap();
            db.conn()
                .execute(
                    "UPDATE _history_row_deltas SET ordinal = 1, row_order = ?
                     WHERE change_set_id = ?",
                    duckdb::params![1_i128 << 64, &added.change_set_id],
                )
                .unwrap();
            db.conn()
                .execute(
                    "INSERT INTO _history_natural_rebalances
                     (change_set_id, ordinal, row_id, before_key, after_key)
                     VALUES (?, 0, 1, NULL, ?), (?, 1, 2, ?, ?)",
                    duckdb::params![
                        &added.change_set_id,
                        i128::MIN,
                        &added.change_set_id,
                        i128::MAX,
                        i128::MAX
                    ],
                )
                .unwrap();
            db.rebuild_natural_anchors("legacy-numeric-rebalance", 1)
                .unwrap();
            added.change_set_id
        };
        service
            .save_project(empty_save_request(None), None)
            .unwrap();
        rewrite_project_entries(
            &path,
            |name, bytes| {
                if name == "history/timeline.v2.json" {
                    replace_canonical_history_keys_with_legacy_numbers(bytes)
                } else {
                    bytes
                }
            },
            Vec::new(),
        );

        let reopened = AppState::new().unwrap();
        let reopened_service = ProjectService::new(&reopened);
        reopened_service.open_project(&path_string, None).unwrap();
        {
            let db = reopened.db.lock().unwrap();
            let row_order: i128 = db
                .conn()
                .query_row(
                    "SELECT row_order FROM _history_row_deltas WHERE change_set_id = ?",
                    duckdb::params![&change_set_id],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(row_order, 1_i128 << 64);
            let rebalance = db
                .conn()
                .prepare(
                    "SELECT before_key, after_key FROM _history_natural_rebalances
                     WHERE change_set_id = ? ORDER BY ordinal",
                )
                .unwrap()
                .query_map(duckdb::params![&change_set_id], |row| {
                    Ok((
                        row.get::<_, Option<i128>>(0)?,
                        row.get::<_, Option<i128>>(1)?,
                    ))
                })
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            assert_eq!(
                rebalance,
                vec![(None, Some(i128::MIN)), (Some(i128::MAX), Some(i128::MAX))]
            );

            db.apply_change_set(&change_set_id, true).unwrap();
            let undone = db
                .conn()
                .prepare(
                    "SELECT _row_id, _row_order
                     FROM dataset_legacy_numeric_rebalance ORDER BY _row_id",
                )
                .unwrap()
                .query_map([], |row| {
                    Ok((row.get::<_, i64>(0)?, row.get::<_, Option<i128>>(1)?))
                })
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            assert_eq!(undone, vec![(1, None), (2, Some(i128::MAX))]);

            db.apply_change_set(&change_set_id, false).unwrap();
            let redone = db
                .conn()
                .prepare(
                    "SELECT _row_id, _row_order
                     FROM dataset_legacy_numeric_rebalance ORDER BY _row_id",
                )
                .unwrap()
                .query_map([], |row| {
                    Ok((row.get::<_, i64>(0)?, row.get::<_, Option<i128>>(1)?))
                })
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            assert_eq!(
                redone,
                vec![
                    (1, Some(i128::MIN)),
                    (2, Some(i128::MAX)),
                    (3, Some(1_i128 << 64)),
                ]
            );
        }
        reopened_service
            .save_project(empty_save_request(None), None)
            .unwrap();
        let timeline = read_project_json_entry(&path, "history/timeline.v2.json");
        let archived_entry = timeline["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["changeSetId"] == change_set_id)
            .unwrap();
        let delta = &archived_entry["delta"];
        let archived_row = delta["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["rowId"] == 3)
            .unwrap();
        assert_eq!(
            archived_row["rowOrder"],
            serde_json::Value::String((1_i128 << 64).to_string())
        );
        let archived_rebalances = delta["rowOrderRebalances"].as_array().unwrap();
        let null_before = archived_rebalances
            .iter()
            .find(|rebalance| rebalance["rowId"] == 1)
            .unwrap();
        assert!(null_before["beforeRowOrder"].is_null());
        assert_eq!(
            null_before["afterRowOrder"],
            serde_json::Value::String(i128::MIN.to_string())
        );
        let full_range = archived_rebalances
            .iter()
            .find(|rebalance| rebalance["rowId"] == 2)
            .unwrap();
        assert_eq!(
            full_range["beforeRowOrder"],
            serde_json::Value::String(i128::MAX.to_string())
        );
        assert_eq!(
            full_range["afterRowOrder"],
            serde_json::Value::String(i128::MAX.to_string())
        );

        let reopened_again = AppState::new().unwrap();
        ProjectService::new(&reopened_again)
            .open_project(&path_string, None)
            .unwrap();
        let db = reopened_again.db.lock().unwrap();
        db.apply_change_set(&change_set_id, true).unwrap();
        assert_eq!(
            db.get_dataset_generation("legacy-numeric-rebalance")
                .unwrap(),
            4
        );
        let undone = db
            .conn()
            .prepare(
                "SELECT _row_id, _row_order
                 FROM dataset_legacy_numeric_rebalance ORDER BY _row_id",
            )
            .unwrap()
            .query_map([], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, Option<i128>>(1)?))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(undone, vec![(1, None), (2, Some(i128::MAX))]);
        db.apply_change_set(&change_set_id, false).unwrap();
        assert_eq!(
            db.get_dataset_generation("legacy-numeric-rebalance")
                .unwrap(),
            5
        );
        let redone = db
            .conn()
            .prepare(
                "SELECT _row_id, _row_order
                 FROM dataset_legacy_numeric_rebalance ORDER BY _row_id",
            )
            .unwrap()
            .query_map([], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, Option<i128>>(1)?))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(
            redone,
            vec![
                (1, Some(i128::MIN)),
                (2, Some(i128::MAX)),
                (3, Some(1_i128 << 64)),
            ]
        );
        let natural_order = db
            .conn()
            .prepare(&format!(
                "SELECT _row_id FROM dataset_legacy_numeric_rebalance
                 ORDER BY {NATURAL_ORDER_SQL}, _row_id"
            ))
            .unwrap()
            .query_map([], |row| row.get::<_, i64>(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(natural_order, vec![1, 3, 2]);
        let row_order: i128 = db
            .conn()
            .query_row(
                "SELECT row_order FROM _history_row_deltas WHERE change_set_id = ?",
                duckdb::params![change_set_id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(row_order, 1_i128 << 64);
        drop(db);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn legacy_v1_archive_restores_full_range_numeric_row_order_and_replays() {
        let path = std::env::current_dir().unwrap().join(format!(
            ".review-v1-legacy-numeric-row-order-{}.spprj",
            uuid::Uuid::new_v4()
        ));
        let path_string = path.to_string_lossy().to_string();
        let state = AppState::new().unwrap();
        let service = ProjectService::new(&state);
        service
            .create_project("Legacy v1 numeric row order".into(), &path_string)
            .unwrap();
        let (min_change_set_id, max_change_set_id) = {
            let db = state.db.lock().unwrap();
            db.seed_benchmark_table("legacy-v1-numeric", "Legacy v1 numeric", 2, 1)
                .unwrap();
            let min_added = crate::services::table_delta_mutation::add_rows_compact(
                &db,
                "legacy-v1-numeric",
                1,
                Some(1),
                0,
            )
            .unwrap();
            db.conn()
                .execute(
                    "UPDATE dataset_legacy_v1_numeric SET _row_order = ? WHERE _row_id = 3",
                    duckdb::params![i128::MIN],
                )
                .unwrap();
            db.conn()
                .execute(
                    "UPDATE _history_row_deltas SET row_order = ?
                     WHERE change_set_id = ?",
                    duckdb::params![i128::MIN, &min_added.change_set_id],
                )
                .unwrap();
            db.rebuild_natural_anchors("legacy-v1-numeric", 1).unwrap();
            let max_added = crate::services::table_delta_mutation::add_rows_compact(
                &db,
                "legacy-v1-numeric",
                1,
                None,
                1,
            )
            .unwrap();
            db.conn()
                .execute(
                    "UPDATE dataset_legacy_v1_numeric SET _row_order = ? WHERE _row_id = 4",
                    duckdb::params![i128::MAX],
                )
                .unwrap();
            db.conn()
                .execute(
                    "UPDATE _history_row_deltas SET row_order = ?
                     WHERE change_set_id = ?",
                    duckdb::params![i128::MAX, &max_added.change_set_id],
                )
                .unwrap();
            db.rebuild_natural_anchors("legacy-v1-numeric", 2).unwrap();
            (min_added.change_set_id, max_added.change_set_id)
        };
        service
            .save_project(empty_save_request(None), None)
            .unwrap();

        let legacy_change_sets = format!(
            r#"{{"version":1,"changeSets":[{{
                "id":"{min_change_set_id}",
                "datasetId":"legacy-v1-numeric",
                "storageKind":"row_delta",
                "generation":1,
                "operation":"add_rows",
                "beforeGeneration":0,
                "afterGeneration":1,
                "snapshotTable":null,
                "applied":true,
                "rows":[{{"ordinal":0,"rowId":3,"rowOrder":{}}}],
                "columns":[]
            }},{{
                "id":"{max_change_set_id}",
                "datasetId":"legacy-v1-numeric",
                "storageKind":"row_delta",
                "generation":2,
                "operation":"add_rows",
                "beforeGeneration":1,
                "afterGeneration":2,
                "snapshotTable":null,
                "applied":true,
                "rows":[{{"ordinal":3,"rowId":4,"rowOrder":{}}}],
                "columns":[]
            }}]}}"#,
            i128::MIN,
            i128::MAX
        )
        .into_bytes();
        rewrite_project_entries(
            &path,
            |name, bytes| {
                if name != "manifest.json" {
                    return bytes;
                }
                let mut manifest: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
                let object = manifest.as_object_mut().unwrap();
                object.remove("historyTimeline");
                object.insert(
                    "deltaHistory".into(),
                    serde_json::json!({
                        "changeSetsFile": "history/change_sets.json",
                        "snapshots": []
                    }),
                );
                serde_json::to_vec(&manifest).unwrap()
            },
            vec![("history/change_sets.json".into(), legacy_change_sets)],
        );

        let reopened = AppState::new().unwrap();
        ProjectService::new(&reopened)
            .open_project(&path_string, None)
            .unwrap();
        let db = reopened.db.lock().unwrap();
        let mut restored = db
            .conn()
            .prepare(
                "SELECT row_id, row_order FROM _history_row_deltas
                 WHERE change_set_id IN (?, ?) ORDER BY row_id",
            )
            .unwrap();
        let restored = restored
            .query_map(
                duckdb::params![&min_change_set_id, &max_change_set_id],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i128>(1)?)),
            )
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(restored, vec![(3, i128::MIN), (4, i128::MAX)]);
        let initially_restored = db
            .conn()
            .prepare(
                "SELECT _row_id, _row_order FROM dataset_legacy_v1_numeric
                 ORDER BY _row_id",
            )
            .unwrap()
            .query_map([], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, Option<i128>>(1)?))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(
            initially_restored,
            vec![(1, None), (2, None), (3, None), (4, None)]
        );
        assert_eq!(db.get_dataset_generation("legacy-v1-numeric").unwrap(), 2);
        db.apply_change_set(&max_change_set_id, true).unwrap();
        assert_eq!(db.get_dataset_generation("legacy-v1-numeric").unwrap(), 3);
        db.apply_change_set(&min_change_set_id, true).unwrap();
        assert_eq!(db.get_dataset_generation("legacy-v1-numeric").unwrap(), 4);
        let count_after_undo: i64 = db
            .conn()
            .query_row(
                "SELECT COUNT(*) FROM dataset_legacy_v1_numeric",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count_after_undo, 2);
        db.apply_change_set(&min_change_set_id, false).unwrap();
        assert_eq!(db.get_dataset_generation("legacy-v1-numeric").unwrap(), 5);
        db.apply_change_set(&max_change_set_id, false).unwrap();
        assert_eq!(db.get_dataset_generation("legacy-v1-numeric").unwrap(), 6);
        let mut redone = db
            .conn()
            .prepare(
                "SELECT _row_id, _row_order FROM dataset_legacy_v1_numeric
                 WHERE _row_id IN (3, 4) ORDER BY _row_id",
            )
            .unwrap();
        let redone = redone
            .query_map([], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, i128>(1)?))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(redone, vec![(3, i128::MIN), (4, i128::MAX)]);
        let natural_order = db
            .conn()
            .prepare(&format!(
                "SELECT _row_id FROM dataset_legacy_v1_numeric
                 ORDER BY {NATURAL_ORDER_SQL}, _row_id"
            ))
            .unwrap()
            .query_map([], |row| row.get::<_, i64>(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(natural_order, vec![3, 1, 2, 4]);
        drop(db);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn legacy_history_reference_without_backend_evidence_requires_migration() {
        let retained_id = "00000000-0000-4000-8000-000000000021";
        let missing_id = "00000000-0000-4000-8000-000000000022";
        let history = vec![
            serde_json::json!({
                "id": "retained",
                "action": {"kind": "changeSet", "changeSetId": retained_id, "generation": 900}
            }),
            serde_json::json!({
                "id": "missing",
                "action": {"kind": "changeSet", "changeSetId": missing_id}
            }),
        ];
        let reconciled = reconcile_archived_history(
            history,
            &std::collections::HashMap::from([(retained_id.to_string(), ("retained-dataset".into(), 7))]),
        );
        assert_eq!(
            reconciled[0].pointer("/action/changeSetId"),
            Some(&serde_json::Value::String(retained_id.into()))
        );
        assert_eq!(reconciled[0]["action"]["datasetId"], "retained-dataset");
        assert_eq!(reconciled[0]["action"]["generation"], 7);
        assert!(reconciled[1].get("action").is_none());
        assert_eq!(reconciled[1]["replayable"], serde_json::json!(false));
        assert_eq!(
            reconciled[1]["unavailableChangeSetId"],
            serde_json::json!(missing_id)
        );
        assert!(reconciled[1]["migrationError"]
            .as_str()
            .unwrap()
            .contains("cannot be replayed"));
    }

    #[test]
    fn delta_history_archive_pre_generation_field_preserves_later_legacy_generation() {
        let path = std::env::current_dir().unwrap().join(format!(
            ".task5-generation-history-{}.spprj",
            uuid::Uuid::new_v4()
        ));
        let path_string = path.to_string_lossy().to_string();
        let state = AppState::new().unwrap();
        let service = ProjectService::new(&state);
        service
            .create_project("History".into(), &path_string)
            .unwrap();
        let change_set_id = {
            let db = state.db.lock().unwrap();
            db.seed_benchmark_table("generation-history", "Generation History", 4, 1)
                .unwrap();
            let deleted = crate::services::table_delta_mutation::delete_rows_compact(
                &db,
                "generation-history",
                &[2],
                0,
            )
            .unwrap();
            deleted.change_set_id
        };
        let mut request = empty_save_request(None);
        request.history = vec![
            serde_json::json!({"action": {"kind": "changeSet", "changeSetId": change_set_id}}),
        ];
        service.save_project(request, None).unwrap();
        rewrite_project_manifest(&path, |manifest| {
            manifest
                .as_object_mut()
                .unwrap()
                .remove("datasetGenerations");
        });

        let reopened_state = AppState::new().unwrap();
        ProjectService::new(&reopened_state)
            .open_project(&path_string, None)
            .unwrap();
        let db = reopened_state.db.lock().unwrap();
        assert_eq!(db.get_dataset_generation("generation-history").unwrap(), 1);
        db.apply_change_set(&change_set_id, true).unwrap();
        assert_eq!(db.get_dataset_generation("generation-history").unwrap(), 2);
        let legacy_change_set = db
            .paste_at_position_with_change_set(
                "generation-history",
                0,
                0,
                &[vec!["99".into()]],
                None,
                &[],
                Some(2),
            )
            .unwrap();
        assert_eq!(db.get_dataset_generation("generation-history").unwrap(), 3);
        db.apply_change_set(&legacy_change_set, true).unwrap();
        assert_eq!(db.get_dataset_generation("generation-history").unwrap(), 4);
        db.apply_change_set(&legacy_change_set, false).unwrap();
        assert_eq!(db.get_dataset_generation("generation-history").unwrap(), 5);
        db.apply_change_set(&change_set_id, false).unwrap();
        assert_eq!(db.get_dataset_generation("generation-history").unwrap(), 6);

        drop(db);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn delta_history_archive_rejects_explicit_generation_below_compact_history() {
        let path = std::env::current_dir().unwrap().join(format!(
            ".task5-low-generation-history-{}.spprj",
            uuid::Uuid::new_v4()
        ));
        let path_string = path.to_string_lossy().to_string();
        let state = AppState::new().unwrap();
        let service = ProjectService::new(&state);
        service
            .create_project("History".into(), &path_string)
            .unwrap();
        {
            let db = state.db.lock().unwrap();
            db.seed_benchmark_table("low-generation-history", "Low Generation History", 4, 1)
                .unwrap();
            crate::services::table_delta_mutation::delete_rows_compact(
                &db,
                "low-generation-history",
                &[2],
                0,
            )
            .unwrap();
        }
        service
            .save_project(empty_save_request(None), None)
            .unwrap();
        rewrite_project_manifest(&path, |manifest| {
            manifest["datasetGenerations"]["low-generation-history"] = serde_json::json!(0);
        });

        let reopened_state = AppState::new().unwrap();
        let error = match ProjectService::new(&reopened_state).open_project(&path_string, None) {
            Ok(_) => panic!("generation below compact history must fail"),
            Err(error) => error,
        };
        assert!(
            matches!(error, AppError::FileIO(ref message) if message.contains("generation")),
            "unexpected error: {error}"
        );

        let _ = std::fs::remove_file(path);
    }

    fn seed_export_dataset(
        service: &DataService<'_>,
        name: &str,
        rows: Vec<Vec<serde_json::Value>>,
    ) -> String {
        service
            .create_table_from_rows(&CreateTableFromRowsRequest {
                name: name.to_string(),
                column_names: vec!["label".to_string(), "value".to_string()],
                column_types: vec!["VARCHAR".to_string(), "INTEGER".to_string()],
                rows,
            })
            .expect("seed export dataset")
            .id
    }

    fn calculated_ready(
        formula_id: &str,
        output_column_id: &str,
        expression: CalculatedExpressionV1,
    ) -> ArchivedCalculatedColumn {
        let mut definition = CalculatedColumnDefinitionV1 {
            formula_id: formula_id.to_string(),
            schema_version: "1".to_string(),
            output_column_id: output_column_id.to_string(),
            dependency_column_ids: expression_dependency_ids(&expression),
            expression,
            inferred_output_type: CalculatedOutputTypeV1::Continuous,
            fingerprint: String::new(),
        };
        definition.fingerprint = definition_fingerprint(&definition);
        ArchivedCalculatedColumn::Ready {
            definition,
            state: ArchivedCalculatedColumnState::default(),
        }
    }

    fn collected_column_refs(expression: &CalculatedExpressionV1, refs: &mut Vec<String>) {
        match expression {
            CalculatedExpressionV1::ColumnRef { column_id } => refs.push(column_id.clone()),
            CalculatedExpressionV1::Unary { operand, .. } => {
                collected_column_refs(operand, refs);
            }
            CalculatedExpressionV1::Binary { left, right, .. }
            | CalculatedExpressionV1::Comparison { left, right, .. }
            | CalculatedExpressionV1::Logical { left, right, .. } => {
                collected_column_refs(left, refs);
                collected_column_refs(right, refs);
            }
            CalculatedExpressionV1::Function { arguments, .. } => {
                for argument in arguments {
                    collected_column_refs(argument, refs);
                }
            }
            CalculatedExpressionV1::NumberLiteral { .. }
            | CalculatedExpressionV1::BooleanLiteral { .. }
            | CalculatedExpressionV1::NullLiteral => {}
        }
    }

    fn expression_column_refs(expression: &CalculatedExpressionV1) -> Vec<String> {
        let mut refs = Vec::new();
        collected_column_refs(expression, &mut refs);
        refs
    }

    fn assert_dataset_restore_rolled_back(
        state: &AppState,
        dataset_id: &str,
        physical_table_name: &str,
    ) {
        let db = state.db.lock().unwrap();
        assert!(db
            .list_datasets()
            .unwrap()
            .iter()
            .all(|dataset| dataset.id != dataset_id));
        assert!(db
            .conn()
            .query_row(
                &format!(
                    "SELECT COUNT(*) FROM {}",
                    super::quote_identifier(physical_table_name)
                ),
                [],
                |row| row.get::<_, i64>(0),
            )
            .is_err());
    }

    fn sample_v3_import_doc() -> TableDoc {
        let base_a = "11111111-1111-1111-1111-111111111111";
        let base_b = "22222222-2222-2222-2222-222222222222";
        let calc_sum = "33333333-3333-3333-3333-333333333333";
        let calc_plus_one = "44444444-4444-4444-4444-444444444444";
        let sum_expression = CalculatedExpressionV1::Binary {
            operator: CalculatedBinaryOperatorV1::Add,
            left: Box::new(CalculatedExpressionV1::ColumnRef {
                column_id: base_a.to_string(),
            }),
            right: Box::new(CalculatedExpressionV1::ColumnRef {
                column_id: base_b.to_string(),
            }),
        };
        let plus_one_expression = CalculatedExpressionV1::Binary {
            operator: CalculatedBinaryOperatorV1::Add,
            left: Box::new(CalculatedExpressionV1::ColumnRef {
                column_id: calc_sum.to_string(),
            }),
            right: Box::new(CalculatedExpressionV1::NumberLiteral {
                value: CalculatedNumber::from(1),
            }),
        };

        TableDoc {
            id: "source-v3-dataset".to_string(),
            name: "Imported V3".to_string(),
            source_type: "manual".to_string(),
            version: "3".to_string(),
            columns: vec![
                TableColumn {
                    column_id: Some(base_a.to_string()),
                    name: "base_a".to_string(),
                    col_type: "DOUBLE".to_string(),
                    width: None,
                    format: None,
                    extras: None,
                    calculated: None,
                },
                TableColumn {
                    column_id: Some(base_b.to_string()),
                    name: "base_b".to_string(),
                    col_type: "DOUBLE".to_string(),
                    width: None,
                    format: None,
                    extras: None,
                    calculated: None,
                },
                TableColumn {
                    column_id: Some(calc_sum.to_string()),
                    name: "sum".to_string(),
                    col_type: "DOUBLE".to_string(),
                    width: None,
                    format: None,
                    extras: None,
                    calculated: Some(calculated_ready(
                        "55555555-5555-5555-5555-555555555555",
                        calc_sum,
                        sum_expression,
                    )),
                },
                TableColumn {
                    column_id: Some(calc_plus_one.to_string()),
                    name: "sum_plus_one".to_string(),
                    col_type: "DOUBLE".to_string(),
                    width: None,
                    format: None,
                    extras: None,
                    calculated: Some(calculated_ready(
                        "66666666-6666-6666-6666-666666666666",
                        calc_plus_one,
                        plus_one_expression,
                    )),
                },
            ],
            rows: vec![vec![
                serde_json::json!(1),
                serde_json::json!(2.0),
                serde_json::json!(3.0),
                serde_json::json!(5.0),
                serde_json::json!(6.0),
            ]],
        }
    }

    fn sample_v3_preserved_doc() -> TableDoc {
        let base_a = "77777777-7777-7777-7777-777777777777";
        let calc_future = "88888888-8888-8888-8888-888888888888";
        let preserved = serde_json::from_value(serde_json::json!({
            "kind": "ready",
            "definition": {
                "formulaId": "99999999-9999-9999-9999-999999999999",
                "schemaVersion": "99",
                "outputColumnId": calc_future,
                "expression": {
                    "kind": "futureAst",
                    "columnRefs": [base_a]
                },
                "dependencyColumnIds": ["not-validated-by-v1"],
                "inferredOutputType": "continuous",
                "fingerprint": "future-fingerprint",
                "unsupportedState": {
                    "status": "broken",
                    "reason": "schema unavailable"
                }
            }
        }))
        .expect("preserved fixture should deserialize");

        TableDoc {
            id: "preserved-v3-dataset".to_string(),
            name: "Preserved V3".to_string(),
            source_type: "manual".to_string(),
            version: "3".to_string(),
            columns: vec![
                TableColumn {
                    column_id: Some(base_a.to_string()),
                    name: "base_a".to_string(),
                    col_type: "DOUBLE".to_string(),
                    width: None,
                    format: None,
                    extras: None,
                    calculated: None,
                },
                TableColumn {
                    column_id: Some(calc_future.to_string()),
                    name: "future_calc".to_string(),
                    col_type: "DOUBLE".to_string(),
                    width: None,
                    format: None,
                    extras: None,
                    calculated: Some(preserved),
                },
            ],
            rows: vec![vec![
                serde_json::json!(1),
                serde_json::json!(2.0),
                serde_json::json!(9.0),
            ]],
        }
    }

    fn sample_v3_missing_dependency_doc() -> TableDoc {
        let present_base = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa";
        let missing_dependency = "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb";
        let output_column_id = "cccccccc-cccc-cccc-cccc-cccccccccccc";
        let expression = CalculatedExpressionV1::Binary {
            operator: CalculatedBinaryOperatorV1::Add,
            left: Box::new(CalculatedExpressionV1::ColumnRef {
                column_id: present_base.to_string(),
            }),
            right: Box::new(CalculatedExpressionV1::ColumnRef {
                column_id: missing_dependency.to_string(),
            }),
        };

        TableDoc {
            id: "missing-dependency-v3-dataset".to_string(),
            name: "Missing Dependency".to_string(),
            source_type: "manual".to_string(),
            version: "3".to_string(),
            columns: vec![
                TableColumn {
                    column_id: Some(present_base.to_string()),
                    name: "base_a".to_string(),
                    col_type: "DOUBLE".to_string(),
                    width: None,
                    format: None,
                    extras: None,
                    calculated: None,
                },
                TableColumn {
                    column_id: Some(output_column_id.to_string()),
                    name: "derived_sum".to_string(),
                    col_type: "DOUBLE".to_string(),
                    width: None,
                    format: None,
                    extras: None,
                    calculated: Some(calculated_ready(
                        "dddddddd-dddd-dddd-dddd-dddddddddddd",
                        output_column_id,
                        expression,
                    )),
                },
            ],
            rows: vec![vec![
                serde_json::json!(1),
                serde_json::json!(2.0),
                serde_json::json!(9.0),
            ]],
        }
    }

    fn sample_v3_duplicate_formula_id_doc() -> TableDoc {
        let base_a = "11111111-1111-1111-1111-111111111111";
        let base_b = "22222222-2222-2222-2222-222222222222";
        let calc_sum = "33333333-3333-3333-3333-333333333333";
        let calc_plus_one = "44444444-4444-4444-4444-444444444444";
        let duplicate_formula_id = "55555555-5555-5555-5555-555555555555";

        TableDoc {
            id: "duplicate-formula-id-dataset".to_string(),
            name: "Duplicate Formula IDs".to_string(),
            source_type: "manual".to_string(),
            version: "3".to_string(),
            columns: vec![
                TableColumn {
                    column_id: Some(base_a.to_string()),
                    name: "base_a".to_string(),
                    col_type: "DOUBLE".to_string(),
                    width: None,
                    format: None,
                    extras: None,
                    calculated: None,
                },
                TableColumn {
                    column_id: Some(base_b.to_string()),
                    name: "base_b".to_string(),
                    col_type: "DOUBLE".to_string(),
                    width: None,
                    format: None,
                    extras: None,
                    calculated: None,
                },
                TableColumn {
                    column_id: Some(calc_sum.to_string()),
                    name: "sum".to_string(),
                    col_type: "DOUBLE".to_string(),
                    width: None,
                    format: None,
                    extras: None,
                    calculated: Some(calculated_ready(
                        duplicate_formula_id,
                        calc_sum,
                        CalculatedExpressionV1::Binary {
                            operator: CalculatedBinaryOperatorV1::Add,
                            left: Box::new(CalculatedExpressionV1::ColumnRef {
                                column_id: base_a.to_string(),
                            }),
                            right: Box::new(CalculatedExpressionV1::ColumnRef {
                                column_id: base_b.to_string(),
                            }),
                        },
                    )),
                },
                TableColumn {
                    column_id: Some(calc_plus_one.to_string()),
                    name: "sum_plus_one".to_string(),
                    col_type: "DOUBLE".to_string(),
                    width: None,
                    format: None,
                    extras: None,
                    calculated: Some(calculated_ready(
                        duplicate_formula_id,
                        calc_plus_one,
                        CalculatedExpressionV1::Binary {
                            operator: CalculatedBinaryOperatorV1::Add,
                            left: Box::new(CalculatedExpressionV1::ColumnRef {
                                column_id: calc_sum.to_string(),
                            }),
                            right: Box::new(CalculatedExpressionV1::NumberLiteral {
                                value: CalculatedNumber::from(1),
                            }),
                        },
                    )),
                },
            ],
            rows: vec![vec![
                serde_json::json!(1),
                serde_json::json!(2.0),
                serde_json::json!(3.0),
                serde_json::json!(5.0),
                serde_json::json!(6.0),
            ]],
        }
    }

    #[test]
    fn imported_table_transform_gets_fresh_project_identity() {
        let state = AppState::new().expect("create state");
        let path = std::env::temp_dir().join(format!(
            "stats-playground-import-transform-{}.sptbtf",
            uuid::Uuid::new_v4()
        ));
        let original = TableTransformDefinition {
            id: "original-transform".to_string(),
            name: "Transpose".to_string(),
            format_version: "1".to_string(),
            revision: 1,
            operation: crate::services::table_transform_domain::TableTransformOperation::Transpose,
            input_slots: vec![
                crate::services::table_transform_domain::TableTransformInputSlot {
                    role: "source".to_string(),
                    schema_contract: crate::services::workflow_domain::SchemaContract {
                        schema_fingerprint: crate::services::workflow_domain::schema_fingerprint(
                            &[],
                        ),
                        columns: vec![],
                    },
                },
            ],
            output: crate::services::table_transform_domain::TableTransformOutput {
                table_document_id: "original-output".to_string(),
                name: "Output".to_string(),
            },
        };
        spprj_archive::write_table_transform_file(&original, path.to_str().unwrap())
            .expect("write transform");

        let imported = ProjectService::new(&state)
            .import_table_transform(path.to_str().unwrap())
            .expect("import transform");

        assert_ne!(imported.definition.id, original.id);
        assert_ne!(
            imported.definition.output.table_document_id,
            original.output.table_document_id
        );
        assert!(imported.binding.inputs.is_empty());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn compose_and_restore_v3_preserve_exact_column_ids() {
        let source_state = AppState::new().unwrap();
        let source_service = ProjectService::new(&source_state);
        let source_doc = sample_v3_import_doc();
        source_service.restore_table_doc(&source_doc).unwrap();

        let expected = source_service.compose_table_doc(&source_doc.id).unwrap();
        let doc = source_service.compose_table_doc(&source_doc.id).unwrap();
        assert_eq!(doc.version, "3");
        assert!(doc.columns.iter().all(|column| {
            column
                .column_id
                .as_deref()
                .is_some_and(|column_id| !column_id.is_empty())
        }));
        let expected_formula_ids = expected
            .columns
            .iter()
            .filter_map(|column| column.calculated.as_ref())
            .map(|calculated| calculated.formula_id().to_string())
            .collect::<Vec<_>>();

        let target_state = AppState::new().unwrap();
        let target_service = ProjectService::new(&target_state);
        target_service.restore_table_doc(&doc).unwrap();
        let actual = target_service.compose_table_doc(&source_doc.id).unwrap();
        let actual_formula_ids = actual
            .columns
            .iter()
            .filter_map(|column| column.calculated.as_ref())
            .map(|calculated| calculated.formula_id().to_string())
            .collect::<Vec<_>>();

        assert_eq!(actual.rows, expected.rows);
        assert_eq!(actual.columns.len(), expected.columns.len());
        assert_eq!(
            actual
                .columns
                .iter()
                .map(|column| column.column_id.clone())
                .collect::<Vec<_>>(),
            expected
                .columns
                .iter()
                .map(|column| column.column_id.clone())
                .collect::<Vec<_>>()
        );
        assert_eq!(actual_formula_ids, expected_formula_ids);
    }

    #[test]
    fn import_v3_rejects_malformed_column_id_without_creating_dataset() {
        let state = AppState::new().unwrap();
        let service = ProjectService::new(&state);
        let path = std::env::temp_dir().join(format!(
            "stats-playground-import-v3-invalid-{}.sptb",
            uuid::Uuid::new_v4()
        ));
        let mut source_doc = sample_v3_import_doc();
        source_doc.columns[0].column_id = Some("not-a-uuid".to_string());
        if let Some(ArchivedCalculatedColumn::Ready { definition, .. }) =
            source_doc.columns[2].calculated.as_mut()
        {
            definition.expression = CalculatedExpressionV1::Binary {
                operator: CalculatedBinaryOperatorV1::Add,
                left: Box::new(CalculatedExpressionV1::ColumnRef {
                    column_id: "not-a-uuid".to_string(),
                }),
                right: Box::new(CalculatedExpressionV1::ColumnRef {
                    column_id: "22222222-2222-2222-2222-222222222222".to_string(),
                }),
            };
            definition.dependency_column_ids = expression_dependency_ids(&definition.expression);
            definition.fingerprint = definition_fingerprint(definition);
        }
        std::fs::write(&path, serde_json::to_vec(&source_doc).unwrap()).unwrap();

        let before = state.db.lock().unwrap().list_datasets().unwrap();
        let error = service.import_table(path.to_str().unwrap()).unwrap_err();
        let after = state.db.lock().unwrap().list_datasets().unwrap();
        let _ = std::fs::remove_file(path);

        assert!(matches!(
            error,
            AppError::FileIO(message) | AppError::InvalidParam(message)
                if message.contains("columnId") && message.contains("UUID")
        ));
        assert_eq!(
            before
                .iter()
                .map(|dataset| dataset.id.as_str())
                .collect::<Vec<_>>(),
            after
                .iter()
                .map(|dataset| dataset.id.as_str())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn import_v3_reissues_column_and_formula_ids_and_rewrites_refs() {
        let state = AppState::new().unwrap();
        let service = ProjectService::new(&state);
        let path = std::env::temp_dir().join(format!(
            "stats-playground-import-v3-{}.sptb",
            uuid::Uuid::new_v4()
        ));
        let source_doc = sample_v3_import_doc();
        spprj_archive::write_table_file(&source_doc, path.to_str().unwrap()).unwrap();

        let imported_id = service.import_table(path.to_str().unwrap()).unwrap();
        let imported_doc = service.compose_table_doc(&imported_id).unwrap();
        let _ = std::fs::remove_file(path);

        assert_eq!(imported_doc.version, "3");
        assert_ne!(imported_id, source_doc.id);

        let source_column_ids = source_doc
            .columns
            .iter()
            .map(|column| column.column_id.clone().unwrap())
            .collect::<BTreeSet<_>>();
        let imported_column_ids = imported_doc
            .columns
            .iter()
            .map(|column| column.column_id.clone().unwrap())
            .collect::<BTreeSet<_>>();
        assert!(source_column_ids.is_disjoint(&imported_column_ids));

        let source_formula_ids = source_doc
            .columns
            .iter()
            .filter_map(|column| match column.calculated.as_ref() {
                Some(ArchivedCalculatedColumn::Ready { definition, .. }) => {
                    Some(definition.formula_id.clone())
                }
                Some(ArchivedCalculatedColumn::Preserved { .. }) => None,
                None => None,
            })
            .collect::<BTreeSet<_>>();
        let imported_definitions = imported_doc
            .columns
            .iter()
            .filter_map(|column| match column.calculated.as_ref() {
                Some(ArchivedCalculatedColumn::Ready { definition, .. }) => {
                    Some(definition.clone())
                }
                Some(ArchivedCalculatedColumn::Preserved { .. }) => None,
                None => None,
            })
            .collect::<Vec<_>>();
        let imported_formula_ids = imported_definitions
            .iter()
            .map(|definition| definition.formula_id.clone())
            .collect::<BTreeSet<_>>();
        assert_eq!(imported_definitions.len(), 2);
        assert!(source_formula_ids.is_disjoint(&imported_formula_ids));

        let imported_column_ids_by_name = imported_doc
            .columns
            .iter()
            .map(|column| (column.name.as_str(), column.column_id.clone().unwrap()))
            .collect::<HashMap<_, _>>();
        let sum_definition = imported_doc
            .columns
            .iter()
            .find(|column| column.name == "sum")
            .and_then(|column| column.calculated.as_ref())
            .map(|calculated| match calculated {
                ArchivedCalculatedColumn::Ready { definition, .. } => definition.clone(),
                ArchivedCalculatedColumn::Preserved { .. } => {
                    panic!("expected supported calculated definition")
                }
            })
            .unwrap();
        let sum_plus_one_definition = imported_doc
            .columns
            .iter()
            .find(|column| column.name == "sum_plus_one")
            .and_then(|column| column.calculated.as_ref())
            .map(|calculated| match calculated {
                ArchivedCalculatedColumn::Ready { definition, .. } => definition.clone(),
                ArchivedCalculatedColumn::Preserved { .. } => {
                    panic!("expected supported calculated definition")
                }
            })
            .unwrap();

        assert_eq!(
            sum_definition.output_column_id,
            imported_column_ids_by_name["sum"]
        );
        assert_eq!(
            sum_definition.dependency_column_ids,
            vec![
                imported_column_ids_by_name["base_a"].clone(),
                imported_column_ids_by_name["base_b"].clone(),
            ]
        );
        assert_eq!(
            expression_column_refs(&sum_definition.expression),
            vec![
                imported_column_ids_by_name["base_a"].clone(),
                imported_column_ids_by_name["base_b"].clone(),
            ]
        );
        assert_eq!(
            sum_plus_one_definition.output_column_id,
            imported_column_ids_by_name["sum_plus_one"]
        );
        assert_eq!(
            sum_plus_one_definition.dependency_column_ids,
            vec![imported_column_ids_by_name["sum"].clone()]
        );
        assert_eq!(
            expression_column_refs(&sum_plus_one_definition.expression),
            vec![imported_column_ids_by_name["sum"].clone()]
        );
        assert_eq!(
            sum_definition.fingerprint,
            definition_fingerprint(&sum_definition)
        );
        assert_eq!(
            sum_plus_one_definition.fingerprint,
            definition_fingerprint(&sum_plus_one_definition)
        );
    }

    #[test]
    fn legacy_v2_restore_mints_ids_and_resaves_as_v3() {
        let state = AppState::new().unwrap();
        let service = ProjectService::new(&state);
        let doc = TableDoc {
            id: "legacy-v2-dataset".to_string(),
            name: "Legacy V2".to_string(),
            source_type: "manual".to_string(),
            version: "2".to_string(),
            columns: vec![
                TableColumn {
                    column_id: None,
                    name: "a".to_string(),
                    col_type: "DOUBLE".to_string(),
                    width: None,
                    format: None,
                    extras: None,
                    calculated: None,
                },
                TableColumn {
                    column_id: None,
                    name: "b".to_string(),
                    col_type: "VARCHAR".to_string(),
                    width: None,
                    format: None,
                    extras: None,
                    calculated: None,
                },
            ],
            rows: vec![vec![
                serde_json::json!(1),
                serde_json::json!(2.0),
                serde_json::json!("x"),
            ]],
        };

        service.restore_table_doc(&doc).unwrap();
        let composed = service.compose_table_doc("legacy-v2-dataset").unwrap();

        assert_eq!(composed.version, "3");
        assert_eq!(composed.rows, doc.rows);
        assert_eq!(composed.columns.len(), 2);
        assert!(composed.columns.iter().all(|column| {
            column
                .column_id
                .as_deref()
                .is_some_and(|column_id| !column_id.is_empty())
        }));
        assert!(composed
            .columns
            .iter()
            .all(|column| column.calculated.is_none()));
    }

    #[test]
    fn compose_restore_and_resave_preserve_unknown_schema_calculated_metadata_and_rows() {
        let state = AppState::new().unwrap();
        let service = ProjectService::new(&state);
        let doc = sample_v3_preserved_doc();
        let original_calculated_json = serde_json::to_value(
            doc.columns[1]
                .calculated
                .as_ref()
                .expect("preserved calculated metadata"),
        )
        .unwrap();

        service.restore_table_doc(&doc).unwrap();

        let composed = service.compose_table_doc(&doc.id).unwrap();
        assert_eq!(composed.version, "3");
        assert_eq!(composed.rows, doc.rows);
        assert_eq!(
            serde_json::to_value(
                composed.columns[1]
                    .calculated
                    .as_ref()
                    .expect("preserved calculated metadata after restore"),
            )
            .unwrap(),
            original_calculated_json
        );

        let ArchivedCalculatedColumn::Preserved { definition } = composed.columns[1]
            .calculated
            .as_ref()
            .expect("preserved calculated metadata after compose")
        else {
            panic!("expected preserved calculated metadata after compose");
        };
        assert_eq!(
            definition.output_column_id,
            "88888888-8888-8888-8888-888888888888"
        );
        assert_eq!(definition.schema_version, "99");
    }

    #[test]
    fn restore_v3_missing_dependency_retains_materialized_values_and_marks_formula_broken() {
        let state = AppState::new().unwrap();
        let service = ProjectService::new(&state);
        let doc = sample_v3_missing_dependency_doc();

        service.restore_table_doc(&doc).unwrap();

        let composed = service.compose_table_doc(&doc.id).unwrap();
        assert_eq!(composed.rows, doc.rows);
        let calculated =
            serde_json::to_value(composed.columns[1].calculated.as_ref().expect(
                "missing-dependency formula should stay associated with its output column",
            ))
            .unwrap();

        assert_eq!(
            calculated["definition"]["formulaId"],
            serde_json::json!("dddddddd-dddd-dddd-dddd-dddddddddddd")
        );
        assert_eq!(
            calculated["definition"]["outputColumnId"],
            serde_json::json!("cccccccc-cccc-cccc-cccc-cccccccccccc")
        );
        assert_eq!(calculated["status"], serde_json::json!("broken"));
        assert_eq!(
            calculated["diagnostics"][0]["code"],
            serde_json::json!("missingDependencyColumns")
        );
        assert_eq!(
            calculated["diagnostics"][0]["relatedColumnIds"],
            serde_json::json!(["bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb"])
        );
    }

    #[test]
    fn restore_v3_rejects_ready_formula_fingerprint_mismatch_transactionally() {
        let state = AppState::new().unwrap();
        let service = ProjectService::new(&state);
        let mut doc = sample_v3_import_doc();
        if let Some(ArchivedCalculatedColumn::Ready { definition, .. }) =
            doc.columns[2].calculated.as_mut()
        {
            definition.fingerprint = "stale-fingerprint".to_string();
        }

        let error = service.restore_table_doc(&doc).unwrap_err();
        let debug = format!("{error:?}");

        assert!(
            matches!(
                error,
                AppError::InvalidParam(message)
                    if message.contains("formula_archive_inconsistent")
                        && message.contains("fingerprint")
            ),
            "unexpected error: {debug}"
        );
        assert_dataset_restore_rolled_back(&state, &doc.id, "dataset_source_v3_dataset");
    }

    #[test]
    fn restore_v3_rejects_ready_formula_output_type_mismatch_transactionally() {
        let state = AppState::new().unwrap();
        let service = ProjectService::new(&state);
        let mut doc = sample_v3_import_doc();
        doc.columns[2].col_type = "VARCHAR".to_string();

        let error = service.restore_table_doc(&doc).unwrap_err();
        let debug = format!("{error:?}");

        assert!(
            matches!(
                error,
                AppError::InvalidParam(message)
                    if message.contains("formula_archive_inconsistent")
                        && message.contains("type")
            ),
            "unexpected error: {debug}"
        );
        assert_dataset_restore_rolled_back(&state, &doc.id, "dataset_source_v3_dataset");
    }

    #[test]
    fn restore_v3_rejects_ready_formula_materialized_value_mismatch_transactionally() {
        let state = AppState::new().unwrap();
        let service = ProjectService::new(&state);
        let mut doc = sample_v3_import_doc();
        doc.rows[0][3] = serde_json::json!(999.0);

        let error = service.restore_table_doc(&doc).unwrap_err();
        let debug = format!("{error:?}");

        assert!(
            matches!(
                error,
                AppError::InvalidParam(message)
                    if message.contains("formula_archive_inconsistent")
                        && message.contains("materialized")
            ),
            "unexpected error: {debug}"
        );
        assert_dataset_restore_rolled_back(&state, &doc.id, "dataset_source_v3_dataset");
    }

    #[test]
    fn import_v3_preserved_unknown_schema_fails_transactionally_without_rebinding() {
        let state = AppState::new().unwrap();
        let service = ProjectService::new(&state);
        let path = std::env::temp_dir().join(format!(
            "stats-playground-import-v3-preserved-{}.sptb",
            uuid::Uuid::new_v4()
        ));
        let source_doc = sample_v3_preserved_doc();
        spprj_archive::write_table_file(&source_doc, path.to_str().unwrap()).unwrap();

        let before = state.db.lock().unwrap().list_datasets().unwrap();
        let error = service.import_table(path.to_str().unwrap()).unwrap_err();
        let after = state.db.lock().unwrap().list_datasets().unwrap();
        let _ = std::fs::remove_file(path);

        assert!(matches!(
            error,
            AppError::InvalidParam(message)
                if message.contains("cannot safely remap preserved calculated column")
        ));
        assert_eq!(before.len(), after.len());
        assert_eq!(
            before
                .iter()
                .map(|dataset| dataset.id.as_str())
                .collect::<Vec<_>>(),
            after
                .iter()
                .map(|dataset| dataset.id.as_str())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn restore_v3_rejects_duplicate_formula_ids_without_writing_dataset_state() {
        let state = AppState::new().unwrap();
        let service = ProjectService::new(&state);
        let doc = sample_v3_duplicate_formula_id_doc();

        let error = service.restore_table_doc(&doc).unwrap_err();

        assert!(matches!(
            error,
            AppError::FileIO(message) if message.contains("formulaId must be unique")
        ));

        let db = state.db.lock().unwrap();
        assert!(db.get_dataset_meta(&doc.id).is_err());
        let column_count: i64 = db
            .conn()
            .query_row(
                "SELECT COUNT(*) FROM _meta_columns WHERE dataset_id = $1",
                duckdb::params![&doc.id],
                |row| row.get(0),
            )
            .unwrap();
        let calculated_count: i64 = db
            .conn()
            .query_row(
                "SELECT COUNT(*) FROM _meta_calculated_columns WHERE dataset_id = $1",
                duckdb::params![&doc.id],
                |row| row.get(0),
            )
            .unwrap();
        let table_count: i64 = db
            .conn()
            .query_row(
                "SELECT COUNT(*) FROM information_schema.tables WHERE table_name = $1",
                duckdb::params!["dataset_duplicate_formula_id_dataset"],
                |row| row.get(0),
            )
            .unwrap();

        assert_eq!(column_count, 0);
        assert_eq!(calculated_count, 0);
        assert_eq!(table_count, 0);
    }

    fn export_tables_sptb_zip_preserves_nested_paths_and_deserializes_entries() {
        let state = AppState::new().expect("create state");
        let data = DataService::new(&state);
        let alpha_id = seed_export_dataset(
            &data,
            "Alpha",
            vec![vec![serde_json::json!("ada"), serde_json::json!(1)]],
        );
        let beta_id = seed_export_dataset(
            &data,
            "Beta",
            vec![vec![serde_json::json!("grace"), serde_json::json!(2)]],
        );

        let output = std::env::temp_dir().join(format!(
            "stats-playground-export-tables-{}.zip",
            uuid::Uuid::new_v4()
        ));
        let output_path = output.to_string_lossy().to_string();
        let archive_paths = HashMap::from([
            (alpha_id.clone(), "Incoming/Alpha Share".to_string()),
            (beta_id.clone(), "Nested/Review/Beta Share".to_string()),
        ]);

        ProjectService::new(&state)
            .export_tables_sptb_zip(
                &[alpha_id.clone(), beta_id.clone()],
                &archive_paths,
                &output_path,
            )
            .expect("export nested sptb zip");

        let file = std::fs::File::open(&output).expect("open zip output");
        let mut zip = zip::ZipArchive::new(file).expect("read zip output");
        let names = (0..zip.len())
            .map(|index| {
                zip.by_index(index)
                    .expect("read zip entry")
                    .name()
                    .to_string()
            })
            .collect::<BTreeSet<_>>();
        assert_eq!(
            names,
            BTreeSet::from([
                "Incoming/Alpha Share.sptb".to_string(),
                "Nested/Review/Beta Share.sptb".to_string(),
            ])
        );

        let mut alpha_bytes = Vec::new();
        zip.by_name("Incoming/Alpha Share.sptb")
            .expect("open alpha entry")
            .read_to_end(&mut alpha_bytes)
            .expect("read alpha entry");
        let alpha_doc: TableDoc =
            serde_json::from_slice(&alpha_bytes).expect("deserialize alpha sptb entry");
        assert_eq!(alpha_doc.id, alpha_id);
        assert_eq!(alpha_doc.name, "Alpha");
        assert_eq!(alpha_doc.rows.len(), 1);

        let mut beta_bytes = Vec::new();
        zip.by_name("Nested/Review/Beta Share.sptb")
            .expect("open beta entry")
            .read_to_end(&mut beta_bytes)
            .expect("read beta entry");
        let beta_doc: TableDoc =
            serde_json::from_slice(&beta_bytes).expect("deserialize beta sptb entry");
        assert_eq!(beta_doc.id, beta_id);
        assert_eq!(beta_doc.name, "Beta");
        assert_eq!(beta_doc.rows.len(), 1);

        drop(zip);
        std::fs::remove_file(output).expect("remove zip output");
    }

    fn write_zip_entry(zip: &mut zip::ZipWriter<std::fs::File>, path: &str, bytes: &[u8]) {
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file(path, options).unwrap();
        zip.write_all(bytes).unwrap();
    }

    #[test]
    fn legacy_container_roots_do_not_become_ui_folders() {
        assert_eq!(folder_from_entry_path("tables/123.sptb", "tables"), None);
        assert_eq!(folder_from_entry_path("graphs/456.spgh", "graphs"), None);
    }

    #[test]
    fn direct_v2_folder_names_do_not_match_legacy_container_prefixes() {
        assert_eq!(
            folder_from_entry_path("tablesBackup/123.sptb", "tables"),
            Some("tablesBackup".to_string())
        );
        assert_eq!(
            folder_from_entry_path("graphsArchive/456.spgh", "graphs"),
            Some("graphsArchive".to_string())
        );
    }

    #[test]
    fn nested_legacy_paths_still_derive_user_folders() {
        assert_eq!(
            folder_from_entry_path("tables/Raw/123.sptb", "tables"),
            Some("Raw".to_string())
        );
        assert_eq!(
            folder_from_entry_path("graphs/Reports/456.spgh", "graphs"),
            Some("Reports".to_string())
        );
    }

    #[test]
    fn v2_paths_keep_direct_parent_folders() {
        assert_eq!(
            folder_from_entry_path("Raw/123.sptb", "tables"),
            Some("Raw".to_string())
        );
        assert_eq!(
            folder_from_entry_path("Reports/456.spgh", "graphs"),
            Some("Reports".to_string())
        );
    }

    #[test]
    fn normalizes_legacy_duplicate_dataset_names_in_manifest_order() {
        let mut docs = vec![
            table_doc("one", "Sales"),
            table_doc("two", "sales"),
            table_doc("three", "Sales"),
        ];

        let migrations = normalize_duplicate_dataset_names(&mut docs);

        assert_eq!(docs[0].name, "Sales");
        assert_eq!(docs[1].name, "sales-2");
        assert_eq!(docs[2].name, "Sales-3");
        assert_eq!(migrations.len(), 2);
        assert_eq!(migrations[0].dataset_id, "two");
        assert_eq!(migrations[0].old_name, "sales");
        assert_eq!(migrations[0].new_name, "sales-2");
        assert_eq!(migrations[1].dataset_id, "three");
        assert_eq!(migrations[1].old_name, "Sales");
        assert_eq!(migrations[1].new_name, "Sales-3");
    }

    #[test]
    fn complex_query_table_document_restores_without_losing_values() {
        let state = AppState::new().unwrap();
        {
            let db = state.db.lock().unwrap();
            db.create_table_from_sql_query(
                "complex-id",
                "Complex",
                "SELECT 12.34::DECIMAL(12,2) AS amount, TIMESTAMP '2026-08-13 10:11:12' AS created_at, [1, 2]::INTEGER[] AS numbers, struct_pack(label := 'alpha', score := 7) AS info, from_hex('dead') AS payload",
            )
            .unwrap();
        }

        let service = ProjectService::new(&state);
        let doc = service.compose_table_doc("complex-id").unwrap();
        state.reset_db().unwrap();
        service.restore_table_doc(&doc).unwrap();

        let db = state.db.lock().unwrap();
        let restored: (String, String, String, String, String) = db
            .conn()
            .query_row(
                "SELECT CAST(amount AS VARCHAR), CAST(created_at AS VARCHAR), CAST(numbers AS VARCHAR), CAST(info AS VARCHAR), hex(payload) FROM dataset_complex_id",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
            )
            .unwrap();

        assert_eq!(restored.0, "12.34");
        assert_eq!(restored.1, "2026-08-13 10:11:12");
        assert_eq!(restored.2, "[1, 2]");
        assert_eq!(restored.3, "{'label': alpha, 'score': 7}");
        assert_eq!(restored.4, "DEAD");

        let preview = db
            .execute_sql_query(
                "SELECT amount, created_at, numbers, info, payload FROM Complex",
                1,
                10,
            )
            .unwrap();
        assert_eq!(preview.total_rows, 1);
        assert_eq!(preview.rows[0][0], serde_json::json!("12.34"));
        assert_eq!(preview.rows[0][2], serde_json::json!([1, 2]));
        assert_eq!(
            preview.rows[0][3],
            serde_json::json!({"label": "alpha", "score": 7})
        );
        assert_eq!(preview.rows[0][4], serde_json::json!("0xdead"));
    }

    #[test]
    fn imported_csv_saves_into_project_archive() {
        let state = AppState::new().unwrap();
        let file_path = std::env::temp_dir().join(format!(
            "stats_playground_project_import_{}.csv",
            uuid::Uuid::new_v4()
        ));
        let project_path = std::env::temp_dir().join(format!(
            "stats_playground_csv_project_{}.spprj",
            uuid::Uuid::new_v4()
        ));
        std::fs::write(&file_path, "name,amount\nalpha,10\nbeta,20\n").unwrap();
        {
            let db = state.db.lock().unwrap();
            db.import_csv("csv-project-id", "CSV Project", file_path.to_str().unwrap())
                .unwrap();
        }
        *state.project.write().unwrap() = Some(ProjectInfo {
            name: "CSV Project".into(),
            file_path: String::new(),
            created_at: "2026-08-19T00:00:00Z".into(),
        });

        let service = ProjectService::new(&state);
        let doc = service.compose_table_doc("csv-project-id");
        let _ = std::fs::remove_file(file_path);
        let doc = doc.unwrap();

        assert_eq!(doc.columns.len(), 2);
        assert_eq!(doc.columns[0].name, "name");
        assert_eq!(doc.columns[1].name, "amount");
        assert_eq!(
            doc.rows,
            vec![
                vec![
                    serde_json::json!(1),
                    serde_json::json!("alpha"),
                    serde_json::json!(10)
                ],
                vec![
                    serde_json::json!(2),
                    serde_json::json!("beta"),
                    serde_json::json!(20)
                ],
            ]
        );

        service
            .save_project(
                empty_save_request(project_path.to_str().map(|path| path.to_string())),
                None,
            )
            .unwrap();
        let bundle = spprj_archive::read_project_file(project_path.to_str().unwrap()).unwrap();
        let _ = std::fs::remove_file(project_path);

        assert_eq!(bundle.tables.len(), 1);
        assert_eq!(bundle.tables[0].id, "csv-project-id");
        assert_eq!(bundle.tables[0].rows, doc.rows);
    }

    #[test]
    fn large_table_restore_reports_batched_progress_and_preserves_values() {
        let state = AppState::new().unwrap();
        let row_count = 12_001usize;
        let doc = TableDoc {
            id: "large-restore".into(),
            name: "Large Restore".into(),
            source_type: "manual".into(),
            version: "2".into(),
            columns: vec![TableColumn {
                name: "value".into(),
                col_type: "BIGINT".into(),
                width: None,
                format: None,
                extras: None,
                ..Default::default()
            }],
            rows: (1..=row_count)
                .map(|value| vec![serde_json::json!(value), serde_json::json!(value * 10)])
                .collect(),
        };
        let progress = RefCell::new(Vec::new());

        ProjectService::new(&state)
            .restore_table_doc_with_progress(
                &doc,
                Some(&|rows_done, rows_total| {
                    progress.borrow_mut().push((rows_done, rows_total));
                }),
            )
            .unwrap();

        assert_eq!(
            progress.into_inner(),
            vec![
                (5_000, row_count),
                (10_000, row_count),
                (row_count, row_count)
            ]
        );
        let db = state.db.lock().unwrap();
        let first: (i64, i64) = db
            .conn()
            .query_row(
                "SELECT _row_id, value FROM dataset_large_restore ORDER BY _row_id LIMIT 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        let last: (i64, i64) = db
            .conn()
            .query_row(
                "SELECT _row_id, value FROM dataset_large_restore ORDER BY _row_id DESC LIMIT 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(first, (1, 10));
        assert_eq!(last, (row_count as i64, (row_count * 10) as i64));
    }

    #[test]
    fn open_project_remaps_legacy_row_order_column_without_losing_metadata_or_values() {
        let legacy = TableDoc {
            id: "legacy-row-order".into(),
            name: "Legacy Row Order".into(),
            source_type: "manual".into(),
            version: "2".into(),
            columns: vec![
                TableColumn {
                    name: "_row_order".into(),
                    col_type: "BIGINT".into(),
                    width: Some(140.0),
                    format: None,
                    extras: Some(BTreeMap::from([(
                        "notes".into(),
                        serde_json::json!("legacy user data"),
                    )])),
                    ..Default::default()
                },
                TableColumn {
                    name: "_row_order_user".into(),
                    col_type: "VARCHAR".into(),
                    width: None,
                    format: None,
                    extras: None,
                    ..Default::default()
                },
            ],
            rows: vec![
                vec![
                    serde_json::json!(1),
                    serde_json::json!(101),
                    serde_json::json!("alpha"),
                ],
                vec![
                    serde_json::json!(2),
                    serde_json::json!(202),
                    serde_json::json!("beta"),
                ],
            ],
        };
        let folders = HashMap::new();
        let bundle = spprj_archive::build_bundle(
            "Legacy Collision".into(),
            "2.0.0".into(),
            "2026-09-20T00:00:00Z".into(),
            vec![legacy],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            Vec::new(),
            vec![],
            &folders,
            &folders,
            &folders,
            &folders,
            &folders,
            &folders,
            &folders,
            vec![],
            vec![],
        )
        .expect("legacy bundle");
        let project_path = std::env::current_dir()
            .expect("current directory")
            .join(format!(".legacy-row-order-{}.spprj", uuid::Uuid::new_v4()));
        spprj_archive::write_project_archive(
            &bundle,
            project_path.to_str().expect("utf-8 project path"),
        )
        .expect("write legacy project");

        let state = AppState::new().expect("state");
        let opened = ProjectService::new(&state)
            .open_project(project_path.to_str().expect("utf-8 project path"), None);
        std::fs::remove_file(&project_path).expect("remove legacy project");
        opened.expect("open legacy project");

        let service = ProjectService::new(&state);
        let restored = service
            .compose_table_doc("legacy-row-order")
            .expect("compose restored table");
        assert_eq!(
            restored
                .columns
                .iter()
                .map(|column| column.name.as_str())
                .collect::<Vec<_>>(),
            vec!["_row_order_user-2", "_row_order_user"],
        );
        assert_eq!(restored.columns[0].width, Some(140.0));
        assert_eq!(
            restored.columns[0]
                .extras
                .as_ref()
                .and_then(|extras| extras.get("notes")),
            Some(&serde_json::json!("legacy user data")),
        );
        assert_eq!(
            restored.rows,
            vec![
                vec![
                    serde_json::json!(1),
                    serde_json::json!(101),
                    serde_json::json!("alpha"),
                ],
                vec![
                    serde_json::json!(2),
                    serde_json::json!(202),
                    serde_json::json!("beta"),
                ],
            ],
        );

        let db = state.db.lock().expect("database");
        let internal_type: String = db
            .conn()
            .query_row(
                "SELECT data_type FROM information_schema.columns
                 WHERE table_name = 'dataset_legacy_row_order'
                   AND column_name = '_row_order'",
                [],
                |row| row.get(0),
            )
            .expect("internal row order type");
        assert_eq!(internal_type, "HUGEINT");
    }

    #[test]
    fn restore_rejects_non_positive_and_duplicate_row_ids() {
        for rows in [
            vec![vec![serde_json::json!(0), serde_json::json!(10)]],
            vec![
                vec![serde_json::json!(1), serde_json::json!(10)],
                vec![serde_json::json!(1), serde_json::json!(20)],
            ],
        ] {
            let state = AppState::new().unwrap();
            let doc = TableDoc {
                id: "invalid-row-ids".into(),
                name: "Invalid Row IDs".into(),
                source_type: "manual".into(),
                version: "2".into(),
                columns: vec![TableColumn {
                    name: "value".into(),
                    col_type: "BIGINT".into(),
                    width: None,
                    format: None,
                    extras: None,
                    ..Default::default()
                }],
                rows,
            };

            let error = ProjectService::new(&state)
                .restore_table_doc(&doc)
                .unwrap_err();
            assert!(matches!(error, AppError::InvalidParam(_)));
            assert!(state.db.lock().unwrap().list_datasets().unwrap().is_empty());
        }
    }

    #[test]
    fn ordinary_save_preserves_manifest_project_name() {
        let state = AppState::new().unwrap();
        let destination = std::env::temp_dir().join(format!(
            "renamed_project_file_{}.spprj",
            uuid::Uuid::new_v4()
        ));
        *state.project.write().unwrap() = Some(ProjectInfo {
            name: "Quarterly".into(),
            file_path: destination.to_string_lossy().to_string(),
            created_at: "2026-08-24T00:00:00Z".into(),
        });

        ProjectService::new(&state)
            .save_project(empty_save_request(None), None)
            .unwrap();

        let bundle = spprj_archive::read_project_file(destination.to_str().unwrap()).unwrap();
        assert_eq!(bundle.manifest.name, "Quarterly");
        assert_eq!(
            state.project.read().unwrap().as_ref().unwrap().name,
            "Quarterly"
        );

        let _ = std::fs::remove_file(destination);
    }

    #[test]
    fn v1_struct_cell_that_looks_like_v2_tag_restores_as_struct() {
        let state = AppState::new().unwrap();
        let service = ProjectService::new(&state);
        let doc = TableDoc {
            id: "legacy-struct".into(),
            name: "Legacy Struct".into(),
            source_type: "manual".into(),
            version: "1".into(),
            columns: vec![TableColumn {
                name: "payload".into(),
                col_type: "STRUCT(\"$duckdbValue\" VARCHAR)".into(),
                width: None,
                format: None,
                extras: None,
                ..Default::default()
            }],
            rows: vec![vec![
                serde_json::json!(1),
                serde_json::json!({"$duckdbValue": "original"}),
            ]],
        };

        service.restore_table_doc(&doc).unwrap();

        let db = state.db.lock().unwrap();
        let value: String = db
            .conn()
            .query_row(
                "SELECT payload.\"$duckdbValue\" FROM dataset_legacy_struct",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(value, "original");
    }

    #[test]
    fn malformed_table_document_does_not_leave_partial_dataset() {
        let state = AppState::new().unwrap();
        let service = ProjectService::new(&state);
        let mut doc = table_doc("malformed-id", "Malformed");
        doc.columns.push(TableColumn {
            name: "value".into(),
            col_type: "INTEGER".into(),
            width: None,
            format: None,
            extras: None,
            ..Default::default()
        });
        doc.rows.push(vec![serde_json::json!(1)]);

        assert!(service.restore_table_doc(&doc).is_err());

        let db = state.db.lock().unwrap();
        assert!(db.get_dataset_meta("malformed-id").is_err());
    }

    #[test]
    fn unsupported_table_document_version_is_rejected_without_mutation() {
        let state = AppState::new().unwrap();
        let service = ProjectService::new(&state);
        let mut doc = table_doc("future-id", "Future");
        doc.version = "4".into();

        assert!(matches!(
            service.restore_table_doc(&doc),
            Err(crate::error::AppError::InvalidParam(_))
        ));
        let db = state.db.lock().unwrap();
        assert!(db.get_dataset_meta("future-id").is_err());
    }

    #[test]
    fn save_project_round_trips_complex_values_and_project_metadata() {
        let state = AppState::new().unwrap();
        {
            let db = state.db.lock().unwrap();
            db.create_table_from_sql_query(
                "preserve-id",
                "Preserve Fixture",
                "SELECT 1 AS row_num, NULL::BLOB AS payload, NULL::DECIMAL(12,2) AS amount, NULL::TIMESTAMP AS created_at, NULL::INTEGER[] AS numbers, NULL::STRUCT(label VARCHAR, score INTEGER) AS info \
                 UNION ALL \
                 SELECT 2 AS row_num, from_hex('DEADBEEF') AS payload, 1234.56::DECIMAL(12,2) AS amount, TIMESTAMP '2026-08-21 01:02:03' AS created_at, [3, 4, 5]::INTEGER[] AS numbers, struct_pack(label := 'beta', score := 9) AS info",
            )
            .unwrap();
        }

        let mut extras = BTreeMap::new();
        extras.insert("unit".to_string(), serde_json::json!({ "symbol": "USD" }));
        extras.insert(
            "spec".to_string(),
            serde_json::json!({ "lsl": 1000.0, "target": 1250.0, "usl": 1500.0 }),
        );
        extras.insert(
            "range".to_string(),
            serde_json::json!({ "min": 1000.0, "max": 1600.0 }),
        );
        extras.insert(
            "notes".to_string(),
            serde_json::json!({"precision": "cents", "owner": "qa"}),
        );
        extras.insert(
            "valueOrder".to_string(),
            serde_json::json!({ "values": ["EV", "DV", "PQ"] }),
        );
        extras.insert(
            "opaqueNested".to_string(),
            serde_json::json!({"nested": {"a": [1, true, "x"], "b": {"c": 2}}}),
        );
        state.column_display.lock().unwrap().insert(
            "preserve-id".to_string(),
            vec![
                ColumnDisplayProps {
                    col_index: 2,
                    width: Some(180.0),
                    format: Some(ColumnFormatInfo {
                        kind: "currency".into(),
                        decimals: Some(2),
                        currency: Some("USD".into()),
                    }),
                    extras: Some(extras),
                },
                ColumnDisplayProps {
                    col_index: 3,
                    width: Some(220.0),
                    format: Some(ColumnFormatInfo {
                        kind: "datetime".into(),
                        decimals: None,
                        currency: None,
                    }),
                    extras: None,
                },
            ],
        );

        let project_path = std::env::temp_dir().join(format!(
            "stats_playground_save_preserve_{}.spprj",
            uuid::Uuid::new_v4()
        ));
        *state.project.write().unwrap() = Some(ProjectInfo {
            name: "Save Preserve".into(),
            file_path: project_path.to_string_lossy().to_string(),
            created_at: "2026-08-21T00:00:00Z".into(),
        });

        let history = vec![serde_json::json!({
            "kind": "edit",
            "datasetId": "preserve-id",
            "description": "Updated amount",
        })];
        let snapshots = vec![serde_json::json!({
            "id": "snapshot-1",
            "datasetId": "preserve-id",
            "rows": [1, 2],
        })];
        let graph_builders = vec![serde_json::json!({
            "id": "graph-1",
            "name": "Amount Trend",
            "graphType": "line",
            "xField": "row_num",
            "yField": "amount",
            "meta": { "owner": "qa" }
        })];
        let fit_y_by_x = vec![serde_json::json!({
            "id": "fit-1",
            "sourceDatasetId": "preserve-id",
            "response": { "name": "amount", "type": "continuous" },
            "factor": { "name": "category", "type": "nominal" }
        })];
        let reports = vec![serde_json::json!({
            "schemaVersion": 1,
            "id": "report-1",
            "name": "Report 1",
            "markdown": "# Report body"
        })];
        let tabulates = vec![serde_json::json!({
            "id": "tab-1",
            "name": "Summary",
            "sourceDatasetId": "preserve-id",
            "rowFields": ["row_num"],
            "columnFields": [],
            "statistics": ["sum"]
        })];
        let distributions = vec![serde_json::json!({
            "id": "dist-1",
            "name": "Revenue Distribution",
            "sourceDatasetId": "preserve-id",
            "responses": [{ "name": "amount", "type": "continuous" }],
            "weight": null,
            "frequency": null,
            "by": [],
            "analysis": {
                "confidenceLevel": 0.95,
                "specLimits": {},
                "fitDistributions": ["normal"]
            },
            "graphs": {},
            "createdAt": "2026-09-02T00:00:00Z",
            "result": { "transient": true },
            "graphFrames": { "transient": true },
            "runState": { "status": "completed" }
        })];
        let folders = vec!["Analysis".to_string(), "Analysis/Yearly".to_string()];
        let table_folders =
            HashMap::from([("preserve-id".to_string(), "Analysis/Yearly".to_string())]);
        let graph_folders = HashMap::from([("graph-1".to_string(), "Analysis".to_string())]);
        let fit_y_by_x_folders = HashMap::from([("fit-1".to_string(), "Analysis".to_string())]);
        let report_folders = HashMap::from([("report-1".to_string(), "Analysis".to_string())]);
        let tabulate_folders =
            HashMap::from([("tab-1".to_string(), "Analysis/Yearly".to_string())]);
        let distribution_folders =
            HashMap::from([("dist-1".to_string(), "Analysis/Yearly".to_string())]);

        let service = ProjectService::new(&state);
        let mut request = save_request(
            None,
            history.clone(),
            snapshots.clone(),
            graph_builders.clone(),
            fit_y_by_x.clone(),
            reports.clone(),
            Vec::new(),
            tabulates.clone(),
            folders.clone(),
            table_folders.clone(),
            graph_folders.clone(),
            fit_y_by_x_folders.clone(),
            report_folders.clone(),
            HashMap::new(),
            tabulate_folders.clone(),
        );
        request.distributions = distributions;
        request.distribution_folders = distribution_folders.clone();
        service.save_project(request, None).unwrap();

        let reopened_state = AppState::new().unwrap();
        let reopened = ProjectService::new(&reopened_state)
            .open_project(project_path.to_str().unwrap(), None)
            .unwrap();

        assert_eq!(reopened.history, history);
        assert_eq!(
            reopened.snapshots,
            vec![serde_json::json!({
                "id": "snapshot-1",
                "name": "snapshot-1",
                "datasetId": "preserve-id",
                "rows": [1, 2],
            })]
        );
        assert_eq!(reopened.graph_builders, graph_builders);
        assert_eq!(
            reopened.fit_y_by_x,
            vec![serde_json::json!({
                "id": "fit-1",
                "name": "fit-1",
                "sourceDatasetId": "preserve-id",
                "response": { "name": "amount", "type": "continuous" },
                "factor": { "name": "category", "type": "nominal" }
            })]
        );
        assert_eq!(
            reopened.reports,
            vec![serde_json::json!({
                "schemaVersion": 1,
                "id": "report-1",
                "name": "Report 1",
                "markdown": "# Report body"
            })]
        );
        assert_eq!(reopened.tabulates, tabulates);
        assert_eq!(reopened.distributions.len(), 1);
        assert_eq!(reopened.distributions[0]["id"], "dist-1");
        assert_eq!(reopened.distributions[0]["name"], "Revenue Distribution");
        assert!(reopened.distributions[0].get("result").is_none());
        assert!(reopened.distributions[0].get("graphFrames").is_none());
        assert!(reopened.distributions[0].get("runState").is_none());
        assert_eq!(reopened.folders, folders);
        assert_eq!(reopened.table_folders, table_folders);
        assert_eq!(reopened.graph_folders, graph_folders);
        assert_eq!(reopened.fit_y_by_x_folders, fit_y_by_x_folders);
        assert_eq!(reopened.report_folders, report_folders);
        assert_eq!(reopened.distribution_folders, distribution_folders);
        assert_eq!(reopened.tabulate_folders, tabulate_folders);

        let restored_display = reopened_state.column_display.lock().unwrap();
        let restored_props = restored_display.get("preserve-id").unwrap();
        assert_eq!(restored_props.len(), 2);
        assert_eq!(restored_props[0].col_index, 2);
        assert_eq!(restored_props[0].width, Some(180.0));
        assert_eq!(restored_props[0].format.as_ref().unwrap().kind, "currency");
        let restored_extras = restored_props[0]
            .extras
            .as_ref()
            .expect("restored extras for preserve-id col 2");
        assert_eq!(
            restored_extras,
            &BTreeMap::from([
                ("unit".to_string(), serde_json::json!({ "symbol": "USD" })),
                (
                    "spec".to_string(),
                    serde_json::json!({ "lsl": 1000.0, "target": 1250.0, "usl": 1500.0 }),
                ),
                (
                    "range".to_string(),
                    serde_json::json!({ "min": 1000.0, "max": 1600.0 }),
                ),
                (
                    "notes".to_string(),
                    serde_json::json!({"precision": "cents", "owner": "qa"}),
                ),
                (
                    "valueOrder".to_string(),
                    serde_json::json!({ "values": ["EV", "DV", "PQ"] }),
                ),
                (
                    "opaqueNested".to_string(),
                    serde_json::json!({"nested": {"a": [1, true, "x"], "b": {"c": 2}}}),
                ),
            ])
        );

        let db = reopened_state.db.lock().unwrap();
        let restored: Vec<(
            i64,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
        )> = {
            let mut stmt = db
                .conn()
                .prepare(
                    "SELECT _row_id, hex(payload), CAST(amount AS VARCHAR), CAST(created_at AS VARCHAR), CAST(numbers AS VARCHAR), CAST(info AS VARCHAR) FROM dataset_preserve_id ORDER BY _row_id",
                )
                .unwrap();
            let rows = stmt
                .query_map([], |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                    ))
                })
                .unwrap();
            rows.collect::<Result<Vec<_>, _>>().unwrap()
        };

        assert_eq!(restored.len(), 2);
        assert_eq!(restored[0], (1, None, None, None, None, None));
        assert_eq!(restored[1].0, 2);
        assert_eq!(restored[1].1.as_deref(), Some("DEADBEEF"));
        assert_eq!(restored[1].2.as_deref(), Some("1234.56"));
        assert_eq!(restored[1].3.as_deref(), Some("2026-08-21 01:02:03"));
        assert_eq!(restored[1].4.as_deref(), Some("[3, 4, 5]"));
        assert_eq!(
            restored[1].5.as_deref(),
            Some("{'label': beta, 'score': 9}")
        );

        let preview = db
            .execute_sql_query(
                "SELECT payload, amount, created_at, numbers, info FROM \"Preserve Fixture\" ORDER BY row_num",
                1,
                2,
            )
            .unwrap();
        assert_eq!(preview.total_rows, 2);
        assert_eq!(preview.rows[0][0], serde_json::Value::Null);
        assert_eq!(preview.rows[1][0], serde_json::json!("0xdeadbeef"));
        assert_eq!(preview.rows[1][1], serde_json::json!("1234.56"));
        assert_eq!(preview.rows[1][3], serde_json::json!([3, 4, 5]));
        assert_eq!(
            preview.rows[1][4],
            serde_json::json!({"label": "beta", "score": 9})
        );

        let _ = std::fs::remove_file(project_path);
    }

    #[test]
    fn save_project_failure_preserves_existing_archive_bytes() {
        let state = AppState::new().unwrap();
        {
            let db = state.db.lock().unwrap();
            db.seed_benchmark_table("failure-id", "Failure Fixture", 10, 4)
                .unwrap();
        }

        let project_path = std::env::temp_dir().join(format!(
            "stats_playground_save_failure_{}.spprj",
            uuid::Uuid::new_v4()
        ));
        *state.project.write().unwrap() = Some(ProjectInfo {
            name: "Failure Fixture".into(),
            file_path: project_path.to_string_lossy().to_string(),
            created_at: "2026-08-21T00:00:00Z".into(),
        });

        let service = ProjectService::new(&state);
        service
            .save_project(empty_save_request(None), None)
            .unwrap();

        let before = std::fs::read(&project_path).unwrap();
        let invalid_save_as_path = std::env::temp_dir()
            .join(format!(
                "stats_playground_missing_parent_{}",
                uuid::Uuid::new_v4()
            ))
            .join("save_failure.spprj");

        let error = service
            .save_project(
                empty_save_request(Some(invalid_save_as_path.to_string_lossy().to_string())),
                None,
            )
            .unwrap_err();
        assert!(
            matches!(&error, crate::error::AppError::InvalidParam(message) if message.contains("destination parent does not exist"))
        );

        let after = std::fs::read(&project_path).unwrap();
        assert_eq!(after, before);

        let _ = std::fs::remove_file(project_path);
    }

    #[test]
    fn save_as_failure_preserves_existing_project_identity() {
        let state = AppState::new().unwrap();
        {
            let db = state.db.lock().unwrap();
            db.seed_benchmark_table("save-as-failure-id", "Save As Failure", 5, 2)
                .unwrap();
        }

        let original_path = std::env::temp_dir().join(format!(
            "stats_playground_save_as_original_{}.spprj",
            uuid::Uuid::new_v4()
        ));
        let new_path = std::env::temp_dir()
            .join(format!(
                "stats_playground_missing_parent_{}",
                uuid::Uuid::new_v4()
            ))
            .join("save_as_new.spprj");

        *state.project.write().unwrap() = Some(ProjectInfo {
            name: "Original Save As Project".to_string(),
            file_path: original_path.to_string_lossy().to_string(),
            created_at: "2026-08-23T00:00:00Z".to_string(),
        });

        let service = ProjectService::new(&state);
        service
            .save_project(empty_save_request(None), None)
            .unwrap();

        let save_result = service.save_project(
            empty_save_request(Some(new_path.to_string_lossy().to_string())),
            None,
        );

        assert!(save_result.is_err());
        let current = state
            .project
            .read()
            .unwrap()
            .clone()
            .expect("project should remain set");
        assert_eq!(current.file_path, original_path.to_string_lossy());
        assert_eq!(current.name, "Original Save As Project");

        let _ = std::fs::remove_file(original_path);
    }

    #[test]
    fn save_as_success_commits_project_identity_to_new_destination() {
        let state = AppState::new().unwrap();
        {
            let db = state.db.lock().unwrap();
            db.seed_benchmark_table("save-as-success-id", "Save As Success", 3, 2)
                .unwrap();
        }

        let original_path = std::env::temp_dir().join(format!(
            "stats_playground_save_as_success_original_{}.spprj",
            uuid::Uuid::new_v4()
        ));
        let new_path = std::env::temp_dir().join(format!(
            "stats_playground_save_as_success_new_{}.spprj",
            uuid::Uuid::new_v4()
        ));

        *state.project.write().unwrap() = Some(ProjectInfo {
            name: "Before Save As".to_string(),
            file_path: original_path.to_string_lossy().to_string(),
            created_at: "2026-08-23T00:00:00Z".to_string(),
        });

        let service = ProjectService::new(&state);
        service
            .save_project(empty_save_request(None), None)
            .unwrap();

        service
            .save_project(
                empty_save_request(Some(new_path.to_string_lossy().to_string())),
                None,
            )
            .unwrap();

        let current = state
            .project
            .read()
            .unwrap()
            .clone()
            .expect("project should remain set");
        assert_eq!(current.file_path, new_path.to_string_lossy());
        assert_eq!(
            current.name,
            new_path.file_stem().unwrap().to_string_lossy()
        );
        assert!(spprj_archive::read_project_file(new_path.to_str().unwrap()).is_ok());

        let _ = std::fs::remove_file(original_path);
        let _ = std::fs::remove_file(new_path);
    }

    #[test]
    fn save_snapshot_captures_all_dataset_generations_while_listing_datasets() {
        let state = AppState::new().unwrap();
        {
            let db = state.db.lock().unwrap();
            db.seed_benchmark_table("save-gen-one", "Save Gen One", 2, 2)
                .unwrap();
            db.seed_benchmark_table("save-gen-two", "Save Gen Two", 2, 2)
                .unwrap();
            db.conn()
                .execute(
                    "UPDATE _meta_datasets SET generation = 11 WHERE id = 'save-gen-one'",
                    [],
                )
                .unwrap();
            db.conn()
                .execute(
                    "UPDATE _meta_datasets SET generation = 42 WHERE id = 'save-gen-two'",
                    [],
                )
                .unwrap();
        }

        let destination = std::env::temp_dir().join(format!(
            "stats_playground_save_generations_{}.spprj",
            uuid::Uuid::new_v4()
        ));
        let current_project = ProjectInfo {
            name: "Save Generations".to_string(),
            file_path: destination.to_string_lossy().to_string(),
            created_at: "2026-08-23T00:00:00Z".to_string(),
        };
        *state.project.write().unwrap() = Some(current_project.clone());

        let service = ProjectService::new(&state);
        let snapshot = service
            .capture_save_snapshot(current_project, empty_save_request(None))
            .unwrap();

        assert_eq!(snapshot.datasets.len(), 2);
        assert_eq!(snapshot.dataset_generations.len(), 2);
        assert_eq!(
            snapshot.dataset_generations.get("save-gen-one"),
            Some(&11_u64)
        );
        assert_eq!(
            snapshot.dataset_generations.get("save-gen-two"),
            Some(&42_u64)
        );

        let _ = std::fs::remove_file(destination);
    }

    #[test]
    fn save_as_writer_failure_preserves_existing_project_identity_and_destination() {
        let state = AppState::new().unwrap();
        {
            let db = state.db.lock().unwrap();
            db.seed_benchmark_table("save-as-writer-failure", "Save As Writer Failure", 3, 2)
                .unwrap();
        }

        let original_path = std::env::temp_dir().join(format!(
            "stats_playground_save_as_writer_fail_original_{}.spprj",
            uuid::Uuid::new_v4()
        ));
        let new_path = std::env::temp_dir().join(format!(
            "stats_playground_save_as_writer_fail_new_{}.spprj",
            uuid::Uuid::new_v4()
        ));

        *state.project.write().unwrap() = Some(ProjectInfo {
            name: "Before Writer Failure".to_string(),
            file_path: original_path.to_string_lossy().to_string(),
            created_at: "2026-08-23T00:00:00Z".to_string(),
        });

        let service = ProjectService::new(&state);
        service
            .save_project(empty_save_request(None), None)
            .unwrap();

        let failure = service.save_project_with_write_impl(
            empty_save_request(Some(new_path.to_string_lossy().to_string())),
            None,
            |_snapshot, _destination_path, _progress_cb, _save_guard| {
                Err(AppError::FileIO(
                    "injected writer validation/placement failure".to_string(),
                ))
            },
        );
        assert!(
            matches!(failure, Err(AppError::FileIO(message)) if message.contains("injected writer validation/placement failure"))
        );

        let current = state
            .project
            .read()
            .unwrap()
            .clone()
            .expect("project should remain set");
        assert_eq!(current.file_path, original_path.to_string_lossy());
        assert_eq!(current.name, "Before Writer Failure");
        assert!(spprj_archive::read_project_file(original_path.to_str().unwrap()).is_ok());

        let _ = std::fs::remove_file(original_path);
        let _ = std::fs::remove_file(new_path);
    }

    #[test]
    fn save_pipeline_begins_save_guard_before_metadata_snapshot_and_delegates_to_streaming_writer()
    {
        let source = include_str!("project_service.rs");
        let body = source_between(
            source,
            "pub fn save_project(",
            "/// Get current project info",
        );

        assert!(
            body.contains("self.state.save_coordinator.begin_save()"),
            "save_project must acquire SaveGuard before reading mutable metadata"
        );
        assert!(
            body.contains("SaveSnapshot"),
            "save_project must construct a stable SaveSnapshot"
        );
        assert!(
            body.contains("StreamingProjectWriter"),
            "save_project must delegate archive writing to StreamingProjectWriter"
        );
        assert!(
            !body.contains("read_project_file"),
            "save_project must not introduce post-placement read_project_file failure paths"
        );
    }

    #[test]
    fn save_pipeline_snapshot_captures_required_state_fields() {
        let source = include_str!("project_service.rs");
        let body = source_between(
            source,
            "pub fn save_project(",
            "/// Get current project info",
        );

        assert!(body.contains("datasets"));
        assert!(body.contains("dataset_generations"));
        assert!(body.contains("column_display"));
        assert!(body.contains("request"));
    }

    #[test]
    fn legacy_open_normalizes_all_visible_document_names_and_marks_requires_migration() {
        let file_path = std::env::temp_dir().join(format!(
            "sp_legacy_name_migration_{}.spprj",
            uuid::Uuid::new_v4()
        ));

        let manifest = ProjectManifest {
            name: "Legacy Incoming".into(),
            graph_builders_new: Vec::new(),
            graph_new_folders: HashMap::new(),
            version: "3.0.0".into(),
            created_at: "after".into(),
            tables: vec![
                TableEntryRef {
                    id: "t1".into(),
                    name: "Sales".into(),
                    file: "tables/t1.sptb".into(),
                },
                TableEntryRef {
                    id: "t2".into(),
                    name: "sales".into(),
                    file: "tables/t2.sptb".into(),
                },
                TableEntryRef {
                    id: "t3".into(),
                    name: " CON ".into(),
                    file: "tables/t3.sptb".into(),
                },
                TableEntryRef {
                    id: "t4".into(),
                    name: "LPT9.log".into(),
                    file: "tables/t4.sptb".into(),
                },
            ],
            graphs: vec![
                GraphEntryRef {
                    id: "g1".into(),
                    name: "Plot".into(),
                    file: "graphs/g1.spgh".into(),
                },
                GraphEntryRef {
                    id: "g2".into(),
                    name: "plot".into(),
                    file: "graphs/g2.spgh".into(),
                },
            ],
            folders: vec![],
            table_folders: None,
            graph_folders: None,
            fit_y_by_x: vec![
                serde_json::json!({"id": "f1", "name": "Model"}),
                serde_json::json!({"id": "f2", "name": "model"}),
                serde_json::json!({"id": "f3", "name": "A/B"}),
            ],
            fit_y_by_x_folders: HashMap::new(),
            fit_models: vec![],
            fit_model_folders: HashMap::new(),
            report_folders: HashMap::new(),
            distributions: vec![],
            distribution_folders: HashMap::new(),
            analyses: vec![],
            analysis_folders: HashMap::new(),
            tabulates: vec![
                serde_json::json!({"id": "tb1", "name": "model"}),
                serde_json::json!({"id": "tb2", "name": "A/B"}),
            ],
            tabulate_folders: HashMap::new(),
            report_files: vec![],
            fit_y_by_x_files: vec![],
            tabulate_files: vec![],
            snapshot_files: vec![],
            workflow_files: vec![],
            table_transform_files: vec![],
            table_transform_bindings: vec![],
            logical_folders: vec![],
            workflow_runs: vec![],
            lineage_graph: crate::services::workflow_domain::ProjectLineageGraph::default(),
            relationships: vec![],
            dataset_filters: HashMap::new(),
            dataset_generations: None,
            delta_history: None,
            history_timeline: None,
        };

        let mut zip = zip::ZipWriter::new(std::fs::File::create(&file_path).unwrap());
        write_zip_entry(
            &mut zip,
            "manifest.json",
            &serde_json::to_vec_pretty(&manifest).unwrap(),
        );
        write_zip_entry(
            &mut zip,
            "tables/t1.sptb",
            &serde_json::to_vec_pretty(&table_doc("t1", "Sales")).unwrap(),
        );
        write_zip_entry(
            &mut zip,
            "tables/t2.sptb",
            &serde_json::to_vec_pretty(&table_doc("t2", "sales")).unwrap(),
        );
        write_zip_entry(
            &mut zip,
            "tables/t3.sptb",
            &serde_json::to_vec_pretty(&table_doc("t3", " CON ")).unwrap(),
        );
        write_zip_entry(
            &mut zip,
            "tables/t4.sptb",
            &serde_json::to_vec_pretty(&table_doc("t4", "LPT9.log")).unwrap(),
        );
        write_zip_entry(
            &mut zip,
            "graphs/g1.spgh",
            &serde_json::to_vec_pretty(&serde_json::json!({"id": "g1", "name": "Plot"})).unwrap(),
        );
        write_zip_entry(
            &mut zip,
            "graphs/g2.spgh",
            &serde_json::to_vec_pretty(&serde_json::json!({"id": "g2", "name": "plot"})).unwrap(),
        );
        write_zip_entry(
            &mut zip,
            ".snapshots.json",
            &serde_json::to_vec_pretty(&vec![
                serde_json::json!({"id": "s1", "name": "Snap"}),
                serde_json::json!({"id": "s2", "name": "snap"}),
                serde_json::json!({"id": "s3", "name": "LPT1"}),
            ])
            .unwrap(),
        );
        zip.finish().unwrap();

        let state = AppState::new().unwrap();
        let result = ProjectService::new(&state)
            .open_project(file_path.to_str().unwrap(), None)
            .unwrap();

        assert!(result.requires_migration);
        assert_eq!(result.dataset_name_migrations.len(), 3);
        assert_eq!(result.document_name_migrations.len(), 10);

        let migration_keys = result
            .document_name_migrations
            .iter()
            .map(|migration| {
                (
                    migration.id.clone(),
                    migration.kind.clone(),
                    migration.old_name.clone(),
                    migration.new_name.clone(),
                )
            })
            .collect::<std::collections::HashSet<_>>();
        assert!(migration_keys.contains(&(
            "t2".to_string(),
            "table".to_string(),
            "sales".to_string(),
            "sales-2".to_string()
        )));
        assert!(migration_keys.contains(&(
            "t3".to_string(),
            "table".to_string(),
            " CON ".to_string(),
            "CON_".to_string()
        )));
        assert!(migration_keys.contains(&(
            "t4".to_string(),
            "table".to_string(),
            "LPT9.log".to_string(),
            "LPT9.log_".to_string()
        )));
        assert!(migration_keys.contains(&(
            "g2".to_string(),
            "graph".to_string(),
            "plot".to_string(),
            "plot-2".to_string()
        )));
        assert!(migration_keys.contains(&(
            "f2".to_string(),
            "fitYByX".to_string(),
            "model".to_string(),
            "model-2".to_string()
        )));
        assert!(migration_keys.contains(&(
            "f3".to_string(),
            "fitYByX".to_string(),
            "A/B".to_string(),
            "A_B".to_string()
        )));
        assert!(migration_keys.contains(&(
            "tb1".to_string(),
            "tabulate".to_string(),
            "model".to_string(),
            "model-3".to_string()
        )));
        assert!(migration_keys.contains(&(
            "tb2".to_string(),
            "tabulate".to_string(),
            "A/B".to_string(),
            "A_B-2".to_string()
        )));
        assert!(migration_keys.contains(&(
            "s2".to_string(),
            "snapshot".to_string(),
            "snap".to_string(),
            "snap-2".to_string()
        )));
        assert!(migration_keys.contains(&(
            "s3".to_string(),
            "snapshot".to_string(),
            "LPT1".to_string(),
            "LPT1_".to_string()
        )));

        let fit_names = result
            .fit_y_by_x
            .iter()
            .map(|item| {
                item.get("name")
                    .and_then(serde_json::Value::as_str)
                    .unwrap()
            })
            .collect::<Vec<_>>();
        assert_eq!(fit_names, vec!["Model", "model-2", "A_B"]);

        let tabulate_names = result
            .tabulates
            .iter()
            .map(|item| {
                item.get("name")
                    .and_then(serde_json::Value::as_str)
                    .unwrap()
            })
            .collect::<Vec<_>>();
        assert_eq!(tabulate_names, vec!["model-3", "A_B-2"]);

        let snapshot_names = result
            .snapshots
            .iter()
            .map(|item| {
                item.get("name")
                    .and_then(serde_json::Value::as_str)
                    .unwrap()
            })
            .collect::<Vec<_>>();
        assert_eq!(snapshot_names, vec!["Snap", "snap-2", "LPT1_"]);

        let _ = std::fs::remove_file(file_path);
    }

    #[test]
    fn format_v4_missing_indexed_entry_fails_before_live_state_replacement() {
        let state = AppState::new().unwrap();
        {
            let db = state.db.lock().unwrap();
            db.create_empty_table("existing-id", "Existing", &[], &[])
                .unwrap();
        }
        *state.project.write().unwrap() = Some(ProjectInfo {
            name: "Existing Project".into(),
            file_path: "existing.spprj".into(),
            created_at: "before".into(),
        });

        let file_path = std::env::temp_dir().join(format!(
            "sp_v4_missing_indexed_{}.spprj",
            uuid::Uuid::new_v4()
        ));
        let manifest = ProjectManifest {
            name: "Incoming V4".into(),
            graph_builders_new: Vec::new(),
            graph_new_folders: HashMap::new(),
            version: "4.0.0".into(),
            created_at: "after".into(),
            tables: vec![TableEntryRef {
                id: "incoming-id".into(),
                name: "Incoming".into(),
                file: "data/incoming.sptb".into(),
            }],
            graphs: vec![],
            folders: vec![],
            table_folders: Some(HashMap::new()),
            graph_folders: Some(HashMap::new()),
            fit_y_by_x: vec![],
            fit_y_by_x_folders: HashMap::new(),
            fit_models: vec![],
            fit_model_folders: HashMap::new(),
            report_folders: HashMap::new(),
            distributions: vec![],
            distribution_folders: HashMap::new(),
            analyses: vec![],
            analysis_folders: HashMap::new(),
            tabulates: vec![],
            tabulate_folders: HashMap::new(),
            report_files: vec![],
            fit_y_by_x_files: vec![],
            tabulate_files: vec![],
            snapshot_files: vec![],
            workflow_files: vec![],
            table_transform_files: vec![],
            table_transform_bindings: vec![],
            logical_folders: vec![],
            workflow_runs: vec![],
            lineage_graph: crate::services::workflow_domain::ProjectLineageGraph::default(),
            relationships: vec![],
            dataset_filters: HashMap::new(),
            dataset_generations: None,
            delta_history: None,
            history_timeline: None,
        };

        let mut zip = zip::ZipWriter::new(std::fs::File::create(&file_path).unwrap());
        write_zip_entry(
            &mut zip,
            "manifest.json",
            &serde_json::to_vec_pretty(&manifest).unwrap(),
        );
        zip.finish().unwrap();

        let result = ProjectService::new(&state).open_project(file_path.to_str().unwrap(), None);
        assert!(result.is_err());

        let db = state.db.lock().unwrap();
        assert!(db.get_dataset_meta("existing-id").is_ok());
        assert!(db.get_dataset_meta("incoming-id").is_err());
        drop(db);
        assert_eq!(
            state.project.read().unwrap().as_ref().unwrap().name,
            "Existing Project"
        );

        let _ = std::fs::remove_file(file_path);
    }

    #[test]
    fn failed_project_open_preserves_existing_project_and_database() {
        let state = AppState::new().unwrap();
        {
            let db = state.db.lock().unwrap();
            db.create_empty_table("original-id", "Original", &[], &[])
                .unwrap();
        }
        *state.project.write().unwrap() = Some(ProjectInfo {
            name: "Original Project".into(),
            file_path: "original.spprj".into(),
            created_at: "before".into(),
        });

        let valid = table_doc("valid-id", "Valid");
        let mut malformed = table_doc("bad-id", "Bad");
        malformed.columns.push(TableColumn {
            name: "value".into(),
            col_type: "INTEGER".into(),
            width: None,
            format: None,
            extras: None,
            ..Default::default()
        });
        malformed.rows.push(vec![serde_json::json!(1)]);
        let folders = HashMap::new();
        let bundle = spprj_archive::build_bundle(
            "Incoming".into(),
            "3.0.0".into(),
            "after".into(),
            vec![valid, malformed],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            Vec::new(),
            vec![],
            &folders,
            &folders,
            &folders,
            &folders,
            &folders,
            &folders,
            &folders,
            vec![],
            vec![],
        )
        .unwrap();
        let file_path =
            std::env::temp_dir().join(format!("sp_failed_open_{}.spprj", uuid::Uuid::new_v4()));
        spprj_archive::write_project_archive(&bundle, file_path.to_str().unwrap()).unwrap();

        let service = ProjectService::new(&state);
        let result = service.open_project(file_path.to_str().unwrap(), None);
        let _ = std::fs::remove_file(file_path);
        assert!(result.is_err());
        let db = state.db.lock().unwrap();
        assert!(db.get_dataset_meta("original-id").is_ok());
        assert!(db.get_dataset_meta("valid-id").is_err());
        drop(db);
        assert_eq!(
            state.project.read().unwrap().as_ref().unwrap().name,
            "Original Project"
        );
    }

    #[test]
    fn open_project_migrates_conflicting_legacy_graph_filters() {
        let state = AppState::new().unwrap();
        let mut graphs = spprj_archive::build_graph_docs(vec![
            serde_json::json!({
                "id": "graph-filtered",
                "name": "Filtered",
                "sourceDatasetId": "table-a",
            }),
            serde_json::json!({
                "id": "graph-empty",
                "name": "Empty",
                "sourceDatasetId": "table-a",
            }),
        ]);
        graphs[0].body.insert(
            "filters".to_string(),
            serde_json::json!([{
                "id": "rule-1",
                "op": "AND",
                "rule": {
                    "kind": "continuous",
                    "field": { "name": "Length", "type": "continuous" },
                    "min": 1.0,
                    "max": 5.0
                }
            }]),
        );
        graphs[1]
            .body
            .insert("filters".to_string(), serde_json::json!([]));
        let folders = HashMap::new();
        let bundle = spprj_archive::build_bundle(
            "Legacy Filters".to_string(),
            "4.0.0".to_string(),
            "2026-09-14T00:00:00Z".to_string(),
            vec![table_doc("table-a", "Measurements")],
            graphs,
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            &folders,
            &folders,
            &folders,
            &folders,
            &folders,
            &folders,
            &folders,
            vec![],
            vec![],
        )
        .unwrap();
        let file_path = std::env::temp_dir().join(format!(
            "sp_legacy_filter_conflict_{}.spprj",
            uuid::Uuid::new_v4()
        ));
        spprj_archive::write_legacy_project_archive_for_test(&bundle, file_path.to_str().unwrap())
            .unwrap();

        let result = ProjectService::new(&state)
            .open_project(file_path.to_str().unwrap(), None)
            .unwrap();

        assert!(result.requires_migration);
        assert_eq!(result.dataset_filter_migration_conflicts, vec!["table-a"]);
        assert!(result.dataset_filters.is_empty());
        assert!(result.graph_builders.iter().all(|graph| graph
            .as_object()
            .is_some_and(|body| !body.contains_key("filters"))));

        let _ = std::fs::remove_file(file_path);
    }

    #[test]
    fn future_project_format_is_rejected_before_live_state_replacement() {
        let state = AppState::new().unwrap();
        *state.project.write().unwrap() = Some(ProjectInfo {
            name: "Existing Project".into(),
            file_path: "existing.spprj".into(),
            created_at: "before".into(),
        });

        let file_path =
            std::env::temp_dir().join(format!("sp_future_format_{}.spprj", uuid::Uuid::new_v4()));
        let manifest = ProjectManifest {
            name: "Future Project".into(),
            graph_builders_new: Vec::new(),
            graph_new_folders: HashMap::new(),
            version: "5.0.0".into(),
            created_at: "after".into(),
            tables: vec![],
            graphs: vec![],
            folders: vec![],
            table_folders: Some(HashMap::new()),
            graph_folders: Some(HashMap::new()),
            fit_y_by_x: vec![],
            fit_y_by_x_folders: HashMap::new(),
            fit_models: vec![],
            fit_model_folders: HashMap::new(),
            report_folders: HashMap::new(),
            distributions: vec![],
            distribution_folders: HashMap::new(),
            analyses: vec![],
            analysis_folders: HashMap::new(),
            tabulates: vec![],
            tabulate_folders: HashMap::new(),
            report_files: vec![],
            fit_y_by_x_files: vec![],
            tabulate_files: vec![],
            snapshot_files: vec![],
            workflow_files: vec![],
            table_transform_files: vec![],
            table_transform_bindings: vec![],
            logical_folders: vec![],
            workflow_runs: vec![],
            lineage_graph: crate::services::workflow_domain::ProjectLineageGraph::default(),
            relationships: vec![],
            dataset_filters: HashMap::new(),
            dataset_generations: None,
            delta_history: None,
            history_timeline: None,
        };

        let mut zip = zip::ZipWriter::new(std::fs::File::create(&file_path).unwrap());
        write_zip_entry(
            &mut zip,
            "manifest.json",
            &serde_json::to_vec_pretty(&manifest).unwrap(),
        );
        zip.finish().unwrap();

        let error =
            match ProjectService::new(&state).open_project(file_path.to_str().unwrap(), None) {
                Ok(_) => panic!("future project versions must be rejected"),
                Err(error) => error,
            };
        assert!(matches!(error, AppError::InvalidParam(message) if message.contains("5.0.0")));
        assert_eq!(
            state.project.read().unwrap().as_ref().unwrap().name,
            "Existing Project"
        );

        let _ = std::fs::remove_file(file_path);
    }
}

#[cfg(all(test,feature="project-v5"))]
mod native_table_export_tests {
    use super::*;
    use crate::{models::project_persistence::{ProjectRecordPatch,ProjectSettingWrite},services::{project_database::ProjectDatabase,project_native_service::NativeProjectService,row_order_update_boundary::{begin_row_order_update,RowOrderUpdateKind}}};
    #[test]
    fn native_table_export_preserves_display_and_visible_row_order() {
        let dir=tempfile::tempdir().unwrap();let path=dir.path().join("native.spprj");let output=dir.path().join("data.sptb");
        let db=ProjectDatabase::create(&path,false).unwrap();
        let table=db.with_engine(|engine| {
            let meta=engine.create_table_from_rows("export-table",&crate::models::table::CreateTableFromRowsRequest{name:"Data".into(),column_names:vec!["value".into()],column_types:vec!["BIGINT".into()],rows:vec![vec![serde_json::json!(11)],vec![serde_json::json!(22)]]})?;
            crate::services::project_catalog::ProjectCatalog::new(engine).publish_table(&meta,"")?;Ok(meta)
        }).unwrap();
        db.with_engine(|engine| {
            let props=vec![crate::models::table::ColumnDisplayProps{col_index:0,width:Some(177.0),format:None,extras:None}];
            let value=crate::services::project_column_settings::replacement(engine,&table.id,&props)?;
            crate::services::project_catalog::ProjectCatalog::new(engine).apply_patch(&ProjectRecordPatch{settings:vec![ProjectSettingWrite{key:format!("display:{}",table.id),expected_revision:None,value}],..Default::default()})?;
            let physical=DuckDbEngine::quote_identifier(&DuckDbEngine::internal_table_name(&table.id));let mut order=begin_row_order_update(engine,&physical,RowOrderUpdateKind::GlobalUnbounded)?;
            order.update_by_id(engine,&physical,1,Some(20))?;order.update_by_id(engine,&physical,2,Some(10))?;order.finish();engine.rebuild_natural_anchors(&table.id,table.generation)?;Ok(())
        }).unwrap();db.shutdown().unwrap();
        let state=AppState::new().unwrap();let native=NativeProjectService::new(&state);let opened=native.open(&path,false).unwrap();
        let _lease=crate::services::project_export::acquire_export_project(&state,Some(opened.epoch)).unwrap();
        ProjectService::new(&state).export_table(&table.id,output.to_str().unwrap()).unwrap();
        let exported=spprj_archive::read_table_file(output.to_str().unwrap()).unwrap();
        assert_eq!(exported.rows.iter().map(|row|row[0].as_i64().unwrap()).collect::<Vec<_>>(),vec![2,1]);
        assert_eq!(exported.columns[0].width,Some(177.0));
    }
}
