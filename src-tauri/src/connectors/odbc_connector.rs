use crate::connectors::{ConnectorBatch, ConnectorRow, ConnectorValue};
use crate::error::AppError;
use crate::models::data_link::*;
use crate::services::odbc_service::{odbc_error, odbc_target_type, qualified_object};

#[cfg(windows)]
fn odbc_driver_error(
    error: odbc_api::Error,
    stage: &'static str,
    reason: &'static str,
) -> DataLinkError {
    let mut detail = crate::diagnostic_log::FailureDetail::at(stage, reason);
    if let odbc_api::Error::Diagnostics { record, .. } = error {
        detail = detail
            .with_sqlstate(record.state.as_str())
            .with_driver_code(record.native_error);
    }
    odbc_error(reason).with_diagnostic(detail)
}

pub fn text_value(
    source_type: &str,
    value: Option<String>,
) -> Result<ConnectorValue, DataLinkError> {
    let Some(value) = value else {
        return Ok(ConnectorValue::Null);
    };
    if value.len() > 16 * 1024 * 1024 {
        return Err(odbc_error("conversion"));
    }
    match odbc_target_type(source_type) {
        "BIGINT" => value
            .parse()
            .map(ConnectorValue::Integer)
            .map_err(|_| odbc_error("conversion")),
        "DOUBLE" => {
            let number: f64 = value.parse().map_err(|_| odbc_error("conversion"))?;
            if !number.is_finite() {
                return Err(odbc_error("conversion"));
            }
            Ok(ConnectorValue::Real(number))
        }
        _ => Ok(ConnectorValue::Text(value)),
    }
}

pub fn binary_value(value: Option<Vec<u8>>) -> Result<ConnectorValue, DataLinkError> {
    match value {
        None => Ok(ConnectorValue::Null),
        Some(value) if value.len() <= 16 * 1024 * 1024 => Ok(ConnectorValue::Blob(value)),
        Some(_) => Err(odbc_error("conversion")),
    }
}

pub fn visit_batches(
    batch_size: usize,
    next: &mut dyn FnMut() -> Result<Option<Vec<ConnectorValue>>, DataLinkError>,
    visitor: &mut dyn FnMut(ConnectorBatch) -> Result<(), AppError>,
) -> Result<(), AppError> {
    if batch_size == 0 {
        return Err(AppError::InvalidParam(
            "ODBC batch size must be positive".into(),
        ));
    }
    let mut index = 0;
    let mut rows = Vec::with_capacity(batch_size.min(4096));
    while let Some(values) = next().map_err(AppError::DataLinkDatabase)? {
        index += 1;
        rows.push(ConnectorRow {
            source_index: index,
            values,
        });
        if rows.len() == batch_size.min(4096) {
            visitor(ConnectorBatch {
                rows: std::mem::take(&mut rows),
            })?;
        }
    }
    if !rows.is_empty() {
        visitor(ConnectorBatch { rows })?;
    }
    Ok(())
}

pub struct OdbcConnector {
    #[cfg(windows)]
    definition: ConnectionDefinition,
    #[cfg(windows)]
    credentials: ConnectionCredentials,
}

impl OdbcConnector {
    pub fn new(
        definition: ConnectionDefinition,
        credentials: ConnectionCredentials,
    ) -> Result<Self, DataLinkError> {
        if !cfg!(windows) {
            return Err(odbc_error("unsupportedPlatform"));
        }
        if definition.connector != ConnectorKind::Odbc
            || !matches!(
                definition.authentication_type,
                AuthenticationType::Windows | AuthenticationType::UsernamePassword
            )
            || definition.tls_mode == TlsMode::VerifyCa
            || definition.tls_root_certificate_pem.is_some()
            || !(1..=300).contains(&definition.connect_timeout_seconds)
        {
            return Err(odbc_error("unsupportedSettings"));
        }
        let dsn = definition
            .odbc_dsn
            .as_ref()
            .ok_or_else(|| odbc_error("dsnMissing"))?;
        crate::services::odbc_service::require_source(
            &crate::services::odbc_service::list_data_sources()?,
            dsn,
        )?;
        let credentials = crate::services::connection_credential_service::resolve_credentials(
            &definition,
            credentials,
        )?;
        if definition.authentication_type == AuthenticationType::UsernamePassword
            && (credentials.username.trim().is_empty() || credentials.password.is_empty())
        {
            return Err(odbc_error("unsupportedSettings"));
        }
        Ok(Self {
            #[cfg(windows)]
            definition,
            #[cfg(windows)]
            credentials,
        })
    }

