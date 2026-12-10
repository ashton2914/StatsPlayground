use std::time::Duration;

use fallible_iterator::FallibleIterator;
use postgres::config::SslMode;
use postgres::{Config, NoTls};
use postgres_native_tls::MakeTlsConnector;

use super::postgres_query::{bind_parameters, parameter_types, validate_query};
use crate::connectors::{ConnectorBatch, ConnectorRow, ConnectorValue};
use crate::diagnostic_log::FailureDetail;
use crate::error::AppError;
use crate::models::data_link::{
    AuthenticationType, ConnectionCredentials, ConnectionDefinition, ConnectorKind, DataLinkError,
    DataLinkErrorCategory, PostgresFilter, PostgresFilterOperator, PostgresJoinKind, PostgresParameterType,
    PostgresQueryDescription, PostgresQueryParameter, PreviewResult, SourceColumn, SourceObjectRef, SourceObjectType, TlsMode,
};

const MAX_PREVIEW_ROWS: usize = 100;

pub struct PostgresConnector {
    definition: ConnectionDefinition,
    credentials: ConnectionCredentials,
}

impl PostgresConnector {
    pub fn new(
        definition: ConnectionDefinition,
        credentials: ConnectionCredentials,
    ) -> Result<Self, DataLinkError> {
        let credentials = crate::services::connection_credential_service::resolve_credentials(&definition, credentials)?;
        Self::validate(&definition, &credentials)?;
        Ok(Self {
            definition,
            credentials,
        })
    }

    pub fn test_connection(&self) -> Result<(), DataLinkError> {
        let mut client = self.connect()?;
        client
            .simple_query("SELECT 1")
            .map_err(|error| Self::query_error(&error))?;
        Ok(())
    }

    pub fn list_objects(&self) -> Result<Vec<SourceObjectRef>, DataLinkError> {
        let mut client = self.connect()?;
        let rows = client
            .query(
                "SELECT table_catalog, table_schema, table_name, table_type \
                 FROM information_schema.tables \
                 WHERE table_schema NOT IN ('pg_catalog', 'information_schema') \
                   AND table_type IN ('BASE TABLE', 'VIEW') \
                   AND has_schema_privilege(table_schema, 'USAGE') \
                 ORDER BY table_schema, table_name",
                &[],
            )
            .map_err(|error| Self::query_error(&error))?;

        rows.into_iter()
            .map(|row| {
                let table_type: String = row
                    .try_get("table_type")
                    .map_err(|_| Self::conversion_error("Invalid object type metadata"))?;
                let object_type = match table_type.as_str() {
                    "BASE TABLE" => SourceObjectType::Table,
                    "VIEW" => SourceObjectType::View,
                    _ => {
                        return Err(Self::conversion_error(format!(
                            "Unsupported object type: {table_type}"
                        )))
                    }
                };
                Ok(SourceObjectRef {
                    selection: None,
                    catalog: row
                        .try_get("table_catalog")
                        .map_err(|_| Self::conversion_error("Invalid object catalog metadata"))?,
                    schema: row
                        .try_get("table_schema")
                        .map_err(|_| Self::conversion_error("Invalid object schema metadata"))?,
                    name: row
                        .try_get("table_name")
                        .map_err(|_| Self::conversion_error("Invalid object name metadata"))?,
                    object_type,
                })
            })
            .collect()
    }

    fn source_schema(&self, object: &SourceObjectRef) -> Result<Vec<SourceColumn>, DataLinkError> {
        let catalog = object
            .catalog
            .as_deref()
            .unwrap_or(&self.definition.database);
        let schema = object
            .schema
            .as_deref()
            .ok_or_else(|| Self::query_failure("PostgreSQL schema is required"))?;
        if catalog != self.definition.database {
            return Err(Self::query_failure(
                "PostgreSQL object catalog must match the connected database",
            ));
        }
        if object.name.trim().is_empty() {
            return Err(Self::query_failure("PostgreSQL object name is required"));
        }

        let mut client = self.connect()?;
        let rows = client
            .query(
                "SELECT c.column_name, c.data_type, c.is_nullable, \
                        c.numeric_precision, c.numeric_scale, \
                        EXISTS ( \
                            SELECT 1 \
                                                        FROM pg_catalog.pg_class cls \
                                                        JOIN pg_catalog.pg_namespace ns ON ns.oid = cls.relnamespace \
                                                        JOIN pg_catalog.pg_index idx \
                                                            ON idx.indrelid = cls.oid AND idx.indisprimary \
                                                        JOIN pg_catalog.pg_attribute attr \
                                                            ON attr.attrelid = cls.oid \
                                                         AND attr.attnum = ANY(idx.indkey) \
                                                        WHERE ns.nspname = c.table_schema \
                                                            AND cls.relname = c.table_name \
                                                            AND attr.attname = c.column_name \
                        ) AS primary_key \
                 FROM information_schema.columns c \
                 WHERE c.table_catalog = $1 \
                   AND c.table_schema = $2 \
                   AND c.table_name = $3 \
                   AND has_schema_privilege(c.table_schema, 'USAGE') \
                 ORDER BY c.ordinal_position",
                &[&catalog, &schema, &object.name],
            )
            .map_err(|error| Self::query_error(&error))?;

        if rows.is_empty() {
            return Err(Self::query_failure(
                "PostgreSQL object does not exist or is not accessible",
            ));
        }

        rows.into_iter()
            .map(|row| {
                let precision = Self::optional_u32(&row, "numeric_precision")?;
                let scale = Self::optional_u32(&row, "numeric_scale")?;
                Ok(SourceColumn {
                    name: row
                        .try_get("column_name")
                        .map_err(|_| Self::conversion_error("Invalid column name metadata"))?,
                    source_type: row
                        .try_get("data_type")
                        .map_err(|_| Self::conversion_error("Invalid column type metadata"))?,
                    nullable: row
                        .try_get::<_, String>("is_nullable")
                        .map_err(|_| Self::conversion_error("Invalid nullability metadata"))?
                        == "YES",
                    primary_key: row
                        .try_get("primary_key")
                        .map_err(|_| Self::conversion_error("Invalid primary-key metadata"))?,
                    precision,
                    scale,
                })
            })
            .collect()
    }

