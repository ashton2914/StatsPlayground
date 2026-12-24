use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum ConnectorKind {
    Sqlite,
    #[serde(rename = "postgresql")]
    PostgreSql,
    #[serde(rename = "mysql")]
    MySql,
    SqlServer,
    Odbc,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum AuthenticationType {
    UsernamePassword,
    Windows,
    EntraId,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum TlsMode {
    Disabled,
    Required,
    VerifyCa,
    VerifyFull,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConnectionDefinition {
    pub connector: ConnectorKind,
    pub host: String,
    pub port: u16,
    pub database: String,
    pub authentication_type: AuthenticationType,
    pub tls_mode: TlsMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tls_root_certificate_pem: Option<String>,
    pub connect_timeout_seconds: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub odbc_dsn: Option<OdbcDsnRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OdbcDsnRef {
    pub name: String,
    pub scope: OdbcDsnScope,
    pub driver: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum OdbcDsnScope {
    User,
    System,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OdbcDataSource {
    #[serde(flatten)]
    pub dsn: OdbcDsnRef,
    pub supported: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unavailable_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SavedDataLink {
    pub version: u32,
    pub name: String,
    pub definition: ConnectionDefinition,
    pub username: String,
    pub object: SourceObjectRef,
    pub imported_generation: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_draft_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_successful_refresh_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connection_profile_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DataLinkRefreshRequest {
    pub table_id: String,
    pub expected_project_revision: u64,
    pub expected_link_revision: u64,
    pub expected_generation: u64,
    #[serde(default)]
    pub replace_modified: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DataLinkRefreshOutcome {
    pub table_id: String,
    pub status: String,
    pub rows_written: Option<usize>,
    pub last_successful_refresh_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DataLinkListItem {
    pub table_id: String,
    pub name: String,
    pub table_name: String,
    pub link_revision: u64,
    pub generation: u64,
    pub locally_modified: bool,
    pub last_successful_refresh_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DataLinkListResult {
    pub items: Vec<DataLinkListItem>,
    pub project_revision: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DataLinkRefresh {
    pub table_id: String,
    pub expected_revision: u64,
    pub expected_generation: u64,
    pub replace_modified: bool,
}

#[derive(Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConnectionCredentials {
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub profile_id: Option<String>,
    #[serde(default)]
    pub use_stored_password: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum SourceObjectType {
    Table,
    View,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SourceObjectRef {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selection: Option<PostgresSelection>,
    pub catalog: Option<String>,
    pub schema: Option<String>,
    pub name: String,
    pub object_type: SourceObjectType,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PostgresSelection {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_query: Option<PostgresQueryDefinition>,
    pub columns: Vec<String>,
    pub filters: Vec<PostgresFilter>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub join_plan: Option<PostgresJoinPlan>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PostgresQueryDefinition {
    pub version: u8,
    pub sql: String,
    pub parameters: Vec<PostgresQueryParameter>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PostgresQueryParameter {
    #[serde(rename = "type")]
    pub parameter_type: PostgresParameterType,
    pub value: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, JsonSchema)]
pub enum PostgresParameterType {
    #[serde(rename = "text")]
    Text,
    #[serde(rename = "int8")]
    Int8,
    #[serde(rename = "float8")]
    Float8,
    #[serde(rename = "bool")]
    Bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PostgresQueryDescription {
    pub sql: String,
    pub parameters: Vec<PostgresQueryParameter>,
    pub preview_sql: String,
    pub preview_limit: usize,
    pub preview_fetch_limit: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PostgresJoinPlan {
    pub version: u8,
    pub joins: Vec<PostgresJoin>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PostgresJoin {
    pub source: SourceObjectRef,
    pub kind: PostgresJoinKind,
    pub keys: Vec<PostgresJoinKey>,
    pub columns: Vec<PostgresJoinColumn>,
    #[serde(default)]
    pub filters: Vec<PostgresFilter>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum PostgresJoinKind {
    Inner,
    Left,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, JsonSchema)]
pub struct PostgresJoinKey {
    pub base: String,
    pub joined: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, JsonSchema)]
pub struct PostgresJoinColumn {
    pub column: String,
    pub output: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PostgresFilter {
    pub column: String,
    pub operator: PostgresFilterOperator,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum PostgresFilterOperator {
    Equals,
    AtLeast,
    AtMost,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ConnectorCapabilities {
    pub supports_views: bool,
    pub supports_primary_keys: bool,
    pub supports_custom_query: bool,
    pub supports_cancellation: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum DataLinkErrorCategory {
    Network,
    Authentication,
    Tls,
    Permission,
    Query,
    Conversion,
    Storage,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
#[serde(rename_all = "camelCase")]
pub struct DataLinkError {
    pub category: DataLinkErrorCategory,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(skip)]
    pub(crate) diagnostic: Option<Box<crate::diagnostic_log::FailureDetail>>,
}

impl DataLinkError {
    pub fn new(category: DataLinkErrorCategory, message: impl Into<String>) -> Self {
        Self {
            category,
            message: message.into(),
            code: None,
            diagnostic: None,
        }
    }

    pub fn coded(category: DataLinkErrorCategory, code: &str, message: &str) -> Self {
        Self {
            category,
            code: Some(code.into()),
            diagnostic: None,
            message: message.into(),
        }
    }
    pub(crate) fn with_diagnostic(
        mut self,
        diagnostic: crate::diagnostic_log::FailureDetail,
    ) -> Self {
        self.diagnostic = Some(Box::new(diagnostic));
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SourceColumn {
    pub name: String,
    pub source_type: String,
    pub nullable: bool,
    pub primary_key: bool,
    pub precision: Option<u32>,
    pub scale: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SourceObject {
    pub name: String,
    pub object_type: String,
    pub columns: Vec<SourceColumn>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewResult {
    pub object_name: String,
    pub columns: Vec<SourceColumn>,
    pub rows: Vec<Vec<serde_json::Value>>,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SqliteImportSelection {
    pub source_name: String,
    pub target_name: String,
    pub action: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ImportTableSummary {
    pub source_name: String,
    pub target_name: String,
    pub action: String,
    pub rows_written: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ImportSummary {
    pub status: String,
    pub imported: Vec<ImportTableSummary>,
    pub skipped: Vec<ImportTableSummary>,
    pub failed_table: Option<String>,
    pub error: Option<String>,
    pub total_rows_written: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_link_keeps_optional_local_profile_and_rejects_secret_fields() {
        let legacy = serde_json::json!({
            "version": 1, "name": "Portable",
            "definition": {"connector":"postgresql","host":"fixture","port":5432,
                "database":"fixture","authenticationType":"usernamePassword",
                "tlsMode":"disabled","connectTimeoutSeconds":10},
            "username":"reader",
            "object":{"catalog":null,"schema":"public","name":"measurements","objectType":"table"},
            "importedGeneration":1
        });
        let old: SavedDataLink = serde_json::from_value(legacy.clone()).expect("legacy link");
        assert!(serde_json::to_value(old)
            .unwrap()
            .get("connectionProfileId")
            .is_none());
        let mut linked = legacy;
        linked["connectionProfileId"] = serde_json::json!("e71b8517-a012-45c5-87fa-ecbb20304182");
        let restored: SavedDataLink = serde_json::from_value(linked).expect("profile reference");
        assert_eq!(
            serde_json::to_value(restored).unwrap()["connectionProfileId"],
            "e71b8517-a012-45c5-87fa-ecbb20304182"
        );
        let mut definition = serde_json::json!({"connector":"postgresql","host":"fixture","port":5432,
            "database":"fixture","authenticationType":"usernamePassword",
            "tlsMode":"disabled","connectTimeoutSeconds":10});
        definition["password"] = serde_json::json!("never-persist");
        assert!(serde_json::from_value::<ConnectionDefinition>(definition).is_err());
    }

    #[test]
    fn joined_source_restores_legacy_filters_and_serializes_empty_arrays() {
        let join: PostgresJoin = serde_json::from_value(serde_json::json!({
            "source": {
                "catalog": "sales", "schema": "public", "name": "customers",
                "objectType": "table"
            },
            "kind": "left",
            "keys": [{"base": "customer_id", "joined": "id"}],
            "columns": [{"column": "id", "output": "customer_id"}]
        }))
        .expect("restore old JOIN without filters");
        assert!(join.filters.is_empty());
        let saved = serde_json::to_value(join).expect("serialize JOIN");
        assert_eq!(saved.get("filters"), Some(&serde_json::json!([])));
    }

    #[test]
    fn legacy_builder_selections_remain_unchanged_and_custom_queries_preserve_them() {
        let legacy = serde_json::json!({"columns":["id"],"filters":[]});
        let mut selection: PostgresSelection = serde_json::from_value(legacy.clone()).unwrap();
        assert!(selection.custom_query.is_none());
        assert_eq!(serde_json::to_value(&selection).unwrap(), legacy);
        selection.custom_query = Some(serde_json::from_value(serde_json::json!({
            "version":1,"sql":"SELECT $1::bigint AS id","parameters":[{"type":"int8","value":null}]
        })).unwrap());
        let restored: PostgresSelection =
            serde_json::from_value(serde_json::to_value(&selection).unwrap()).unwrap();
        assert_eq!(restored, selection);
        assert_eq!(restored.columns, vec!["id"]);
        assert_eq!(restored.custom_query.unwrap().parameters[0].value, None);
    }

    #[test]
    fn server_connection_contract_uses_camel_case_without_credentials() {
        let definition = ConnectionDefinition {
            connector: ConnectorKind::PostgreSql,
            host: "127.0.0.1".to_string(),
            port: 55432,
            database: "statsplayground_test".to_string(),
            authentication_type: AuthenticationType::UsernamePassword,
            tls_mode: TlsMode::Disabled,
            tls_root_certificate_pem: None,
            connect_timeout_seconds: 10,
            odbc_dsn: None,
        };

        let value = serde_json::to_value(definition).expect("serialize connection definition");
        assert_eq!(value["connector"], "postgresql");
        assert_eq!(value["authenticationType"], "usernamePassword");
        assert_eq!(value["connectTimeoutSeconds"], 10);
        assert!(value.get("password").is_none());
        let restored: ConnectionDefinition = serde_json::from_value(value)
            .expect("accept legacy connection without a CA certificate");
        assert!(restored.tls_root_certificate_pem.is_none());
    }

    #[test]
    fn data_link_error_serializes_as_a_structured_response() {
        let error = DataLinkError::new(
            DataLinkErrorCategory::Authentication,
            "PostgreSQL authentication failed",
        );

        let value = serde_json::to_value(error).expect("serialize DataLink error");
        assert_eq!(value["category"], "authentication");
        assert_eq!(value["message"], "PostgreSQL authentication failed");
    }
}