    #[cfg(windows)]
    fn with_connection<T, E: From<DataLinkError>>(
        &self,
        operation: impl FnOnce(&odbc_api::Connection<'_>) -> Result<T, E>,
    ) -> Result<T, E> {
        use odbc_api::{
            ConnectionOptions, DriverSpecificConnectionOptions, SetConnectionAttributeArgs,
        };
        struct ReadOnly;
        impl<'c> DriverSpecificConnectionOptions<'c> for ReadOnly {
            fn attributes(&self) -> impl Iterator<Item = SetConnectionAttributeArgs<'c>> {
                // SQL_MODE_READ_ONLY is a scalar, not a dereferenced pointer.
                std::iter::once(unsafe {
                    SetConnectionAttributeArgs::new(
                        odbc_api::sys::ConnectionAttribute::ACCESS_MODE,
                        1usize as _,
                        0,
                    )
                })
            }
        }
        let dsn = self
            .definition
            .odbc_dsn
            .as_ref()
            .ok_or_else(|| E::from(odbc_error("dsnMissing")))?;
        crate::services::odbc_service::require_source(
            &crate::services::odbc_service::list_data_sources().map_err(E::from)?,
            dsn,
        )
        .map_err(E::from)?;
        let escape = |value: &str| format!("{{{}}}", value.replace('}', "}}"));
        if [
            &dsn.name,
            &self.credentials.username,
            &self.credentials.password,
        ]
        .iter()
        .any(|value| value.contains('\0'))
        {
            return Err(E::from(odbc_error("unsupportedSettings")));
        }
        let authentication = if self.definition.authentication_type == AuthenticationType::Windows {
            "Authentication=;Trusted_Connection=yes;".into()
        } else {
            format!(
                "Trusted_Connection=no;UID={};PWD={};Authentication=SqlPassword;",
                escape(&self.credentials.username),
                escape(&self.credentials.password)
            )
        };
        let tls = match self.definition.tls_mode {
            TlsMode::Disabled => "Encrypt=no;",
            TlsMode::Required => "Encrypt=yes;TrustServerCertificate=yes;",
            TlsMode::VerifyFull => "Encrypt=yes;TrustServerCertificate=no;",
            _ => return Err(E::from(odbc_error("unsupportedSettings"))),
        };
        let connection_string = format!("DSN={};{authentication}{tls}", escape(&dsn.name));
        let environment = odbc_api::environment().map_err(|_| E::from(odbc_error("connection")))?;
        // Only standard scalar ACCESS_MODE is passed; no borrowed driver-specific memory.
        let connection = unsafe {
            environment.connect_with_connection_string_and_driver_specific_options(
                &connection_string,
                ConnectionOptions {
                    login_timeout_sec: Some(self.definition.connect_timeout_seconds),
                    packet_size: None,
                },
                ReadOnly,
            )
        }
        .map_err(|error| {
            let error = if let odbc_api::Error::Diagnostics { record, .. } = error {
                let error =
                    crate::services::odbc_service::connection_state_error(record.state.as_str());
                let detail =
                    crate::diagnostic_log::FailureDetail::at("connect", "odbc_connection_error")
                        .with_sqlstate(record.state.as_str())
                        .with_driver_code(record.native_error);
                error.with_diagnostic(detail)
            } else {
                odbc_error("connection")
            };
            E::from(error)
        })?;
        let result = operation(&connection);
        // Avoid the high-level Drop path, which can panic with raw driver diagnostics.
        let mut handle = connection.into_handle();
        let disconnected = handle
            .disconnect()
            .into_result(&handle)
            .map_err(|_| E::from(odbc_error("connection")));
        match result {
            Err(error) => Err(error),
            Ok(value) => {
                disconnected?;
                Ok(value)
            }
        }
    }

