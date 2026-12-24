#![allow(dead_code)]
#[path = "../src/models/data_link.rs"]
pub mod data_link;
mod models {
    pub use crate::data_link;
}
mod error {
    #[derive(Debug, thiserror::Error)]
    pub enum AppError {
        #[error("{0}")]
        InvalidParam(String),
        #[error("{0}")]
        DataLinkDatabase(#[from] crate::data_link::DataLinkError),
        #[error("{0}")]
        Cancelled(String),
    }
}
#[path = "../src/connectors/connector.rs"]
pub mod connector;
mod connectors {
    pub use crate::connector::{ConnectorBatch, ConnectorRow, ConnectorValue};
}
#[path = "../src/services/connection_credential_service.rs"]
pub mod connection_credential_service;
#[path = "../src/services/connection_profile_service.rs"]
pub mod connection_profile_service;
#[path = "../src/services/odbc_service.rs"]
pub mod odbc_service;
mod services {
    pub use crate::{connection_credential_service, odbc_service};
}
#[path = "../src/connectors/odbc_connector.rs"]
mod odbc_connector;

#[test]
fn cancellation_stops_fetching_and_source_failures_do_not_publish_partial_batches() {
    use connectors::ConnectorValue;
    let mut fetched = 0;
    let result = odbc_connector::visit_batches(
        2,
        &mut || {
            fetched += 1;
            Ok(Some(vec![ConnectorValue::Null]))
        },
        &mut |batch| {
            assert_eq!(batch.rows.len(), 2);
            assert_eq!(batch.rows[1].source_index, 2);
            Err(error::AppError::Cancelled("fixture cancellation".into()))
        },
    );
    assert!(matches!(result, Err(error::AppError::Cancelled(_))));
    assert_eq!(fetched, 2);
    let mut fetched = 0;
    let mut published = 0;
    let result = odbc_connector::visit_batches(
        2,
        &mut || {
            fetched += 1;
            if fetched == 2 {
                return Err(odbc_service::odbc_error("conversion"));
            }
            Ok(Some(vec![ConnectorValue::Null]))
        },
        &mut |_| {
            published += 1;
            Ok(())
        },
    );
    assert!(result.is_err());
    assert_eq!(published, 0);
}

#[test]
fn odbc_conversions_preserve_null_unicode_decimal_binary_and_reject_invalid_numbers() {
    use connectors::ConnectorValue;
    use odbc_connector::text_value;
    assert!(matches!(
        text_value("int", None).unwrap(),
        ConnectorValue::Null
    ));
    assert!(
        matches!(text_value("nvarchar", Some("測定值".into())).unwrap(), ConnectorValue::Text(v) if v == "測定值")
    );
    assert!(
        matches!(text_value("decimal", Some("12345678901234567890.123".into())).unwrap(), ConnectorValue::Text(v) if v == "12345678901234567890.123")
    );
    assert!(matches!(
        text_value("bigint", Some("9223372036854775807".into())).unwrap(),
        ConnectorValue::Integer(i64::MAX)
    ));
    assert!(text_value("int", Some("invalid".into())).is_err());
    assert!(text_value("float", Some("NaN".into())).is_err());
    assert!(
        matches!(odbc_connector::binary_value(Some(vec![0, 255])).unwrap(), ConnectorValue::Blob(bytes) if bytes == [0, 255])
    );
    assert!(
        matches!(odbc_connector::binary_value(Some(vec![])).unwrap(), ConnectorValue::Blob(bytes) if bytes.is_empty())
    );
    assert!(matches!(
        odbc_connector::binary_value(None).unwrap(),
        ConnectorValue::Null
    ));
    assert!(odbc_connector::binary_value(Some(vec![0; 16 * 1024 * 1024 + 1])).is_err());
    assert!(text_value("nvarchar", Some("x".repeat(16 * 1024 * 1024 + 1))).is_err());
}
