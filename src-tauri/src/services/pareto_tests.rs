use super::*;

fn request() -> ParetoRequest {
    ParetoRequest {
        analysis_kind: "pareto".into(),
        analysis_id: "pareto-1".into(),
        dataset_id: "pareto-data".into(),
        generation: 0,
        config_revision: 1,
        request_fingerprint: "reference".into(),
        definition: ParetoDefinition {
            kind: "pareto".into(),
            category: ParetoField {
                name: "Defect".into(),
                field_type: "nominal".into(),
                column_id: None,
            },
            frequency: Some(ParetoField {
                name: "Count".into(),
                field_type: "continuous".into(),
                column_id: None,
            }),
        },
    }
}

fn fixture(rows: &[(Option<&str>, Option<&str>)], frequency_type: &str) -> AppState {
    let state = AppState::new().unwrap();
    {
        let db = state.db.lock().unwrap();
        db.create_empty_table(
            "pareto-data",
            "Reference",
            &["Defect".into(), "Count".into()],
            &["VARCHAR".into(), frequency_type.into()],
        )
        .unwrap();
        let table =
            DuckDbEngine::quote_identifier(&DuckDbEngine::internal_table_name("pareto-data"));
        let mut stmt = db
            .conn()
            .prepare(&format!(
                "INSERT INTO {table} (_row_id,\"Defect\",\"Count\") VALUES ($1,$2,$3)"
            ))
            .unwrap();
        for (i, (category, count)) in rows.iter().enumerate() {
            stmt.execute(duckdb::params![i as i64 + 1, category, count])
                .unwrap();
        }
    }
    state
}

fn near(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-10, "{actual} != {expected}");
}

#[test]
fn pareto_aggregates_repeated_categories_ranks_and_crosses_guide() {
    let state = fixture(
        &[
            (Some("Scratch"), Some("35")),
            (Some("Dent"), Some("20")),
            (Some("Scratch"), Some("20")),
            (Some("Burr"), Some("15")),
            (Some("Stain"), Some("10")),
            (Some("None"), Some("0")),
        ],
        "BIGINT",
    );
    let out = ParetoService::new(&state).run(request()).unwrap();
    assert_eq!(out.observations, 6);
    assert_eq!(out.total_count, 100);
    assert_eq!(out.leading_category_count, 3);
    near(out.leading_percent, 90.0);
    assert_eq!(
        out.categories
            .iter()
            .map(|c| (c.category.as_str(), c.count, c.leading_contributor))
            .collect::<Vec<_>>(),
        [
            ("Scratch", 55, true),
            ("Dent", 20, true),
            ("Burr", 15, true),
            ("Stain", 10, false),
            ("None", 0, false)
        ]
    );
    assert_eq!(
        out.categories
            .iter()
            .map(|c| c.cumulative_count)
            .collect::<Vec<_>>(),
        [55, 75, 90, 100, 100]
    );
    for (c, expected) in out.categories.iter().zip([55., 75., 90., 100., 100.]) {
        near(c.cumulative_percent, expected);
    }
    near(out.categories[2].percent, 15.);
}

#[test]
fn pareto_raw_rows_ties_exact_guide_and_single_category() {
    let state = fixture(
        &[
            (Some("B"), None),
            (Some("A"), None),
            (Some("B"), None),
            (Some("A"), None),
            (Some("C"), None),
        ],
        "BIGINT",
    );
    let mut req = request();
    req.definition.frequency = None;
    let out = ParetoService::new(&state).run(req).unwrap();
    assert_eq!(out.total_count, 5);
    assert_eq!(out.leading_category_count, 2);
    assert_eq!(
        out.categories
            .iter()
            .map(|c| c.category.as_str())
            .collect::<Vec<_>>(),
        ["A", "B", "C"]
    );
    assert!(
        !out.categories[2].leading_contributor,
        "exactly 80% must not highlight an extra category"
    );
    near(out.leading_percent, 80.);
    let state = fixture(&[(Some("Only"), Some("1"))], "BIGINT");
    let out = ParetoService::new(&state).run(request()).unwrap();
    assert_eq!(out.leading_category_count, 1);
    near(out.categories[0].cumulative_percent, 100.);
}