    #[cfg(windows)]
    fn metadata(&self, sql: &str, width: usize) -> Result<Vec<Vec<String>>, DataLinkError> {
        use odbc_api::Cursor;
        self.with_connection(|connection| {
            let mut cursor = connection
                .execute(
                    sql,
                    (),
                    Some(self.definition.connect_timeout_seconds as usize),
                )
                .map_err(|error| odbc_driver_error(error, "read_metadata", "metadata"))?
                .ok_or_else(|| odbc_error("metadata"))?;
            let mut rows = Vec::new();
            while let Some(mut row) = cursor
                .next_row()
                .map_err(|error| odbc_driver_error(error, "read_metadata", "metadata"))?
            {
                if rows.len() >= 50000 {
                    return Err(odbc_error("metadata"));
                }
                let mut values = Vec::with_capacity(width);
                for index in 1..=width {
                    let mut text = Vec::new();
                    if !row
                        .get_wide_text(index as u16, &mut text)
                        .map_err(|error| odbc_driver_error(error, "read_metadata", "metadata"))?
                        || text.len() > 262144
                    {
                        return Err(odbc_error("metadata"));
                    }
                    values.push(String::from_utf16(&text).map_err(|_| odbc_error("conversion"))?);
                }
                rows.push(values);
            }
            Ok(rows)
        })
    }

    pub fn test_connection(&self) -> Result<(), DataLinkError> {
        #[cfg(windows)]
        {
            self.metadata("SELECT CAST(1 AS nvarchar(1))", 1)
                .map(|_| ())
        }
        #[cfg(not(windows))]
        {
            Err(odbc_error("unsupportedPlatform"))
        }
    }

    pub fn list_objects(&self) -> Result<Vec<SourceObjectRef>, DataLinkError> {
        #[cfg(windows)]
        {
            self.metadata("SELECT TABLE_CATALOG,TABLE_SCHEMA,TABLE_NAME,TABLE_TYPE FROM INFORMATION_SCHEMA.TABLES WHERE TABLE_TYPE IN ('BASE TABLE','VIEW') ORDER BY TABLE_SCHEMA,TABLE_NAME", 4)
                .map(|rows| rows.into_iter().map(|row| SourceObjectRef {
                    catalog: Some(row[0].clone()), schema: Some(row[1].clone()), name: row[2].clone(),
                    object_type: if row[3] == "VIEW" { SourceObjectType::View } else { SourceObjectType::Table }, selection: None,
                }).collect())
        }
        #[cfg(not(windows))]
        {
            Err(odbc_error("unsupportedPlatform"))
        }
    }

    pub fn schema(&self, object: &SourceObjectRef) -> Result<Vec<SourceColumn>, DataLinkError> {
        qualified_object(object)?;
        #[cfg(windows)]
        {
            if !self.list_objects()?.iter().any(|current| current == object) {
                return Err(odbc_error("metadata"));
            }
            let rows = self.metadata("SELECT TABLE_CATALOG,TABLE_SCHEMA,TABLE_NAME,COLUMN_NAME,DATA_TYPE,IS_NULLABLE FROM INFORMATION_SCHEMA.COLUMNS ORDER BY TABLE_SCHEMA,TABLE_NAME,ORDINAL_POSITION", 6)?;
            let columns: Vec<_> = rows
                .into_iter()
                .filter(|row| {
                    Some(row[0].as_str()) == object.catalog.as_deref()
                        && Some(row[1].as_str()) == object.schema.as_deref()
                        && row[2] == object.name
                })
                .map(|row| SourceColumn {
                    name: row[3].clone(),
                    source_type: row[4].clone(),
                    nullable: row[5] == "YES",
                    primary_key: false,
                    precision: None,
                    scale: None,
                })
                .collect();
            if columns.is_empty() || columns.len() > 1024 {
                return Err(odbc_error("metadata"));
            }
            Ok(columns)
        }
        #[cfg(not(windows))]
        {
            Err(odbc_error("unsupportedPlatform"))
        }
    }

    #[cfg(windows)]
    fn values(
        row: &mut odbc_api::CursorRow<'_>,
        columns: &[SourceColumn],
    ) -> Result<Vec<ConnectorValue>, DataLinkError> {
        columns
            .iter()
            .enumerate()
            .map(|(index, column)| {
                let index = u16::try_from(index + 1).map_err(|_| odbc_error("conversion"))?;
                if odbc_target_type(&column.source_type) == "BLOB" {
                    let mut bytes = Vec::new();
                    let present = row
                        .get_binary(index, &mut bytes)
                        .map_err(|error| odbc_driver_error(error, "read_value", "conversion"))?;
                    binary_value(present.then_some(bytes))
                } else {
                    let mut text = Vec::new();
                    if !row
                        .get_wide_text(index, &mut text)
                        .map_err(|error| odbc_driver_error(error, "read_value", "conversion"))?
                    {
                        return Ok(ConnectorValue::Null);
                    }
                    if text.len() > 8 * 1024 * 1024 {
                        return Err(odbc_error("conversion"));
                    }
                    text_value(
                        &column.source_type,
                        Some(String::from_utf16(&text).map_err(|_| odbc_error("conversion"))?),
                    )
                }
            })
            .collect()
    }

