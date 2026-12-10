use crate::models::data_link::{
    DataLinkError, DataLinkErrorCategory, OdbcDataSource, OdbcDsnRef, OdbcDsnScope, SourceObjectRef,
};

pub fn odbc_error(code: &str) -> DataLinkError {
    let message = match code {
        "dsnMissing" => "Windows ODBC DSN is missing. Select an existing DSN.",
        "driverMissing" => "The DSN driver is not installed for this application architecture.",
        "dsnShadowed" => "A USER DSN shadows this SYSTEM DSN. Use a uniquely named DSN.",
        "profileMismatch" => "The DSN driver changed. Reselect the DSN before connecting.",
        "unsupportedDriver" => "Only Microsoft ODBC Driver 17/18 for SQL Server is supported.",
        "unsupportedPlatform" => "ODBC connections require Windows.",
        "unsupportedQuery" => {
            "ODBC supports table/view snapshots only, without custom SQL, filters or JOINs."
        }
        "unsupportedSettings" => {
            "The ODBC authentication, TLS or timeout settings are unsupported."
        }
        "conversion" => "ODBC returned an unsupported, invalid or oversized value.",
        "metadata" => "ODBC metadata is unavailable or exceeds the supported size.",
        _ => "ODBC operation failed. Check the DSN, driver, access permissions and timeout.",
    };
    DataLinkError::coded(DataLinkErrorCategory::Query, code, message)
}

pub fn supported_driver(driver: &str) -> bool {
    matches!(
        driver,
        "ODBC Driver 17 for SQL Server" | "ODBC Driver 18 for SQL Server"
    )
}

pub fn connection_state_error(state: &str) -> DataLinkError {
    odbc_error(match state {
        "IM002" => "dsnMissing",
        "IM003" | "IM014" => "driverMissing",
        _ => "connection",
    })
}

pub fn classify_sources(sources: Vec<OdbcDsnRef>, drivers: &[String]) -> Vec<OdbcDataSource> {
    let users: std::collections::HashSet<_> = sources
        .iter()
        .filter(|dsn| dsn.scope == OdbcDsnScope::User)
        .map(|dsn| dsn.name.to_lowercase())
        .collect();
    sources
        .into_iter()
        .map(|dsn| {
            let reason =
                if dsn.scope == OdbcDsnScope::System && users.contains(&dsn.name.to_lowercase()) {
                    Some("dsnShadowed")
                } else if !drivers.contains(&dsn.driver) {
                    Some("driverMissing")
                } else if !supported_driver(&dsn.driver) {
                    Some("unsupportedDriver")
                } else {
                    None
                };
            OdbcDataSource {
                dsn,
                supported: reason.is_none(),
                unavailable_reason: reason.map(str::to_string),
            }
        })
        .collect()
}

pub fn require_source(inventory: &[OdbcDataSource], dsn: &OdbcDsnRef) -> Result<(), DataLinkError> {
    let current = inventory
        .iter()
        .find(|source| source.dsn.name == dsn.name && source.dsn.scope == dsn.scope)
        .ok_or_else(|| odbc_error("dsnMissing"))?;
    if current.dsn.driver != dsn.driver {
        return Err(odbc_error("profileMismatch"));
    }
    if let Some(reason) = &current.unavailable_reason {
        return Err(odbc_error(reason));
    }
    Ok(())
}

pub fn qualified_object(object: &SourceObjectRef) -> Result<String, DataLinkError> {
    if object.selection.is_some() {
        return Err(odbc_error("unsupportedQuery"));
    }
    let quote = |value: &str| -> Result<String, DataLinkError> {
        if value.is_empty() || value.contains('\0') || value.encode_utf16().count() > 128 {
            return Err(odbc_error("metadata"));
        }
        Ok(format!("[{}]", value.replace(']', "]]")))
    };
    Ok(format!(
        "{}.{}.{}",
        quote(
            object
                .catalog
                .as_deref()
                .ok_or_else(|| odbc_error("metadata"))?
        )?,
        quote(
            object
                .schema
                .as_deref()
                .ok_or_else(|| odbc_error("metadata"))?
        )?,
        quote(&object.name)?
    ))
}

pub fn odbc_target_type(source_type: &str) -> &'static str {
    match source_type.to_ascii_lowercase().as_str() {
        "tinyint" | "smallint" | "int" | "bigint" | "bit" => "BIGINT",
        "real" | "float" => "DOUBLE",
        "binary" | "varbinary" | "image" | "timestamp" | "rowversion" => "BLOB",
        _ => "VARCHAR",
    }
}

#[cfg(not(windows))]
pub fn list_data_sources() -> Result<Vec<OdbcDataSource>, DataLinkError> {
    Err(odbc_error("unsupportedPlatform"))
}

#[cfg(windows)]
pub fn list_data_sources() -> Result<Vec<OdbcDataSource>, DataLinkError> {
    static ENUMERATION: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = ENUMERATION.lock().map_err(|_| odbc_error("metadata"))?;
    let environment = odbc_api::environment().map_err(|_| odbc_error("metadata"))?;
    let mut sources = Vec::new();
    for (scope, data_sources) in [
        (OdbcDsnScope::User, environment.user_data_sources()),
        (OdbcDsnScope::System, environment.system_data_sources()),
    ] {
        for source in data_sources.map_err(|_| odbc_error("metadata"))? {
            sources.push(OdbcDsnRef {
                name: source.server_name,
                scope: scope.clone(),
                driver: source.driver,
            });
        }
    }
    let drivers = environment
        .drivers()
        .map_err(|_| odbc_error("metadata"))?
        .into_iter()
        .map(|driver| driver.description)
        .collect::<Vec<_>>();
    Ok(classify_sources(sources, &drivers))
}
