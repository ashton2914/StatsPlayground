//! Spprj archive layer.
//!
//! `.spprj` files are ZIP containers. In v4 the payload layout is flat and
//! name-derived while folder trees remain manifest metadata for the UI:
//!
//! ```text
//! manifest.json                ProjectManifest (project metadata + index)
//! data/<name>.sptb             TableDoc as JSON (one per dataset)
//! data/<name>.spgh             GraphDoc as JSON (one per graph builder)
//! data/<name>.spf              Fit/Tabulate docs (indexed in manifest)
//! snapshots/<name>.json        Snapshot docs (indexed in manifest)
//! .history.json                opaque [HistoryEntry] (optional)
//! .snapshots.json              legacy snapshot fallback (optional)
//! history/change_sets.json     compact table change-set metadata (optional)
//! history/snapshots/<uuid>.parquet typed compact-history snapshots (optional)
//! ```
//!
//! v3 and earlier archives may still include legacy logical folder paths.
//! Readers keep backward compatibility, and v4 writes normalize back to the
//! flat layout above.
//!
//! Design principle (issue #7): an `.spprj` is conceptually just a folder of
//! files. The folder a `.sptb` / `.spgh` lives in is encoded ONLY by its
//! archive path — never duplicated inside the file body or as a separate
//! `folder` field on the manifest entry. `manifest.json` is pure metadata:
//! project name, version, created_at, the list of folders that exist
//! (including empty ones), and a `{id → file}` index for tables and graphs.
//!
//! v1 `.spprj` files (`tables/<uuid>.sptb`, `graphs/<uuid>.spgh`, no folders)
//! still open: the reader does NOT migrate at read time. Migration to v2
//! happens implicitly on the next save, when the writer re-derives filenames
//! from display names and lays them out under the user's folder tree.
//!
//! Even older legacy single-file JSON `.spprj` documents are still detected
//! via a first-byte sniff and parsed via `LegacySpprj`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Cursor, Read, Seek, SeekFrom, Write};
use std::path::Path;

use serde::de::{DeserializeSeed, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::AppError;
use crate::models::table::ColumnDisplayProps;
use crate::services::streaming_table_reader::{
    scan_table_header, stream_table_rows, StreamedTableHeader, TableBatchSink, TableHeaderScan,
};
use crate::services::workflow_domain;

#[cfg(test)]
type BeforeDestinationMutationHook = Box<dyn Fn(&str, &str) -> Result<(), AppError>>;

#[cfg(test)]
type ValidateTableEntryOpenHook = Box<dyn Fn(&str, u64, u64) -> Result<(), AppError>>;

#[cfg(test)]
thread_local! {
    static BEFORE_DESTINATION_MUTATION_HOOK: std::cell::RefCell<Option<BeforeDestinationMutationHook>> =
        std::cell::RefCell::new(None);
    static VALIDATE_TABLE_ENTRY_OPEN_HOOK: std::cell::RefCell<Option<ValidateTableEntryOpenHook>> =
        std::cell::RefCell::new(None);
}

#[cfg(test)]
pub(crate) fn install_test_before_destination_mutation_hook(
    hook: Option<BeforeDestinationMutationHook>,
) {
    BEFORE_DESTINATION_MUTATION_HOOK.with(|slot| {
        *slot.borrow_mut() = hook;
    });
}

#[cfg(test)]
pub(crate) fn install_test_validate_table_entry_open_hook(
    hook: Option<ValidateTableEntryOpenHook>,
) {
    VALIDATE_TABLE_ENTRY_OPEN_HOOK.with(|slot| {
        *slot.borrow_mut() = hook;
    });
}

#[cfg(test)]
fn run_before_destination_mutation_hook(path: &str, tmp_path: &str) -> Result<(), AppError> {
    BEFORE_DESTINATION_MUTATION_HOOK.with(|slot| {
        if let Some(hook) = slot.borrow().as_ref() {
            hook(path, tmp_path)?;
        }
        Ok(())
    })
}

#[cfg(test)]
fn run_validate_table_entry_open_hook(
    entry_name: &str,
    entry_size: u64,
    body_bytes_read: u64,
) -> Result<(), AppError> {
    VALIDATE_TABLE_ENTRY_OPEN_HOOK.with(|slot| {
        if let Some(hook) = slot.borrow().as_ref() {
            hook(entry_name, entry_size, body_bytes_read)?;
        }
        Ok(())
    })
}

#[cfg(not(test))]
fn run_validate_table_entry_open_hook(
    _entry_name: &str,
    _entry_size: u64,
    _body_bytes_read: u64,
) -> Result<(), AppError> {
    Ok(())
}

#[cfg(not(test))]
fn run_before_destination_mutation_hook(_path: &str, _tmp_path: &str) -> Result<(), AppError> {
    Ok(())
}

// ----------------------------------------------------------------------------
// Public document types — these are the in-memory representation. The on-disk
// JSON shape mirrors the field names exactly (camelCase via serde rename).
// ----------------------------------------------------------------------------

/// The top-level index for a `.spprj` archive. Stored as `manifest.json`.
///
/// Per-dataset and per-graph payloads are NOT inlined here — they live in
/// separate ZIP entries pointed to by `tables` / `graphs` relative paths. This
/// is what enables "open just one table" and "share a single graph" workflows.
#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ProjectManifest {
    pub name: String,
    pub version: String,
    pub created_at: String,
    /// Index of table entries.
    #[serde(default)]
    pub tables: Vec<TableEntryRef>,
    /// Index of graph entries.
    #[serde(default)]
    pub graphs: Vec<GraphEntryRef>,
    #[serde(default)]
    pub graph_builders_new: Vec<DocumentEntryRef>,
    #[serde(default)]
    pub graph_new_folders: HashMap<String, String>,
    /// All folders that exist in the project, including empty ones.
    /// Paths use `/` as the separator and never start or end with `/`.
    /// Implicit ancestors (e.g. `a` for `a/b`) are still listed explicitly.
    #[serde(default)]
    pub folders: Vec<String>,
    /// `tableId -> folder path` manifest metadata. Missing means a legacy
    /// archive whose folder layout must be derived from entry paths.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table_folders: Option<HashMap<String, String>>,
    /// `graphId -> folder path` manifest metadata. Missing means a legacy
    /// archive whose folder layout must be derived from entry paths.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graph_folders: Option<HashMap<String, String>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fit_y_by_x: Vec<serde_json::Value>,
    #[serde(default)]
    pub fit_y_by_x_folders: HashMap<String, String>,
    #[serde(default)]
    pub fit_models: Vec<serde_json::Value>,
    #[serde(default)]
    pub fit_model_folders: HashMap<String, String>,
    #[serde(default)]
    pub report_folders: HashMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tabulates: Vec<serde_json::Value>,
    #[serde(default)]
    pub tabulate_folders: HashMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub report_files: Vec<DocumentEntryRef>,
    #[serde(default)]
    pub fit_y_by_x_files: Vec<DocumentEntryRef>,
    #[serde(default)]
    pub distributions: Vec<DocumentEntryRef>,
    #[serde(default)]
    pub distribution_folders: HashMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub analyses: Vec<DocumentEntryRef>,
    #[serde(default)]
    pub analysis_folders: HashMap<String, String>,
    #[serde(default)]
    pub tabulate_files: Vec<DocumentEntryRef>,
    #[serde(default)]
    pub snapshot_files: Vec<SnapshotEntryRef>,
    #[serde(default)]
    pub workflow_files: Vec<WorkflowEntryRef>,
    #[serde(default)]
    pub table_transform_files: Vec<TableTransformEntryRef>,
    #[serde(default)]
    pub table_transform_bindings:
        Vec<crate::services::table_transform_service::TableTransformProjectBinding>,
    #[serde(default)]
    pub logical_folders: Vec<workflow_domain::LogicalFolder>,
    #[serde(default)]
    pub workflow_runs: Vec<workflow_domain::WorkflowRun>,
    #[serde(
        default,
        skip_serializing_if = "workflow_domain::project_lineage_graph_is_default"
    )]
    pub lineage_graph: workflow_domain::ProjectLineageGraph,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub relationships: Vec<ProjectRelationship>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub dataset_filters: DatasetFilters,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dataset_generations: Option<HashMap<String, u64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delta_history: Option<DeltaHistoryRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history_timeline: Option<crate::services::table_history_archive::HistoryTimelineRef>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeltaHistoryRef {
    pub change_sets_file: String,
    #[serde(default)]
    pub snapshots: Vec<DeltaHistorySnapshotRef>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeltaHistorySnapshotRef {
    pub change_set_id: String,
    pub file: String,
    pub table_name: String,
    pub columns: Vec<DeltaHistorySnapshotColumn>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeltaHistorySnapshotColumn {
    pub name: String,
    pub duckdb_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transport_type: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DeltaHistoryArchive {
    pub version: u32,
    pub change_sets: Vec<DeltaHistoryChangeSet>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DeltaHistoryChangeSet {
    pub id: String,
    pub dataset_id: String,
    pub storage_kind: String,
    pub generation: u64,
    pub operation: String,
    pub before_generation: u64,
    pub after_generation: u64,
    pub snapshot_table: Option<String>,
    pub applied: bool,
    pub rows: Vec<DeltaHistoryRow>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub row_order_rebalances: Vec<DeltaHistoryRowOrderRebalance>,
    pub columns: Vec<DeltaHistoryColumn>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DeltaHistoryRow {
    pub ordinal: i32,
    pub row_id: i64,
    #[serde(default, with = "optional_i128_string")]
    pub row_order: Option<i128>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DeltaHistoryRowOrderRebalance {
    pub ordinal: i32,
    pub row_id: i64,
    #[serde(default, with = "optional_i128_string")]
    pub before_row_order: Option<i128>,
    #[serde(default, with = "optional_i128_string")]
    pub after_row_order: Option<i128>,
}

mod optional_i128_string {
    use serde::{Deserialize, Deserializer, Serializer};
    use serde_json::value::RawValue;

    pub fn serialize<S>(value: &Option<i128>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match value {
            Some(value) => serializer.serialize_some(&value.to_string()),
            None => serializer.serialize_none(),
        }
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Option<i128>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let Some(raw) = Option::<Box<RawValue>>::deserialize(deserializer)? else {
            return Ok(None);
        };
        let raw = raw.get();
        let decimal = if raw.starts_with('"') {
            serde_json::from_str::<String>(raw).map_err(serde::de::Error::custom)?
        } else {
            raw.to_string()
        };
        let value = decimal
            .parse::<i128>()
            .map_err(serde::de::Error::custom)?;
        if value.to_string() != decimal {
            return Err(serde::de::Error::custom(
                "row-order key must be a canonical decimal integer",
            ));
        }
        Ok(Some(value))
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DeltaHistoryColumn {
    pub ordinal: i32,
    pub column_id: String,
    pub col_index: i32,
    pub col_name: String,
    pub col_type: String,
    pub calculated_definition_json: Option<String>,
}

#[derive(Clone)]
pub struct DeltaHistoryBundle {
    pub metadata: DeltaHistoryArchive,
    pub snapshots: Vec<(DeltaHistorySnapshotRef, Vec<u8>)>,
}

pub type DatasetFilters = HashMap<String, Vec<ProjectFilterRuleItem>>;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectFilterRuleItem {
    pub id: String,
    pub op: ProjectFilterOp,
    pub rule: ProjectFilterRule,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Hash)]
pub enum ProjectFilterOp {
    #[serde(rename = "AND")]
    And,
    #[serde(rename = "OR")]
    Or,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectFilterField {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column_id: Option<String>,
    pub name: String,
    #[serde(rename = "type")]
    pub field_type: ProjectFilterFieldType,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum ProjectFilterFieldType {
    Continuous,
    Nominal,
    Ordinal,
    Datetime,
    Id,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ProjectFilterRule {
    Continuous {
        field: ProjectFilterField,
        min: Option<f64>,
        max: Option<f64>,
    },
    Categorical {
        field: ProjectFilterField,
        selected: Vec<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        exclude: bool,
    },
    Date {
        field: ProjectFilterField,
        start: Option<String>,
        end: Option<String>,
    },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum ProjectDocumentKind {
    Table,
    TableTransform,
    Graph,
    Analysis,
    Distribution,
    FitYByX,
    Tabulate,
    Report,
    Snapshot,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum ProjectRelationshipKind {
    DataSource,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDocumentRef {
    pub kind: ProjectDocumentKind,
    pub id: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectRelationship {
    pub kind: ProjectRelationshipKind,
    pub source: ProjectDocumentRef,
    pub target: ProjectDocumentRef,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum DocumentKind {
    GraphBuilderNew,
    FitYByX,
    Report,
    Distribution,
    Analysis,
    Tabulate,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct DocumentEntryRef {
    pub id: String,
    pub name: String,
    pub file: String,
    pub kind: DocumentKind,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotEntryRef {
    pub id: String,
    pub name: String,
    pub file: String,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowEntryRef {
    pub id: String,
    pub name: String,
    pub revision: u64,
    pub file: String,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct TableTransformEntryRef {
    pub id: String,
    pub name: String,
    pub revision: u64,
    pub file: String,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct TableEntryRef {
    pub id: String,
    pub name: String,
    /// Relative path inside the archive — for v2 this is `<folder>/<name>.sptb`
    /// (or `<name>.sptb` at the root). For v1 reads this stays `tables/<id>.sptb`.
    /// The folder is derived from `dirname(file)` on read; never duplicated here.
    pub file: String,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct GraphEntryRef {
    pub id: String,
    /// Display name of the graph, used to derive the archive filename in v2.
    /// v1 manifests didn't have this — defaults to empty string then.
    #[serde(default)]
    pub name: String,
    /// Relative path inside the archive, e.g. `<folder>/<name>.spgh`.
    /// The folder is derived from `dirname(file)` on read; never duplicated here.
    pub file: String,
}

/// One table file (`.sptb`). Self-contained: includes its own id/name so that
/// importing a standalone `.sptb` back into a project doesn't lose anything.
/// Per issue #7, this body does NOT carry folder information — a file is
/// just a file; where it lives is the folder it sits in.
#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct TableDoc {
    pub id: String,
    pub name: String,
    pub source_type: String,
    /// Doc format version — bump if the rows/columns shape changes.
    #[serde(default = "default_doc_version")]
    pub version: String,
    pub columns: Vec<TableColumn>,
    pub rows: Vec<Vec<Value>>,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct TableColumn {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column_id: Option<String>,
    pub name: String,
    pub col_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<TableColumnFormat>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extras: Option<BTreeMap<String, Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calculated: Option<crate::models::calculated_column::ArchivedCalculatedColumn>,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct TableColumnFormat {
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decimals: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
}

/// One graph file (`.spgh`). The body is opaque JSON owned by the frontend
/// (graph builder config). We require an `id` field at the top level so the
/// manifest can index it; `name` is pulled into the named field so the writer
/// can build the archive path. Per issue #7, folder info is NOT carried here.
#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct GraphDoc {
    pub id: String,
    /// Display name — used to derive the `<name>.spgh` filename in v2.
    /// Defaults to empty (the writer falls back to the id then).
    #[serde(default)]
    pub name: String,
    /// Doc format version.
    #[serde(default = "default_doc_version")]
    pub version: String,
    /// Frontend-owned opaque payload (everything except the named fields).
    #[serde(flatten)]
    pub body: serde_json::Map<String, Value>,
}

pub struct DatasetFilterMigration {
    pub dataset_filters: DatasetFilters,
    pub conflicts: Vec<String>,
    pub changed: bool,
}

pub fn migrate_legacy_graph_filters(
    manifest_filters: &DatasetFilters,
    graphs: &mut [GraphDoc],
) -> Result<DatasetFilterMigration, AppError> {
    let mut grouped = HashMap::<String, Vec<Vec<ProjectFilterRuleItem>>>::new();
    let mut changed = false;

    for graph in graphs {
        let Some(raw_filters) = graph.body.remove("filters") else {
            continue;
        };
        changed = true;
        let filters = serde_json::from_value::<Vec<ProjectFilterRuleItem>>(raw_filters)
            .map_err(|error| AppError::FileIO(format!("Invalid legacy graph filters: {error}")))?;
        let dataset_id = graph
            .body
            .get("sourceDatasetId")
            .and_then(Value::as_str)
            .filter(|dataset_id| !dataset_id.is_empty())
            .map(str::to_string);
        let validation_id = dataset_id.as_deref().unwrap_or(&graph.id);
        for (index, rule) in filters.iter().enumerate() {
            validate_dataset_filter_rule_item(validation_id, index, rule)?;
        }
        let Some(dataset_id) = dataset_id else {
            continue;
        };
        grouped.entry(dataset_id).or_default().push(filters);
    }

    let mut dataset_filters = canonicalize_dataset_filters(manifest_filters);
    let mut dataset_ids = grouped.keys().cloned().collect::<Vec<_>>();
    dataset_ids.sort();
    let mut conflicts = Vec::new();

    for dataset_id in dataset_ids {
        if dataset_filters
            .get(&dataset_id)
            .is_some_and(|filters| !filters.is_empty())
        {
            continue;
        }
        let candidates = &grouped[&dataset_id];
        let first = &candidates[0];
        if candidates.iter().all(|candidate| candidate == first) {
            if first.is_empty() {
                dataset_filters.remove(&dataset_id);
            } else {
                dataset_filters.insert(dataset_id, first.clone());
            }
        } else {
            dataset_filters.remove(&dataset_id);
            conflicts.push(dataset_id);
        }
    }

    validate_dataset_filters(&dataset_filters)?;
    Ok(DatasetFilterMigration {
        dataset_filters,
        conflicts,
        changed,
    })
}

fn default_doc_version() -> String {
    "1".to_string()
}

fn table_doc_major_version(version: &str) -> Option<u32> {
    version
        .split('.')
        .next()
        .and_then(|major| major.parse::<u32>().ok())
}

fn is_table_doc_v3(version: &str) -> bool {
    table_doc_major_version(version) == Some(3)
}

pub(crate) struct TableDocValidation {
    pub calculated_columns_by_id:
        HashMap<String, crate::models::calculated_column::ArchivedCalculatedColumn>,
}

fn parse_archive_uuid(context: &str, field: &str, value: &str) -> Result<(), AppError> {
    uuid::Uuid::parse_str(value)
        .map_err(|_| AppError::FileIO(format!("{context} {field} must be a valid UUID")))?;
    Ok(())
}

fn missing_dependency_diagnostic(
    formula_id: &str,
    missing_dependency_ids: Vec<String>,
) -> crate::models::calculated_column::CalculatedColumnDiagnostic {
    crate::models::calculated_column::CalculatedColumnDiagnostic {
        level: crate::models::calculated_column::CalculatedDiagnosticLevel::Error,
        code: "missingDependencyColumns".to_string(),
        message: format!("definition {formula_id} references missing dependency column ids"),
        related_column_ids: missing_dependency_ids,
    }
}

pub(crate) fn validate_table_doc_structure(doc: &TableDoc) -> Result<TableDocValidation, AppError> {
    if !is_table_doc_v3(&doc.version) {
        return Ok(TableDocValidation {
            calculated_columns_by_id: HashMap::new(),
        });
    }

    let mut calculated_columns_by_id = HashMap::new();
    let mut seen_column_ids = HashSet::new();
    let mut seen_formula_ids = HashSet::new();
    let mut present_column_ids = HashSet::new();
    let mut supported_definitions = Vec::new();
    for (index, column) in doc.columns.iter().enumerate() {
        let context = format!("TableDoc {} column[{index}]", doc.id);
        let column_id = column.column_id.as_deref().ok_or_else(|| {
            AppError::FileIO(format!("{context} columnId is required for V3 documents"))
        })?;
        if column_id.is_empty() {
            return Err(AppError::FileIO(format!(
                "{context} columnId is required for V3 documents"
            )));
        }
        parse_archive_uuid(&context, "columnId", column_id)?;
        if !seen_column_ids.insert(column_id.to_string()) {
            return Err(AppError::FileIO(format!(
                "{context} columnId must be unique within a V3 document"
            )));
        }
        present_column_ids.insert(column_id.to_string());

        let Some(calculated) = column.calculated.as_ref() else {
            continue;
        };
        if calculated.output_column_id() != column_id {
            return Err(AppError::FileIO(format!(
                "{context} calculated outputColumnId must match the columnId"
            )));
        }
        if let Some(definition) = calculated.ready_definition() {
            parse_archive_uuid(
                &context,
                "calculated definition formulaId",
                &definition.formula_id,
            )?;
            if !seen_formula_ids.insert(definition.formula_id.clone()) {
                return Err(AppError::FileIO(format!(
                    "{context} calculated definition formulaId must be unique within a V3 document"
                )));
            }
            parse_archive_uuid(
                &context,
                "calculated definition outputColumnId",
                &definition.output_column_id,
            )?;
            for dependency_column_id in &definition.dependency_column_ids {
                parse_archive_uuid(
                    &context,
                    "calculated definition dependencyColumnId",
                    dependency_column_id,
                )?;
            }
            for expression_column_id in
                crate::models::calculated_column::expression_dependency_ids(&definition.expression)
            {
                parse_archive_uuid(
                    &context,
                    "calculated definition expression columnId",
                    &expression_column_id,
                )?;
            }
            supported_definitions.push(definition.clone());
        }
        calculated_columns_by_id.insert(column_id.to_string(), calculated.clone());
    }

    crate::models::calculated_column::validate_definition_graph(&supported_definitions).map_err(
        |diagnostic| {
            AppError::FileIO(format!(
                "TableDoc {} calculated column graph invalid: {}: {}",
                doc.id, diagnostic.code, diagnostic.message
            ))
        },
    )?;

    for definition in supported_definitions {
        let missing_dependency_ids = definition
            .dependency_column_ids
            .iter()
            .filter(|dependency_column_id| !present_column_ids.contains(*dependency_column_id))
            .cloned()
            .collect::<Vec<_>>();
        if missing_dependency_ids.is_empty() {
            continue;
        }

        let Some(calculated) = calculated_columns_by_id.remove(&definition.output_column_id) else {
            continue;
        };
        let mut state = calculated.ready_state().cloned().unwrap_or_default();
        state.status = crate::models::calculated_column::CalculatedColumnStatus::Broken;
        state.diagnostics.push(missing_dependency_diagnostic(
            &definition.formula_id,
            missing_dependency_ids,
        ));
        calculated_columns_by_id.insert(
            definition.output_column_id.clone(),
            calculated.with_ready_state(state),
        );
    }

    Ok(TableDocValidation {
        calculated_columns_by_id,
    })
}

fn validate_table_doc(doc: &TableDoc) -> Result<(), AppError> {
    validate_table_doc_structure(doc).map(|_| ())
}

pub(crate) fn project_archive_table_columns(
    columns: &[crate::engine::duckdb_engine::ArchiveColumnPlan],
    display: Option<&[ColumnDisplayProps]>,
) -> Vec<TableColumn> {
    columns
        .iter()
        .enumerate()
        .map(|(index, column)| {
            let props = display.and_then(|items| items.iter().find(|item| item.col_index == index));
            TableColumn {
                column_id: Some(column.column_id.clone()),
                name: column.name.clone(),
                col_type: column.sql_type.clone(),
                width: props.and_then(|item| item.width),
                format: props.and_then(|item| {
                    item.format.as_ref().map(|format| TableColumnFormat {
                        kind: format.kind.clone(),
                        decimals: format.decimals,
                        currency: format.currency.clone(),
                    })
                }),
                extras: props.and_then(|item| item.extras.clone()),
                calculated: column.calculated.clone(),
            }
        })
        .collect()
}

// ----------------------------------------------------------------------------
// Bundle = the in-memory shape of an entire project, ready to write or just
// loaded from disk. project_service.rs builds this when saving and consumes
// it when loading.
// ----------------------------------------------------------------------------

#[derive(Clone)]
pub struct ProjectBundle {
    pub manifest: ProjectManifest,
    pub tables: Vec<TableDoc>,
    pub graphs: Vec<GraphDoc>,
    pub graph_builders_new: Vec<Value>,
    pub fit_y_by_x: Vec<Value>,
    pub fit_models: Vec<Value>,
    pub reports: Vec<Value>,
    pub distributions: Vec<Value>,
    pub analyses: Vec<Value>,
    pub tabulates: Vec<Value>,
    pub history: Vec<Value>,
    pub snapshots: Vec<Value>,
    pub workflows: Vec<workflow_domain::WorkflowDefinition>,
    pub table_transforms: Vec<crate::services::table_transform_domain::TableTransformDefinition>,
    pub delta_history: Option<DeltaHistoryBundle>,
    pub history_timeline: Option<crate::services::table_history_archive::HistoryTimelineBundle>,
}

// ----------------------------------------------------------------------------
// Legacy single-file `.spprj` JSON format. We keep the old shape verbatim so
// that existing project files on disk still open. New saves always emit the
// new ZIP format.
// ----------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacySpprj {
    name: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    created_at: String,
    #[serde(default)]
    datasets: Vec<LegacyDataset>,
    #[serde(default)]
    history: Option<Vec<Value>>,
    #[serde(default)]
    snapshots: Option<Vec<Value>>,
    #[serde(default)]
    graph_builders: Option<Vec<Value>>,
    #[serde(default)]
    graph_builders_new: Vec<Value>,
    #[serde(default)]
    graph_new_folders: HashMap<String, String>,
    #[serde(default)]
    fit_y_by_x: Option<Vec<Value>>,
    #[serde(default)]
    fit_y_by_x_folders: Option<HashMap<String, String>>,
    #[serde(default)]
    fit_models: Option<Vec<Value>>,
    #[serde(default)]
    fit_model_folders: Option<HashMap<String, String>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyDataset {
    id: String,
    name: String,
    #[serde(default)]
    source_type: String,
    columns: Vec<TableColumn>,
    rows: Vec<Vec<Value>>,
}

// ----------------------------------------------------------------------------
// Read API
// ----------------------------------------------------------------------------

pub(crate) enum ProjectTablePayload {
    Stream {
        entry: TableEntryRef,
        header: StreamedTableHeader,
    },
    Buffered {
        entry: TableEntryRef,
        doc: TableDoc,
    },
}

pub(crate) trait ProjectArchiveTableSink {
    fn restore_streamed(
        &mut self,
        entry: &TableEntryRef,
        header: &StreamedTableHeader,
        archive_header: &StreamedTableHeader,
        reader: &mut dyn Read,
    ) -> Result<(), AppError>;

    fn restore_buffered(&mut self, entry: &TableEntryRef, doc: &TableDoc) -> Result<(), AppError>;
}

pub(crate) struct OpenProjectArchive {
    pub bundle: ProjectBundle,
    table_payloads: Vec<ProjectTablePayload>,
    zip: Option<zip::ZipArchive<std::fs::File>>,
}

impl OpenProjectArchive {
    pub(crate) fn open(path: &str) -> Result<Self, AppError> {
        let mut file = std::fs::File::open(path)?;
        let mut signature = [0u8; 4];
        let signature_len = file.read(&mut signature)?;
        file.seek(SeekFrom::Start(0))?;

        if is_zip(&signature[..signature_len]) {
            let mut zip = zip::ZipArchive::new(file)
                .map_err(|e| AppError::FileIO(format!("Invalid project archive: {e}")))?;
            let (bundle, table_payloads) = read_zip_metadata(&mut zip)?;
            Ok(Self {
                bundle,
                table_payloads,
                zip: Some(zip),
            })
        } else {
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes)?;
            let mut bundle = read_legacy_json(&bytes)?;
            let table_payloads = buffered_table_payloads(&mut bundle);
            Ok(Self {
                bundle,
                table_payloads,
                zip: None,
            })
        }
    }

    pub(crate) fn restore_tables<S: ProjectArchiveTableSink>(
        &mut self,
        sink: &mut S,
    ) -> Result<(), AppError> {
        restore_table_payloads(&self.bundle, &self.table_payloads, self.zip.as_mut(), sink)
    }
}

/// Sniff the first bytes of a file and decide whether it is a ZIP archive
/// (new format) or a JSON document (legacy).
pub fn read_project_file(path: &str) -> Result<ProjectBundle, AppError> {
    let mut archive = OpenProjectArchive::open(path)?;
    let mut sink = CollectingProjectTableSink::default();
    archive.restore_tables(&mut sink)?;
    archive.bundle.tables = sink.tables;
    Ok(archive.bundle)
}

pub fn build_graph_docs(raw_graph_builders: Vec<Value>) -> Vec<GraphDoc> {
    raw_graph_builders
        .into_iter()
        .enumerate()
        .map(|(index, raw)| {
            let (id, name, mut body) = lift_id_name(raw, index);
            body.remove("filters");
            GraphDoc {
                id,
                name,
                version: default_doc_version(),
                body,
            }
        })
        .collect()
}

fn without_standalone_filters(doc: &GraphDoc) -> GraphDoc {
    let mut sanitized = doc.clone();
    sanitized.body.remove("filters");
    sanitized
}

pub fn validate_archive_manifest_and_entries(
    archive_path: &Path,
    expected_manifest: &ProjectManifest,
    expected_extra_entries: &[&str],
) -> Result<(), AppError> {
    let file = std::fs::File::open(archive_path)?;
    let mut zip = zip::ZipArchive::new(file)
        .map_err(|e| AppError::FileIO(format!("Invalid project archive during validation: {e}")))?;

    let mut manifest_entry = zip
        .by_name("manifest.json")
        .map_err(|e| AppError::FileIO(format!("Project archive missing manifest.json: {e}")))?;
    let mut manifest_bytes = Vec::new();
    manifest_entry
        .read_to_end(&mut manifest_bytes)
        .map_err(|e| AppError::FileIO(format!("Failed reading manifest.json: {e}")))?;
    drop(manifest_entry);

    let actual_manifest: ProjectManifest = serde_json::from_slice(&manifest_bytes)
        .map_err(|e| AppError::FileIO(format!("Invalid manifest.json during validation: {e}")))?;

    let expected_json = serde_json::to_value(expected_manifest)
        .map_err(|e| AppError::FileIO(format!("Failed to encode expected manifest: {e}")))?;
    let actual_json = serde_json::to_value(&actual_manifest)
        .map_err(|e| AppError::FileIO(format!("Failed to encode actual manifest: {e}")))?;
    if expected_json != actual_json {
        return Err(AppError::FileIO(
            "Validated archive manifest differs from expected snapshot".to_string(),
        ));
    }

    validate_manifest_entry_refs(expected_manifest)?;
    read_indexed_values(
        &mut zip,
        &expected_manifest.graph_builders_new,
        DocumentKind::GraphBuilderNew,
        true,
    )?;
    let strict_v4_name_checks = is_format_v4(&expected_manifest.version);

    for table in &expected_manifest.tables {
        let table_entry = zip.by_name(&table.file).map_err(|e| {
            AppError::FileIO(format!("Archive missing table entry {}: {e}", table.file))
        })?;
        run_validate_table_entry_open_hook(&table.file, table_entry.size(), 0)?;
        drop(table_entry);
    }
    for graph in &expected_manifest.graphs {
        let mut graph_entry = zip.by_name(&graph.file).map_err(|e| {
            AppError::FileIO(format!("Archive missing graph entry {}: {e}", graph.file))
        })?;
        let mut graph_bytes = Vec::new();
        graph_entry.read_to_end(&mut graph_bytes).map_err(|e| {
            AppError::FileIO(format!("Failed reading graph entry {}: {e}", graph.file))
        })?;
        let doc = parse_graph_doc(&graph_bytes, &graph.id).map_err(|e| {
            AppError::FileIO(format!(
                "Archive graph entry {} is invalid: {e}",
                graph.file
            ))
        })?;
        if doc.id != graph.id {
            return Err(AppError::FileIO(format!(
                "Archive graph id mismatch in {}: manifest={}, body={}",
                graph.file, graph.id, doc.id
            )));
        }
        if strict_v4_name_checks && doc.name != graph.name {
            return Err(AppError::FileIO(format!(
                "Archive graph name mismatch in {}: manifest={}, body={}",
                graph.file, graph.name, doc.name
            )));
        }
    }
    for entry in &expected_manifest.report_files {
        let mut doc_entry = zip.by_name(&entry.file).map_err(|e| {
            AppError::FileIO(format!("Archive missing report entry {}: {e}", entry.file))
        })?;
        let value: Value = serde_json::from_reader(&mut doc_entry).map_err(|e| {
            AppError::FileIO(format!(
                "Archive report entry {} is not valid JSON: {e}",
                entry.file
            ))
        })?;
        let body_id = value.get("id").and_then(Value::as_str).ok_or_else(|| {
            AppError::FileIO(format!("Archive report entry {} missing id", entry.file))
        })?;
        if body_id != entry.id {
            return Err(AppError::FileIO(format!(
                "Archive report id mismatch in {}: manifest={}, body={}",
                entry.file, entry.id, body_id
            )));
        }
        if strict_v4_name_checks {
            let body_name = value_required_name(&value, &entry.file, "report")?;
            if body_name != entry.name {
                return Err(AppError::FileIO(format!(
                    "Archive report name mismatch in {}: manifest={}, body={}",
                    entry.file, entry.name, body_name
                )));
            }
        }
        validate_report_value(&value, &entry.file)?;
    }
    for entry in &expected_manifest.fit_y_by_x_files {
        let mut doc_entry = zip.by_name(&entry.file).map_err(|e| {
            AppError::FileIO(format!("Archive missing fit entry {}: {e}", entry.file))
        })?;
        let value: Value = serde_json::from_reader(&mut doc_entry).map_err(|e| {
            AppError::FileIO(format!(
                "Archive fit entry {} is not valid JSON: {e}",
                entry.file
            ))
        })?;
        let body_id = value.get("id").and_then(Value::as_str).ok_or_else(|| {
            AppError::FileIO(format!("Archive fit entry {} missing id", entry.file))
        })?;
        if body_id != entry.id {
            return Err(AppError::FileIO(format!(
                "Archive fit id mismatch in {}: manifest={}, body={}",
                entry.file, entry.id, body_id
            )));
        }
        if strict_v4_name_checks {
            let body_name = value_required_name(&value, &entry.file, "fit")?;
            if body_name != entry.name {
                return Err(AppError::FileIO(format!(
                    "Archive fit name mismatch in {}: manifest={}, body={}",
                    entry.file, entry.name, body_name
                )));
            }
        }
    }
    for entry in &expected_manifest.distributions {
        let mut doc_entry = zip.by_name(&entry.file).map_err(|e| {
            AppError::FileIO(format!(
                "Archive missing distribution entry {}: {e}",
                entry.file
            ))
        })?;
        let value: Value = serde_json::from_reader(&mut doc_entry).map_err(|e| {
            AppError::FileIO(format!(
                "Archive distribution entry {} is not valid JSON: {e}",
                entry.file
            ))
        })?;
        let body_id = value.get("id").and_then(Value::as_str).ok_or_else(|| {
            AppError::FileIO(format!(
                "Archive distribution entry {} missing id",
                entry.file
            ))
        })?;
        if body_id != entry.id {
            return Err(AppError::FileIO(format!(
                "Archive distribution id mismatch in {}: manifest={}, body={}",
                entry.file, entry.id, body_id
            )));
        }
        if strict_v4_name_checks {
            let body_name = value_required_name(&value, &entry.file, "distribution")?;
            if body_name != entry.name {
                return Err(AppError::FileIO(format!(
                    "Archive distribution name mismatch in {}: manifest={}, body={}",
                    entry.file, entry.name, body_name
                )));
            }
        }
        validate_legacy_distribution_value(&value, &entry.file)?;
    }
    for entry in &expected_manifest.analyses {
        let mut doc_entry = zip.by_name(&entry.file).map_err(|e| {
            AppError::FileIO(format!(
                "Archive missing analysis entry {}: {e}",
                entry.file
            ))
        })?;
        let value: Value = serde_json::from_reader(&mut doc_entry).map_err(|e| {
            AppError::FileIO(format!(
                "Archive analysis entry {} is not valid JSON: {e}",
                entry.file
            ))
        })?;
        let body_id = value.get("id").and_then(Value::as_str).ok_or_else(|| {
            AppError::FileIO(format!("Archive analysis entry {} missing id", entry.file))
        })?;
        if body_id != entry.id {
            return Err(AppError::FileIO(format!(
                "Archive analysis id mismatch in {}: manifest={}, body={}",
                entry.file, entry.id, body_id
            )));
        }
        if strict_v4_name_checks {
            let body_name = value_required_name(&value, &entry.file, "analysis")?;
            if body_name != entry.name {
                return Err(AppError::FileIO(format!(
                    "Archive analysis name mismatch in {}: manifest={}, body={}",
                    entry.file, entry.name, body_name
                )));
            }
        }
        validate_analysis_value(&value, &entry.file)?;
    }
    for entry in &expected_manifest.tabulate_files {
        let mut doc_entry = zip.by_name(&entry.file).map_err(|e| {
            AppError::FileIO(format!(
                "Archive missing tabulate entry {}: {e}",
                entry.file
            ))
        })?;
        let value: Value = serde_json::from_reader(&mut doc_entry).map_err(|e| {
            AppError::FileIO(format!(
                "Archive tabulate entry {} is not valid JSON: {e}",
                entry.file
            ))
        })?;
        let body_id = value.get("id").and_then(Value::as_str).ok_or_else(|| {
            AppError::FileIO(format!("Archive tabulate entry {} missing id", entry.file))
        })?;
        if body_id != entry.id {
            return Err(AppError::FileIO(format!(
                "Archive tabulate id mismatch in {}: manifest={}, body={}",
                entry.file, entry.id, body_id
            )));
        }
        if strict_v4_name_checks {
            let body_name = value_required_name(&value, &entry.file, "tabulate")?;
            if body_name != entry.name {
                return Err(AppError::FileIO(format!(
                    "Archive tabulate name mismatch in {}: manifest={}, body={}",
                    entry.file, entry.name, body_name
                )));
            }
        }
    }
    for entry in &expected_manifest.snapshot_files {
        let mut doc_entry = zip.by_name(&entry.file).map_err(|e| {
            AppError::FileIO(format!(
                "Archive missing snapshot entry {}: {e}",
                entry.file
            ))
        })?;
        let value: Value = serde_json::from_reader(&mut doc_entry).map_err(|e| {
            AppError::FileIO(format!(
                "Archive snapshot entry {} is not valid JSON: {e}",
                entry.file
            ))
        })?;
        let body_id = value.get("id").and_then(Value::as_str).ok_or_else(|| {
            AppError::FileIO(format!("Archive snapshot entry {} missing id", entry.file))
        })?;
        if body_id != entry.id {
            return Err(AppError::FileIO(format!(
                "Archive snapshot id mismatch in {}: manifest={}, body={}",
                entry.file, entry.id, body_id
            )));
        }
        if strict_v4_name_checks {
            let body_name = value_required_name(&value, &entry.file, "snapshot")?;
            if body_name != entry.name {
                return Err(AppError::FileIO(format!(
                    "Archive snapshot name mismatch in {}: manifest={}, body={}",
                    entry.file, entry.name, body_name
                )));
            }
        }
    }
    for entry in &expected_manifest.workflow_files {
        let mut workflow_entry = zip.by_name(&entry.file).map_err(|e| {
            AppError::FileIO(format!(
                "Archive missing workflow entry {}: {e}",
                entry.file
            ))
        })?;
        let workflow: workflow_domain::WorkflowDefinition =
            serde_json::from_reader(&mut workflow_entry).map_err(|e| {
                AppError::FileIO(format!(
                    "Archive workflow entry {} is not valid JSON: {e}",
                    entry.file
                ))
            })?;
        if workflow.id != entry.id {
            return Err(AppError::FileIO(format!(
                "Archive workflow id mismatch in {}: manifest={}, body={}",
                entry.file, entry.id, workflow.id
            )));
        }
        if workflow.revision != entry.revision {
            return Err(AppError::FileIO(format!(
                "Archive workflow revision mismatch in {}: manifest={}, body={}",
                entry.file, entry.revision, workflow.revision
            )));
        }
        if strict_v4_name_checks && workflow.name != entry.name {
            return Err(AppError::FileIO(format!(
                "Archive workflow name mismatch in {}: manifest={}, body={}",
                entry.file, entry.name, workflow.name
            )));
        }
    }
    if expected_manifest.history_timeline.is_some() {
        read_history_timeline(&mut zip, expected_manifest.history_timeline.as_ref())?;
    } else {
        read_delta_history(&mut zip, expected_manifest.delta_history.as_ref())?;
    }
    for entry in expected_extra_entries {
        let mut extra_entry = zip
            .by_name(entry)
            .map_err(|e| AppError::FileIO(format!("Archive missing entry {}: {e}", entry)))?;
        serde_json::from_reader::<_, serde::de::IgnoredAny>(&mut extra_entry).map_err(|e| {
            AppError::FileIO(format!("Archive entry {} is not valid JSON: {e}", entry))
        })?;
    }

    Ok(())
}

pub fn count_project_rows_streaming(path: &str) -> Result<usize, AppError> {
    let bytes = std::fs::read(path)?;
    if !is_zip(&bytes) {
        let bundle = read_legacy_json(&bytes)?;
        return Ok(bundle.tables.iter().map(|table| table.rows.len()).sum());
    }

    let cursor = Cursor::new(bytes);
    let mut zip = zip::ZipArchive::new(cursor)
        .map_err(|e| AppError::FileIO(format!("Invalid project archive: {e}")))?;

    let manifest_bytes = read_entry_bytes(&mut zip, "manifest.json")
        .ok_or_else(|| AppError::FileIO("Project archive missing manifest.json".into()))?;
    let manifest: ProjectManifest = serde_json::from_slice(&manifest_bytes)
        .map_err(|e| AppError::FileIO(format!("Invalid manifest.json: {e}")))?;

    let mut total_rows = 0usize;
    for table in manifest.tables {
        let mut table_entry = zip
            .by_name(&table.file)
            .map_err(|e| AppError::FileIO(format!("Missing table entry: {} ({e})", table.file)))?;
        total_rows = total_rows.saturating_add(count_rows_in_table_json(&mut table_entry)?);
    }

    Ok(total_rows)
}

fn count_rows_in_table_json<R: Read>(reader: R) -> Result<usize, AppError> {
    struct RowsCountSeed;

    impl<'de> DeserializeSeed<'de> for RowsCountSeed {
        type Value = usize;

        fn deserialize<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
        where
            D: serde::Deserializer<'de>,
        {
            struct RowsVisitor;

            impl<'de> Visitor<'de> for RowsVisitor {
                type Value = usize;

                fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                    formatter.write_str("a JSON array of table rows")
                }

                fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
                where
                    A: SeqAccess<'de>,
                {
                    let mut count = 0usize;
                    while seq.next_element::<IgnoredAny>()?.is_some() {
                        count = count.saturating_add(1);
                    }
                    Ok(count)
                }
            }

            deserializer.deserialize_seq(RowsVisitor)
        }
    }

    struct TableVisitor;

    impl<'de> Visitor<'de> for TableVisitor {
        type Value = usize;

        fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
            formatter.write_str("a table JSON object")
        }

        fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
        where
            A: MapAccess<'de>,
        {
            let mut rows_count: Option<usize> = None;
            while let Some(key) = map.next_key::<String>()? {
                if key == "rows" {
                    rows_count = Some(map.next_value_seed(RowsCountSeed)?);
                } else {
                    let _: IgnoredAny = map.next_value()?;
                }
            }
            rows_count.ok_or_else(|| serde::de::Error::missing_field("rows"))
        }
    }

    let mut deserializer = serde_json::Deserializer::from_reader(reader);
    let row_count = serde::de::Deserializer::deserialize_any(&mut deserializer, TableVisitor)
        .map_err(|e| AppError::FileIO(format!("Invalid table JSON while counting rows: {e}")))?;
    deserializer
        .end()
        .map_err(|e| AppError::FileIO(format!("Trailing table JSON content: {e}")))?;
    Ok(row_count)
}

fn is_zip(bytes: &[u8]) -> bool {
    bytes.len() >= 4 && &bytes[..2] == b"PK"
}

fn read_zip_bundle(bytes: &[u8]) -> Result<ProjectBundle, AppError> {
    let cursor = Cursor::new(bytes);
    let mut zip = zip::ZipArchive::new(cursor)
        .map_err(|e| AppError::FileIO(format!("Invalid project archive: {}", e)))?;
    let (mut bundle, table_payloads) = read_zip_metadata(&mut zip)?;
    let mut sink = CollectingProjectTableSink::default();
    restore_table_payloads(&bundle, &table_payloads, Some(&mut zip), &mut sink)?;
    bundle.tables = sink.tables;
    Ok(bundle)
}

fn read_zip_metadata<R: Read + Seek>(
    mut zip: &mut zip::ZipArchive<R>,
) -> Result<(ProjectBundle, Vec<ProjectTablePayload>), AppError> {
    let manifest_bytes = read_entry_bytes(&mut zip, "manifest.json")
        .ok_or_else(|| AppError::FileIO("Project archive missing manifest.json".into()))?;
    let manifest: ProjectManifest = serde_json::from_slice(&manifest_bytes)
        .map_err(|e| AppError::FileIO(format!("Invalid manifest.json: {}", e)))?;

    validate_dataset_filters(&manifest.dataset_filters)?;
    validate_manifest_entry_refs(&manifest)?;
    let strict_v4_name_checks = is_format_v4(&manifest.version);

    let mut tables = Vec::with_capacity(manifest.tables.len());
    let mut table_payloads = Vec::with_capacity(manifest.tables.len());
    for entry in &manifest.tables {
        let scan = {
            let table_entry = zip
                .by_name(&entry.file)
                .map_err(|_| AppError::FileIO(format!("Missing table entry: {}", entry.file)))?;
            scan_table_header(table_entry).map_err(|error| {
                AppError::FileIO(format!("Invalid table file {}: {error}", entry.file))
            })?
        };
        match scan {
            TableHeaderScan::Canonical(header) => {
                validate_table_header(&header, entry, strict_v4_name_checks)?;
                tables.push(table_doc_from_header(&header));
                table_payloads.push(ProjectTablePayload::Stream {
                    entry: entry.clone(),
                    header,
                });
            }
            TableHeaderScan::RequiresBufferedCompatibility => {
                let bytes = read_entry_bytes(zip, &entry.file).ok_or_else(|| {
                    AppError::FileIO(format!("Missing table entry: {}", entry.file))
                })?;
                let doc: TableDoc = serde_json::from_slice(&bytes).map_err(|e| {
                    AppError::FileIO(format!("Invalid table file {}: {e}", entry.file))
                })?;
                validate_table_doc(&doc)?;
                validate_table_identity(&doc, entry, strict_v4_name_checks)?;
                tables.push(table_doc_header(&doc));
                table_payloads.push(ProjectTablePayload::Buffered {
                    entry: entry.clone(),
                    doc,
                });
            }
        }
    }
    let mut graphs = Vec::with_capacity(manifest.graphs.len());
    for entry in &manifest.graphs {
        let bytes = read_entry_bytes(&mut zip, &entry.file)
            .ok_or_else(|| AppError::FileIO(format!("Missing graph entry: {}", entry.file)))?;
        let doc = parse_graph_doc(&bytes, &entry.id)
            .map_err(|e| AppError::FileIO(format!("Invalid graph file {}: {}", entry.file, e)))?;
        if doc.id != entry.id {
            return Err(AppError::FileIO(format!(
                "Mismatched graph id in {}: manifest={}, body={}",
                entry.file, entry.id, doc.id
            )));
        }
        if strict_v4_name_checks && doc.name != entry.name {
            return Err(AppError::FileIO(format!(
                "Mismatched graph name in {}: manifest={}, body={}",
                entry.file, entry.name, doc.name
            )));
        }
        graphs.push(doc);
    }

    let history = read_entry_bytes(&mut zip, ".history.json")
        .or_else(|| read_entry_bytes(&mut zip, "history.json"))
        .map(|b| serde_json::from_slice::<Vec<Value>>(&b).unwrap_or_default())
        .unwrap_or_default();
    let graph_builders_new = read_indexed_values(
        &mut zip,
        &manifest.graph_builders_new,
        DocumentKind::GraphBuilderNew,
        true,
    )?;
    let fit_y_by_x = if !manifest.fit_y_by_x_files.is_empty() {
        read_indexed_values(
            &mut zip,
            &manifest.fit_y_by_x_files,
            DocumentKind::FitYByX,
            strict_v4_name_checks,
        )?
    } else {
        manifest.fit_y_by_x.clone()
    };
    let fit_models = manifest
        .fit_models
        .iter()
        .cloned()
        .map(strip_transient_fit_model_fields)
        .collect();
    let reports = if !manifest.report_files.is_empty() {
        read_indexed_values(
            &mut zip,
            &manifest.report_files,
            DocumentKind::Report,
            strict_v4_name_checks,
        )?
    } else {
        Vec::new()
    };
    let distributions = read_indexed_values(
        &mut zip,
        &manifest.distributions,
        DocumentKind::Distribution,
        strict_v4_name_checks,
    )?;
    let analyses = read_indexed_values(
        &mut zip,
        &manifest.analyses,
        DocumentKind::Analysis,
        strict_v4_name_checks,
    )?;
    let tabulates = if !manifest.tabulate_files.is_empty() {
        read_indexed_values(
            &mut zip,
            &manifest.tabulate_files,
            DocumentKind::Tabulate,
            strict_v4_name_checks,
        )?
    } else {
        manifest.tabulates.clone()
    };
    let snapshots = if !manifest.snapshot_files.is_empty() {
        read_indexed_snapshots(&mut zip, &manifest.snapshot_files, strict_v4_name_checks)?
    } else {
        read_entry_bytes(&mut zip, ".snapshots.json")
            .or_else(|| read_entry_bytes(&mut zip, "snapshots.json"))
            .map(|b| serde_json::from_slice::<Vec<Value>>(&b).unwrap_or_default())
            .unwrap_or_default()
    };
    let workflows = if !manifest.workflow_files.is_empty() {
        read_indexed_workflows(&mut zip, &manifest.workflow_files, strict_v4_name_checks)?
    } else {
        Vec::new()
    };
    let table_transforms = read_indexed_table_transforms(
        &mut zip,
        &manifest.table_transform_files,
        strict_v4_name_checks,
    )?;
    let history_timeline = read_history_timeline(&mut zip, manifest.history_timeline.as_ref())?;
    let delta_history = if history_timeline.is_some() {
        None
    } else {
        read_delta_history(&mut zip, manifest.delta_history.as_ref())?
    };

    validate_workflow_collections(
        &workflows,
        &manifest.logical_folders,
        &manifest.workflow_runs,
    )?;

    Ok((
        ProjectBundle {
            manifest,
            tables,
            graphs,
            graph_builders_new,
            fit_y_by_x,
            fit_models,
            reports,
            distributions,
            analyses,
            tabulates,
            history,
            snapshots,
            workflows,
            table_transforms,
            delta_history,
            history_timeline,
        },
        table_payloads,
    ))
}

fn validate_table_header(
    header: &StreamedTableHeader,
    entry: &TableEntryRef,
    strict_v4_name_checks: bool,
) -> Result<(), AppError> {
    let doc = table_doc_from_header(header);
    validate_table_doc(&doc)?;
    validate_table_identity(&doc, entry, strict_v4_name_checks)
}

fn validate_table_identity(
    doc: &TableDoc,
    entry: &TableEntryRef,
    strict_v4_name_checks: bool,
) -> Result<(), AppError> {
    if doc.id != entry.id {
        return Err(AppError::FileIO(format!(
            "Mismatched table id in {}: manifest={}, body={}",
            entry.file, entry.id, doc.id
        )));
    }
    if strict_v4_name_checks && doc.name != entry.name {
        return Err(AppError::FileIO(format!(
            "Mismatched table name in {}: manifest={}, body={}",
            entry.file, entry.name, doc.name
        )));
    }
    Ok(())
}

fn table_doc_from_header(header: &StreamedTableHeader) -> TableDoc {
    TableDoc {
        id: header.id.clone(),
        name: header.name.clone(),
        source_type: header.source_type.clone(),
        version: header.version.clone(),
        columns: header.columns.clone(),
        rows: Vec::new(),
    }
}

fn table_doc_header(doc: &TableDoc) -> TableDoc {
    TableDoc {
        id: doc.id.clone(),
        name: doc.name.clone(),
        source_type: doc.source_type.clone(),
        version: doc.version.clone(),
        columns: doc.columns.clone(),
        rows: Vec::new(),
    }
}

fn buffered_table_payloads(bundle: &mut ProjectBundle) -> Vec<ProjectTablePayload> {
    let docs = std::mem::take(&mut bundle.tables);
    let mut payloads = Vec::with_capacity(docs.len());
    for doc in docs {
        let entry = bundle
            .manifest
            .tables
            .iter()
            .find(|entry| entry.id == doc.id)
            .cloned()
            .unwrap_or_else(|| TableEntryRef {
                id: doc.id.clone(),
                name: doc.name.clone(),
                file: String::new(),
            });
        bundle.tables.push(table_doc_header(&doc));
        payloads.push(ProjectTablePayload::Buffered { entry, doc });
    }
    payloads
}

fn restore_table_payloads<R: Read + Seek, S: ProjectArchiveTableSink>(
    bundle: &ProjectBundle,
    table_payloads: &[ProjectTablePayload],
    mut zip: Option<&mut zip::ZipArchive<R>>,
    sink: &mut S,
) -> Result<(), AppError> {
    for payload in table_payloads {
        let (entry, current) = match payload {
            ProjectTablePayload::Stream { entry, .. }
            | ProjectTablePayload::Buffered { entry, .. } => {
                let current = bundle
                    .tables
                    .iter()
                    .find(|table| table.id == entry.id)
                    .ok_or_else(|| {
                        AppError::FileIO(format!(
                            "Missing migrated table header for stable id {}",
                            entry.id
                        ))
                    })?;
                (entry, current)
            }
        };
        let mut resolved_entry = entry.clone();
        resolved_entry.name = current.name.clone();

        match payload {
            ProjectTablePayload::Stream { header, .. } => {
                let resolved_header = StreamedTableHeader {
                    id: current.id.clone(),
                    name: current.name.clone(),
                    source_type: current.source_type.clone(),
                    version: current.version.clone(),
                    columns: current.columns.clone(),
                };
                let zip = zip.as_deref_mut().ok_or_else(|| {
                    AppError::FileIO("Streaming table payload has no open ZIP archive".into())
                })?;
                let mut reader = zip.by_name(&entry.file).map_err(|e| {
                    AppError::FileIO(format!(
                        "Missing table entry during restore {}: {e}",
                        entry.file
                    ))
                })?;
                sink.restore_streamed(&resolved_entry, &resolved_header, header, &mut reader)?;
            }
            ProjectTablePayload::Buffered { doc, .. } => {
                let mut resolved_doc = doc.clone();
                resolved_doc.id = current.id.clone();
                resolved_doc.name = current.name.clone();
                resolved_doc.source_type = current.source_type.clone();
                resolved_doc.version = current.version.clone();
                resolved_doc.columns = current.columns.clone();
                sink.restore_buffered(&resolved_entry, &resolved_doc)?;
            }
        }
    }
    Ok(())
}

#[derive(Default)]
struct CollectingProjectTableSink {
    tables: Vec<TableDoc>,
}

struct CollectingTableBatchSink {
    rows: Vec<Vec<Value>>,
}

impl TableBatchSink for CollectingTableBatchSink {
    fn begin_table(&mut self, _header: &StreamedTableHeader) -> Result<(), AppError> {
        Ok(())
    }

    fn append_rows(&mut self, rows: &[Vec<Value>]) -> Result<(), AppError> {
        self.rows.extend_from_slice(rows);
        Ok(())
    }

    fn finish_table(&mut self, _row_count: usize) -> Result<(), AppError> {
        Ok(())
    }
}

impl ProjectArchiveTableSink for CollectingProjectTableSink {
    fn restore_streamed(
        &mut self,
        _entry: &TableEntryRef,
        header: &StreamedTableHeader,
        archive_header: &StreamedTableHeader,
        reader: &mut dyn Read,
    ) -> Result<(), AppError> {
        let mut row_sink = CollectingTableBatchSink { rows: Vec::new() };
        stream_table_rows(reader, archive_header, &mut row_sink)?;
        let mut doc = table_doc_from_header(header);
        doc.rows = row_sink.rows;
        self.tables.push(doc);
        Ok(())
    }

    fn restore_buffered(&mut self, _entry: &TableEntryRef, doc: &TableDoc) -> Result<(), AppError> {
        self.tables.push(doc.clone());
        Ok(())
    }
}

fn read_history_timeline<R: Read + Seek>(
    zip: &mut zip::ZipArchive<R>,
    history_ref: Option<&crate::services::table_history_archive::HistoryTimelineRef>,
) -> Result<Option<crate::services::table_history_archive::HistoryTimelineBundle>, AppError> {
    use crate::services::table_history_archive::{
        validate_history_timeline, HistoryTimelineArchive, HistoryTimelineBundle,
    };

    let Some(history_ref) = history_ref else {
        return Ok(None);
    };
    if history_ref.timeline_file != "history/timeline.v2.json" {
        return Err(AppError::FileIO(
            "Invalid unified history timeline path".into(),
        ));
    }
    let bytes = read_entry_bytes(zip, &history_ref.timeline_file)
        .ok_or_else(|| AppError::FileIO("Missing unified history timeline".into()))?;
    let metadata: HistoryTimelineArchive = serde_json::from_slice(&bytes)
        .map_err(|error| AppError::FileIO(format!("Malformed history timeline: {error}")))?;
    validate_history_timeline(&metadata)?;
    let mut snapshots = Vec::new();
    let expected_files = metadata
        .entries
        .iter()
        .flat_map(|entry| {
            entry
                .snapshots
                .iter()
                .map(move |snapshot| (entry.change_set_id.as_str(), snapshot))
        })
        .collect::<Vec<_>>();
    for (change_set_id, descriptor) in &expected_files {
        let snapshot_bytes = read_entry_bytes(zip, &descriptor.file).ok_or_else(|| {
            AppError::FileIO(format!(
                "Missing history snapshot for {change_set_id}:{}",
                descriptor.kind
            ))
        })?;
        snapshots.push((
            (*change_set_id).to_string(),
            (*descriptor).clone(),
            snapshot_bytes,
        ));
    }
    let expected = expected_files
        .iter()
        .map(|(_, snapshot)| snapshot.file.as_str())
        .collect::<HashSet<_>>();
    if zip.file_names().any(|name| {
        name.starts_with("history/snapshots/")
            && name.ends_with(".parquet")
            && !expected.contains(name)
    }) {
        return Err(AppError::FileIO(
            "Unified history contains an unreferenced snapshot".into(),
        ));
    }
    Ok(Some(HistoryTimelineBundle {
        metadata,
        snapshots,
    }))
}

fn read_delta_history<R: Read + Seek>(
    zip: &mut zip::ZipArchive<R>,
    history_ref: Option<&DeltaHistoryRef>,
) -> Result<Option<DeltaHistoryBundle>, AppError> {
    let Some(history_ref) = history_ref else {
        return Ok(None);
    };
    if history_ref.change_sets_file != "history/change_sets.json" {
        return Err(AppError::FileIO(
            "Invalid delta history metadata path".into(),
        ));
    }
    let metadata_bytes = read_entry_bytes(zip, &history_ref.change_sets_file)
        .ok_or_else(|| AppError::FileIO("Missing delta history change sets".into()))?;
    let metadata: DeltaHistoryArchive = serde_json::from_slice(&metadata_bytes)
        .map_err(|error| AppError::FileIO(format!("Malformed delta history metadata: {error}")))?;
    if metadata.version != 1 {
        return Err(AppError::FileIO(format!(
            "Unsupported delta history version: {}",
            metadata.version
        )));
    }
    validate_delta_history_contract(&metadata, &history_ref.snapshots)?;

    let mut descriptor_ids = HashSet::new();
    let mut snapshots = Vec::with_capacity(history_ref.snapshots.len());
    for descriptor in &history_ref.snapshots {
        let parsed = uuid::Uuid::parse_str(&descriptor.change_set_id)
            .map_err(|_| AppError::FileIO("Invalid delta history change-set UUID".into()))?;
        let expected_file = format!("history/snapshots/{}.parquet", parsed.hyphenated());
        if descriptor.file != expected_file
            || !descriptor_ids.insert(descriptor.change_set_id.clone())
        {
            return Err(AppError::FileIO(
                "Invalid or duplicate delta history snapshot path".into(),
            ));
        }

        let bytes = read_entry_bytes(zip, &descriptor.file).ok_or_else(|| {
            AppError::FileIO(format!(
                "Missing delta history snapshot for {}",
                descriptor.change_set_id
            ))
        })?;
        snapshots.push((descriptor.clone(), bytes));
    }

    let referenced = metadata
        .change_sets
        .iter()
        .filter_map(|change_set| {
            change_set
                .snapshot_table
                .as_ref()
                .map(|table| (change_set.id.as_str(), table.as_str()))
        })
        .collect::<HashMap<_, _>>();
    if referenced.len() != history_ref.snapshots.len()
        || history_ref.snapshots.iter().any(|snapshot| {
            referenced.get(snapshot.change_set_id.as_str()).copied()
                != Some(snapshot.table_name.as_str())
        })
    {
        return Err(AppError::FileIO(
            "Delta history snapshot descriptors do not match metadata".into(),
        ));
    }
    let expected_files = history_ref
        .snapshots
        .iter()
        .map(|snapshot| snapshot.file.as_str())
        .collect::<HashSet<_>>();
    let has_extra = zip.file_names().any(|name| {
        name.starts_with("history/snapshots/")
            && name.ends_with(".parquet")
            && !expected_files.contains(name)
    });
    if has_extra {
        return Err(AppError::FileIO(
            "Delta history contains an unreferenced snapshot".into(),
        ));
    }
    Ok(Some(DeltaHistoryBundle {
        metadata,
        snapshots,
    }))
}

pub(crate) fn validate_delta_history_contract(
    archive: &DeltaHistoryArchive,
    snapshots: &[DeltaHistorySnapshotRef],
) -> Result<(), AppError> {
    let snapshot_by_id = snapshots
        .iter()
        .map(|snapshot| (snapshot.change_set_id.as_str(), snapshot))
        .collect::<HashMap<_, _>>();
    if snapshot_by_id.len() != snapshots.len() {
        return Err(AppError::FileIO(
            "Duplicate delta history snapshot descriptor".into(),
        ));
    }
    let mut change_set_ids = HashSet::new();
    for change_set in &archive.change_sets {
        let parsed = uuid::Uuid::parse_str(&change_set.id)
            .map_err(|_| AppError::FileIO("Invalid delta history change-set UUID".into()))?;
        if !change_set_ids.insert(change_set.id.as_str()) || change_set.dataset_id.trim().is_empty()
        {
            return Err(AppError::FileIO(
                "Invalid or duplicate delta history change set".into(),
            ));
        }
        let snapshot = snapshot_by_id.get(change_set.id.as_str()).copied();
        let requires_snapshot = matches!(
            (
                change_set.storage_kind.as_str(),
                change_set.operation.as_str()
            ),
            ("row_delta", "delete_rows") | ("column_delta", "delete_columns" | "add_valued_columns")
        );
        let forbids_snapshot = matches!(
            (
                change_set.storage_kind.as_str(),
                change_set.operation.as_str()
            ),
            ("row_delta", "add_rows") | ("column_delta", "add_columns") | ("column_delta", "reorder_columns") | ("column_delta", "convert_calculated") | ("column_delta", "rename_column") | ("column_delta", "empty_column_type")
        );
        if !requires_snapshot && !forbids_snapshot {
            return Err(AppError::FileIO(format!(
                "Unsupported delta history operation {}:{}",
                change_set.storage_kind, change_set.operation
            )));
        }
        if requires_snapshot && (change_set.snapshot_table.is_none() || snapshot.is_none()) {
            return Err(AppError::FileIO(format!(
                "{} requires a snapshot",
                change_set.operation
            )));
        }
        if forbids_snapshot && (change_set.snapshot_table.is_some() || snapshot.is_some()) {
            return Err(AppError::FileIO(format!(
                "{} forbids a snapshot",
                change_set.operation
            )));
        }

        match change_set.storage_kind.as_str() {
            "row_delta" => {
                if change_set.rows.is_empty() || !change_set.columns.is_empty() {
                    return Err(AppError::FileIO(
                        "Row delta metadata has an invalid shape".into(),
                    ));
                }
                let mut row_ids = HashSet::new();
                if change_set
                    .rows
                    .iter()
                    .any(|row| row.row_id <= 0 || !row_ids.insert(row.row_id))
                {
                    return Err(AppError::FileIO(
                        "Row delta metadata contains invalid row IDs".into(),
                    ));
                }
                validate_row_order_rebalance_metadata(change_set)?;
            }
            "column_delta" => {
                if !change_set.rows.is_empty()
                    || !change_set.row_order_rebalances.is_empty()
                    || change_set.columns.is_empty()
                {
                    return Err(AppError::FileIO(
                        "Column delta metadata has an invalid shape".into(),
                    ));
                }
                let mut column_ids = HashSet::new();
                let mut column_names = HashSet::new();
                for column in &change_set.columns {
                    uuid::Uuid::parse_str(&column.column_id).map_err(|_| {
                        AppError::FileIO("Column delta contains an invalid column UUID".into())
                    })?;
                    if column.col_index < 0
                        || column.col_name.trim().is_empty()
                        || column.col_type.trim().is_empty()
                        || !column_ids.insert(column.column_id.as_str())
                        || !column_names.insert(column.col_name.as_str())
                    {
                        return Err(AppError::FileIO("Column delta metadata is invalid".into()));
                    }
                    if let Some(definition) = &column.calculated_definition_json {
                        serde_json::from_str::<
                            crate::models::calculated_column::ArchivedCalculatedColumn,
                        >(definition)
                        .map_err(|error| {
                            AppError::FileIO(format!(
                                "Invalid calculated-column delta metadata: {error}"
                            ))
                        })?;
                    }
                }
            }
            _ => {
                return Err(AppError::FileIO(
                    "Unsupported delta history storage kind".into(),
                ))
            }
        }

        if let (Some(table_name), Some(snapshot)) = (change_set.snapshot_table.as_deref(), snapshot)
        {
            let prefix = if change_set.storage_kind == "row_delta" {
                "_history_rows_"
            } else {
                "_history_columns_"
            };
            if table_name != format!("{prefix}{}", parsed.simple())
                || snapshot.table_name != table_name
            {
                return Err(AppError::FileIO(
                    "Delta history snapshot identity does not match its change set".into(),
                ));
            }
            let mut names = HashSet::new();
            if snapshot.columns.is_empty()
                || snapshot.columns.iter().any(|column| {
                    column.name.trim().is_empty()
                        || column.duckdb_type.trim().is_empty()
                        || !names.insert(column.name.as_str())
                })
            {
                return Err(AppError::FileIO(
                    "Delta history snapshot schema is invalid".into(),
                ));
            }
            let valid_schema = if change_set.storage_kind == "row_delta" {
                names.contains("_row_id") && names.contains("_row_order")
            } else {
                snapshot.columns.first().map(|column| column.name.as_str()) == Some("_row_id")
                    && snapshot.columns.len() == change_set.columns.len() + 1
                    && change_set.columns.iter().all(|column| {
                        snapshot.columns.iter().any(|snapshot_column| {
                            snapshot_column.name == column.col_name
                                && snapshot_column.duckdb_type == column.col_type
                        })
                    })
            };
            if !valid_schema {
                return Err(AppError::FileIO(
                    "Delta history snapshot schema does not match its operation".into(),
                ));
            }
        }
    }
    if snapshot_by_id.keys().any(|id| !change_set_ids.contains(id)) {
        return Err(AppError::FileIO(
            "Delta history contains an unreferenced snapshot descriptor".into(),
        ));
    }
    Ok(())
}

pub(crate) fn validate_row_order_rebalance_metadata(
    change_set: &DeltaHistoryChangeSet,
) -> Result<(), AppError> {
    if change_set.row_order_rebalances.is_empty() {
        return Ok(());
    }
    if change_set.storage_kind != "row_delta" || change_set.operation != "add_rows" {
        return Err(AppError::FileIO(
            "Row-order rebalance metadata belongs to an invalid operation".into(),
        ));
    }
    if change_set.row_order_rebalances.len()
        > crate::services::natural_row_order::MAX_REBALANCE_WINDOW
    {
        return Err(AppError::FileIO(
            "Row-order rebalance metadata exceeds its bounded window".into(),
        ));
    }
    let inserted_ids = change_set
        .rows
        .iter()
        .map(|row| row.row_id)
        .collect::<HashSet<_>>();
    let mut existing_ids = HashSet::with_capacity(change_set.row_order_rebalances.len());
    for (expected_ordinal, row) in change_set.row_order_rebalances.iter().enumerate() {
        if row.ordinal != i32::try_from(expected_ordinal).unwrap_or(-1)
            || row.row_id <= 0
            || row.after_row_order.is_none()
            || inserted_ids.contains(&row.row_id)
            || !existing_ids.insert(row.row_id)
        {
            return Err(AppError::FileIO(
                "Row-order rebalance metadata has invalid row ownership".into(),
            ));
        }
    }
    Ok(())
}

fn read_indexed_table_transforms<R: Read + Seek>(
    zip: &mut zip::ZipArchive<R>,
    refs: &[TableTransformEntryRef],
    strict_name_checks: bool,
) -> Result<Vec<crate::services::table_transform_domain::TableTransformDefinition>, AppError> {
    let mut definitions = Vec::with_capacity(refs.len());
    for entry in refs {
        let bytes = read_entry_bytes(zip, &entry.file).ok_or_else(|| {
            AppError::FileIO(format!("Missing table transform entry: {}", entry.file))
        })?;
        let definition = serde_json::from_slice::<
            crate::services::table_transform_domain::TableTransformDefinition,
        >(&bytes)
        .map_err(|error| {
            AppError::FileIO(format!(
                "Invalid table transform file {}: {error}",
                entry.file
            ))
        })?;
        crate::services::table_transform_domain::validate_table_transform_definition(&definition)
            .map_err(|error| {
            AppError::FileIO(format!(
                "Invalid table transform file {}: {error}",
                entry.file
            ))
        })?;
        if definition.id != entry.id
            || definition.revision != entry.revision
            || (strict_name_checks && definition.name != entry.name)
        {
            return Err(AppError::FileIO(format!(
                "Mismatched table transform index in {}",
                entry.file
            )));
        }
        definitions.push(definition);
    }
    Ok(definitions)
}

fn read_indexed_values<R: Read + Seek>(
    zip: &mut zip::ZipArchive<R>,
    refs: &[DocumentEntryRef],
    expected_kind: DocumentKind,
    strict_v4_name_checks: bool,
) -> Result<Vec<Value>, AppError> {
    let mut out = Vec::with_capacity(refs.len());
    for entry in refs {
        if entry.kind != expected_kind {
            return Err(AppError::FileIO(format!(
                "Mismatched document kind in {}",
                entry.file
            )));
        }
        let bytes = read_entry_bytes(zip, &entry.file)
            .ok_or_else(|| AppError::FileIO(format!("Missing indexed entry: {}", entry.file)))?;
        let value: Value = serde_json::from_slice(&bytes)
            .map_err(|e| AppError::FileIO(format!("Invalid indexed file {}: {}", entry.file, e)))?;
        let body_id = value
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| AppError::FileIO(format!("Indexed file {} missing id", entry.file)))?;
        if body_id != entry.id {
            return Err(AppError::FileIO(format!(
                "Mismatched document id in {}: manifest={}, body={}",
                entry.file, entry.id, body_id
            )));
        }
        if strict_v4_name_checks {
            let body_name = value_required_name(&value, &entry.file, "document")?;
            if body_name != entry.name {
                return Err(AppError::FileIO(format!(
                    "Mismatched document name in {}: manifest={}, body={}",
                    entry.file, entry.name, body_name
                )));
            }
        }
        match expected_kind {
            DocumentKind::GraphBuilderNew => validate_graph_builder_new_value(&value)?,
            DocumentKind::Report => validate_report_value(&value, &entry.file)?,
            DocumentKind::Distribution => validate_legacy_distribution_value(&value, &entry.file)?,
            DocumentKind::Analysis => validate_analysis_value(&value, &entry.file)?,
            _ => {}
        }
        out.push(value);
    }
    Ok(out)
}

fn read_indexed_snapshots<R: Read + Seek>(
    zip: &mut zip::ZipArchive<R>,
    refs: &[SnapshotEntryRef],
    strict_v4_name_checks: bool,
) -> Result<Vec<Value>, AppError> {
    let mut out = Vec::with_capacity(refs.len());
    for entry in refs {
        let bytes = read_entry_bytes(zip, &entry.file)
            .ok_or_else(|| AppError::FileIO(format!("Missing indexed entry: {}", entry.file)))?;
        let value: Value = serde_json::from_slice(&bytes)
            .map_err(|e| AppError::FileIO(format!("Invalid indexed file {}: {}", entry.file, e)))?;
        let body_id = value
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| AppError::FileIO(format!("Indexed file {} missing id", entry.file)))?;
        if body_id != entry.id {
            return Err(AppError::FileIO(format!(
                "Mismatched snapshot id in {}: manifest={}, body={}",
                entry.file, entry.id, body_id
            )));
        }
        if strict_v4_name_checks {
            let body_name = value_required_name(&value, &entry.file, "snapshot")?;
            if body_name != entry.name {
                return Err(AppError::FileIO(format!(
                    "Mismatched snapshot name in {}: manifest={}, body={}",
                    entry.file, entry.name, body_name
                )));
            }
        }
        out.push(value);
    }
    Ok(out)
}

fn read_indexed_workflows<R: Read + Seek>(
    zip: &mut zip::ZipArchive<R>,
    refs: &[WorkflowEntryRef],
    strict_v4_name_checks: bool,
) -> Result<Vec<workflow_domain::WorkflowDefinition>, AppError> {
    let mut out = Vec::with_capacity(refs.len());
    for entry in refs {
        let bytes = read_entry_bytes(zip, &entry.file)
            .ok_or_else(|| AppError::FileIO(format!("Missing workflow entry: {}", entry.file)))?;
        let workflow: workflow_domain::WorkflowDefinition = serde_json::from_slice(&bytes)
            .map_err(|e| {
                AppError::FileIO(format!("Invalid workflow file {}: {}", entry.file, e))
            })?;
        if workflow.id != entry.id {
            return Err(AppError::FileIO(format!(
                "Mismatched workflow id in {}: manifest={}, body={}",
                entry.file, entry.id, workflow.id
            )));
        }
        if workflow.revision != entry.revision {
            return Err(AppError::FileIO(format!(
                "Mismatched workflow revision in {}: manifest={}, body={}",
                entry.file, entry.revision, workflow.revision
            )));
        }
        if strict_v4_name_checks && workflow.name != entry.name {
            return Err(AppError::FileIO(format!(
                "Mismatched workflow name in {}: manifest={}, body={}",
                entry.file, entry.name, workflow.name
            )));
        }
        out.push(workflow);
    }
    Ok(out)
}

fn read_entry_bytes<R: Read + Seek>(zip: &mut zip::ZipArchive<R>, name: &str) -> Option<Vec<u8>> {
    let mut entry = zip.by_name(name).ok()?;
    let mut out = Vec::with_capacity(entry.size() as usize);
    entry.read_to_end(&mut out).ok()?;
    Some(out)
}

fn read_legacy_json(bytes: &[u8]) -> Result<ProjectBundle, AppError> {
    let legacy: LegacySpprj = serde_json::from_slice(bytes)
        .map_err(|e| AppError::FileIO(format!("Invalid project file: {}", e)))?;

    // v0 (legacy single-file JSON) had no folder concept — every table /
    // graph lives at the project root. Synthesize root-level paths so the
    // path-derived folder logic in open_project naturally returns `None`.
    let mut tables = Vec::with_capacity(legacy.datasets.len());
    let mut table_refs = Vec::with_capacity(legacy.datasets.len());
    for ds in legacy.datasets {
        table_refs.push(TableEntryRef {
            id: ds.id.clone(),
            name: ds.name.clone(),
            file: format!("{}.sptb", ds.id),
        });
        tables.push(TableDoc {
            id: ds.id,
            name: ds.name,
            source_type: ds.source_type,
            version: default_doc_version(),
            columns: ds.columns,
            rows: ds.rows,
        });
    }

    // Legacy graph builders had no top-level id field separate from the body.
    // Try to lift `id`/`builderId`/`name` out for the manifest; otherwise synthesize.
    let mut graphs = Vec::new();
    let mut graph_refs = Vec::new();
    if let Some(gbs) = legacy.graph_builders {
        for (idx, raw) in gbs.into_iter().enumerate() {
            let (id, name, body) = lift_id_name(raw, idx);
            graph_refs.push(GraphEntryRef {
                id: id.clone(),
                name: name.clone(),
                file: format!("{}.spgh", id),
            });
            graphs.push(GraphDoc {
                id,
                name,
                version: default_doc_version(),
                body,
            });
        }
    }

    let fit_y_by_x = legacy.fit_y_by_x.unwrap_or_default();
    let fit_y_by_x_folders = legacy.fit_y_by_x_folders.unwrap_or_default();
    let fit_models = legacy
        .fit_models
        .unwrap_or_default()
        .into_iter()
        .map(strip_transient_fit_model_fields)
        .collect::<Vec<_>>();
    let fit_model_folders = legacy.fit_model_folders.unwrap_or_default();

    let manifest = ProjectManifest {
        name: legacy.name,
        version: if legacy.version.is_empty() {
            "0.1.0".into()
        } else {
            legacy.version
        },
        created_at: legacy.created_at,
        tables: table_refs,
        graphs: graph_refs,
        graph_builders_new: Vec::new(),
        graph_new_folders: HashMap::new(),
        folders: Vec::new(),
        table_folders: None,
        graph_folders: None,
        fit_y_by_x: fit_y_by_x.clone(),
        fit_y_by_x_folders,
        fit_models: fit_models.clone(),
        fit_model_folders,
        report_folders: HashMap::new(),
        distributions: Vec::new(),
        distribution_folders: HashMap::new(),
        analyses: Vec::new(),
        analysis_folders: HashMap::new(),
        tabulates: Vec::new(),
        tabulate_folders: HashMap::new(),
        report_files: Vec::new(),
        fit_y_by_x_files: Vec::new(),
        tabulate_files: Vec::new(),
        snapshot_files: Vec::new(),
        workflow_files: Vec::new(),
        table_transform_files: Vec::new(),
        table_transform_bindings: Vec::new(),
        logical_folders: Vec::new(),
        workflow_runs: Vec::new(),
        lineage_graph: workflow_domain::ProjectLineageGraph::default(),
        relationships: Vec::new(),
        dataset_filters: HashMap::new(),
        dataset_generations: None,
        delta_history: None,
        history_timeline: None,
    };

    let mut bundle = ProjectBundle {
        manifest,
        tables,
        graphs,
        graph_builders_new: Vec::new(),
        fit_y_by_x,
        fit_models,
        reports: Vec::new(),
        distributions: Vec::new(),
        analyses: Vec::new(),
        tabulates: Vec::new(),
        history: legacy.history.unwrap_or_default(),
        snapshots: legacy.snapshots.unwrap_or_default(),
        workflows: Vec::new(),
        table_transforms: Vec::new(),
        delta_history: None,
        history_timeline: None,
    };
    set_graph_builders_new(
        &mut bundle,
        legacy.graph_builders_new,
        legacy.graph_new_folders,
    )?;
    Ok(bundle)
}

/// Pull `id` and `name` out of an opaque graph builder JSON value for use in
/// the manifest, returning `(id, name, body)`. `id`, `name`, `version`, and
/// any legacy `folder` field are *removed* from the returned body so the
/// GraphDoc that flattens it won't emit duplicate keys on serialization, and
/// so legacy in-body folder hints can never silently override the
/// path-derived folder.
fn lift_id_name(
    raw: Value,
    fallback_idx: usize,
) -> (String, String, serde_json::Map<String, Value>) {
    let mut map = match raw {
        Value::Object(m) => m,
        _ => serde_json::Map::new(),
    };
    let id = map
        .remove("id")
        .and_then(|v| v.as_str().map(String::from))
        .or_else(|| {
            map.remove("builderId")
                .and_then(|v| v.as_str().map(String::from))
        })
        .unwrap_or_else(|| format!("graph_{}", fallback_idx));
    let name = map
        .remove("name")
        .and_then(|v| v.as_str().map(String::from))
        .unwrap_or_default();
    map.remove("version");
    map.remove("folder"); // legacy: drop in-body folder; archive path is the source of truth.
    (id, name, map)
}

// ----------------------------------------------------------------------------
// Write API
// ----------------------------------------------------------------------------

/// Build a `ProjectBundle` from per-doc inputs.
///
/// Folder routing is supplied OUT-OF-BAND via `table_folders` and
/// `graph_folders` (id → folder path); per issue #7 the file bodies
/// themselves carry no folder information. In v4, writer paths are flat and
/// name-derived under `data/` and `snapshots/`; legacy manifests remain
/// readable for backward compatibility.
pub fn build_bundle(
    name: String,
    version: String,
    created_at: String,
    tables: Vec<TableDoc>,
    graphs: Vec<GraphDoc>,
    fit_y_by_x: Vec<Value>,
    reports: Vec<Value>,
    distributions: Vec<Value>,
    analyses: Vec<Value>,
    tabulates: Vec<Value>,
    folders: Vec<String>,
    table_folders: &HashMap<String, String>,
    graph_folders: &HashMap<String, String>,
    fit_y_by_x_folders: &HashMap<String, String>,
    report_folders: &HashMap<String, String>,
    distribution_folders: &HashMap<String, String>,
    analysis_folders: &HashMap<String, String>,
    tabulate_folders: &HashMap<String, String>,
    history: Vec<Value>,
    snapshots: Vec<Value>,
) -> Result<ProjectBundle, AppError> {
    build_bundle_with_fit_models(
        name,
        version,
        created_at,
        tables,
        graphs,
        fit_y_by_x,
        Vec::new(),
        reports,
        distributions,
        analyses,
        tabulates,
        folders,
        table_folders,
        graph_folders,
        fit_y_by_x_folders,
        &HashMap::new(),
        report_folders,
        distribution_folders,
        analysis_folders,
        tabulate_folders,
        history,
        snapshots,
    )
}

pub fn build_bundle_with_fit_models(
    name: String,
    version: String,
    created_at: String,
    tables: Vec<TableDoc>,
    graphs: Vec<GraphDoc>,
    fit_y_by_x: Vec<Value>,
    fit_models: Vec<Value>,
    reports: Vec<Value>,
    distributions: Vec<Value>,
    analyses: Vec<Value>,
    tabulates: Vec<Value>,
    folders: Vec<String>,
    table_folders: &HashMap<String, String>,
    graph_folders: &HashMap<String, String>,
    fit_y_by_x_folders: &HashMap<String, String>,
    fit_model_folders: &HashMap<String, String>,
    report_folders: &HashMap<String, String>,
    distribution_folders: &HashMap<String, String>,
    analysis_folders: &HashMap<String, String>,
    tabulate_folders: &HashMap<String, String>,
    history: Vec<Value>,
    snapshots: Vec<Value>,
) -> Result<ProjectBundle, AppError> {
    build_bundle_with_workflows_and_fit_models(
        name,
        version,
        created_at,
        tables,
        graphs,
        fit_y_by_x,
        fit_models,
        reports,
        distributions,
        analyses,
        tabulates,
        folders,
        table_folders,
        graph_folders,
        fit_y_by_x_folders,
        fit_model_folders,
        report_folders,
        distribution_folders,
        analysis_folders,
        tabulate_folders,
        &HashMap::new(),
        history,
        snapshots,
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
    )
}

pub fn build_bundle_with_workflows(
    name: String,
    version: String,
    created_at: String,
    tables: Vec<TableDoc>,
    graphs: Vec<GraphDoc>,
    fit_y_by_x: Vec<Value>,
    reports: Vec<Value>,
    distributions: Vec<Value>,
    analyses: Vec<Value>,
    tabulates: Vec<Value>,
    folders: Vec<String>,
    table_folders: &HashMap<String, String>,
    graph_folders: &HashMap<String, String>,
    fit_y_by_x_folders: &HashMap<String, String>,
    report_folders: &HashMap<String, String>,
    distribution_folders: &HashMap<String, String>,
    analysis_folders: &HashMap<String, String>,
    tabulate_folders: &HashMap<String, String>,
    history: Vec<Value>,
    snapshots: Vec<Value>,
    workflows: Vec<workflow_domain::WorkflowDefinition>,
    logical_folders: Vec<workflow_domain::LogicalFolder>,
    workflow_runs: Vec<workflow_domain::WorkflowRun>,
) -> Result<ProjectBundle, AppError> {
    build_bundle_with_workflows_and_fit_models(
        name,
        version,
        created_at,
        tables,
        graphs,
        fit_y_by_x,
        Vec::new(),
        reports,
        distributions,
        analyses,
        tabulates,
        folders,
        table_folders,
        graph_folders,
        fit_y_by_x_folders,
        &HashMap::new(),
        report_folders,
        distribution_folders,
        analysis_folders,
        tabulate_folders,
        &HashMap::new(),
        history,
        snapshots,
        workflows,
        logical_folders,
        workflow_runs,
        Vec::new(),
        Vec::new(),
    )
}

pub fn build_bundle_with_workflows_and_fit_models(
    name: String,
    version: String,
    created_at: String,
    tables: Vec<TableDoc>,
    graphs: Vec<GraphDoc>,
    fit_y_by_x: Vec<Value>,
    fit_models: Vec<Value>,
    reports: Vec<Value>,
    distributions: Vec<Value>,
    analyses: Vec<Value>,
    tabulates: Vec<Value>,
    folders: Vec<String>,
    table_folders: &HashMap<String, String>,
    graph_folders: &HashMap<String, String>,
    fit_y_by_x_folders: &HashMap<String, String>,
    fit_model_folders: &HashMap<String, String>,
    report_folders: &HashMap<String, String>,
    distribution_folders: &HashMap<String, String>,
    analysis_folders: &HashMap<String, String>,
    tabulate_folders: &HashMap<String, String>,
    dataset_filters: &HashMap<String, Vec<ProjectFilterRuleItem>>,
    history: Vec<Value>,
    snapshots: Vec<Value>,
    workflows: Vec<workflow_domain::WorkflowDefinition>,
    logical_folders: Vec<workflow_domain::LogicalFolder>,
    workflow_runs: Vec<workflow_domain::WorkflowRun>,
    table_transforms: Vec<crate::services::table_transform_domain::TableTransformDefinition>,
    table_transform_bindings: Vec<
        crate::services::table_transform_service::TableTransformProjectBinding,
    >,
) -> Result<ProjectBundle, AppError> {
    let mut tables = tables;
    let mut graphs = graphs;
    let mut fit_y_by_x: Vec<Value> = fit_y_by_x
        .into_iter()
        .map(strip_transient_fit_y_by_x_fields)
        .collect();
    let fit_models: Vec<Value> = fit_models
        .into_iter()
        .map(strip_transient_fit_model_fields)
        .collect();
    let mut reports = reports;
    let mut distributions: Vec<Value> = distributions
        .into_iter()
        .map(strip_transient_distribution_fields)
        .collect();
    let mut analyses = analyses;
    let mut tabulates = tabulates;
    let mut snapshots = snapshots;
    let workflows = workflows;
    let logical_folders = logical_folders;
    let workflow_runs = workflow_runs;

    {
        let mut table_ids = HashSet::new();
        for doc in &tables {
            ensure_unique_bundle_id(&mut table_ids, &doc.id, "table")?;
        }
        let mut graph_ids = HashSet::new();
        for doc in &graphs {
            ensure_unique_bundle_id(&mut graph_ids, &doc.id, "graph")?;
        }
        let mut fit_ids = HashSet::new();
        let mut distribution_ids = HashSet::new();
        let mut analysis_ids = HashSet::new();
        let mut tabulate_ids = HashSet::new();
        let mut active_document_ids = HashSet::new();
        for doc in &fit_y_by_x {
            let id = value_required_id(doc, "fitYByX")?;
            ensure_unique_bundle_id(&mut fit_ids, &id, "fitYByX")?;
            ensure_unique_bundle_id(&mut active_document_ids, &id, "active document")?;
        }
        let mut report_ids = HashSet::new();
        for doc in &reports {
            validate_report_value(doc, "build bundle report")?;
            let id = value_required_id(doc, "report")?;
            ensure_unique_bundle_id(&mut report_ids, &id, "report")?;
        }
        for doc in &analyses {
            validate_analysis_value(doc, "build bundle analysis")?;
            let id = value_required_id(doc, "analysis")?;
            ensure_unique_bundle_id(&mut analysis_ids, &id, "analysis")?;
            ensure_unique_bundle_id(&mut active_document_ids, &id, "active document")?;
        }
        for doc in &tabulates {
            let id = value_required_id(doc, "tabulate")?;
            ensure_unique_bundle_id(&mut tabulate_ids, &id, "tabulate")?;
            ensure_unique_bundle_id(&mut active_document_ids, &id, "active document")?;
        }
        for doc in &distributions {
            validate_legacy_distribution_value(doc, "build bundle distribution")?;
            let id = value_required_id(doc, "distribution")?;
            ensure_unique_bundle_id(&mut distribution_ids, &id, "distribution")?;
            ensure_unique_bundle_id(&mut active_document_ids, &id, "active document")?;
        }
        let mut snapshot_ids = HashSet::new();
        for doc in &snapshots {
            let id = value_required_id(doc, "snapshot")?;
            ensure_unique_bundle_id(&mut snapshot_ids, &id, "snapshot")?;
        }
    }

    validate_workflow_collections(&workflows, &logical_folders, &workflow_runs)?;

    let mut used_table_paths: HashSet<String> = HashSet::new();
    let mut used_graph_paths: HashSet<String> = HashSet::new();
    let mut used_data_spf_paths: HashSet<String> = HashSet::new();
    let mut used_report_paths: HashSet<String> = HashSet::new();
    let mut used_distribution_paths: HashSet<String> = HashSet::new();
    let mut used_analysis_paths: HashSet<String> = HashSet::new();
    let mut used_snapshot_json_paths: HashSet<String> = HashSet::new();

    let mut table_refs: Vec<TableEntryRef> = Vec::with_capacity(tables.len());
    for t in &mut tables {
        let (resolved_name, resolved_file) =
            allocate_archive_name(&t.name, &t.id, ".sptb", "data", &mut used_table_paths)?;
        t.name = resolved_name.clone();
        table_refs.push(TableEntryRef {
            id: t.id.clone(),
            name: resolved_name,
            file: resolved_file,
        });
    }

    let mut graph_refs: Vec<GraphEntryRef> = Vec::with_capacity(graphs.len());
    for g in &mut graphs {
        let (resolved_name, resolved_file) =
            allocate_archive_name(&g.name, &g.id, ".spgh", "data", &mut used_graph_paths)?;
        g.name = resolved_name.clone();
        graph_refs.push(GraphEntryRef {
            id: g.id.clone(),
            name: resolved_name,
            file: resolved_file,
        });
    }

    let mut fit_y_by_x_refs: Vec<DocumentEntryRef> = Vec::with_capacity(fit_y_by_x.len());
    for fit in &mut fit_y_by_x {
        let fit_id = value_required_id(fit, "fitYByX")?;
        let fit_name = value_name_or_fallback(fit, &fit_id);
        let (resolved_name, resolved_file) =
            allocate_archive_name(&fit_name, &fit_id, ".spf", "data", &mut used_data_spf_paths)?;
        set_value_name(fit, &resolved_name, "fitYByX")?;
        fit_y_by_x_refs.push(DocumentEntryRef {
            id: fit_id,
            name: resolved_name,
            file: resolved_file,
            kind: DocumentKind::FitYByX,
        });
    }

    let mut report_refs: Vec<DocumentEntryRef> = Vec::with_capacity(reports.len());
    for report in &mut reports {
        validate_report_value(report, "build bundle report")?;
        let report_id = value_required_id(report, "report")?;
        let report_name = value_name_or_fallback(report, &report_id);
        let (resolved_name, resolved_file) = allocate_archive_name(
            &report_name,
            &report_id,
            ".sprp",
            "data",
            &mut used_report_paths,
        )?;
        set_value_name(report, &resolved_name, "report")?;
        report_refs.push(DocumentEntryRef {
            id: report_id,
            name: resolved_name,
            file: resolved_file,
            kind: DocumentKind::Report,
        });
    }

    let mut tabulate_refs: Vec<DocumentEntryRef> = Vec::with_capacity(tabulates.len());
    for tabulate in &mut tabulates {
        let tabulate_id = value_required_id(tabulate, "tabulate")?;
        let tabulate_name = value_name_or_fallback(tabulate, &tabulate_id);
        let (resolved_name, resolved_file) = allocate_archive_name(
            &tabulate_name,
            &tabulate_id,
            ".spf",
            "data",
            &mut used_data_spf_paths,
        )?;
        set_value_name(tabulate, &resolved_name, "tabulate")?;
        tabulate_refs.push(DocumentEntryRef {
            id: tabulate_id,
            name: resolved_name,
            file: resolved_file,
            kind: DocumentKind::Tabulate,
        });
    }

    let mut distribution_refs: Vec<DocumentEntryRef> = Vec::with_capacity(distributions.len());
    for distribution in &mut distributions {
        let distribution_id = value_required_id(distribution, "distribution")?;
        let distribution_name = value_name_or_fallback(distribution, &distribution_id);
        let (resolved_name, resolved_file) = allocate_archive_name(
            &distribution_name,
            &distribution_id,
            ".spdist",
            "distributions",
            &mut used_distribution_paths,
        )?;
        set_value_name(distribution, &resolved_name, "distribution")?;
        distribution_refs.push(DocumentEntryRef {
            id: distribution_id,
            name: resolved_name,
            file: resolved_file,
            kind: DocumentKind::Distribution,
        });
    }

    let mut analysis_refs: Vec<DocumentEntryRef> = Vec::with_capacity(analyses.len());
    for analysis in &mut analyses {
        validate_analysis_value(analysis, "build bundle analysis")?;
        let analysis_id = value_required_id(analysis, "analysis")?;
        let analysis_name = value_name_or_fallback(analysis, &analysis_id);
        let (resolved_name, resolved_file) = allocate_archive_name(
            &analysis_name,
            &analysis_id,
            ".span",
            "analyses",
            &mut used_analysis_paths,
        )?;
        set_value_name(analysis, &resolved_name, "analysis")?;
        analysis_refs.push(DocumentEntryRef {
            id: analysis_id,
            name: resolved_name,
            file: resolved_file,
            kind: DocumentKind::Analysis,
        });
    }

    let mut snapshot_refs: Vec<SnapshotEntryRef> = Vec::with_capacity(snapshots.len());
    for snapshot in &mut snapshots {
        let snapshot_id = value_required_id(snapshot, "snapshot")?;
        let snapshot_name = value_name_or_fallback(snapshot, &snapshot_id);
        let (resolved_name, resolved_file) = allocate_archive_name(
            &snapshot_name,
            &snapshot_id,
            ".json",
            "snapshots",
            &mut used_snapshot_json_paths,
        )?;
        set_value_name(snapshot, &resolved_name, "snapshot")?;
        snapshot_refs.push(SnapshotEntryRef {
            id: snapshot_id,
            name: resolved_name,
            file: resolved_file,
        });
    }

    let workflow_refs = workflows
        .iter()
        .map(|workflow| WorkflowEntryRef {
            id: workflow.id.clone(),
            name: workflow.name.clone(),
            revision: workflow.revision,
            file: format!("workflow/{}.spwf", workflow.id),
        })
        .collect::<Vec<_>>();
    let table_transform_refs = table_transforms
        .iter()
        .map(|definition| TableTransformEntryRef {
            id: definition.id.clone(),
            name: definition.name.clone(),
            revision: definition.revision,
            file: format!("transforms/{}.sptbtf", definition.id),
        })
        .collect::<Vec<_>>();

    // Collapse `folders` to a sorted, deduplicated, normalized list. Includes
    // any implicit ancestor folders for completeness so an extractor sees the
    // full tree even if the user only created `a/b/c` directly.
    let normalized_folders = normalize_folder_list(folders);
    validate_dataset_filters(dataset_filters)?;
    let dataset_filters = canonicalize_dataset_filters(dataset_filters);

    let manifest_fit_y_by_x = if is_format_v4(&version) {
        Vec::new()
    } else {
        fit_y_by_x.clone()
    };
    let manifest_tabulates = if is_format_v4(&version) {
        Vec::new()
    } else {
        tabulates.clone()
    };
    let known_documents = collect_known_document_refs(
        &table_refs,
        &graph_refs,
        &fit_y_by_x_refs,
        &analysis_refs,
        &distribution_refs,
        &tabulate_refs,
        &report_refs,
        &snapshot_refs,
        &table_transform_refs,
    );
    let lineage_graph = if is_format_v4(&version) {
        let mut lineage_graph = build_project_lineage_graph(
            &table_refs,
            &graph_refs,
            &graphs,
            &fit_y_by_x_refs,
            &fit_y_by_x,
            &analysis_refs,
            &analyses,
            &distribution_refs,
            &distributions,
            &tabulate_refs,
            &tabulates,
            &report_refs,
            &reports,
            &snapshot_refs,
            &table_transform_refs,
            &table_transforms,
            &table_transform_bindings,
            &known_documents,
        )?;
        workflow_domain::seal_project_lineage_graph(&mut lineage_graph)?;
        workflow_domain::validate_lineage_graph(&lineage_graph, &known_documents)?;
        lineage_graph
    } else {
        workflow_domain::ProjectLineageGraph::default()
    };
    let relationships = if is_format_v4(&version) {
        build_data_source_relationships(&lineage_graph)?
    } else {
        Vec::new()
    };

    Ok(ProjectBundle {
        manifest: ProjectManifest {
            name,
            version,
            created_at,
            tables: table_refs,
            graphs: graph_refs,
            graph_builders_new: Vec::new(),
            graph_new_folders: HashMap::new(),
            folders: normalized_folders,
            table_folders: Some(table_folders.clone()),
            graph_folders: Some(graph_folders.clone()),
            fit_y_by_x: manifest_fit_y_by_x,
            fit_y_by_x_folders: fit_y_by_x_folders.clone(),
            fit_models: fit_models.clone(),
            fit_model_folders: fit_model_folders.clone(),
            report_folders: report_folders.clone(),
            tabulates: manifest_tabulates,
            tabulate_folders: tabulate_folders.clone(),
            report_files: report_refs,
            fit_y_by_x_files: fit_y_by_x_refs,
            distributions: distribution_refs,
            distribution_folders: distribution_folders.clone(),
            analyses: analysis_refs,
            analysis_folders: analysis_folders.clone(),
            tabulate_files: tabulate_refs,
            snapshot_files: snapshot_refs,
            workflow_files: workflow_refs,
            table_transform_files: table_transform_refs,
            table_transform_bindings,
            logical_folders,
            workflow_runs,
            lineage_graph,
            relationships,
            dataset_filters,
            dataset_generations: None,
            delta_history: None,
            history_timeline: None,
        },
        tables,
        graphs,
        graph_builders_new: Vec::new(),
        fit_y_by_x,
        fit_models,
        reports,
        distributions,
        analyses,
        tabulates,
        history,
        snapshots,
        workflows,
        table_transforms,
        delta_history: None,
        history_timeline: None,
    })
}

fn validate_native_graph_string(value: &str, field: &str, limit: usize) -> Result<(), AppError> {
    if value.trim().is_empty()
        || value.trim() != value
        || value.len() > limit
        || value.chars().any(char::is_control)
    {
        return Err(AppError::InvalidParam(format!(
            "Invalid graphBuildersNew {field}"
        )));
    }
    Ok(())
}

fn validate_graph_builder_new_hidden_overlay_group_ids(
    overlay_column_id: Option<&str>,
    value: &Value,
) -> Result<(), AppError> {
    let ids = value.as_array().ok_or_else(|| {
        AppError::InvalidParam("Invalid graphBuildersNew hiddenOverlayGroupIds".into())
    })?;
    if ids.len() > 64 {
        return Err(AppError::InvalidParam(
            "Invalid graphBuildersNew hiddenOverlayGroupIds".into(),
        ));
    }
    let mut unique = HashSet::new();
    for id in ids {
        let id = id.as_str().ok_or_else(|| {
            AppError::InvalidParam("Invalid graphBuildersNew hiddenOverlayGroupIds".into())
        })?;
        let valid_group_id = id.len() == 71
            && id.starts_with("sha256:")
            && id
                .as_bytes()
                .iter()
                .skip(7)
                .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase());
        if !valid_group_id || !unique.insert(id) {
            return Err(AppError::InvalidParam(
                "Invalid graphBuildersNew hiddenOverlayGroupIds".into(),
            ));
        }
    }
    if overlay_column_id.is_none() && !ids.is_empty() {
        return Err(AppError::InvalidParam(
            "Invalid graphBuildersNew hiddenOverlayGroupIds".into(),
        ));
    }
    Ok(())
}

pub(crate) fn validate_graph_builder_new_value(value: &Value) -> Result<(), AppError> {
    let object = value.as_object().ok_or_else(|| {
        AppError::InvalidParam("graphBuildersNew document must be an object".into())
    })?;
    let version = value["version"].as_u64().ok_or_else(|| {
        AppError::InvalidParam(
            "Unsupported graphBuildersNew document version (expected 1, 2 or 3)".into(),
        )
    })?;
    let fields: &[&str] = match version {
        1 => &[
            "version",
            "id",
            "name",
            "datasetId",
            "xColumnId",
            "yColumnId",
            "showMean",
            "xMode",
            "rawMode",
            "camera",
        ],
        2 => &[
            "version",
            "id",
            "name",
            "datasetId",
            "xColumnId",
            "yColumnId",
            "overlayColumnId",
            "hiddenOverlayGroupIds",
            "showMean",
            "xMode",
            "rawMode",
            "camera",
        ],
        3 => &["version", "id", "name", "datasetId", "xColumnId", "yColumnId", "overlayColumnId", "hiddenOverlayGroupIds", "xMode", "camera", "layers"],
        _ => {
            return Err(AppError::InvalidParam(
                "Unsupported graphBuildersNew document version (expected 1, 2 or 3)".into(),
            ))
        }
    };
    let optional_fields: &[&str] = match version {
        3 => &["xAxisConfig", "yAxisConfig", "refLinesX", "refLinesY", "autoSpecLinesX", "autoSpecLinesY"],
        _ => &[],
    };
    if fields.iter().any(|field| !object.contains_key(*field))
        || object.keys().any(|key| !fields.contains(&key.as_str()) && !optional_fields.contains(&key.as_str()))
    {
        return Err(AppError::InvalidParam("graphBuildersNew document has missing or unknown fields; runtime fields must not be persisted".into()));
    }
    for field in ["id", "name", "datasetId", "xColumnId", "yColumnId"] {
        if matches!(field, "xColumnId" | "yColumnId") && value[field].is_null() {
            continue;
        }
        let text = value[field]
            .as_str()
            .ok_or_else(|| AppError::InvalidParam(format!("Invalid graphBuildersNew {field}")))?;
        validate_native_graph_string(text, field, if field == "name" { 255 } else { 256 })?;
        if field == "name" {
            validate_display_basename(text)?;
        }
    }
    if (version < 3 && value["showMean"].as_bool().is_none())
        || !matches!(
            value["xMode"].as_str(),
            Some("auto" | "numeric" | "time" | "duration" | "category")
        )
        || (version < 3 && !matches!(
            value["rawMode"].as_str(),
            Some("scatter" | "line" | "pointsLine")
        ))
    {
        return Err(AppError::InvalidParam(
            "Invalid graphBuildersNew modes or showMean".into(),
        ));
    }
    if !value["camera"].is_null() {
        let camera: crate::models::graph_new::GraphNewCameraDomain =
            serde_json::from_value(value["camera"].clone()).map_err(|error| {
                AppError::InvalidParam(format!("Invalid graphBuildersNew camera: {error}"))
            })?;
        camera.validate().map_err(|_| {
            AppError::InvalidParam(
                "graphBuildersNew camera must have finite increasing bounds and spans".into(),
            )
        })?;
    }
    if version >= 2 {
        let overlay_column_id = if value["overlayColumnId"].is_null() {
            None
        } else {
            let overlay_column_id = value["overlayColumnId"].as_str().ok_or_else(|| {
                AppError::InvalidParam("Invalid graphBuildersNew overlayColumnId".into())
            })?;
            validate_native_graph_string(overlay_column_id, "overlayColumnId", 256)?;
            Some(overlay_column_id)
        };
        validate_graph_builder_new_hidden_overlay_group_ids(
            overlay_column_id,
            &value["hiddenOverlayGroupIds"],
        )?;
    }
    if version == 3 {
        let layers: Vec<super::graph_new_layers::GraphNewLayer> = serde_json::from_value(value["layers"].clone())
            .map_err(|_| AppError::InvalidParam("graph_new_invalid_layers".into()))?;
        super::graph_new_layers::validate_layers(&layers)?;
        for key in ["xAxisConfig", "yAxisConfig"] {
            if let Some(cfg) = object.get(key) {
                if !cfg.is_object() {
                    return Err(AppError::InvalidParam(format!("Invalid graphBuildersNew {key}")));
                }
            }
        }
        for key in ["refLinesX", "refLinesY"] {
            if let Some(lines) = object.get(key) {
                if !lines.is_array() {
                    return Err(AppError::InvalidParam(format!("Invalid graphBuildersNew {key}")));
                }
            }
        }
        for key in ["autoSpecLinesX", "autoSpecLinesY"] {
            if let Some(flag) = object.get(key) {
                if !flag.is_boolean() {
                    return Err(AppError::InvalidParam(format!("Invalid graphBuildersNew {key}")));
                }
            }
        }
    }
    Ok(())
}

pub(crate) fn set_graph_builders_new(
    bundle: &mut ProjectBundle,
    mut documents: Vec<Value>,
    folders: HashMap<String, String>,
) -> Result<(), AppError> {
    let mut ids = HashSet::new();
    let mut paths = HashSet::new();
    let mut entries = Vec::with_capacity(documents.len());
    for document in &mut documents {
        validate_graph_builder_new_value(document)?;
        let id = value_required_id(document, "graphBuildersNew")?;
        ensure_unique_bundle_id(&mut ids, &id, "graphBuildersNew")?;
        let name = value_required_name(document, "graphBuildersNew", "graphBuildersNew")?;
        let (name, file) = allocate_archive_name(&name, &id, ".spgn", "graphs-new", &mut paths)?;
        validate_native_graph_string(&name, "name", 255)?;
        set_value_name(document, &name, "graphBuildersNew")?;
        entries.push(DocumentEntryRef {
            id,
            name,
            file,
            kind: DocumentKind::GraphBuilderNew,
        });
    }
    validate_graph_new_folders(&entries, &folders)?;
    bundle.manifest.graph_builders_new = entries;
    bundle.manifest.graph_new_folders = folders;
    bundle.graph_builders_new = documents;
    Ok(())
}

fn validate_graph_new_folders(
    entries: &[DocumentEntryRef],
    folders: &HashMap<String, String>,
) -> Result<(), AppError> {
    let ids: HashSet<&str> = entries.iter().map(|entry| entry.id.as_str()).collect();
    for (id, folder) in folders {
        if !ids.contains(id.as_str()) {
            return Err(AppError::InvalidParam(format!(
                "graphNewFolders references unknown graph: {id}"
            )));
        }
        validate_native_graph_string(folder, "folder", 4096)?;
        for component in folder.split('/') {
            validate_display_basename(component)?;
        }
    }
    Ok(())
}

fn validate_native_graph_payloads(
    manifest: &ProjectManifest,
    documents: &[Value],
) -> Result<(), AppError> {
    if manifest.graph_builders_new.len() != documents.len() {
        return Err(AppError::InvalidParam(
            "graphBuildersNew index/payload count mismatch".into(),
        ));
    }
    let mut ids = HashSet::new();
    for document in documents {
        validate_graph_builder_new_value(document)?;
        let id = value_required_id(document, "graphBuildersNew")?;
        ensure_unique_bundle_id(&mut ids, &id, "graphBuildersNew")?;
        if !manifest
            .graph_builders_new
            .iter()
            .any(|entry| entry.id == id && document["name"].as_str() == Some(entry.name.as_str()))
        {
            return Err(AppError::InvalidParam(
                "graphBuildersNew index/payload mismatch".into(),
            ));
        }
    }
    Ok(())
}

pub(crate) fn write_graph_builders_new<W: Write + Seek>(
    zip: &mut zip::ZipWriter<W>,
    manifest: &ProjectManifest,
    documents: &[Value],
    options: zip::write::SimpleFileOptions,
) -> Result<(), AppError> {
    validate_native_graph_payloads(manifest, documents)?;
    for entry in &manifest.graph_builders_new {
        let document = documents
            .iter()
            .find(|document| document["id"].as_str() == Some(entry.id.as_str()))
            .ok_or_else(|| AppError::InvalidParam("Missing graphBuildersNew payload".into()))?;
        write_zip_json_entry(zip, &entry.file, document, options)?;
    }
    Ok(())
}

fn strip_transient_fit_model_fields(value: Value) -> Value {
    match value {
        Value::Object(mut map) => {
            map.remove("result");
            map.remove("plotRows");
            map.remove("reportState");
            Value::Object(map)
        }
        other => other,
    }
}

fn collect_known_document_refs(
    table_refs: &[TableEntryRef],
    graph_refs: &[GraphEntryRef],
    fit_refs: &[DocumentEntryRef],
    analysis_refs: &[DocumentEntryRef],
    distribution_refs: &[DocumentEntryRef],
    tabulate_refs: &[DocumentEntryRef],
    report_refs: &[DocumentEntryRef],
    snapshot_refs: &[SnapshotEntryRef],
    table_transform_refs: &[TableTransformEntryRef],
) -> HashSet<ProjectDocumentRef> {
    let mut known_documents = HashSet::new();

    for entry in table_refs {
        known_documents.insert(ProjectDocumentRef {
            kind: ProjectDocumentKind::Table,
            id: entry.id.clone(),
        });
    }
    for entry in graph_refs {
        known_documents.insert(ProjectDocumentRef {
            kind: ProjectDocumentKind::Graph,
            id: entry.id.clone(),
        });
    }
    for entry in fit_refs {
        known_documents.insert(ProjectDocumentRef {
            kind: ProjectDocumentKind::FitYByX,
            id: entry.id.clone(),
        });
    }
    for entry in analysis_refs {
        known_documents.insert(ProjectDocumentRef {
            kind: ProjectDocumentKind::Analysis,
            id: entry.id.clone(),
        });
    }
    for entry in distribution_refs {
        known_documents.insert(ProjectDocumentRef {
            kind: ProjectDocumentKind::Distribution,
            id: entry.id.clone(),
        });
    }
    for entry in tabulate_refs {
        known_documents.insert(ProjectDocumentRef {
            kind: ProjectDocumentKind::Tabulate,
            id: entry.id.clone(),
        });
    }
    for entry in report_refs {
        known_documents.insert(ProjectDocumentRef {
            kind: ProjectDocumentKind::Report,
            id: entry.id.clone(),
        });
    }
    for entry in snapshot_refs {
        known_documents.insert(ProjectDocumentRef {
            kind: ProjectDocumentKind::Snapshot,
            id: entry.id.clone(),
        });
    }
    for entry in table_transform_refs {
        known_documents.insert(ProjectDocumentRef {
            kind: ProjectDocumentKind::TableTransform,
            id: entry.id.clone(),
        });
    }

    known_documents
}

fn build_project_lineage_graph(
    table_refs: &[TableEntryRef],
    graph_refs: &[GraphEntryRef],
    graphs: &[GraphDoc],
    fit_refs: &[DocumentEntryRef],
    fit_y_by_x: &[Value],
    analysis_refs: &[DocumentEntryRef],
    analyses: &[Value],
    distribution_refs: &[DocumentEntryRef],
    distributions: &[Value],
    tabulate_refs: &[DocumentEntryRef],
    tabulates: &[Value],
    report_refs: &[DocumentEntryRef],
    reports: &[Value],
    snapshot_refs: &[SnapshotEntryRef],
    table_transform_refs: &[TableTransformEntryRef],
    table_transforms: &[crate::services::table_transform_domain::TableTransformDefinition],
    table_transform_bindings: &[crate::services::table_transform_service::TableTransformProjectBinding],
    known_documents: &HashSet<ProjectDocumentRef>,
) -> Result<workflow_domain::ProjectLineageGraph, AppError> {
    let mut lineage_graph = workflow_domain::ProjectLineageGraph::default();

    let mut artifact_nodes =
        table_refs
            .iter()
            .map(|entry| build_artifact_node(ProjectDocumentKind::Table, &entry.id, &entry.name))
            .chain(graph_refs.iter().map(|entry| {
                build_artifact_node(ProjectDocumentKind::Graph, &entry.id, &entry.name)
            }))
            .chain(fit_refs.iter().map(|entry| {
                build_artifact_node(ProjectDocumentKind::FitYByX, &entry.id, &entry.name)
            }))
            .chain(analysis_refs.iter().map(|entry| {
                build_artifact_node(ProjectDocumentKind::Analysis, &entry.id, &entry.name)
            }))
            .chain(distribution_refs.iter().map(|entry| {
                build_artifact_node(ProjectDocumentKind::Distribution, &entry.id, &entry.name)
            }))
            .chain(tabulate_refs.iter().map(|entry| {
                build_artifact_node(ProjectDocumentKind::Tabulate, &entry.id, &entry.name)
            }))
            .chain(report_refs.iter().map(|entry| {
                build_artifact_node(ProjectDocumentKind::Report, &entry.id, &entry.name)
            }))
            .chain(snapshot_refs.iter().map(|entry| {
                build_artifact_node(ProjectDocumentKind::Snapshot, &entry.id, &entry.name)
            }))
            .collect::<Result<Vec<_>, AppError>>()?;
    artifact_nodes.sort_by(|left, right| left.id.cmp(&right.id));
    lineage_graph.nodes.extend(
        artifact_nodes
            .into_iter()
            .map(workflow_domain::LineageNode::Artifact),
    );

    let mut operation_nodes = Vec::new();
    let mut edges = Vec::new();

    for transform_ref in table_transform_refs {
        let definition = table_transforms
            .iter()
            .find(|definition| definition.id == transform_ref.id)
            .ok_or_else(|| {
                AppError::FileIO(format!(
                    "missing table transform payload for manifest reference {}",
                    transform_ref.id
                ))
            })?;
        let binding = table_transform_bindings
            .iter()
            .find(|binding| binding.definition_id == transform_ref.id)
            .ok_or_else(|| {
                AppError::FileIO(format!(
                    "missing table transform binding for manifest reference {}",
                    transform_ref.id
                ))
            })?;
        ensure_known_source_table(&definition.output.table_document_id, known_documents)?;
        let operation_id = format!("operation-table-transform-{}", definition.id);
        let output_port_id = format!("{operation_id}-output");
        let mut input_ports = Vec::new();
        for input in &binding.inputs {
            ensure_known_source_table(&input.table_document_id, known_documents)?;
            let input_port_id = format!("{operation_id}-input-{}", input.role);
            input_ports.push(workflow_domain::LineagePort {
                id: input_port_id.clone(),
                name: input.role.clone(),
                payload_kind: workflow_domain::PortPayloadKind::Table,
            });
            let source_artifact_id =
                artifact_node_id(&ProjectDocumentKind::Table, &input.table_document_id);
            edges.push(workflow_domain::LineageEdge {
                id: format!(
                    "consumes-table-{}-to-transform-{}-{}",
                    input.table_document_id, definition.id, input.role
                ),
                kind: workflow_domain::LineageEdgeKind::Consumes,
                source: workflow_domain::LineageEndpoint {
                    node_id: source_artifact_id.clone(),
                    port_id: format!("{source_artifact_id}-output"),
                },
                target: workflow_domain::LineageEndpoint {
                    node_id: operation_id.clone(),
                    port_id: input_port_id,
                },
            });
        }
        operation_nodes.push(workflow_domain::OperationNode {
            id: operation_id.clone(),
            kind: workflow_domain::OperationKind::TableTransform,
            schema_version: definition.format_version.clone(),
            configuration: Some(serde_json::to_value(definition).map_err(|error| {
                AppError::FileIO(format!("failed to encode table transform lineage: {error}"))
            })?),
            document_ref: Some(ProjectDocumentRef {
                kind: ProjectDocumentKind::TableTransform,
                id: definition.id.clone(),
            }),
            input_ports,
            output_ports: vec![workflow_domain::LineagePort {
                id: output_port_id.clone(),
                name: "output".to_string(),
                payload_kind: workflow_domain::PortPayloadKind::Table,
            }],
        });
        let output_artifact_id = artifact_node_id(
            &ProjectDocumentKind::Table,
            &definition.output.table_document_id,
        );
        edges.push(workflow_domain::LineageEdge {
            id: format!(
                "produces-transform-{}-to-table-{}",
                definition.id, definition.output.table_document_id
            ),
            kind: workflow_domain::LineageEdgeKind::Produces,
            source: workflow_domain::LineageEndpoint {
                node_id: operation_id,
                port_id: output_port_id,
            },
            target: workflow_domain::LineageEndpoint {
                node_id: output_artifact_id.clone(),
                port_id: format!("{output_artifact_id}-input"),
            },
        });
    }

    for graph_doc in graphs {
        if let Some(source_id) = non_blank_string(graph_doc.body.get("sourceDatasetId")) {
            ensure_known_source_table(source_id, known_documents)?;
            let target_ref = ProjectDocumentRef {
                kind: ProjectDocumentKind::Graph,
                id: graph_doc.id.clone(),
            };
            let (operation_node, consume_edge, produce_edge) = build_project_lineage_operation(
                source_id,
                &target_ref,
                normalized_lineage_configuration(Value::Object(graph_doc.body.clone())),
            )?;
            operation_nodes.push(operation_node);
            edges.push(consume_edge);
            edges.push(produce_edge);
        }
    }

    for fit_ref in fit_refs {
        let fit_value = fit_y_by_x
            .iter()
            .find(|value| value.get("id").and_then(Value::as_str) == Some(fit_ref.id.as_str()))
            .ok_or_else(|| {
                AppError::FileIO(format!(
                    "missing fit payload for manifest reference {}",
                    fit_ref.id
                ))
            })?;
        if let Some(source_id) = non_blank_string(fit_value.get("sourceDatasetId")) {
            ensure_known_source_table(source_id, known_documents)?;
            let target_ref = ProjectDocumentRef {
                kind: ProjectDocumentKind::FitYByX,
                id: fit_ref.id.clone(),
            };
            let (operation_node, consume_edge, produce_edge) = build_project_lineage_operation(
                source_id,
                &target_ref,
                normalized_lineage_configuration(fit_value.clone()),
            )?;
            operation_nodes.push(operation_node);
            edges.push(consume_edge);
            edges.push(produce_edge);
        }
    }

    for analysis_ref in analysis_refs {
        let analysis = document_payload(analyses, analysis_ref, "analysis")?;
        if let Some(source_id) = analysis
            .get("source")
            .and_then(|source| source.get("datasetId"))
            .and_then(Value::as_str)
        {
            let source_ref = ProjectDocumentRef {
                kind: ProjectDocumentKind::Table,
                id: source_id.to_string(),
            };
            if !known_documents.contains(&source_ref) {
                continue;
            }
            let target_ref = ProjectDocumentRef {
                kind: ProjectDocumentKind::Analysis,
                id: analysis_ref.id.clone(),
            };
            let (operation_node, consume_edge, produce_edge) = build_project_lineage_operation(
                source_id,
                &target_ref,
                normalized_lineage_configuration(analysis.clone()),
            )?;
            operation_nodes.push(operation_node);
            edges.push(consume_edge);
            edges.push(produce_edge);
        }
    }

    for distribution_ref in distribution_refs {
        let distribution = document_payload(distributions, distribution_ref, "distribution")?;
        if let Some(source_id) = non_blank_string(distribution.get("sourceDatasetId")) {
            let source_ref = ProjectDocumentRef {
                kind: ProjectDocumentKind::Table,
                id: source_id.to_string(),
            };
            if !known_documents.contains(&source_ref) {
                continue;
            }
            let target_ref = ProjectDocumentRef {
                kind: ProjectDocumentKind::Distribution,
                id: distribution_ref.id.clone(),
            };
            let (operation_node, consume_edge, produce_edge) = build_project_lineage_operation(
                source_id,
                &target_ref,
                normalized_lineage_configuration(distribution.clone()),
            )?;
            operation_nodes.push(operation_node);
            edges.push(consume_edge);
            edges.push(produce_edge);
        }
    }

    for tabulate_ref in tabulate_refs {
        let tabulate_value = tabulates
            .iter()
            .find(|value| value.get("id").and_then(Value::as_str) == Some(tabulate_ref.id.as_str()))
            .ok_or_else(|| {
                AppError::FileIO(format!(
                    "missing tabulate payload for manifest reference {}",
                    tabulate_ref.id
                ))
            })?;
        if let Some(source_id) = non_blank_string(tabulate_value.get("sourceDatasetId")) {
            let source_ref = ProjectDocumentRef {
                kind: ProjectDocumentKind::Table,
                id: source_id.to_string(),
            };
            if !known_documents.contains(&source_ref) {
                continue;
            }
            let target_ref = ProjectDocumentRef {
                kind: ProjectDocumentKind::Tabulate,
                id: tabulate_ref.id.clone(),
            };
            let (operation_node, consume_edge, produce_edge) = build_project_lineage_operation(
                source_id,
                &target_ref,
                normalized_lineage_configuration(tabulate_value.clone()),
            )?;
            operation_nodes.push(operation_node);
            edges.push(consume_edge);
            edges.push(produce_edge);
        }
    }

    for report_ref in report_refs {
        let report = document_payload(reports, report_ref, "report")?;
        let markdown = report.get("markdown").and_then(Value::as_str).unwrap_or("");
        let target_ref = ProjectDocumentRef {
            kind: ProjectDocumentKind::Report,
            id: report_ref.id.clone(),
        };
        let (operation_node, mut report_edges) = build_report_lineage_operation(
            &target_ref,
            normalized_lineage_configuration(report.clone()),
            markdown,
            known_documents,
        )?;
        operation_nodes.push(operation_node);
        edges.append(&mut report_edges);
    }

    operation_nodes.sort_by(|left, right| left.id.cmp(&right.id));
    lineage_graph.nodes.extend(
        operation_nodes
            .into_iter()
            .map(workflow_domain::LineageNode::Operation),
    );
    edges.sort_by(|left, right| left.id.cmp(&right.id));
    lineage_graph.edges = edges;

    Ok(lineage_graph)
}

pub fn refresh_project_lineage_graph(bundle: &mut ProjectBundle) -> Result<bool, AppError> {
    if !is_format_v4(&bundle.manifest.version) {
        return Ok(false);
    }

    let known_documents = collect_known_document_refs(
        &bundle.manifest.tables,
        &bundle.manifest.graphs,
        &bundle.manifest.fit_y_by_x_files,
        &bundle.manifest.analyses,
        &bundle.manifest.distributions,
        &bundle.manifest.tabulate_files,
        &bundle.manifest.report_files,
        &bundle.manifest.snapshot_files,
        &bundle.manifest.table_transform_files,
    );
    let mut rebuilt = build_project_lineage_graph(
        &bundle.manifest.tables,
        &bundle.manifest.graphs,
        &bundle.graphs,
        &bundle.manifest.fit_y_by_x_files,
        &bundle.fit_y_by_x,
        &bundle.manifest.analyses,
        &bundle.analyses,
        &bundle.manifest.distributions,
        &bundle.distributions,
        &bundle.manifest.tabulate_files,
        &bundle.tabulates,
        &bundle.manifest.report_files,
        &bundle.reports,
        &bundle.manifest.snapshot_files,
        &bundle.manifest.table_transform_files,
        &bundle.table_transforms,
        &bundle.manifest.table_transform_bindings,
        &known_documents,
    )?;
    workflow_domain::seal_project_lineage_graph(&mut rebuilt)?;
    workflow_domain::validate_lineage_graph(&rebuilt, &known_documents)?;

    let persisted = &bundle.manifest.lineage_graph;
    let persisted_body_hash = workflow_domain::project_lineage_graph_hash(persisted)?;
    let requires_migration = persisted.graph_version
        != workflow_domain::PROJECT_LINEAGE_GRAPH_VERSION
        || persisted.graph_hash != persisted_body_hash
        || persisted.graph_hash != rebuilt.graph_hash;

    bundle.manifest.lineage_graph = rebuilt;
    bundle.manifest.relationships =
        build_data_source_relationships(&bundle.manifest.lineage_graph)?;
    Ok(requires_migration)
}

fn build_artifact_node(
    kind: ProjectDocumentKind,
    id: &str,
    name: &str,
) -> Result<workflow_domain::ArtifactNode, AppError> {
    let node_id = artifact_node_id(&kind, id);
    let payload_kind = port_payload_kind(&kind)?;

    Ok(workflow_domain::ArtifactNode {
        id: node_id.clone(),
        document_ref: ProjectDocumentRef {
            kind: kind.clone(),
            id: id.to_string(),
        },
        name: name.to_string(),
        parent_folder_id: None,
        artifact_kind: artifact_kind(&kind)?,
        input_port: workflow_domain::LineagePort {
            id: format!("{node_id}-input"),
            name: "input".to_string(),
            payload_kind: payload_kind.clone(),
        },
        output_port: workflow_domain::LineagePort {
            id: format!("{node_id}-output"),
            name: "output".to_string(),
            payload_kind,
        },
        materialized_by_workflow_run_id: None,
    })
}

fn ensure_known_source_table(
    source_id: &str,
    known_documents: &HashSet<ProjectDocumentRef>,
) -> Result<(), AppError> {
    let source_ref = ProjectDocumentRef {
        kind: ProjectDocumentKind::Table,
        id: source_id.to_string(),
    };
    if known_documents.contains(&source_ref) {
        return Ok(());
    }

    Err(AppError::InvalidParam(format!(
        "lineage graph references unknown source table id: {source_id}"
    )))
}

fn build_project_lineage_operation(
    source_id: &str,
    target_ref: &ProjectDocumentRef,
    configuration: Value,
) -> Result<
    (
        workflow_domain::OperationNode,
        workflow_domain::LineageEdge,
        workflow_domain::LineageEdge,
    ),
    AppError,
> {
    let target_kind_key = document_kind_key(&target_ref.kind);
    let operation_id = format!("operation-{target_kind_key}-{}", target_ref.id);
    let source_artifact_id = artifact_node_id(&ProjectDocumentKind::Table, source_id);
    let target_artifact_id = artifact_node_id(&target_ref.kind, &target_ref.id);
    let operation_input_port_id = format!("{operation_id}-input");
    let operation_output_port_id = format!("{operation_id}-output");

    let operation_node = workflow_domain::OperationNode {
        id: operation_id.clone(),
        kind: operation_kind(&target_ref.kind)?,
        schema_version: "1".to_string(),
        configuration: Some(configuration),
        document_ref: Some(target_ref.clone()),
        input_ports: vec![workflow_domain::LineagePort {
            id: operation_input_port_id.clone(),
            name: "source".to_string(),
            payload_kind: workflow_domain::PortPayloadKind::Table,
        }],
        output_ports: vec![workflow_domain::LineagePort {
            id: operation_output_port_id.clone(),
            name: "result".to_string(),
            payload_kind: port_payload_kind(&target_ref.kind)?,
        }],
    };

    let consume_edge = workflow_domain::LineageEdge {
        id: format!(
            "consumes-table-{source_id}-to-{target_kind_key}-{}",
            target_ref.id
        ),
        kind: workflow_domain::LineageEdgeKind::Consumes,
        source: workflow_domain::LineageEndpoint {
            node_id: source_artifact_id.clone(),
            port_id: format!("{source_artifact_id}-output"),
        },
        target: workflow_domain::LineageEndpoint {
            node_id: operation_id.clone(),
            port_id: operation_input_port_id,
        },
    };
    let produce_edge = workflow_domain::LineageEdge {
        id: format!(
            "produces-{target_kind_key}-{}-to-{target_kind_key}-{}",
            target_ref.id, target_ref.id
        ),
        kind: workflow_domain::LineageEdgeKind::Produces,
        source: workflow_domain::LineageEndpoint {
            node_id: operation_id,
            port_id: operation_output_port_id,
        },
        target: workflow_domain::LineageEndpoint {
            node_id: target_artifact_id.clone(),
            port_id: format!("{target_artifact_id}-input"),
        },
    };

    Ok((operation_node, consume_edge, produce_edge))
}

fn document_payload<'a>(
    documents: &'a [Value],
    entry: &DocumentEntryRef,
    label: &str,
) -> Result<&'a Value, AppError> {
    documents
        .iter()
        .find(|value| value.get("id").and_then(Value::as_str) == Some(entry.id.as_str()))
        .ok_or_else(|| {
            AppError::FileIO(format!(
                "missing {label} payload for manifest reference {}",
                entry.id
            ))
        })
}

fn normalized_lineage_configuration(value: Value) -> Value {
    match value {
        Value::Object(mut object) => {
            for key in ["id", "name", "createdAt", "updatedAt"] {
                object.remove(key);
            }
            Value::Object(object)
        }
        scalar => scalar,
    }
}

fn build_report_lineage_operation(
    target_ref: &ProjectDocumentRef,
    configuration: Value,
    markdown: &str,
    known_documents: &HashSet<ProjectDocumentRef>,
) -> Result<
    (
        workflow_domain::OperationNode,
        Vec<workflow_domain::LineageEdge>,
    ),
    AppError,
> {
    let operation_id = format!("operation-report-{}", target_ref.id);
    let output_port_id = format!("{operation_id}-output");
    let mut input_ports = Vec::new();
    let mut edges = Vec::new();

    for source_ref in report_dependencies(markdown) {
        if !known_documents.contains(&source_ref) {
            return Err(AppError::InvalidParam(format!(
                "report {} references unknown {} document {}",
                target_ref.id,
                document_kind_key(&source_ref.kind),
                source_ref.id
            )));
        }
        let source_kind_key = document_kind_key(&source_ref.kind);
        let source_artifact_id = artifact_node_id(&source_ref.kind, &source_ref.id);
        let input_port_id = format!("{operation_id}-input-{source_kind_key}-{}", source_ref.id);
        input_ports.push(workflow_domain::LineagePort {
            id: input_port_id.clone(),
            name: format!("{source_kind_key}:{}", source_ref.id),
            payload_kind: port_payload_kind(&source_ref.kind)?,
        });
        edges.push(workflow_domain::LineageEdge {
            id: format!(
                "consumes-{source_kind_key}-{}-to-report-{}",
                source_ref.id, target_ref.id
            ),
            kind: workflow_domain::LineageEdgeKind::Consumes,
            source: workflow_domain::LineageEndpoint {
                node_id: source_artifact_id.clone(),
                port_id: format!("{source_artifact_id}-output"),
            },
            target: workflow_domain::LineageEndpoint {
                node_id: operation_id.clone(),
                port_id: input_port_id,
            },
        });
    }

    let target_artifact_id = artifact_node_id(&target_ref.kind, &target_ref.id);
    edges.push(workflow_domain::LineageEdge {
        id: format!(
            "produces-report-{}-to-report-{}",
            target_ref.id, target_ref.id
        ),
        kind: workflow_domain::LineageEdgeKind::Produces,
        source: workflow_domain::LineageEndpoint {
            node_id: operation_id.clone(),
            port_id: output_port_id.clone(),
        },
        target: workflow_domain::LineageEndpoint {
            node_id: target_artifact_id.clone(),
            port_id: format!("{target_artifact_id}-input"),
        },
    });

    Ok((
        workflow_domain::OperationNode {
            id: operation_id,
            kind: workflow_domain::OperationKind::ReportComposition,
            schema_version: "1".to_string(),
            configuration: Some(configuration),
            document_ref: Some(target_ref.clone()),
            input_ports,
            output_ports: vec![workflow_domain::LineagePort {
                id: output_port_id,
                name: "result".to_string(),
                payload_kind: workflow_domain::PortPayloadKind::Report,
            }],
        },
        edges,
    ))
}

fn report_dependencies(markdown: &str) -> Vec<ProjectDocumentRef> {
    let mut dependencies = HashSet::new();
    let mut fence: Option<(char, usize)> = None;

    for line in markdown.lines() {
        let line = line.trim_end_matches('\r');
        let candidate = line.trim_start_matches(' ');
        let indent = line.len() - candidate.len();
        if indent <= 3 {
            if let Some((marker, length)) = fence {
                let marker_count = candidate
                    .chars()
                    .take_while(|value| *value == marker)
                    .count();
                if marker_count >= length
                    && candidate[marker_count..].chars().all(char::is_whitespace)
                {
                    fence = None;
                }
                continue;
            }

            let marker = candidate
                .chars()
                .next()
                .filter(|value| *value == '`' || *value == '~');
            if let Some(marker) = marker {
                let marker_count = candidate
                    .chars()
                    .take_while(|value| *value == marker)
                    .count();
                if marker_count >= 3 {
                    fence = Some((marker, marker_count));
                    continue;
                }
            }
        }

        if fence.is_none() {
            if let Some(dependency) = parse_report_embed_line(line) {
                dependencies.insert(dependency);
            }
        }
    }

    let mut dependencies = dependencies.into_iter().collect::<Vec<_>>();
    dependencies.sort_by(|left, right| {
        document_kind_key(&left.kind)
            .cmp(document_kind_key(&right.kind))
            .then_with(|| left.id.cmp(&right.id))
    });
    dependencies
}

fn parse_report_embed_line(line: &str) -> Option<ProjectDocumentRef> {
    let body = line
        .strip_prefix("{{sp-embed kind=\"")?
        .strip_suffix("\"}}")?;
    let (kind, id) = body.split_once("\" id=\"")?;
    if id.is_empty()
        || id.chars().any(|value| {
            value.is_whitespace() || value.is_control() || matches!(value, '"' | '{' | '}')
        })
    {
        return None;
    }
    let kind = match kind {
        "table" => ProjectDocumentKind::Table,
        "graph" => ProjectDocumentKind::Graph,
        "fitYByX" => ProjectDocumentKind::Analysis,
        "hypothesisTest" | "msa" | "pareto" | "ocCurve" | "multivariateCorrelation" | "partialLeastSquares" | "discriminant" | "factorAnalysis" | "principalComponents" => ProjectDocumentKind::Analysis,
        "tabulate" => ProjectDocumentKind::Tabulate,
        "distribution" => ProjectDocumentKind::Distribution,
        _ => return None,
    };
    Some(ProjectDocumentRef {
        kind,
        id: id.to_string(),
    })
}

fn build_data_source_relationships(
    lineage_graph: &workflow_domain::ProjectLineageGraph,
) -> Result<Vec<ProjectRelationship>, AppError> {
    let mut artifacts_by_node_id: HashMap<&str, ProjectDocumentRef> = HashMap::new();
    let mut consumes_by_operation_id: HashMap<&str, Vec<ProjectDocumentRef>> = HashMap::new();
    let mut produces_by_operation_id: HashMap<&str, Vec<ProjectDocumentRef>> = HashMap::new();

    for node in &lineage_graph.nodes {
        if let workflow_domain::LineageNode::Artifact(artifact) = node {
            artifacts_by_node_id.insert(artifact.id.as_str(), artifact.document_ref.clone());
        }
    }

    for edge in &lineage_graph.edges {
        match edge.kind {
            workflow_domain::LineageEdgeKind::Consumes => {
                let source = artifacts_by_node_id
                    .get(edge.source.node_id.as_str())
                    .ok_or_else(|| {
                        AppError::InvalidParam(format!(
                            "lineage graph consumes edge references unknown artifact {}",
                            edge.source.node_id
                        ))
                    })?
                    .clone();
                consumes_by_operation_id
                    .entry(edge.target.node_id.as_str())
                    .or_default()
                    .push(source);
            }
            workflow_domain::LineageEdgeKind::Produces => {
                let target = artifacts_by_node_id
                    .get(edge.target.node_id.as_str())
                    .ok_or_else(|| {
                        AppError::InvalidParam(format!(
                            "lineage graph produces edge references unknown artifact {}",
                            edge.target.node_id
                        ))
                    })?
                    .clone();
                produces_by_operation_id
                    .entry(edge.source.node_id.as_str())
                    .or_default()
                    .push(target);
            }
        }
    }

    let mut relationships = Vec::new();
    for (operation_id, sources) in &consumes_by_operation_id {
        let Some(targets) = produces_by_operation_id.get(operation_id) else {
            continue;
        };
        for source in sources {
            if source.kind != ProjectDocumentKind::Table {
                continue;
            }
            for target in targets {
                if matches!(
                    target.kind,
                    ProjectDocumentKind::Graph
                        | ProjectDocumentKind::FitYByX
                        | ProjectDocumentKind::Tabulate
                ) {
                    relationships.push(ProjectRelationship {
                        kind: ProjectRelationshipKind::DataSource,
                        source: source.clone(),
                        target: target.clone(),
                    });
                }
            }
        }
    }

    relationships
        .sort_by(|left, right| relationship_sort_key(left).cmp(&relationship_sort_key(right)));
    relationships
        .dedup_by(|left, right| relationship_sort_key(left) == relationship_sort_key(right));
    Ok(relationships)
}

fn relationship_sort_key(relationship: &ProjectRelationship) -> (String, String, String, String) {
    (
        relationship.source.id.to_ascii_lowercase(),
        document_kind_key(&relationship.source.kind).to_string(),
        document_kind_key(&relationship.target.kind).to_string(),
        relationship.target.id.to_ascii_lowercase(),
    )
}

fn artifact_node_id(kind: &ProjectDocumentKind, id: &str) -> String {
    format!("artifact-{}-{id}", document_kind_key(kind))
}

fn document_kind_key(kind: &ProjectDocumentKind) -> &'static str {
    match kind {
        ProjectDocumentKind::Table => "table",
        ProjectDocumentKind::TableTransform => "tableTransform",
        ProjectDocumentKind::Graph => "graph",
        ProjectDocumentKind::Analysis => "analysis",
        ProjectDocumentKind::Distribution => "distribution",
        ProjectDocumentKind::FitYByX => "fitYByX",
        ProjectDocumentKind::Tabulate => "tabulate",
        ProjectDocumentKind::Report => "report",
        ProjectDocumentKind::Snapshot => "snapshot",
    }
}

fn artifact_kind(kind: &ProjectDocumentKind) -> Result<workflow_domain::ArtifactKind, AppError> {
    match kind {
        ProjectDocumentKind::Table => Ok(workflow_domain::ArtifactKind::Table),
        ProjectDocumentKind::Graph => Ok(workflow_domain::ArtifactKind::Graph),
        ProjectDocumentKind::Analysis => Ok(workflow_domain::ArtifactKind::Analysis),
        ProjectDocumentKind::Distribution => Ok(workflow_domain::ArtifactKind::Distribution),
        ProjectDocumentKind::FitYByX => Ok(workflow_domain::ArtifactKind::FitYByX),
        ProjectDocumentKind::Tabulate => Ok(workflow_domain::ArtifactKind::Tabulate),
        ProjectDocumentKind::Report => Ok(workflow_domain::ArtifactKind::Report),
        ProjectDocumentKind::Snapshot => Ok(workflow_domain::ArtifactKind::Snapshot),
        ProjectDocumentKind::TableTransform => Err(AppError::InvalidParam(
            "table transform definitions are operation documents, not artifacts".to_string(),
        )),
    }
}

fn port_payload_kind(
    kind: &ProjectDocumentKind,
) -> Result<workflow_domain::PortPayloadKind, AppError> {
    match kind {
        ProjectDocumentKind::Table => Ok(workflow_domain::PortPayloadKind::Table),
        ProjectDocumentKind::Graph => Ok(workflow_domain::PortPayloadKind::Graph),
        ProjectDocumentKind::Analysis => Ok(workflow_domain::PortPayloadKind::Analysis),
        ProjectDocumentKind::Distribution => Ok(workflow_domain::PortPayloadKind::Distribution),
        ProjectDocumentKind::FitYByX => Ok(workflow_domain::PortPayloadKind::FitYByX),
        ProjectDocumentKind::Tabulate => Ok(workflow_domain::PortPayloadKind::Tabulate),
        ProjectDocumentKind::Report => Ok(workflow_domain::PortPayloadKind::Report),
        ProjectDocumentKind::Snapshot => Ok(workflow_domain::PortPayloadKind::Snapshot),
        ProjectDocumentKind::TableTransform => Err(AppError::InvalidParam(
            "table transform definitions do not carry artifact payloads".to_string(),
        )),
    }
}

fn operation_kind(kind: &ProjectDocumentKind) -> Result<workflow_domain::OperationKind, AppError> {
    match kind {
        ProjectDocumentKind::TableTransform => Ok(workflow_domain::OperationKind::TableTransform),
        ProjectDocumentKind::Graph => Ok(workflow_domain::OperationKind::GraphGeneration),
        ProjectDocumentKind::Analysis | ProjectDocumentKind::Distribution => {
            Ok(workflow_domain::OperationKind::AnalysisExecution)
        }
        ProjectDocumentKind::FitYByX => Ok(workflow_domain::OperationKind::FitYByX),
        ProjectDocumentKind::Tabulate => Ok(workflow_domain::OperationKind::Tabulate),
        ProjectDocumentKind::Report => Ok(workflow_domain::OperationKind::ReportComposition),
        other => Err(AppError::InvalidParam(format!(
            "unsupported lineage operation target kind: {:?}",
            other
        ))),
    }
}

fn non_blank_string(value: Option<&Value>) -> Option<&str> {
    value
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
}

fn data_source_relationship(
    source_id: &str,
    target_kind: ProjectDocumentKind,
    target_id: &str,
) -> ProjectRelationship {
    ProjectRelationship {
        kind: ProjectRelationshipKind::DataSource,
        source: ProjectDocumentRef {
            kind: ProjectDocumentKind::Table,
            id: source_id.to_string(),
        },
        target: ProjectDocumentRef {
            kind: target_kind,
            id: target_id.to_string(),
        },
    }
}

fn strip_transient_fit_y_by_x_fields(value: Value) -> Value {
    match value {
        Value::Object(mut map) => {
            map.remove("result");
            map.remove("reportState");
            Value::Object(map)
        }
        other => other,
    }
}

fn strip_transient_distribution_fields(value: Value) -> Value {
    match value {
        Value::Object(mut map) => {
            for field in [
                "result",
                "reportResult",
                "graphFrames",
                "frames",
                "snapshot",
                "snapshots",
                "runState",
            ] {
                map.remove(field);
            }
            Value::Object(map)
        }
        other => other,
    }
}

/// Write a `ProjectBundle` to disk as a zip archive at `path`.
///
/// Strategy: write to `<path>.tmp` first, then rename over the original. Gives
/// us a much safer path than a direct in-place overwrite on Windows.
pub fn write_project_archive(bundle: &ProjectBundle, path: &str) -> Result<(), AppError> {
    write_project_archive_impl(bundle, path, true)
}

#[cfg(test)]
pub(crate) fn write_legacy_project_archive_for_test(
    bundle: &ProjectBundle,
    path: &str,
) -> Result<(), AppError> {
    write_project_archive_impl(bundle, path, false)
}

fn write_project_archive_impl(
    bundle: &ProjectBundle,
    path: &str,
    strip_standalone_filters: bool,
) -> Result<(), AppError> {
    validate_bundle_before_write(bundle)?;

    let tmp_path = format!("{}.tmp", path);
    let write_result = (|| -> Result<(), AppError> {
        let file = std::fs::File::create(&tmp_path)?;
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let dir_opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        let write_v4_flat = is_format_v4(&bundle.manifest.version);

        write_zip_json_entry_pretty(&mut zip, "manifest.json", &bundle.manifest, opts)?;
        write_graph_builders_new(&mut zip, &bundle.manifest, &bundle.graph_builders_new, opts)?;

        if !write_v4_flat {
            // Older bundles keep explicit directories so extraction preserves
            // the legacy logical tree. v4 intentionally writes a flat payload layout.
            let mut all_dirs: HashSet<String> = HashSet::new();
            for f in &bundle.manifest.folders {
                for anc in folder_ancestors(f) {
                    all_dirs.insert(anc);
                }
            }
            for t in &bundle.manifest.tables {
                if let Some(parent) = parent_folder(&t.file) {
                    for anc in folder_ancestors(&parent) {
                        all_dirs.insert(anc);
                    }
                }
            }
            for g in &bundle.manifest.graphs {
                if let Some(parent) = parent_folder(&g.file) {
                    for anc in folder_ancestors(&parent) {
                        all_dirs.insert(anc);
                    }
                }
            }
            let mut dirs_sorted: Vec<String> = all_dirs.into_iter().collect();
            dirs_sorted.sort();
            for d in &dirs_sorted {
                zip.add_directory(format!("{}/", d), dir_opts)
                    .map_err(|e| AppError::FileIO(e.to_string()))?;
            }
        }

        // Map each TableDoc / GraphDoc by id so we can pair them with the
        // manifest entry that holds the authoritative archive path.
        let table_by_id: HashMap<&str, &TableDoc> =
            bundle.tables.iter().map(|t| (t.id.as_str(), t)).collect();
        let graph_by_id: HashMap<&str, &GraphDoc> =
            bundle.graphs.iter().map(|g| (g.id.as_str(), g)).collect();
        let fit_by_id: HashMap<&str, &Value> = bundle
            .fit_y_by_x
            .iter()
            .filter_map(|value| {
                value
                    .get("id")
                    .and_then(Value::as_str)
                    .map(|id| (id, value))
            })
            .collect();
        let report_by_id: HashMap<&str, &Value> = bundle
            .reports
            .iter()
            .filter_map(|value| {
                value
                    .get("id")
                    .and_then(Value::as_str)
                    .map(|id| (id, value))
            })
            .collect();
        let distribution_by_id: HashMap<&str, &Value> = bundle
            .distributions
            .iter()
            .filter_map(|value| {
                value
                    .get("id")
                    .and_then(Value::as_str)
                    .map(|id| (id, value))
            })
            .collect();
        let analysis_by_id: HashMap<&str, &Value> = bundle
            .analyses
            .iter()
            .filter_map(|value| {
                value
                    .get("id")
                    .and_then(Value::as_str)
                    .map(|id| (id, value))
            })
            .collect();
        let tabulate_by_id: HashMap<&str, &Value> = bundle
            .tabulates
            .iter()
            .filter_map(|value| {
                value
                    .get("id")
                    .and_then(Value::as_str)
                    .map(|id| (id, value))
            })
            .collect();
        let snapshot_by_id: HashMap<&str, &Value> = bundle
            .snapshots
            .iter()
            .filter_map(|value| {
                value
                    .get("id")
                    .and_then(Value::as_str)
                    .map(|id| (id, value))
            })
            .collect();
        let workflow_by_id: HashMap<&str, &workflow_domain::WorkflowDefinition> = bundle
            .workflows
            .iter()
            .map(|workflow| (workflow.id.as_str(), workflow))
            .collect();
        let transform_by_id: HashMap<
            &str,
            &crate::services::table_transform_domain::TableTransformDefinition,
        > = bundle
            .table_transforms
            .iter()
            .map(|definition| (definition.id.as_str(), definition))
            .collect();

        for entry in &bundle.manifest.tables {
            let doc = table_by_id.get(entry.id.as_str()).ok_or_else(|| {
                AppError::FileIO(format!(
                    "missing table payload for manifest reference {}",
                    entry.id
                ))
            })?;
            write_zip_json_entry(&mut zip, &entry.file, doc, opts)?;
        }
        for entry in &bundle.manifest.graphs {
            let doc = graph_by_id.get(entry.id.as_str()).ok_or_else(|| {
                AppError::FileIO(format!(
                    "missing graph payload for manifest reference {}",
                    entry.id
                ))
            })?;
            if strip_standalone_filters {
                let sanitized = without_standalone_filters(doc);
                write_zip_json_entry(&mut zip, &entry.file, &sanitized, opts)?;
            } else {
                write_zip_json_entry(&mut zip, &entry.file, doc, opts)?;
            }
        }
        for entry in &bundle.manifest.fit_y_by_x_files {
            let doc = fit_by_id.get(entry.id.as_str()).ok_or_else(|| {
                AppError::FileIO(format!(
                    "missing fit payload for manifest reference {}",
                    entry.id
                ))
            })?;
            let synced = indexed_payload_with_manifest_name(doc, &entry.id, &entry.name, "fit")?;
            write_zip_json_entry(&mut zip, &entry.file, &synced, opts)?;
        }
        for entry in &bundle.manifest.report_files {
            let doc = report_by_id.get(entry.id.as_str()).ok_or_else(|| {
                AppError::FileIO(format!(
                    "missing report payload for manifest reference {}",
                    entry.id
                ))
            })?;
            let synced = indexed_payload_with_manifest_name(doc, &entry.id, &entry.name, "report")?;
            write_zip_json_entry(&mut zip, &entry.file, &synced, opts)?;
        }
        for entry in &bundle.manifest.distributions {
            let doc = distribution_by_id.get(entry.id.as_str()).ok_or_else(|| {
                AppError::FileIO(format!(
                    "missing distribution payload for manifest reference {}",
                    entry.id
                ))
            })?;
            let synced =
                indexed_payload_with_manifest_name(doc, &entry.id, &entry.name, "distribution")?;
            write_zip_json_entry(&mut zip, &entry.file, &synced, opts)?;
        }
        for entry in &bundle.manifest.analyses {
            let doc = analysis_by_id.get(entry.id.as_str()).ok_or_else(|| {
                AppError::FileIO(format!(
                    "missing analysis payload for manifest reference {}",
                    entry.id
                ))
            })?;
            let synced =
                indexed_payload_with_manifest_name(doc, &entry.id, &entry.name, "analysis")?;
            write_zip_json_entry(&mut zip, &entry.file, &synced, opts)?;
        }
        for entry in &bundle.manifest.tabulate_files {
            let doc = tabulate_by_id.get(entry.id.as_str()).ok_or_else(|| {
                AppError::FileIO(format!(
                    "missing tabulate payload for manifest reference {}",
                    entry.id
                ))
            })?;
            let synced =
                indexed_payload_with_manifest_name(doc, &entry.id, &entry.name, "tabulate")?;
            write_zip_json_entry(&mut zip, &entry.file, &synced, opts)?;
        }
        for entry in &bundle.manifest.snapshot_files {
            let doc = snapshot_by_id.get(entry.id.as_str()).ok_or_else(|| {
                AppError::FileIO(format!(
                    "missing snapshot payload for manifest reference {}",
                    entry.id
                ))
            })?;
            let synced =
                indexed_payload_with_manifest_name(doc, &entry.id, &entry.name, "snapshot")?;
            write_zip_json_entry(&mut zip, &entry.file, &synced, opts)?;
        }
        for entry in &bundle.manifest.workflow_files {
            let workflow = workflow_by_id.get(entry.id.as_str()).ok_or_else(|| {
                AppError::FileIO(format!(
                    "missing workflow payload for manifest reference {}",
                    entry.id
                ))
            })?;
            let synced = workflow_with_manifest_fields(workflow, &entry.name, entry.revision);
            write_zip_json_entry(&mut zip, &entry.file, &synced, opts)?;
        }
        for entry in &bundle.manifest.table_transform_files {
            let definition = transform_by_id.get(entry.id.as_str()).ok_or_else(|| {
                AppError::FileIO(format!(
                    "missing table transform payload for manifest reference {}",
                    entry.id
                ))
            })?;
            write_zip_json_entry(&mut zip, &entry.file, definition, opts)?;
        }
        if !bundle.history.is_empty() {
            write_zip_json_entry(&mut zip, ".history.json", &bundle.history, opts)?;
        }
        if bundle.manifest.snapshot_files.is_empty() && !bundle.snapshots.is_empty() {
            write_zip_json_entry(&mut zip, ".snapshots.json", &bundle.snapshots, opts)?;
        }
        zip.finish().map_err(|e| AppError::FileIO(e.to_string()))?;
        Ok(())
    })();

    if let Err(error) = write_result {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(error);
    }

    if let Err(error) = run_before_destination_mutation_hook(path, &tmp_path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(error);
    }

    let mut expected_extra_entries = Vec::new();
    if !bundle.history.is_empty() {
        expected_extra_entries.push(".history.json");
    }
    if bundle.manifest.snapshot_files.is_empty() && !bundle.snapshots.is_empty() {
        expected_extra_entries.push(".snapshots.json");
    }

    if let Err(error) = validate_archive_manifest_and_entries(
        Path::new(&tmp_path),
        &bundle.manifest,
        &expected_extra_entries,
    ) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(error);
    }

    if std::path::Path::new(path).exists() {
        let _ = std::fs::remove_file(path);
    }
    std::fs::rename(&tmp_path, path)?;
    Ok(())
}

fn indexed_payload_with_manifest_name(
    value: &Value,
    id: &str,
    name: &str,
    kind: &str,
) -> Result<Value, AppError> {
    let mut object = value.as_object().cloned().ok_or_else(|| {
        AppError::FileIO(format!(
            "{kind} payload for manifest reference {id} must be a JSON object"
        ))
    })?;
    object.insert("name".to_string(), Value::String(name.to_string()));
    Ok(Value::Object(object))
}

fn workflow_with_manifest_fields(
    workflow: &workflow_domain::WorkflowDefinition,
    name: &str,
    revision: u64,
) -> workflow_domain::WorkflowDefinition {
    let mut synced = workflow.clone();
    synced.name = name.to_string();
    synced.revision = revision;
    synced
}

fn write_zip_entry<W: Write + Seek>(
    zip: &mut zip::ZipWriter<W>,
    name: &str,
    data: &[u8],
    opts: zip::write::SimpleFileOptions,
) -> Result<(), AppError> {
    zip.start_file(name, opts)
        .map_err(|e| AppError::FileIO(e.to_string()))?;
    zip.write_all(data)
        .map_err(|e| AppError::FileIO(e.to_string()))?;
    Ok(())
}

fn write_zip_json_entry<W: Write + Seek, T: Serialize>(
    zip: &mut zip::ZipWriter<W>,
    name: &str,
    value: &T,
    opts: zip::write::SimpleFileOptions,
) -> Result<(), AppError> {
    zip.start_file(name, opts)
        .map_err(|e| AppError::FileIO(e.to_string()))?;
    serde_json::to_writer(&mut *zip, value).map_err(|e| AppError::FileIO(e.to_string()))?;
    Ok(())
}

fn write_zip_json_entry_pretty<W: Write + Seek, T: Serialize>(
    zip: &mut zip::ZipWriter<W>,
    name: &str,
    value: &T,
    opts: zip::write::SimpleFileOptions,
) -> Result<(), AppError> {
    zip.start_file(name, opts)
        .map_err(|e| AppError::FileIO(e.to_string()))?;
    serde_json::to_writer_pretty(&mut *zip, value).map_err(|e| AppError::FileIO(e.to_string()))?;
    Ok(())
}

// ----------------------------------------------------------------------------
// Single-file table / graph IO (for share / re-import workflows)
// ----------------------------------------------------------------------------

/// Write a single `TableDoc` to a `.sptb` file (just JSON on disk for now).
pub fn write_table_file(doc: &TableDoc, path: &str) -> Result<(), AppError> {
    validate_table_doc(doc)?;
    let bytes = serde_json::to_vec_pretty(doc).map_err(|e| AppError::FileIO(e.to_string()))?;
    std::fs::write(path, bytes)?;
    Ok(())
}

/// Read a `.sptb` file from disk into a `TableDoc`.
pub fn read_table_file(path: &str) -> Result<TableDoc, AppError> {
    let bytes = std::fs::read(path)?;
    let doc: TableDoc = serde_json::from_slice(&bytes)
        .map_err(|e| AppError::FileIO(format!("Invalid .sptb file: {}", e)))?;
    validate_table_doc(&doc)?;
    Ok(doc)
}

/// Write a single `GraphDoc` to a `.spgh` file.
pub fn write_graph_file(doc: &GraphDoc, path: &str) -> Result<(), AppError> {
    let sanitized = without_standalone_filters(doc);
    let bytes =
        serde_json::to_vec_pretty(&sanitized).map_err(|e| AppError::FileIO(e.to_string()))?;
    std::fs::write(path, bytes)?;
    Ok(())
}

/// Read a `.spgh` file from disk into a `GraphDoc`.
pub fn read_graph_file(path: &str) -> Result<GraphDoc, AppError> {
    let bytes = std::fs::read(path)?;
    parse_graph_doc(&bytes, "").map_err(|e| AppError::FileIO(format!("Invalid .spgh file: {}", e)))
}

/// Write one validated reusable Table Transform definition to `.sptbtf` JSON.
pub fn write_table_transform_file(
    definition: &crate::services::table_transform_domain::TableTransformDefinition,
    path: &str,
) -> Result<(), AppError> {
    crate::services::table_transform_domain::validate_table_transform_definition(definition)?;
    let bytes = serde_json::to_vec_pretty(definition)
        .map_err(|error| AppError::FileIO(format!("Invalid .sptbtf file: {error}")))?;
    std::fs::write(path, bytes)?;
    Ok(())
}

/// Read and validate one reusable Table Transform definition from `.sptbtf` JSON.
pub fn read_table_transform_file(
    path: &str,
) -> Result<crate::services::table_transform_domain::TableTransformDefinition, AppError> {
    let bytes = std::fs::read(path)?;
    let definition = serde_json::from_slice(&bytes)
        .map_err(|error| AppError::FileIO(format!("Invalid .sptbtf file: {error}")))?;
    crate::services::table_transform_domain::validate_table_transform_definition(&definition)
        .map_err(|error| AppError::FileIO(format!("Invalid .sptbtf file: {error}")))?;
    Ok(definition)
}

/// Tolerant `.spgh` parser. Reads the bytes into a generic `serde_json::Value`
/// first so legacy files written before this fix — which carry a duplicate
/// top-level `id` key (one from the named struct field, one re-emitted by the
/// flattened `body`) — still load. `serde_json::Map` keeps only the last value
/// for duplicate keys, so the resulting map has a single `id` entry. We then
/// lift `id`, `name`, and `version` into the named struct fields so `body` no
/// longer carries them. Any in-body `folder` field from pre-#7 files is
/// silently discarded — the folder a graph lives in is now decided purely by
/// the archive path. `fallback_id` is used when the file omits `id` entirely.
fn parse_graph_doc(bytes: &[u8], fallback_id: &str) -> Result<GraphDoc, String> {
    let value: Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let mut map = match value {
        Value::Object(m) => m,
        _ => return Err("graph file is not a JSON object".into()),
    };
    let id = map
        .remove("id")
        .and_then(|v| v.as_str().map(String::from))
        .or_else(|| {
            map.remove("builderId")
                .and_then(|v| v.as_str().map(String::from))
        })
        .unwrap_or_else(|| fallback_id.to_string());
    let name = map
        .remove("name")
        .and_then(|v| v.as_str().map(String::from))
        .unwrap_or_default();
    let version = map
        .remove("version")
        .and_then(|v| v.as_str().map(String::from))
        .unwrap_or_else(default_doc_version);
    // Pre-#7 files may have stuffed a `folder` field inside the body —
    // strip it so it can never override the path-derived folder.
    map.remove("folder");
    Ok(GraphDoc {
        id,
        name,
        version,
        body: map,
    })
}

// ----------------------------------------------------------------------------
// Folder + name helpers
// ----------------------------------------------------------------------------

/// Characters disallowed inside a folder or file name segment. Matches the
/// strictest cross-platform filesystem rules so that extracted archives are
/// portable to any OS.
const FORBIDDEN_NAME_CHARS: &[char] = &['/', '\\', ':', '*', '?', '"', '<', '>', '|'];

const WINDOWS_RESERVED_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

fn is_windows_reserved_stem(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default();
    WINDOWS_RESERVED_NAMES.contains(&stem.to_ascii_uppercase().as_str())
}

pub(crate) fn validate_portable_basename(name: &str, subject: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err(format!("{subject} cannot be empty"));
    }
    if name.starts_with(|c: char| c.is_whitespace() || c == '.')
        || name.ends_with(|c: char| c.is_whitespace() || c == '.')
    {
        return Err(format!(
            "{subject} has leading or trailing whitespace/dot: {}",
            name
        ));
    }
    if name.chars().any(char::is_control) {
        return Err(format!("{subject} contains control character: {}", name));
    }
    if name.chars().any(|ch| FORBIDDEN_NAME_CHARS.contains(&ch)) {
        return Err(format!(
            "{subject} contains invalid filesystem characters: {}",
            name
        ));
    }
    if is_windows_reserved_stem(name) {
        return Err(format!(
            "{subject} is a reserved Windows device name: {}",
            name
        ));
    }
    Ok(())
}

pub(crate) fn normalize_unsafe_portable_basename(name: &str, fallback: &str) -> String {
    let sanitize = |source: &str| -> String {
        source
            .chars()
            .map(|ch| {
                if ch.is_control() || FORBIDDEN_NAME_CHARS.contains(&ch) {
                    '_'
                } else {
                    ch
                }
            })
            .collect::<String>()
            .trim_matches(|ch: char| ch.is_whitespace() || ch == '.')
            .to_string()
    };

    let mut candidate = sanitize(name);
    if candidate.is_empty() {
        candidate = sanitize(fallback);
    }
    if candidate.is_empty() {
        candidate = "untitled".to_string();
    }
    if is_windows_reserved_stem(&candidate) {
        candidate = format!("_{candidate}");
    }
    candidate
}

fn is_format_v4(version: &str) -> bool {
    version
        .split('.')
        .next()
        .and_then(|major| major.parse::<u32>().ok())
        == Some(4)
}

fn validate_display_basename(name: &str) -> Result<(), AppError> {
    validate_portable_basename(name, "Document name").map_err(AppError::FileIO)
}

fn allocate_archive_name(
    requested_name: &str,
    fallback_id: &str,
    extension: &str,
    root: &str,
    used_paths: &mut HashSet<String>,
) -> Result<(String, String), AppError> {
    let base = if requested_name.is_empty() {
        fallback_id.to_string()
    } else {
        requested_name.to_string()
    };
    validate_display_basename(&base)?;

    let mut suffix = 1usize;
    loop {
        let candidate = if suffix == 1 {
            base.clone()
        } else {
            format!("{}-{}", base, suffix)
        };
        let file = format!("{}/{}{}", root, candidate, extension);
        let key = file.to_ascii_lowercase();
        if !used_paths.contains(&key) {
            used_paths.insert(key);
            return Ok((candidate, file));
        }
        suffix = suffix.saturating_add(1);
    }
}

fn ensure_unique_manifest_id(
    seen: &mut HashSet<String>,
    id: &str,
    label: &str,
) -> Result<(), AppError> {
    let key = id.to_ascii_lowercase();
    if !seen.insert(key) {
        return Err(AppError::FileIO(format!(
            "Duplicate {label} stable id in manifest: {id}"
        )));
    }
    Ok(())
}

fn validate_manifest_stable_ids(manifest: &ProjectManifest) -> Result<(), AppError> {
    let mut table_ids = HashSet::new();
    for entry in &manifest.tables {
        ensure_unique_manifest_id(&mut table_ids, &entry.id, "table")?;
    }

    let mut graph_ids = HashSet::new();
    for entry in &manifest.graphs {
        ensure_unique_manifest_id(&mut graph_ids, &entry.id, "graph")?;
    }

    let mut report_ids = HashSet::new();
    for entry in &manifest.report_files {
        ensure_unique_manifest_id(&mut report_ids, &entry.id, "report")?;
    }

    let mut fit_ids = HashSet::new();
    let mut distribution_ids = HashSet::new();
    let mut analysis_ids = HashSet::new();
    let mut tabulate_ids = HashSet::new();
    let mut active_document_ids = HashSet::new();
    for entry in &manifest.fit_y_by_x_files {
        ensure_unique_manifest_id(&mut fit_ids, &entry.id, "fitYByX")?;
        ensure_unique_manifest_id(&mut active_document_ids, &entry.id, "active document")?;
    }
    for entry in &manifest.tabulate_files {
        ensure_unique_manifest_id(&mut tabulate_ids, &entry.id, "tabulate")?;
        ensure_unique_manifest_id(&mut active_document_ids, &entry.id, "active document")?;
    }
    for entry in &manifest.distributions {
        ensure_unique_manifest_id(&mut distribution_ids, &entry.id, "distribution")?;
        ensure_unique_manifest_id(&mut active_document_ids, &entry.id, "active document")?;
    }
    for entry in &manifest.analyses {
        ensure_unique_manifest_id(&mut analysis_ids, &entry.id, "analysis")?;
        ensure_unique_manifest_id(&mut active_document_ids, &entry.id, "active document")?;
    }

    let mut snapshot_ids = HashSet::new();
    for entry in &manifest.snapshot_files {
        ensure_unique_manifest_id(&mut snapshot_ids, &entry.id, "snapshot")?;
    }

    let mut workflow_ids = HashSet::new();
    for entry in &manifest.workflow_files {
        ensure_unique_manifest_id(&mut workflow_ids, &entry.id, "workflow")?;
    }
    let mut transform_ids = HashSet::new();
    for entry in &manifest.table_transform_files {
        ensure_unique_manifest_id(&mut transform_ids, &entry.id, "table transform")?;
    }

    Ok(())
}

fn validate_manifest_relationships(manifest: &ProjectManifest) -> Result<(), AppError> {
    let mut seen = HashSet::new();

    for relationship in &manifest.relationships {
        if relationship.source.kind != ProjectDocumentKind::Table {
            return Err(AppError::FileIO(format!(
                "Project dataSource relationship has invalid source kind: {:?}",
                relationship.source.kind
            )));
        }
        if !matches!(
            relationship.target.kind,
            ProjectDocumentKind::Graph
                | ProjectDocumentKind::FitYByX
                | ProjectDocumentKind::Tabulate
        ) {
            return Err(AppError::FileIO(format!(
                "Project dataSource relationship has invalid target kind: {:?}",
                relationship.target.kind
            )));
        }
        if !manifest_contains_document(manifest, &relationship.source) {
            return Err(AppError::FileIO(format!(
                "Project relationship references unknown source {:?} id: {}",
                relationship.source.kind, relationship.source.id
            )));
        }
        if !manifest_contains_document(manifest, &relationship.target) {
            return Err(AppError::FileIO(format!(
                "Project relationship references unknown target {:?} id: {}",
                relationship.target.kind, relationship.target.id
            )));
        }
        let key = (
            relationship.kind.clone(),
            relationship.source.kind.clone(),
            relationship.source.id.to_ascii_lowercase(),
            relationship.target.kind.clone(),
            relationship.target.id.to_ascii_lowercase(),
        );
        if !seen.insert(key) {
            return Err(AppError::FileIO(format!(
                "Duplicate project relationship from {} to {}",
                relationship.source.id, relationship.target.id
            )));
        }
    }
    Ok(())
}

fn manifest_contains_document(manifest: &ProjectManifest, document: &ProjectDocumentRef) -> bool {
    let contains_id = |id: &str| id.eq_ignore_ascii_case(&document.id);

    match document.kind {
        ProjectDocumentKind::Table => manifest.tables.iter().any(|entry| contains_id(&entry.id)),
        ProjectDocumentKind::TableTransform => false,
        ProjectDocumentKind::Graph => manifest.graphs.iter().any(|entry| contains_id(&entry.id)),
        ProjectDocumentKind::Analysis => {
            manifest.analyses.iter().any(|entry| contains_id(&entry.id))
        }
        ProjectDocumentKind::Distribution => manifest
            .distributions
            .iter()
            .any(|entry| contains_id(&entry.id)),
        ProjectDocumentKind::FitYByX => manifest
            .fit_y_by_x_files
            .iter()
            .any(|entry| contains_id(&entry.id)),
        ProjectDocumentKind::Tabulate => manifest
            .tabulate_files
            .iter()
            .any(|entry| contains_id(&entry.id)),
        ProjectDocumentKind::Report => manifest
            .report_files
            .iter()
            .any(|entry| contains_id(&entry.id)),
        ProjectDocumentKind::Snapshot => manifest
            .snapshot_files
            .iter()
            .any(|entry| contains_id(&entry.id)),
    }
}

fn ensure_unique_bundle_id(
    seen: &mut HashSet<String>,
    id: &str,
    label: &str,
) -> Result<(), AppError> {
    let key = id.to_ascii_lowercase();
    if !seen.insert(key) {
        return Err(AppError::FileIO(format!(
            "Duplicate {label} stable id: {id}"
        )));
    }
    Ok(())
}

fn validate_bundle_payload_stable_ids(bundle: &ProjectBundle) -> Result<(), AppError> {
    let mut table_ids = HashSet::new();
    for doc in &bundle.tables {
        ensure_unique_bundle_id(&mut table_ids, &doc.id, "table")?;
    }

    let mut graph_ids = HashSet::new();
    for doc in &bundle.graphs {
        ensure_unique_bundle_id(&mut graph_ids, &doc.id, "graph")?;
    }

    let mut fit_ids = HashSet::new();
    let mut report_ids = HashSet::new();
    let mut distribution_ids = HashSet::new();
    let mut analysis_ids = HashSet::new();
    let mut tabulate_ids = HashSet::new();
    let mut active_document_ids = HashSet::new();
    for doc in &bundle.fit_y_by_x {
        let id = value_required_id(doc, "fitYByX")?;
        ensure_unique_bundle_id(&mut fit_ids, &id, "fitYByX")?;
        ensure_unique_bundle_id(&mut active_document_ids, &id, "active document")?;
    }
    for doc in &bundle.reports {
        let id = value_required_id(doc, "report")?;
        ensure_unique_bundle_id(&mut report_ids, &id, "report")?;
    }
    for doc in &bundle.tabulates {
        let id = value_required_id(doc, "tabulate")?;
        ensure_unique_bundle_id(&mut tabulate_ids, &id, "tabulate")?;
        ensure_unique_bundle_id(&mut active_document_ids, &id, "active document")?;
    }
    for doc in &bundle.distributions {
        validate_legacy_distribution_value(doc, "bundle distribution")?;
        let id = value_required_id(doc, "distribution")?;
        ensure_unique_bundle_id(&mut distribution_ids, &id, "distribution")?;
        ensure_unique_bundle_id(&mut active_document_ids, &id, "active document")?;
    }
    for doc in &bundle.analyses {
        validate_analysis_value(doc, "bundle analysis")?;
        let id = value_required_id(doc, "analysis")?;
        ensure_unique_bundle_id(&mut analysis_ids, &id, "analysis")?;
        ensure_unique_bundle_id(&mut active_document_ids, &id, "active document")?;
    }

    let mut snapshot_ids = HashSet::new();
    for doc in &bundle.snapshots {
        let id = value_required_id(doc, "snapshot")?;
        ensure_unique_bundle_id(&mut snapshot_ids, &id, "snapshot")?;
    }

    let mut workflow_ids = HashSet::new();
    for workflow in &bundle.workflows {
        ensure_unique_bundle_id(&mut workflow_ids, &workflow.id, "workflow")?;
    }

    Ok(())
}

fn validate_bundle_before_write(bundle: &ProjectBundle) -> Result<(), AppError> {
    validate_native_graph_payloads(&bundle.manifest, &bundle.graph_builders_new)?;
    validate_bundle_payload_stable_ids(bundle)?;
    validate_workflow_collections(
        &bundle.workflows,
        &bundle.manifest.logical_folders,
        &bundle.manifest.workflow_runs,
    )?;
    for definition in &bundle.table_transforms {
        crate::services::table_transform_domain::validate_table_transform_definition(definition)?;
    }
    validate_table_transform_bindings(&bundle.manifest)?;
    validate_manifest_entry_refs(&bundle.manifest)?;
    if is_format_v4(&bundle.manifest.version) {
        let mut canonical = bundle.clone();
        if refresh_project_lineage_graph(&mut canonical)? {
            return Err(AppError::InvalidParam(
                "project lineage graph hash does not match current project documents".to_string(),
            ));
        }
    }
    Ok(())
}

fn canonicalize_dataset_filters(dataset_filters: &DatasetFilters) -> DatasetFilters {
    dataset_filters
        .iter()
        .filter(|(_, rules)| !rules.is_empty())
        .map(|(dataset_id, rules)| (dataset_id.clone(), rules.clone()))
        .collect()
}

fn validate_dataset_filters(dataset_filters: &DatasetFilters) -> Result<(), AppError> {
    for (dataset_id, rules) in dataset_filters {
        if dataset_id.is_empty() {
            return Err(AppError::FileIO(
                "Archive dataset filter dataset id is missing".to_string(),
            ));
        }
        for (index, rule) in rules.iter().enumerate() {
            validate_dataset_filter_rule_item(dataset_id, index, rule)?;
        }
    }
    Ok(())
}

pub(crate) fn validate_dataset_filter_rule_item(
    dataset_id: &str,
    index: usize,
    rule_item: &ProjectFilterRuleItem,
) -> Result<(), AppError> {
    let context = format!("Archive dataset filter {dataset_id} rule[{index}]");
    if rule_item.id.is_empty() {
        return Err(AppError::FileIO(format!("{context} id is missing")));
    }
    if let Some(height) = rule_item
        .height
        .filter(|height| !height.is_finite() || *height <= 0.0)
    {
        return Err(AppError::FileIO(format!(
            "{context} height must be a finite number greater than 0 (got {height})"
        )));
    }
    validate_dataset_filter_rule(&rule_item.rule, &context)
}

fn validate_dataset_filter_rule(rule: &ProjectFilterRule, context: &str) -> Result<(), AppError> {
    match rule {
        ProjectFilterRule::Continuous { field, min, max } => {
            validate_dataset_filter_field(field, context)?;
            if let Some(min) = min.as_ref().filter(|min| !min.is_finite()) {
                return Err(AppError::FileIO(format!(
                    "{context} min must be finite (got {min})"
                )));
            }
            if let Some(max) = max.as_ref().filter(|max| !max.is_finite()) {
                return Err(AppError::FileIO(format!(
                    "{context} max must be finite (got {max})"
                )));
            }
        }
        ProjectFilterRule::Categorical {
            field,
            selected,
            exclude: _,
        } => {
            validate_dataset_filter_field(field, context)?;
            if selected.iter().any(|value| value.is_empty()) {
                return Err(AppError::FileIO(format!(
                    "{context} selected values must be non-empty strings"
                )));
            }
        }
        ProjectFilterRule::Date { field, start, end } => {
            validate_dataset_filter_field(field, context)?;
            if start.as_deref().is_some_and(str::is_empty) {
                return Err(AppError::FileIO(format!(
                    "{context} start must be a non-empty string"
                )));
            }
            if end.as_deref().is_some_and(str::is_empty) {
                return Err(AppError::FileIO(format!(
                    "{context} end must be a non-empty string"
                )));
            }
        }
    }
    Ok(())
}

fn validate_dataset_filter_field(
    field: &ProjectFilterField,
    context: &str,
) -> Result<(), AppError> {
    if field.column_id.as_deref().is_some_and(str::is_empty) {
        return Err(AppError::FileIO(format!(
            "{context} field.columnId must be a non-empty string"
        )));
    }
    if field.name.is_empty() {
        return Err(AppError::FileIO(format!("{context} field.name is missing")));
    }
    Ok(())
}

fn validate_manifest_entry_refs(manifest: &ProjectManifest) -> Result<(), AppError> {
    let mut seen_files = HashSet::new();
    let strict_v4_name_checks = is_format_v4(&manifest.version);
    let mut native_ids = HashSet::new();
    for entry in &manifest.graph_builders_new {
        ensure_unique_manifest_id(&mut native_ids, &entry.id, "graphBuildersNew")?;
        validate_native_graph_string(&entry.id, "id", 256)?;
        validate_native_graph_string(&entry.name, "name", 255)?;
        if entry.kind != DocumentKind::GraphBuilderNew {
            return Err(AppError::FileIO(
                "graphBuildersNew entry has unexpected kind".into(),
            ));
        }
        validate_indexed_path(&entry.file, "graphs-new", ".spgn", "graphBuildersNew")?;
        validate_display_basename(&entry.name)?;
        validate_manifest_name_matches_file_basename(
            &entry.file,
            &entry.name,
            ".spgn",
            "graphBuildersNew",
        )?;
        ensure_unique_file(&mut seen_files, &entry.file)?;
    }
    validate_graph_new_folders(&manifest.graph_builders_new, &manifest.graph_new_folders)?;

    if strict_v4_name_checks {
        validate_manifest_stable_ids(manifest)?;
        validate_manifest_relationships(manifest)?;
        let known_documents = collect_known_document_refs(
            &manifest.tables,
            &manifest.graphs,
            &manifest.fit_y_by_x_files,
            &manifest.analyses,
            &manifest.distributions,
            &manifest.tabulate_files,
            &manifest.report_files,
            &manifest.snapshot_files,
            &manifest.table_transform_files,
        );
        workflow_domain::validate_lineage_graph(&manifest.lineage_graph, &known_documents)?;
        validate_workflow_manifest_refs(manifest)?;
        validate_manifest_relationship_projection(manifest)?;
        for entry in &manifest.tables {
            validate_indexed_path(&entry.file, "data", ".sptb", "table")?;
            validate_display_basename(&entry.name)?;
            validate_manifest_name_matches_file_basename(
                &entry.file,
                &entry.name,
                ".sptb",
                "table",
            )?;
            ensure_unique_file(&mut seen_files, &entry.file)?;
        }
        for entry in &manifest.graphs {
            validate_indexed_path(&entry.file, "data", ".spgh", "graph")?;
            validate_display_basename(&entry.name)?;
            validate_manifest_name_matches_file_basename(
                &entry.file,
                &entry.name,
                ".spgh",
                "graph",
            )?;
            ensure_unique_file(&mut seen_files, &entry.file)?;
        }
    }

    for entry in &manifest.report_files {
        if entry.kind != DocumentKind::Report {
            return Err(AppError::FileIO(format!(
                "report file entry has unexpected kind for {}",
                entry.file
            )));
        }
        validate_indexed_path(&entry.file, "data", ".sprp", "report")?;
        validate_display_basename(&entry.name)?;
        if strict_v4_name_checks {
            validate_manifest_name_matches_file_basename(
                &entry.file,
                &entry.name,
                ".sprp",
                "report",
            )?;
        }
        ensure_unique_file(&mut seen_files, &entry.file)?;
    }

    for entry in &manifest.fit_y_by_x_files {
        if entry.kind != DocumentKind::FitYByX {
            return Err(AppError::FileIO(format!(
                "fitYByX file entry has unexpected kind for {}",
                entry.file
            )));
        }
        validate_indexed_path(&entry.file, "data", ".spf", "fitYByX")?;
        validate_display_basename(&entry.name)?;
        if strict_v4_name_checks {
            validate_manifest_name_matches_file_basename(
                &entry.file,
                &entry.name,
                ".spf",
                "fitYByX",
            )?;
        }
        ensure_unique_file(&mut seen_files, &entry.file)?;
    }

    for entry in &manifest.distributions {
        if entry.kind != DocumentKind::Distribution {
            return Err(AppError::FileIO(format!(
                "distribution entry has unexpected kind for {}",
                entry.file
            )));
        }
        validate_indexed_path(&entry.file, "distributions", ".spdist", "distribution")?;
        validate_display_basename(&entry.name)?;
        if strict_v4_name_checks {
            validate_manifest_name_matches_file_basename(
                &entry.file,
                &entry.name,
                ".spdist",
                "distribution",
            )?;
        }
        ensure_unique_file(&mut seen_files, &entry.file)?;
    }

    for entry in &manifest.analyses {
        if entry.kind != DocumentKind::Analysis {
            return Err(AppError::FileIO(format!(
                "analysis entry has unexpected kind for {}",
                entry.file
            )));
        }
        validate_indexed_path(&entry.file, "analyses", ".span", "analysis")?;
        validate_display_basename(&entry.name)?;
        if strict_v4_name_checks {
            validate_manifest_name_matches_file_basename(
                &entry.file,
                &entry.name,
                ".span",
                "analysis",
            )?;
        }
        ensure_unique_file(&mut seen_files, &entry.file)?;
    }

    for entry in &manifest.tabulate_files {
        if entry.kind != DocumentKind::Tabulate {
            return Err(AppError::FileIO(format!(
                "tabulate file entry has unexpected kind for {}",
                entry.file
            )));
        }
        validate_indexed_path(&entry.file, "data", ".spf", "tabulate")?;
        validate_display_basename(&entry.name)?;
        if strict_v4_name_checks {
            validate_manifest_name_matches_file_basename(
                &entry.file,
                &entry.name,
                ".spf",
                "tabulate",
            )?;
        }
        ensure_unique_file(&mut seen_files, &entry.file)?;
    }

    for entry in &manifest.snapshot_files {
        let extension = if entry.file.to_ascii_lowercase().ends_with(".json") {
            ".json"
        } else {
            ".spf"
        };
        validate_indexed_path(&entry.file, "snapshots", extension, "snapshot")?;
        validate_display_basename(&entry.name)?;
        if strict_v4_name_checks {
            validate_manifest_name_matches_file_basename(
                &entry.file,
                &entry.name,
                extension,
                "snapshot",
            )?;
        }
        ensure_unique_file(&mut seen_files, &entry.file)?;
    }

    for entry in &manifest.workflow_files {
        let (root, extension) = if entry.file.to_ascii_lowercase().ends_with(".spwf") {
            ("workflow", ".spwf")
        } else {
            ("workflows", ".json")
        };
        validate_indexed_path(&entry.file, root, extension, "workflow")?;
        validate_display_basename(&entry.id)?;
        validate_manifest_id_matches_file_basename(&entry.file, &entry.id, extension, "workflow")?;
        ensure_unique_file(&mut seen_files, &entry.file)?;
    }
    for entry in &manifest.table_transform_files {
        validate_indexed_path(&entry.file, "transforms", ".sptbtf", "table transform")?;
        validate_display_basename(&entry.id)?;
        validate_manifest_id_matches_file_basename(
            &entry.file,
            &entry.id,
            ".sptbtf",
            "table transform",
        )?;
        ensure_unique_file(&mut seen_files, &entry.file)?;
    }
    validate_table_transform_bindings(manifest)?;

    Ok(())
}

fn validate_table_transform_bindings(manifest: &ProjectManifest) -> Result<(), AppError> {
    let definitions = manifest
        .table_transform_files
        .iter()
        .map(|entry| (entry.id.as_str(), entry.revision))
        .collect::<HashMap<_, _>>();
    let tables = manifest
        .tables
        .iter()
        .map(|entry| entry.id.as_str())
        .collect::<HashSet<_>>();
    let mut seen = HashSet::new();
    for binding in &manifest.table_transform_bindings {
        if !seen.insert(binding.definition_id.as_str()) {
            return Err(AppError::FileIO(format!(
                "Duplicate table transform binding: {}",
                binding.definition_id
            )));
        }
        let revision = definitions
            .get(binding.definition_id.as_str())
            .ok_or_else(|| {
                AppError::FileIO(format!(
                    "Unknown table transform binding: {}",
                    binding.definition_id
                ))
            })?;
        if *revision != binding.definition_revision {
            return Err(AppError::FileIO(format!(
                "Stale table transform binding revision: {}",
                binding.definition_id
            )));
        }
        for input in &binding.inputs {
            if !tables.contains(input.table_document_id.as_str()) {
                return Err(AppError::FileIO(format!(
                    "Unknown table transform input: {}",
                    input.table_document_id
                )));
            }
        }
    }
    Ok(())
}

fn validate_workflow_collections(
    workflows: &[workflow_domain::WorkflowDefinition],
    logical_folders: &[workflow_domain::LogicalFolder],
    workflow_runs: &[workflow_domain::WorkflowRun],
) -> Result<(), AppError> {
    workflow_domain::validate_workflow_definitions(workflows)?;
    workflow_domain::validate_logical_folders(logical_folders)?;
    workflow_domain::validate_workflow_runs(workflow_runs, workflows, logical_folders)?;
    Ok(())
}

fn validate_workflow_manifest_refs(manifest: &ProjectManifest) -> Result<(), AppError> {
    workflow_domain::validate_logical_folders(&manifest.logical_folders)?;
    let workflow_refs = manifest
        .workflow_files
        .iter()
        .map(|entry| workflow_domain::WorkflowDefinition {
            id: entry.id.clone(),
            name: entry.name.clone(),
            description: None,
            format_version: String::new(),
            revision: entry.revision,
            input_slots: vec![],
            operations: vec![],
            edges: vec![],
            output_declarations: vec![],
            layout: None,
        })
        .collect::<Vec<_>>();
    workflow_domain::validate_workflow_runs(
        &manifest.workflow_runs,
        &workflow_refs,
        &manifest.logical_folders,
    )?;
    Ok(())
}

fn ensure_unique_file(seen: &mut HashSet<String>, file: &str) -> Result<(), AppError> {
    let key = file.to_ascii_lowercase();
    if seen.contains(&key) {
        return Err(AppError::FileIO(format!(
            "Duplicate archive entry path in manifest: {}",
            file
        )));
    }
    seen.insert(key);
    Ok(())
}

fn validate_indexed_path(
    file: &str,
    root: &str,
    extension: &str,
    label: &str,
) -> Result<(), AppError> {
    if file.is_empty() || file.starts_with('/') || file.contains('\\') {
        return Err(AppError::FileIO(format!(
            "Invalid {label} archive path: {}",
            file
        )));
    }
    if file.contains("//") {
        return Err(AppError::FileIO(format!(
            "Invalid {label} archive path: {}",
            file
        )));
    }

    let prefix = format!("{root}/");
    if !file.starts_with(&prefix) {
        return Err(AppError::FileIO(format!(
            "Invalid {label} archive root: {}",
            file
        )));
    }
    let leaf = &file[prefix.len()..];
    if leaf.is_empty() || leaf.contains('/') {
        return Err(AppError::FileIO(format!(
            "Invalid {label} archive path (must be flat under {root}/): {}",
            file
        )));
    }
    if !leaf.ends_with(extension) {
        return Err(AppError::FileIO(format!(
            "Invalid {label} archive extension in {}",
            file
        )));
    }
    if leaf == "." || leaf == ".." || leaf.contains("../") || leaf.contains("./") {
        return Err(AppError::FileIO(format!(
            "Invalid {label} archive path traversal: {}",
            file
        )));
    }

    let basename = &leaf[..leaf.len() - extension.len()];
    validate_display_basename(basename)
}

fn validate_manifest_name_matches_file_basename(
    file: &str,
    manifest_name: &str,
    extension: &str,
    label: &str,
) -> Result<(), AppError> {
    let leaf = file
        .rsplit('/')
        .next()
        .ok_or_else(|| AppError::FileIO(format!("Invalid {label} archive path: {}", file)))?;
    if !leaf.ends_with(extension) || leaf.len() <= extension.len() {
        return Err(AppError::FileIO(format!(
            "Invalid {label} archive extension in {}",
            file
        )));
    }
    let basename = &leaf[..leaf.len() - extension.len()];
    if basename != manifest_name {
        return Err(AppError::FileIO(format!(
            "Mismatched {label} name and archive basename in {}: manifest={}, basename={}",
            file, manifest_name, basename
        )));
    }
    Ok(())
}

fn validate_manifest_id_matches_file_basename(
    file: &str,
    manifest_id: &str,
    extension: &str,
    label: &str,
) -> Result<(), AppError> {
    let leaf = file
        .rsplit('/')
        .next()
        .ok_or_else(|| AppError::FileIO(format!("Invalid {label} archive path: {}", file)))?;
    if !leaf.ends_with(extension) || leaf.len() <= extension.len() {
        return Err(AppError::FileIO(format!(
            "Invalid {label} archive extension in {}",
            file
        )));
    }
    let basename = &leaf[..leaf.len() - extension.len()];
    if basename != manifest_id {
        return Err(AppError::FileIO(format!(
            "Mismatched {label} id and archive basename in {}: manifest={}, basename={}",
            file, manifest_id, basename
        )));
    }
    Ok(())
}

fn value_required_id(value: &Value, kind: &str) -> Result<String, AppError> {
    value
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .ok_or_else(|| AppError::FileIO(format!("{kind} document is missing required id")))
}

fn value_name_or_fallback(value: &Value, fallback_id: &str) -> String {
    value
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| fallback_id.to_string())
}

fn value_required_name<'a>(value: &'a Value, file: &str, kind: &str) -> Result<&'a str, AppError> {
    value
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
        .ok_or_else(|| {
            AppError::FileIO(format!(
                "Indexed {kind} file {} missing required name",
                file
            ))
        })
}

pub(crate) fn validate_report_value(value: &Value, context: &str) -> Result<(), AppError> {
    let schema_version = value
        .get("schemaVersion")
        .and_then(Value::as_i64)
        .ok_or_else(|| {
            AppError::FileIO(format!(
                "{context} report is missing required schemaVersion"
            ))
        })?;
    if schema_version != 1 {
        return Err(AppError::FileIO(format!(
            "{context} report must use schemaVersion 1"
        )));
    }
    value_required_id(value, "report")?;
    value_required_name(value, context, "report")?;
    match value.get("markdown").and_then(Value::as_str) {
        Some(_) => Ok(()),
        None => Err(AppError::FileIO(format!(
            "{context} report is missing required markdown"
        ))),
    }
}

#[derive(Debug)]
struct AnalysisValidatorContract {
    analysis_kind: &'static str,
    document_schema_version: i64,
    definition_kind: &'static str,
    presentation_schema_version: i64,
    presentation_layout: &'static str,
    validate_definition: fn(&Map<String, Value>, &str) -> Result<(), AppError>,
    validate_presentation: fn(&Map<String, Value>, &str) -> Result<(), AppError>,
}

pub(crate) fn is_supported_analysis_kind(kind: &str) -> bool {
    ANALYSIS_VALIDATOR_CONTRACTS.iter().any(|contract| contract.analysis_kind == kind)
}

const ANALYSIS_VALIDATOR_CONTRACTS: &[AnalysisValidatorContract] = &[
    AnalysisValidatorContract {
        analysis_kind: "partialLeastSquares",
        document_schema_version: 1,
        definition_kind: "partialLeastSquares",
        presentation_schema_version: 1,
        presentation_layout: "partial-least-squares-v1",
        validate_definition: validate_partial_least_squares_definition,
        validate_presentation: validate_multivariate_presentation,
    },
    AnalysisValidatorContract {
        analysis_kind: "discriminant",
        document_schema_version: 1,
        definition_kind: "discriminant",
        presentation_schema_version: 1,
        presentation_layout: "discriminant-v1",
        validate_definition: validate_discriminant_definition,
        validate_presentation: validate_multivariate_presentation,
    },
    AnalysisValidatorContract {
        analysis_kind: "factorAnalysis",
        document_schema_version: 1,
        definition_kind: "factorAnalysis",
        presentation_schema_version: 1,
        presentation_layout: "factor-analysis-v1",
        validate_definition: validate_factor_analysis_definition,
        validate_presentation: validate_multivariate_presentation,
    },
    AnalysisValidatorContract {
        analysis_kind: "principalComponents",
        document_schema_version: 1,
        definition_kind: "principalComponents",
        presentation_schema_version: 1,
        presentation_layout: "principal-components-v1",
        validate_definition: validate_principal_components_definition,
        validate_presentation: validate_multivariate_presentation,
    },
    AnalysisValidatorContract {
        analysis_kind: "multivariateCorrelation",
        document_schema_version: 1,
        definition_kind: "multivariateCorrelation",
        presentation_schema_version: 1,
        presentation_layout: "multivariate-correlation-v1",
        validate_definition: validate_multivariate_correlation_definition,
        validate_presentation: validate_multivariate_presentation,
    },
    AnalysisValidatorContract {
        analysis_kind: "ocCurve",
        document_schema_version: 1,
        definition_kind: "ocCurve",
        presentation_schema_version: 1,
        presentation_layout: "oc-curve-v1",
        validate_definition: validate_oc_curve_definition,
        validate_presentation: validate_oc_curve_presentation,
    },
    AnalysisValidatorContract {
        analysis_kind: "processScreening",
        document_schema_version: 1,
        definition_kind: "processScreening",
        presentation_schema_version: 1,
        presentation_layout: "process-screening-v1",
        validate_definition: validate_process_screening_definition,
        validate_presentation: validate_process_screening_presentation,
    },
    AnalysisValidatorContract {
        analysis_kind: "pareto",
        document_schema_version: 1,
        definition_kind: "pareto",
        presentation_schema_version: 1,
        presentation_layout: "pareto-v1",
        validate_definition: validate_pareto_definition,
        validate_presentation: validate_pareto_presentation,
    },
    AnalysisValidatorContract {
        analysis_kind: "controlChart",
        document_schema_version: 1,
        definition_kind: "controlChart",
        presentation_schema_version: 1,
        presentation_layout: "control-chart-v1",
        validate_definition: validate_control_chart_definition,
        validate_presentation: validate_control_chart_presentation,
    },
    AnalysisValidatorContract {
        analysis_kind: "msa",
        document_schema_version: 1,
        definition_kind: "msa",
        presentation_schema_version: 1,
        presentation_layout: "msa-v1",
        validate_definition: validate_msa_analysis_definition,
        validate_presentation: validate_msa_analysis_presentation,
    },
    AnalysisValidatorContract {
        analysis_kind: "distribution",
        document_schema_version: 1,
        definition_kind: "distribution",
        presentation_schema_version: 1,
        presentation_layout: "distribution-v1",
        validate_definition: validate_distribution_analysis_definition,
        validate_presentation: validate_distribution_analysis_presentation,
    },
    AnalysisValidatorContract {
        analysis_kind: "fitYByX",
        document_schema_version: 1,
        definition_kind: "fitYByX",
        presentation_schema_version: 1,
        presentation_layout: "fit-y-by-x-v1",
        validate_definition: validate_fit_y_by_x_analysis_definition,
        validate_presentation: validate_fit_y_by_x_analysis_presentation,
    },
    AnalysisValidatorContract {
        analysis_kind: "fitModel",
        document_schema_version: 1,
        definition_kind: "fitModel",
        presentation_schema_version: 1,
        presentation_layout: "fit-model-v1",
        validate_definition: validate_fit_model_analysis_definition,
        validate_presentation: validate_fit_model_analysis_presentation,
    },
    AnalysisValidatorContract {
        analysis_kind: "hypothesisTest",
        document_schema_version: 1,
        definition_kind: "hypothesisTest",
        presentation_schema_version: 1,
        presentation_layout: "hypothesis-test-v1",
        validate_definition: validate_hypothesis_test_analysis_definition,
        validate_presentation: validate_hypothesis_test_analysis_presentation,
    },
];

const HYPOTHESIS_TEST_METHOD_IDS: &[&str] = &[
    "studentTwoSampleT",
    "welchTwoSampleT",
    "mannWhitneyU",
    "oneWayAnova",
    "welchAnova",
    "kruskalWallis",
    "pairedT",
    "wilcoxonSignedRank",
    "randomizedBlockAnova",
    "friedman",
];

fn validate_distribution_analysis_presentation(
    presentation: &Map<String, Value>,
    context: &str,
) -> Result<(), AppError> {
    if presentation
        .get("launcher")
        .is_some_and(|v| v.as_str() != Some("processCapability"))
    {
        return Err(AppError::FileIO(format!(
            "{context} invalid Distribution launcher"
        )));
    }
    Ok(())
}

fn validate_fit_y_by_x_analysis_definition(
    definition: &Map<String, Value>,
    context: &str,
) -> Result<(), AppError> {
    let response = definition.get("response").ok_or_else(|| {
        AppError::FileIO(format!("{context} analysis definition.response is missing"))
    })?;
    validate_field_ref_value(response, &format!("{context} analysis definition.response"))?;
    let factor = definition.get("factor").ok_or_else(|| {
        AppError::FileIO(format!("{context} analysis definition.factor is missing"))
    })?;
    validate_field_ref_value(factor, &format!("{context} analysis definition.factor"))?;

    let response_object = response.as_object().ok_or_else(|| {
        AppError::FileIO(format!(
            "{context} analysis definition.response must be an object"
        ))
    })?;
    let factor_object = factor.as_object().ok_or_else(|| {
        AppError::FileIO(format!(
            "{context} analysis definition.factor must be an object"
        ))
    })?;
    if response_object.get("type").and_then(Value::as_str) != Some("continuous") {
        return Err(AppError::FileIO(format!(
            "{context} analysis definition.response must be continuous"
        )));
    }
    let factor_type = factor_object.get("type").and_then(Value::as_str);
    if !matches!(factor_type, Some("continuous" | "nominal" | "ordinal")) {
        return Err(AppError::FileIO(format!(
            "{context} analysis definition.factor has an unsupported type"
        )));
    }
    if response_object.get("name") == factor_object.get("name") {
        return Err(AppError::FileIO(format!(
            "{context} analysis response and factor must be different fields"
        )));
    }

    let personality = definition
        .get("personality")
        .and_then(Value::as_str)
        .filter(|value| matches!(*value, "oneway" | "bivariate"))
        .ok_or_else(|| {
            AppError::FileIO(format!(
                "{context} analysis definition.personality must be oneway or bivariate"
            ))
        })?;
    let expected_personality = if factor_type == Some("continuous") {
        "bivariate"
    } else {
        "oneway"
    };
    if personality != expected_personality {
        return Err(AppError::FileIO(format!(
            "{context} analysis definition.personality does not match factor type"
        )));
    }

    definition
        .get("confidenceLevel")
        .and_then(Value::as_f64)
        .filter(|value| value.is_finite() && *value > 0.0 && *value < 1.0)
        .ok_or_else(|| {
            AppError::FileIO(format!(
                "{context} analysis definition.confidenceLevel must be a finite number between 0 and 1"
            ))
        })?;
    Ok(())
}

fn validate_fit_y_by_x_analysis_presentation(
    presentation: &Map<String, Value>,
    context: &str,
) -> Result<(), AppError> {
    let graph = presentation
        .get("graph")
        .and_then(Value::as_object)
        .ok_or_else(|| {
            AppError::FileIO(format!("{context} analysis presentation.graph is missing"))
        })?;
    validate_embedded_graph_config(graph, &format!("{context} analysis presentation.graph"))
}

fn validate_fit_model_analysis_presentation(
    _presentation: &Map<String, Value>,
    _context: &str,
) -> Result<(), AppError> {
    Ok(())
}

fn validate_fit_model_analysis_definition(
    definition: &Map<String, Value>,
    context: &str,
) -> Result<(), AppError> {
    let response = definition.get("response").ok_or_else(|| {
        AppError::FileIO(format!("{context} analysis definition.response is missing"))
    })?;
    validate_field_ref_value(response, &format!("{context} analysis definition.response"))?;
    let migration_issue = match definition.get("migrationIssue") {
        None => false,
        Some(issue) => {
            let issue = issue.as_object().ok_or_else(|| {
                AppError::FileIO(format!(
                    "{context} analysis definition.migrationIssue must be an object"
                ))
            })?;
            require_non_empty_string(
                issue.get("code"),
                &format!("{context} analysis definition.migrationIssue.code"),
            )?;
            require_non_empty_string(
                issue.get("detail"),
                &format!("{context} analysis definition.migrationIssue.detail"),
            )?;
            true
        }
    };
    let response_object = response.as_object().ok_or_else(|| {
        AppError::FileIO(format!(
            "{context} analysis definition.response must be an object"
        ))
    })?;
    if !migration_issue && response_object.get("type").and_then(Value::as_str) != Some("continuous")
    {
        return Err(AppError::FileIO(format!(
            "{context} analysis definition.response must be continuous"
        )));
    }
    let response_name = response_object
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default();

    let construct = definition
        .get("construct")
        .and_then(Value::as_object)
        .ok_or_else(|| {
            AppError::FileIO(format!(
                "{context} analysis definition.construct must be an object"
            ))
        })?;
    match construct.get("kind").and_then(Value::as_str) {
        Some("manual" | "fullFactorial" | "responseSurface") => {}
        Some("factorialToDegree")
            if construct
                .get("degree")
                .and_then(Value::as_u64)
                .is_some_and(|degree| degree >= 1) => {}
        _ => {
            return Err(AppError::FileIO(format!(
                "{context} analysis definition.construct is invalid"
            )))
        }
    }

    let centering_method = definition.get("centeringMethod").and_then(Value::as_str);
    if !matches!(centering_method, Some("none" | "mean")) {
        return Err(AppError::FileIO(format!(
            "{context} analysis definition.centeringMethod is invalid"
        )));
    }
    definition
        .get("confidenceLevel")
        .and_then(Value::as_f64)
        .filter(|value| value.is_finite() && *value > 0.0 && *value < 1.0)
        .ok_or_else(|| {
            AppError::FileIO(format!(
            "{context} analysis definition.confidenceLevel must be a finite number between 0 and 1"
        ))
        })?;

    let terms = definition
        .get("terms")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            AppError::FileIO(format!(
                "{context} analysis definition.terms must be an array"
            ))
        })?;
    if terms.is_empty() && !migration_issue {
        return Err(AppError::FileIO(format!(
            "{context} analysis definition.terms must not be empty"
        )));
    }
    let mut main_effects = HashSet::new();
    let mut required_main_effects = HashSet::new();
    let mut identities = HashSet::new();
    for (index, term) in terms.iter().enumerate() {
        let term = term.as_object().ok_or_else(|| {
            AppError::FileIO(format!(
                "{context} analysis definition.terms[{index}] must be an object"
            ))
        })?;
        let kind = term.get("kind").and_then(Value::as_str).ok_or_else(|| {
            AppError::FileIO(format!(
                "{context} analysis definition.terms[{index}].kind is invalid"
            ))
        })?;
        let columns = term
            .get("columnNames")
            .and_then(Value::as_array)
            .ok_or_else(|| {
                AppError::FileIO(format!(
                    "{context} analysis definition.terms[{index}].columnNames must be an array"
                ))
            })?;
        let columns = columns
            .iter()
            .map(Value::as_str)
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| {
                AppError::FileIO(format!(
                    "{context} analysis definition.terms[{index}].columnNames must contain strings"
                ))
            })?;
        let valid_arity = match kind {
            "main" => columns.len() == 1,
            "interaction" => {
                columns.len() >= 2 && columns.iter().collect::<HashSet<_>>().len() == columns.len()
            }
            "power" => {
                columns.len() == 1 && term.get("exponent").and_then(Value::as_u64) == Some(2)
            }
            _ => false,
        };
        if !valid_arity {
            return Err(AppError::FileIO(format!(
                "{context} analysis definition.terms[{index}] is invalid"
            )));
        }
        let mut canonical_columns = columns.clone();
        if kind == "interaction" {
            canonical_columns.sort_unstable();
        }
        let identity = format!("{kind}:{}", canonical_columns.join("\u{0}"));
        if !migration_issue && !identities.insert(identity) {
            return Err(AppError::FileIO(format!(
                "{context} analysis definition.terms contains duplicates"
            )));
        }
        for column in &columns {
            if !migration_issue && *column == response_name {
                return Err(AppError::FileIO(format!(
                    "{context} analysis definition.terms contains the response"
                )));
            }
        }
        if kind == "main" {
            main_effects.insert(columns[0]);
        }
        if kind == "interaction" || kind == "power" {
            required_main_effects.extend(columns);
        }
    }
    if !migration_issue && !required_main_effects.is_subset(&main_effects) {
        return Err(AppError::FileIO(format!(
            "{context} analysis definition.terms is missing a main effect"
        )));
    }
    Ok(())
}

fn validate_process_screening_definition(definition: &Map<String, Value>, context: &str) -> Result<(), AppError> {
    if !definition.contains_key("order") {
        return Err(AppError::FileIO(format!("{context} missing Process Screening order role")));
    }
    let typed = serde_json::from_value::<crate::models::process_screening::ProcessScreeningDefinition>(Value::Object(definition.clone()))
        .map_err(|e| AppError::FileIO(format!("{context} invalid Process Screening definition: {e}")))?;
    crate::services::process_screening_service::validate_definition(&typed)
        .map_err(|e| AppError::FileIO(format!("{context} invalid Process Screening definition: {e}")))
}

fn validate_process_screening_presentation(presentation: &Map<String, Value>, context: &str) -> Result<(), AppError> {
    if presentation.keys().any(|key| !matches!(key.as_str(), "schemaVersion" | "layout")) {
        return Err(AppError::FileIO(format!("{context} unsupported Process Screening presentation field")));
    }
    Ok(())
}

fn validate_partial_least_squares_definition(definition: &Map<String, Value>, context: &str) -> Result<(), AppError> {
    let typed = serde_json::from_value(Value::Object(definition.clone()))
        .map_err(|e| AppError::FileIO(format!("{context} invalid pls definition: {e}")))?;
    crate::services::partial_least_squares_service::validate_definition(&typed)
        .map_err(|e| AppError::FileIO(format!("{context} invalid pls definition: {e}")))
}

fn validate_discriminant_definition(definition: &Map<String, Value>, context: &str) -> Result<(), AppError> {
    let typed = serde_json::from_value(Value::Object(definition.clone()))
        .map_err(|e| AppError::FileIO(format!("{context} invalid discriminant definition: {e}")))?;
    crate::services::discriminant_service::validate_definition(&typed)
        .map_err(|e| AppError::FileIO(format!("{context} invalid discriminant definition: {e}")))
}

fn validate_factor_analysis_definition(definition: &Map<String, Value>, context: &str) -> Result<(), AppError> {
    let typed = serde_json::from_value(Value::Object(definition.clone()))
        .map_err(|e| AppError::FileIO(format!("{context} invalid factor definition: {e}")))?;
    crate::services::factor_analysis_service::validate_definition(&typed)
        .map_err(|e| AppError::FileIO(format!("{context} invalid factor definition: {e}")))
}

fn validate_principal_components_definition(definition: &Map<String, Value>, context: &str) -> Result<(), AppError> {
    let typed = serde_json::from_value(Value::Object(definition.clone()))
        .map_err(|e| AppError::FileIO(format!("{context} invalid pca definition: {e}")))?;
    crate::services::principal_components_service::validate_definition(&typed)
        .map_err(|e| AppError::FileIO(format!("{context} invalid pca definition: {e}")))
}

fn validate_multivariate_correlation_definition(definition: &Map<String, Value>, context: &str) -> Result<(), AppError> {
    let typed = serde_json::from_value(Value::Object(definition.clone()))
        .map_err(|e| AppError::FileIO(format!("{context} invalid correlation definition: {e}")))?;
    crate::services::multivariate_correlation_service::validate_definition(&typed)
        .map_err(|e| AppError::FileIO(format!("{context} invalid correlation definition: {e}")))
}

fn validate_multivariate_presentation(presentation: &Map<String, Value>, context: &str) -> Result<(), AppError> {
    if presentation.keys().any(|key| !matches!(key.as_str(), "schemaVersion" | "layout")) {
        return Err(AppError::FileIO(format!("{context} unsupported multivariate presentation field")));
    }
    Ok(())
}

fn validate_oc_curve_definition(definition: &Map<String, Value>, context: &str) -> Result<(), AppError> {
    let typed = serde_json::from_value::<crate::models::oc_curve::OcCurveDefinition>(
        Value::Object(definition.clone()),
    ).map_err(|e| AppError::FileIO(format!("{context} invalid OC definition: {e}")))?;
    crate::services::oc_curve_service::validate_definition(&typed)
        .map_err(|e| AppError::FileIO(format!("{context} invalid OC definition: {e}")))
}

fn validate_oc_curve_presentation(presentation: &Map<String, Value>, context: &str) -> Result<(), AppError> {
    if presentation.keys().any(|key| !matches!(key.as_str(), "schemaVersion" | "layout")) {
        return Err(AppError::FileIO(format!("{context} unsupported OC presentation field")));
    }
    Ok(())
}

fn validate_pareto_definition(definition: &Map<String, Value>, context: &str) -> Result<(), AppError> {
    if !definition.contains_key("frequency") {
        return Err(AppError::FileIO(format!("{context} missing Pareto frequency role")));
    }
    let typed = serde_json::from_value::<crate::models::pareto::ParetoDefinition>(Value::Object(definition.clone()))
        .map_err(|e| AppError::FileIO(format!("{context} invalid Pareto definition: {e}")))?;
    crate::services::pareto_service::validate_definition(&typed)
        .map_err(|e| AppError::FileIO(format!("{context} invalid Pareto definition: {e}")))
}

fn validate_pareto_presentation(presentation: &Map<String, Value>, context: &str) -> Result<(), AppError> {
    if presentation.keys().any(|key| !matches!(key.as_str(), "schemaVersion" | "layout")) {
        return Err(AppError::FileIO(format!("{context} unsupported Pareto presentation field")));
    }
    Ok(())
}

fn validate_control_chart_definition(definition: &Map<String, Value>, context: &str) -> Result<(), AppError> {
    let typed = serde_json::from_value::<crate::models::control_chart::ControlChartDefinition>(Value::Object(definition.clone()))
        .map_err(|e| AppError::FileIO(format!("{context} invalid control-chart definition: {e}")))?;
    crate::services::control_chart_service::validate_definition(&typed)
        .map_err(|e| AppError::FileIO(format!("{context} invalid control-chart definition: {e}")))
}

fn validate_control_chart_presentation(presentation: &Map<String, Value>, context: &str) -> Result<(), AppError> {
    if presentation.keys().any(|k| !matches!(k.as_str(), "schemaVersion" | "layout")) {
        return Err(AppError::FileIO(format!("{context} unsupported control-chart presentation field")));
    }
    Ok(())
}

fn validate_msa_analysis_definition(definition: &Map<String, Value>, context: &str) -> Result<(), AppError> {
    let typed: crate::models::msa::MsaDefinition = serde_json::from_value(Value::Object(definition.clone()))
        .map_err(|e| AppError::FileIO(format!("{context} invalid MSA definition: {e}")))?;
    crate::services::msa_service::validate_definition(&typed)
        .map_err(|e| AppError::FileIO(format!("{context} invalid MSA definition: {e}")))
}

fn validate_msa_analysis_presentation(presentation: &Map<String, Value>, context: &str) -> Result<(), AppError> {
    if presentation.keys().any(|key| !matches!(key.as_str(), "schemaVersion" | "layout" | "launcher" | "charts")) {
        return Err(AppError::FileIO(format!("{context} unsupported MSA presentation field")));
    }
    if presentation.get("launcher").is_some_and(|value| !matches!(value.as_str(), Some("msa" | "variabilityGauge"))) {
        return Err(AppError::FileIO(format!("{context} invalid MSA launcher")));
    }
    if let Some(charts) = presentation.get("charts") {
        let charts = charts.as_object().ok_or_else(|| AppError::FileIO(format!("{context} invalid MSA chart preferences")))?;
        for (key, value) in charts {
            let valid = match key.as_str() {
                "section" => value.as_str().is_some_and(|s| matches!(s, "overview" | "pattern" | "diagnostics")),
                "percentage" => value.as_str().is_some_and(|s| matches!(s, "contributionPercent" | "studyPercent")),
                "facet" | "operator" => value.as_str().is_some(),
                "linearity" => value.as_object().is_some_and(|options| options.iter().all(|(name, flag)|
                    matches!(name.as_str(), "rawObservations" | "fit" | "confidenceCurves" | "overallMeanBias" | "averageBias")
                        && flag.is_boolean()
                )),
                "comparisons" => value.as_object().is_some_and(|options| options.iter().all(|(name, flag)|
                    match name.as_str() {
                        "centerLine" | "limits" | "shading" => flag.is_boolean(),
                        "style" => flag.as_str().is_some_and(|style| matches!(style, "points" | "needles" | "connected")),
                        _ => false,
                    }
                )),
                "diagnostics" => value.as_object().is_some_and(|options| options.iter().all(|(name, flag)|
                    matches!(name.as_str(), "centerLine" | "connectPoints" | "limits" | "limitLabels" | "shading" | "separators" | "rawObservations")
                        && flag.is_boolean()
                )),
                "emp" => value.as_object().is_some_and(|options| options.iter().all(|(name, flag)|
                    matches!(name.as_str(), "aiagLabels" | "discriminationRatio") && flag.is_boolean()
                )),
                _ => false,
            };
            if !valid {
                return Err(AppError::FileIO(format!("{context} invalid MSA chart preference {key}")));
            }
        }
    }
    Ok(())
}

fn validate_hypothesis_test_analysis_definition(
    definition: &Map<String, Value>,
    context: &str,
) -> Result<(), AppError> {
    let roles = definition
        .get("roles")
        .and_then(Value::as_object)
        .ok_or_else(|| {
            AppError::FileIO(format!(
                "{context} analysis definition.roles must be an object"
            ))
        })?;
    let layout = roles.get("layout").and_then(Value::as_str).ok_or_else(|| {
        AppError::FileIO(format!(
            "{context} analysis definition.roles.layout is missing"
        ))
    })?;
    let subject = roles.get("subject");
    match layout {
        "long" => {
            let response = roles.get("response").ok_or_else(|| {
                AppError::FileIO(format!(
                    "{context} analysis definition.roles.response is missing"
                ))
            })?;
            validate_hypothesis_test_field(
                response,
                "continuous",
                &format!("{context} analysis definition.roles.response"),
            )?;
            let condition = roles.get("condition").ok_or_else(|| {
                AppError::FileIO(format!(
                    "{context} analysis definition.roles.condition is missing"
                ))
            })?;
            validate_field_ref_value(
                condition,
                &format!("{context} analysis definition.roles.condition"),
            )?;
            let condition_type = condition
                .as_object()
                .and_then(|value| value.get("type"))
                .and_then(Value::as_str);
            if !matches!(condition_type, Some("nominal" | "ordinal")) {
                return Err(AppError::FileIO(format!(
                    "{context} analysis definition.roles.condition must be nominal or ordinal"
                )));
            }
            validate_optional_field_ref(
                subject,
                &format!("{context} analysis definition.roles.subject"),
            )?;
            let response_name = response.as_object().and_then(|value| value.get("name"));
            let condition_name = condition.as_object().and_then(|value| value.get("name"));
            if response_name == condition_name {
                return Err(AppError::FileIO(format!(
                    "{context} analysis response and condition must be different fields"
                )));
            }
        }
        "wide" => {
            let measurements = roles
                .get("measurements")
                .and_then(Value::as_array)
                .ok_or_else(|| {
                    AppError::FileIO(format!(
                        "{context} analysis definition.roles.measurements must be an array"
                    ))
                })?;
            if measurements.len() < 2 {
                return Err(AppError::FileIO(format!(
                    "{context} analysis definition.roles.measurements must contain at least two fields"
                )));
            }
            let mut names = HashSet::new();
            for (index, measurement) in measurements.iter().enumerate() {
                validate_hypothesis_test_field(
                    measurement,
                    "continuous",
                    &format!("{context} analysis definition.roles.measurements[{index}]"),
                )?;
                let name = measurement
                    .as_object()
                    .and_then(|value| value.get("name"))
                    .and_then(Value::as_str)
                    .ok_or_else(|| {
                        AppError::FileIO(format!(
                        "{context} analysis definition.roles.measurements[{index}].name is missing"
                    ))
                    })?;
                if !names.insert(name) {
                    return Err(AppError::FileIO(format!(
                        "{context} analysis definition.roles.measurements must be unique"
                    )));
                }
            }
            validate_optional_field_ref(
                subject,
                &format!("{context} analysis definition.roles.subject"),
            )?;
        }
        _ => {
            return Err(AppError::FileIO(format!(
                "{context} analysis definition.roles.layout must be long or wide"
            )))
        }
    }

    let study_design = definition.get("studyDesign").and_then(Value::as_str);
    if !matches!(study_design, Some("independent" | "pairedOrBlocked")) {
        return Err(AppError::FileIO(format!(
            "{context} analysis definition.studyDesign is invalid"
        )));
    }
    let has_subject = subject.is_some_and(|value| !value.is_null());
    if study_design == Some("pairedOrBlocked") && layout == "long" && !has_subject {
        return Err(AppError::FileIO(format!(
            "{context} pairedOrBlocked long analysis requires roles.subject"
        )));
    }

    let selection_mode = definition.get("selectionMode").and_then(Value::as_str);
    if !matches!(selection_mode, Some("automatic" | "guided" | "manual")) {
        return Err(AppError::FileIO(format!(
            "{context} analysis definition.selectionMode is invalid"
        )));
    }
    let manual_selection = definition.get("manualSelection");
    if selection_mode == Some("automatic") && manual_selection.is_some_and(|value| !value.is_null())
    {
        return Err(AppError::FileIO(format!(
            "{context} automatic analysis definition.manualSelection must be null"
        )));
    }
    if selection_mode == Some("manual") && !manual_selection.is_some_and(Value::is_object) {
        return Err(AppError::FileIO(format!(
            "{context} manual analysis definition.manualSelection must be an object"
        )));
    }
    if let Some(manual) = manual_selection.filter(|value| !value.is_null()) {
        let manual = manual.as_object().ok_or_else(|| {
            AppError::FileIO(format!(
                "{context} analysis definition.manualSelection must be an object or null"
            ))
        })?;
        validate_hypothesis_test_method_id(
            manual.get("methodId"),
            &format!("{context} analysis definition.manualSelection.methodId"),
        )?;
        if !matches!(
            manual.get("reason"),
            None | Some(Value::Null) | Some(Value::String(_))
        ) {
            return Err(AppError::FileIO(format!(
                "{context} analysis definition.manualSelection.reason must be a string or null"
            )));
        }
    }

    if !matches!(
        definition.get("alternative").and_then(Value::as_str),
        Some("twoSided" | "less" | "greater")
    ) {
        return Err(AppError::FileIO(format!(
            "{context} analysis definition.alternative is invalid"
        )));
    }
    validate_open_probability(
        definition.get("alpha"),
        &format!("{context} analysis definition.alpha"),
    )?;
    validate_open_probability(
        definition.get("confidenceLevel"),
        &format!("{context} analysis definition.confidenceLevel"),
    )?;

    let level_order = definition
        .get("levelOrder")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            AppError::FileIO(format!(
                "{context} analysis definition.levelOrder must be an array"
            ))
        })?;
    let mut levels = HashSet::new();
    for level in level_order {
        let level = level
            .as_str()
            .filter(|value| !value.is_empty())
            .ok_or_else(|| {
                AppError::FileIO(format!(
                    "{context} analysis definition.levelOrder must contain non-empty strings"
                ))
            })?;
        if !levels.insert(level) {
            return Err(AppError::FileIO(format!(
                "{context} analysis definition.levelOrder must be unique"
            )));
        }
    }
    if !matches!(
        definition.get("referenceLevel"),
        Some(Value::Null) | Some(Value::String(_))
    ) {
        return Err(AppError::FileIO(format!(
            "{context} analysis definition.referenceLevel must be a string or null"
        )));
    }
    if !matches!(
        definition.get("postHoc").and_then(Value::as_str),
        Some("automatic" | "off")
    ) {
        return Err(AppError::FileIO(format!(
            "{context} analysis definition.postHoc is invalid"
        )));
    }
    if definition.get("selectorVersion").and_then(Value::as_str) != Some("1") {
        return Err(AppError::FileIO(format!(
            "{context} analysis definition.selectorVersion must be 1"
        )));
    }
    Ok(())
}

fn validate_hypothesis_test_field(
    value: &Value,
    expected_type: &str,
    context: &str,
) -> Result<(), AppError> {
    validate_field_ref_value(value, context)?;
    if value
        .as_object()
        .and_then(|field| field.get("type"))
        .and_then(Value::as_str)
        != Some(expected_type)
    {
        return Err(AppError::FileIO(format!(
            "{context} must be {expected_type}"
        )));
    }
    Ok(())
}

fn validate_hypothesis_test_method_id(
    value: Option<&Value>,
    context: &str,
) -> Result<(), AppError> {
    let method_id = value
        .and_then(Value::as_str)
        .ok_or_else(|| AppError::FileIO(format!("{context} is missing")))?;
    if !HYPOTHESIS_TEST_METHOD_IDS.contains(&method_id) {
        return Err(AppError::FileIO(format!("{context} is invalid")));
    }
    Ok(())
}

fn validate_open_probability(value: Option<&Value>, context: &str) -> Result<(), AppError> {
    value
        .and_then(Value::as_f64)
        .filter(|value| value.is_finite() && *value > 0.0 && *value < 1.0)
        .ok_or_else(|| {
            AppError::FileIO(format!("{context} must be a finite number between 0 and 1"))
        })?;
    Ok(())
}

fn validate_hypothesis_test_analysis_presentation(
    presentation: &Map<String, Value>,
    context: &str,
) -> Result<(), AppError> {
    if !matches!(
        presentation.get("activeResultTab").and_then(Value::as_str),
        Some("results" | "diagnostics" | "audit")
    ) {
        return Err(AppError::FileIO(format!(
            "{context} analysis presentation.activeResultTab is invalid"
        )));
    }
    let collapsed = presentation
        .get("collapsedSections")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            AppError::FileIO(format!(
                "{context} analysis presentation.collapsedSections must be an array"
            ))
        })?;
    let mut sections = HashSet::new();
    for section in collapsed {
        let section = section.as_str().ok_or_else(|| {
            AppError::FileIO(format!(
                "{context} analysis presentation.collapsedSections is invalid"
            ))
        })?;
        if !matches!(
            section,
            "methodEvidence" | "sensitivity" | "postHoc" | "exclusions" | "audit"
        ) || !sections.insert(section)
        {
            return Err(AppError::FileIO(format!(
                "{context} analysis presentation.collapsedSections is invalid"
            )));
        }
    }
    let graphs = presentation
        .get("graphs")
        .and_then(Value::as_object)
        .ok_or_else(|| {
            AppError::FileIO(format!(
                "{context} analysis presentation.graphs must be an object"
            ))
        })?;
    for key in ["showRawData", "showIntervals", "showDiagnostics"] {
        if graphs.get(key).and_then(Value::as_bool).is_none() {
            return Err(AppError::FileIO(format!(
                "{context} analysis presentation.graphs.{key} must be boolean"
            )));
        }
    }
    if let Some(sort) = presentation
        .get("tableSort")
        .filter(|value| !value.is_null())
    {
        let sort = sort.as_object().ok_or_else(|| {
            AppError::FileIO(format!(
                "{context} analysis presentation.tableSort must be an object or null"
            ))
        })?;
        require_non_empty_string(
            sort.get("key"),
            &format!("{context} analysis presentation.tableSort.key"),
        )?;
        if !matches!(
            sort.get("direction").and_then(Value::as_str),
            Some("ascending" | "descending")
        ) {
            return Err(AppError::FileIO(format!(
                "{context} analysis presentation.tableSort.direction is invalid"
            )));
        }
    }
    Ok(())
}

fn validate_distribution_analysis_definition(
    definition: &Map<String, Value>,
    context: &str,
) -> Result<(), AppError> {
    validate_field_ref_array(
        definition.get("responses"),
        &format!("{context} analysis definition.responses"),
    )?;
    validate_optional_field_ref(
        definition.get("weight"),
        &format!("{context} analysis definition.weight"),
    )?;
    validate_optional_field_ref(
        definition.get("frequency"),
        &format!("{context} analysis definition.frequency"),
    )?;
    validate_field_ref_array(
        definition.get("by"),
        &format!("{context} analysis definition.by"),
    )?;
    validate_optional_field_ref(
        definition.get("nestedSubgroup"),
        &format!("{context} analysis definition.nestedSubgroup"),
    )?;

    let analysis = definition
        .get("analysis")
        .and_then(Value::as_object)
        .ok_or_else(|| {
            AppError::FileIO(format!("{context} analysis definition.analysis is missing"))
        })?;
    validate_distribution_analysis_config(
        analysis,
        &format!("{context} analysis definition.analysis"),
    )?;

    let graphs = definition
        .get("graphs")
        .and_then(Value::as_object)
        .ok_or_else(|| {
            AppError::FileIO(format!("{context} analysis definition.graphs is missing"))
        })?;
    for key in ["overview", "boxPlot", "ecdf", "normalQuantile"] {
        let graph = graphs.get(key).and_then(Value::as_object).ok_or_else(|| {
            AppError::FileIO(format!(
                "{context} analysis definition.graphs.{key} is missing"
            ))
        })?;
        validate_embedded_graph_config(
            graph,
            &format!("{context} analysis definition.graphs.{key}"),
        )?;
    }

    Ok(())
}

pub(crate) fn validate_analysis_value(value: &Value, context: &str) -> Result<(), AppError> {
    let object = value
        .as_object()
        .ok_or_else(|| AppError::FileIO(format!("{context} analysis is not a JSON object")))?;
    if object.get("documentType").and_then(Value::as_str) != Some("analysis") {
        return Err(AppError::FileIO(format!(
            "{context} analysis must use documentType analysis"
        )));
    }
    let analysis_kind = object
        .get("analysisKind")
        .and_then(Value::as_str)
        .ok_or_else(|| AppError::FileIO(format!("{context} analysis is missing analysisKind")))?;
    let definition = object
        .get("definition")
        .and_then(Value::as_object)
        .ok_or_else(|| {
            AppError::FileIO(format!("{context} analysis is missing required definition"))
        })?;
    let definition_kind = definition
        .get("kind")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            AppError::FileIO(format!("{context} analysis definition is missing kind"))
        })?;
    let contract = ANALYSIS_VALIDATOR_CONTRACTS
        .iter()
        .find(|contract| {
            contract.analysis_kind == analysis_kind && contract.definition_kind == definition_kind
        })
        .ok_or_else(|| {
            AppError::FileIO(format!(
                "{context} analysis uses unsupported analysisKind/definition kind {analysis_kind}/{definition_kind}"
            ))
        })?;
    if object.get("schemaVersion").and_then(Value::as_i64) != Some(contract.document_schema_version)
    {
        return Err(AppError::FileIO(format!(
            "{context} analysis is missing required schemaVersion"
        )));
    }
    if object
        .get("configRevision")
        .and_then(Value::as_u64)
        .is_none()
    {
        return Err(AppError::FileIO(format!(
            "{context} analysis is missing required configRevision"
        )));
    }
    value_required_id(value, "analysis")?;
    value_required_name(value, context, "analysis")?;

    for forbidden_key in ["markdown", "reportBlocks", "graphFrames", "result"] {
        if object.contains_key(forbidden_key) {
            return Err(AppError::FileIO(format!(
                "{context} analysis must not persist runtime key {forbidden_key}"
            )));
        }
    }

    let source = object
        .get("source")
        .and_then(Value::as_object)
        .ok_or_else(|| {
            AppError::FileIO(format!("{context} analysis is missing required source"))
        })?;
    require_non_empty_string(
        source.get("datasetId"),
        &format!("{context} analysis source.datasetId"),
    )?;

    (contract.validate_definition)(definition, context)?;

    let presentation = object
        .get("presentation")
        .and_then(Value::as_object)
        .ok_or_else(|| {
            AppError::FileIO(format!(
                "{context} analysis is missing required presentation"
            ))
        })?;
    if presentation.get("schemaVersion").and_then(Value::as_i64)
        != Some(contract.presentation_schema_version)
    {
        return Err(AppError::FileIO(format!(
            "{context} analysis presentation must use schemaVersion 1"
        )));
    }
    if presentation.get("layout").and_then(Value::as_str) != Some(contract.presentation_layout) {
        return Err(AppError::FileIO(format!(
            "{context} analysis presentation must use layout {}",
            contract.presentation_layout
        )));
    }
    (contract.validate_presentation)(presentation, context)?;
    require_non_empty_string(
        object.get("createdAt"),
        &format!("{context} analysis createdAt"),
    )?;
    require_non_empty_string(
        object.get("updatedAt"),
        &format!("{context} analysis updatedAt"),
    )?;
    Ok(())
}

fn validate_field_ref_array(value: Option<&Value>, context: &str) -> Result<(), AppError> {
    let items = value
        .and_then(Value::as_array)
        .ok_or_else(|| AppError::FileIO(format!("{context} must be an array")))?;
    for item in items {
        validate_field_ref_value(item, context)?;
    }
    Ok(())
}

fn validate_optional_field_ref(value: Option<&Value>, context: &str) -> Result<(), AppError> {
    match value {
        None | Some(Value::Null) => Ok(()),
        Some(item) => validate_field_ref_value(item, context),
    }
}

fn validate_field_ref_value(value: &Value, context: &str) -> Result<(), AppError> {
    let object = value
        .as_object()
        .ok_or_else(|| AppError::FileIO(format!("{context} must contain objects")))?;
    require_non_empty_string(object.get("name"), &format!("{context}.name"))?;
    let field_type = require_non_empty_string(object.get("type"), &format!("{context}.type"))?;
    if !matches!(
        field_type,
        "continuous" | "nominal" | "ordinal" | "datetime" | "id"
    ) {
        return Err(AppError::FileIO(format!(
            "{context}.type must be a supported field type"
        )));
    }
    Ok(())
}

fn validate_distribution_analysis_config(
    analysis: &serde_json::Map<String, Value>,
    context: &str,
) -> Result<(), AppError> {
    let confidence_level = analysis
        .get("confidenceLevel")
        .and_then(Value::as_f64)
        .filter(|value| value.is_finite() && *value > 0.0 && *value < 1.0)
        .ok_or_else(|| {
            AppError::FileIO(format!(
                "{context}.confidenceLevel must be a finite number between 0 and 1"
            ))
        })?;
    let _ = confidence_level;

    let spec_limits = analysis
        .get("specLimits")
        .and_then(Value::as_object)
        .ok_or_else(|| AppError::FileIO(format!("{context}.specLimits is missing")))?;
    for (field_name, limits) in spec_limits {
        validate_spec_limit_override(limits, &format!("{context}.specLimits.{field_name}"))?;
    }

    let fit_distributions = analysis
        .get("fitDistributions")
        .and_then(Value::as_array)
        .ok_or_else(|| AppError::FileIO(format!("{context}.fitDistributions is missing")))?;
    for fit in fit_distributions {
        let fit_id = fit.as_str().ok_or_else(|| {
            AppError::FileIO(format!(
                "{context}.fitDistributions must contain known distribution ids"
            ))
        })?;
        if !matches!(
            fit_id,
            "normal" | "cauchy" | "lognormal" | "exponential" | "gamma" | "weibull"
        ) {
            return Err(AppError::FileIO(format!(
                "{context}.fitDistributions contains unsupported distribution id {fit_id}"
            )));
        }
    }

    if let Some(fit_all) = analysis.get("fitAll") {
        if fit_all.as_bool().is_none() {
            return Err(AppError::FileIO(format!(
                "{context}.fitAll must be a boolean"
            )));
        }
    }

    Ok(())
}

fn validate_legacy_distribution_value(value: &Value, context: &str) -> Result<(), AppError> {
    let distribution = value.as_object().ok_or_else(|| {
        AppError::FileIO(format!(
            "{context} legacy Distribution is not a JSON object"
        ))
    })?;
    let analysis = distribution
        .get("analysis")
        .and_then(Value::as_object)
        .ok_or_else(|| {
            AppError::FileIO(format!("{context} legacy Distribution analysis is missing"))
        })?;
    validate_distribution_analysis_config(
        analysis,
        &format!("{context} legacy Distribution analysis"),
    )
}

fn validate_spec_limit_override(value: &Value, context: &str) -> Result<(), AppError> {
    let object = value
        .as_object()
        .ok_or_else(|| AppError::FileIO(format!("{context} must be an object")))?;
    for key in ["lsl", "target", "usl"] {
        validate_nullable_finite_number(object.get(key), &format!("{context}.{key}"))?;
    }
    Ok(())
}

fn validate_nullable_finite_number(value: Option<&Value>, context: &str) -> Result<(), AppError> {
    match value {
        Some(Value::Null) => Ok(()),
        Some(number) if number.as_f64().is_some_and(|raw| raw.is_finite()) => Ok(()),
        Some(_) => Err(AppError::FileIO(format!(
            "{context} must be null or a finite number"
        ))),
        None => Err(AppError::FileIO(format!("{context} is missing"))),
    }
}

fn validate_embedded_graph_config(
    graph: &serde_json::Map<String, Value>,
    context: &str,
) -> Result<(), AppError> {
    let mode = require_non_empty_string(graph.get("mode"), &format!("{context}.mode"))?;
    if !matches!(mode, "2d" | "3d" | "multivariate") {
        return Err(AppError::FileIO(format!(
            "{context}.mode must be one of 2d, 3d, or multivariate"
        )));
    }
    let mode_states = graph
        .get("modeStates")
        .and_then(Value::as_object)
        .ok_or_else(|| AppError::FileIO(format!("{context}.modeStates is missing")))?;
    validate_graph_2d_state(
        mode_states.get("twoD"),
        &format!("{context}.modeStates.twoD"),
    )?;
    validate_graph_3d_state(
        mode_states.get("threeD"),
        &format!("{context}.modeStates.threeD"),
    )?;
    validate_multivariate_graph_state(
        mode_states.get("multivariate"),
        &format!("{context}.modeStates.multivariate"),
    )?;
    Ok(())
}

fn validate_graph_2d_state(value: Option<&Value>, context: &str) -> Result<(), AppError> {
    let object = value
        .and_then(Value::as_object)
        .ok_or_else(|| AppError::FileIO(format!("{context} is missing")))?;
    validate_field_ref_record(object.get("encoding"), &format!("{context}.encoding"))?;
    validate_field_ref_array(object.get("multiX"), &format!("{context}.multiX"))?;
    validate_field_ref_array(object.get("multiY"), &format!("{context}.multiY"))?;
    validate_graph_elements(object.get("elements"), &format!("{context}.elements"))?;
    require_finite_number(
        object.get("smootherLambda"),
        &format!("{context}.smootherLambda"),
    )?;
    Ok(())
}

fn validate_graph_3d_state(value: Option<&Value>, context: &str) -> Result<(), AppError> {
    let object = value
        .and_then(Value::as_object)
        .ok_or_else(|| AppError::FileIO(format!("{context} is missing")))?;
    validate_field_ref_record(object.get("encoding"), &format!("{context}.encoding"))?;
    validate_graph_elements(object.get("elements"), &format!("{context}.elements"))?;
    require_finite_number(
        object.get("smootherLambda"),
        &format!("{context}.smootherLambda"),
    )?;
    Ok(())
}

fn validate_multivariate_graph_state(value: Option<&Value>, context: &str) -> Result<(), AppError> {
    let object = value
        .and_then(Value::as_object)
        .ok_or_else(|| AppError::FileIO(format!("{context} is missing")))?;
    validate_field_ref_array(object.get("columns"), &format!("{context}.columns"))?;
    if object.get("chartType").and_then(Value::as_str) != Some("correlationMatrix") {
        return Err(AppError::FileIO(format!(
            "{context}.chartType must be correlationMatrix"
        )));
    }
    let correlation_method = require_non_empty_string(
        object.get("correlationMethod"),
        &format!("{context}.correlationMethod"),
    )?;
    if !matches!(correlation_method, "pearson" | "spearman" | "kendall") {
        return Err(AppError::FileIO(format!(
            "{context}.correlationMethod must be a supported correlation method"
        )));
    }
    Ok(())
}

fn validate_field_ref_record(value: Option<&Value>, context: &str) -> Result<(), AppError> {
    let object = value
        .and_then(Value::as_object)
        .ok_or_else(|| AppError::FileIO(format!("{context} must be an object")))?;
    for (slot, field) in object {
        validate_field_ref_value(field, &format!("{context}.{slot}"))?;
    }
    Ok(())
}

fn validate_graph_elements(value: Option<&Value>, context: &str) -> Result<(), AppError> {
    let elements = value
        .and_then(Value::as_array)
        .ok_or_else(|| AppError::FileIO(format!("{context} must be an array")))?;
    for (index, element) in elements.iter().enumerate() {
        let object = element
            .as_object()
            .ok_or_else(|| AppError::FileIO(format!("{context}[{index}] must be an object")))?;
        require_non_empty_string(object.get("kind"), &format!("{context}[{index}].kind"))?;
        if let Some(enabled) = object.get("enabled") {
            if enabled.as_bool().is_none() {
                return Err(AppError::FileIO(format!(
                    "{context}[{index}].enabled must be a boolean"
                )));
            }
        }
        if let Some(options) = object.get("options") {
            if options.as_object().is_none() {
                return Err(AppError::FileIO(format!(
                    "{context}[{index}].options must be an object"
                )));
            }
        }
    }
    Ok(())
}

fn require_finite_number(value: Option<&Value>, context: &str) -> Result<f64, AppError> {
    value
        .and_then(Value::as_f64)
        .filter(|number| number.is_finite())
        .ok_or_else(|| AppError::FileIO(format!("{context} must be a finite number")))
}

fn require_non_empty_string<'a>(
    value: Option<&'a Value>,
    context: &str,
) -> Result<&'a str, AppError> {
    value
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
        .ok_or_else(|| AppError::FileIO(format!("{context} is missing")))
}

fn validate_manifest_relationship_projection(manifest: &ProjectManifest) -> Result<(), AppError> {
    let expected_relationships = build_data_source_relationships(&manifest.lineage_graph)?;
    if manifest.relationships != expected_relationships {
        return Err(AppError::FileIO(
            "Project relationships differ from lineage graph projection".to_string(),
        ));
    }
    Ok(())
}

fn set_value_name(value: &mut Value, name: &str, kind: &str) -> Result<(), AppError> {
    let Some(map) = value.as_object_mut() else {
        return Err(AppError::FileIO(format!(
            "{kind} document body is not a JSON object"
        )));
    };
    map.insert("name".to_string(), Value::String(name.to_string()));
    Ok(())
}

/// Sanitize a user-visible name for use as an archive filename component.
/// Replaces forbidden chars with `_`, trims leading/trailing whitespace and
/// dots, and falls back to `fallback` (typically the entry id) if the result
/// is empty.
pub fn sanitize_name(name: &str, fallback: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if FORBIDDEN_NAME_CHARS.contains(&c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches(|c: char| c.is_whitespace() || c == '.');
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.to_string()
    }
}

/// Normalize a folder path. Returns `None` for root (empty / `None` / `"/"`).
/// Splits on `/` and `\`, sanitizes each segment, and rejoins with `/`.
pub fn normalize_folder(folder: Option<&str>) -> Option<String> {
    let raw = folder?.trim();
    if raw.is_empty() {
        return None;
    }
    let segs: Vec<String> = raw
        .split(|c| c == '/' || c == '\\')
        .filter(|s| !s.is_empty())
        .map(|s| sanitize_name(s, "_"))
        .collect();
    if segs.is_empty() {
        None
    } else {
        Some(segs.join("/"))
    }
}

/// Normalize a list of folder paths and add implicit ancestors so the writer
/// can emit a complete directory tree on extraction.
fn normalize_folder_list(folders: Vec<String>) -> Vec<String> {
    let mut out: HashSet<String> = HashSet::new();
    for f in folders {
        if let Some(norm) = normalize_folder(Some(&f)) {
            for anc in folder_ancestors(&norm) {
                out.insert(anc);
            }
        }
    }
    let mut sorted: Vec<String> = out.into_iter().collect();
    sorted.sort();
    sorted
}

/// Parent folder of an archive entry path, or `None` if at root.
pub fn parent_folder(file: &str) -> Option<String> {
    let idx = file.rfind('/')?;
    Some(file[..idx].to_string())
}

/// All ancestor folder paths of `folder`, including `folder` itself, in
/// shallow-to-deep order (e.g. `["a", "a/b", "a/b/c"]`). Returns empty vec
/// when the input is empty.
fn folder_ancestors(folder: &str) -> Vec<String> {
    let parts: Vec<&str> = folder.split('/').filter(|s| !s.is_empty()).collect();
    let mut out = Vec::with_capacity(parts.len());
    for i in 1..=parts.len() {
        out.push(parts[..i].join("/"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::calculated_column::{
        definition_fingerprint, expression_dependency_ids, remap_definition,
        validate_definition_graph, ArchivedCalculatedColumn, CalculatedBinaryOperatorV1,
        CalculatedColumnDefinitionV1, CalculatedExpressionV1, CalculatedFunctionV1,
        CalculatedNumber, CalculatedOutputTypeV1,
    };
    use crate::services::streaming_table_reader::{
        stream_table_rows, StreamedTableHeader, TableBatchSink,
    };
    use crate::services::workflow_domain;
    use std::io::{Read, Write};

    #[allow(clippy::too_many_arguments)]
    fn build_bundle(
        name: String,
        version: String,
        created_at: String,
        tables: Vec<TableDoc>,
        graphs: Vec<GraphDoc>,
        fit_y_by_x: Vec<Value>,
        reports: Vec<Value>,
        tabulates: Vec<Value>,
        folders: Vec<String>,
        table_folders: &HashMap<String, String>,
        graph_folders: &HashMap<String, String>,
        fit_y_by_x_folders: &HashMap<String, String>,
        report_folders: &HashMap<String, String>,
        tabulate_folders: &HashMap<String, String>,
        history: Vec<Value>,
        snapshots: Vec<Value>,
    ) -> Result<ProjectBundle, AppError> {
        super::build_bundle(
            name,
            version,
            created_at,
            tables,
            graphs,
            fit_y_by_x,
            reports,
            Vec::new(),
            Vec::new(),
            tabulates,
            folders,
            table_folders,
            graph_folders,
            fit_y_by_x_folders,
            report_folders,
            &HashMap::new(),
            &HashMap::new(),
            tabulate_folders,
            history,
            snapshots,
        )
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

    fn canonical_table_doc() -> TableDoc {
        TableDoc {
            id: "table-1".into(),
            name: "Data".into(),
            source_type: "manual".into(),
            version: "3".into(),
            columns: vec![TableColumn {
                column_id: Some(uuid::Uuid::new_v4().to_string()),
                name: "x".into(),
                col_type: "DOUBLE".into(),
                width: None,
                format: None,
                extras: None,
                calculated: None,
            }],
            rows: vec![
                vec![serde_json::json!(1), serde_json::json!(1.5)],
                vec![serde_json::json!(2), serde_json::json!(2.5)],
            ],
        }
    }

    fn write_v4_project_with_table(doc: TableDoc) -> tempfile::TempPath {
        let bundle = build_bundle(
            "Project".into(),
            "4.0.0".into(),
            "now".into(),
            vec![doc],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        )
        .unwrap();
        let path = tempfile::NamedTempFile::new().unwrap().into_temp_path();
        write_project_archive(&bundle, path.to_str().unwrap()).unwrap();
        path
    }

    fn write_v4_project_with_raw_table(raw_table: Vec<u8>) -> tempfile::TempPath {
        let canonical_path = write_v4_project_with_table(canonical_table_doc());
        let source_file = std::fs::File::open(&canonical_path).unwrap();
        let mut source = zip::ZipArchive::new(source_file).unwrap();
        let target_path = tempfile::NamedTempFile::new().unwrap().into_temp_path();
        let target_file = std::fs::File::create(&target_path).unwrap();
        let mut target = zip::ZipWriter::new(target_file);

        for index in 0..source.len() {
            let entry = source.by_index(index).unwrap();
            if entry.name().ends_with(".sptb") {
                let name = entry.name().to_string();
                let options = zip::write::SimpleFileOptions::default()
                    .compression_method(entry.compression());
                drop(entry);
                target.start_file(name, options).unwrap();
                target.write_all(&raw_table).unwrap();
            } else {
                target.raw_copy_file(entry).unwrap();
            }
        }
        target.finish().unwrap();
        target_path
    }

    fn rows_first_table_json() -> Vec<u8> {
        let doc = canonical_table_doc();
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
    }

    #[derive(Default)]
    struct RecordingProjectTableSink {
        streamed_ids: Vec<String>,
        buffered_ids: Vec<String>,
    }

    #[derive(Default)]
    struct DiscardingTableBatchSink;

    impl TableBatchSink for DiscardingTableBatchSink {
        fn begin_table(&mut self, _header: &StreamedTableHeader) -> Result<(), AppError> {
            Ok(())
        }

        fn append_rows(&mut self, _rows: &[Vec<Value>]) -> Result<(), AppError> {
            Ok(())
        }

        fn finish_table(&mut self, _row_count: usize) -> Result<(), AppError> {
            Ok(())
        }
    }

    impl ProjectArchiveTableSink for RecordingProjectTableSink {
        fn restore_streamed(
            &mut self,
            entry: &TableEntryRef,
            _header: &StreamedTableHeader,
            archive_header: &StreamedTableHeader,
            reader: &mut dyn Read,
        ) -> Result<(), AppError> {
            self.streamed_ids.push(entry.id.clone());
            stream_table_rows(reader, archive_header, &mut DiscardingTableBatchSink)?;
            Ok(())
        }

        fn restore_buffered(
            &mut self,
            entry: &TableEntryRef,
            _doc: &TableDoc,
        ) -> Result<(), AppError> {
            self.buffered_ids.push(entry.id.clone());
            Ok(())
        }
    }

    #[test]
    fn open_archive_plan_streams_canonical_table_entries_from_file() {
        let path = write_v4_project_with_table(canonical_table_doc());
        let mut archive = OpenProjectArchive::open(path.to_str().unwrap()).unwrap();
        let mut sink = RecordingProjectTableSink::default();

        archive.restore_tables(&mut sink).unwrap();

        assert_eq!(sink.streamed_ids, vec!["table-1"]);
        assert!(sink.buffered_ids.is_empty());
        assert!(archive.bundle.tables[0].rows.is_empty());
    }

    #[test]
    fn open_archive_plan_buffers_rows_before_header_fields() {
        let path = write_v4_project_with_raw_table(rows_first_table_json());
        let mut archive = OpenProjectArchive::open(path.to_str().unwrap()).unwrap();
        let mut sink = RecordingProjectTableSink::default();

        archive.restore_tables(&mut sink).unwrap();

        assert_eq!(sink.buffered_ids, vec!["table-1"]);
        assert!(sink.streamed_ids.is_empty());
    }

    #[test]
    fn existing_read_project_file_still_materializes_table_rows() {
        let path = write_v4_project_with_table(canonical_table_doc());
        let bundle = read_project_file(path.to_str().unwrap()).unwrap();
        assert_eq!(bundle.tables[0].rows.len(), 2);
    }

    fn native_graph_document() -> Value {
        serde_json::json!({
            "version": 1, "id": "native-1", "name": "Native Graph",
            "datasetId": "missing-dataset", "xColumnId": "missing-x", "yColumnId": "missing-y",
            "showMean": true, "xMode": "numeric", "rawMode": "line", "camera": null
        })
    }

    fn native_graph_document_v2() -> Value {
        serde_json::json!({
            "version": 2, "id": "native-1", "name": "Native Graph",
            "datasetId": "missing-dataset", "xColumnId": "missing-x", "yColumnId": "missing-y",
            "overlayColumnId": "group-column",
            "hiddenOverlayGroupIds": ["sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"],
            "showMean": true, "xMode": "numeric", "rawMode": "line", "camera": null
        })
    }

    fn native_graph_bundle() -> ProjectBundle {
        let mut bundle = build_bundle(
            "Native Project".into(),
            "4.0.0".into(),
            "now".into(),
            vec![],
            vec![graph_doc("legacy-1", "Native Graph")],
            vec![],
            vec![],
            vec![],
            vec!["Graphs".into()],
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        )
        .unwrap();
        set_graph_builders_new(
            &mut bundle,
            vec![native_graph_document()],
            HashMap::from([("native-1".into(), "Graphs".into())]),
        )
        .unwrap();
        bundle
    }

    fn malformed_delta_history_archive(
        change_set: Value,
        snapshot_descriptors: Vec<Value>,
    ) -> Vec<u8> {
        let bundle = build_bundle(
            "History Project".into(),
            "4.0.0".into(),
            "2026-09-20T00:00:00Z".into(),
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        )
        .unwrap();
        let mut manifest = serde_json::to_value(&bundle.manifest).unwrap();
        manifest["deltaHistory"] = serde_json::json!({
            "changeSetsFile": "history/change_sets.json",
            "snapshots": snapshot_descriptors
        });
        let snapshot_files = manifest["deltaHistory"]["snapshots"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|snapshot| snapshot["file"].as_str().map(str::to_owned))
            .collect::<Vec<_>>();
        let mut bytes = Vec::new();
        {
            let mut zip = zip::ZipWriter::new(Cursor::new(&mut bytes));
            let opts = zip::write::SimpleFileOptions::default();
            zip.start_file("manifest.json", opts).unwrap();
            serde_json::to_writer(&mut zip, &manifest).unwrap();
            zip.start_file("history/change_sets.json", opts).unwrap();
            serde_json::to_writer(
                &mut zip,
                &serde_json::json!({"version": 1, "changeSets": [change_set]}),
            )
            .unwrap();
            for file in snapshot_files {
                zip.start_file(file, opts).unwrap();
                zip.write_all(b"PAR1invalid-test-payloadPAR1").unwrap();
            }
            zip.finish().unwrap();
        }
        bytes
    }

    fn assert_delta_history_file_io(bytes: &[u8], expected: &str) {
        let error = match read_zip_bundle(bytes) {
            Ok(_) => panic!("malformed delta history must fail"),
            Err(error) => error,
        };
        assert!(
            matches!(error, AppError::FileIO(ref message) if message.contains(expected)),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn native_graph_persistence_reference_bounds_match_renderer() {
        for field in ["id", "datasetId", "xColumnId", "yColumnId"] {
            for invalid in [
                " padded".to_string(),
                "padded ".to_string(),
                "".into(),
                " ".into(),
                "a\nb".into(),
                "a".repeat(257),
            ] {
                let mut document = native_graph_document();
                document[field] = Value::String(invalid);
                assert!(
                    validate_graph_builder_new_value(&document).is_err(),
                    "accepted invalid {field}: {document}"
                );
            }
            let mut document = native_graph_document();
            document[field] = Value::String("a".repeat(256));
            validate_graph_builder_new_value(&document).unwrap();
        }
    }

    #[test]
    fn delta_history_archive_requires_every_referenced_snapshot() {
        let bundle = build_bundle(
            "History Project".into(),
            "4.0.0".into(),
            "2026-09-20T00:00:00Z".into(),
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        )
        .unwrap();

        let mut compatible_bytes = Vec::new();
        {
            let mut zip = zip::ZipWriter::new(Cursor::new(&mut compatible_bytes));
            let opts = zip::write::SimpleFileOptions::default();
            zip.start_file("manifest.json", opts).unwrap();
            serde_json::to_writer(&mut zip, &bundle.manifest).unwrap();
            zip.finish().unwrap();
        }
        assert!(read_zip_bundle(&compatible_bytes).is_ok());

        let change_set_id = "00000000-0000-4000-8000-000000000001";
        let mut manifest = serde_json::to_value(&bundle.manifest).unwrap();
        manifest["deltaHistory"] = serde_json::json!({
            "changeSetsFile": "history/change_sets.json",
            "snapshots": [{
                "changeSetId": change_set_id,
                "file": format!("history/snapshots/{change_set_id}.parquet"),
                "tableName": "_history_rows_00000000000040008000000000000001",
                "columns": [
                    {"name": "_row_id", "duckdbType": "BIGINT"},
                    {"name": "_row_order", "duckdbType": "HUGEINT"},
                    {"name": "value", "duckdbType": "BIGINT"}
                ]
            }]
        });
        let mut bytes = Vec::new();
        {
            let mut zip = zip::ZipWriter::new(Cursor::new(&mut bytes));
            let opts = zip::write::SimpleFileOptions::default();
            zip.start_file("manifest.json", opts).unwrap();
            serde_json::to_writer(&mut zip, &manifest).unwrap();
            zip.start_file("history/change_sets.json", opts).unwrap();
            serde_json::to_writer(
                &mut zip,
                &serde_json::json!({
                    "version": 1,
                    "changeSets": [{
                        "id": change_set_id,
                        "datasetId": "dataset-id",
                        "storageKind": "row_delta",
                        "generation": 1,
                        "operation": "delete_rows",
                        "beforeGeneration": 0,
                        "afterGeneration": 1,
                        "snapshotTable": "_history_rows_00000000000040008000000000000001",
                        "applied": true,
                        "rows": [{"ordinal": 0, "rowId": 1, "rowOrder": 10}],
                        "columns": []
                    }]
                }),
            )
            .unwrap();
            zip.finish().unwrap();
        }

        let error = match read_zip_bundle(&bytes) {
            Ok(_) => panic!("missing snapshot must fail"),
            Err(error) => error,
        };
        assert!(matches!(error, AppError::FileIO(message) if message.contains("snapshot")));
    }

    #[test]
    fn delta_history_archive_rejects_delete_without_required_snapshot() {
        let bytes = malformed_delta_history_archive(
            serde_json::json!({
                "id": "00000000-0000-4000-8000-000000000011",
                "datasetId": "dataset-id",
                "storageKind": "row_delta",
                "generation": 1,
                "operation": "delete_rows",
                "beforeGeneration": 0,
                "afterGeneration": 1,
                "snapshotTable": null,
                "applied": true,
                "rows": [{"ordinal": 0, "rowId": 1, "rowOrder": 10}],
                "columns": []
            }),
            vec![],
        );
        assert_delta_history_file_io(&bytes, "requires a snapshot");
    }

    #[test]
    fn delta_history_archive_rejects_matching_but_invalid_snapshot_schema() {
        for (storage_kind, operation, table_name, rows, columns) in [
            (
                "row_delta",
                "delete_rows",
                "_history_rows_00000000000040008000000000000012",
                serde_json::json!([{"ordinal": 0, "rowId": 1, "rowOrder": 10}]),
                serde_json::json!([]),
            ),
            (
                "column_delta",
                "delete_columns",
                "_history_columns_00000000000040008000000000000012",
                serde_json::json!([]),
                serde_json::json!([{
                    "ordinal": 0,
                    "columnId": "00000000-0000-4000-8000-000000000099",
                    "colIndex": 0,
                    "colName": "value",
                    "colType": "BIGINT",
                    "calculatedDefinitionJson": null
                }]),
            ),
        ] {
            let change_set_id = "00000000-0000-4000-8000-000000000012";
            let bytes = malformed_delta_history_archive(
                serde_json::json!({
                    "id": change_set_id,
                    "datasetId": "dataset-id",
                    "storageKind": storage_kind,
                    "generation": 1,
                    "operation": operation,
                    "beforeGeneration": 0,
                    "afterGeneration": 1,
                    "snapshotTable": table_name,
                    "applied": true,
                    "rows": rows,
                    "columns": columns
                }),
                vec![serde_json::json!({
                    "changeSetId": change_set_id,
                    "file": format!("history/snapshots/{change_set_id}.parquet"),
                    "tableName": table_name,
                    "columns": [{"name": "wrong", "duckdbType": "BIGINT"}]
                })],
            );
            assert_delta_history_file_io(&bytes, "snapshot schema");
        }
    }

    #[test]
    fn delta_history_archive_rejects_add_operation_with_snapshot() {
        for (storage_kind, operation, table_prefix, rows, columns) in [
            (
                "row_delta",
                "add_rows",
                "_history_rows_",
                serde_json::json!([{"ordinal": 0, "rowId": 1, "rowOrder": 10}]),
                serde_json::json!([]),
            ),
            (
                "column_delta",
                "add_columns",
                "_history_columns_",
                serde_json::json!([]),
                serde_json::json!([{
                    "ordinal": 0,
                    "columnId": "00000000-0000-4000-8000-000000000098",
                    "colIndex": 0,
                    "colName": "value",
                    "colType": "BIGINT",
                    "calculatedDefinitionJson": null
                }]),
            ),
        ] {
            let change_set_id = "00000000-0000-4000-8000-000000000013";
            let table_name = format!("{table_prefix}00000000000040008000000000000013");
            let bytes = malformed_delta_history_archive(
                serde_json::json!({
                    "id": change_set_id,
                    "datasetId": "dataset-id",
                    "storageKind": storage_kind,
                    "generation": 1,
                    "operation": operation,
                    "beforeGeneration": 0,
                    "afterGeneration": 1,
                    "snapshotTable": table_name,
                    "applied": true,
                    "rows": rows,
                    "columns": columns
                }),
                vec![serde_json::json!({
                    "changeSetId": change_set_id,
                    "file": format!("history/snapshots/{change_set_id}.parquet"),
                    "tableName": table_name,
                    "columns": [{"name": "_row_id", "duckdbType": "BIGINT"}]
                })],
            );
            assert_delta_history_file_io(&bytes, "forbids a snapshot");
        }
    }

    #[test]
    fn native_graph_persistence_rejects_invalid_versions_modes_and_runtime_fields() {
        let valid = native_graph_document();
        for (field, invalid) in [
            ("version", serde_json::json!(2)),
            ("version", serde_json::json!(0)),
            ("version", serde_json::json!("1")),
            ("version", serde_json::json!(1.5)),
            ("xMode", serde_json::json!("future")),
            ("rawMode", serde_json::json!("bar")),
            ("showMean", serde_json::json!(1)),
            ("datasetId", Value::Null),
            ("xColumnId", serde_json::json!(1)),
            ("name", serde_json::json!("CON")),
            ("name", serde_json::json!("../Graph")),
            ("name", serde_json::json!("Graph.")),
            ("name", serde_json::json!("a".repeat(256))),
        ] {
            let mut document = valid.clone();
            document[field] = invalid;
            assert!(
                validate_graph_builder_new_value(&document).is_err(),
                "accepted {document}"
            );
        }
        for field in valid.as_object().unwrap().keys() {
            let mut document = valid.clone();
            document.as_object_mut().unwrap().remove(field);
            assert!(
                validate_graph_builder_new_value(&document).is_err(),
                "accepted missing {field}"
            );
        }
        for field in [
            "datasetGeneration",
            "sessionId",
            "cachePath",
            "runtime",
            "pixels",
            "requestId",
            "result",
        ] {
            let mut document = valid.clone();
            document[field] = serde_json::json!(1);
            assert!(
                validate_graph_builder_new_value(&document).is_err(),
                "accepted runtime field {field}"
            );
        }
        for x_mode in ["auto", "numeric", "time", "duration", "category"] {
            for raw_mode in ["scatter", "line", "pointsLine"] {
                let mut document = valid.clone();
                document["xMode"] = serde_json::json!(x_mode);
                document["rawMode"] = serde_json::json!(raw_mode);
                validate_graph_builder_new_value(&document).unwrap();
            }
        }
    }

    #[test]
    fn graph_builder_new_archive_accepts_v1_document() {
        validate_graph_builder_new_value(&native_graph_document()).unwrap();
    }


    #[test] fn graph_builder_new_archive_roundtrips_v3_independent_layers() {
        let mut bundle=native_graph_bundle();let mut document=native_graph_document_v2();let object=document.as_object_mut().unwrap();object.insert("version".into(),serde_json::json!(3));object.remove("showMean");object.remove("rawMode");object.insert("layers".into(),serde_json::json!([
          {"id":"raw","kind":"line","options":{"summaryStat":"none","missingValues":"break","connection":"spline"}},
          {"id":"mean","kind":"line","options":{"summaryStat":"median","errorInterval":"ci95","fill":"between"}}
        ]));set_graph_builders_new(&mut bundle,vec![document.clone()],HashMap::new()).unwrap();let path=temp_project_path("native-graph-v3-roundtrip");write_project_archive(&bundle,path.to_str().unwrap()).unwrap();let reopened=read_project_file(path.to_str().unwrap()).unwrap();assert_eq!(reopened.graph_builders_new,vec![document.clone()]);std::fs::remove_file(path).unwrap();
        document["layers"][1]["id"]=serde_json::json!("raw");assert!(validate_graph_builder_new_value(&document).is_err());document["layers"]=serde_json::json!([]);validate_graph_builder_new_value(&document).unwrap();document["showMean"]=serde_json::json!(true);assert!(validate_graph_builder_new_value(&document).is_err());
    }

    #[test]
    fn graph_builder_new_archive_roundtrips_v2_document() {
        let mut bundle = native_graph_bundle();
        let document = native_graph_document_v2();
        set_graph_builders_new(
            &mut bundle,
            vec![document.clone()],
            HashMap::from([("native-1".into(), "Graphs".into())]),
        )
        .unwrap();
        let path = temp_project_path("native-graph-v2-roundtrip");
        write_project_archive(&bundle, path.to_str().unwrap()).unwrap();
        let reopened = read_project_file(path.to_str().unwrap()).unwrap();
        assert_eq!(reopened.graph_builders_new, vec![document]);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn graph_builder_new_archive_rejects_malformed_v2_overlay_state() {
        for document in [
            serde_json::json!({
                "version": 2, "id": "native-1", "name": "Native Graph",
                "datasetId": "missing-dataset", "xColumnId": "missing-x", "yColumnId": "missing-y",
                "overlayColumnId": null,
                "hiddenOverlayGroupIds": ["sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"],
                "showMean": true, "xMode": "numeric", "rawMode": "line", "camera": null
            }),
            serde_json::json!({
                "version": 2, "id": "native-1", "name": "Native Graph",
                "datasetId": "missing-dataset", "xColumnId": "missing-x", "yColumnId": "missing-y",
                "overlayColumnId": "group-column",
                "hiddenOverlayGroupIds": ["sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"],
                "showMean": true, "xMode": "numeric", "rawMode": "line", "camera": null
            }),
            serde_json::json!({
                "version": 2, "id": "native-1", "name": "Native Graph",
                "datasetId": "missing-dataset", "xColumnId": "missing-x", "yColumnId": "missing-y",
                "overlayColumnId": "group-column",
                "hiddenOverlayGroupIds": ["sha256:not-a-hash"],
                "showMean": true, "xMode": "numeric", "rawMode": "line", "camera": null
            }),
        ] {
            assert!(
                validate_graph_builder_new_value(&document).is_err(),
                "accepted {document}"
            );
        }
    }

    #[test]
    fn native_graph_persistence_camera_checks_finite_bounds_and_spans() {
        for (min, max) in [
            (0.0, 0.0),
            (1.0, 0.0),
            (-f64::MAX, f64::MAX),
            (f64::NAN, 1.0),
            (0.0, f64::INFINITY),
        ] {
            for (min_key, max_key) in [("xMin", "xMax"), ("yMin", "yMax")] {
                let mut document = native_graph_document();
                document["camera"] =
                    serde_json::json!({"xMin": 0.0, "xMax": 1.0, "yMin": 0.0, "yMax": 1.0});
                document["camera"][min_key] = serde_json::json!(min);
                document["camera"][max_key] = serde_json::json!(max);
                assert!(
                    validate_graph_builder_new_value(&document).is_err(),
                    "accepted {document}"
                );
            }
        }
        for camera in [
            serde_json::json!({}),
            serde_json::json!({"xMin": 0, "xMax": 1, "yMin": 0}),
            serde_json::json!({"xMin": 0, "xMax": 1, "yMin": 0, "yMax": 1, "extra": 1}),
            serde_json::json!({"xMin": "0", "xMax": 1, "yMin": 0, "yMax": 1}),
        ] {
            let mut document = native_graph_document();
            document["camera"] = camera;
            assert!(validate_graph_builder_new_value(&document).is_err());
        }
        for (min, max) in [(1e-280, 2e-280), (1e300, 1.01e300)] {
            let mut document = native_graph_document();
            document["camera"] =
                serde_json::json!({"xMin": min, "xMax": max, "yMin": min, "yMax": max});
            validate_graph_builder_new_value(&document).unwrap();
        }
    }

    #[test]
    fn native_graph_persistence_rejects_duplicate_ids_and_invalid_folders() {
        for duplicate_id in ["native-1", "NATIVE-1"] {
            let mut bundle = native_graph_bundle();
            let mut duplicate = native_graph_document();
            duplicate["id"] = serde_json::json!(duplicate_id);
            assert!(set_graph_builders_new(
                &mut bundle,
                vec![native_graph_document(), duplicate],
                HashMap::new()
            )
            .is_err());
        }
        for (id, folder) in [
            ("unknown", "Graphs"),
            ("native-1", "../Graphs"),
            ("native-1", "/Graphs"),
            ("native-1", "Graphs/"),
            ("native-1", "Graphs//Sub"),
            ("native-1", "Graphs\\Sub"),
        ] {
            let mut bundle = native_graph_bundle();
            assert!(set_graph_builders_new(
                &mut bundle,
                vec![native_graph_document()],
                HashMap::from([(id.into(), folder.into())])
            )
            .is_err());
        }
    }

    #[test]
    fn native_graph_persistence_direct_archive_roundtrip_allocates_safe_names() {
        let mut bundle = native_graph_bundle();
        let mut second = native_graph_document();
        second["id"] = serde_json::json!("native-2");
        second["name"] = serde_json::json!("native graph");
        set_graph_builders_new(
            &mut bundle,
            vec![native_graph_document(), second],
            HashMap::new(),
        )
        .unwrap();
        assert_eq!(
            bundle.manifest.graph_builders_new[0].file,
            "graphs-new/Native Graph.spgn"
        );
        assert_eq!(
            bundle.manifest.graph_builders_new[1].file,
            "graphs-new/native graph-2.spgn"
        );
        let path = temp_project_path("native-graph-direct");
        write_project_archive(&bundle, path.to_str().unwrap()).unwrap();
        validate_archive_manifest_and_entries(&path, &bundle.manifest, &[]).unwrap();
        let reopened = read_project_file(path.to_str().unwrap()).unwrap();
        assert_eq!(reopened.graph_builders_new, bundle.graph_builders_new);
        assert_eq!(reopened.graphs[0].id, "legacy-1");
        assert_eq!(reopened.graphs[0].name, "Native Graph");
        let bytes = std::fs::read(&path).unwrap();
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let body: Value =
            serde_json::from_reader(zip.by_name("graphs-new/Native Graph.spgn").unwrap()).unwrap();
        assert_eq!(body, native_graph_document());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn native_graph_persistence_old_archive_and_request_default_empty() {
        let mut bundle = native_graph_bundle();
        set_graph_builders_new(&mut bundle, vec![], HashMap::new()).unwrap();
        let source = temp_project_path("native-graph-default-source");
        let target = temp_project_path("native-graph-default-old");
        write_project_archive(&bundle, source.to_str().unwrap()).unwrap();
        let mut manifest = serde_json::to_value(&bundle.manifest).unwrap();
        manifest.as_object_mut().unwrap().remove("graphBuildersNew");
        manifest.as_object_mut().unwrap().remove("graphNewFolders");
        rewrite_named_entry_in_archive(
            &source,
            &target,
            "manifest.json",
            &serde_json::to_vec(&manifest).unwrap(),
        )
        .unwrap();
        let reopened = read_project_file(target.to_str().unwrap()).unwrap();
        assert!(reopened.graph_builders_new.is_empty());
        assert!(reopened.manifest.graph_new_folders.is_empty());
        let legacy = read_legacy_json(br#"{"name":"Old","datasets":[]}"#).unwrap();
        assert!(legacy.graph_builders_new.is_empty());
        assert!(legacy.manifest.graph_new_folders.is_empty());
        let request: crate::models::save::SaveProjectRequest = serde_json::from_value(serde_json::json!({
            "history": [], "snapshots": [], "graphBuilders": [], "reports": [], "tabulates": [],
            "folders": [], "tableFolders": {}, "graphFolders": {}, "reportFolders": {}, "tabulateFolders": {}
        })).unwrap();
        assert!(request.graph_builders_new.is_empty());
        assert!(request.graph_new_folders.is_empty());
        std::fs::remove_file(source).unwrap();
        std::fs::remove_file(target).unwrap();
    }

    #[test]
    fn native_graph_persistence_corrupt_payload_rejected_on_open_and_save_validation() {
        let bundle = native_graph_bundle();
        let source = temp_project_path("native-graph-valid-source");
        let target = temp_project_path("native-graph-invalid-payload");
        write_project_archive(&bundle, source.to_str().unwrap()).unwrap();
        for (field, value) in [
            ("version", serde_json::json!(2)),
            ("id", serde_json::json!("wrong-id")),
            ("name", serde_json::json!("Wrong Name")),
            ("datasetGeneration", serde_json::json!(1)),
            ("xMode", serde_json::json!("unknown")),
        ] {
            let mut document = native_graph_document();
            document[field] = value;
            rewrite_named_entry_in_archive(
                &source,
                &target,
                "graphs-new/Native Graph.spgn",
                &serde_json::to_vec(&document).unwrap(),
            )
            .unwrap();
            assert!(
                read_project_file(target.to_str().unwrap()).is_err(),
                "accepted payload {document}"
            );
            assert!(validate_archive_manifest_and_entries(&target, &bundle.manifest, &[]).is_err());
        }
        std::fs::remove_file(source).unwrap();
        std::fs::remove_file(target).unwrap();
    }

    #[test]
    fn native_graph_persistence_corrupt_manifest_rejected() {
        let bundle = native_graph_bundle();
        let source = temp_project_path("native-graph-manifest-source");
        let target = temp_project_path("native-graph-manifest-invalid");
        write_project_archive(&bundle, source.to_str().unwrap()).unwrap();
        for (field, value) in [
            ("file", serde_json::json!("graphs-new/../Native Graph.spgn")),
            ("file", serde_json::json!("graphs-new/Missing.spgn")),
            ("kind", serde_json::json!("analysis")),
            ("id", serde_json::json!("wrong-id")),
            ("name", serde_json::json!("Wrong Name")),
        ] {
            let mut manifest = serde_json::to_value(&bundle.manifest).unwrap();
            manifest["graphBuildersNew"][0][field] = value;
            rewrite_named_entry_in_archive(
                &source,
                &target,
                "manifest.json",
                &serde_json::to_vec(&manifest).unwrap(),
            )
            .unwrap();
            assert!(
                read_project_file(target.to_str().unwrap()).is_err(),
                "accepted manifest {manifest}"
            );
        }
        let mut manifest = serde_json::to_value(&bundle.manifest).unwrap();
        let mut duplicate = manifest["graphBuildersNew"][0].clone();
        duplicate["id"] = serde_json::json!("NATIVE-1");
        manifest["graphBuildersNew"]
            .as_array_mut()
            .unwrap()
            .push(duplicate);
        rewrite_named_entry_in_archive(
            &source,
            &target,
            "manifest.json",
            &serde_json::to_vec(&manifest).unwrap(),
        )
        .unwrap();
        assert!(read_project_file(target.to_str().unwrap()).is_err());
        std::fs::remove_file(source).unwrap();
        std::fs::remove_file(target).unwrap();
    }

    fn calculated_fixture(
        formula_id: &str,
        output_column_id: &str,
        dependency_column_id: &str,
    ) -> ArchivedCalculatedColumn {
        let expression = CalculatedExpressionV1::Function {
            function: CalculatedFunctionV1::Coalesce,
            arguments: vec![
                CalculatedExpressionV1::ColumnRef {
                    column_id: dependency_column_id.into(),
                },
                CalculatedExpressionV1::Binary {
                    operator: CalculatedBinaryOperatorV1::Add,
                    left: Box::new(CalculatedExpressionV1::ColumnRef {
                        column_id: dependency_column_id.into(),
                    }),
                    right: Box::new(CalculatedExpressionV1::NumberLiteral {
                        value: CalculatedNumber::from(1),
                    }),
                },
            ],
        };
        let mut definition = CalculatedColumnDefinitionV1 {
            formula_id: formula_id.into(),
            schema_version: "1".into(),
            output_column_id: output_column_id.into(),
            expression,
            dependency_column_ids: vec![dependency_column_id.into()],
            inferred_output_type: CalculatedOutputTypeV1::Continuous,
            fingerprint: String::new(),
        };
        definition.fingerprint = definition_fingerprint(&definition);
        ArchivedCalculatedColumn::Ready {
            definition,
            state: crate::models::calculated_column::ArchivedCalculatedColumnState::default(),
        }
    }

    fn uuid(index: u8) -> String {
        format!("00000000-0000-0000-0000-{:012x}", index)
    }

    fn preserved_unknown_schema_fixture(output_column_id: &str) -> ArchivedCalculatedColumn {
        serde_json::from_value(json!({
            "kind": "ready",
            "definition": {
                "formulaId": "formula-preserved",
                "schemaVersion": "99",
                "outputColumnId": output_column_id,
                "expression": {
                    "kind": "futureAst",
                    "columnRefs": ["column-a"]
                },
                "dependencyColumnIds": ["column-not-validated"],
                "inferredOutputType": "continuous",
                "fingerprint": "future-fingerprint",
                "diagnostics": {
                    "status": "broken",
                    "reason": "unsupported schema"
                }
            }
        }))
        .expect("preserved fixture should deserialize")
    }

    #[test]
    fn table_doc_v3_round_trip_preserves_column_and_formula_ids() {
        let calculated = calculated_fixture("formula-a", "column-c", "column-a");
        let doc = TableDoc {
            id: "dataset-a".into(),
            name: "Measurements".into(),
            source_type: "manual".into(),
            version: "3".into(),
            columns: vec![TableColumn {
                column_id: Some("column-c".into()),
                name: "Area".into(),
                col_type: "DOUBLE".into(),
                width: None,
                format: None,
                extras: None,
                calculated: Some(calculated),
            }],
            rows: vec![vec![json!(1), json!(12.5)]],
        };

        let decoded: TableDoc =
            serde_json::from_value(serde_json::to_value(&doc).unwrap()).unwrap();
        assert_eq!(decoded.version, "3");
        assert_eq!(decoded.columns[0].column_id.as_deref(), Some("column-c"));
        assert_eq!(decoded.columns[0].calculated, doc.columns[0].calculated);
    }

    #[test]
    fn legacy_table_column_without_identity_remains_readable() {
        let doc: TableDoc = serde_json::from_value(json!({
            "id": "legacy", "name": "Legacy", "sourceType": "csv", "version": "2",
            "columns": [{ "name": "A", "colType": "DOUBLE" }],
            "rows": [[1, 2.0]]
        }))
        .unwrap();
        assert_eq!(doc.columns[0].column_id, None);
        assert_eq!(doc.columns[0].calculated, None);
    }

    #[test]
    fn calculated_definition_fingerprint_ignores_display_labels_supplied_by_archive() {
        fn v3_doc(name: &str, display_label: &str) -> TableDoc {
            let calculated = calculated_fixture("formula-a", "column-c", "column-a");
            let mut extras = BTreeMap::new();
            extras.insert(
                "displayLabel".to_string(),
                Value::String(display_label.to_string()),
            );

            TableDoc {
                id: "dataset-a".into(),
                name: name.into(),
                source_type: "manual".into(),
                version: "3".into(),
                columns: vec![TableColumn {
                    column_id: Some("column-c".into()),
                    name: "Area".into(),
                    col_type: "DOUBLE".into(),
                    width: None,
                    format: None,
                    extras: Some(extras),
                    calculated: Some(calculated),
                }],
                rows: vec![vec![json!(1), json!(12.5)]],
            }
        }

        let first = v3_doc("Measurements", "Area (display)");
        let second = v3_doc("Renamed Measurements", "Different display label");

        let first_definition = match &first.columns[0].calculated {
            Some(ArchivedCalculatedColumn::Ready { definition, .. }) => definition,
            Some(ArchivedCalculatedColumn::Preserved { .. }) => {
                panic!("expected supported calculated definition")
            }
            None => panic!("expected calculated definition"),
        };
        let second_definition = match &second.columns[0].calculated {
            Some(ArchivedCalculatedColumn::Ready { definition, .. }) => definition,
            Some(ArchivedCalculatedColumn::Preserved { .. }) => {
                panic!("expected supported calculated definition")
            }
            None => panic!("expected calculated definition"),
        };

        assert_eq!(first_definition.fingerprint, second_definition.fingerprint);
        assert_eq!(
            first_definition.fingerprint,
            definition_fingerprint(first_definition)
        );
        assert_eq!(
            second_definition.fingerprint,
            definition_fingerprint(second_definition)
        );
    }

    #[test]
    fn v3_table_doc_validation_rejects_missing_ids_and_mismatched_calculated_metadata() {
        let output_column_id = uuid(3);
        let dependency_column_id = uuid(1);
        let base_definition =
            match calculated_fixture(&uuid(10), &output_column_id, &dependency_column_id) {
                ArchivedCalculatedColumn::Ready { definition, .. } => definition,
                ArchivedCalculatedColumn::Preserved { .. } => {
                    panic!("expected supported calculated definition")
                }
            };

        let valid_doc = TableDoc {
            id: "dataset-a".into(),
            name: "Measurements".into(),
            source_type: "manual".into(),
            version: "3".into(),
            columns: vec![TableColumn {
                column_id: Some(output_column_id.clone()),
                name: "Area".into(),
                col_type: "DOUBLE".into(),
                width: None,
                format: None,
                extras: None,
                calculated: Some(ArchivedCalculatedColumn::Ready {
                    definition: base_definition.clone(),
                    state: crate::models::calculated_column::ArchivedCalculatedColumnState::default(
                    ),
                }),
            }],
            rows: vec![],
        };

        assert!(validate_table_doc(&valid_doc).is_ok());

        let missing_column_id = TableDoc {
            columns: vec![TableColumn {
                column_id: None,
                ..valid_doc.columns[0].clone()
            }],
            ..valid_doc.clone()
        };
        assert!(matches!(
            validate_table_doc(&missing_column_id),
            Err(AppError::FileIO(message)) if message.contains("columnId is required for V3 documents")
        ));

        let missing_calculated = TableDoc {
            columns: vec![TableColumn {
                calculated: None,
                ..valid_doc.columns[0].clone()
            }],
            ..valid_doc.clone()
        };
        assert!(validate_table_doc(&missing_calculated).is_ok());

        let duplicate_column_id = TableDoc {
            columns: vec![
                valid_doc.columns[0].clone(),
                TableColumn {
                    column_id: Some(output_column_id.clone()),
                    name: "Area 2".into(),
                    col_type: "DOUBLE".into(),
                    width: None,
                    format: None,
                    extras: None,
                    calculated: None,
                },
            ],
            ..valid_doc.clone()
        };
        assert!(matches!(
            validate_table_doc(&duplicate_column_id),
            Err(AppError::FileIO(message)) if message.contains("columnId must be unique")
        ));

        let mismatched_output_column_id = TableDoc {
            columns: vec![TableColumn {
                calculated: Some(ArchivedCalculatedColumn::Ready {
                    definition: CalculatedColumnDefinitionV1 {
                        output_column_id: uuid(4),
                        ..base_definition.clone()
                    },
                    state: crate::models::calculated_column::ArchivedCalculatedColumnState::default(
                    ),
                }),
                ..valid_doc.columns[0].clone()
            }],
            ..valid_doc.clone()
        };
        assert!(matches!(
            validate_table_doc(&mismatched_output_column_id),
            Err(AppError::FileIO(message)) if message.contains("calculated outputColumnId must match the columnId")
        ));

        let mismatched_dependency_fingerprint = TableDoc {
            columns: vec![TableColumn {
                calculated: Some(ArchivedCalculatedColumn::Ready {
                    definition: CalculatedColumnDefinitionV1 {
                        dependency_column_ids: vec![uuid(2)],
                        fingerprint: String::from("deadbeef"),
                        ..base_definition
                    },
                    state: crate::models::calculated_column::ArchivedCalculatedColumnState::default(
                    ),
                }),
                ..valid_doc.columns[0].clone()
            }],
            ..valid_doc
        };
        assert!(matches!(
            validate_table_doc(&mismatched_dependency_fingerprint),
            Err(AppError::FileIO(message)) if message.contains("dependency ids do not match the expression") || message.contains("fingerprint does not match its canonical form")
        ));
    }

    #[test]
    fn v3_table_doc_validation_rejects_invalid_and_duplicate_formula_ids() {
        let dependency_column_id = uuid(1);
        let first_output_column_id = uuid(2);
        let second_output_column_id = uuid(3);
        let formula_id = uuid(10);
        let make_column = |output_column_id: &str, formula_id: &str| TableColumn {
            column_id: Some(output_column_id.to_string()),
            name: format!("Calculated {output_column_id}"),
            col_type: "DOUBLE".into(),
            width: None,
            format: None,
            extras: None,
            calculated: Some(calculated_fixture(
                formula_id,
                output_column_id,
                &dependency_column_id,
            )),
        };
        let valid_doc = TableDoc {
            id: "dataset-a".into(),
            name: "Measurements".into(),
            source_type: "manual".into(),
            version: "3".into(),
            columns: vec![
                TableColumn {
                    column_id: Some(dependency_column_id.clone()),
                    name: "Length".into(),
                    col_type: "DOUBLE".into(),
                    width: None,
                    format: None,
                    extras: None,
                    calculated: None,
                },
                make_column(&first_output_column_id, &formula_id),
            ],
            rows: vec![],
        };

        let mut invalid_formula_id = valid_doc.clone();
        invalid_formula_id.columns[1] = make_column(&first_output_column_id, "not-a-uuid");
        assert!(matches!(
            validate_table_doc(&invalid_formula_id),
            Err(AppError::FileIO(message)) if message.contains("formulaId must be a valid UUID")
        ));

        let mut duplicate_formula_id = valid_doc;
        duplicate_formula_id
            .columns
            .push(make_column(&second_output_column_id, &formula_id));
        assert!(matches!(
            validate_table_doc(&duplicate_formula_id),
            Err(AppError::FileIO(message)) if message.contains("formulaId must be unique")
        ));
    }

    #[test]
    fn v3_table_doc_validation_rejects_dependency_mismatch() {
        let output_column_id = uuid(3);
        let dependency_column_id = uuid(1);
        let valid_doc = TableDoc {
            id: "dataset-a".into(),
            name: "Measurements".into(),
            source_type: "manual".into(),
            version: "3".into(),
            columns: vec![TableColumn {
                column_id: Some(output_column_id.clone()),
                name: "Area".into(),
                col_type: "DOUBLE".into(),
                width: None,
                format: None,
                extras: None,
                calculated: Some(calculated_fixture(
                    &uuid(10),
                    &output_column_id,
                    &dependency_column_id,
                )),
            }],
            rows: vec![],
        };

        let mut dependency_mismatch = valid_doc.clone();
        dependency_mismatch.columns[0].calculated = Some(ArchivedCalculatedColumn::Ready {
            definition: CalculatedColumnDefinitionV1 {
                dependency_column_ids: vec![uuid(2)],
                ..match &valid_doc.columns[0].calculated {
                    Some(ArchivedCalculatedColumn::Ready { definition, .. }) => definition.clone(),
                    Some(ArchivedCalculatedColumn::Preserved { .. }) => {
                        panic!("expected supported calculated definition")
                    }
                    None => panic!("expected calculated definition"),
                }
            },
            state: crate::models::calculated_column::ArchivedCalculatedColumnState::default(),
        });

        assert!(matches!(
            validate_table_doc(&dependency_mismatch),
            Err(AppError::FileIO(message)) if message.contains("dependency ids do not match the expression")
        ));
    }

    #[test]
    fn v3_table_doc_validation_rejects_fingerprint_mismatch() {
        let output_column_id = uuid(3);
        let dependency_column_id = uuid(1);
        let valid_doc = TableDoc {
            id: "dataset-a".into(),
            name: "Measurements".into(),
            source_type: "manual".into(),
            version: "3".into(),
            columns: vec![TableColumn {
                column_id: Some(output_column_id.clone()),
                name: "Area".into(),
                col_type: "DOUBLE".into(),
                width: None,
                format: None,
                extras: None,
                calculated: Some(calculated_fixture(
                    &uuid(10),
                    &output_column_id,
                    &dependency_column_id,
                )),
            }],
            rows: vec![],
        };

        let mut fingerprint_mismatch = valid_doc.clone();
        fingerprint_mismatch.columns[0].calculated = Some(ArchivedCalculatedColumn::Ready {
            definition: CalculatedColumnDefinitionV1 {
                fingerprint: String::from("deadbeef"),
                ..match &valid_doc.columns[0].calculated {
                    Some(ArchivedCalculatedColumn::Ready { definition, .. }) => definition.clone(),
                    Some(ArchivedCalculatedColumn::Preserved { .. }) => {
                        panic!("expected supported calculated definition")
                    }
                    None => panic!("expected calculated definition"),
                }
            },
            state: crate::models::calculated_column::ArchivedCalculatedColumnState::default(),
        });

        assert!(matches!(
            validate_table_doc(&fingerprint_mismatch),
            Err(AppError::FileIO(message)) if message.contains("fingerprint does not match its canonical form")
        ));
    }

    #[test]
    fn v3_table_doc_validation_preserves_unknown_schema_without_running_v1_semantics() {
        let base_column_id = uuid(1);
        let output_column_id = uuid(3);
        let preserved = preserved_unknown_schema_fixture(&output_column_id);
        let doc = TableDoc {
            id: "dataset-preserved".into(),
            name: "Preserved".into(),
            source_type: "manual".into(),
            version: "3".into(),
            columns: vec![
                TableColumn {
                    column_id: Some(base_column_id.clone()),
                    name: "Base".into(),
                    col_type: "DOUBLE".into(),
                    width: None,
                    format: None,
                    extras: None,
                    calculated: None,
                },
                TableColumn {
                    column_id: Some(output_column_id.clone()),
                    name: "Future".into(),
                    col_type: "DOUBLE".into(),
                    width: None,
                    format: None,
                    extras: None,
                    calculated: Some(preserved.clone()),
                },
            ],
            rows: vec![],
        };

        let validation = validate_table_doc_structure(&doc)
            .expect("unknown schema metadata should remain structurally valid");
        assert_eq!(
            validation
                .calculated_columns_by_id
                .get(&output_column_id)
                .map(|value| serde_json::to_value(value).unwrap()),
            Some(serde_json::to_value(&preserved).unwrap())
        );

        let mismatched = TableDoc {
            columns: vec![
                doc.columns[0].clone(),
                TableColumn {
                    calculated: Some(preserved_unknown_schema_fixture(&uuid(5))),
                    ..doc.columns[1].clone()
                },
            ],
            ..doc
        };
        assert!(matches!(
            validate_table_doc(&mismatched),
            Err(AppError::FileIO(message)) if message.contains("calculated outputColumnId must match the columnId")
        ));
    }

    #[test]
    fn v3_table_doc_validation_rejects_malformed_column_id_uuid_before_restore_or_import() {
        let malformed_column_id = "not-a-uuid".to_string();
        let valid_dependency_id = uuid(1);
        let valid_output_id = uuid(3);
        let doc = TableDoc {
            id: "dataset-invalid-uuid".into(),
            name: "Invalid UUID".into(),
            source_type: "manual".into(),
            version: "3".into(),
            columns: vec![
                TableColumn {
                    column_id: Some(malformed_column_id.clone()),
                    name: "base_a".into(),
                    col_type: "DOUBLE".into(),
                    width: None,
                    format: None,
                    extras: None,
                    calculated: None,
                },
                TableColumn {
                    column_id: Some(valid_dependency_id.clone()),
                    name: "base_b".into(),
                    col_type: "DOUBLE".into(),
                    width: None,
                    format: None,
                    extras: None,
                    calculated: None,
                },
                TableColumn {
                    column_id: Some(valid_output_id.clone()),
                    name: "sum".into(),
                    col_type: "DOUBLE".into(),
                    width: None,
                    format: None,
                    extras: None,
                    calculated: Some(calculated_fixture(
                        "formula-a",
                        &valid_output_id,
                        &malformed_column_id,
                    )),
                },
            ],
            rows: vec![],
        };

        assert!(matches!(
            validate_table_doc(&doc),
            Err(AppError::FileIO(message))
                if message.contains("columnId") && message.contains("UUID")
        ));
    }

    #[test]
    fn calculated_definition_helpers_cover_dependencies_fingerprint_remap_and_cycles() {
        let expression = CalculatedExpressionV1::Function {
            function: CalculatedFunctionV1::Coalesce,
            arguments: vec![
                CalculatedExpressionV1::ColumnRef {
                    column_id: "column-a".into(),
                },
                CalculatedExpressionV1::Binary {
                    operator: CalculatedBinaryOperatorV1::Add,
                    left: Box::new(CalculatedExpressionV1::ColumnRef {
                        column_id: "column-b".into(),
                    }),
                    right: Box::new(CalculatedExpressionV1::NumberLiteral {
                        value: CalculatedNumber::from(1),
                    }),
                },
            ],
        };
        let definition = CalculatedColumnDefinitionV1 {
            formula_id: "formula-a".into(),
            schema_version: "1".into(),
            output_column_id: "column-c".into(),
            expression: expression.clone(),
            dependency_column_ids: vec!["column-a".into(), "column-b".into()],
            inferred_output_type: CalculatedOutputTypeV1::Continuous,
            fingerprint: String::new(),
        };
        let mut definition = definition;
        definition.fingerprint = definition_fingerprint(&definition);

        assert_eq!(
            expression_dependency_ids(&definition.expression),
            vec!["column-a", "column-b"]
        );
        assert_eq!(definition.fingerprint, definition_fingerprint(&definition));

        let remapped = remap_definition(
            &definition,
            "formula-b",
            "column-d",
            &HashMap::from([
                ("column-a".to_string(), "column-x".to_string()),
                ("column-b".to_string(), "column-y".to_string()),
                ("column-c".to_string(), "column-z".to_string()),
            ]),
        )
        .unwrap();
        assert_eq!(remapped.formula_id, "formula-b");
        assert_eq!(remapped.output_column_id, "column-d");
        assert_eq!(remapped.dependency_column_ids, vec!["column-x", "column-y"]);

        assert!(remap_definition(
            &definition,
            "formula-b",
            "column-d",
            &HashMap::from([(String::from("column-a"), String::from("column-x"))]),
        )
        .is_err());

        assert!(validate_definition_graph(&[definition.clone(), remapped.clone()]).is_ok());

        let direct_cycle = CalculatedColumnDefinitionV1 {
            formula_id: "formula-self".into(),
            schema_version: "1".into(),
            output_column_id: "column-self".into(),
            expression: CalculatedExpressionV1::ColumnRef {
                column_id: "column-self".into(),
            },
            dependency_column_ids: vec!["column-self".into()],
            inferred_output_type: CalculatedOutputTypeV1::Continuous,
            fingerprint: String::new(),
        };
        let mut direct_cycle = direct_cycle;
        direct_cycle.fingerprint = definition_fingerprint(&direct_cycle);
        assert!(validate_definition_graph(&[direct_cycle]).is_err());

        let indirect_a = CalculatedColumnDefinitionV1 {
            formula_id: "formula-a2".into(),
            schema_version: "1".into(),
            output_column_id: "column-a2".into(),
            expression: CalculatedExpressionV1::ColumnRef {
                column_id: "column-b2".into(),
            },
            dependency_column_ids: vec!["column-b2".into()],
            inferred_output_type: CalculatedOutputTypeV1::Continuous,
            fingerprint: String::new(),
        };
        let mut indirect_a = indirect_a;
        indirect_a.fingerprint = definition_fingerprint(&indirect_a);
        let indirect_b = CalculatedColumnDefinitionV1 {
            formula_id: "formula-b2".into(),
            schema_version: "1".into(),
            output_column_id: "column-b2".into(),
            expression: CalculatedExpressionV1::ColumnRef {
                column_id: "column-a2".into(),
            },
            dependency_column_ids: vec!["column-a2".into()],
            inferred_output_type: CalculatedOutputTypeV1::Continuous,
            fingerprint: String::new(),
        };
        let mut indirect_b = indirect_b;
        indirect_b.fingerprint = definition_fingerprint(&indirect_b);
        assert!(validate_definition_graph(&[indirect_a, indirect_b]).is_err());
    }

    fn graph_doc(id: &str, name: &str) -> GraphDoc {
        GraphDoc {
            id: id.into(),
            name: name.into(),
            version: "1".into(),
            body: serde_json::Map::new(),
        }
    }

    fn graph_doc_with_source(id: &str, name: &str, source_dataset_id: &str) -> GraphDoc {
        let mut graph = graph_doc(id, name);
        graph.body.insert(
            "sourceDatasetId".to_string(),
            Value::String(source_dataset_id.to_string()),
        );
        graph
    }

    fn time_series_graph_doc() -> GraphDoc {
        let mut graph = graph_doc_with_source("graph-time-series", "Saved Time Series", "table-1");
        graph
            .body
            .insert("mode".to_string(), Value::String("2d".to_string()));
        graph
            .body
            .insert("sampling".to_string(), json!({ "mode": "full" }));
        graph.body.insert(
            "modeStates".to_string(),
            json!({
                "twoD": {
                    "encoding": {
                        "x": { "name": "Captured", "type": "nominal" },
                        "y": { "name": "Reading", "type": "continuous" }
                    },
                    "multiX": [],
                    "multiY": [],
                    "elements": [{
                        "kind": "timeSeries",
                        "enabled": true,
                        "options": {
                            "xInterpretation": { "kind": "textDate", "format": "usDate" },
                            "order": "timeAscending",
                            "missingValues": "break",
                            "connection": "line",
                            "markerMode": "auto"
                        }
                    }],
                    "smootherLambda": 0.4
                },
                "threeD": {
                    "encoding": {},
                    "elements": [{ "kind": "scatter3d", "enabled": true }],
                    "smootherLambda": 0.4
                },
                "multivariate": {
                    "columns": [],
                    "chartType": "correlationMatrix",
                    "correlationMethod": "pearson"
                }
            }),
        );
        graph
    }

    fn fit_doc(id: &str, name: &str) -> Value {
        json!({
            "id": id,
            "name": name,
            "sourceDatasetId": "table-1",
            "response": { "name": "y", "type": "continuous" },
            "factor": { "name": "x", "type": "continuous" }
        })
    }

    fn distribution_doc(id: &str, name: &str) -> Value {
        json!({
            "id": id,
            "name": name,
            "sourceDatasetId": "table-1",
            "responses": [{ "name": "y", "type": "continuous" }],
            "weight": null,
            "frequency": null,
            "by": [],
            "analysis": {
                "confidenceLevel": 0.95,
                "specLimits": {},
                "fitDistributions": ["normal"],
                "fitAll": false
            },
            "graphs": {},
            "createdAt": "2026-09-02T00:00:00Z"
        })
    }

    #[test]
    fn time_series_graph_body_round_trips_through_spprj_archive() {
        let graph = time_series_graph_doc();
        let expected_body = graph.body.clone();
        let bundle = build_bundle(
            "Project".to_string(),
            "4".to_string(),
            "2026-09-16T00:00:00.000Z".to_string(),
            vec![table_doc("table-1", "Source Table")],
            vec![graph],
            vec![],
            vec![],
            vec![],
            vec![],
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        )
        .expect("bundle should build");
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let archive_path = temp_dir.path().join("time-series.spprj");

        write_project_archive(&bundle, archive_path.to_str().expect("archive path"))
            .expect("archive write should succeed");
        let reopened = read_project_file(archive_path.to_str().expect("archive path"))
            .expect("archive read should succeed");

        assert_eq!(reopened.graphs.len(), 1);
        let reopened_graph = &reopened.graphs[0];
        assert_eq!(reopened_graph.id, "graph-time-series");
        assert_eq!(reopened_graph.name, "Saved Time Series");
        assert_eq!(reopened_graph.body, expected_body);
    }

    fn analysis_doc(id: &str, name: &str) -> Value {
        json!({
            "schemaVersion": 1,
            "documentType": "analysis",
            "id": id,
            "name": name,
            "analysisKind": "distribution",
            "configRevision": 1,
            "source": {
                "datasetId": "table-1"
            },
            "definition": {
                "kind": "distribution",
                "responses": [
                    { "name": "DIM1", "type": "continuous" }
                ],
                "weight": null,
                "frequency": null,
                "by": [],
                "analysis": {
                    "confidenceLevel": 0.95,
                    "specLimits": {},
                    "fitDistributions": ["normal"],
                    "fitAll": false
                },
                "graphs": {
                    "overview": {
                        "mode": "2d",
                        "modeStates": {
                            "twoD": {
                                "encoding": { "x": { "name": "DIM1", "type": "continuous" } },
                                "multiX": [],
                                "multiY": [],
                                "elements": [
                                    { "kind": "histogram", "enabled": true, "options": { "elementId": "distribution.overview.histogram" } },
                                    { "kind": "line", "enabled": true, "options": { "elementId": "distribution.overview.fittedCurves" } }
                                ],
                                "smootherLambda": 0.4
                            },
                            "threeD": {
                                "encoding": {},
                                "elements": [
                                    { "kind": "scatter3d", "enabled": true }
                                ],
                                "smootherLambda": 0.4
                            },
                            "multivariate": {
                                "columns": [],
                                "chartType": "correlationMatrix",
                                "correlationMethod": "pearson"
                            }
                        },
                        "filters": [],
                        "sampling": { "mode": "full" }
                    },
                    "boxPlot": {
                        "mode": "2d",
                        "modeStates": {
                            "twoD": {
                                "encoding": { "x": { "name": "DIM1", "type": "continuous" } },
                                "multiX": [],
                                "multiY": [],
                                "elements": [
                                    { "kind": "boxplot", "enabled": true, "options": { "elementId": "distribution.boxPlot" } }
                                ],
                                "smootherLambda": 0.4
                            },
                            "threeD": {
                                "encoding": {},
                                "elements": [
                                    { "kind": "scatter3d", "enabled": true }
                                ],
                                "smootherLambda": 0.4
                            },
                            "multivariate": {
                                "columns": [],
                                "chartType": "correlationMatrix",
                                "correlationMethod": "pearson"
                            }
                        },
                        "filters": [],
                        "sampling": { "mode": "full" }
                    },
                    "ecdf": {
                        "mode": "2d",
                        "modeStates": {
                            "twoD": {
                                "encoding": { "x": { "name": "DIM1", "type": "continuous" } },
                                "multiX": [],
                                "multiY": [],
                                "elements": [
                                    { "kind": "line", "enabled": true, "options": { "elementId": "distribution.ecdf" } }
                                ],
                                "smootherLambda": 0.4
                            },
                            "threeD": {
                                "encoding": {},
                                "elements": [
                                    { "kind": "scatter3d", "enabled": true }
                                ],
                                "smootherLambda": 0.4
                            },
                            "multivariate": {
                                "columns": [],
                                "chartType": "correlationMatrix",
                                "correlationMethod": "pearson"
                            }
                        },
                        "filters": [],
                        "sampling": { "mode": "full" }
                    },
                    "normalQuantile": {
                        "mode": "2d",
                        "modeStates": {
                            "twoD": {
                                "encoding": { "x": { "name": "DIM1", "type": "continuous" } },
                                "multiX": [],
                                "multiY": [],
                                "elements": [
                                    { "kind": "points", "enabled": true, "options": { "elementId": "distribution.normalQuantile.points" } },
                                    { "kind": "line", "enabled": true, "options": { "elementId": "distribution.normalQuantile.reference" } },
                                    { "kind": "line", "enabled": true, "options": { "elementId": "distribution.normalQuantile.lower" } },
                                    { "kind": "line", "enabled": true, "options": { "elementId": "distribution.normalQuantile.upper" } }
                                ],
                                "smootherLambda": 0.4
                            },
                            "threeD": {
                                "encoding": {},
                                "elements": [
                                    { "kind": "scatter3d", "enabled": true }
                                ],
                                "smootherLambda": 0.4
                            },
                            "multivariate": {
                                "columns": [],
                                "chartType": "correlationMatrix",
                                "correlationMethod": "pearson"
                            }
                        },
                        "filters": [],
                        "sampling": { "mode": "full" }
                    }
                }
            },
            "presentation": {
                "schemaVersion": 1,
                "layout": "distribution-v1"
            },
            "createdAt": "2026-09-03T00:00:00.000Z",
            "updatedAt": "2026-09-03T00:00:00.000Z"
        })
    }

    fn fit_y_by_x_analysis_doc(id: &str, name: &str) -> Value {
        let distribution = analysis_doc(id, name);
        let graph = distribution["definition"]["graphs"]["overview"].clone();
        json!({
            "schemaVersion": 1,
            "documentType": "analysis",
            "id": id,
            "name": name,
            "analysisKind": "fitYByX",
            "configRevision": 1,
            "source": { "datasetId": "table-1" },
            "definition": {
                "kind": "fitYByX",
                "response": { "name": "Strength", "type": "continuous" },
                "factor": { "name": "Site", "type": "nominal" },
                "personality": "oneway",
                "confidenceLevel": 0.95
            },
            "presentation": {
                "schemaVersion": 1,
                "layout": "fit-y-by-x-v1",
                "graph": graph
            },
            "createdAt": "2026-09-07T00:00:00Z",
            "updatedAt": "2026-09-07T00:00:00Z"
        })
    }

    fn fit_model_analysis_doc(id: &str, name: &str) -> Value {
        json!({
            "schemaVersion": 1,
            "documentType": "analysis",
            "id": id,
            "name": name,
            "analysisKind": "fitModel",
            "configRevision": 1,
            "source": { "datasetId": "table-1" },
            "definition": {
                "kind": "fitModel",
                "response": { "name": "Strength", "type": "continuous" },
                "construct": { "kind": "manual" },
                "terms": [
                    { "kind": "main", "columnNames": ["Temperature"] },
                    { "kind": "power", "columnNames": ["Temperature"], "exponent": 2 }
                ],
                "centeringMethod": "mean",
                "confidenceLevel": 0.95
            },
            "presentation": {
                "schemaVersion": 1,
                "layout": "fit-model-v1"
            },
            "createdAt": "2026-09-08T00:00:00Z",
            "updatedAt": "2026-09-08T00:00:00Z"
        })
    }

    fn hypothesis_test_analysis_doc(id: &str, name: &str) -> Value {
        json!({
            "schemaVersion": 1,
            "documentType": "analysis",
            "id": id,
            "name": name,
            "analysisKind": "hypothesisTest",
            "configRevision": 1,
            "source": { "datasetId": "table-1" },
            "definition": {
                "kind": "hypothesisTest",
                "roles": {
                    "layout": "long",
                    "response": { "name": "Strength", "type": "continuous" },
                    "condition": { "name": "Site", "type": "nominal" },
                    "subject": null
                },
                "studyDesign": "independent",
                "selectionMode": "automatic",
                "manualSelection": null,
                "alternative": "twoSided",
                "alpha": 0.05,
                "confidenceLevel": 0.95,
                "levelOrder": [],
                "referenceLevel": null,
                "postHoc": "automatic",
                "selectorVersion": "1"
            },
            "presentation": {
                "schemaVersion": 1,
                "layout": "hypothesis-test-v1",
                "activeResultTab": "results",
                "collapsedSections": [],
                "graphs": {
                    "showRawData": true,
                    "showIntervals": true,
                    "showDiagnostics": true
                },
                "tableSort": null
            },
            "createdAt": "2026-09-08T00:00:00Z",
            "updatedAt": "2026-09-08T00:00:00Z"
        })
    }

    fn fit_doc_with_source(id: &str, name: &str, source_dataset_id: &str) -> Value {
        let mut fit = fit_doc(id, name);
        fit["sourceDatasetId"] = Value::String(source_dataset_id.to_string());
        fit
    }

    fn tabulate_doc(id: &str, name: &str) -> Value {
        json!({
            "id": id,
            "name": name,
            "sourceDatasetId": "table-1",
            "rowFields": [],
            "columnFields": [],
            "statistics": []
        })
    }

    fn tabulate_doc_with_source(id: &str, name: &str, source_dataset_id: &str) -> Value {
        let mut tabulate = tabulate_doc(id, name);
        tabulate["sourceDatasetId"] = Value::String(source_dataset_id.to_string());
        tabulate
    }

    fn snapshot_doc(id: &str, name: &str) -> Value {
        json!({
            "id": id,
            "name": name,
            "createdAt": "2026-09-01T00:00:00Z",
            "request": {
                "name": "snap-request",
                "datasets": [],
                "graphBuilders": [],
                "fitYByX": [],
                "reports": [],
                "tabulates": [],
                "history": [],
                "folders": [],
                "tableFolders": {},
                "graphFolders": {},
                "fitYByXFolders": {},
                "reportFolders": {},
                "tabulateFolders": {}
            }
        })
    }

    fn report_doc(id: &str, name: &str, markdown: &str) -> Value {
        json!({
            "schemaVersion": 1,
            "id": id,
            "name": name,
            "markdown": markdown,
        })
    }

    fn workflow_doc(id: &str, name: &str, revision: u64) -> workflow_domain::WorkflowDefinition {
        workflow_domain::WorkflowDefinition {
            id: id.to_string(),
            name: name.to_string(),
            description: Some("Saved workflow".to_string()),
            format_version: "1".to_string(),
            revision,
            input_slots: vec![workflow_domain::InputSlot {
                id: "workflow-input-1".to_string(),
                name: "Input".to_string(),
                output_port: workflow_domain::WorkflowPort {
                    id: "workflow-input-1-output".to_string(),
                    name: "output".to_string(),
                    payload_kind: workflow_domain::PortPayloadKind::Table,
                },
                schema_contract: workflow_domain::SchemaContract {
                    schema_fingerprint: "schema-1".to_string(),
                    columns: vec![workflow_domain::SchemaColumnRequirement {
                        name: "x".to_string(),
                        canonical_duckdb_type: "DOUBLE".to_string(),
                        required: true,
                        required_by_operation_ids: vec!["workflow-operation-1".to_string()],
                        required_extras: BTreeMap::new(),
                    }],
                },
                source_document_ref: None,
            }],
            operations: vec![workflow_domain::WorkflowOperationNode {
                id: "workflow-operation-1".to_string(),
                kind: workflow_domain::OperationKind::GraphGeneration,
                schema_version: "1".to_string(),
                configuration: Some(json!({ "sourceDatasetId": "workflow-input-1" })),
                input_ports: vec![workflow_domain::WorkflowPort {
                    id: "graph-input".to_string(),
                    name: "input".to_string(),
                    payload_kind: workflow_domain::PortPayloadKind::Table,
                }],
                output_ports: vec![workflow_domain::WorkflowPort {
                    id: "graph-output".to_string(),
                    name: "output".to_string(),
                    payload_kind: workflow_domain::PortPayloadKind::Graph,
                }],
            }],
            edges: vec![
                workflow_domain::WorkflowEdge {
                    id: "workflow-edge-1".to_string(),
                    kind: workflow_domain::WorkflowEdgeKind::Consumes,
                    source: workflow_domain::WorkflowEndpoint {
                        node_id: "workflow-input-1".to_string(),
                        port_id: "workflow-input-1-output".to_string(),
                    },
                    target: workflow_domain::WorkflowEndpoint {
                        node_id: "workflow-operation-1".to_string(),
                        port_id: "graph-input".to_string(),
                    },
                },
                workflow_domain::WorkflowEdge {
                    id: "workflow-edge-2".to_string(),
                    kind: workflow_domain::WorkflowEdgeKind::Produces,
                    source: workflow_domain::WorkflowEndpoint {
                        node_id: "workflow-operation-1".to_string(),
                        port_id: "graph-output".to_string(),
                    },
                    target: workflow_domain::WorkflowEndpoint {
                        node_id: "workflow-output-1".to_string(),
                        port_id: "workflow-output-1-input".to_string(),
                    },
                },
            ],
            output_declarations: vec![workflow_domain::OutputDeclaration {
                id: "workflow-output-1".to_string(),
                name: "Graph Output".to_string(),
                input_port: workflow_domain::WorkflowPort {
                    id: "workflow-output-1-input".to_string(),
                    name: "input".to_string(),
                    payload_kind: workflow_domain::PortPayloadKind::Graph,
                },
                output_port: workflow_domain::WorkflowPort {
                    id: "workflow-output-1-output".to_string(),
                    name: "output".to_string(),
                    payload_kind: workflow_domain::PortPayloadKind::Graph,
                },
                source_endpoint: workflow_domain::WorkflowEndpoint {
                    node_id: "workflow-operation-1".to_string(),
                    port_id: "graph-output".to_string(),
                },
                artifact_kind: workflow_domain::ArtifactKind::Graph,
            }],
            layout: None,
        }
    }

    fn logical_folder(
        id: &str,
        name: &str,
        parent_folder_id: Option<&str>,
    ) -> workflow_domain::LogicalFolder {
        workflow_domain::LogicalFolder {
            id: id.to_string(),
            name: name.to_string(),
            kind: workflow_domain::LogicalFolderKind::WorkflowRun,
            parent_folder_id: parent_folder_id.map(str::to_string),
        }
    }

    fn workflow_run(
        id: &str,
        workflow_id: &str,
        workflow_revision: u64,
        parent_folder_id: Option<&str>,
    ) -> workflow_domain::WorkflowRun {
        workflow_domain::WorkflowRun {
            id: id.to_string(),
            workflow_id: workflow_id.to_string(),
            workflow_revision,
            status: workflow_domain::WorkflowRunStatus::Pending,
            started_at: Some("2026-09-02T00:00:00Z".to_string()),
            completed_at: None,
            input_bindings: vec![workflow_domain::WorkflowInputBinding {
                slot_id: "workflow-input-1".to_string(),
                table_document_id: "table-1".to_string(),
            }],
            schema_validation_report: None,
            node_results: vec![],
            output_bindings: vec![],
            errors: vec![],
            parent_folder_id: parent_folder_id.map(str::to_string),
            seed: None,
            engine_version: None,
            configuration_hash: None,
            input_fingerprints: vec![],
            output_fingerprints: vec![],
            determinism_baseline_run_id: None,
        }
    }

    #[test]
    fn workflow_manifest_fields_default_cleanly_when_absent() {
        let path = temp_project_path("workflow-defaults");
        let file = std::fs::File::create(&path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let manifest = json!({
            "name": "Compat Project",
            "version": "4.0.0",
            "createdAt": "2026-09-02T00:00:00Z",
            "tables": [],
            "graphs": [],
            "folders": [],
            "fitYByXFiles": [],
            "tabulateFiles": [],
            "snapshotFiles": []
        });
        zip.start_file("manifest.json", opts).unwrap();
        zip.write_all(serde_json::to_vec_pretty(&manifest).unwrap().as_slice())
            .unwrap();
        zip.finish().unwrap();

        let loaded = read_project_file(path.to_str().unwrap()).unwrap();

        assert!(loaded.manifest.workflow_files.is_empty());
        assert!(loaded.manifest.logical_folders.is_empty());
        assert!(loaded.manifest.workflow_runs.is_empty());
        assert!(loaded.workflows.is_empty());

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn workflow_round_trip_persists_indexed_workflow_files_and_run_metadata() {
        let path = temp_project_path("workflow-round-trip");
        let workflow = workflow_doc("workflow-1", "Workflow 1", 3);
        let logical_folders = vec![
            logical_folder("folder-workflow", "Workflow 1", None),
            logical_folder("folder-run", "Run 1", Some("folder-workflow")),
        ];
        let workflow_runs = vec![workflow_run("run-1", "workflow-1", 3, Some("folder-run"))];

        let bundle = build_bundle_with_workflows(
            "Project".to_string(),
            "4.0.0".to_string(),
            "2026-09-02T00:00:00Z".to_string(),
            vec![table_doc("table-1", "Table 1")],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
            vec![workflow.clone()],
            logical_folders.clone(),
            workflow_runs.clone(),
        )
        .unwrap();

        write_project_archive(&bundle, path.to_str().unwrap()).unwrap();
        let loaded = read_project_file(path.to_str().unwrap()).unwrap();

        assert_eq!(loaded.workflows, vec![workflow]);
        assert_eq!(loaded.manifest.logical_folders, logical_folders);
        assert_eq!(loaded.manifest.workflow_runs, workflow_runs);
        assert_eq!(loaded.manifest.workflow_files.len(), 1);
        assert_eq!(loaded.manifest.workflow_files[0].id, "workflow-1");
        assert_eq!(loaded.manifest.workflow_files[0].revision, 3);
        assert_eq!(
            loaded.manifest.workflow_files[0].file,
            "workflow/workflow-1.spwf"
        );

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn read_project_file_rejects_missing_indexed_workflow_entry() {
        let path = temp_project_path("workflow-missing-entry");
        let manifest = json!({
            "name": "Project",
            "version": "4.0.0",
            "createdAt": "now",
            "tables": [],
            "graphs": [],
            "folders": [],
            "fitYByXFiles": [],
            "tabulateFiles": [],
            "snapshotFiles": [],
            "workflowFiles": [
                { "id": "workflow-1", "name": "Workflow 1", "revision": 2, "file": "workflows/workflow-1.json" }
            ],
            "logicalFolders": [],
            "workflowRuns": []
        });

        let file = std::fs::File::create(&path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("manifest.json", opts).unwrap();
        zip.write_all(serde_json::to_vec_pretty(&manifest).unwrap().as_slice())
            .unwrap();
        zip.finish().unwrap();

        let error = match read_project_file(path.to_str().unwrap()) {
            Ok(_) => panic!("expected missing workflow entry read to fail"),
            Err(error) => error,
        };
        assert!(
            matches!(error, AppError::FileIO(message) if message.contains("Missing workflow entry"))
        );

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn read_project_file_rejects_workflow_body_revision_mismatch() {
        let path = temp_project_path("workflow-revision-mismatch");
        let manifest = json!({
            "name": "Project",
            "version": "4.0.0",
            "createdAt": "now",
            "tables": [],
            "graphs": [],
            "folders": [],
            "fitYByXFiles": [],
            "tabulateFiles": [],
            "snapshotFiles": [],
            "workflowFiles": [
                { "id": "workflow-1", "name": "Workflow 1", "revision": 2, "file": "workflows/workflow-1.json" }
            ],
            "logicalFolders": [],
            "workflowRuns": []
        });
        let workflow = workflow_doc("workflow-1", "Workflow 1", 5);

        let file = std::fs::File::create(&path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("manifest.json", opts).unwrap();
        zip.write_all(serde_json::to_vec_pretty(&manifest).unwrap().as_slice())
            .unwrap();
        zip.start_file("workflows/workflow-1.json", opts).unwrap();
        serde_json::to_writer(&mut zip, &workflow).unwrap();
        zip.finish().unwrap();

        let error = match read_project_file(path.to_str().unwrap()) {
            Ok(_) => panic!("expected workflow revision mismatch read to fail"),
            Err(error) => error,
        };
        assert!(
            matches!(error, AppError::FileIO(message) if message.contains("Mismatched workflow revision"))
        );

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn build_bundle_rejects_duplicate_workflow_ids_and_invalid_workflow_folder_refs() {
        let duplicate_workflow_error = match build_bundle_with_workflows(
            "Project".to_string(),
            "4.0.0".to_string(),
            "2026-09-02T00:00:00Z".to_string(),
            vec![table_doc("table-1", "Table 1")],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
            vec![
                workflow_doc("workflow-1", "Workflow 1", 1),
                workflow_doc("workflow-1", "Workflow 1 duplicate", 2),
            ],
            vec![],
            vec![],
        ) {
            Ok(_) => panic!("expected duplicate workflow ids to fail"),
            Err(error) => error,
        };
        assert!(
            matches!(duplicate_workflow_error, AppError::InvalidParam(message) if message.contains("duplicate workflow"))
        );

        let invalid_run_folder_error = match build_bundle_with_workflows(
            "Project".to_string(),
            "4.0.0".to_string(),
            "2026-09-02T00:00:00Z".to_string(),
            vec![table_doc("table-1", "Table 1")],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
            vec![workflow_doc("workflow-1", "Workflow 1", 1)],
            vec![logical_folder("folder-workflow", "Workflow 1", None)],
            vec![workflow_run(
                "run-1",
                "workflow-1",
                1,
                Some("missing-folder"),
            )],
        ) {
            Ok(_) => panic!("expected invalid workflow folder refs to fail"),
            Err(error) => error,
        };
        assert!(
            matches!(invalid_run_folder_error, AppError::InvalidParam(message) if message.contains("missing parent folder") || message.contains("missing workflow") || message.contains("folder"))
        );
    }

    #[test]
    fn build_bundle_allocates_v4_flat_named_paths_and_indexes_docs() {
        let table = table_doc("table-1", "data");
        let graph = graph_doc("graph-id", "data");
        let fit = fit_doc("fit-1", "data");
        let tabulate = tabulate_doc("tab-1", "data");
        let snapshot = snapshot_doc("snap-1", "data");
        let table_folders = HashMap::from([(String::from("table-1"), String::from("Raw/2026"))]);
        let graph_folders = HashMap::from([(String::from("graph-id"), String::from("Reports"))]);
        let fit_folders = HashMap::from([(String::from("fit-1"), String::from("Analyses/Fit"))]);
        let tabulate_folders =
            HashMap::from([(String::from("tab-1"), String::from("Analyses/Tabulate"))]);

        let bundle = build_bundle(
            "Project".into(),
            "4.0.0".into(),
            "now".into(),
            vec![table],
            vec![graph],
            vec![fit],
            vec![],
            vec![tabulate],
            vec!["Raw/2026".into(), "Reports".into(), "Analyses/Fit".into()],
            &table_folders,
            &graph_folders,
            &fit_folders,
            &HashMap::new(),
            &tabulate_folders,
            vec![],
            vec![snapshot],
        )
        .unwrap();

        assert_eq!(bundle.manifest.tables[0].file, "data/data.sptb");
        assert_eq!(bundle.manifest.graphs[0].file, "data/data.spgh");
        assert_eq!(bundle.manifest.fit_y_by_x_files[0].file, "data/data.spf");
        assert_eq!(bundle.manifest.tabulate_files[0].file, "data/data-2.spf");
        assert_eq!(
            bundle.manifest.snapshot_files[0].file,
            "snapshots/data.json"
        );
        assert_eq!(bundle.manifest.table_folders.as_ref(), Some(&table_folders));
        assert_eq!(bundle.manifest.graph_folders.as_ref(), Some(&graph_folders));

        let manifest_json = serde_json::to_value(&bundle.manifest).expect("serialize manifest");
        assert!(manifest_json.get("fitYByX").is_none());
        assert!(manifest_json.get("tabulates").is_none());

        for entry in bundle
            .manifest
            .tables
            .iter()
            .map(|entry| entry.file.as_str())
            .chain(
                bundle
                    .manifest
                    .graphs
                    .iter()
                    .map(|entry| entry.file.as_str()),
            )
            .chain(
                bundle
                    .manifest
                    .fit_y_by_x_files
                    .iter()
                    .map(|entry| entry.file.as_str()),
            )
            .chain(
                bundle
                    .manifest
                    .tabulate_files
                    .iter()
                    .map(|entry| entry.file.as_str()),
            )
            .chain(
                bundle
                    .manifest
                    .snapshot_files
                    .iter()
                    .map(|entry| entry.file.as_str()),
            )
        {
            assert!(!entry.contains("/Raw/"));
            assert!(!entry.contains("/Reports/"));
            assert!(!entry.contains("/Analyses/"));
        }
    }

    #[test]
    fn build_bundle_indexes_v4_data_source_relationships() {
        let mut graph = graph_doc("graph-1", "Graph");
        graph
            .body
            .insert("sourceDatasetId".into(), json!("table-1"));

        let bundle = build_bundle(
            "Project".into(),
            "4.0.0".into(),
            "now".into(),
            vec![table_doc("table-1", "Table")],
            vec![graph],
            vec![fit_doc("fit-1", "Fit")],
            vec![],
            vec![tabulate_doc("tab-1", "Tabulate")],
            vec![],
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        )
        .unwrap();

        let manifest = serde_json::to_value(&bundle.manifest).expect("serialize manifest");
        assert_eq!(
            manifest.get("relationships"),
            Some(&json!([
                {
                    "kind": "dataSource",
                    "source": { "kind": "table", "id": "table-1" },
                    "target": { "kind": "fitYByX", "id": "fit-1" }
                },
                {
                    "kind": "dataSource",
                    "source": { "kind": "table", "id": "table-1" },
                    "target": { "kind": "graph", "id": "graph-1" }
                },
                {
                    "kind": "dataSource",
                    "source": { "kind": "table", "id": "table-1" },
                    "target": { "kind": "tabulate", "id": "tab-1" }
                }
            ]))
        );

        let path = temp_project_path("relationships-round-trip");
        write_project_archive(&bundle, path.to_str().unwrap()).unwrap();
        let loaded = read_project_file(path.to_str().unwrap()).unwrap();
        assert_eq!(loaded.manifest.relationships, bundle.manifest.relationships);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn validate_v4_manifest_rejects_relationships_that_diverge_from_lineage_graph_projection() {
        let bundle = build_bundle(
            "Project".into(),
            "4.0.0".into(),
            "now".into(),
            vec![table_doc("table-1", "Table")],
            vec![
                graph_doc_with_source("graph-a", "Graph A", "table-1"),
                graph_doc_with_source("graph-b", "Graph B", "table-1"),
                graph_doc("graph-c", "Graph C"),
            ],
            vec![],
            vec![],
            vec![],
            vec![],
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        )
        .unwrap();

        assert_eq!(bundle.manifest.relationships.len(), 2);

        let mut stale_manifest = bundle.manifest.clone();
        stale_manifest.relationships[1] =
            data_source_relationship("table-1", ProjectDocumentKind::Graph, "graph-c");
        assert!(validate_manifest_entry_refs(&stale_manifest).is_err());

        let mut missing_manifest = bundle.manifest.clone();
        missing_manifest.relationships.pop();
        assert!(validate_manifest_entry_refs(&missing_manifest).is_err());

        let mut extra_manifest = bundle.manifest.clone();
        extra_manifest.relationships.push(data_source_relationship(
            "table-1",
            ProjectDocumentKind::Graph,
            "graph-c",
        ));
        assert!(validate_manifest_entry_refs(&extra_manifest).is_err());
    }

    #[test]
    fn validate_v4_relationships_rejects_unknown_source() {
        let mut graph = graph_doc("graph-1", "Graph");
        graph
            .body
            .insert("sourceDatasetId".into(), json!("missing-table"));

        let bundle = build_bundle(
            "Project".into(),
            "4.0.0".into(),
            "now".into(),
            vec![table_doc("table-1", "Table")],
            vec![graph],
            vec![],
            vec![],
            vec![],
            vec![],
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        );

        let result = match bundle {
            Err(error) => Err(error),
            Ok(bundle) => validate_manifest_entry_refs(&bundle.manifest),
        };
        assert!(result.is_err());
    }

    #[test]
    fn build_bundle_ignores_blank_data_source_ids() {
        let mut graph = graph_doc("graph-1", "Graph");
        graph.body.insert("sourceDatasetId".into(), json!("   "));

        let bundle = build_bundle(
            "Project".into(),
            "4.0.0".into(),
            "now".into(),
            vec![],
            vec![graph],
            vec![],
            vec![],
            vec![],
            vec![],
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        )
        .unwrap();

        assert!(bundle.manifest.relationships.is_empty());
    }

    #[test]
    fn validate_v4_relationships_rejects_invalid_endpoint_kinds_and_duplicates() {
        let mut bundle = build_bundle(
            "Project".into(),
            "4.0.0".into(),
            "now".into(),
            vec![table_doc("table-1", "Table")],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![snapshot_doc("snap-1", "Snapshot")],
        )
        .unwrap();
        bundle.manifest.relationships = vec![data_source_relationship(
            "table-1",
            ProjectDocumentKind::Snapshot,
            "snap-1",
        )];

        let invalid_kind = validate_manifest_entry_refs(&bundle.manifest);
        assert!(
            matches!(invalid_kind, Err(AppError::FileIO(message)) if message.contains("invalid target kind"))
        );

        bundle.manifest.relationships = vec![
            data_source_relationship("table-1", ProjectDocumentKind::Graph, "graph-1"),
            data_source_relationship("TABLE-1", ProjectDocumentKind::Graph, "GRAPH-1"),
        ];
        bundle.manifest.graphs = vec![GraphEntryRef {
            id: "graph-1".into(),
            name: "Graph".into(),
            file: "data/Graph.spgh".into(),
        }];

        let duplicate = validate_manifest_entry_refs(&bundle.manifest);
        assert!(
            matches!(duplicate, Err(AppError::FileIO(message)) if message.contains("Duplicate project relationship"))
        );
    }

    #[test]
    fn build_bundle_suffixes_case_insensitive_name_collisions_within_extension_namespace() {
        let bundle = build_bundle(
            "Project".into(),
            "4.0.0".into(),
            "now".into(),
            vec![table_doc("table-1", "Data"), table_doc("table-2", "data")],
            vec![graph_doc("graph-1", "DATA"), graph_doc("graph-2", "data")],
            vec![fit_doc("fit-1", "Data"), fit_doc("fit-2", "data")],
            vec![],
            vec![tabulate_doc("tab-1", "DATA")],
            vec![],
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        )
        .unwrap();

        assert_eq!(bundle.manifest.tables[0].file, "data/Data.sptb");
        assert_eq!(bundle.manifest.tables[1].file, "data/data-2.sptb");
        assert_eq!(bundle.manifest.graphs[0].file, "data/DATA.spgh");
        assert_eq!(bundle.manifest.graphs[1].file, "data/data-2.spgh");
        assert_eq!(bundle.manifest.fit_y_by_x_files[0].file, "data/Data.spf");
        assert_eq!(bundle.manifest.fit_y_by_x_files[1].file, "data/data-2.spf");
        assert_eq!(bundle.manifest.tabulate_files[0].file, "data/DATA-3.spf");
    }

    #[test]
    fn build_bundle_rejects_windows_reserved_and_control_character_names() {
        let reserved = build_bundle(
            "Project".into(),
            "4.0.0".into(),
            "now".into(),
            vec![table_doc("table-1", "CON")],
            vec![],
            vec![],
            vec![],
            vec![],
            Vec::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        );
        assert!(matches!(reserved, Err(AppError::FileIO(message)) if message.contains("reserved")));

        let reserved_with_extension = build_bundle(
            "Project".into(),
            "4.0.0".into(),
            "now".into(),
            vec![table_doc("table-1", "CON.txt")],
            vec![],
            vec![],
            vec![],
            vec![],
            Vec::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        );
        assert!(
            matches!(reserved_with_extension, Err(AppError::FileIO(message)) if message.contains("reserved"))
        );

        let reserved_lpt_with_extension = build_bundle(
            "Project".into(),
            "4.0.0".into(),
            "now".into(),
            vec![table_doc("table-1", "LPT9.log")],
            vec![],
            vec![],
            vec![],
            vec![],
            Vec::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        );
        assert!(
            matches!(reserved_lpt_with_extension, Err(AppError::FileIO(message)) if message.contains("reserved"))
        );

        let control = build_bundle(
            "Project".into(),
            "4.0.0".into(),
            "now".into(),
            vec![table_doc("table-1", "bad\u{0007}name")],
            vec![],
            vec![],
            vec![],
            vec![],
            Vec::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        );
        assert!(
            matches!(control, Err(AppError::FileIO(message)) if message.contains("control character"))
        );
    }

    #[test]
    fn build_bundle_rejects_missing_doc_id() {
        let missing_id = build_bundle(
            "Project".into(),
            "4.0.0".into(),
            "now".into(),
            vec![],
            vec![],
            vec![json!({"name": "fit"})],
            vec![],
            vec![],
            Vec::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        );
        assert!(
            matches!(missing_id, Err(AppError::FileIO(message)) if message.contains("fitYByX document is missing required id"))
        );
    }

    #[test]
    fn manifest_round_trip_preserves_empty_folder_maps() {
        let manifest = ProjectManifest {
            graph_builders_new: Vec::new(),
            graph_new_folders: HashMap::new(),
            name: "Project".into(),
            version: "3.0.0".into(),
            created_at: "now".into(),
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
            lineage_graph: workflow_domain::ProjectLineageGraph::default(),
            relationships: vec![],
            dataset_filters: HashMap::new(),
            dataset_generations: None,
            delta_history: None,
            history_timeline: None,
        };

        let json = serde_json::to_vec(&manifest).expect("serialize manifest");
        let round_trip: ProjectManifest =
            serde_json::from_slice(&json).expect("deserialize manifest");

        assert_eq!(round_trip.table_folders, Some(HashMap::new()));
        assert_eq!(round_trip.graph_folders, Some(HashMap::new()));
        assert!(round_trip.fit_y_by_x.is_empty());
        assert!(round_trip.fit_y_by_x_folders.is_empty());
    }

    #[test]
    fn build_graph_docs_strips_standalone_filters() {
        let docs = build_graph_docs(vec![serde_json::json!({
            "id": "graph-a",
            "name": "Graph A",
            "sourceDatasetId": "table-a",
            "filters": [{
                "id": "rule-1",
                "op": "AND",
                "rule": {
                    "kind": "continuous",
                    "field": { "name": "Length", "type": "continuous" },
                    "min": 1.0,
                    "max": 5.0
                }
            }],
            "title": "Preserved"
        })]);

        assert_eq!(docs.len(), 1);
        assert_eq!(
            docs[0].body.get("sourceDatasetId"),
            Some(&serde_json::json!("table-a"))
        );
        assert_eq!(
            docs[0].body.get("title"),
            Some(&serde_json::json!("Preserved"))
        );
        assert!(!docs[0].body.contains_key("filters"));
    }

    #[test]
    fn write_graph_file_strips_standalone_filters() {
        let path = temp_project_path("standalone-graph-filter").with_extension("spgh");
        let mut graph = graph_doc_with_source("graph-a", "Graph A", "table-a");
        graph
            .body
            .insert("filters".to_string(), serde_json::json!([]));

        write_graph_file(&graph, path.to_str().unwrap()).unwrap();
        let persisted = read_graph_file(path.to_str().unwrap()).unwrap();

        assert!(!persisted.body.contains_key("filters"));
        assert_eq!(
            persisted.body.get("sourceDatasetId"),
            Some(&serde_json::json!("table-a"))
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn write_project_archive_strips_standalone_filters() {
        let path = temp_project_path("project-graph-filter");
        let mut graph = graph_doc_with_source("graph-a", "Graph A", "table-a");
        graph
            .body
            .insert("filters".to_string(), serde_json::json!([]));
        let folders = HashMap::new();
        let bundle = build_bundle(
            "Project".to_string(),
            "4.0.0".to_string(),
            "2026-09-14T00:00:00Z".to_string(),
            vec![table_doc("table-a", "Table A")],
            vec![graph],
            vec![],
            vec![],
            vec![],
            vec![],
            &folders,
            &folders,
            &folders,
            &folders,
            &folders,
            vec![],
            vec![],
        )
        .unwrap();

        write_project_archive(&bundle, path.to_str().unwrap()).unwrap();
        let file = std::fs::File::open(&path).unwrap();
        let mut archive = zip::ZipArchive::new(file).unwrap();
        let graph_entry = &bundle.manifest.graphs[0].file;
        let persisted: GraphDoc =
            serde_json::from_reader(archive.by_name(graph_entry).unwrap()).unwrap();

        assert!(!persisted.body.contains_key("filters"));
        assert_eq!(
            persisted.body.get("sourceDatasetId"),
            Some(&serde_json::json!("table-a"))
        );
        drop(archive);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn conflicting_legacy_graph_filters_clear_dataset() {
        let filtered_body = serde_json::json!({
            "sourceDatasetId": "table-a",
            "filters": [{
                "id": "rule-1",
                "op": "AND",
                "rule": {
                    "kind": "continuous",
                    "field": { "name": "Length", "type": "continuous" },
                    "min": 1.0,
                    "max": 5.0
                }
            }]
        });
        let empty_body = serde_json::json!({
            "sourceDatasetId": "table-a",
            "filters": []
        });
        let mut graphs = vec![
            GraphDoc {
                id: "graph-filtered".to_string(),
                name: "Filtered".to_string(),
                version: default_doc_version(),
                body: filtered_body.as_object().unwrap().clone(),
            },
            GraphDoc {
                id: "graph-empty".to_string(),
                name: "Empty".to_string(),
                version: default_doc_version(),
                body: empty_body.as_object().unwrap().clone(),
            },
        ];

        let migrated = migrate_legacy_graph_filters(&HashMap::new(), &mut graphs).unwrap();

        assert_eq!(migrated.conflicts, vec!["table-a"]);
        assert!(!migrated.dataset_filters.contains_key("table-a"));
        assert!(migrated.changed);
        assert!(graphs
            .iter()
            .all(|graph| !graph.body.contains_key("filters")));
    }

    #[test]
    fn legacy_graph_filters_migrate() {
        let rule = serde_json::json!({
            "id": "rule-1",
            "op": "AND",
            "rule": {
                "kind": "categorical",
                "field": {
                    "columnId": "column-build",
                    "name": "Build",
                    "type": "nominal"
                },
                "selected": ["DV", "EV"],
                "exclude": true
            },
            "height": 96.0
        });
        let manifest_rule = serde_json::json!({
            "id": "manifest-rule",
            "op": "OR",
            "rule": {
                "kind": "date",
                "field": { "name": "Created At", "type": "datetime" },
                "start": "2026-09-01T00:00:00Z",
                "end": null
            }
        });
        let manifest_filters = HashMap::from([(
            "table-authoritative".to_string(),
            serde_json::from_value(serde_json::json!([manifest_rule])).unwrap(),
        )]);
        let graph_body = |dataset_id: &str, filters: Value| {
            serde_json::json!({
                "sourceDatasetId": dataset_id,
                "filters": filters
            })
            .as_object()
            .unwrap()
            .clone()
        };
        let mut graphs = vec![
            GraphDoc {
                id: "graph-a-1".to_string(),
                name: "A1".to_string(),
                version: default_doc_version(),
                body: graph_body("table-a", serde_json::json!([rule.clone()])),
            },
            GraphDoc {
                id: "graph-a-2".to_string(),
                name: "A2".to_string(),
                version: default_doc_version(),
                body: graph_body("table-a", serde_json::json!([rule.clone()])),
            },
            GraphDoc {
                id: "graph-b".to_string(),
                name: "B".to_string(),
                version: default_doc_version(),
                body: graph_body("table-b", serde_json::json!([])),
            },
            GraphDoc {
                id: "graph-authoritative".to_string(),
                name: "Authoritative".to_string(),
                version: default_doc_version(),
                body: graph_body("table-authoritative", serde_json::json!([rule])),
            },
        ];

        let migrated = migrate_legacy_graph_filters(&manifest_filters, &mut graphs).unwrap();

        assert_eq!(migrated.dataset_filters["table-a"].len(), 1);
        assert_eq!(
            migrated.dataset_filters["table-authoritative"],
            manifest_filters["table-authoritative"]
        );
        assert!(!migrated.dataset_filters.contains_key("table-b"));
        assert!(migrated.conflicts.is_empty());
        assert!(migrated.changed);
        assert!(graphs
            .iter()
            .all(|graph| !graph.body.contains_key("filters")));
    }

    #[test]
    fn empty_manifest_filter_entry_does_not_override_legacy_filter() {
        let body = serde_json::json!({
            "sourceDatasetId": "table-a",
            "filters": [{
                "id": "rule-1",
                "op": "AND",
                "rule": {
                    "kind": "continuous",
                    "field": { "name": "Length", "type": "continuous" },
                    "min": 1.0,
                    "max": 5.0
                }
            }]
        });
        let mut graphs = vec![GraphDoc {
            id: "graph-a".to_string(),
            name: "Graph A".to_string(),
            version: default_doc_version(),
            body: body.as_object().unwrap().clone(),
        }];
        let manifest_filters = HashMap::from([("table-a".to_string(), vec![])]);

        let migrated = migrate_legacy_graph_filters(&manifest_filters, &mut graphs).unwrap();

        assert_eq!(migrated.dataset_filters["table-a"].len(), 1);
        assert!(migrated.conflicts.is_empty());
        assert!(!graphs[0].body.contains_key("filters"));
    }

    #[test]
    fn source_less_legacy_filters_are_stripped_without_changing_other_graph_fields() {
        let body = serde_json::json!({
            "title": "Preserved",
            "filters": []
        });
        let mut graphs = vec![GraphDoc {
            id: "graph-a".to_string(),
            name: "Graph A".to_string(),
            version: default_doc_version(),
            body: body.as_object().unwrap().clone(),
        }];

        let migrated = migrate_legacy_graph_filters(&HashMap::new(), &mut graphs).unwrap();

        assert!(migrated.dataset_filters.is_empty());
        assert!(migrated.conflicts.is_empty());
        assert!(migrated.changed);
        assert_eq!(
            graphs[0].body.get("title"),
            Some(&serde_json::json!("Preserved"))
        );
        assert!(!graphs[0].body.contains_key("filters"));
    }

    #[test]
    fn malformed_legacy_graph_filters_are_rejected() {
        let body = serde_json::json!({
            "sourceDatasetId": "table-a",
            "filters": { "unexpected": true }
        });
        let mut graphs = vec![GraphDoc {
            id: "graph-a".to_string(),
            name: "Graph A".to_string(),
            version: default_doc_version(),
            body: body.as_object().unwrap().clone(),
        }];

        let error = match migrate_legacy_graph_filters(&HashMap::new(), &mut graphs) {
            Ok(_) => panic!("expected malformed legacy graph filters to fail migration"),
            Err(error) => error,
        };

        assert!(error.to_string().contains("Invalid legacy graph filters"));
    }

    #[test]
    fn invalid_legacy_graph_filters_are_rejected_before_conflict_resolution() {
        let invalid_body = serde_json::json!({
            "sourceDatasetId": "table-a",
            "filters": [{
                "id": "",
                "op": "AND",
                "rule": {
                    "kind": "continuous",
                    "field": { "name": "", "type": "continuous" },
                    "min": 1.0,
                    "max": 5.0
                }
            }]
        });
        let empty_body = serde_json::json!({
            "sourceDatasetId": "table-a",
            "filters": []
        });
        let mut graphs = vec![
            GraphDoc {
                id: "graph-invalid".to_string(),
                name: "Invalid".to_string(),
                version: default_doc_version(),
                body: invalid_body.as_object().unwrap().clone(),
            },
            GraphDoc {
                id: "graph-empty".to_string(),
                name: "Empty".to_string(),
                version: default_doc_version(),
                body: empty_body.as_object().unwrap().clone(),
            },
        ];

        let error = match migrate_legacy_graph_filters(&HashMap::new(), &mut graphs) {
            Ok(_) => panic!("expected invalid legacy graph filters to fail migration"),
            Err(error) => error,
        };

        assert!(error.to_string().contains("rule[0] id is missing"));
    }

    #[test]
    fn dataset_filters_round_trip() {
        let path = temp_project_path("dataset-filters-round-trip");
        let manifest = ProjectManifest {
            graph_builders_new: Vec::new(),
            graph_new_folders: HashMap::new(),
            name: "Project".into(),
            version: "4.0.0".into(),
            created_at: "2026-09-14T00:00:00Z".into(),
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
            lineage_graph: workflow_domain::ProjectLineageGraph::default(),
            relationships: vec![],
            dataset_filters: HashMap::from([(
                "table-1".to_string(),
                vec![
                    ProjectFilterRuleItem {
                        id: "rule-continuous".to_string(),
                        op: ProjectFilterOp::And,
                        rule: ProjectFilterRule::Continuous {
                            field: ProjectFilterField {
                                column_id: None,
                                name: "Length".to_string(),
                                field_type: ProjectFilterFieldType::Continuous,
                            },
                            min: Some(1.0),
                            max: Some(5.0),
                        },
                        height: Some(120.0),
                    },
                    ProjectFilterRuleItem {
                        id: "rule-categorical".to_string(),
                        op: ProjectFilterOp::Or,
                        rule: ProjectFilterRule::Categorical {
                            field: ProjectFilterField {
                                column_id: Some("field-categorical".to_string()),
                                name: "Build".to_string(),
                                field_type: ProjectFilterFieldType::Nominal,
                            },
                            selected: vec!["DV".to_string(), "EV".to_string()],
                            exclude: true,
                        },
                        height: None,
                    },
                    ProjectFilterRuleItem {
                        id: "rule-date".to_string(),
                        op: ProjectFilterOp::And,
                        rule: ProjectFilterRule::Date {
                            field: ProjectFilterField {
                                column_id: Some("field-date".to_string()),
                                name: "Created At".to_string(),
                                field_type: ProjectFilterFieldType::Datetime,
                            },
                            start: Some("2026-09-01T00:00:00Z".to_string()),
                            end: Some("2026-09-14T00:00:00Z".to_string()),
                        },
                        height: Some(88.0),
                    },
                ],
            )]),
            dataset_generations: None,
            delta_history: None,
            history_timeline: None,
        };

        let file = std::fs::File::create(&path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("manifest.json", opts).unwrap();
        zip.write_all(serde_json::to_vec_pretty(&manifest).unwrap().as_slice())
            .unwrap();
        zip.finish().unwrap();

        let encoded = serde_json::to_value(&manifest).unwrap();
        assert_eq!(encoded["datasetFilters"]["table-1"][0]["op"], "AND");
        assert!(encoded["datasetFilters"]["table-1"][0]["rule"]["field"]
            .get("columnId")
            .is_none());
        assert_eq!(
            encoded["datasetFilters"]["table-1"][1]["rule"]["field"]["columnId"],
            "field-categorical"
        );

        let loaded = read_project_file(path.to_str().unwrap()).unwrap();
        assert_eq!(loaded.manifest.dataset_filters, manifest.dataset_filters);

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn manifest_without_dataset_filters_opens_empty() {
        let path = temp_project_path("manifest-without-dataset-filters");
        let manifest = serde_json::json!({
            "name": "Project",
            "version": "4.0.0",
            "createdAt": "2026-09-14T00:00:00Z",
            "tables": [],
            "graphs": [],
            "folders": [],
            "fitYByXFiles": [],
            "tabulateFiles": [],
            "snapshotFiles": []
        });

        let file = std::fs::File::create(&path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("manifest.json", opts).unwrap();
        zip.write_all(serde_json::to_vec_pretty(&manifest).unwrap().as_slice())
            .unwrap();
        zip.finish().unwrap();

        let loaded = read_project_file(path.to_str().unwrap()).unwrap();
        assert!(loaded.manifest.dataset_filters.is_empty());

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn invalid_dataset_filters_are_rejected() {
        let path = temp_project_path("invalid-dataset-filters");
        let manifest = serde_json::json!({
            "name": "Project",
            "version": "4.0.0",
            "createdAt": "2026-09-14T00:00:00Z",
            "tables": [],
            "graphs": [],
            "folders": [],
            "datasetFilters": {
                "": [
                    {
                        "id": "",
                        "op": "AND",
                        "rule": {
                            "kind": "continuous",
                            "field": {
                                "columnId": "",
                                "name": "",
                                "type": "continuous"
                            },
                            "min": 1.0,
                            "max": 5.0
                        },
                        "height": 0
                    }
                ]
            },
            "fitYByXFiles": [],
            "tabulateFiles": [],
            "snapshotFiles": []
        });

        let file = std::fs::File::create(&path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("manifest.json", opts).unwrap();
        zip.write_all(serde_json::to_vec_pretty(&manifest).unwrap().as_slice())
            .unwrap();
        zip.finish().unwrap();

        let error = match read_project_file(path.to_str().unwrap()) {
            Ok(_) => panic!("expected invalid dataset filters to fail open"),
            Err(error) => error,
        };
        assert!(matches!(error, AppError::FileIO(message) if message.contains("dataset")));

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn report_round_trip_preserves_markdown_and_folder_map() {
        let path = temp_project_path("report-round-trip");
        let report = report_doc("report-1", "Report 1", "# Hello report");
        let report_folders = HashMap::from([(String::from("report-1"), String::from("Reports"))]);

        let bundle = build_bundle(
            "Project".to_string(),
            "4.0.0".to_string(),
            "2026-09-01T00:00:00Z".to_string(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            vec![report.clone()],
            Vec::new(),
            vec!["Reports".to_string()],
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &report_folders,
            &HashMap::new(),
            Vec::new(),
            Vec::new(),
        )
        .unwrap();

        write_project_archive(&bundle, path.to_str().unwrap()).unwrap();
        let loaded = read_project_file(path.to_str().unwrap()).unwrap();

        assert_eq!(loaded.manifest.report_files.len(), 1);
        assert_eq!(loaded.manifest.report_files[0].file, "data/Report 1.sprp");
        assert_eq!(loaded.manifest.report_files[0].kind, DocumentKind::Report);
        assert_eq!(loaded.manifest.report_folders, report_folders);
        assert_eq!(loaded.reports, vec![report]);

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn report_missing_manifest_fields_default_cleanly() {
        let path = temp_project_path("report-defaults");
        let file = std::fs::File::create(&path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let manifest = json!({
            "name": "Compat Project",
            "version": "2.0.0",
            "createdAt": "2026-08-14T00:00:00Z",
            "tables": [],
            "graphs": [],
            "folders": [],
        });
        let manifest_bytes = serde_json::to_vec_pretty(&manifest).unwrap();
        zip.start_file("manifest.json", opts).unwrap();
        zip.write_all(&manifest_bytes).unwrap();
        zip.finish().unwrap();

        let loaded = read_project_file(path.to_str().unwrap()).unwrap();

        assert!(loaded.manifest.report_files.is_empty());
        assert!(loaded.manifest.report_folders.is_empty());
        assert!(loaded.reports.is_empty());

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn analysis_document_round_trip_requires_v4_analysis_entries_and_definition_only_body() {
        let path = temp_project_path("analysis-round-trip");
        let analysis = analysis_doc("analysis-1", "DIM1 Analysis");
        let folders = HashMap::from([("analysis-1".to_string(), "Analyses/Sample".to_string())]);

        let bundle = super::build_bundle_with_workflows(
            "Project".to_string(),
            "4.0.0".to_string(),
            "2026-09-03T00:00:00.000Z".to_string(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            vec![analysis.clone()],
            Vec::new(),
            vec!["Analyses".to_string(), "Analyses/Sample".to_string()],
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &folders,
            &HashMap::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
        )
        .unwrap();

        write_project_archive(&bundle, path.to_str().unwrap()).unwrap();
        let loaded = read_project_file(path.to_str().unwrap()).unwrap();

        assert_eq!(loaded.manifest.analyses.len(), 1);
        assert_eq!(
            loaded.manifest.analyses[0].file,
            "analyses/DIM1 Analysis.span"
        );
        assert_eq!(loaded.manifest.analyses[0].kind, DocumentKind::Analysis);
        assert_eq!(loaded.manifest.analysis_folders, folders);
        assert_eq!(loaded.analyses.len(), 1);
        assert_eq!(loaded.analyses[0], analysis);

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn independent_hypothesis_test_with_subject_round_trips_through_project_archive() {
        let path = temp_project_path("independent-hypothesis-subject");
        let mut analysis = hypothesis_test_analysis_doc("hypothesis-1", "Strength by Site");
        analysis["definition"]["roles"]["subject"] = json!({
            "name": "Part",
            "type": "id"
        });

        let bundle = super::build_bundle_with_workflows(
            "Project".to_string(),
            "4.0.0".to_string(),
            "2026-09-15T00:00:00.000Z".to_string(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            vec![analysis.clone()],
            Vec::new(),
            Vec::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
        )
        .expect("independent hypothesis test with optional subject should build");

        write_project_archive(&bundle, path.to_str().unwrap()).unwrap();
        let loaded = read_project_file(path.to_str().unwrap()).unwrap();

        assert_eq!(loaded.analyses, vec![analysis]);

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn fit_y_by_x_analysis_save_writes_span_without_legacy_spf() {
        let path = temp_project_path("fit-y-by-x-analysis-only");
        let analysis = fit_y_by_x_analysis_doc("fit-1", "Strength by Site");
        let bundle = super::build_bundle_with_workflows(
            "Project".to_string(),
            "4.0.0".to_string(),
            "2026-09-07T00:00:00Z".to_string(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            vec![analysis],
            Vec::new(),
            Vec::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
        )
        .unwrap();

        write_project_archive(&bundle, path.to_str().unwrap()).unwrap();
        let file = std::fs::File::open(&path).unwrap();
        let mut zip = zip::ZipArchive::new(file).unwrap();
        let entries = (0..zip.len())
            .map(|index| zip.by_index(index).unwrap().name().to_string())
            .collect::<Vec<_>>();

        assert!(entries
            .iter()
            .any(|entry| entry == "analyses/Strength by Site.span"));
        assert!(entries.iter().all(|entry| !entry.ends_with(".spf")));
        assert!(bundle.manifest.fit_y_by_x_files.is_empty());
        assert!(bundle.fit_y_by_x.is_empty());

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn analysis_kind_manifest_matches_validator_contracts() {
        let manifest: Value =
            serde_json::from_str(include_str!("../../../contracts/analysis/kinds.v1.json"))
                .expect("parse Analysis kind manifest");
        assert_eq!(
            manifest.get("schemaVersion").and_then(Value::as_i64),
            Some(1)
        );

        let kinds = manifest
            .get("kinds")
            .and_then(Value::as_array)
            .expect("Analysis kind manifest kinds");
        assert_eq!(kinds.len(), ANALYSIS_VALIDATOR_CONTRACTS.len());

        for (entry, contract) in kinds.iter().zip(ANALYSIS_VALIDATOR_CONTRACTS) {
            let entry = entry.as_object().expect("Analysis kind manifest entry");
            assert_eq!(entry.len(), 4);
            assert_eq!(
                entry.get("analysisKind").and_then(Value::as_str),
                Some(contract.analysis_kind)
            );
            assert_eq!(
                entry.get("documentSchemaVersion").and_then(Value::as_i64),
                Some(contract.document_schema_version)
            );
            assert_eq!(
                entry.get("definitionKind").and_then(Value::as_str),
                Some(contract.definition_kind)
            );

            let presentation = entry
                .get("presentation")
                .and_then(Value::as_object)
                .expect("Analysis kind presentation contract");
            assert_eq!(presentation.len(), 2);
            assert_eq!(
                presentation.get("schemaVersion").and_then(Value::as_i64),
                Some(contract.presentation_schema_version)
            );
            assert_eq!(
                presentation.get("layout").and_then(Value::as_str),
                Some(contract.presentation_layout)
            );
        }

    }

    #[test]
    fn process_capability_presentation_accepts_legacy_and_validates_launcher() {
        for presentation in [
            json!({"schemaVersion":1,"layout":"distribution-v1"}),
            json!({"schemaVersion":1,"layout":"distribution-v1","launcher":"processCapability"}),
        ] {
            validate_distribution_analysis_presentation(presentation.as_object().unwrap(), "capability").unwrap();
        }
        for launcher in [json!("invalid"), json!(null), json!(1), json!(true)] {
            let presentation = json!({"schemaVersion":1,"layout":"distribution-v1","launcher":launcher});
            assert!(validate_distribution_analysis_presentation(presentation.as_object().unwrap(), "capability").is_err());
        }
    }

    #[test]
    fn process_capability_archive_round_trip_preserves_focused_launcher() {
        let mut analysis = analysis_doc("capability-1", "Process Capability");
        analysis["presentation"]["launcher"] = json!("processCapability");
        let bundle = super::build_bundle_with_workflows(
            "Capability".into(), "4.0.0".into(), "2026-12-08T00:00:00Z".into(),
            Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(),
            vec![analysis.clone()], Vec::new(), Vec::new(),
            &HashMap::new(), &HashMap::new(), &HashMap::new(), &HashMap::new(),
            &HashMap::new(), &HashMap::new(), &HashMap::new(),
            Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(),
        ).unwrap();
        let path = temp_project_path("process-capability-round-trip");
        write_project_archive(&bundle, path.to_str().unwrap()).unwrap();
        let reopened = read_project_file(path.to_str().unwrap()).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(reopened.analyses, vec![analysis]);
    }

    #[test]
    fn process_screening_archive_round_trip_and_definition_validation() {
        let analysis = json!({
            "schemaVersion":1,"documentType":"analysis","analysisKind":"processScreening","id":"screen-1","name":"Screen",
            "configRevision":2,"source":{"datasetId":"fixture"},
            "definition":{"kind":"processScreening","responses":[{"name":"Length","type":"continuous"}],"order":null},
            "presentation":{"schemaVersion":1,"layout":"process-screening-v1"},
            "createdAt":"2026-12-09T00:00:00Z","updatedAt":"2026-12-09T00:00:00Z"
        });
        validate_analysis_value(&analysis, "synthetic screening").unwrap();
        for (key, value) in [
            ("kind", json!("controlChart")), ("result", json!({})), ("responses", json!([])),
            ("responses", json!([{"name":"Length","type":"nominal"}])),
            ("order", json!({"name":"Length","type":"continuous"})),
        ] {
            let mut bad = analysis.clone();
            bad["definition"][key] = value;
            assert!(validate_analysis_value(&bad, "invalid screening").is_err(), "{key}");
        }
        let mut bad = analysis.clone();
        bad["presentation"]["result"] = json!({});
        assert!(validate_analysis_value(&bad, "computed screening").is_err());
        let bundle = super::build_bundle_with_workflows(
            "Screening".into(), "4.0.0".into(), "2026-12-09T00:00:00Z".into(),
            Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), vec![analysis.clone()],
            Vec::new(), Vec::new(), &HashMap::new(), &HashMap::new(), &HashMap::new(),
            &HashMap::new(), &HashMap::new(), &HashMap::new(), &HashMap::new(),
            Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(),
        ).unwrap();
        let path = std::env::temp_dir().join(format!("screening-{}.spprj", uuid::Uuid::new_v4()));
        write_project_archive(&bundle, path.to_str().unwrap()).unwrap();
        let reopened = read_project_file(path.to_str().unwrap()).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(reopened.analyses, vec![analysis]);
    }

    #[test]
    fn partial_least_squares_archive_round_trip_and_definition_validation() {
        let analysis = json!({
            "schemaVersion":1,"documentType":"analysis","analysisKind":"partialLeastSquares","id":"corr","name":"Association",
            "configRevision":2,"source":{"datasetId":"measurements"},
            "definition":{"kind":"partialLeastSquares","algorithm":"nipals",
                "predictors":[{"name":"A","columnId":"a","type":"continuous"}],
                "responses":[{"name":"B","columnId":"b","type":"continuous"}],
                "scaleX":true,"scaleY":true,"components":{"type":"fixed","count":1},"validation":{"type":"none"}},
            "presentation":{"schemaVersion":1,"layout":"partial-least-squares-v1"},
            "createdAt":"2026-12-11T00:00:00Z","updatedAt":"2026-12-11T00:00:00Z"
        });
        validate_analysis_value(&analysis, "pls").unwrap();
        for (key, value) in [("algorithm", json!("invalid")), ("result", json!({})), ("components", json!({"type":"fixed","count":3}))] {
            let mut invalid = analysis.clone();
            invalid["definition"][key] = value;
            assert!(validate_analysis_value(&invalid, "invalid").is_err());
        }
        let line = "{{sp-embed kind=\"partialLeastSquares\" id=\"corr\"}}";
        assert_eq!(parse_report_embed_line(line).unwrap().kind, ProjectDocumentKind::Analysis);
        let report = report_doc("report-corr", "Association", line);
        let bundle = super::build_bundle_with_workflows(
            "PartialLeastSquares".into(), "4.0.0".into(), "2026-12-11T00:00:00Z".into(),
            Vec::new(), Vec::new(), Vec::new(), vec![report.clone()], Vec::new(), vec![analysis.clone()],
            Vec::new(), Vec::new(), &HashMap::new(), &HashMap::new(), &HashMap::new(),
            &HashMap::new(), &HashMap::new(), &HashMap::new(), &HashMap::new(),
            Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(),
        ).unwrap();
        let path = std::env::temp_dir().join(format!("corr-{}.spprj", uuid::Uuid::new_v4()));
        write_project_archive(&bundle, path.to_str().unwrap()).unwrap();
        let reopened = read_project_file(path.to_str().unwrap()).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(reopened.analyses, vec![analysis]);
        assert_eq!(reopened.reports, vec![report]);
    }

    #[test]
    fn discriminant_archive_round_trip_and_definition_validation() {
        let analysis = json!({
            "schemaVersion":1,"documentType":"analysis","analysisKind":"discriminant","id":"corr","name":"Association",
            "configRevision":2,"source":{"datasetId":"measurements"},
            "definition":{"kind":"discriminant","predictors":[{"name":"A","columnId":"a","type":"continuous"}],
                "group":{"name":"B","columnId":"b","type":"nominal"},
                "method":"lda","priors":{"type":"equal"},"validation":{"type":"leaveOneOut"}},
            "presentation":{"schemaVersion":1,"layout":"discriminant-v1"},
            "createdAt":"2026-12-11T00:00:00Z","updatedAt":"2026-12-11T00:00:00Z"
        });
        validate_analysis_value(&analysis, "discriminant").unwrap();
        for (key, value) in [("method", json!("invalid")), ("result", json!({})), ("priors", json!({"type":"custom","probabilitiesByGroup":{"a":0.9,"b":0.4}}))] {
            let mut invalid = analysis.clone();
            invalid["definition"][key] = value;
            assert!(validate_analysis_value(&invalid, "invalid").is_err());
        }
        let line = "{{sp-embed kind=\"discriminant\" id=\"corr\"}}";
        assert_eq!(parse_report_embed_line(line).unwrap().kind, ProjectDocumentKind::Analysis);
        let report = report_doc("report-corr", "Association", line);
        let bundle = super::build_bundle_with_workflows(
            "Discriminant".into(), "4.0.0".into(), "2026-12-11T00:00:00Z".into(),
            Vec::new(), Vec::new(), Vec::new(), vec![report.clone()], Vec::new(), vec![analysis.clone()],
            Vec::new(), Vec::new(), &HashMap::new(), &HashMap::new(), &HashMap::new(),
            &HashMap::new(), &HashMap::new(), &HashMap::new(), &HashMap::new(),
            Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(),
        ).unwrap();
        let path = std::env::temp_dir().join(format!("corr-{}.spprj", uuid::Uuid::new_v4()));
        write_project_archive(&bundle, path.to_str().unwrap()).unwrap();
        let reopened = read_project_file(path.to_str().unwrap()).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(reopened.analyses, vec![analysis]);
        assert_eq!(reopened.reports, vec![report]);
    }

    #[test]
    fn factor_analysis_archive_round_trip_and_definition_validation() {
        let analysis = json!({
            "schemaVersion":1,"documentType":"analysis","analysisKind":"factorAnalysis","id":"corr","name":"Association",
            "configRevision":2,"source":{"datasetId":"measurements"},
            "definition":{"kind":"factorAnalysis","variables":[
                {"name":"A","columnId":"a","type":"continuous"},{"name":"B","columnId":"b","type":"continuous"},
                {"name":"C","columnId":"c","type":"continuous"}],
                "extraction":"maximumLikelihood","rotation":"varimax","factorCount":1},
            "presentation":{"schemaVersion":1,"layout":"factor-analysis-v1"},
            "createdAt":"2026-12-11T00:00:00Z","updatedAt":"2026-12-11T00:00:00Z"
        });
        validate_analysis_value(&analysis, "factor").unwrap();
        for (key, value) in [("rotation", json!("invalid")), ("result", json!({})), ("factorCount", json!(2))] {
            let mut invalid = analysis.clone();
            invalid["definition"][key] = value;
            assert!(validate_analysis_value(&invalid, "invalid").is_err());
        }
        let line = "{{sp-embed kind=\"factorAnalysis\" id=\"corr\"}}";
        assert_eq!(parse_report_embed_line(line).unwrap().kind, ProjectDocumentKind::Analysis);
        let report = report_doc("report-corr", "Association", line);
        let bundle = super::build_bundle_with_workflows(
            "FactorAnalysis".into(), "4.0.0".into(), "2026-12-11T00:00:00Z".into(),
            Vec::new(), Vec::new(), Vec::new(), vec![report.clone()], Vec::new(), vec![analysis.clone()],
            Vec::new(), Vec::new(), &HashMap::new(), &HashMap::new(), &HashMap::new(),
            &HashMap::new(), &HashMap::new(), &HashMap::new(), &HashMap::new(),
            Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(),
        ).unwrap();
        let path = std::env::temp_dir().join(format!("corr-{}.spprj", uuid::Uuid::new_v4()));
        write_project_archive(&bundle, path.to_str().unwrap()).unwrap();
        let reopened = read_project_file(path.to_str().unwrap()).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(reopened.analyses, vec![analysis]);
        assert_eq!(reopened.reports, vec![report]);
    }

    #[test]
    fn principal_components_archive_round_trip_and_definition_validation() {
        let analysis = json!({
            "schemaVersion":1,"documentType":"analysis","analysisKind":"principalComponents","id":"corr","name":"Association",
            "configRevision":2,"source":{"datasetId":"measurements"},
            "definition":{"kind":"principalComponents","variables":[
                {"name":"A","columnId":"a","type":"continuous"},{"name":"B","columnId":"b","type":"continuous"}],
                "basis":"covariance","retention":{"type":"count","count":1}},
            "presentation":{"schemaVersion":1,"layout":"principal-components-v1"},
            "createdAt":"2026-12-11T00:00:00Z","updatedAt":"2026-12-11T00:00:00Z"
        });
        validate_analysis_value(&analysis, "pca").unwrap();
        for (key, value) in [("basis", json!("invalid")), ("result", json!({})), ("retention", json!({"type":"count","count":3}))] {
            let mut invalid = analysis.clone();
            invalid["definition"][key] = value;
            assert!(validate_analysis_value(&invalid, "invalid").is_err());
        }
        let line = "{{sp-embed kind=\"principalComponents\" id=\"corr\"}}";
        assert_eq!(parse_report_embed_line(line).unwrap().kind, ProjectDocumentKind::Analysis);
        let report = report_doc("report-corr", "Association", line);
        let bundle = super::build_bundle_with_workflows(
            "PrincipalComponents".into(), "4.0.0".into(), "2026-12-11T00:00:00Z".into(),
            Vec::new(), Vec::new(), Vec::new(), vec![report.clone()], Vec::new(), vec![analysis.clone()],
            Vec::new(), Vec::new(), &HashMap::new(), &HashMap::new(), &HashMap::new(),
            &HashMap::new(), &HashMap::new(), &HashMap::new(), &HashMap::new(),
            Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(),
        ).unwrap();
        let path = std::env::temp_dir().join(format!("corr-{}.spprj", uuid::Uuid::new_v4()));
        write_project_archive(&bundle, path.to_str().unwrap()).unwrap();
        let reopened = read_project_file(path.to_str().unwrap()).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(reopened.analyses, vec![analysis]);
        assert_eq!(reopened.reports, vec![report]);
    }

    #[test]
    fn multivariate_correlation_archive_round_trip_and_definition_validation() {
        let analysis = json!({
            "schemaVersion":1,"documentType":"analysis","analysisKind":"multivariateCorrelation","id":"corr","name":"Association",
            "configRevision":2,"source":{"datasetId":"measurements"},
            "definition":{"kind":"multivariateCorrelation","variables":[
                {"name":"A","columnId":"a","type":"continuous"},{"name":"B","columnId":"b","type":"continuous"}],
                "method":"kendall","missingPolicy":"listwise","pAdjustment":"holm","confidenceLevel":0.95},
            "presentation":{"schemaVersion":1,"layout":"multivariate-correlation-v1"},
            "createdAt":"2026-12-11T00:00:00Z","updatedAt":"2026-12-11T00:00:00Z"
        });
        validate_analysis_value(&analysis, "correlation").unwrap();
        for (key, value) in [("method", json!("invalid")), ("result", json!({})), ("confidenceLevel", json!(1))] {
            let mut invalid = analysis.clone();
            invalid["definition"][key] = value;
            assert!(validate_analysis_value(&invalid, "invalid").is_err());
        }
        let line = "{{sp-embed kind=\"multivariateCorrelation\" id=\"corr\"}}";
        assert_eq!(parse_report_embed_line(line).unwrap().kind, ProjectDocumentKind::Analysis);
        let report = report_doc("report-corr", "Association", line);
        let bundle = super::build_bundle_with_workflows(
            "Correlation".into(), "4.0.0".into(), "2026-12-11T00:00:00Z".into(),
            Vec::new(), Vec::new(), Vec::new(), vec![report.clone()], Vec::new(), vec![analysis.clone()],
            Vec::new(), Vec::new(), &HashMap::new(), &HashMap::new(), &HashMap::new(),
            &HashMap::new(), &HashMap::new(), &HashMap::new(), &HashMap::new(),
            Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(),
        ).unwrap();
        let path = std::env::temp_dir().join(format!("corr-{}.spprj", uuid::Uuid::new_v4()));
        write_project_archive(&bundle, path.to_str().unwrap()).unwrap();
        let reopened = read_project_file(path.to_str().unwrap()).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(reopened.analyses, vec![analysis]);
        assert_eq!(reopened.reports, vec![report]);
    }

    #[test]
    fn oc_curve_archive_round_trip_and_definition_validation() {
        let analysis = json!({
            "schemaVersion":1,"documentType":"analysis","analysisKind":"ocCurve","id":"oc-1","name":"Sampling",
            "configRevision":2,"source":{"datasetId":"empty-context"},
            "definition":{"kind":"ocCurve","model":{"type":"binomial"},
                "plans":[{"id":"a","name":"A","sampleSize":50,"acceptanceNumber":1}],
                "plotRange":{"lowerPercent":0,"upperPercent":10},"evaluationPoints":[],"riskPoints":null},
            "presentation":{"schemaVersion":1,"layout":"oc-curve-v1"},
            "createdAt":"2026-12-11T00:00:00Z","updatedAt":"2026-12-11T00:00:00Z"
        });
        validate_analysis_value(&analysis, "OC fixture").unwrap();
        let mut finite = analysis.clone();
        finite["definition"]["model"] = json!({"type":"hypergeometric","lotSize":1000});
        finite["definition"]["evaluationPoints"] = json!([{"kind":"lotCount","value":10}]);
        validate_analysis_value(&finite, "finite OC").unwrap();
        for (key, value) in [
            ("kind", json!("pareto")), ("result", json!({})),
            ("model", json!({"type":"binomial","lotSize":1000})),
            ("model", json!({"type":"hypergeometric","lotSize":1_000_001})),
            ("evaluationPoints", json!([{"kind":"lotCount","value":1}])),
            ("plans", json!([{"id":"a","name":"A","sampleSize":2,"acceptanceNumber":3}])),
            ("plans", json!([{"id":"a","name":"A","sampleSize":1.5,"acceptanceNumber":0}])),
        ] {
            let mut bad = analysis.clone();
            bad["definition"][key] = value;
            assert!(validate_analysis_value(&bad, "invalid OC").is_err(), "{key}");
        }
        let mut bad = analysis.clone();
        bad["definition"].as_object_mut().unwrap().remove("riskPoints");
        assert!(validate_analysis_value(&bad, "missing OC nullable input").is_err());
        for (key, value) in [("layout", json!("pareto-v1")), ("result", json!({}))] {
            let mut bad = analysis.clone();
            bad["presentation"][key] = value;
            assert!(validate_analysis_value(&bad, "invalid OC presentation").is_err());
        }
        let report = report_doc("report-oc", "Sampling", "{{sp-embed kind=\"ocCurve\" id=\"oc-1\"}}");
        let bundle = super::build_bundle_with_workflows(
            "OC Curves".into(), "4.0.0".into(), "2026-12-11T00:00:00Z".into(),
            Vec::new(), Vec::new(), Vec::new(), vec![report.clone()], Vec::new(), vec![analysis.clone()],
            Vec::new(), Vec::new(), &HashMap::new(), &HashMap::new(), &HashMap::new(),
            &HashMap::new(), &HashMap::new(), &HashMap::new(), &HashMap::new(),
            Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(),
        ).unwrap();
        let path = std::env::temp_dir().join(format!("oc-{}.spprj", uuid::Uuid::new_v4()));
        write_project_archive(&bundle, path.to_str().unwrap()).unwrap();
        let reopened = read_project_file(path.to_str().unwrap()).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(reopened.analyses, vec![analysis]);
        assert_eq!(reopened.reports, vec![report]);
        assert_eq!(parse_report_embed_line("{{sp-embed kind=\"ocCurve\" id=\"oc-1\"}}").unwrap().kind, ProjectDocumentKind::Analysis);
    }

    #[test]
    fn pareto_archive_round_trip_and_definition_validation() {
        let analysis = json!({
            "schemaVersion":1,"documentType":"analysis","analysisKind":"pareto","id":"pareto-1","name":"Defects",
            "configRevision":2,"source":{"datasetId":"fixture"},
            "definition":{"kind":"pareto","category":{"name":"Defect","type":"nominal"},
                "frequency":{"name":"Count","type":"continuous"}},
            "presentation":{"schemaVersion":1,"layout":"pareto-v1"},
            "createdAt":"2026-12-07T00:00:00Z","updatedAt":"2026-12-07T00:00:00Z"
        });
        validate_analysis_value(&analysis, "Pareto fixture").unwrap();
        let mut raw = analysis.clone();
        raw["definition"]["frequency"] = Value::Null;
        validate_analysis_value(&raw, "raw Pareto").unwrap();
        for (key, value) in [
            ("kind", json!("controlChart")), ("result", json!({})),
            ("category", json!({"name":"Defect","type":"continuous"})),
            ("frequency", json!({"name":"Defect","type":"continuous"})),
            ("category", json!({"name":" ","type":"nominal"})),
            ("frequency", json!({"name":"Count","type":"nominal"})),
        ] {
            let mut bad = analysis.clone();
            bad["definition"][key] = value;
            assert!(validate_analysis_value(&bad, "invalid Pareto").is_err(), "{key}");
        }
        for (key, value) in [("layout", json!("msa-v1")), ("result", json!({}))] {
            let mut bad = analysis.clone();
            bad["presentation"][key] = value;
            assert!(validate_analysis_value(&bad, "invalid Pareto presentation").is_err());
        }
        let report = report_doc("report-1", "Priorities", "{{sp-embed kind=\"pareto\" id=\"pareto-1\"}}");
        let bundle = super::build_bundle_with_workflows(
            "Pareto".into(), "4.0.0".into(), "2026-12-07T00:00:00Z".into(),
            Vec::new(), Vec::new(), Vec::new(), vec![report.clone()], Vec::new(), vec![analysis.clone()],
            Vec::new(), Vec::new(), &HashMap::new(), &HashMap::new(), &HashMap::new(),
            &HashMap::new(), &HashMap::new(), &HashMap::new(), &HashMap::new(),
            Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(),
        ).unwrap();
        let path = std::env::temp_dir().join(format!("pareto-{}.spprj", uuid::Uuid::new_v4()));
        write_project_archive(&bundle, path.to_str().unwrap()).unwrap();
        let reopened = read_project_file(path.to_str().unwrap()).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(reopened.analyses, vec![analysis]);
        assert_eq!(reopened.reports, vec![report]);
        assert_eq!(parse_report_embed_line("{{sp-embed kind=\"pareto\" id=\"pareto-1\"}}").unwrap().kind, ProjectDocumentKind::Analysis);
    }

    #[test]
    fn control_chart_archive_round_trip_and_definition_validation() {
        let analysis = json!({
            "schemaVersion":1,"documentType":"analysis","analysisKind":"controlChart","id":"spc-1","name":"SPC",
            "configRevision":1,"source":{"datasetId":"fixture"},
            "definition":{"kind":"controlChart","chartType":"imr","response":{"name":"Measurement","type":"continuous"},
                "subgroup":null,"order":null,"sampleSizeColumn":null,"sampleSize":10},
            "presentation":{"schemaVersion":1,"layout":"control-chart-v1"},
            "createdAt":"2026-12-07T00:00:00Z","updatedAt":"2026-12-07T00:00:00Z"
        });
        validate_analysis_value(&analysis,"control-chart fixture").unwrap();
        for chart in ["imr","xbarR","xbarS","run","p","np","c","u"] {
            let mut item=analysis.clone();
            item["definition"]["chartType"]=json!(chart);
            if matches!(chart,"xbarR"|"xbarS") {
                item["definition"]["subgroup"]=json!({"name":"Group","type":"nominal"});
            }
            validate_analysis_value(&item,"control-chart type").unwrap();
        }
        let legacy: crate::models::control_chart::ControlChartDefinition =
            serde_json::from_value(analysis["definition"].clone()).unwrap();
        assert!(serde_json::to_value(legacy).unwrap().get("memory").is_none());
        let mut analyses = vec![analysis.clone()];
        let mut shared = analysis.clone();
        shared["id"] = json!("shared-xbar");
        shared["name"] = json!("Shared X-bar diagnostics");
        shared["definition"]["chartType"] = json!("xbarR");
        shared["definition"]["subgroup"] = json!({"name":"Group","type":"nominal"});
        shared["definition"]["spc"] = json!({
            "rules":["beyond3","run9","trend6"],"measurement":"Diameter","units":"mm","source":"Synthetic",
            "lsl":null,"usl":null,"metadata":[{"name":"Lot","type":"nominal"}],"showNavigator":false
        });
        validate_analysis_value(&shared, "shared X-bar settings").unwrap();
        for (key, value) in [("lsl", json!(1)), ("rules", json!(["run9","run9"])),
            ("rules", json!(["notARule"])), ("result", json!({}))] {
            let mut bad = shared.clone();
            bad["definition"]["spc"][key] = value;
            assert!(validate_analysis_value(&bad, "invalid shared settings").is_err());
        }
        let mut conflict = analysis.clone();
        conflict["definition"]["imr"] = shared["definition"]["spc"].clone();
        conflict["definition"]["spc"] = shared["definition"]["spc"].clone();
        assert!(validate_analysis_value(&conflict, "conflicting settings").is_err());
        let mut unsupported = shared.clone();
        unsupported["definition"]["chartType"] = json!("p");
        unsupported["definition"]["subgroup"] = Value::Null;
        assert!(validate_analysis_value(&unsupported, "unsupported attribute rules").is_err());
        analyses.push(shared);
        let mut enhanced = analysis.clone();
        enhanced["id"] = json!("imr-enhanced");
        enhanced["name"] = json!("I-MR diagnostics");
        enhanced["definition"]["imr"] = json!({
            "rules":["beyond3","run9","trend6"],"measurement":"Diameter","units":"mm","source":"Synthetic",
            "lsl":9.0,"usl":11.0,"metadata":[{"name":"Lot","type":"nominal"}],"showNavigator":false
        });
        validate_analysis_value(&enhanced,"I-MR diagnostics").unwrap();
        for (key,value) in [("lsl",json!(12)),("rules",json!(["run9","run9"])),
            ("rules",json!(["unrecognized"])),("result",json!({})),("units",json!("x".repeat(257)))] {
            let mut bad = enhanced.clone();
            bad["definition"]["imr"][key] = value;
            assert!(validate_analysis_value(&bad,"invalid I-MR settings").is_err(),"{key}");
        }
        let mut bad = enhanced.clone();
        bad["definition"]["chartType"] = json!("run");
        assert!(validate_analysis_value(&bad,"I-MR-only settings").is_err());
        analyses.push(enhanced);
        for (chart, settings) in [
            ("ewma", json!({"method":"ewma","targetMean":50,"sigma":2.0539,"lambda":0.3,"limitMultiplier":3})),
            ("cusum", json!({"method":"cusum","targetMean":325,"sigma":0.635,"referenceValue":0.5,"decisionInterval":6.6077})),
        ] {
            let mut item = analysis.clone();
            item["id"] = json!(format!("spc-{chart}"));
            item["name"] = json!(format!("SPC {chart}"));
            item["definition"]["chartType"] = json!(chart);
            item["definition"]["memory"] = settings;
            validate_analysis_value(&item, "historical memory chart").unwrap();
            for bad_settings in [json!(null), json!({}), json!({"method":"imr"}),
                json!({"method":chart,"targetMean":0,"sigma":-1,"lambda":0.2,"limitMultiplier":3})] {
                let mut bad = item.clone();
                bad["definition"]["memory"] = bad_settings;
                assert!(validate_analysis_value(&bad, "invalid memory chart").is_err());
            }
            let mut bad = item.clone();
            bad["definition"]["memory"]["result"] = json!({});
            assert!(validate_analysis_value(&bad, "unknown memory setting").is_err());
            let mut bad = item.clone();
            bad["definition"]["chartType"] = json!("imr");
            assert!(validate_analysis_value(&bad, "irrelevant memory settings").is_err());
            analyses.push(item);
        }
        for (key,value) in [("chartType",json!("invalid")),("sampleSize",json!(0)),("result",json!({})),("subgroup",json!({"name":"Group","type":"nominal"}))] {
            let mut bad=analysis.clone();
            bad["definition"][key]=value;
            assert!(validate_analysis_value(&bad,"invalid control chart").is_err(),"{key}");
        }
        let mut bad=analysis.clone();
        bad["presentation"]["result"]=json!({});
        assert!(validate_analysis_value(&bad,"persisted control-chart output").is_err());
        let bundle=super::build_bundle_with_workflows(
            "SPC".into(),"4.0.0".into(),"2026-12-07T00:00:00Z".into(),
            Vec::new(),Vec::new(),Vec::new(),Vec::new(),Vec::new(),analyses.clone(),
            Vec::new(),Vec::new(),&HashMap::new(),&HashMap::new(),&HashMap::new(),
            &HashMap::new(),&HashMap::new(),&HashMap::new(),&HashMap::new(),
            Vec::new(),Vec::new(),Vec::new(),Vec::new(),Vec::new()
        ).unwrap();
        let path=std::env::temp_dir().join(format!("control-chart-{}.spprj",uuid::Uuid::new_v4()));
        write_project_archive(&bundle,path.to_str().unwrap()).unwrap();
        let reopened=read_project_file(path.to_str().unwrap()).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(reopened.analyses,analyses);
    }

    #[test]
    fn msa_diagnostic_display_preferences_validate_strictly() {
        let mut presentation = json!({"schemaVersion":1,"layout":"msa-v1","charts":{"diagnostics":{
            "centerLine":true,"connectPoints":false,"limits":true,"limitLabels":false,
            "shading":true,"separators":true,"rawObservations":true
        }}});
        validate_msa_analysis_presentation(presentation.as_object().unwrap(), "EMP diagnostics").unwrap();
        for bad in [json!({"limits":1}),json!({"limits":null}),json!({"inventedFlag":true}),json!(null)] {
            presentation["charts"]["diagnostics"] = bad;
            assert!(validate_msa_analysis_presentation(presentation.as_object().unwrap(), "EMP invalid diagnostics").is_err());
        }
    }

    #[test]
    fn msa_emp_linearity_preferences_validate_strictly() {
        let mut presentation = json!({"schemaVersion":1,"layout":"msa-v1","charts":{"linearity":{
            "rawObservations":true,"fit":true,"confidenceCurves":true,"overallMeanBias":false,"averageBias":true
        }}});
        validate_msa_analysis_presentation(presentation.as_object().unwrap(), "EMP linearity").unwrap();
        for bad in [json!({"fit":1}),json!({"confidenceCurves":null}),json!({"inventedFlag":true}),json!(null)] {
            presentation["charts"]["linearity"] = bad;
            assert!(validate_msa_analysis_presentation(presentation.as_object().unwrap(), "invalid EMP linearity").is_err());
        }
    }

    #[test]
    fn msa_emp_anom_preferences_validate_strictly() {
        let mut presentation = json!({"schemaVersion":1,"layout":"msa-v1","charts":{"comparisons":{
            "centerLine":true,"limits":false,"shading":true,"style":"needles"
        }}});
        validate_msa_analysis_presentation(presentation.as_object().unwrap(), "ANOM").unwrap();
        for bad in [json!({"style":"histogram"}),json!({"limits":null}),json!({"unknown":true}),json!({"shading":1})] {
            presentation["charts"]["comparisons"] = bad;
            assert!(validate_msa_analysis_presentation(presentation.as_object().unwrap(), "invalid ANOM").is_err());
        }
    }

    #[test]
    fn msa_analysis_and_report_embed_round_trip_without_computed_output() {
            let example: Value = serde_json::from_str(include_str!("../../../built-in-skills/sp-msa-analyze/references/examples.json")).unwrap();
            let definition = example["examples"][0]["draft"]["definition"].clone();
            let analysis = json!({
                "schemaVersion":1,"documentType":"analysis","analysisKind":"msa","id":"msa-1","name":"Gauge",
                "configRevision":1,"source":{"datasetId":"fixture"},"definition":definition,
                "presentation":{"schemaVersion":1,"layout":"msa-v1","launcher":"variabilityGauge","charts":{"section":"diagnostics","percentage":"studyPercent","facet":"A / B","operator":"rater"}},
                "createdAt":"2026-12-07T00:00:00Z","updatedAt":"2026-12-07T00:00:00Z"
            });
            validate_analysis_value(&analysis,"MSA fixture").unwrap();
            let mut type_i = analysis.clone();
            type_i["id"] = json!("type-i");
            type_i["name"] = json!("Type I");
            type_i["definition"]["study"] = json!("typeI");
            type_i["definition"]["roles"] = json!({"response":{"name":"Measurement","type":"continuous"}});
            type_i["definition"]["settings"]["method"] = json!("typeI");
            type_i["definition"]["settings"]["calculationMode"] = json!("jmpMethodV1");
            type_i["definition"]["settings"]["estimator"] = json!("reml");
            type_i["definition"]["settings"]["referenceValue"] = json!(10.0);
            validate_analysis_value(&type_i,"Type I absent criteria").unwrap();
            type_i["definition"]["settings"]["typeICriteria"] = json!({"conditionalMinimum":0.8,"passMinimum":1.5});
            validate_analysis_value(&type_i,"Type I selected criteria").unwrap();
            let mut invalid_type_i = type_i.clone();
            invalid_type_i["definition"]["settings"]["typeICriteria"]["passMinimum"] = json!(0.5);
            assert!(validate_analysis_value(&invalid_type_i,"Reversed Type I criteria").is_err());
            invalid_type_i = type_i.clone();
            invalid_type_i["definition"]["settings"]["typeICriteria"]["cachedAssessment"] = json!("pass");
            assert!(validate_analysis_value(&invalid_type_i,"No persisted Type I result").is_err());
            let mut display_options = analysis.clone();
            display_options["presentation"]["charts"]["emp"] = json!({
                "aiagLabels": true, "discriminationRatio": true
            });
            validate_analysis_value(&display_options, "EMP display fixture").unwrap();
            for bad in [json!({"aiagLabels":"true"}), json!({"computedResult":1}), json!(null)] {
                display_options["presentation"]["charts"]["emp"] = bad;
                assert!(validate_analysis_value(&display_options, "Invalid EMP display").is_err());
            }
            let mut emp = analysis.clone();
            emp["id"] = json!("emp-1");
            emp["name"] = json!("EMP");
            emp["presentation"]["launcher"] = json!("msa");
            emp["definition"]["settings"]["method"] = json!("emp");
            emp["definition"]["settings"]["calculationMode"] = json!("jmpMethodV1");
            emp["definition"]["settings"]["estimator"] = json!("auto");
            emp["definition"]["settings"]["empReports"] = json!({
                "schemaVersion":1, "alpha":0.05, "includeInteractionsInReproducibility":true,
                "measurementIncrement":0.05, "lowerTolerance":5.0, "upperTolerance":35.0
            });
            emp["definition"]["settings"]["tolerance"] = Value::Null;
            validate_analysis_value(&emp,"EMP derived tolerance").unwrap();
            let mut conflicting = emp.clone();
            conflicting["definition"]["settings"]["tolerance"] = json!(29.0);
            assert!(validate_analysis_value(&conflicting,"Conflicting EMP tolerance").is_err());
            emp["definition"]["settings"]["empReports"]["shiftProfile"] =
                serde_json::to_value(crate::models::msa_emp_shift::MsaEmpShiftSettings::from_components(3.0,1.0,1.0)).unwrap();
            let mut invalid_profile = emp.clone();
            invalid_profile["definition"]["settings"]["empReports"]["shiftProfile"]["subgroupSize"] = json!(0);
            assert!(validate_analysis_value(&invalid_profile,"Invalid EMP profiler").is_err());
            invalid_profile = emp.clone();
            invalid_profile["definition"]["settings"]["empReports"]["shiftProfile"]["cachedProbability"] = json!(0.9);
            assert!(validate_analysis_value(&invalid_profile,"No persisted profiler results").is_err());
            emp["presentation"]["charts"]["emp"] = json!({
                "aiagLabels":true, "discriminationRatio":true
            });
            emp["presentation"]["charts"]["diagnostics"] = json!({
                "centerLine":true,"connectPoints":false,"limits":true,"limitLabels":false,
                "shading":true,"separators":true,"rawObservations":true
            });
            emp["presentation"]["charts"]["comparisons"] = json!({
                "centerLine":true,"limits":true,"shading":true,"style":"needles"
            });
            emp["definition"]["roles"]["reference"] = json!({"name":"Standard","type":"continuous"});
            emp["presentation"]["charts"]["linearity"] = json!({
                "rawObservations":false,"fit":true,"confidenceCurves":true,"overallMeanBias":true,"averageBias":false
            });
            validate_analysis_value(&emp,"EMP fixture").unwrap();
            let bundle=super::build_bundle_with_workflows(
                "MSA".into(),"4.0.0".into(),"2026-12-07T00:00:00Z".into(),
                Vec::new(),Vec::new(),Vec::new(),Vec::new(),Vec::new(),vec![analysis.clone(),emp.clone(),type_i.clone()],
                Vec::new(),Vec::new(),&HashMap::new(),&HashMap::new(),&HashMap::new(),
                &HashMap::new(),&HashMap::new(),&HashMap::new(),&HashMap::new(),
                Vec::new(),Vec::new(),Vec::new(),Vec::new(),Vec::new()
            ).unwrap();
            let path=std::path::PathBuf::from(format!("msa-archive-{}.spprj",uuid::Uuid::new_v4()));
            write_project_archive(&bundle,path.to_str().unwrap()).unwrap();
            let reopened=read_project_file(path.to_str().unwrap()).unwrap();
            assert_eq!(reopened.analyses,vec![analysis.clone(),emp,type_i]);
            let mut legacy = analysis.clone();
            legacy["presentation"].as_object_mut().unwrap().remove("charts");
            legacy["presentation"].as_object_mut().unwrap().remove("launcher");
            validate_analysis_value(&legacy,"MSA legacy presentation").unwrap();
            let mut bad_launcher = analysis.clone();
            bad_launcher["presentation"]["launcher"] = json!("unknown");
            assert!(validate_analysis_value(&bad_launcher,"MSA invalid launcher").is_err());
            for charts in [json!({"section":"unknown"}),json!({"result":[1,2]}),json!({"percentage":"cumulative"}),json!({"facet":17})] {
                let mut bad = analysis.clone();
                bad["presentation"]["charts"] = charts;
                assert!(validate_analysis_value(&bad,"MSA invalid charts").is_err());
            }
            assert_eq!(parse_report_embed_line("{{sp-embed kind=\"msa\" id=\"msa-1\"}}").unwrap().kind,ProjectDocumentKind::Analysis);
            let mut bad=analysis.clone();bad["definition"]["settings"]["confidenceLevel"]=json!(1.0);
            assert!(validate_analysis_value(&bad,"MSA invalid").is_err());
            let mut bad=analysis;bad["definition"]["result"]=json!({"cg":1});
            assert!(validate_analysis_value(&bad,"MSA computed").is_err());
            std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn analysis_document_validation_rejects_persisted_runtime_keys_and_malformed_nested_definition()
    {
        let mut persisted_runtime = analysis_doc("analysis-1", "DIM1 Analysis");
        persisted_runtime["result"] = json!({ "status": "ready" });
        assert!(matches!(
            validate_analysis_value(&persisted_runtime, "analysis validation"),
            Err(AppError::FileIO(message)) if message.contains("result")
        ));

        let mut malformed = analysis_doc("analysis-1", "DIM1 Analysis");
        malformed["definition"]["graphs"]["overview"]["modeStates"]["twoD"]["elements"] =
            json!("bad");
        assert!(matches!(
            validate_analysis_value(&malformed, "analysis validation"),
            Err(AppError::FileIO(message)) if message.contains("elements")
        ));

        let mut invalid_spec_limits = analysis_doc("analysis-1", "DIM1 Analysis");
        invalid_spec_limits["definition"]["analysis"]["specLimits"] = json!({
            "DIM1": { "lsl": 1, "usl": 3 }
        });
        assert!(matches!(
            validate_analysis_value(&invalid_spec_limits, "analysis validation"),
            Err(AppError::FileIO(message)) if message.contains("specLimits")
        ));

        let mut invalid_confidence = analysis_doc("analysis-1", "DIM1 Analysis");
        invalid_confidence["definition"]["analysis"]["confidenceLevel"] = json!(1.0);
        assert!(matches!(
            validate_analysis_value(&invalid_confidence, "analysis validation"),
            Err(AppError::FileIO(message)) if message.contains("confidenceLevel")
        ));

        let mut null_nested_subgroup = analysis_doc("analysis-1", "DIM1 Analysis");
        null_nested_subgroup["definition"]["nestedSubgroup"] = Value::Null;
        validate_analysis_value(&null_nested_subgroup, "analysis validation")
            .expect("null nested subgroup remains backward compatible");

        let mut configured_nested_subgroup = analysis_doc("analysis-1", "DIM1 Analysis");
        configured_nested_subgroup["definition"]["nestedSubgroup"] = json!({
            "name": "Lot",
            "type": "nominal"
        });
        validate_analysis_value(&configured_nested_subgroup, "analysis validation")
            .expect("configured nested subgroup");

        let mut invalid_nested_subgroup = analysis_doc("analysis-1", "DIM1 Analysis");
        invalid_nested_subgroup["definition"]["nestedSubgroup"] = json!(["Lot"]);
        assert!(matches!(
            validate_analysis_value(&invalid_nested_subgroup, "analysis validation"),
            Err(AppError::FileIO(message)) if message.contains("nestedSubgroup")
        ));

        let mut invalid_fit = analysis_doc("analysis-1", "DIM1 Analysis");
        invalid_fit["definition"]["analysis"]["fitDistributions"] = json!(["normal", "bogus"]);
        assert!(matches!(
            validate_analysis_value(&invalid_fit, "analysis validation"),
            Err(AppError::FileIO(message)) if message.contains("fitDistributions")
        ));

        let mut cauchy_fit = analysis_doc("analysis-1", "DIM1 Analysis");
        cauchy_fit["definition"]["analysis"]["fitDistributions"] = json!(["cauchy"]);
        cauchy_fit["definition"]["analysis"]["fitAll"] = json!(true);
        assert!(validate_analysis_value(&cauchy_fit, "analysis validation").is_ok());

        let mut missing_fit_all = analysis_doc("analysis-1", "DIM1 Analysis");
        missing_fit_all["definition"]["analysis"]
            .as_object_mut()
            .unwrap()
            .remove("fitAll");
        assert!(validate_analysis_value(&missing_fit_all, "analysis validation").is_ok());

        let mut invalid_fit_all = analysis_doc("analysis-1", "DIM1 Analysis");
        invalid_fit_all["definition"]["analysis"]["fitAll"] = json!("true");
        assert!(matches!(
            validate_analysis_value(&invalid_fit_all, "analysis validation"),
            Err(AppError::FileIO(message)) if message.contains("fitAll")
        ));

        let mut invalid_mode = analysis_doc("analysis-1", "DIM1 Analysis");
        invalid_mode["definition"]["graphs"]["overview"]["mode"] = json!("polar");
        assert!(matches!(
            validate_analysis_value(&invalid_mode, "analysis validation"),
            Err(AppError::FileIO(message)) if message.contains("mode")
        ));

        let mut missing_three_d = analysis_doc("analysis-1", "DIM1 Analysis");
        missing_three_d["definition"]["graphs"]["overview"]["modeStates"]
            .as_object_mut()
            .unwrap()
            .remove("threeD");
        assert!(matches!(
            validate_analysis_value(&missing_three_d, "analysis validation"),
            Err(AppError::FileIO(message)) if message.contains("threeD")
        ));

        let mut missing_multivariate = analysis_doc("analysis-1", "DIM1 Analysis");
        missing_multivariate["definition"]["graphs"]["overview"]["modeStates"]
            .as_object_mut()
            .unwrap()
            .remove("multivariate");
        assert!(matches!(
            validate_analysis_value(&missing_multivariate, "analysis validation"),
            Err(AppError::FileIO(message)) if message.contains("multivariate")
        ));

        let fit_y_by_x = fit_y_by_x_analysis_doc("fit-1", "Strength by Site");
        assert!(validate_analysis_value(&fit_y_by_x, "analysis validation").is_ok());

        let mut invalid_personality = fit_y_by_x.clone();
        invalid_personality["definition"]["personality"] = json!("bivariate");
        assert!(matches!(
            validate_analysis_value(&invalid_personality, "analysis validation"),
            Err(AppError::FileIO(message)) if message.contains("personality")
        ));

        let mut invalid_fit_confidence = fit_y_by_x.clone();
        invalid_fit_confidence["definition"]["confidenceLevel"] = json!(0.0);
        assert!(matches!(
            validate_analysis_value(&invalid_fit_confidence, "analysis validation"),
            Err(AppError::FileIO(message)) if message.contains("confidenceLevel")
        ));

        let mut invalid_response = fit_y_by_x.clone();
        invalid_response["definition"]["response"]["type"] = json!("nominal");
        assert!(matches!(
            validate_analysis_value(&invalid_response, "analysis validation"),
            Err(AppError::FileIO(message)) if message.contains("response")
        ));

        let mut invalid_fit_graph = fit_y_by_x;
        invalid_fit_graph["presentation"]["graph"]["mode"] = json!("polar");
        assert!(matches!(
            validate_analysis_value(&invalid_fit_graph, "analysis validation"),
            Err(AppError::FileIO(message)) if message.contains("mode")
        ));

        let fit_model = fit_model_analysis_doc("fit-model-1", "Fit Model 1");
        assert!(validate_analysis_value(&fit_model, "analysis validation").is_ok());

        let mut invalid_fit_model_kind = fit_model.clone();
        invalid_fit_model_kind["definition"]["kind"] = json!("fitYByX");
        assert!(validate_analysis_value(&invalid_fit_model_kind, "analysis validation").is_err());

        let mut invalid_fit_model_response = fit_model.clone();
        invalid_fit_model_response["definition"]["response"]["type"] = json!("nominal");
        assert!(
            validate_analysis_value(&invalid_fit_model_response, "analysis validation").is_err()
        );

        let mut invalid_fit_model_construct = fit_model.clone();
        invalid_fit_model_construct["definition"]["construct"] =
            json!({ "kind": "factorialToDegree", "degree": 0 });
        assert!(
            validate_analysis_value(&invalid_fit_model_construct, "analysis validation").is_err()
        );

        let mut invalid_fit_model_terms = fit_model.clone();
        invalid_fit_model_terms["definition"]["terms"] =
            json!([{ "kind": "power", "columnNames": ["Temperature"], "exponent": 3 }]);
        assert!(validate_analysis_value(&invalid_fit_model_terms, "analysis validation").is_err());

        let mut invalid_fit_model_confidence = fit_model.clone();
        invalid_fit_model_confidence["definition"]["confidenceLevel"] = json!(1.0);
        assert!(
            validate_analysis_value(&invalid_fit_model_confidence, "analysis validation").is_err()
        );

        let mut invalid_fit_model_presentation = fit_model.clone();
        invalid_fit_model_presentation["presentation"]["layout"] = json!("fit-y-by-x-v1");
        assert!(
            validate_analysis_value(&invalid_fit_model_presentation, "analysis validation")
                .is_err()
        );

        let mut valid_migration_issue = fit_model.clone();
        valid_migration_issue["definition"]["migrationIssue"] = json!({
            "code": "invalidPersistedDefinition",
            "detail": "invalidConstruct"
        });
        assert!(validate_analysis_value(&valid_migration_issue, "analysis validation").is_ok());

        let mut invalid_migration_issue = fit_model;
        invalid_migration_issue["definition"]["migrationIssue"] =
            json!({ "code": 7, "detail": "bad" });
        assert!(validate_analysis_value(&invalid_migration_issue, "analysis validation").is_err());

        let hypothesis_test = hypothesis_test_analysis_doc("hypothesis-1", "Strength by Site");
        assert!(validate_analysis_value(&hypothesis_test, "analysis validation").is_ok());

        let mut invalid_hypothesis_subject = hypothesis_test.clone();
        invalid_hypothesis_subject["definition"]["roles"]["subject"] = json!({ "name": "Part" });
        assert!(matches!(
            validate_analysis_value(&invalid_hypothesis_subject, "analysis validation"),
            Err(AppError::FileIO(message)) if message.contains("subject")
        ));

        let mut invalid_hypothesis_response = hypothesis_test.clone();
        invalid_hypothesis_response["definition"]["roles"]["response"]["type"] = json!("nominal");
        assert!(matches!(
            validate_analysis_value(&invalid_hypothesis_response, "analysis validation"),
            Err(AppError::FileIO(message)) if message.contains("response")
        ));

        let mut invalid_manual_selection = hypothesis_test.clone();
        invalid_manual_selection["definition"]["selectionMode"] = json!("manual");
        assert!(matches!(
            validate_analysis_value(&invalid_manual_selection, "analysis validation"),
            Err(AppError::FileIO(message)) if message.contains("manualSelection")
        ));

        let mut invalid_alpha = hypothesis_test.clone();
        invalid_alpha["definition"]["alpha"] = json!(1.0);
        assert!(matches!(
            validate_analysis_value(&invalid_alpha, "analysis validation"),
            Err(AppError::FileIO(message)) if message.contains("alpha")
        ));

        let mut persisted_hypothesis_result = hypothesis_test;
        persisted_hypothesis_result["result"] = json!({ "pValue": 0.01 });
        assert!(matches!(
            validate_analysis_value(&persisted_hypothesis_result, "analysis validation"),
            Err(AppError::FileIO(message)) if message.contains("result")
        ));
    }

    #[test]
    fn analysis_build_bundle_rejects_forbidden_runtime_keys_instead_of_stripping_them() {
        for forbidden_key in ["markdown", "reportBlocks", "graphFrames", "result"] {
            let mut analysis = analysis_doc("analysis-1", "DIM1 Analysis");
            analysis[forbidden_key] = match forbidden_key {
                "markdown" => json!("# transient"),
                "reportBlocks" => json!([{"kind": "summary"}]),
                "graphFrames" => json!({"overview": []}),
                _ => json!({"status": "ready"}),
            };

            let error = super::build_bundle_with_workflows(
                "Project".to_string(),
                "4.0.0".to_string(),
                "2026-09-03T00:00:00.000Z".to_string(),
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Vec::new(),
                vec![analysis],
                Vec::new(),
                vec!["Analyses".to_string()],
                &HashMap::new(),
                &HashMap::new(),
                &HashMap::new(),
                &HashMap::new(),
                &HashMap::new(),
                &HashMap::new(),
                &HashMap::new(),
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Vec::new(),
            )
            .err()
            .expect("analysis bundle should reject forbidden runtime keys");

            assert!(matches!(
                error,
                AppError::FileIO(message) if message.contains(forbidden_key)
            ));
        }
    }

    use serde_json::json;

    fn temp_project_path(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "statsplayground-spprj-{}-{}.spprj",
            name,
            uuid::Uuid::new_v4()
        ))
    }

    fn rewrite_named_entry_in_archive(
        source_path: &std::path::Path,
        destination_path: &std::path::Path,
        target_entry: &str,
        replacement_bytes: &[u8],
    ) -> Result<(), AppError> {
        let input = std::fs::File::open(source_path)?;
        let mut input_zip = zip::ZipArchive::new(input)
            .map_err(|e| AppError::FileIO(format!("failed to open archive for mutation: {e}")))?;
        let output = std::fs::File::create(destination_path)?;
        let mut output_zip = zip::ZipWriter::new(output);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);

        for index in 0..input_zip.len() {
            let mut entry = input_zip
                .by_index(index)
                .map_err(|e| AppError::FileIO(format!("failed to read archive entry: {e}")))?;
            let mut bytes = Vec::new();
            entry
                .read_to_end(&mut bytes)
                .map_err(|e| AppError::FileIO(format!("failed to copy archive entry: {e}")))?;
            output_zip
                .start_file(entry.name(), opts)
                .map_err(|e| AppError::FileIO(format!("failed to create archive entry: {e}")))?;
            if entry.name() == target_entry {
                output_zip.write_all(replacement_bytes).map_err(|e| {
                    AppError::FileIO(format!("failed to write replacement archive entry: {e}"))
                })?;
            } else {
                output_zip
                    .write_all(&bytes)
                    .map_err(|e| AppError::FileIO(format!("failed to write archive entry: {e}")))?;
            }
        }

        output_zip
            .finish()
            .map_err(|e| AppError::FileIO(format!("failed to finish mutated archive: {e}")))?;
        Ok(())
    }

    fn distribution_bundle(version: &str, distribution: Value) -> ProjectBundle {
        super::build_bundle(
            "Project".to_string(),
            version.to_string(),
            "2026-09-14T00:00:00Z".to_string(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            vec![distribution],
            Vec::new(),
            Vec::new(),
            Vec::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            Vec::new(),
            Vec::new(),
        )
        .expect("build Distribution bundle")
    }

    fn rewrite_distribution_archive(
        source_path: &std::path::Path,
        destination_path: &std::path::Path,
        distribution: &Value,
    ) {
        rewrite_named_entry_in_archive(
            source_path,
            destination_path,
            "distributions/Distribution.spdist",
            &serde_json::to_vec_pretty(distribution).expect("serialize Distribution fixture"),
        )
        .expect("rewrite Distribution archive member");
    }

    #[test]
    fn build_bundle_rejects_duplicate_stable_ids_in_domains_and_active_namespace() {
        let duplicate_table = build_bundle(
            "Project".into(),
            "4.0.0".into(),
            "now".into(),
            vec![table_doc("table-1", "a"), table_doc("table-1", "b")],
            vec![],
            vec![],
            vec![],
            vec![],
            Vec::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        );
        assert!(
            matches!(duplicate_table, Err(AppError::FileIO(message)) if message.contains("Duplicate table stable id"))
        );

        let duplicate_graph = build_bundle(
            "Project".into(),
            "4.0.0".into(),
            "now".into(),
            vec![],
            vec![graph_doc("graph-1", "a"), graph_doc("graph-1", "b")],
            vec![],
            vec![],
            vec![],
            Vec::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        );
        assert!(
            matches!(duplicate_graph, Err(AppError::FileIO(message)) if message.contains("Duplicate graph stable id"))
        );

        let duplicate_fit = build_bundle(
            "Project".into(),
            "4.0.0".into(),
            "now".into(),
            vec![],
            vec![],
            vec![fit_doc("fit-1", "a"), fit_doc("fit-1", "b")],
            vec![],
            vec![],
            Vec::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        );
        assert!(
            matches!(duplicate_fit, Err(AppError::FileIO(message)) if message.contains("Duplicate fitYByX stable id"))
        );

        let duplicate_report = build_bundle(
            "Project".into(),
            "4.0.0".into(),
            "now".into(),
            vec![],
            vec![],
            vec![],
            vec![
                report_doc("report-1", "a", "# a"),
                report_doc("report-1", "b", "# b"),
            ],
            vec![],
            Vec::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        );
        assert!(
            matches!(duplicate_report, Err(AppError::FileIO(message)) if message.contains("Duplicate report stable id"))
        );

        let duplicate_tabulate = build_bundle(
            "Project".into(),
            "4.0.0".into(),
            "now".into(),
            vec![],
            vec![],
            vec![],
            vec![],
            vec![tabulate_doc("tab-1", "a"), tabulate_doc("tab-1", "b")],
            Vec::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        );
        assert!(
            matches!(duplicate_tabulate, Err(AppError::FileIO(message)) if message.contains("Duplicate tabulate stable id"))
        );

        let duplicate_snapshot = build_bundle(
            "Project".into(),
            "4.0.0".into(),
            "now".into(),
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            Vec::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![snapshot_doc("snap-1", "a"), snapshot_doc("snap-1", "b")],
        );
        assert!(
            matches!(duplicate_snapshot, Err(AppError::FileIO(message)) if message.contains("Duplicate snapshot stable id"))
        );

        let duplicate_active_namespace = build_bundle(
            "Project".into(),
            "4.0.0".into(),
            "now".into(),
            vec![],
            vec![],
            vec![fit_doc("shared-id", "fit")],
            vec![],
            vec![tabulate_doc("shared-id", "tab")],
            Vec::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        );
        assert!(
            matches!(duplicate_active_namespace, Err(AppError::FileIO(message)) if message.contains("Duplicate active document stable id"))
        );
    }

    #[test]
    fn tabulate_round_trip_preserves_opaque_json_and_folder_map() {
        let path = temp_project_path("tabulate-round-trip");
        let tabulate = json!({
            "id": "tab-1",
            "name": "Tabulate 1",
            "sourceDatasetId": "table-1",
            "rowFields": ["Region"],
            "columnFields": [],
            "statistics": [],
        });
        let folders = HashMap::from([("tab-1".to_string(), "Reports".to_string())]);

        let bundle = build_bundle(
            "Project".to_string(),
            "2.0.0".to_string(),
            "2026-08-14T00:00:00Z".to_string(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            vec![tabulate.clone()],
            Vec::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &folders,
            Vec::new(),
            Vec::new(),
        )
        .unwrap();

        write_project_archive(&bundle, path.to_str().unwrap()).unwrap();
        let loaded = read_project_file(path.to_str().unwrap()).unwrap();

        assert_eq!(loaded.manifest.tabulates, vec![tabulate.clone()]);
        assert_eq!(loaded.manifest.tabulate_folders, folders);
        assert_eq!(loaded.tabulates, vec![tabulate]);

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn fit_y_by_x_round_trip_preserves_opaque_json_and_folder_map() {
        let path = temp_project_path("fit-y-by-x-round-trip");
        let fit = json!({
            "id": "fit-1",
            "sourceDatasetId": "table-1",
            "response": { "name": "height", "type": "continuous" },
            "factor": { "name": "site", "type": "nominal" }
        });
        let mut expected_fit = fit.clone();
        expected_fit
            .as_object_mut()
            .expect("fit should be an object")
            .insert("name".to_string(), Value::String("fit-1".to_string()));
        let folders = HashMap::from([("fit-1".to_string(), "Analyses".to_string())]);

        let bundle = build_bundle(
            "Project".to_string(),
            "2.0.0".to_string(),
            "2026-08-14T00:00:00Z".to_string(),
            Vec::new(),
            Vec::new(),
            vec![fit.clone()],
            Vec::new(),
            Vec::new(),
            vec!["Analyses".to_string()],
            &HashMap::new(),
            &HashMap::new(),
            &folders,
            &HashMap::new(),
            &HashMap::new(),
            Vec::new(),
            Vec::new(),
        )
        .unwrap();

        write_project_archive(&bundle, path.to_str().unwrap()).unwrap();
        let loaded = read_project_file(path.to_str().unwrap()).unwrap();

        assert_eq!(loaded.manifest.fit_y_by_x, vec![expected_fit.clone()]);
        assert_eq!(loaded.manifest.fit_y_by_x_folders, folders);
        assert_eq!(loaded.fit_y_by_x, vec![expected_fit]);

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn fit_model_round_trip_preserves_definition_and_strips_transient_results() {
        let path = temp_project_path("fit-model-round-trip");
        let fit_model = json!({
            "id": "fit-model-1",
            "name": "Fit Model 1",
            "sourceDatasetId": "table-1",
            "response": { "name": "yield", "type": "continuous" },
            "terms": [{ "kind": "main", "columnNames": ["temperature"] }],
            "centeringMethod": "none",
            "createdAt": "2026-09-02T00:00:00Z",
            "result": { "kind": "fitted" },
            "plotRows": [{ "observed": 1.0 }],
            "reportState": { "status": "success" }
        });
        let expected = json!({
            "id": "fit-model-1",
            "name": "Fit Model 1",
            "sourceDatasetId": "table-1",
            "response": { "name": "yield", "type": "continuous" },
            "terms": [{ "kind": "main", "columnNames": ["temperature"] }],
            "centeringMethod": "none",
            "createdAt": "2026-09-02T00:00:00Z"
        });
        let fit_model_folders =
            HashMap::from([("fit-model-1".to_string(), "Analyses".to_string())]);
        let empty_folders = HashMap::new();

        let bundle = super::build_bundle_with_fit_models(
            "Project".to_string(),
            "4.0.0".to_string(),
            "2026-09-02T00:00:00Z".to_string(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            vec![fit_model],
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            vec!["Analyses".to_string()],
            &empty_folders,
            &empty_folders,
            &empty_folders,
            &fit_model_folders,
            &empty_folders,
            &empty_folders,
            &empty_folders,
            &empty_folders,
            Vec::new(),
            Vec::new(),
        )
        .unwrap();

        write_project_archive(&bundle, path.to_str().unwrap()).unwrap();
        let loaded = read_project_file(path.to_str().unwrap()).unwrap();

        assert_eq!(loaded.manifest.fit_models, vec![expected.clone()]);
        assert_eq!(loaded.manifest.fit_model_folders, fit_model_folders);
        assert_eq!(loaded.fit_models, vec![expected]);

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn fit_y_by_x_archive_preserves_definition_fields_without_computed_results() {
        let path = temp_project_path("fit-y-by-x-definition-only");
        let fit = json!({
            "id": "fit-1",
            "name": "Fit Y by X 2",
            "sourceDatasetId": "table-1",
            "response": { "name": "height", "type": "continuous" },
            "factor": { "name": "age", "type": "continuous" },
            "personality": "bivariate",
            "graph": {
                "mode": "2d",
                "modeStates": {
                    "twoD": {
                        "encoding": {
                            "x": { "name": "age", "type": "continuous" },
                            "y": { "name": "height", "type": "continuous" }
                        },
                        "multiX": [],
                        "multiY": [],
                        "elements": [
                            { "kind": "points", "enabled": true },
                            {
                                "kind": "fitline",
                                "enabled": true,
                                "options": { "fitType": "polynomial", "degree": 1, "showFitCI": true }
                            }
                        ],
                        "smootherLambda": 0.4
                    },
                    "threeD": {
                        "encoding": {},
                        "elements": [{ "kind": "scatter3d", "enabled": true }],
                        "smootherLambda": 0.4
                    },
                    "multivariate": {
                        "columns": [],
                        "chartType": "correlationMatrix",
                        "correlationMethod": "pearson"
                    }
                },
                "filters": [],
                "sampling": { "mode": "full" }
            },
            "result": {
                "kind": "bivariate",
                "usedRows": 42,
                "excludedRows": 3,
                "summaryOfFit": {
                    "rsquare": 0.91,
                    "rsquareAdj": 0.9,
                    "rootMeanSquareError": 1.25,
                    "meanOfResponse": 18.4,
                    "observations": 42
                },
                "parameterEstimates": [
                    {
                        "term": "Intercept",
                        "estimate": 1.5,
                        "stdError": 0.2,
                        "tRatio": 7.5,
                        "probGtAbsT": 0.001
                    },
                    {
                        "term": "age",
                        "estimate": 0.8,
                        "stdError": 0.1,
                        "tRatio": 8.0,
                        "probGtAbsT": 0.001
                    }
                ]
            },
            "reportState": {
                "selectedTab": "report",
                "expandedSections": ["summaryOfFit", "parameterEstimates"]
            },
            "createdAt": "2026-08-31T00:00:00.000Z"
        });
        let mut expected_fit = fit.clone();
        expected_fit
            .as_object_mut()
            .expect("fit should be an object")
            .remove("result");
        expected_fit
            .as_object_mut()
            .expect("fit should be an object")
            .remove("reportState");
        let folders = HashMap::from([("fit-1".to_string(), "Analyses/Bivariate".to_string())]);

        let bundle = build_bundle(
            "Project".to_string(),
            "2.0.0".to_string(),
            "2026-08-31T00:00:00.000Z".to_string(),
            Vec::new(),
            Vec::new(),
            vec![fit.clone()],
            Vec::new(),
            Vec::new(),
            vec!["Analyses".to_string(), "Analyses/Bivariate".to_string()],
            &HashMap::new(),
            &HashMap::new(),
            &folders,
            &HashMap::new(),
            &HashMap::new(),
            Vec::new(),
            Vec::new(),
        )
        .unwrap();

        write_project_archive(&bundle, path.to_str().unwrap()).unwrap();

        let archive = std::fs::File::open(&path).unwrap();
        let mut zip = zip::ZipArchive::new(archive).unwrap();
        let mut manifest_entry = zip.by_name("manifest.json").unwrap();
        let mut manifest_bytes = Vec::new();
        manifest_entry.read_to_end(&mut manifest_bytes).unwrap();
        let manifest_json: Value = serde_json::from_slice(&manifest_bytes).unwrap();

        let persisted_fit = manifest_json
            .get("fitYByX")
            .and_then(Value::as_array)
            .and_then(|items| items.first())
            .and_then(Value::as_object)
            .unwrap();

        assert_eq!(persisted_fit.get("name"), fit.get("name"));
        assert_eq!(persisted_fit.get("response"), fit.get("response"));
        assert_eq!(persisted_fit.get("factor"), fit.get("factor"));
        assert_eq!(persisted_fit.get("personality"), fit.get("personality"));
        assert_eq!(persisted_fit.get("graph"), fit.get("graph"));
        assert_eq!(persisted_fit.get("createdAt"), fit.get("createdAt"));
        assert!(!persisted_fit.contains_key("result"));
        assert!(!persisted_fit.contains_key("reportState"));

        let loaded = read_project_file(path.to_str().unwrap()).unwrap();
        assert_eq!(loaded.manifest.fit_y_by_x, vec![expected_fit.clone()]);
        assert_eq!(loaded.fit_y_by_x, vec![expected_fit]);

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn distribution_v4_round_trip_uses_separate_definition_only_members_and_manifest_authority() {
        let path = temp_project_path("distribution-v4-round-trip");
        let mut first = distribution_doc("dist-1", "Distribution");
        first["result"] = json!({ "summary": "transient" });
        first["graphFrames"] = json!({ "overview": { "packets": [] } });
        first["snapshot"] = json!({ "id": "transient" });
        first["runState"] = json!({ "status": "completed" });
        let second = distribution_doc("dist-2", "distribution");
        let folders = HashMap::from([
            ("dist-1".to_string(), "Analyses/One".to_string()),
            ("dist-2".to_string(), "Analyses/Two".to_string()),
        ]);

        let mut bundle = super::build_bundle(
            "Project".to_string(),
            "4.0.0".to_string(),
            "2026-09-02T00:00:00Z".to_string(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            vec![first],
            Vec::new(),
            Vec::new(),
            vec!["Analyses/One".to_string(), "Analyses/Two".to_string()],
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &folders,
            &HashMap::new(),
            &HashMap::new(),
            Vec::new(),
            Vec::new(),
        )
        .unwrap();
        bundle.distributions.push(second);

        write_project_archive(&bundle, path.to_str().unwrap()).unwrap();

        let file = std::fs::File::open(&path).unwrap();
        let mut zip = zip::ZipArchive::new(file).unwrap();
        let mut manifest_entry = zip.by_name("manifest.json").unwrap();
        let manifest: Value = serde_json::from_reader(&mut manifest_entry).unwrap();
        drop(manifest_entry);
        assert_eq!(manifest["distributions"].as_array().unwrap().len(), 1);
        assert_eq!(manifest["distributions"][0]["id"], "dist-1");
        assert_eq!(manifest["distributions"][0]["name"], "Distribution");
        assert_eq!(
            manifest["distributions"][0]["file"],
            "distributions/Distribution.spdist"
        );
        assert_eq!(manifest["distributions"][0]["kind"], "distribution");
        assert!(zip.by_name("distributions/distribution.spdist").is_err());
        let mut member = zip.by_name("distributions/Distribution.spdist").unwrap();
        let body: Value = serde_json::from_reader(&mut member).unwrap();
        assert_eq!(body["id"], "dist-1");
        assert_eq!(body["name"], "Distribution");
        for transient in ["result", "graphFrames", "snapshot", "runState"] {
            assert!(
                body.get(transient).is_none(),
                "persisted transient field {transient}"
            );
        }
        drop(member);
        drop(zip);

        let loaded = read_project_file(path.to_str().unwrap()).unwrap();
        assert_eq!(loaded.distributions.len(), 1);
        assert_eq!(loaded.distributions[0]["id"], "dist-1");
        assert_eq!(loaded.manifest.distribution_folders, folders);

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn legacy_distribution_archive_open_accepts_missing_fit_all_and_cauchy() {
        let cauchy_path = temp_project_path("legacy-distribution-open-cauchy");
        let mut cauchy = distribution_doc("dist-1", "Distribution");
        cauchy["analysis"]["fitDistributions"] = json!(["cauchy"]);
        cauchy["analysis"]["fitAll"] = json!(true);
        let bundle = distribution_bundle("4.0.0", cauchy);
        write_project_archive(&bundle, cauchy_path.to_str().unwrap()).unwrap();

        let loaded = read_project_file(cauchy_path.to_str().unwrap()).unwrap();
        assert_eq!(
            loaded.distributions[0]["analysis"]["fitDistributions"],
            json!(["cauchy"])
        );
        assert_eq!(loaded.distributions[0]["analysis"]["fitAll"], true);

        let missing_path = temp_project_path("legacy-distribution-open-missing-fit-all");
        let mut missing = distribution_doc("dist-1", "Distribution");
        missing["analysis"]
            .as_object_mut()
            .unwrap()
            .remove("fitAll");
        rewrite_distribution_archive(&cauchy_path, &missing_path, &missing);

        let loaded = read_project_file(missing_path.to_str().unwrap()).unwrap();
        assert!(loaded.distributions[0]["analysis"].get("fitAll").is_none());

        let _ = std::fs::remove_file(cauchy_path);
        let _ = std::fs::remove_file(missing_path);
    }

    #[test]
    fn legacy_distribution_archive_open_rejects_non_boolean_fit_all() {
        let source_path = temp_project_path("legacy-distribution-open-invalid-fit-all-source");
        let invalid_path = temp_project_path("legacy-distribution-open-invalid-fit-all");
        let bundle = distribution_bundle("4.0.0", distribution_doc("dist-1", "Distribution"));
        write_project_archive(&bundle, source_path.to_str().unwrap()).unwrap();
        let mut invalid = distribution_doc("dist-1", "Distribution");
        invalid["analysis"]["fitAll"] = json!("true");
        rewrite_distribution_archive(&source_path, &invalid_path, &invalid);

        let error = match read_project_file(invalid_path.to_str().unwrap()) {
            Ok(_) => panic!("expected non-boolean legacy Distribution fitAll to fail"),
            Err(error) => error,
        };
        assert!(matches!(
            error,
            AppError::FileIO(message) if message.contains("fitAll")
        ));

        let _ = std::fs::remove_file(source_path);
        let _ = std::fs::remove_file(invalid_path);
    }

    #[test]
    fn legacy_distribution_archive_open_rejects_unknown_fit_id() {
        let source_path = temp_project_path("legacy-distribution-open-unknown-fit-source");
        let invalid_path = temp_project_path("legacy-distribution-open-unknown-fit");
        let bundle = distribution_bundle("4.0.0", distribution_doc("dist-1", "Distribution"));
        write_project_archive(&bundle, source_path.to_str().unwrap()).unwrap();
        let mut invalid = distribution_doc("dist-1", "Distribution");
        invalid["analysis"]["fitDistributions"] = json!(["normal", "unknown-fit"]);
        rewrite_distribution_archive(&source_path, &invalid_path, &invalid);

        let error = match read_project_file(invalid_path.to_str().unwrap()) {
            Ok(_) => panic!("expected unknown legacy Distribution fit id to fail"),
            Err(error) => error,
        };
        assert!(matches!(
            error,
            AppError::FileIO(message) if message.contains("unknown-fit")
        ));

        let _ = std::fs::remove_file(source_path);
        let _ = std::fs::remove_file(invalid_path);
    }

    #[test]
    fn legacy_distribution_pre_save_accepts_missing_fit_all_and_cauchy() {
        let cauchy_path = temp_project_path("legacy-distribution-save-cauchy");
        let mut cauchy = distribution_doc("dist-1", "Distribution");
        cauchy["analysis"]["fitDistributions"] = json!(["cauchy"]);
        cauchy["analysis"]["fitAll"] = json!(true);
        let cauchy_bundle = distribution_bundle("3.0.0", cauchy);
        write_project_archive(&cauchy_bundle, cauchy_path.to_str().unwrap()).unwrap();

        let missing_path = temp_project_path("legacy-distribution-save-missing-fit-all");
        let mut missing = distribution_doc("dist-1", "Distribution");
        missing["analysis"]
            .as_object_mut()
            .unwrap()
            .remove("fitAll");
        let missing_bundle = distribution_bundle("3.0.0", missing);
        write_project_archive(&missing_bundle, missing_path.to_str().unwrap()).unwrap();

        let _ = std::fs::remove_file(cauchy_path);
        let _ = std::fs::remove_file(missing_path);
    }

    #[test]
    fn legacy_distribution_pre_save_rejects_non_boolean_fit_all() {
        let path = temp_project_path("legacy-distribution-save-invalid-fit-all");
        let mut bundle = distribution_bundle("3.0.0", distribution_doc("dist-1", "Distribution"));
        bundle.distributions[0]["analysis"]["fitAll"] = json!("true");

        let error = write_project_archive(&bundle, path.to_str().unwrap()).unwrap_err();
        assert!(matches!(
            error,
            AppError::FileIO(message) if message.contains("fitAll")
        ));
        assert!(!path.exists());
    }

    #[test]
    fn legacy_distribution_pre_save_rejects_unknown_fit_id() {
        let path = temp_project_path("legacy-distribution-save-unknown-fit");
        let mut bundle = distribution_bundle("3.0.0", distribution_doc("dist-1", "Distribution"));
        bundle.distributions[0]["analysis"]["fitDistributions"] = json!(["normal", "unknown-fit"]);

        let error = write_project_archive(&bundle, path.to_str().unwrap()).unwrap_err();
        assert!(matches!(
            error,
            AppError::FileIO(message) if message.contains("unknown-fit")
        ));
        assert!(!path.exists());
    }

    #[test]
    fn distribution_v4_rejects_missing_duplicate_mismatched_and_unsafe_manifest_entries() {
        let path = temp_project_path("distribution-v4-malformed");
        let cases = vec![
            (
                json!([
                    { "id": "dist-1", "name": "Distribution", "file": "distributions/Distribution.spdist", "kind": "distribution" }
                ]),
                Vec::<(&str, &[u8])>::new(),
                "Missing indexed entry",
            ),
            (
                json!([
                    { "id": "dist-1", "name": "One", "file": "distributions/One.spdist", "kind": "distribution" },
                    { "id": "DIST-1", "name": "Two", "file": "distributions/Two.spdist", "kind": "distribution" }
                ]),
                Vec::new(),
                "Duplicate distribution stable id",
            ),
            (
                json!([
                    { "id": "dist-1", "name": "Distribution", "file": "distributions/Distribution.spdist", "kind": "distribution" }
                ]),
                vec![(
                    "distributions/Distribution.spdist",
                    br#"{"id":"dist-2","name":"Distribution"}"#.as_slice(),
                )],
                "Mismatched document id",
            ),
            (
                json!([
                    { "id": "dist-1", "name": "distribution", "file": "distributions/Distribution.spdist", "kind": "distribution" }
                ]),
                vec![(
                    "distributions/Distribution.spdist",
                    br#"{"id":"dist-1","name":"distribution"}"#.as_slice(),
                )],
                "basename",
            ),
            (
                json!([
                    { "id": "dist-1", "name": "Distribution", "file": "distributions/Distribution.spdist", "kind": "distribution" }
                ]),
                vec![(
                    "distributions/Distribution.spdist",
                    br#"{"id":"dist-1","name":"distribution"}"#.as_slice(),
                )],
                "document name",
            ),
            (
                json!([
                    { "id": "dist-1", "name": "Distribution", "file": "distributions/../Distribution.spdist", "kind": "distribution" }
                ]),
                Vec::new(),
                "Invalid distribution archive",
            ),
        ];

        for (distributions, entries, expected_message) in cases {
            let manifest = json!({
                "name": "Project",
                "version": "4.0.0",
                "createdAt": "now",
                "tables": [],
                "graphs": [],
                "folders": [],
                "distributions": distributions
            });
            let file = std::fs::File::create(&path).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            zip.start_file("manifest.json", opts).unwrap();
            zip.write_all(serde_json::to_vec_pretty(&manifest).unwrap().as_slice())
                .unwrap();
            for (name, bytes) in entries {
                zip.start_file(name, opts).unwrap();
                zip.write_all(bytes).unwrap();
            }
            zip.finish().unwrap();

            let error = match read_project_file(path.to_str().unwrap()) {
                Ok(_) => panic!("expected malformed Distribution archive to fail"),
                Err(error) => error,
            };
            assert!(
                matches!(error, AppError::FileIO(message) if message.contains(expected_message)),
                "expected malformed archive error containing {expected_message}"
            );
        }

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn distribution_unindexed_extra_member_is_ignored_and_legacy_fields_default_cleanly() {
        for version in ["3.0.0", "4.0.0"] {
            let path = temp_project_path(&format!("distribution-defaults-{version}"));
            let manifest = json!({
                "name": "Compat Project",
                "version": version,
                "createdAt": "2026-09-02T00:00:00Z",
                "tables": [],
                "graphs": [],
                "folders": []
            });
            let file = std::fs::File::create(&path).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            zip.start_file("manifest.json", opts).unwrap();
            zip.write_all(serde_json::to_vec_pretty(&manifest).unwrap().as_slice())
                .unwrap();
            zip.start_file("distributions/Extra.spdist", opts).unwrap();
            zip.write_all(br#"{"id":"extra","name":"Extra","result":{"ignored":true}}"#)
                .unwrap();
            zip.finish().unwrap();

            let loaded = read_project_file(path.to_str().unwrap()).unwrap();
            assert!(loaded.distributions.is_empty());
            assert!(loaded.manifest.distributions.is_empty());
            assert!(loaded.manifest.distribution_folders.is_empty());

            let _ = std::fs::remove_file(path);
        }
    }

    #[test]
    fn build_bundle_v4_bootstraps_lineage_graph_and_relationship_projection() {
        let table = table_doc("table-1", "Source Table");
        let graph = graph_doc_with_source("graph-1", "Graph 1", "table-1");
        let fit = fit_doc_with_source("fit-1", "Fit 1", "table-1");
        let tabulate = tabulate_doc_with_source("tab-1", "Tabulate 1", "table-1");

        let bundle = build_bundle(
            "Project".into(),
            "4.0.0".into(),
            "now".into(),
            vec![table],
            vec![graph],
            vec![fit],
            vec![],
            vec![tabulate],
            vec![],
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        )
        .unwrap();

        let lineage_graph = &bundle.manifest.lineage_graph;
        assert_eq!(lineage_graph.id, "project-lineage");
        assert_eq!(lineage_graph.nodes.len(), 7);
        assert_eq!(lineage_graph.edges.len(), 6);

        let expected_node_ids = vec![
            "artifact-fitYByX-fit-1",
            "artifact-graph-graph-1",
            "artifact-table-table-1",
            "artifact-tabulate-tab-1",
            "operation-fitYByX-fit-1",
            "operation-graph-graph-1",
            "operation-tabulate-tab-1",
        ];
        let actual_node_ids = lineage_graph
            .nodes
            .iter()
            .map(|node| match node {
                workflow_domain::LineageNode::Artifact(node) => node.id.clone(),
                workflow_domain::LineageNode::Operation(node) => node.id.clone(),
            })
            .collect::<Vec<_>>();
        assert_eq!(actual_node_ids, expected_node_ids);
        let operation_configurations = lineage_graph
            .nodes
            .iter()
            .filter_map(|node| match node {
                workflow_domain::LineageNode::Operation(operation) => {
                    Some((operation.id.as_str(), operation.configuration.as_ref()))
                }
                workflow_domain::LineageNode::Artifact(_) => None,
            })
            .collect::<HashMap<_, _>>();
        assert_eq!(
            operation_configurations["operation-graph-graph-1"]
                .and_then(|value| value.get("sourceDatasetId"))
                .and_then(Value::as_str),
            Some("table-1")
        );
        assert_eq!(
            operation_configurations["operation-fitYByX-fit-1"]
                .and_then(|value| value.get("sourceDatasetId"))
                .and_then(Value::as_str),
            Some("table-1")
        );
        assert_eq!(
            operation_configurations["operation-tabulate-tab-1"]
                .and_then(|value| value.get("sourceDatasetId"))
                .and_then(Value::as_str),
            Some("table-1")
        );

        let expected_edge_ids = vec![
            "consumes-table-table-1-to-fitYByX-fit-1",
            "consumes-table-table-1-to-graph-graph-1",
            "consumes-table-table-1-to-tabulate-tab-1",
            "produces-fitYByX-fit-1-to-fitYByX-fit-1",
            "produces-graph-graph-1-to-graph-graph-1",
            "produces-tabulate-tab-1-to-tabulate-tab-1",
        ];
        let actual_edge_ids = lineage_graph
            .edges
            .iter()
            .map(|edge| edge.id.clone())
            .collect::<Vec<_>>();
        assert_eq!(actual_edge_ids, expected_edge_ids);

        let expected_relationships = vec![
            data_source_relationship("table-1", ProjectDocumentKind::FitYByX, "fit-1"),
            data_source_relationship("table-1", ProjectDocumentKind::Graph, "graph-1"),
            data_source_relationship("table-1", ProjectDocumentKind::Tabulate, "tab-1"),
        ];
        assert_eq!(bundle.manifest.relationships, expected_relationships);
    }

    #[test]
    fn workflow_graph_v2_persists_its_canonical_hash() {
        let bundle = build_bundle(
            "Project".into(),
            "4.0.0".into(),
            "now".into(),
            vec![table_doc("table-1", "Source Table")],
            vec![graph_doc_with_source("graph-1", "Graph 1", "table-1")],
            vec![],
            vec![],
            vec![],
            vec![],
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        )
        .unwrap();

        let graph = &bundle.manifest.lineage_graph;
        assert_eq!(graph.graph_version, 2);
        assert_eq!(graph.graph_hash.len(), 64);
        assert_eq!(
            graph.graph_hash,
            workflow_domain::project_lineage_graph_hash(graph).unwrap()
        );
    }

    #[test]
    fn workflow_graph_missing_or_stale_metadata_rebuilds_from_documents() {
        let build = || {
            build_bundle(
                "Project".into(),
                "4.0.0".into(),
                "now".into(),
                vec![table_doc("table-1", "Source Table")],
                vec![graph_doc_with_source("graph-1", "Graph 1", "table-1")],
                vec![],
                vec![],
                vec![],
                vec![],
                &HashMap::new(),
                &HashMap::new(),
                &HashMap::new(),
                &HashMap::new(),
                &HashMap::new(),
                vec![],
                vec![],
            )
            .unwrap()
        };

        let mut missing = build();
        missing.manifest.lineage_graph.graph_version = 0;
        missing.manifest.lineage_graph.graph_hash.clear();
        assert!(refresh_project_lineage_graph(&mut missing).unwrap());
        assert_eq!(
            missing.manifest.lineage_graph.graph_hash,
            workflow_domain::project_lineage_graph_hash(&missing.manifest.lineage_graph).unwrap()
        );

        let mut stale = build();
        stale.manifest.lineage_graph.graph_hash = "0".repeat(64);
        assert!(refresh_project_lineage_graph(&mut stale).unwrap());
        assert_ne!(stale.manifest.lineage_graph.graph_hash, "0".repeat(64));

        let mut current = build();
        assert!(!refresh_project_lineage_graph(&mut current).unwrap());
    }

    #[test]
    fn workflow_graph_write_rejects_stale_hash() {
        let mut bundle = build_bundle(
            "Project".into(),
            "4.0.0".into(),
            "now".into(),
            vec![table_doc("table-1", "Source Table")],
            vec![graph_doc_with_source("graph-1", "Graph 1", "table-1")],
            vec![],
            vec![],
            vec![],
            vec![],
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        )
        .unwrap();
        bundle.manifest.lineage_graph.graph_hash = "0".repeat(64);

        let error = validate_bundle_before_write(&bundle).unwrap_err();
        assert!(matches!(error, AppError::InvalidParam(message) if message.contains("graph hash")));
    }

    #[test]
    fn workflow_graph_round_trip_covers_analysis_tabulate_and_report_dependencies() {
        let report = report_doc(
            "report-1",
            "Report 1",
            concat!(
                "{{sp-embed kind=\"graph\" id=\"graph-1\"}}\n",
                "{{sp-embed kind=\"fitYByX\" id=\"analysis-1\"}}\n",
                "{{sp-embed kind=\"hypothesisTest\" id=\"hypothesis-1\"}}\n",
                "{{sp-embed kind=\"distribution\" id=\"distribution-1\"}}\n",
                "{{sp-embed kind=\"tabulate\" id=\"tabulate-1\"}}",
            ),
        );
        let bundle = super::build_bundle(
            "Project".into(),
            "4.0.0".into(),
            "now".into(),
            vec![table_doc("table-1", "Source Table")],
            vec![graph_doc_with_source("graph-1", "Graph 1", "table-1")],
            vec![],
            vec![report],
            vec![distribution_doc("distribution-1", "Distribution 1")],
            vec![
                fit_y_by_x_analysis_doc("analysis-1", "Analysis 1"),
                hypothesis_test_analysis_doc("hypothesis-1", "Hypothesis 1"),
            ],
            vec![tabulate_doc_with_source(
                "tabulate-1",
                "Tabulate 1",
                "table-1",
            )],
            vec![],
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        )
        .unwrap();

        assert_eq!(bundle.manifest.lineage_graph.nodes.len(), 13);
        assert_eq!(bundle.manifest.lineage_graph.edges.len(), 16);
        validate_bundle_before_write(&bundle).unwrap();

        let expected_graph = bundle.manifest.lineage_graph.clone();
        let path = temp_project_path("workflow-graph-round-trip");
        write_project_archive(&bundle, path.to_str().unwrap()).unwrap();
        let reopened = read_project_file(path.to_str().unwrap()).unwrap();
        assert_eq!(reopened.manifest.lineage_graph, expected_graph);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn build_bundle_v4_rejects_dangling_lineage_source_document_refs() {
        let error = match build_bundle(
            "Project".into(),
            "4.0.0".into(),
            "now".into(),
            vec![table_doc("table-1", "Source Table")],
            vec![graph_doc_with_source("graph-1", "Graph 1", "missing-table")],
            vec![],
            vec![],
            vec![],
            vec![],
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        ) {
            Ok(_) => panic!("expected dangling lineage source to fail"),
            Err(error) => error,
        };

        assert!(
            matches!(error, AppError::InvalidParam(message) if message.contains("unknown") && message.contains("missing-table"))
        );
    }

    #[test]
    fn build_bundle_v4_preserves_tabulate_with_deleted_source_without_lineage_edges() {
        let path = temp_project_path("tabulate-deleted-source");
        let bundle = build_bundle(
            "Project".into(),
            "4.0.0".into(),
            "now".into(),
            vec![table_doc("table-1", "Remaining Table")],
            vec![],
            vec![],
            vec![],
            vec![tabulate_doc_with_source(
                "tab-1",
                "Recoverable Tabulate",
                "deleted-table",
            )],
            vec![],
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        )
        .unwrap();

        assert_eq!(bundle.tabulates.len(), 1);
        assert_eq!(bundle.manifest.tabulate_files.len(), 1);
        assert!(bundle.manifest.lineage_graph.edges.is_empty());
        assert!(bundle.manifest.relationships.is_empty());

        write_project_archive(&bundle, path.to_str().unwrap()).unwrap();
        let reopened = read_project_file(path.to_str().unwrap()).unwrap();
        assert_eq!(reopened.tabulates.len(), 1);
        assert_eq!(reopened.manifest.tabulate_files.len(), 1);
        assert!(reopened.manifest.lineage_graph.edges.is_empty());
        assert!(reopened.manifest.relationships.is_empty());

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn build_bundle_v4_ignores_blank_lineage_sources() {
        let bundle = build_bundle(
            "Project".into(),
            "4.0.0".into(),
            "now".into(),
            vec![table_doc("table-1", "Source Table")],
            vec![graph_doc_with_source("graph-1", "Graph 1", "  ")],
            vec![],
            vec![],
            vec![],
            vec![],
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        )
        .unwrap();

        assert_eq!(bundle.manifest.lineage_graph.nodes.len(), 2);
        assert!(bundle.manifest.lineage_graph.edges.is_empty());
        assert!(bundle.manifest.relationships.is_empty());
    }

    #[test]
    fn tabulate_missing_manifest_fields_default_cleanly() {
        let path = temp_project_path("tabulate-defaults");
        let file = std::fs::File::create(&path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let manifest = json!({
            "name": "Compat Project",
            "version": "2.0.0",
            "createdAt": "2026-08-14T00:00:00Z",
            "tables": [],
            "graphs": [],
            "folders": [],
        });
        let manifest_bytes = serde_json::to_vec_pretty(&manifest).unwrap();
        zip.start_file("manifest.json", opts).unwrap();
        zip.write_all(&manifest_bytes).unwrap();
        zip.finish().unwrap();

        let loaded = read_project_file(path.to_str().unwrap()).unwrap();

        assert!(loaded.manifest.tabulates.is_empty());
        assert!(loaded.manifest.tabulate_folders.is_empty());
        assert!(loaded.tabulates.is_empty());

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn fit_y_by_x_missing_manifest_fields_default_cleanly() {
        let path = temp_project_path("fit-y-by-x-defaults");
        let file = std::fs::File::create(&path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let manifest = json!({
            "name": "Compat Project",
            "version": "2.0.0",
            "createdAt": "2026-08-14T00:00:00Z",
            "tables": [],
            "graphs": [],
            "folders": [],
        });
        let manifest_bytes = serde_json::to_vec_pretty(&manifest).unwrap();
        zip.start_file("manifest.json", opts).unwrap();
        zip.write_all(&manifest_bytes).unwrap();
        zip.finish().unwrap();

        let loaded = read_project_file(path.to_str().unwrap()).unwrap();

        assert!(loaded.manifest.fit_y_by_x.is_empty());
        assert!(loaded.manifest.fit_y_by_x_folders.is_empty());
        assert!(loaded.fit_y_by_x.is_empty());

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn validate_archive_accepts_table_entry_without_deep_table_body_validation() {
        let path = temp_project_path("validate-table-open-only");

        let mut table = table_doc("table-1", "Table 1");
        table.rows = (0_i64..40_000_i64)
            .map(|row| vec![json!(row), json!(row * 2), json!(format!("row-{row}"))])
            .collect();
        let bundle = build_bundle(
            "Project".to_string(),
            "3.0.0".to_string(),
            "2026-08-14T00:00:00Z".to_string(),
            vec![table],
            vec![graph_doc("graph-1", "Graph 1")],
            vec![],
            vec![],
            vec![],
            Vec::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        )
        .unwrap();

        write_project_archive(&bundle, path.to_str().unwrap()).unwrap();

        let seen = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let seen_clone = std::sync::Arc::clone(&seen);
        install_test_validate_table_entry_open_hook(Some(Box::new(
            move |entry_name, entry_size, body_bytes_read| {
                if entry_name.ends_with(".sptb") {
                    seen_clone.store(true, std::sync::atomic::Ordering::SeqCst);
                    assert!(entry_size > 1_000_000);
                    assert_eq!(body_bytes_read, 0);
                }
                Ok(())
            },
        )));

        validate_archive_manifest_and_entries(&path, &bundle.manifest, &[]).unwrap();
        install_test_validate_table_entry_open_hook(None);

        assert!(seen.load(std::sync::atomic::Ordering::SeqCst));

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn validate_archive_rejects_missing_expected_table_entry() {
        let path = temp_project_path("validate-missing-entry");
        let missing_path = temp_project_path("validate-missing-entry-out");

        let bundle = build_bundle(
            "Project".to_string(),
            "3.0.0".to_string(),
            "2026-08-14T00:00:00Z".to_string(),
            vec![table_doc("table-1", "Table 1")],
            vec![graph_doc("graph-1", "Graph 1")],
            vec![],
            vec![],
            vec![],
            Vec::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        )
        .unwrap();
        write_project_archive(&bundle, path.to_str().unwrap()).unwrap();

        let input = std::fs::File::open(&path).unwrap();
        let mut input_zip = zip::ZipArchive::new(input).unwrap();
        let output = std::fs::File::create(&missing_path).unwrap();
        let mut output_zip = zip::ZipWriter::new(output);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);

        for index in 0..input_zip.len() {
            let mut entry = input_zip.by_index(index).unwrap();
            if entry.name().ends_with(".sptb") {
                continue;
            }
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            output_zip.start_file(entry.name(), opts).unwrap();
            output_zip.write_all(&bytes).unwrap();
        }
        output_zip.finish().unwrap();

        let error = validate_archive_manifest_and_entries(&missing_path, &bundle.manifest, &[])
            .unwrap_err();
        assert!(
            matches!(error, AppError::FileIO(message) if message.contains("missing table entry"))
        );

        let _ = std::fs::remove_file(path);
        let _ = std::fs::remove_file(missing_path);
    }

    #[test]
    fn validate_archive_rejects_missing_expected_fit_entry() {
        let path = temp_project_path("validate-missing-fit-entry");
        let missing_path = temp_project_path("validate-missing-fit-entry-out");

        let bundle = build_bundle(
            "Project".to_string(),
            "4.0.0".to_string(),
            "2026-08-14T00:00:00Z".to_string(),
            vec![table_doc("table-1", "Table 1")],
            vec![graph_doc("graph-1", "Graph 1")],
            vec![fit_doc("fit-1", "Fit 1")],
            vec![],
            vec![],
            Vec::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        )
        .unwrap();
        write_project_archive(&bundle, path.to_str().unwrap()).unwrap();

        let input = std::fs::File::open(&path).unwrap();
        let mut input_zip = zip::ZipArchive::new(input).unwrap();
        let output = std::fs::File::create(&missing_path).unwrap();
        let mut output_zip = zip::ZipWriter::new(output);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);

        for index in 0..input_zip.len() {
            let mut entry = input_zip.by_index(index).unwrap();
            if entry.name() == "data/Fit 1.spf" {
                continue;
            }
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            output_zip.start_file(entry.name(), opts).unwrap();
            output_zip.write_all(&bytes).unwrap();
        }
        output_zip.finish().unwrap();

        let error = validate_archive_manifest_and_entries(&missing_path, &bundle.manifest, &[])
            .unwrap_err();
        assert!(
            matches!(error, AppError::FileIO(message) if message.contains("missing fit entry"))
        );

        let _ = std::fs::remove_file(path);
        let _ = std::fs::remove_file(missing_path);
    }

    #[test]
    fn validate_archive_rejects_truncated_archive_file() {
        let path = temp_project_path("validate-truncated-archive");
        let truncated_path = temp_project_path("validate-truncated-archive-out");

        let bundle = build_bundle(
            "Project".to_string(),
            "3.0.0".to_string(),
            "2026-08-14T00:00:00Z".to_string(),
            vec![table_doc("table-1", "Table 1")],
            vec![graph_doc("graph-1", "Graph 1")],
            vec![],
            vec![],
            vec![],
            Vec::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        )
        .unwrap();
        write_project_archive(&bundle, path.to_str().unwrap()).unwrap();

        let mut bytes = std::fs::read(&path).unwrap();
        bytes.truncate(bytes.len().saturating_sub(24));
        std::fs::write(&truncated_path, &bytes).unwrap();

        let error = validate_archive_manifest_and_entries(&truncated_path, &bundle.manifest, &[])
            .unwrap_err();
        assert!(matches!(error, AppError::FileIO(_)));

        let _ = std::fs::remove_file(path);
        let _ = std::fs::remove_file(truncated_path);
    }

    #[test]
    fn validate_archive_rejects_missing_manifest() {
        let path = temp_project_path("validate-missing-manifest");
        let missing_manifest_path = temp_project_path("validate-missing-manifest-out");

        let bundle = build_bundle(
            "Project".to_string(),
            "3.0.0".to_string(),
            "2026-08-14T00:00:00Z".to_string(),
            vec![table_doc("table-1", "Table 1")],
            vec![graph_doc("graph-1", "Graph 1")],
            vec![],
            vec![],
            vec![],
            Vec::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        )
        .unwrap();
        write_project_archive(&bundle, path.to_str().unwrap()).unwrap();

        let input = std::fs::File::open(&path).unwrap();
        let mut input_zip = zip::ZipArchive::new(input).unwrap();
        let output = std::fs::File::create(&missing_manifest_path).unwrap();
        let mut output_zip = zip::ZipWriter::new(output);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);

        for index in 0..input_zip.len() {
            let mut entry = input_zip.by_index(index).unwrap();
            if entry.name() == "manifest.json" {
                continue;
            }
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            output_zip.start_file(entry.name(), opts).unwrap();
            output_zip.write_all(&bytes).unwrap();
        }
        output_zip.finish().unwrap();

        let error =
            validate_archive_manifest_and_entries(&missing_manifest_path, &bundle.manifest, &[])
                .unwrap_err();
        assert!(
            matches!(error, AppError::FileIO(message) if message.contains("missing manifest.json"))
        );

        let _ = std::fs::remove_file(path);
        let _ = std::fs::remove_file(missing_manifest_path);
    }

    #[test]
    fn validate_archive_rejects_invalid_manifest_json() {
        let path = temp_project_path("validate-bad-manifest");
        let bad_manifest_path = temp_project_path("validate-bad-manifest-out");

        let bundle = build_bundle(
            "Project".to_string(),
            "3.0.0".to_string(),
            "2026-08-14T00:00:00Z".to_string(),
            vec![table_doc("table-1", "Table 1")],
            vec![graph_doc("graph-1", "Graph 1")],
            vec![],
            vec![],
            vec![],
            Vec::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        )
        .unwrap();

        write_project_archive(&bundle, path.to_str().unwrap()).unwrap();

        let input = std::fs::File::open(&path).unwrap();
        let mut input_zip = zip::ZipArchive::new(input).unwrap();
        let output = std::fs::File::create(&bad_manifest_path).unwrap();
        let mut output_zip = zip::ZipWriter::new(output);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);

        for index in 0..input_zip.len() {
            let mut entry = input_zip.by_index(index).unwrap();
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            output_zip.start_file(entry.name(), opts).unwrap();
            if entry.name() == "manifest.json" {
                output_zip.write_all(br#"{"name":"broken""#).unwrap();
            } else {
                output_zip.write_all(&bytes).unwrap();
            }
        }
        output_zip.finish().unwrap();

        let error =
            validate_archive_manifest_and_entries(&bad_manifest_path, &bundle.manifest, &[])
                .unwrap_err();
        assert!(
            matches!(error, AppError::FileIO(message) if message.contains("Invalid manifest.json"))
        );

        let _ = std::fs::remove_file(path);
        let _ = std::fs::remove_file(bad_manifest_path);
    }

    #[test]
    fn write_project_archive_v4_matches_flat_streaming_contract_without_logical_folders() {
        let path = temp_project_path("write-v4-flat");
        let table = table_doc("table-1", "data");
        let graph = graph_doc("graph-1", "data");
        let fit = fit_doc("fit-1", "data");
        let report = report_doc("report-1", "Report 1", "# report body");
        let tabulate = json!({
            "id": "tab-1", "name": "data-2", "sourceDatasetId": "table-1",
            "rowFields": ["Region"], "columnFields": ["Product"],
            "statistics": [{"id": "count", "field": "Sales", "kind": "count"}],
            "includeRowTotals": true, "includeColumnTotals": false,
            "createdAt": "2026-08-13T00:00:00Z"
        });
        let expected_tabulate = tabulate.clone();
        let snapshot = snapshot_doc("snap-1", "data");
        let report_folders = HashMap::from([("report-1".to_string(), "Root/Nested".to_string())]);
        let tabulate_folders = HashMap::from([("tab-1".to_string(), "Root".to_string())]);

        let bundle = build_bundle(
            "Project".to_string(),
            "4.0.0".to_string(),
            "2026-09-01T00:00:00Z".to_string(),
            vec![table],
            vec![graph],
            vec![fit],
            vec![report],
            vec![tabulate],
            vec![
                "Root".to_string(),
                "Root/Nested".to_string(),
                "Root/Nested/Leaf".to_string(),
            ],
            &HashMap::from([("table-1".to_string(), "Root/Nested".to_string())]),
            &HashMap::from([("graph-1".to_string(), "Root/Nested/Leaf".to_string())]),
            &HashMap::from([("fit-1".to_string(), "Root/Nested/Leaf".to_string())]),
            &report_folders,
            &tabulate_folders,
            vec![json!({"event": "save"})],
            vec![snapshot],
        )
        .unwrap();

        write_project_archive(&bundle, path.to_str().unwrap()).unwrap();

        let file = std::fs::File::open(&path).unwrap();
        let mut zip = zip::ZipArchive::new(file).unwrap();
        let mut entries = HashSet::new();
        for index in 0..zip.len() {
            let entry = zip.by_index(index).unwrap();
            entries.insert(entry.name().to_string());
        }

        let expected = HashSet::from([
            "manifest.json".to_string(),
            "data/data.sptb".to_string(),
            "data/data.spgh".to_string(),
            "data/data.spf".to_string(),
            "data/Report 1.sprp".to_string(),
            "data/data-2.spf".to_string(),
            "snapshots/data.json".to_string(),
            ".history.json".to_string(),
        ]);
        assert_eq!(entries, expected);
        assert!(!entries.contains(".snapshots.json"));
        assert!(!entries.contains("data/report-1.sprp"));
        assert!(entries.iter().all(|entry| !entry.starts_with("tables/")));
        assert!(entries.iter().all(|entry| !entry.starts_with("graphs/")));
        assert!(entries.iter().all(|entry| !entry.contains("Root/")));
        assert!(entries.iter().all(|entry| !entry.ends_with('/')));

        let loaded = read_project_file(path.to_str().unwrap()).unwrap();
        assert_eq!(loaded.manifest.report_folders, report_folders);
        assert_eq!(loaded.manifest.tabulate_folders, tabulate_folders);
        assert_eq!(loaded.tabulates, vec![expected_tabulate.clone()]);
        assert_eq!(
            serde_json::to_vec(&loaded.tabulates[0]).unwrap(),
            serde_json::to_vec(&expected_tabulate).unwrap(),
            "saved definitions must not acquire session, tile, totals, or generation fields"
        );

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn write_project_archive_v4_rejects_missing_indexed_payload_and_preserves_destination() {
        let path = temp_project_path("write-v4-missing-fit-payload");
        std::fs::write(&path, b"original-bytes").unwrap();
        let original_bytes = std::fs::read(&path).unwrap();

        let mut bundle = build_bundle(
            "Project".to_string(),
            "4.0.0".to_string(),
            "2026-09-01T00:00:00Z".to_string(),
            vec![table_doc("table-1", "data")],
            vec![graph_doc("graph-1", "data")],
            vec![fit_doc("fit-1", "data")],
            Vec::new(),
            vec![tabulate_doc("tab-1", "data")],
            vec![],
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        )
        .unwrap();

        bundle.fit_y_by_x.clear();
        let error = write_project_archive(&bundle, path.to_str().unwrap()).unwrap_err();

        assert!(matches!(
            error,
            AppError::FileIO(message)
            if message.contains("missing fit payload for manifest reference fit-1")
        ));
        assert_eq!(std::fs::read(&path).unwrap(), original_bytes);
        assert!(!std::path::PathBuf::from(format!("{}.tmp", path.to_string_lossy())).exists());

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn write_project_archive_validates_completed_temp_archive_before_replace() {
        let path = temp_project_path("write-v4-validation-before-replace");
        std::fs::write(&path, b"destination-before-save").unwrap();
        let original_bytes = std::fs::read(&path).unwrap();

        let bundle = build_bundle(
            "Project".to_string(),
            "4.0.0".to_string(),
            "2026-09-01T00:00:00Z".to_string(),
            vec![table_doc("table-1", "Table 1")],
            vec![],
            vec![],
            vec![],
            vec![],
            Vec::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        )
        .unwrap();

        install_test_before_destination_mutation_hook(Some(Box::new(move |_dest, tmp_path| {
            let mut bytes = std::fs::read(tmp_path)?;
            bytes.truncate(bytes.len().saturating_sub(24));
            std::fs::write(tmp_path, bytes)?;
            Ok(())
        })));

        let error = write_project_archive(&bundle, path.to_str().unwrap()).unwrap_err();
        install_test_before_destination_mutation_hook(None);

        assert!(
            matches!(error, AppError::FileIO(message) if message.contains("Invalid project archive during validation"))
        );
        assert_eq!(std::fs::read(&path).unwrap(), original_bytes);
        assert!(!std::path::PathBuf::from(format!("{}.tmp", path.to_string_lossy())).exists());

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn write_project_archive_rejects_duplicate_manifest_stable_ids_before_writing_destination() {
        let path = temp_project_path("write-v4-duplicate-stable-id");
        std::fs::write(&path, b"destination-before-save").unwrap();
        let original_bytes = std::fs::read(&path).unwrap();

        let mut bundle = build_bundle(
            "Project".to_string(),
            "4.0.0".to_string(),
            "2026-09-01T00:00:00Z".to_string(),
            vec![table_doc("table-1", "data")],
            vec![],
            vec![fit_doc("fit-1", "fit")],
            Vec::new(),
            vec![],
            vec![],
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        )
        .unwrap();

        bundle
            .fit_y_by_x
            .push(json!({"id": "fit-1", "name": "fit-duplicate"}));
        bundle.manifest.fit_y_by_x_files.push(DocumentEntryRef {
            id: "fit-1".to_string(),
            name: "fit-duplicate".to_string(),
            file: "data/fit-duplicate.spf".to_string(),
            kind: DocumentKind::FitYByX,
        });

        let error = write_project_archive(&bundle, path.to_str().unwrap()).unwrap_err();
        assert!(
            matches!(error, AppError::FileIO(message) if message.contains("Duplicate fitYByX stable id"))
        );
        assert_eq!(std::fs::read(&path).unwrap(), original_bytes);
        assert!(!std::path::PathBuf::from(format!("{}.tmp", path.to_string_lossy())).exists());

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn write_project_archive_rejects_duplicate_report_manifest_stable_ids_before_writing_destination(
    ) {
        let path = temp_project_path("write-v4-duplicate-report-stable-id");
        std::fs::write(&path, b"destination-before-save").unwrap();
        let original_bytes = std::fs::read(&path).unwrap();

        let mut bundle = build_bundle(
            "Project".to_string(),
            "4.0.0".to_string(),
            "2026-09-01T00:00:00Z".to_string(),
            vec![],
            vec![],
            vec![],
            vec![report_doc("report-1", "Report 1", "# body")],
            vec![],
            vec![],
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![],
        )
        .unwrap();

        bundle.manifest.report_files.push(DocumentEntryRef {
            id: "report-1".to_string(),
            name: "Report 1 copy".to_string(),
            file: "data/Report 1 copy.sprp".to_string(),
            kind: DocumentKind::Report,
        });

        let error = write_project_archive(&bundle, path.to_str().unwrap()).unwrap_err();
        assert!(
            matches!(error, AppError::FileIO(message) if message.contains("Duplicate report stable id in manifest"))
        );
        assert_eq!(std::fs::read(&path).unwrap(), original_bytes);
        assert!(!std::path::PathBuf::from(format!("{}.tmp", path.to_string_lossy())).exists());

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn write_project_archive_body_parity_validation_failure_preserves_destination() {
        let path = temp_project_path("write-v4-body-parity-validation");
        std::fs::write(&path, b"destination-before-save").unwrap();
        let original_bytes = std::fs::read(&path).unwrap();

        let bundle = build_bundle(
            "Project".to_string(),
            "4.0.0".to_string(),
            "2026-09-01T00:00:00Z".to_string(),
            vec![table_doc("table-1", "data")],
            vec![graph_doc("graph-1", "graph-data")],
            vec![fit_doc("fit-1", "fit-data")],
            Vec::new(),
            vec![tabulate_doc("tab-1", "tab-data")],
            vec![],
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![snapshot_doc("snap-1", "snap-data")],
        )
        .unwrap();

        install_test_before_destination_mutation_hook(Some(Box::new(move |_dest, tmp_path| {
            let source = std::path::Path::new(tmp_path).to_path_buf();
            let rewritten = std::path::PathBuf::from(format!("{}.mut", tmp_path));
            rewrite_named_entry_in_archive(
                &source,
                &rewritten,
                "data/graph-data.spgh",
                br#"{"id":"graph-1","name":"wrong-name","version":"1"}"#,
            )?;
            std::fs::remove_file(&source)?;
            std::fs::rename(&rewritten, &source)?;
            Ok(())
        })));

        let error = write_project_archive(&bundle, path.to_str().unwrap()).unwrap_err();
        install_test_before_destination_mutation_hook(None);

        assert!(matches!(error, AppError::FileIO(message) if message.contains("graph name")));
        assert_eq!(std::fs::read(&path).unwrap(), original_bytes);
        assert!(!std::path::PathBuf::from(format!("{}.tmp", path.to_string_lossy())).exists());

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn write_project_archive_v4_syncs_indexed_body_name_to_manifest_name() {
        let path = temp_project_path("write-v4-body-name-sync");
        let mut bundle = build_bundle(
            "Project".to_string(),
            "4.0.0".to_string(),
            "2026-09-01T00:00:00Z".to_string(),
            vec![table_doc("table-1", "data")],
            vec![graph_doc("graph-1", "data")],
            vec![fit_doc("fit-1", "data")],
            Vec::new(),
            vec![tabulate_doc("tab-1", "data")],
            vec![],
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![snapshot_doc("snap-1", "data")],
        )
        .unwrap();

        bundle.fit_y_by_x[0]["name"] = Value::String("stale-fit-name".to_string());
        bundle.tabulates[0]["name"] = Value::String("stale-tab-name".to_string());
        bundle.snapshots[0]["name"] = Value::String("stale-snapshot-name".to_string());

        write_project_archive(&bundle, path.to_str().unwrap()).unwrap();

        let file = std::fs::File::open(&path).unwrap();
        let mut zip = zip::ZipArchive::new(file).unwrap();
        for fit_ref in &bundle.manifest.fit_y_by_x_files {
            let mut entry = zip.by_name(&fit_ref.file).unwrap();
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            let value: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(
                value.get("name").and_then(Value::as_str),
                Some(fit_ref.name.as_str())
            );
        }
        for tab_ref in &bundle.manifest.tabulate_files {
            let mut entry = zip.by_name(&tab_ref.file).unwrap();
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            let value: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(
                value.get("name").and_then(Value::as_str),
                Some(tab_ref.name.as_str())
            );
        }
        for snap_ref in &bundle.manifest.snapshot_files {
            let mut entry = zip.by_name(&snap_ref.file).unwrap();
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            let value: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(
                value.get("name").and_then(Value::as_str),
                Some(snap_ref.name.as_str())
            );
        }

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn read_project_file_rejects_v4_manifest_with_wrong_index_kind() {
        let path = temp_project_path("v4-wrong-kind");
        let manifest = json!({
            "name": "Project",
            "version": "4.0.0",
            "createdAt": "now",
            "tables": [],
            "graphs": [],
            "folders": [],
            "fitYByXFiles": [
                { "id": "fit-1", "name": "data", "file": "data/data.spf", "kind": "tabulate" }
            ],
            "tabulateFiles": [],
            "snapshotFiles": []
        });

        let file = std::fs::File::create(&path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("manifest.json", opts).unwrap();
        zip.write_all(serde_json::to_vec_pretty(&manifest).unwrap().as_slice())
            .unwrap();
        zip.finish().unwrap();

        let error = match read_project_file(path.to_str().unwrap()) {
            Ok(_) => panic!("expected wrong-kind manifest read to fail"),
            Err(error) => error,
        };
        assert!(matches!(error, AppError::FileIO(message) if message.contains("unexpected kind")));

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn read_project_file_rejects_v4_manifest_with_body_id_mismatch() {
        let path = temp_project_path("v4-body-id-mismatch");
        let manifest = json!({
            "name": "Project",
            "version": "4.0.0",
            "createdAt": "now",
            "tables": [],
            "graphs": [],
            "folders": [],
            "fitYByXFiles": [
                { "id": "fit-1", "name": "data", "file": "data/data.spf", "kind": "fitYByX" }
            ],
            "tabulateFiles": [],
            "snapshotFiles": []
        });

        let file = std::fs::File::create(&path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("manifest.json", opts).unwrap();
        zip.write_all(serde_json::to_vec_pretty(&manifest).unwrap().as_slice())
            .unwrap();
        zip.start_file("data/data.spf", opts).unwrap();
        zip.write_all(br#"{"id":"fit-2","name":"data"}"#).unwrap();
        zip.finish().unwrap();

        let error = match read_project_file(path.to_str().unwrap()) {
            Ok(_) => panic!("expected body-id mismatch manifest read to fail"),
            Err(error) => error,
        };
        assert!(
            matches!(error, AppError::FileIO(message) if message.contains("Mismatched document id"))
        );

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn read_project_file_rejects_v4_manifest_with_duplicate_indexed_paths() {
        let path = temp_project_path("v4-duplicate-indexed-path");
        let manifest = json!({
            "name": "Project",
            "version": "4.0.0",
            "createdAt": "now",
            "tables": [],
            "graphs": [],
            "folders": [],
            "fitYByXFiles": [
                { "id": "fit-1", "name": "shared", "file": "data/shared.spf", "kind": "fitYByX" }
            ],
            "tabulateFiles": [
                { "id": "tab-1", "name": "SHARED", "file": "data/SHARED.spf", "kind": "tabulate" }
            ],
            "snapshotFiles": []
        });

        let file = std::fs::File::create(&path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("manifest.json", opts).unwrap();
        zip.write_all(serde_json::to_vec_pretty(&manifest).unwrap().as_slice())
            .unwrap();
        zip.finish().unwrap();

        let error = match read_project_file(path.to_str().unwrap()) {
            Ok(_) => panic!("expected duplicate-path manifest read to fail"),
            Err(error) => error,
        };
        assert!(
            matches!(error, AppError::FileIO(message) if message.contains("Duplicate archive entry path"))
        );

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn read_project_file_rejects_v4_manifest_with_duplicate_stable_ids_in_domains_and_active_namespace(
    ) {
        let path = temp_project_path("v4-duplicate-stable-ids");

        let manifests = vec![
            json!({
                "name": "Project",
                "version": "4.0.0",
                "createdAt": "now",
                "tables": [
                    { "id": "table-1", "name": "a", "file": "data/a.sptb" },
                    { "id": "table-1", "name": "b", "file": "data/b.sptb" }
                ],
                "graphs": [],
                "folders": [],
                "fitYByXFiles": [],
                "tabulateFiles": [],
                "snapshotFiles": []
            }),
            json!({
                "name": "Project",
                "version": "4.0.0",
                "createdAt": "now",
                "tables": [],
                "graphs": [
                    { "id": "graph-1", "name": "a", "file": "data/a.spgh" },
                    { "id": "graph-1", "name": "b", "file": "data/b.spgh" }
                ],
                "folders": [],
                "fitYByXFiles": [],
                "tabulateFiles": [],
                "snapshotFiles": []
            }),
            json!({
                "name": "Project",
                "version": "4.0.0",
                "createdAt": "now",
                "tables": [],
                "graphs": [],
                "folders": [],
                "reportFiles": [
                    { "id": "report-1", "name": "a", "file": "data/a.sprp", "kind": "report" },
                    { "id": "report-1", "name": "b", "file": "data/b.sprp", "kind": "report" }
                ],
                "fitYByXFiles": [],
                "tabulateFiles": [],
                "snapshotFiles": []
            }),
            json!({
                "name": "Project",
                "version": "4.0.0",
                "createdAt": "now",
                "tables": [],
                "graphs": [],
                "folders": [],
                "fitYByXFiles": [
                    { "id": "fit-1", "name": "a", "file": "data/a.spf", "kind": "fitYByX" },
                    { "id": "fit-1", "name": "b", "file": "data/b.spf", "kind": "fitYByX" }
                ],
                "tabulateFiles": [],
                "snapshotFiles": []
            }),
            json!({
                "name": "Project",
                "version": "4.0.0",
                "createdAt": "now",
                "tables": [],
                "graphs": [],
                "folders": [],
                "fitYByXFiles": [],
                "tabulateFiles": [
                    { "id": "tab-1", "name": "a", "file": "data/a.spf", "kind": "tabulate" },
                    { "id": "tab-1", "name": "b", "file": "data/b.spf", "kind": "tabulate" }
                ],
                "snapshotFiles": []
            }),
            json!({
                "name": "Project",
                "version": "4.0.0",
                "createdAt": "now",
                "tables": [],
                "graphs": [],
                "folders": [],
                "fitYByXFiles": [],
                "tabulateFiles": [],
                "snapshotFiles": [
                    { "id": "snap-1", "name": "a", "file": "snapshots/a.spf" },
                    { "id": "snap-1", "name": "b", "file": "snapshots/b.spf" }
                ]
            }),
            json!({
                "name": "Project",
                "version": "4.0.0",
                "createdAt": "now",
                "tables": [],
                "graphs": [],
                "folders": [],
                "fitYByXFiles": [
                    { "id": "shared-id", "name": "fit", "file": "data/fit.spf", "kind": "fitYByX" }
                ],
                "tabulateFiles": [
                    { "id": "shared-id", "name": "tab", "file": "data/tab.spf", "kind": "tabulate" }
                ],
                "snapshotFiles": []
            }),
        ];

        for manifest in manifests {
            let file = std::fs::File::create(&path).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            zip.start_file("manifest.json", opts).unwrap();
            zip.write_all(serde_json::to_vec_pretty(&manifest).unwrap().as_slice())
                .unwrap();
            zip.finish().unwrap();

            let error = match read_project_file(path.to_str().unwrap()) {
                Ok(_) => panic!("expected duplicate stable-id manifest read to fail"),
                Err(error) => error,
            };
            assert!(
                matches!(error, AppError::FileIO(message) if message.contains("Duplicate") && message.contains("stable id"))
            );
        }

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn validate_archive_rejects_indexed_body_id_or_name_parity_mismatches() {
        let source_path = temp_project_path("validate-v4-indexed-parity-source");
        let mismatched_path = temp_project_path("validate-v4-indexed-parity-mismatch");

        let bundle = build_bundle(
            "Project".to_string(),
            "4.0.0".to_string(),
            "2026-09-01T00:00:00Z".to_string(),
            vec![table_doc("table-1", "data")],
            vec![graph_doc("graph-1", "graph-data")],
            vec![fit_doc("fit-1", "fit-data")],
            vec![],
            vec![tabulate_doc("tab-1", "tab-data")],
            vec![],
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            vec![],
            vec![snapshot_doc("snap-1", "snap-data")],
        )
        .unwrap();
        write_project_archive(&bundle, source_path.to_str().unwrap()).unwrap();

        let graph_ref = &bundle.manifest.graphs[0];
        rewrite_named_entry_in_archive(
            &source_path,
            &mismatched_path,
            &graph_ref.file,
            br#"{"id":"graph-1","name":"wrong-name","version":"1"}"#,
        )
        .unwrap();
        let graph_error =
            validate_archive_manifest_and_entries(&mismatched_path, &bundle.manifest, &[])
                .unwrap_err();
        assert!(matches!(graph_error, AppError::FileIO(message) if message.contains("graph name")));

        let fit_ref = &bundle.manifest.fit_y_by_x_files[0];
        rewrite_named_entry_in_archive(
            &source_path,
            &mismatched_path,
            &fit_ref.file,
            br#"{"id":"fit-999","name":"fit-data"}"#,
        )
        .unwrap();
        let fit_error =
            validate_archive_manifest_and_entries(&mismatched_path, &bundle.manifest, &[])
                .unwrap_err();
        assert!(matches!(fit_error, AppError::FileIO(message) if message.contains("fit id")));

        let tab_ref = &bundle.manifest.tabulate_files[0];
        rewrite_named_entry_in_archive(
            &source_path,
            &mismatched_path,
            &tab_ref.file,
            br#"{"id":"tab-1","name":"wrong-tab"}"#,
        )
        .unwrap();
        let tab_error =
            validate_archive_manifest_and_entries(&mismatched_path, &bundle.manifest, &[])
                .unwrap_err();
        assert!(
            matches!(tab_error, AppError::FileIO(message) if message.contains("tabulate name"))
        );

        let snapshot_ref = &bundle.manifest.snapshot_files[0];
        rewrite_named_entry_in_archive(
            &source_path,
            &mismatched_path,
            &snapshot_ref.file,
            br#"{"id":"snap-1","name":"wrong-snapshot"}"#,
        )
        .unwrap();
        let snapshot_error =
            validate_archive_manifest_and_entries(&mismatched_path, &bundle.manifest, &[])
                .unwrap_err();
        assert!(
            matches!(snapshot_error, AppError::FileIO(message) if message.contains("snapshot name"))
        );

        let _ = std::fs::remove_file(source_path);
        let _ = std::fs::remove_file(mismatched_path);
    }

    #[test]
    fn read_project_file_rejects_v4_manifest_with_invalid_indexed_root_extension_or_shape() {
        let path = temp_project_path("v4-invalid-indexed-paths");
        let cases = vec![
            json!({ "id": "fit-1", "name": "bad-root", "file": "snapshots/data.spf", "kind": "fitYByX" }),
            json!({ "id": "fit-1", "name": "bad-ext", "file": "data/data.json", "kind": "fitYByX" }),
            json!({ "id": "fit-1", "name": "bad-shape", "file": "data/folder/data.spf", "kind": "fitYByX" }),
        ];

        for (index, fit_entry) in cases.into_iter().enumerate() {
            let manifest = json!({
                "name": "Project",
                "version": "4.0.0",
                "createdAt": "now",
                "tables": [],
                "graphs": [],
                "folders": [],
                "fitYByXFiles": [fit_entry],
                "tabulateFiles": [],
                "snapshotFiles": []
            });

            let file = std::fs::File::create(&path).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            zip.start_file("manifest.json", opts).unwrap();
            zip.write_all(serde_json::to_vec_pretty(&manifest).unwrap().as_slice())
                .unwrap();
            zip.finish().unwrap();

            let error = match read_project_file(path.to_str().unwrap()) {
                Ok(_) => panic!("expected invalid indexed path manifest read to fail"),
                Err(error) => error,
            };
            assert!(
                matches!(error, AppError::FileIO(message) if message.contains("Invalid fitYByX archive")),
                "case {} expected invalid indexed path error",
                index
            );
        }

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn read_project_file_rejects_v4_manifest_when_entry_name_differs_from_file_basename() {
        let path = temp_project_path("v4-name-basename-mismatch");
        let manifest = json!({
            "name": "Project",
            "version": "4.0.0",
            "createdAt": "now",
            "tables": [],
            "graphs": [],
            "folders": [],
            "fitYByXFiles": [
                { "id": "fit-1", "name": "DisplayName", "file": "data/data.spf", "kind": "fitYByX" }
            ],
            "tabulateFiles": [],
            "snapshotFiles": []
        });

        let file = std::fs::File::create(&path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("manifest.json", opts).unwrap();
        zip.write_all(serde_json::to_vec_pretty(&manifest).unwrap().as_slice())
            .unwrap();
        zip.start_file("data/data.spf", opts).unwrap();
        zip.write_all(br#"{"id":"fit-1","name":"DisplayName"}"#)
            .unwrap();
        zip.finish().unwrap();

        let error = match read_project_file(path.to_str().unwrap()) {
            Ok(_) => panic!("expected v4 name/path mismatch to fail"),
            Err(error) => error,
        };
        assert!(matches!(error, AppError::FileIO(message) if message.contains("basename")));

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn read_project_file_rejects_v4_manifest_with_table_body_name_mismatch() {
        let path = temp_project_path("v4-table-body-name-mismatch");
        let manifest = json!({
            "name": "Project",
            "version": "4.0.0",
            "createdAt": "now",
            "tables": [
                { "id": "table-1", "name": "data", "file": "data/data.sptb" }
            ],
            "graphs": [],
            "folders": [],
            "fitYByXFiles": [],
            "tabulateFiles": [],
            "snapshotFiles": []
        });

        let file = std::fs::File::create(&path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("manifest.json", opts).unwrap();
        zip.write_all(serde_json::to_vec_pretty(&manifest).unwrap().as_slice())
            .unwrap();
        zip.start_file("data/data.sptb", opts).unwrap();
        zip.write_all(
            br#"{"id":"table-1","name":"stale-name","sourceType":"manual","version":"1","columns":[],"rows":[]}"#,
        )
        .unwrap();
        zip.finish().unwrap();

        let error = match read_project_file(path.to_str().unwrap()) {
            Ok(_) => panic!("expected v4 table body-name mismatch to fail"),
            Err(error) => error,
        };
        assert!(matches!(error, AppError::FileIO(message) if message.contains("table name")));

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn read_project_file_rejects_v4_manifest_with_graph_body_name_mismatch() {
        let path = temp_project_path("v4-graph-body-name-mismatch");
        let manifest = json!({
            "name": "Project",
            "version": "4.0.0",
            "createdAt": "now",
            "tables": [],
            "graphs": [
                { "id": "graph-1", "name": "data", "file": "data/data.spgh" }
            ],
            "folders": [],
            "fitYByXFiles": [],
            "tabulateFiles": [],
            "snapshotFiles": []
        });

        let file = std::fs::File::create(&path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("manifest.json", opts).unwrap();
        zip.write_all(serde_json::to_vec_pretty(&manifest).unwrap().as_slice())
            .unwrap();
        zip.start_file("data/data.spgh", opts).unwrap();
        zip.write_all(br#"{"id":"graph-1","name":"stale-name","version":"1"}"#)
            .unwrap();
        zip.finish().unwrap();

        let error = match read_project_file(path.to_str().unwrap()) {
            Ok(_) => panic!("expected v4 graph body-name mismatch to fail"),
            Err(error) => error,
        };
        assert!(matches!(error, AppError::FileIO(message) if message.contains("graph name")));

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn read_project_file_rejects_v4_manifest_with_indexed_body_name_mismatch() {
        let path = temp_project_path("v4-indexed-body-name-mismatch");
        let manifest = json!({
            "name": "Project",
            "version": "4.0.0",
            "createdAt": "now",
            "tables": [],
            "graphs": [],
            "folders": [],
            "fitYByXFiles": [
                { "id": "fit-1", "name": "data", "file": "data/data.spf", "kind": "fitYByX" }
            ],
            "tabulateFiles": [],
            "snapshotFiles": [
                { "id": "snap-1", "name": "snap", "file": "snapshots/snap.spf" }
            ]
        });

        let file = std::fs::File::create(&path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("manifest.json", opts).unwrap();
        zip.write_all(serde_json::to_vec_pretty(&manifest).unwrap().as_slice())
            .unwrap();
        zip.start_file("data/data.spf", opts).unwrap();
        zip.write_all(br#"{"id":"fit-1","name":"stale-fit"}"#)
            .unwrap();
        zip.start_file("snapshots/snap.spf", opts).unwrap();
        zip.write_all(br#"{"id":"snap-1","name":"stale-snapshot"}"#)
            .unwrap();
        zip.finish().unwrap();

        let error = match read_project_file(path.to_str().unwrap()) {
            Ok(_) => panic!("expected v4 indexed body-name mismatch to fail"),
            Err(error) => error,
        };
        assert!(matches!(error, AppError::FileIO(message) if message.contains("document name")));

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn read_project_file_accepts_legacy_spf_snapshot_entry() {
        let path = temp_project_path("v4-legacy-spf-snapshot");
        let manifest = json!({
            "name": "Project",
            "version": "4.0.0",
            "createdAt": "now",
            "tables": [],
            "graphs": [],
            "folders": [],
            "fitYByXFiles": [],
            "tabulateFiles": [],
            "snapshotFiles": [
                { "id": "snap-1", "name": "snap", "file": "snapshots/snap.spf" }
            ]
        });

        let file = std::fs::File::create(&path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("manifest.json", opts).unwrap();
        zip.write_all(serde_json::to_vec_pretty(&manifest).unwrap().as_slice())
            .unwrap();
        zip.start_file("snapshots/snap.spf", opts).unwrap();
        zip.write_all(br#"{"id":"snap-1","name":"snap"}"#).unwrap();
        zip.finish().unwrap();

        let bundle = read_project_file(path.to_str().unwrap()).unwrap();
        assert_eq!(bundle.snapshots[0]["id"], "snap-1");

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn read_project_file_rejects_v4_manifest_with_missing_indexed_fit_entry() {
        let path = temp_project_path("v4-missing-fit-index");
        let manifest = json!({
            "name": "Project",
            "version": "4.0.0",
            "createdAt": "now",
            "tables": [],
            "graphs": [],
            "folders": [],
            "fitYByX": [],
            "fitYByXFolders": {},
            "tabulates": [],
            "tabulateFolders": {},
            "fitYByXFiles": [
                { "id": "fit-1", "name": "data", "file": "data/data.spf", "kind": "fitYByX" }
            ],
            "tabulateFiles": [],
            "snapshotFiles": []
        });

        let file = std::fs::File::create(&path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("manifest.json", opts).unwrap();
        zip.write_all(serde_json::to_vec_pretty(&manifest).unwrap().as_slice())
            .unwrap();
        zip.finish().unwrap();

        let error = match read_project_file(path.to_str().unwrap()) {
            Ok(_) => panic!("expected v4 archive read to fail"),
            Err(error) => error,
        };
        assert!(matches!(error, AppError::FileIO(message) if message.contains("data/data.spf")));

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn read_project_file_prefers_legacy_inline_fit_tabulate_and_aggregate_snapshots_when_indexes_absent(
    ) {
        let path = temp_project_path("legacy-inline-fallback");
        let fit = fit_doc("fit-1", "fit-inline");
        let tabulate = tabulate_doc("tab-1", "tab-inline");
        let snapshot = snapshot_doc("snap-1", "snap-inline");

        let manifest = json!({
            "name": "Project",
            "version": "3.0.0",
            "createdAt": "now",
            "tables": [],
            "graphs": [],
            "folders": [],
            "fitYByX": [fit],
            "fitYByXFolders": {"fit-1": "legacy"},
            "tabulates": [tabulate],
            "tabulateFolders": {"tab-1": "legacy"}
        });

        let file = std::fs::File::create(&path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("manifest.json", opts).unwrap();
        zip.write_all(serde_json::to_vec_pretty(&manifest).unwrap().as_slice())
            .unwrap();

        zip.start_file(".snapshots.json", opts).unwrap();
        zip.write_all(
            serde_json::to_vec(&vec![snapshot.clone()])
                .unwrap()
                .as_slice(),
        )
        .unwrap();
        zip.finish().unwrap();

        let bundle = read_project_file(path.to_str().unwrap()).unwrap();
        assert_eq!(bundle.fit_y_by_x.len(), 1);
        assert_eq!(bundle.tabulates.len(), 1);
        assert_eq!(bundle.snapshots, vec![snapshot]);

        let _ = std::fs::remove_file(path);
    }
    #[test]
    fn table_transform_file_round_trip() {
        let path = std::env::temp_dir().join(format!(
            "stats-playground-transform-{}.sptbtf",
            uuid::Uuid::new_v4()
        ));
        let definition = crate::services::table_transform_domain::TableTransformDefinition {
            id: "transform-1".to_string(),
            name: "Transpose data".to_string(),
            format_version: "1".to_string(),
            revision: 3,
            operation: crate::services::table_transform_domain::TableTransformOperation::Transpose,
            input_slots: vec![
                crate::services::table_transform_domain::TableTransformInputSlot {
                    role: "source".to_string(),
                    schema_contract: workflow_domain::SchemaContract {
                        schema_fingerprint: workflow_domain::schema_fingerprint(&[]),
                        columns: vec![],
                    },
                },
            ],
            output: crate::services::table_transform_domain::TableTransformOutput {
                table_document_id: "output-1".to_string(),
                name: "Transposed data".to_string(),
            },
        };

        write_table_transform_file(&definition, path.to_str().unwrap()).unwrap();
        let loaded = read_table_transform_file(path.to_str().unwrap()).unwrap();

        assert_eq!(loaded, definition);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn table_transform_round_trip_persists_indexed_body_and_binding() {
        let path = temp_project_path("table-transform-round-trip");
        let definition = crate::services::table_transform_domain::TableTransformDefinition {
            id: "transform-1".to_string(),
            name: "Transpose data".to_string(),
            format_version: "1".to_string(),
            revision: 3,
            operation: crate::services::table_transform_domain::TableTransformOperation::Transpose,
            input_slots: vec![
                crate::services::table_transform_domain::TableTransformInputSlot {
                    role: "source".to_string(),
                    schema_contract: workflow_domain::SchemaContract {
                        schema_fingerprint: workflow_domain::schema_fingerprint(&[]),
                        columns: vec![],
                    },
                },
            ],
            output: crate::services::table_transform_domain::TableTransformOutput {
                table_document_id: "output-1".to_string(),
                name: "Transposed data".to_string(),
            },
        };
        let binding = crate::services::table_transform_service::TableTransformProjectBinding {
            definition_id: definition.id.clone(),
            definition_revision: definition.revision,
            inputs: vec![
                crate::services::table_transform_service::TableTransformInputBinding {
                    role: "source".to_string(),
                    table_document_id: "source-1".to_string(),
                },
            ],
            output_generation: 2,
        };
        let empty = HashMap::new();
        let mut bundle = build_bundle(
            "Transforms".to_string(),
            "4.0.0".to_string(),
            "now".to_string(),
            vec![
                table_doc("source-1", "Source data"),
                table_doc("output-1", "Transposed data"),
            ],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            &empty,
            &empty,
            &empty,
            &empty,
            &empty,
            vec![],
            vec![],
        )
        .expect("build empty bundle");
        bundle.manifest.table_transform_files = vec![TableTransformEntryRef {
            id: definition.id.clone(),
            name: definition.name.clone(),
            revision: definition.revision,
            file: "transforms/transform-1.sptbtf".to_string(),
        }];
        bundle.manifest.table_transform_bindings = vec![binding.clone()];
        bundle.table_transforms = vec![definition.clone()];

        assert!(refresh_project_lineage_graph(&mut bundle).unwrap());
        write_project_archive(&bundle, path.to_str().unwrap()).unwrap();
        let loaded = read_project_file(path.to_str().unwrap()).unwrap();

        assert_eq!(loaded.table_transforms, vec![definition]);
        assert_eq!(loaded.manifest.table_transform_bindings, vec![binding]);
        assert!(loaded
            .manifest
            .lineage_graph
            .nodes
            .iter()
            .any(|node| matches!(
                node,
                workflow_domain::LineageNode::Operation(operation)
                    if operation.document_ref.as_ref().is_some_and(|reference|
                        reference.kind == ProjectDocumentKind::TableTransform
                            && reference.id == "transform-1")
            )));
        assert_eq!(
            loaded
                .manifest
                .lineage_graph
                .edges
                .iter()
                .filter(|edge| edge.source.node_id.contains("transform-1")
                    || edge.target.node_id.contains("transform-1"))
                .count(),
            2
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn validate_graph_builder_new_value_accepts_v3_axis_settings_and_rejects_unknown_fields() {
        let valid = serde_json::json!({
            "version": 3,
            "id": "gn-1",
            "name": "Graph 1",
            "datasetId": "ds-1",
            "xColumnId": "col-x",
            "yColumnId": "col-y",
            "overlayColumnId": null,
            "hiddenOverlayGroupIds": [],
            "xMode": "numeric",
            "camera": null,
            "layers": [],
            "xAxisConfig": { "min": 0, "max": 100, "inverse": true },
            "yAxisConfig": { "showMajorGrid": true, "decimals": 2 },
            "refLinesX": [{ "id": "rx1", "x": 10, "label": "X10", "style": "dashed", "color": "#E60000", "width": 1 }],
            "refLinesY": [{ "id": "ry1", "y": 50, "label": "Y50", "style": "solid", "color": "#00C853", "width": 2 }],
            "autoSpecLinesX": true,
            "autoSpecLinesY": true
        });
        validate_graph_builder_new_value(&valid).expect("v3 with axis settings must validate");

        let mut unknown = valid.clone();
        unknown.as_object_mut().unwrap().insert("transportId".into(), serde_json::json!("runtime-only"));
        assert!(validate_graph_builder_new_value(&unknown).is_err(), "runtime fields must still be rejected");

        let mut bad_type = valid.clone();
        bad_type.as_object_mut().unwrap().insert("yAxisConfig".into(), serde_json::json!("not-an-object"));
        assert!(validate_graph_builder_new_value(&bad_type).is_err(), "malformed axis config must be rejected");
    }
}
