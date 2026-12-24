#![allow(dead_code)]

#[path = "../src/models/data_link.rs"]
pub mod data_link;
mod models {
    pub use crate::data_link;
}
#[path = "../src/services/odbc_service.rs"]
mod odbc_service;

use data_link::*;
use odbc_service::*;

#[test]
fn missing_driver_and_architecture_states_are_explicit_without_driver_diagnostics() {
    for state in ["IM003", "IM014"] {
        assert_eq!(
            connection_state_error(state).code.as_deref(),
            Some("driverMissing")
        );
    }
    assert_eq!(
        connection_state_error("IM002").code.as_deref(),
        Some("dsnMissing")
    );
    assert_eq!(
        connection_state_error("unknown").code.as_deref(),
        Some("connection")
    );
}

fn dsn(scope: OdbcDsnScope, name: &str, driver: &str) -> OdbcDsnRef {
    OdbcDsnRef {
        scope,
        name: name.into(),
        driver: driver.into(),
    }
}

#[test]
fn inventory_does_not_confuse_shadowed_system_or_missing_driver_with_supported_dsns() {
    let driver = "ODBC Driver 18 for SQL Server";
    let inventory = classify_sources(
        vec![
            dsn(OdbcDsnScope::User, "Shared", driver),
            dsn(OdbcDsnScope::System, "shared", driver),
            dsn(
                OdbcDsnScope::System,
                "Missing",
                "ODBC Driver 17 for SQL Server",
            ),
            dsn(OdbcDsnScope::User, "Other", "Unsupported driver"),
        ],
        &[driver.into(), "Unsupported driver".into()],
    );
    assert!(inventory[0].supported);
    assert_eq!(
        inventory[1].unavailable_reason.as_deref(),
        Some("dsnShadowed")
    );
    assert_eq!(
        inventory[2].unavailable_reason.as_deref(),
        Some("driverMissing")
    );
    assert_eq!(
        inventory[3].unavailable_reason.as_deref(),
        Some("unsupportedDriver")
    );
    assert_eq!(
        require_source(&inventory, &dsn(OdbcDsnScope::User, "Absent", driver))
            .unwrap_err()
            .code
            .as_deref(),
        Some("dsnMissing")
    );
    assert_eq!(
        require_source(
            &inventory,
            &dsn(OdbcDsnScope::User, "Shared", "different driver")
        )
        .unwrap_err()
        .code
        .as_deref(),
        Some("profileMismatch")
    );
}

#[test]
fn generated_odbc_reads_quote_identifiers_and_reject_postgres_queries() {
    let object = SourceObjectRef {
        catalog: Some("Lab".into()),
        schema: Some("dbo".into()),
        name: "value]; DELETE FROM other;--".into(),
        object_type: SourceObjectType::Table,
        selection: None,
    };
    assert_eq!(
        qualified_object(&object).unwrap(),
        "[Lab].[dbo].[value]]; DELETE FROM other;--]"
    );
    let mut invalid = object;
    invalid.selection = Some(PostgresSelection {
        columns: vec![],
        filters: vec![],
        join_plan: None,
        custom_query: None,
    });
    assert_eq!(
        qualified_object(&invalid).unwrap_err().code.as_deref(),
        Some("unsupportedQuery")
    );
    assert_eq!(
        odbc_target_type("decimal"),
        "VARCHAR",
        "do not lose exact decimals through float"
    );
    assert_eq!(odbc_target_type("varbinary"), "BLOB");
    assert_eq!(odbc_target_type("bigint"), "BIGINT");
}
