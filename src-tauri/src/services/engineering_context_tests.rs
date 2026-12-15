use super::*;
use crate::engine::duckdb_engine::DuckDbEngine;
use crate::models::engineering_context::EngineeringContextField;

fn fixture(
    headers: &[&str],
    rows: &[Vec<Option<String>>],
) -> (AppState, EngineeringContextRequest) {
    let state = AppState::new().unwrap();
    {
        let db = state.db.lock().unwrap();
        db.create_empty_table(
            "context-test",
            "Engineering sample",
            &headers.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            &vec!["VARCHAR".into(); headers.len()],
        )
        .unwrap();
        let table =
            DuckDbEngine::quote_identifier(&DuckDbEngine::internal_table_name("context-test"));
        let names = headers
            .iter()
            .map(|s| DuckDbEngine::quote_identifier(s))
            .collect::<Vec<_>>()
            .join(",");
        let placeholders = vec!["?"; headers.len() + 1].join(",");
        for (index, row) in rows.iter().enumerate() {
            let mut values = vec![duckdb::types::Value::BigInt(index as i64 + 1)];
            values.extend(row.iter().map(|v| {
                v.as_ref().map_or(duckdb::types::Value::Null, |v| {
                    duckdb::types::Value::Text(v.clone())
                })
            }));
            db.conn()
                .execute(
                    &format!("INSERT INTO {table} (_row_id,{names}) VALUES ({placeholders})"),
                    duckdb::params_from_iter(values),
                )
                .unwrap();
        }
    }
    (
        state,
        EngineeringContextRequest {
            dataset_id: "context-test".into(),
            generation: 0,
            offset: 0,
            limit: 5,
        },
    )
}

fn row(values: &[&str]) -> Vec<Option<String>> {
    values.iter().map(|s| Some(s.to_string())).collect()
}

#[test]
fn engineering_context_extracts_part_revision_and_development_stage_without_conflating_drawing_revision() {
    let (state, request) = fixture(
        &["Part Number", "Revision Number", "Development Stage", "Drawing Revision", "Measurement"],
        &[row(&["001-A", "03", "EVT2", "B", "10.1"])],
    );
    let output = EngineeringContextService::new(&state).read(&request).unwrap();
    let json = serde_json::to_value(&output).unwrap();
    let fields = json["columns"].as_array().unwrap().iter().map(|c| c["field"].as_str().unwrap()).collect::<Vec<_>>();
    assert_eq!(fields, ["partNumber", "revisionNumber", "developmentStage", "drawingRevision"]);
    assert_eq!(json["contexts"][0]["values"][2]["value"], "EVT2");
}

#[test]
fn engineering_context_identity_uses_full_values_not_row_order_or_display_truncation() {
    let prefix = "A".repeat(300);
    let (state, request) = fixture(
        &["Part Number", "Measurement"],
        &[row(&[&format!("{prefix}1"), "1"]), row(&[&format!("{prefix}2"), "2"])],
    );
    let before = serde_json::to_value(EngineeringContextService::new(&state).read(&request).unwrap()).unwrap();
    let id = before["contexts"][0]["contextId"].as_str().expect("stable context ID is required");
    assert_eq!(id.len(), 64);
    assert_ne!(before["contexts"][0]["contextId"], before["contexts"][1]["contextId"]);
    // Changing only measurements must not change the metadata association.
    let table = DuckDbEngine::quote_identifier(&DuckDbEngine::internal_table_name(&request.dataset_id));
    state.db.lock().unwrap().conn().execute(&format!("UPDATE {table} SET Measurement='99', _row_id=_row_id+100"), []).unwrap();
    let after = serde_json::to_value(EngineeringContextService::new(&state).read(&request).unwrap()).unwrap();
    assert_eq!(before["contexts"][0]["contextId"], after["contexts"][0]["contextId"]);
}

