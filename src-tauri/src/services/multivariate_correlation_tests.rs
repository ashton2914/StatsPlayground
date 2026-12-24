use crate::engine::duckdb_engine::{DuckDbEngine, NATURAL_ORDER_SQL};
use crate::models::multivariate::MultivariateField;
use crate::models::multivariate_correlation::*;
use crate::services::multivariate_correlation_service::MultivariateCorrelationService;
use crate::services::multivariate_data::read_numeric_snapshot;
use crate::state::AppState;

fn fixture(rows: &[[Option<f64>; 3]]) -> (AppState, MultivariateCorrelationRequest) {
    let state = AppState::new().unwrap();
    let fields;
    {
        let db = state.db.lock().unwrap();
        db.create_empty_table(
            "corr",
            "Synthetic",
            &["A".into(), "B".into(), "C".into()],
            &vec!["DOUBLE".into(); 3],
        )
        .unwrap();
        let table = DuckDbEngine::quote_identifier(&DuckDbEngine::internal_table_name("corr"));
        let mut stmt = db
            .conn()
            .prepare(&format!(
                "INSERT INTO {table} (_row_id, \"A\", \"B\", \"C\") VALUES (?,?,?,?)"
            ))
            .unwrap();
        for (i, row) in rows.iter().enumerate() {
            stmt.execute(duckdb::params![10 + i as i64 * 3, row[0], row[1], row[2]])
                .unwrap();
        }
        fields = db
            .get_table_column_descriptors("corr")
            .unwrap()
            .iter()
            .map(|c| MultivariateField {
                column_id: c.column_id.clone(),
                name: c.name.clone(),
                field_type: "continuous".into(),
            })
            .collect();
    }
    let request = MultivariateCorrelationRequest {
        analysis_kind: "multivariateCorrelation".into(),
        analysis_id: "analysis-1".into(),
        dataset_id: "corr".into(),
        generation: 0,
        config_revision: 1,
        request_fingerprint: "test".into(),
        definition: MultivariateCorrelationDefinition {
            kind: "multivariateCorrelation".into(),
            variables: fields,
            method: CorrelationMethod::Pearson,
            missing_policy: MissingPolicy::Pairwise,
            confidence_level: 0.95,
            p_adjustment: PAdjustment::None,
        },
    };
    (state, request)
}

fn near(actual: Option<f64>, expected: f64) {
    assert!(
        (actual.unwrap() - expected).abs() < 1e-10,
        "{actual:?} != {expected}"
    );
}

#[test]
fn nonfinite_group_labels_are_not_class_names() {
    let (state, request) = fixture(&[
        [Some(1.), Some(f64::NAN), None],
        [Some(2.), Some(f64::INFINITY), None],
        [Some(3.), Some(7.), None],
    ]);
    let fields = request.definition.variables;
    let mut group = fields[1].clone();
    group.field_type = "nominal".into();
    let db = state.db.lock().unwrap();
    let snapshot = read_numeric_snapshot(&db, "corr", 0, &fields[..1], Some(&group)).unwrap();
    let labels = snapshot.group_labels.unwrap();
    assert_eq!(labels[..2], [None, None]);
    assert!(labels[2].is_some());
}
#[test]
fn multivariate_correlation_overlapping_ties() {
    #[derive(serde::Deserialize)]
    struct Reference {
        x: [f64; 8],
        y: [f64; 8],
        tau: f64,
        p: f64,
    }
    let data: Reference = serde_json::from_str(include_str!(
        "../../../tests/fixtures/multivariate/correlation.json"
    ))
    .unwrap();
    let rows = data
        .x
        .into_iter()
        .zip(data.y)
        .map(|(x, y)| [Some(x), Some(y), None])
        .collect::<Vec<_>>();
    let (state, mut request) = fixture(&rows);
    request.definition.method = CorrelationMethod::Kendall;
    let out = MultivariateCorrelationService::new(&state)
        .run(request)
        .unwrap();
    near(out.result.pairs[0].coefficient, data.tau);
    near(out.result.pairs[0].p_value, data.p);
}