#[test]
fn pareto_missing_and_invalid_frequencies_are_not_excluded() {
    for rows in [
        vec![(None, Some("1"))],
        vec![(Some("  "), Some("1"))],
        vec![(Some("A"), None)],
        vec![(Some("A"), Some("-1"))],
        vec![(Some("A"), Some("1.5"))],
        vec![(Some("A"), Some("9007199254740991.1"))],
        vec![(Some("A"), Some("9007199254740992"))],
    ] {
        let state = fixture(&rows, "DECIMAL(20,1)");
        assert!(
            ParetoService::new(&state)
                .run(request())
                .unwrap_err()
                .to_string()
                .contains("not silently excluded"),
            "{rows:?}"
        );
    }
    for value in ["NaN", "Infinity", "-Infinity"] {
        let state = fixture(&[(Some("A"), Some(value))], "DOUBLE");
        assert!(
            ParetoService::new(&state).run(request()).is_err(),
            "{value}"
        );
    }
}

#[test]
fn pareto_empty_zero_and_unsafe_total_are_errors_but_safe_boundary_is_exact() {
    for rows in [
        vec![],
        vec![(Some("A"), Some("0"))],
        vec![
            (Some("A"), Some("9007199254740991")),
            (Some("B"), Some("1")),
        ],
    ] {
        let state = fixture(&rows, "BIGINT");
        assert!(ParetoService::new(&state).run(request()).is_err());
    }
    let state = fixture(&[(Some("A"), Some("9007199254740991"))], "BIGINT");
    let out = ParetoService::new(&state).run(request()).unwrap();
    assert_eq!(out.total_count, MAX_SAFE_COUNT);
    assert_eq!(out.categories[0].cumulative_count, MAX_SAFE_COUNT);
    near(out.leading_percent, 100.);
}

#[test]
fn pareto_rejects_stale_identities_types_unknown_and_duplicate_roles() {
    let state = fixture(&[(Some("A"), Some("1"))], "BIGINT");
    let service = ParetoService::new(&state);
    let mut req = request();
    req.generation = 99;
    assert!(service
        .run(req)
        .unwrap_err()
        .to_string()
        .contains("Stale dataset"));
    let mut req = request();
    req.definition.category.column_id = Some("old-id".into());
    assert!(service
        .run(req)
        .unwrap_err()
        .to_string()
        .contains("stale column"));
    let mut req = request();
    req.definition.category.name = "missing".into();
    assert!(service
        .run(req)
        .unwrap_err()
        .to_string()
        .contains("Unknown column"));
    let mut req = request();
    req.definition.frequency.as_mut().unwrap().name = "Defect".into();
    assert!(service.run(req).is_err());
    for key in [
        "analysisKind",
        "analysisId",
        "datasetId",
        "requestFingerprint",
        "configRevision",
    ] {
        let mut bad = serde_json::to_value(request()).unwrap();
        bad[key] = if key == "configRevision" {
            serde_json::json!(0)
        } else {
            serde_json::json!("")
        };
        assert!(
            service.run(serde_json::from_value(bad).unwrap()).is_err(),
            "{key}"
        );
    }
    let state = fixture(&[(Some("A"), Some("1"))], "VARCHAR");
    assert!(
        ParetoService::new(&state).run(request()).is_err(),
        "numeric text is not a numeric frequency column"
    );
}

#[test]
fn pareto_source_limit_is_explicit_not_a_truncated_success() {
    let state = fixture(&[], "BIGINT");
    {
        let db = state.db.lock().unwrap();
        let table =
            DuckDbEngine::quote_identifier(&DuckDbEngine::internal_table_name("pareto-data"));
        db.conn().execute(&format!("INSERT INTO {table} (_row_id,\"Defect\",\"Count\") SELECT i,'A',1 FROM range(1,100002) t(i)"), []).unwrap();
    }
    assert!(ParetoService::new(&state)
        .run(request())
        .unwrap_err()
        .to_string()
        .contains("at most 100000"));
}