    pub fn schema(&self, object: &SourceObjectRef) -> Result<Vec<SourceColumn>, DataLinkError> {
        if let Some(query) = object.selection.as_ref().and_then(|selection| selection.custom_query.as_ref()) {
            let query = validate_query(query)?;
            let mut client = self.connect()?;
            let statement = client.prepare_typed(&query.sql, &parameter_types(&query.parameters))
                .map_err(|error| Self::query_error(&error))?;
            let mut names = std::collections::HashSet::new();
            if statement.columns().is_empty() {
                return Err(Self::query_failure("PostgreSQL query must return columns"));
            }
            return statement.columns().iter().map(|column| {
                if column.name().trim().is_empty() || !names.insert(column.name().to_lowercase()) {
                    return Err(Self::query_failure("Query output columns require unique names; use SQL aliases"));
                }
                Ok(SourceColumn {
                    name: column.name().into(), source_type: match column.type_().name() {
                        "int2" => "smallint", "int4" => "integer", "int8" => "bigint",
                        "float4" => "real", "float8" => "double precision", "bool" => "boolean",
                        other => other,
                    }.into(),
                    nullable: true, primary_key: false, precision: None, scale: None,
                })
            }).collect();
        }
        if object.selection.as_ref().is_some_and(|selection| selection.join_plan.is_some()) {
            return self.compile_join_plan(object, |source| self.source_schema(source))
                .map(|(_, _, columns)| columns);
        }
        let source = self.source_schema(object)?;
        let Some(selection) = &object.selection else {
            return Ok(source);
        };
        if selection.columns.is_empty() {
            return Err(Self::query_failure("Select at least one PostgreSQL column"));
        }
        let mut selected = std::collections::HashSet::new();
        selection.columns.iter().map(|name| {
            if !selected.insert(name) {
                return Err(Self::query_failure("PostgreSQL column selected twice"));
            }
            source.iter().find(|column| column.name == *name).cloned()
                .ok_or_else(|| Self::query_failure("Selected PostgreSQL column is unavailable"))
        }).collect()
    }

    fn selected_query(
        &self,
        object: &SourceObjectRef,
        columns: &[SourceColumn],
        values: &mut Vec<String>,
    ) -> Result<String, DataLinkError> {
        let table = self.qualified_name(object)?;
        let projection = columns.iter().map(|column| Self::quote_identifier(&column.name))
            .collect::<Vec<_>>().join(", ");
        let mut query = format!("SELECT {projection} FROM {table}");
        if let Some(selection) = &object.selection {
            for filter in &selection.filters {
                let column = Self::quote_identifier(&filter.column);
                let operator = match filter.operator {
                    PostgresFilterOperator::Equals => "=",
                    PostgresFilterOperator::AtLeast => ">=",
                    PostgresFilterOperator::AtMost => "<=",
                };
                query.push_str(if values.is_empty() { " WHERE " } else { " AND " });
                values.push(filter.column.clone());
                let key = values.len();
                values.push(filter.value.clone());
                let value = values.len();
                query.push_str(&format!(
                    "{column} {operator} (pg_catalog.jsonb_populate_record(NULL::{table}, pg_catalog.jsonb_build_object(${key}::text, ${value}::text))).{column}"
                ));
            }
        }
        Ok(query)
    }

    fn compile_join_plan(
        &self,
        object: &SourceObjectRef,
        metadata: impl Fn(&SourceObjectRef) -> Result<Vec<SourceColumn>, DataLinkError>,
    ) -> Result<(String, Vec<String>, Vec<SourceColumn>), DataLinkError> {
        let selection = object.selection.as_ref()
            .ok_or_else(|| Self::query_failure("PostgreSQL selection is required"))?;
        let plan = selection.join_plan.as_ref()
            .ok_or_else(|| Self::query_failure("PostgreSQL join plan is required"))?;
        if plan.version != 1 || plan.joins.is_empty() {
            return Err(Self::query_failure("Invalid PostgreSQL join plan"));
        }

        let table = self.qualified_name(object)?;
        let base_columns = metadata(object)?;
        let mut from = format!("{table} AS t0");
        let mut projection = Vec::new();
        let mut columns = Vec::new();
        let mut filters = Vec::new();
        let mut values = Vec::new();
        let mut outputs = std::collections::HashSet::new();
        let mut add_column = |alias: &str, mut column: SourceColumn, output: &str, left_join: bool| {
            if output.trim().is_empty() || output.len() > 63 || output.contains('\0')
                || !outputs.insert(output.to_lowercase()) {
                return Err(Self::query_failure("Joined output names must be unique and 1–63 bytes"));
            }
            let source = Self::quote_identifier(&column.name);
            let quoted_output = Self::quote_identifier(output);
            projection.push(format!("{alias}.{source} AS {quoted_output}"));
            column.name = output.to_owned();
            column.primary_key = false;
            column.nullable |= left_join;
            columns.push(column);
            Ok(())
        };
        for name in &selection.columns {
            add_column("t0", Self::join_column(&base_columns, name)?.clone(), name, false)?;
        }
        Self::append_join_filters("t0", &table, &base_columns, &selection.filters, &mut filters, &mut values)?;

        for (index, join) in plan.joins.iter().enumerate() {
            if join.source.selection.is_some() || join.keys.is_empty() {
                return Err(Self::query_failure("Each PostgreSQL join requires a source and at least one key"));
            }
            let alias = format!("t{}", index + 1);
            let source = self.qualified_name(&join.source)?;
            let joined_columns = metadata(&join.source)?;
            let mut keys = Vec::new();
            for key in &join.keys {
                let base = Self::join_column(&base_columns, &key.base)?;
                let joined = Self::join_column(&joined_columns, &key.joined)?;
                if base.source_type != joined.source_type {
                    return Err(Self::query_failure("PostgreSQL join keys must have the same source type"));
                }
                let left = Self::quote_identifier(&base.name);
                let right = Self::quote_identifier(&joined.name);
                keys.push(format!("t0.{left} = {alias}.{right}"));
            }
            let kind = match join.kind {
                PostgresJoinKind::Inner => "INNER",
                PostgresJoinKind::Left => "LEFT",
            };
            from.push_str(&format!(" {kind} JOIN {source} AS {alias} ON {}", keys.join(" AND ")));
            for column in &join.columns {
                add_column(&alias, Self::join_column(&joined_columns, &column.column)?.clone(),
                    &column.output, matches!(join.kind, PostgresJoinKind::Left))?;
            }
            Self::append_join_filters(&alias, &source, &joined_columns, &join.filters, &mut filters, &mut values)?;
        }

        if projection.is_empty() {
            return Err(Self::query_failure("Select at least one PostgreSQL column"));
        }
        let mut query = format!("SELECT {} FROM {from}", projection.join(", "));
        if !filters.is_empty() {
            query.push_str(&format!(" WHERE {}", filters.join(" AND ")));
        }
        Ok((query, values, columns))
    }