#[test]
fn multivariate_correlation_reference_methods() {
    let (state, mut request) = fixture(&[
        [Some(1.), Some(2.), Some(6.)],
        [Some(2.), Some(1.), Some(5.)],
        [Some(3.), Some(4.), Some(4.)],
        [Some(4.), Some(3.), Some(3.)],
        [Some(5.), Some(6.), Some(2.)],
        [Some(6.), Some(5.), Some(1.)],
    ]);
    // Verified with SciPy 1.18.1; Kendall method='asymptotic', no continuity correction.
    for (method, coefficient, p) in [
        (
            CorrelationMethod::Pearson,
            0.8285714285714286,
            0.0415626822157434,
        ),
        (
            CorrelationMethod::Spearman,
            0.8285714285714287,
            0.04156268221574334,
        ),
        (CorrelationMethod::Kendall, 0.6, 0.09087393998624903),
    ] {
        request.definition.method = method;
        let out = MultivariateCorrelationService::new(&state)
            .run(request.clone())
            .unwrap();
        near(out.result.matrix[0][1].coefficient, coefficient);
        near(out.result.pairs[0].p_value, p);
        assert_eq!(out.result.matrix[0][1], out.result.matrix[1][0]);
        near(out.result.matrix[0][0].coefficient, 1.);
        assert_eq!(out.result.pairs.len(), 3);
        let db = state.db.lock().unwrap();
        let snapshot =
            read_numeric_snapshot(&db, "corr", 0, &request.definition.variables, None).unwrap();
        let table = DuckDbEngine::quote_identifier(&DuckDbEngine::internal_table_name("corr"));
        let ids = db
            .conn()
            .prepare(&format!(
                "SELECT _row_id FROM {table} ORDER BY {NATURAL_ORDER_SQL}, _row_id"
            ))
            .unwrap()
            .query_map([], |r| r.get::<_, i64>(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(
            snapshot.row_ids,
            ids.iter().map(ToString::to_string).collect::<Vec<_>>()
        );
    }
}

#[test]
fn multivariate_correlation_pairwise_vs_listwise_counts() {
    let (state, mut r) = fixture(&[
        [Some(1.), Some(2.), None],
        [Some(2.), Some(3.), Some(4.)],
        [Some(3.), None, Some(5.)],
        [Some(4.), Some(5.), Some(6.)],
        [Some(f64::INFINITY), Some(8.), Some(7.)],
    ]);
    let out = MultivariateCorrelationService::new(&state)
        .run(r.clone())
        .unwrap()
        .result;
    assert_eq!(out.matrix[0][1].count, 3);
    assert_eq!(out.missing_counts, vec![0, 1, 1]);
    assert_eq!(out.non_finite_counts, vec![1, 0, 0]);
    assert_eq!(out.complete_rows, 2);
    r.definition.missing_policy = MissingPolicy::Listwise;
    let out = MultivariateCorrelationService::new(&state)
        .run(r)
        .unwrap()
        .result;
    assert!(out.matrix.iter().flatten().all(|c| c.count == 2));
    assert_eq!(
        out.pairs[0].p_reason.as_deref(),
        Some("insufficientInference")
    );
}

#[test]
fn multivariate_correlation_tied_ranks_and_constants() {
    let (state, mut r) = fixture(&[
        [Some(1.), Some(1.), Some(9.)],
        [Some(1.), Some(2.), Some(9.)],
        [Some(2.), Some(2.), Some(9.)],
        [Some(3.), Some(4.), Some(9.)],
        [Some(4.), Some(3.), Some(9.)],
    ]);
    for (method, coefficient, p) in [
        (
            CorrelationMethod::Spearman,
            0.8157894736842107,
            0.0922413612883241,
        ),
        (
            CorrelationMethod::Kendall,
            0.6666666666666666,
            0.1184329289166719,
        ),
    ] {
        r.definition.method = method;
        let out = MultivariateCorrelationService::new(&state)
            .run(r.clone())
            .unwrap()
            .result;
        near(out.pairs[0].coefficient, coefficient);
        near(out.pairs[0].p_value, p);
        assert_eq!(out.matrix[2][2].reason.as_deref(), Some("constant"));
        assert_eq!(out.pairs[1].reason.as_deref(), Some("constant"));
        assert_eq!(out.pairs[1].count, 5);
    }
}

#[test]
fn multivariate_correlation_perfect_correlation_inference() {
    let (state, r) = fixture(
        &(0..6)
            .map(|i| [Some(i as f64), Some(-(i as f64)), Some(2. * i as f64)])
            .collect::<Vec<_>>(),
    );
    let out = MultivariateCorrelationService::new(&state)
        .run(r)
        .unwrap()
        .result;
    near(out.pairs[0].coefficient, -1.);
    near(out.pairs[0].p_value, 0.);
    assert_eq!(out.pairs[0].confidence_interval, Some([-1., -1.]));
    assert!(out.matrix.iter().flatten().all(|c| c.reason.is_none()));
}

#[test]
fn multivariate_correlation_holm_uses_unique_pairs() {
    let (state, mut r) = fixture(
        &(0..6)
            .map(|i| {
                [
                    Some(i as f64 + 1.),
                    Some([2., 1., 4., 3., 6., 5.][i]),
                    Some(6. - i as f64),
                ]
            })
            .collect::<Vec<_>>(),
    );
    r.definition.p_adjustment = PAdjustment::Holm;
    let out = MultivariateCorrelationService::new(&state)
        .run(r)
        .unwrap()
        .result;
    near(out.pairs[0].adjusted_p_value, 2. * 0.0415626822157434);
    assert_eq!(out.test_family_size, 3);
}

#[test]
fn multivariate_correlation_stale_column_id_after_same_name_recreation() {
    let (state, r) = fixture(&[[Some(1.), Some(2.), Some(3.)]]);
    {
        let db = state.db.lock().unwrap();
        db.conn().execute("UPDATE _meta_columns SET column_id = 'recreated' WHERE dataset_id = ? AND col_name = ?", duckdb::params!["corr","A"]).unwrap();
    }
    assert!(MultivariateCorrelationService::new(&state).run(r).is_err());
}