    pub fn preview(
        &self,
        object: &SourceObjectRef,
        limit: usize,
    ) -> Result<PreviewResult, DataLinkError> {
        if limit == 0 {
            return Err(odbc_error("unsupportedQuery"));
        }
        #[cfg(windows)]
        {
            use odbc_api::Cursor;
            let columns = self.schema(object)?;
            let qualified = qualified_object(object)?;
            let limit = limit.min(100);
            self.with_connection(|connection| {
                let mut cursor = connection
                    .execute(
                        &format!("SELECT TOP ({}) * FROM {qualified}", limit + 1),
                        (),
                        Some(self.definition.connect_timeout_seconds as usize),
                    )
                    .map_err(|error| odbc_driver_error(error, "execute_query", "query"))?
                    .ok_or_else(|| odbc_error("query"))?;
                let mut rows = Vec::new();
                while let Some(mut row) = cursor
                    .next_row()
                    .map_err(|error| odbc_driver_error(error, "execute_query", "query"))?
                {
                    rows.push(
                        Self::values(&mut row, &columns)?
                            .into_iter()
                            .map(|value| match value {
                                ConnectorValue::Null => serde_json::Value::Null,
                                ConnectorValue::Integer(value)
                                    if value.unsigned_abs() <= 9_007_199_254_740_991 =>
                                {
                                    serde_json::json!(value)
                                }
                                ConnectorValue::Integer(value) => {
                                    serde_json::json!(value.to_string())
                                }
                                ConnectorValue::Real(value) => serde_json::json!(value),
                                ConnectorValue::Text(value) => serde_json::json!(value),
                                ConnectorValue::Blob(value) => {
                                    serde_json::json!(format!("<BLOB: {} bytes>", value.len()))
                                }
                            })
                            .collect(),
                    );
                }
                let truncated = rows.len() > limit;
                rows.truncate(limit);
                Ok(PreviewResult {
                    object_name: qualified,
                    columns: columns.clone(),
                    rows,
                    truncated,
                })
            })
        }
        #[cfg(not(windows))]
        {
            let _ = object;
            Err(odbc_error("unsupportedPlatform"))
        }
    }

    pub fn row_count(&self, object: &SourceObjectRef) -> Result<usize, DataLinkError> {
        self.schema(object)?;
        #[cfg(windows)]
        {
            let rows = self.metadata(
                &format!(
                    "SELECT CAST(COUNT_BIG(*) AS nvarchar(30)) FROM {}",
                    qualified_object(object)?
                ),
                1,
            )?;
            rows.first()
                .and_then(|row| row.first())
                .ok_or_else(|| odbc_error("conversion"))?
                .parse()
                .map_err(|_| odbc_error("conversion"))
        }
        #[cfg(not(windows))]
        {
            Err(odbc_error("unsupportedPlatform"))
        }
    }

    pub fn read_batches(
        &self,
        object: &SourceObjectRef,
        batch_size: usize,
        visitor: &mut dyn FnMut(ConnectorBatch) -> Result<(), AppError>,
    ) -> Result<(), AppError> {
        #[cfg(windows)]
        {
            use odbc_api::Cursor;
            let columns = self.schema(object).map_err(AppError::DataLinkDatabase)?;
            let qualified = qualified_object(object).map_err(AppError::DataLinkDatabase)?;
            self.with_connection(|connection| {
                let mut cursor = connection
                    .execute(
                        &format!("SELECT * FROM {qualified}"),
                        (),
                        Some(self.definition.connect_timeout_seconds as usize),
                    )
                    .map_err(|error| {
                        AppError::DataLinkDatabase(odbc_driver_error(
                            error,
                            "execute_query",
                            "query",
                        ))
                    })?
                    .ok_or_else(|| AppError::DataLinkDatabase(odbc_error("query")))?;
                visit_batches(
                    batch_size,
                    &mut || {
                        cursor
                            .next_row()
                            .map_err(|error| odbc_driver_error(error, "execute_query", "query"))?
                            .map(|mut row| Self::values(&mut row, &columns))
                            .transpose()
                    },
                    visitor,
                )
            })
        }
        #[cfg(not(windows))]
        {
            let _ = (object, batch_size, visitor);
            Err(AppError::DataLinkDatabase(odbc_error(
                "unsupportedPlatform",
            )))
        }
    }
}