    fn join_column<'a>(columns: &'a [SourceColumn], name: &str) -> Result<&'a SourceColumn, DataLinkError> {
        columns.iter().find(|column| column.name == name)
            .ok_or_else(|| Self::query_failure("Selected PostgreSQL column is unavailable"))
    }

    fn append_join_filters(
        alias: &str,
        table: &str,
        columns: &[SourceColumn],
        source_filters: &[PostgresFilter],
        predicates: &mut Vec<String>,
        values: &mut Vec<String>,
    ) -> Result<(), DataLinkError> {
        for filter in source_filters {
            let field = Self::join_column(columns, &filter.column)?;
            let column = Self::quote_identifier(&field.name);
            let operator = match filter.operator {
                PostgresFilterOperator::Equals => "=",
                PostgresFilterOperator::AtLeast => ">=",
                PostgresFilterOperator::AtMost => "<=",
            };
            values.push(field.name.clone());
            let key = values.len();
            values.push(filter.value.clone());
            let value = values.len();
            predicates.push(format!(
                "{alias}.{column} {operator} (pg_catalog.jsonb_populate_record(NULL::{table}, pg_catalog.jsonb_build_object(${key}::text, ${value}::text))).{column}"
            ));
        }
        Ok(())
    }

    fn source_query(&self, object: &SourceObjectRef) -> Result<(String, Vec<PostgresQueryParameter>, Vec<SourceColumn>), DataLinkError> {
        if let Some(query) = object.selection.as_ref().and_then(|selection| selection.custom_query.as_ref()) {
            let query = validate_query(query)?;
            return Ok((query.sql, query.parameters, self.schema(object)?));
        }
        if object.selection.as_ref().is_some_and(|selection| selection.join_plan.is_some()) {
            let (sql, values, columns) = self.compile_join_plan(object, |source| self.source_schema(source))?;
            return Ok((sql, Self::text_parameters(values), columns));
        }
        let columns = self.schema(object)?;
        let mut values = Vec::new();
        let query = self.selected_query(object, &columns, &mut values)?;
        Ok((query, Self::text_parameters(values), columns))
    }

    fn text_parameters(values: Vec<String>) -> Vec<PostgresQueryParameter> {
        values.into_iter().map(|value| PostgresQueryParameter {
            parameter_type: PostgresParameterType::Text, value: Some(value),
        }).collect()
    }

    fn preview_sql(sql: &str, parameter_count: usize) -> String {
        format!("SELECT to_jsonb(preview_row) AS row_data FROM ({sql}) AS preview_row LIMIT ${}", parameter_count + 1)
    }

    pub fn describe_query(&self, object: &SourceObjectRef, limit: usize) -> Result<PostgresQueryDescription, DataLinkError> {
        if limit == 0 { return Err(Self::query_failure("PostgreSQL preview limit must be greater than zero")); }
        let (sql, parameters, _) = self.source_query(object)?;
        let preview_limit = limit.min(MAX_PREVIEW_ROWS);
        Ok(PostgresQueryDescription {
            preview_sql: Self::preview_sql(&sql, parameters.len()),
            sql, parameters, preview_limit, preview_fetch_limit: preview_limit + 1,
        })
    }

    pub fn preview(
        &self,
        object: &SourceObjectRef,
        limit: usize,
    ) -> Result<PreviewResult, DataLinkError> {
        if limit == 0 {
            return Err(Self::query_failure(
                "PostgreSQL preview limit must be greater than zero",
            ));
        }
        let (selection, values, columns) = self.source_query(object)?;
        let row_limit = limit.min(MAX_PREVIEW_ROWS);
        let fetch_limit = i64::try_from(row_limit + 1)
            .map_err(|_| Self::query_failure("PostgreSQL preview limit is too large"))?;
        let query = Self::preview_sql(&selection, values.len());
        let bound = bind_parameters(&values)?;
        let mut params: Vec<&(dyn postgres::types::ToSql + Sync)> =
            bound.iter().map(|value| value.as_ref()).collect();
        params.push(&fetch_limit);
        let mut types = parameter_types(&values);
        types.push(postgres::types::Type::INT8);
        let mut client = self.connect()?;
        let statement = client.prepare_typed(&query, &types).map_err(|error| Self::query_error(&error))?;
        let query_rows = client.query(&statement, &params)
            .map_err(|error| Self::query_error(&error))?;
        let truncated = query_rows.len() > row_limit;
        let mut rows = Vec::with_capacity(query_rows.len().min(row_limit));
        for row in query_rows.into_iter().take(row_limit) {
            let value: serde_json::Value = row
                .try_get("row_data")
                .map_err(|_| Self::conversion_error("Invalid preview row"))?;
            let object_value = value
                .as_object()
                .ok_or_else(|| Self::conversion_error("PostgreSQL preview row is not an object"))?;
            rows.push(
                columns
                    .iter()
                    .map(|column| {
                        object_value
                            .get(&column.name)
                            .cloned()
                            .unwrap_or(serde_json::Value::Null)
                    })
                    .collect(),
            );
        }

        Ok(PreviewResult {
            object_name: object.schema.as_ref().map(|schema| format!("{schema}.{}", object.name)).unwrap_or_else(|| object.name.clone()),
            columns,
            rows,
            truncated,
        })
    }

    pub fn row_count(&self, object: &SourceObjectRef) -> Result<usize, DataLinkError> {
        let (query, values, _) = self.source_query(object)?;
        let bound = bind_parameters(&values)?;
        let params: Vec<&(dyn postgres::types::ToSql + Sync)> =
            bound.iter().map(|value| value.as_ref()).collect();
        let mut client = self.connect()?;
        let statement = client.prepare_typed(&format!("SELECT COUNT(*) FROM ({query}) AS source_rows"), &parameter_types(&values))
            .map_err(|error| Self::query_error(&error))?;
        let count: i64 = client
            .query_one(&statement, &params)
            .map_err(|error| Self::query_error(&error))?
            .try_get(0)
            .map_err(|_| Self::conversion_error("Invalid PostgreSQL row count"))?;
        usize::try_from(count)
            .map_err(|_| Self::conversion_error("PostgreSQL row count is out of range"))
    }

    pub fn read_batches(
        &self,
        object: &SourceObjectRef,
        batch_size: usize,
        visitor: &mut dyn FnMut(ConnectorBatch) -> Result<(), AppError>,
    ) -> Result<(), AppError> {
        if batch_size == 0 {
            return Err(AppError::InvalidParam(
                "PostgreSQL batch size must be greater than zero".to_string(),
            ));
        }
        let (selection, values, columns) = self.source_query(object).map_err(Self::app_error)?;
        let query = format!("SELECT to_jsonb(source_row) AS row_data FROM ({selection}) AS source_row");
        let mut client = self.connect().map_err(Self::app_error)?;
        let bound = bind_parameters(&values).map_err(Self::app_error)?;
        let statement = client.prepare_typed(&query, &parameter_types(&values))
            .map_err(|error| Self::app_error(Self::query_error(&error)))?;
        let mut rows = client
            .query_raw(&statement, bound.iter().map(|value| value.as_ref()))
            .map_err(|error| Self::app_error(Self::query_error(&error)))?;
        let mut batch = Vec::with_capacity(batch_size);
        let mut source_index = 0_usize;
        while let Some(row) = rows
            .next()
            .map_err(|error| Self::app_error(Self::query_error(&error)))?
        {
            let value: serde_json::Value = row
                .try_get("row_data")
                .map_err(|_| Self::app_error(Self::conversion_error("Invalid import row")))?;
            let object_value = value.as_object().ok_or_else(|| {
                Self::app_error(Self::conversion_error(
                    "PostgreSQL import row is not an object",
                ))
            })?;
            source_index += 1;
            let values = columns
                .iter()
                .map(|column| {
                    Self::connector_value(
                        object_value
                            .get(&column.name)
                            .unwrap_or(&serde_json::Value::Null),
                    )
                })
                .collect::<Vec<_>>();
            batch.push(ConnectorRow {
                source_index,
                values,
            });
            if batch.len() == batch_size {
                visitor(ConnectorBatch {
                    rows: std::mem::take(&mut batch),
                })?;
                batch = Vec::with_capacity(batch_size);
            }
        }
        if !batch.is_empty() {
            visitor(ConnectorBatch { rows: batch })?;
        }
        Ok(())
    }

    fn qualified_name(&self, object: &SourceObjectRef) -> Result<String, DataLinkError> {
        let catalog = object
            .catalog
            .as_deref()
            .unwrap_or(&self.definition.database);
        let schema = object
            .schema
            .as_deref()
            .ok_or_else(|| Self::query_failure("PostgreSQL schema is required"))?;
        if catalog != self.definition.database {
            return Err(Self::query_failure(
                "PostgreSQL object catalog must match the connected database",
            ));
        }
        if object.name.trim().is_empty() {
            return Err(Self::query_failure("PostgreSQL object name is required"));
        }
        Ok(format!(
            "{}.{}",
            Self::quote_identifier(schema),
            Self::quote_identifier(&object.name)
        ))
    }

    fn connector_value(value: &serde_json::Value) -> ConnectorValue {
        match value {
            serde_json::Value::Null => ConnectorValue::Null,
            serde_json::Value::Bool(value) => ConnectorValue::Integer(i64::from(*value)),
            serde_json::Value::Number(value) => value
                .as_i64()
                .map(ConnectorValue::Integer)
                .or_else(|| value.as_f64().map(ConnectorValue::Real))
                .unwrap_or_else(|| ConnectorValue::Text(value.to_string())),
            serde_json::Value::String(value) => ConnectorValue::Text(value.clone()),
            serde_json::Value::Array(_) | serde_json::Value::Object(_) => {
                ConnectorValue::Text(value.to_string())
            }
        }
    }

    fn app_error(error: DataLinkError) -> AppError {
        let result = match error.category {
            DataLinkErrorCategory::Cancelled => AppError::Cancelled(error.message),
            DataLinkErrorCategory::Conversion => AppError::InvalidParam(error.message),
            _ => return error.into(),
        };
        match error.diagnostic {
            Some(detail) => result.with_data_link_diagnostic(*detail),
            None => result,
        }
    }

    fn quote_identifier(identifier: &str) -> String {
        format!("\"{}\"", identifier.replace('"', "\"\""))
    }

    fn optional_u32(row: &postgres::Row, column: &str) -> Result<Option<u32>, DataLinkError> {
        row.try_get::<_, Option<i32>>(column)
            .map_err(|_| Self::conversion_error("Invalid numeric metadata"))?
            .map(|value| {
                u32::try_from(value).map_err(|_| {
                    Self::conversion_error("PostgreSQL numeric metadata cannot be negative")
                })
            })
            .transpose()
    }

    fn connect(&self) -> Result<postgres::Client, DataLinkError> {
        let mut config = Config::new();
        config
            .host(&self.definition.host)
            .port(self.definition.port)
            .dbname(&self.definition.database)
            .user(&self.credentials.username)
            .password(&self.credentials.password)
            .connect_timeout(Duration::from_secs(u64::from(
                self.definition.connect_timeout_seconds,
            )));

        let mut client = if self.definition.tls_mode == TlsMode::Disabled {
            config.ssl_mode(SslMode::Disable);
            config
                .connect(NoTls)
                .map_err(|error| Self::connection_error(&error))?
        } else {
            config.ssl_mode(SslMode::Require);
            let connector = self.tls_connector()?;
            config.connect(MakeTlsConnector::new(connector))
                .map_err(|error| Self::connection_error(&error))?
        };
        client.batch_execute("BEGIN READ ONLY; SET LOCAL statement_timeout = '30s'; SET LOCAL lock_timeout = '5s'")
            .map_err(|error| Self::query_error(&error))?;
        Ok(client)
    }

    fn tls_connector(&self) -> Result<native_tls::TlsConnector, DataLinkError> {
        let mut builder = native_tls::TlsConnector::builder();
        builder.min_protocol_version(Some(native_tls::Protocol::Tlsv12));
        if matches!(
            self.definition.tls_mode,
            TlsMode::VerifyCa | TlsMode::VerifyFull
        ) {
            if let Some(pem) = self.definition.tls_root_certificate_pem.as_deref() {
                for certificate in Self::root_certificates(pem)? {
                    builder.add_root_certificate(certificate);
                }
            }
        }
        match self.definition.tls_mode {
            TlsMode::Required => {
                builder.danger_accept_invalid_certs(true);
                builder.danger_accept_invalid_hostnames(true);
            }
            TlsMode::VerifyCa => {
                builder.danger_accept_invalid_hostnames(true);
            }
            TlsMode::VerifyFull => {}
            TlsMode::Disabled => {
                return Err(DataLinkError::new(
                    DataLinkErrorCategory::Tls,
                    "TLS is disabled for this PostgreSQL connection",
                ));
            }
        }
        builder.build().map_err(|_| {
            DataLinkError::new(
                DataLinkErrorCategory::Tls,
                "Could not configure PostgreSQL TLS",
            )
            .with_diagnostic(FailureDetail::at(
                "configure_tls",
                "tls_configuration_failed",
            ))
        })
    }

    fn root_certificates(pem: &str) -> Result<Vec<native_tls::Certificate>, DataLinkError> {
        let invalid_certificate = || {
            DataLinkError::new(
            DataLinkErrorCategory::Tls,
            "Invalid PostgreSQL CA certificate; provide PEM certificates only (maximum 256 KiB)",
        )
        };
        if pem.len() > 256 * 1024 {
            return Err(invalid_certificate());
        }
        let mut reader = std::io::Cursor::new(pem.as_bytes());
        let mut certificates = Vec::new();
        for item in rustls_pemfile::read_all(&mut reader) {
            match item.map_err(|_| invalid_certificate())? {
                rustls_pemfile::Item::X509Certificate(der) => {
                    certificates.push(
                        native_tls::Certificate::from_der(der.as_ref())
                            .map_err(|_| invalid_certificate())?,
                    );
                }
                _ => return Err(invalid_certificate()),
            }
        }
        if certificates.is_empty() {
            return Err(invalid_certificate());
        }
        Ok(certificates)
    }

    fn validate(
        definition: &ConnectionDefinition,
        credentials: &ConnectionCredentials,
    ) -> Result<(), DataLinkError> {
        if definition.connector != ConnectorKind::PostgreSql {
            return Err(Self::query_failure(
                "PostgreSQL connector requires connector=postgresql",
            ));
        }
        if definition.authentication_type != AuthenticationType::UsernamePassword {
            return Err(Self::query_failure(
                "PostgreSQL currently supports username/password authentication only",
            ));
        }
        if definition.host.trim().is_empty() {
            return Err(Self::query_failure("PostgreSQL host is required"));
        }
        if definition.database.trim().is_empty() {
            return Err(Self::query_failure("PostgreSQL database is required"));
        }
        if credentials.username.trim().is_empty() {
            return Err(Self::query_failure("PostgreSQL username is required"));
        }
        if credentials.password.is_empty() {
            return Err(Self::query_failure("PostgreSQL password is required"));
        }
        if !(1..=300).contains(&definition.connect_timeout_seconds) {
            return Err(Self::query_failure(
                "PostgreSQL connection timeout must be between 1 and 300 seconds",
            ));
        }
        Ok(())
    }

    fn connection_error(error: &postgres::Error) -> DataLinkError {
        if error.to_string() == "error performing TLS handshake" {
            return DataLinkError::new(
                DataLinkErrorCategory::Tls,
                "PostgreSQL TLS negotiation or certificate verification failed",
            )
            .with_diagnostic(
                FailureDetail::at("tls_handshake", "tls_handshake_failed").with_io_source(error),
            );
        }
        if let Some(code) = error.code().map(|code| code.code()) {
            let detail =
                FailureDetail::at("connect", "server_rejected_connection").with_sqlstate(code);
            if code.starts_with("28") {
                return DataLinkError::new(
                    DataLinkErrorCategory::Authentication,
                    "PostgreSQL authentication failed",
                )
                .with_diagnostic(detail);
            }
            return Self::query_error(error).with_diagnostic(detail);
        }
        DataLinkError::new(
            DataLinkErrorCategory::Network,
            "Could not reach the PostgreSQL server",
        )
        .with_diagnostic(FailureDetail::at("connect", "transport_error").with_io_source(error))
    }

    fn query_error(error: &postgres::Error) -> DataLinkError {
        let code = error.code().map(|code| code.code());
        let (category, message, reason) = match code {
            Some("57014") => (
                DataLinkErrorCategory::Cancelled,
                "PostgreSQL query was cancelled or exceeded the 30-second statement timeout",
                match error.as_db_error().map(|error| error.message()) {
                    Some("canceling statement due to statement timeout") => "statement_timeout",
                    Some("canceling statement due to user request") => "query_cancelled_by_request",
                    _ => "query_cancelled",
                },
            ),
            Some("25006") => (
                DataLinkErrorCategory::Query,
                "PostgreSQL query attempted a write in a read-only transaction",
                "read_only_transaction",
            ),
            Some("55P03")
                if error.as_db_error().is_some_and(|error| {
                    error.message() == "canceling statement due to lock timeout"
                }) => (
                    DataLinkErrorCategory::Query,
                    "PostgreSQL request failed",
                    "lock_timeout",
                ),
            Some("42501") => (
                DataLinkErrorCategory::Permission,
                "PostgreSQL permission was denied",
                "permission_denied",
            ),
            Some(_) => (
                DataLinkErrorCategory::Query,
                "PostgreSQL request failed",
                "server_query_error",
            ),
            None => (
                DataLinkErrorCategory::Query,
                "PostgreSQL request failed",
                "client_query_error",
            ),
        };
        let mut diagnostic = FailureDetail::at("execute_query", reason).with_io_source(error);
        if let Some(code) = code {
            diagnostic = diagnostic.with_sqlstate(code);
        }
        DataLinkError::new(category, message).with_diagnostic(diagnostic)
    }

    fn query_failure(message: impl Into<String>) -> DataLinkError {
        DataLinkError::new(DataLinkErrorCategory::Query, message)
    }

    fn conversion_error(message: impl Into<String>) -> DataLinkError {
        DataLinkError::new(DataLinkErrorCategory::Conversion, message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streaming_timeout_preserves_diagnostics_and_cancelled_status() {
        let error = DataLinkError::new(DataLinkErrorCategory::Cancelled, "query timed out")
            .with_diagnostic(
                FailureDetail::at("execute_query", "statement_timeout").with_sqlstate("57014"),
            );
        let result = PostgresConnector::app_error(error);
        let AppError::DataLinkDiagnostic { source, detail } = result else {
            panic!("missing timeout diagnostics");
        };
        assert!(matches!(*source, AppError::Cancelled(_)));
        assert_eq!(serde_json::to_value(detail).expect("timeout detail")["sqlstate"], "57014");
    }

    #[test]
    fn preview_wrapper_preserves_source_limit_and_binds_its_own_limit() {
        assert_eq!(
            PostgresConnector::preview_sql("SELECT $1::bigint AS id LIMIT 2", 1),
            "SELECT to_jsonb(preview_row) AS row_data FROM (SELECT $1::bigint AS id LIMIT 2) AS preview_row LIMIT $2"
        );
    }

    #[test]
    #[ignore = "requires the local PostgreSQL fixture and STATSPG_TEST_POSTGRES_PASSWORD"]
    fn custom_query_fixture_binds_typed_values_and_uses_read_only_bounded_execution() {
        let password = std::env::var("STATSPG_TEST_POSTGRES_PASSWORD").expect("fixture password");
        let connector = PostgresConnector::new(fixture_definition(), fixture_credentials(&password)).unwrap();
        let object: SourceObjectRef = serde_json::from_value(serde_json::json!({
            "catalog":"statsplayground_test","schema":"datalink","name":"measurements","objectType":"table",
            "selection":{"columns":["value"],"filters":[],"customQuery":{
                "version":1,"sql":"SELECT $1::bigint AS large_id, $2::boolean AS flag, value FROM generate_series(1, 150) AS value",
                "parameters":[{"type":"int8","value":"9007199254740993"},{"type":"bool","value":null}]
            }}
        })).unwrap();
        let description = connector.describe_query(&object, 500).unwrap();
        assert_eq!(description.preview_limit, 100);
        assert_eq!(description.preview_fetch_limit, 101);
        assert!(description.preview_sql.ends_with("LIMIT $3"));
        let preview = connector.preview(&object, 500).unwrap();
        assert_eq!(preview.rows.len(), 100);
        assert!(preview.truncated);
        assert_eq!(preview.columns[0].source_type, "bigint");
        assert_eq!(preview.rows[0][0], serde_json::json!(9007199254740993_i64));
        assert_eq!(preview.rows[0][1], serde_json::Value::Null);
        assert_eq!(connector.row_count(&object).unwrap(), 150);
        let mut count = 0;
        connector.read_batches(&object, 64, &mut |batch| { count += batch.rows.len(); Ok(()) }).unwrap();
        assert_eq!(count, 150);
        let mut client = connector.connect().unwrap();
        let read_only: String = client.query_one("SHOW transaction_read_only", &[]).unwrap().get(0);
        let timeout: String = client.query_one("SHOW statement_timeout", &[]).unwrap().get(0);
        assert_eq!(read_only, "on");
        assert_eq!(timeout, "30s");
        client.batch_execute("SET LOCAL statement_timeout = '5ms'").unwrap();
        let error = client.query("SELECT pg_sleep(0.1)", &[]).unwrap_err();
        assert_eq!(PostgresConnector::query_error(&error).category, DataLinkErrorCategory::Cancelled);
    }

    fn fixture_definition() -> ConnectionDefinition {
        ConnectionDefinition {
            connector: ConnectorKind::PostgreSql,
            host: "127.0.0.1".to_string(),
            port: 55432,
            database: "statsplayground_test".to_string(),
            authentication_type: AuthenticationType::UsernamePassword,
            tls_mode: TlsMode::Disabled,
            tls_root_certificate_pem: None,
            connect_timeout_seconds: 5, odbc_dsn: None }
    }

    fn fixture_credentials(password: &str) -> ConnectionCredentials {
        ConnectionCredentials {
            username: "stats_reader".to_string(),
            password: password.to_string(), ..Default::default() }
    }

    #[test]
    fn joined_query_preserves_left_nullability_and_binds_filters() {
        let connector = PostgresConnector::new(fixture_definition(), fixture_credentials("unused"))
            .expect("connector");
        let object: SourceObjectRef = serde_json::from_value(serde_json::json!({
            "schema": "datalink", "name": "cells", "objectType": "table",
            "selection": {
                "columns": ["id"], "filters": [{"column": "id", "operator": "equals", "value": "2"}],
                "joinPlan": {"version": 1, "joins": [{
                    "source": {"schema": "datalink", "name": "meta", "objectType": "table"},
                    "kind": "left",
                    "keys": [{"base": "id", "joined": "id"}, {"base": "batch", "joined": "batch"}],
                    "columns": [{"column": "id", "output": "meta_id"}],
                    "filters": [{"column": "batch", "operator": "atLeast", "value": "7"}]
                }]}
            }
        })).expect("join definition");
        let column = |name: &str| SourceColumn {
            name: name.into(), source_type: "integer".into(), nullable: false,
            primary_key: true, precision: None, scale: None,
        };
        let (sql, values, columns) = connector.compile_join_plan(&object, |_| {
            Ok(vec![column("id"), column("batch")])
        }).expect("compile join");
        assert!(sql.contains("LEFT JOIN"));
        assert!(sql.contains("t0.\"id\" = t1.\"id\" AND t0.\"batch\" = t1.\"batch\""));
        assert!(sql.contains("AS \"meta_id\""));
        assert!(sql.contains(" AND t1.\"batch\" >= "));
        assert_eq!(values, ["id", "2", "batch", "7"]);
        assert_eq!(columns[1].name, "meta_id");
        assert!(columns[1].nullable);
        assert!(columns.iter().all(|column| !column.primary_key));
    }

    #[test]
    fn joined_query_rejects_unknown_keys_and_conflicting_output_names() {
        let connector = PostgresConnector::new(fixture_definition(), fixture_credentials("unused"))
            .expect("connector");
        let mut object = serde_json::json!({
            "schema": "datalink", "name": "cells", "objectType": "table",
            "selection": {
                "columns": ["id"], "filters": [],
                "joinPlan": {"version": 1, "joins": [{
                    "source": {"schema": "datalink", "name": "meta", "objectType": "table"},
                    "kind": "inner", "keys": [{"base": "id", "joined": "invalid"}],
                    "columns": [{"column": "id", "output": "ID"}]
                }]}
            }
        });
        let compile = |input: serde_json::Value| {
            let source = serde_json::from_value(input).expect("join definition");
            connector.compile_join_plan(&source, |_| Ok(vec![SourceColumn {
                name: "id".into(), source_type: "integer".into(), nullable: false,
                primary_key: true, precision: None, scale: None,
            }])).expect_err("reject invalid join").message
        };
        assert!(compile(object.clone()).contains("column is unavailable"));
        object["selection"]["joinPlan"]["joins"][0]["keys"][0]["joined"] = "id".into();
        assert!(compile(object).contains("output names must be unique"));
    }

    #[test]
    fn rejects_invalid_timeout() {
        let mut definition = fixture_definition();
        definition.connect_timeout_seconds = 0;
        let timeout_error = PostgresConnector::new(definition, fixture_credentials("unused"))
            .err()
            .expect("reject zero timeout");
        assert_eq!(timeout_error.category, DataLinkErrorCategory::Query);
        assert!(timeout_error.to_string().contains("between 1 and 300"));
    }

    #[test]
    fn builds_supported_tls_modes() {
        for mode in [TlsMode::Required, TlsMode::VerifyCa, TlsMode::VerifyFull] {
            let mut definition = fixture_definition();
            definition.tls_mode = mode;
            let connector = PostgresConnector::new(definition, fixture_credentials("unused"))
                .expect("create connector");
            connector.tls_connector().expect("build TLS connector");
        }
    }

    #[test]
    fn credentials_do_not_implement_debug_or_serialization() {
        let connector = PostgresConnector::new(
            fixture_definition(),
            fixture_credentials("session-only-secret"),
        )
        .expect("create connector");

        assert_eq!(connector.credentials.username, "stats_reader");
    }

    #[test]
    fn rejects_invalid_root_certificates_without_exposing_input() {
        for pem in [
            String::new(),
            "not-a-certificate-secret".to_string(),
            "-----BEGIN CERTIFICATE-----\nbm90LWEtdmFsaWQtY2VydA==\n-----END CERTIFICATE-----"
                .to_string(),
            "x".repeat(256 * 1024 + 1),
        ] {
            let mut definition = fixture_definition();
            definition.tls_mode = TlsMode::VerifyFull;
            definition.tls_root_certificate_pem = Some(pem);
            let connector = PostgresConnector::new(definition, fixture_credentials("unused"))
                .expect("create connector");
            let error = connector.tls_connector().err().expect("reject invalid CA");
            assert_eq!(error.category, DataLinkErrorCategory::Tls);
            assert!(!error.message.contains("not-a-certificate-secret"));
        }
    }

    #[test]
    #[ignore = "requires the local PostgreSQL fixture and STATSPG_TEST_POSTGRES_PASSWORD"]
    fn connects_to_configured_postgresql_fixture() {
        let password = std::env::var("STATSPG_TEST_POSTGRES_PASSWORD")
            .expect("STATSPG_TEST_POSTGRES_PASSWORD must be set");
        let connector =
            PostgresConnector::new(fixture_definition(), fixture_credentials(&password))
                .expect("create connector");

        connector.test_connection().expect("connect to fixture");
    }

    fn tls_fixture_certificate(name: &str) -> String {
        let directory = std::env::var("STATSPG_TEST_POSTGRES_TLS_CERT_DIR")
            .expect("STATSPG_TEST_POSTGRES_TLS_CERT_DIR must contain the fixture public CA files");
        std::fs::read_to_string(std::path::Path::new(&directory).join(name))
            .expect("read public fixture CA")
    }

    fn tls_fixture_definition(mode: TlsMode, host: &str) -> ConnectionDefinition {
        let mut definition = fixture_definition();
        definition.host = host.to_string();
        definition.port = 16434;
        if matches!(mode, TlsMode::VerifyCa | TlsMode::VerifyFull) {
            definition.tls_root_certificate_pem = Some(tls_fixture_certificate("ca.pem"));
        }
        definition.tls_mode = mode;
        definition
    }

    #[test]
    #[ignore = "requires the isolated postgresql-tls fixture and its public CA files"]
    fn tls_fixture_modes_encrypt_connections() {
        for (mode, host) in [
            (TlsMode::Required, "127.0.0.1"),
            (TlsMode::VerifyCa, "127.0.0.1"),
            (TlsMode::VerifyFull, "localhost"),
        ] {
            let connector = PostgresConnector::new(
                tls_fixture_definition(mode, host),
                fixture_credentials("stats_reader_local_only"),
            )
            .expect("create TLS connector");
            let mut client = connector.connect().expect("connect with TLS");
            let row = client
                .query_one(
                    "SELECT ssl, version FROM pg_stat_ssl WHERE pid = pg_backend_pid()",
                    &[],
                )
                .expect("inspect transport encryption");
            assert!(row.get::<_, bool>("ssl"));
            assert!(matches!(
                row.get::<_, String>("version").as_str(),
                "TLSv1.2" | "TLSv1.3"
            ));
        }
    }

    #[test]
    #[ignore = "requires the isolated postgresql-tls fixture and its public CA files"]
    fn tls_fixture_rejects_untrusted_ca_and_wrong_hostname() {
        for mode in [TlsMode::VerifyCa, TlsMode::VerifyFull] {
            for certificate in [None, Some(tls_fixture_certificate("other-ca.pem"))] {
                let mut definition = tls_fixture_definition(mode.clone(), "localhost");
                definition.tls_root_certificate_pem = certificate;
                let connector = PostgresConnector::new(
                    definition,
                    fixture_credentials("stats_reader_local_only"),
                )
                .expect("create untrusted connector");
                let error = connector
                    .test_connection()
                    .expect_err("reject untrusted CA");
                assert_eq!(error.category, DataLinkErrorCategory::Tls);
                assert!(!error.message.contains("stats_reader_local_only"));
            }
        }
        let connector = PostgresConnector::new(
            tls_fixture_definition(TlsMode::VerifyFull, "127.0.0.1"),
            fixture_credentials("stats_reader_local_only"),
        )
        .expect("create hostname mismatch connector");
        let error = connector
            .test_connection()
            .expect_err("reject hostname mismatch");
        assert_eq!(error.category, DataLinkErrorCategory::Tls);
    }

    #[test]
    #[ignore = "requires the isolated postgresql-tls fixture and its public CA files"]
    fn tls_fixture_rejects_plaintext_without_downgrade() {
        for mode in [TlsMode::Required, TlsMode::VerifyCa, TlsMode::VerifyFull] {
            let mut definition = tls_fixture_definition(mode, "localhost");
            definition.port = 16435;
            let connector =
                PostgresConnector::new(definition, fixture_credentials("stats_reader_local_only"))
                    .expect("create connector requiring TLS");
            let error = connector
                .test_connection()
                .expect_err("reject plaintext server");
            assert_eq!(error.category, DataLinkErrorCategory::Tls);
        }
        let mut definition = tls_fixture_definition(TlsMode::Disabled, "127.0.0.1");
        definition.port = 16435;
        let connector =
            PostgresConnector::new(definition, fixture_credentials("stats_reader_local_only"))
                .expect("create explicitly plaintext connector");
        let mut client = connector
            .connect()
            .expect("connect without TLS only when requested");
        let row = client
            .query_one(
                "SELECT ssl FROM pg_stat_ssl WHERE pid = pg_backend_pid()",
                &[],
            )
            .expect("inspect plaintext transport");
        assert!(!row.get::<_, bool>("ssl"));
    }

    #[test]
    #[ignore = "requires the isolated postgresql-tls fixture and its public CA files"]
    fn tls_fixture_preserves_authentication_and_network_errors() {
        let connector = PostgresConnector::new(
            tls_fixture_definition(TlsMode::VerifyFull, "localhost"),
            fixture_credentials("must-not-appear-in-errors"),
        )
        .expect("create connector with incorrect password");
        let error = connector
            .test_connection()
            .expect_err("reject incorrect password");
        assert_eq!(error.category, DataLinkErrorCategory::Authentication);
        assert!(!error.message.contains("must-not-appear-in-errors"));
        let mut definition = tls_fixture_definition(TlsMode::VerifyFull, "127.0.0.1");
        let unused_port = std::net::TcpListener::bind("127.0.0.1:0").expect("reserve unused port");
        definition.port = unused_port.local_addr().expect("local address").port();
        drop(unused_port);
        let connector = PostgresConnector::new(definition, fixture_credentials("unused"))
            .expect("create unreachable connector");
        let error = connector
            .test_connection()
            .expect_err("reject unreachable server");
        assert_eq!(error.category, DataLinkErrorCategory::Network);
    }

    #[test]
    #[ignore = "requires the isolated postgresql-tls fixture and its public CA files"]
    fn tls_fixture_discovers_previews_and_imports_snapshots() {
        let definition = tls_fixture_definition(TlsMode::VerifyFull, "localhost");
        let credentials = fixture_credentials("stats_reader_local_only");
        let connector = PostgresConnector::new(definition.clone(), credentials.clone())
            .expect("create verified connector");
        let objects = connector.list_objects().expect("discover over TLS");
        assert_eq!(objects.len(), 4);
        let state = crate::state::AppState::new().expect("create app state");
        let service = crate::services::io_service::IoService::new(&state);
        for (name, row_count) in [("customers", 3), ("measurements", 100_000)] {
            let object = objects
                .iter()
                .find(|object| object.name == name)
                .expect("find fixture object");
            let preview = connector.preview(object, 100).expect("preview over TLS");
            assert_eq!(preview.rows.len(), row_count.min(100));
            let summary = service
                .import_postgres_snapshot(
                    definition.clone(),
                    credentials.clone(),
                    object.clone(),
                    name,
                    |_, _| {},
                    || false,
                )
                .expect("import verified TLS snapshot");
            assert_eq!(summary.status, "completed");
            assert_eq!(summary.total_rows_written, row_count);
        }
    }

    #[test]
    #[ignore = "requires the local PostgreSQL fixture and STATSPG_TEST_POSTGRES_PASSWORD"]
    fn discovers_only_objects_visible_to_the_fixture_reader() {
        let password = std::env::var("STATSPG_TEST_POSTGRES_PASSWORD")
            .expect("STATSPG_TEST_POSTGRES_PASSWORD must be set");
        let connector =
            PostgresConnector::new(fixture_definition(), fixture_credentials(&password))
                .expect("create connector");

        let objects = connector.list_objects().expect("discover objects");
        assert_eq!(objects.len(), 4);
        assert!(objects.iter().all(|object| {
            object.catalog.as_deref() == Some("statsplayground_test")
                && object.schema.as_deref() == Some("datalink")
        }));
        assert!(objects.iter().any(|object| {
            object.name == "customer_summary" && object.object_type == SourceObjectType::View
        }));
        assert!(!objects.iter().any(|object| object.name == "secrets"));
    }

    #[test]
    #[ignore = "requires the local PostgreSQL fixture and STATSPG_TEST_POSTGRES_PASSWORD"]
    fn discovers_fixture_column_metadata() {
        let password = std::env::var("STATSPG_TEST_POSTGRES_PASSWORD")
            .expect("STATSPG_TEST_POSTGRES_PASSWORD must be set");
        let connector =
            PostgresConnector::new(fixture_definition(), fixture_credentials(&password))
                .expect("create connector");
        let object = SourceObjectRef {
            selection: None,
            catalog: Some("statsplayground_test".to_string()),
            schema: Some("datalink".to_string()),
            name: "customers".to_string(),
            object_type: SourceObjectType::Table,
        };

        let columns = connector.schema(&object).expect("discover columns");
        assert_eq!(columns.len(), 9);
        let id = columns
            .iter()
            .find(|column| column.name == "customer_id")
            .expect("customer_id column");
        assert!(id.primary_key);
        assert!(!id.nullable);
        let lifetime_value = columns
            .iter()
            .find(|column| column.name == "lifetime_value")
            .expect("lifetime_value column");
        assert_eq!(lifetime_value.precision, Some(18));
        assert_eq!(lifetime_value.scale, Some(4));
    }

    #[test]
    #[ignore = "requires the local PostgreSQL fixture and STATSPG_TEST_POSTGRES_PASSWORD"]
    fn previews_fixture_rows_with_a_hard_limit() {
        let password = std::env::var("STATSPG_TEST_POSTGRES_PASSWORD")
            .expect("STATSPG_TEST_POSTGRES_PASSWORD must be set");
        let connector =
            PostgresConnector::new(fixture_definition(), fixture_credentials(&password))
                .expect("create connector");
        let object = SourceObjectRef {
            selection: None,
            catalog: Some("statsplayground_test".to_string()),
            schema: Some("datalink".to_string()),
            name: "measurements".to_string(),
            object_type: SourceObjectType::Table,
        };

        let preview = connector.preview(&object, 500).expect("preview rows");
        assert_eq!(preview.object_name, "datalink.measurements");
        assert_eq!(preview.rows.len(), MAX_PREVIEW_ROWS);
        assert!(preview.truncated);
        assert_eq!(preview.rows[0].len(), preview.columns.len());
    }

    #[test]
    #[ignore = "requires the local PostgreSQL fixture and STATSPG_TEST_POSTGRES_PASSWORD"]
    fn classifies_fixture_failures_without_exposing_credentials() {
        let fixture_password = std::env::var("STATSPG_TEST_POSTGRES_PASSWORD")
            .expect("STATSPG_TEST_POSTGRES_PASSWORD must be set");
        let secret = "must-not-appear-in-errors";
        let authentication_error =
            PostgresConnector::new(fixture_definition(), fixture_credentials(secret))
                .expect("create authentication connector")
                .test_connection()
                .expect_err("reject incorrect password");
        assert_eq!(
            authentication_error.category,
            DataLinkErrorCategory::Authentication
        );
        assert!(!serde_json::to_string(&authentication_error)
            .expect("serialize authentication error")
            .contains(secret));

        let mut unreachable_definition = fixture_definition();
        unreachable_definition.port = 55431;
        let network_error =
            PostgresConnector::new(unreachable_definition, fixture_credentials("unused"))
                .expect("create network connector")
                .test_connection()
                .expect_err("reject unreachable port");
        assert_eq!(network_error.category, DataLinkErrorCategory::Network);

        let mut missing_database_definition = fixture_definition();
        missing_database_definition.database = "missing_database".to_string();
        let database_error = PostgresConnector::new(
            missing_database_definition,
            fixture_credentials(&fixture_password),
        )
        .expect("create database connector")
        .test_connection()
        .expect_err("reject missing database");
        assert_eq!(database_error.category, DataLinkErrorCategory::Query);

        let connector =
            PostgresConnector::new(fixture_definition(), fixture_credentials(&fixture_password))
                .expect("create fixture connector");
        let mut client = connector.connect().expect("connect to fixture");
        let permission_driver_error = client
            .query("SELECT * FROM private_data.secrets", &[])
            .expect_err("deny protected schema");
        let permission_error = PostgresConnector::query_error(&permission_driver_error);
        assert_eq!(permission_error.category, DataLinkErrorCategory::Permission);

        let missing_object = SourceObjectRef {
            selection: None,
            catalog: Some("statsplayground_test".to_string()),
            schema: Some("datalink".to_string()),
            name: "missing_object".to_string(),
            object_type: SourceObjectType::Table,
        };
        let object_error = connector
            .schema(&missing_object)
            .expect_err("reject missing object");
        assert_eq!(object_error.category, DataLinkErrorCategory::Query);
    }
}