#[test]
fn engineering_context_exposes_manual_values_separately_and_only_for_exact_context() {
    let (state, request) = fixture(
        &["Part Number", "DIM ID", "Measurement"],
        &[row(&["001-A", "D1", "10.1"]), row(&["002-B", "D2", "20.1"])],
    );
    let first = EngineeringContextService::new(&state).read(&request).unwrap();
    let key = format!("engineeringContext:{}:{}", request.dataset_id, first.contexts[0].context_id);
    {
        let db = state.db.lock().unwrap();
        db.conn().execute_batch("CREATE TABLE _project_settings(key VARCHAR PRIMARY KEY,revision UBIGINT,value_json VARCHAR)").unwrap();
        db.conn().execute("INSERT INTO _project_settings VALUES (?,1,?)", duckdb::params![key, r#"{"partNumber":"Manual PN","description":"Housing","revisionNumber":"03","developmentStage":"DVT"}"#]).unwrap();
    }
    let output = EngineeringContextService::new(&state).read(&request).unwrap();
    assert_eq!(output.manual_values.len(), 1);
    let saved = &output.manual_values[&output.contexts[0].context_id];
    assert_eq!(saved.values.development_stage.as_deref(), Some("DVT"));
    assert_eq!(output.contexts[0].values[0].value.as_deref(), Some("001-A"), "file values remain intact");
    assert_eq!(output.contexts[1].values[0].value.as_deref(), Some("002-B"));
    assert_eq!(state.db.lock().unwrap().get_dataset_generation(&request.dataset_id).unwrap(), 0);
}

#[test]
fn engineering_context_keeps_part_dim_pairs_and_noncontiguous_row_associations() {
    let (state, request) = fixture(
        &["Part Number", "DIM ID", "Measurement"],
        &[
            row(&["001-A", "D01", "10.1"]),
            row(&["002-B", "D02", "20.2"]),
            row(&["001-A", "D01", "10.3"]),
            row(&["001-A", "D03", "30.4"]),
        ],
    );
    let output = EngineeringContextService::new(&state)
        .read(&request)
        .unwrap();
    assert_eq!(output.total_rows, 4);
    assert_eq!(output.total_contexts, 3);
    assert_eq!(output.columns.len(), 2);
    assert_eq!(output.contexts[0].row_count, 2);
    assert_eq!(output.contexts[0].source_row_id, "1");
    let pairs = output
        .contexts
        .iter()
        .map(|g| g.values.iter().map(|v| v.value.clone()).collect::<Vec<_>>())
        .collect::<Vec<_>>();
    assert_eq!(
        pairs,
        vec![
            vec![Some("001-A".into()), Some("D01".into())],
            vec![Some("002-B".into()), Some("D02".into())],
            vec![Some("001-A".into()), Some("D03".into())],
        ]
    );
    assert_eq!(
        state
            .db
            .lock()
            .unwrap()
            .get_dataset_generation(&request.dataset_id)
            .unwrap(),
        0
    );
}

#[test]
fn engineering_context_retains_conflicting_aliases_and_explicit_relationships() {
    let (state, request) = fixture(
        &[
            "P/N",
            "Part_No",
            "Sub-Part Number",
            "Device P/N",
            "Description",
            "Project Code Name",
            "Drawing Revision",
            "Requirement",
            "Contributors",
            "Contributes To",
        ],
        &[row(&[
            "001",
            "002",
            "003",
            "004",
            "Housing",
            "Example",
            "B",
            "Gap <= 0.2",
            "DIM-1",
            "Assembly gap",
        ])],
    );
    let output = EngineeringContextService::new(&state)
        .read(&request)
        .unwrap();
    assert_eq!(output.columns.len(), 10);
    assert_eq!(output.columns[0].field, EngineeringContextField::PartNumber);
    assert_eq!(output.columns[1].field, EngineeringContextField::PartNumber);
    assert_ne!(output.columns[0].column_id, output.columns[1].column_id);
    assert_eq!(output.contexts[0].values[0].value.as_deref(), Some("001"));
    assert_eq!(output.contexts[0].values[1].value.as_deref(), Some("002"));
    assert_eq!(
        output.columns[9].field,
        EngineeringContextField::ContributesTo
    );
}

#[test]
fn engineering_context_handles_localized_headers_missing_values_and_absent_identity() {
    let (state, request) = fixture(
        &["零件号", "尺寸编号", "项目代号"],
        &[vec![None, Some("D01".into()), Some("示例".into())]],
    );
    let output = EngineeringContextService::new(&state)
        .read(&request)
        .unwrap();
    assert_eq!(output.columns.len(), 3);
    assert_eq!(output.contexts[0].values[0].value, None);
    let (state, request) = fixture(
        &["Measurement", "Sample", "id"],
        &[row(&["1.2", "A", "123"])],
    );
    let output = EngineeringContextService::new(&state)
        .read(&request)
        .unwrap();
    assert!(output.columns.is_empty());
    assert!(output.contexts.is_empty());
    assert_eq!(output.total_rows, 1);
}

#[test]
fn engineering_context_paginates_exact_groups_without_sampling_the_source_rows() {
    let mut rows = vec![row(&["A", "D01"]); 1000];
    rows.push(row(&["B", "D02"]));
    let (state, mut request) = fixture(&["Part Number", "DIM ID"], &rows);
    request.limit = 1;
    request.offset = 1;
    let output = EngineeringContextService::new(&state)
        .read(&request)
        .unwrap();
    assert_eq!(output.total_contexts, 2);
    assert_eq!(output.total_rows, 1001);
    assert_eq!(output.contexts[0].source_row_id, "1001");
    assert_eq!(output.contexts[0].values[0].value.as_deref(), Some("B"));
    request.offset = 2;
    let output = EngineeringContextService::new(&state)
        .read(&request)
        .unwrap();
    assert!(output.contexts.is_empty());
    assert_eq!(output.total_contexts, 2);
}

#[test]
fn engineering_context_truncates_display_not_group_identity_and_bounds_json() {
    let first = format!("{}甲", "部".repeat(300));
    let second = format!("{}乙", "部".repeat(300));
    let (state, request) = fixture(&["Description"], &[row(&[&first]), row(&[&second])]);
    let output = EngineeringContextService::new(&state)
        .read(&request)
        .unwrap();
    assert_eq!(output.total_contexts, 2);
    assert_ne!(
        output.contexts[0].source_row_id,
        output.contexts[1].source_row_id
    );
    assert!(output
        .contexts
        .iter()
        .all(|g| g.values[0].truncated && g.values[0].value.as_ref().unwrap().len() <= 256));
    assert!(serde_json::to_vec(&output).unwrap().len() <= 64 * 1024);
}

#[test]
fn engineering_context_rejects_stale_requests_and_invalid_paging() {
    let (state, mut request) = fixture(&["P/N"], &[row(&["001"])]);
    request.generation = 1;
    assert!(EngineeringContextService::new(&state)
        .read(&request)
        .is_err());
    request.generation = 0;
    request.limit = 0;
    assert!(EngineeringContextService::new(&state)
        .read(&request)
        .is_err());
    request.limit = 26;
    assert!(EngineeringContextService::new(&state)
        .read(&request)
        .is_err());
}

#[test]
fn engineering_context_handles_empty_tables_and_enforces_column_and_serialized_bounds() {
    let (state, request) = fixture(&["P/N"], &[]);
    let output = EngineeringContextService::new(&state)
        .read(&request)
        .unwrap();
    assert_eq!((output.total_rows, output.total_contexts), (0, 0));
    assert!(output.contexts.is_empty());
    let headers = (0..33)
        .map(|index| format!("P{}N", "_".repeat(index)))
        .collect::<Vec<_>>();
    let names = headers.iter().map(String::as_str).collect::<Vec<_>>();
    let (state, request) = fixture(&names, &[]);
    assert!(EngineeringContextService::new(&state)
        .read(&request)
        .unwrap_err()
        .to_string()
        .contains("32"));
    let rows = ["A", "B"].map(|suffix| vec![Some(format!("{}{suffix}", "\u{1}".repeat(300))); 32]);
    let (state, mut request) = fixture(&names[..32], &rows);
    assert!(EngineeringContextService::new(&state)
        .read(&request)
        .unwrap_err()
        .to_string()
        .contains("64 KiB"));
    request.limit = 1;
    let output = EngineeringContextService::new(&state)
        .read(&request)
        .unwrap();
    assert_eq!(output.total_contexts, 2);
    assert!(serde_json::to_vec(&output).unwrap().len() <= 64 * 1024);
}
