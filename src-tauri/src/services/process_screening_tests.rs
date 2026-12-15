use super::*;
use crate::models::control_chart::ControlChartField;
use crate::services::control_chart_service::ControlChartService;

// All observations and column identities in this suite are synthetic.
fn field(name: &str) -> ControlChartField {
    ControlChartField {
        name: name.into(),
        field_type: "continuous".into(),
        column_id: None,
    }
}

fn request(names: &[&str]) -> ProcessScreeningRequest {
    ProcessScreeningRequest {
        analysis_kind: "processScreening".into(),
        analysis_id: "screen-1".into(),
        dataset_id: "screening-data".into(),
        generation: 0,
        config_revision: 1,
        request_fingerprint: "synthetic".into(),
        definition: ProcessScreeningDefinition {
            kind: "processScreening".into(),
            responses: names.iter().map(|name| field(name)).collect(),
            order: None,
        },
    }
}

fn fixture(rows: &[[Option<f64>; 4]]) -> AppState {
    let state = AppState::new().unwrap();
    {
        let db = state.db.lock().unwrap();
        db.create_empty_table(
            "screening-data",
            "Synthetic",
            &["A".into(), "B".into(), "C".into(), "Order".into()],
            &vec!["DOUBLE".into(); 4],
        )
        .unwrap();
        let table =
            DuckDbEngine::quote_identifier(&DuckDbEngine::internal_table_name("screening-data"));
        let mut stmt = db
            .conn()
            .prepare(&format!(
                "INSERT INTO {table} (_row_id,\"A\",\"B\",\"C\",\"Order\") VALUES ($1,$2,$3,$4,$5)"
            ))
            .unwrap();
        for (i, row) in rows.iter().enumerate() {
            stmt.execute(duckdb::params![
                i as i64 + 1,
                row[0],
                row[1],
                row[2],
                row[3]
            ])
            .unwrap();
        }
    }
    state
}

#[test]
fn screening_matches_existing_imr_limits_signals_and_order() {
    let rows = (0..21)
        .map(|i| {
            let a = if i == 10 { 20.0 } else { (i % 2) as f64 };
            [Some(a), Some(a + 10.0), Some(5.0), Some((20 - i) as f64)]
        })
        .collect::<Vec<_>>();
    let state = fixture(&rows);
    for order in [None, Some(field("Order"))] {
        let mut req = request(&["B", "C", "A"]);
        req.definition.order = order.clone();
        let out = ProcessScreeningService::new(&state).run(req).unwrap();
        assert_eq!(out.total_rows, 21);
        assert_eq!(
            out.characteristics
                .iter()
                .map(|c| c.field.name.as_str())
                .collect::<Vec<_>>(),
            ["A", "B", "C"]
        );
        assert_eq!(out.characteristics[2].status, "zeroVariation");
        assert_eq!(out.characteristics[2].rank, None);
        for c in &out.characteristics[..2] {
            let chart = ControlChartService::new(&state)
                .run(ControlChartRequest {
                    analysis_kind: "controlChart".into(),
                    analysis_id: "reference".into(),
                    dataset_id: "screening-data".into(),
                    generation: 0,
                    config_revision: 1,
                    request_fingerprint: "synthetic".into(),
                    definition: ControlChartDefinition {
                        imr: None,
                        spc: None,
                        kind: "controlChart".into(),
                        chart_type: ControlChartType::Imr,
                        response: c.field.clone(),
                        subgroup: None,
                        order: order.clone(),
                        sample_size_column: None,
                        sample_size: 1.0,
                        memory: None,
                    },
                })
                .unwrap();
            let individuals = &chart.charts[0];
            assert_eq!(c.mean, Some(individuals.points[0].center));
            assert_eq!(c.lower, individuals.points[0].lower);
            assert_eq!(c.upper, individuals.points[0].upper);
            assert_eq!(c.moving_range_upper, chart.charts[1].points[0].upper);
            assert_eq!(c.individuals_signals, Some(1));
            assert_eq!(
                c.moving_range_signals,
                Some(
                    chart.charts[1]
                        .points
                        .iter()
                        .filter(|p| p.beyond_limits)
                        .count()
                )
            );
            assert!((c.signal_percent.unwrap() - 100.0 / 21.0).abs() < 1e-12);
        }
        let first = &out.characteristics[0];
        let mean = 30.0 / 21.0;
        let mr = 56.0 / 20.0;
        assert!((first.mean.unwrap() - mean).abs() < 1e-12);
        assert!((first.upper.unwrap() - (mean + 3.0 * mr / 1.128)).abs() < 1e-12);
    }
}

#[test]
fn screening_missing_and_nonfinite_are_visible_unranked_without_gap_bridging() {
    let state = fixture(&[
        [Some(1.0), None, Some(f64::NAN), Some(1.0)],
        [Some(2.0), Some(2.0), Some(2.0), Some(2.0)],
        [Some(3.0), Some(3.0), Some(f64::INFINITY), Some(3.0)],
    ]);
    let out = ProcessScreeningService::new(&state)
        .run(request(&["C", "B", "A"]))
        .unwrap();
    assert_eq!(out.characteristics[0].field.name, "A");
    assert_eq!(out.characteristics[0].rank, Some(1));
    for c in &out.characteristics[1..] {
        assert_eq!(c.status, "invalidValues");
        assert_eq!(c.rank, None);
        assert_eq!(c.individuals_signals, None);
        assert_eq!(c.signal_percent, None);
        assert_eq!(c.mean, None);
        assert_eq!(c.observations + c.missing + c.non_finite, 3);
    }
    assert_eq!(out.characteristics[1].missing, 1);
    assert_eq!(out.characteristics[2].non_finite, 2);
}

#[test]
fn screening_empty_short_and_extreme_series_are_not_success_shaped() {
    for rows in [vec![], vec![[Some(1.0); 4]]] {
        let state = fixture(&rows);
        let out = ProcessScreeningService::new(&state)
            .run(request(&["A"]))
            .unwrap();
        assert_eq!(out.characteristics[0].status, "insufficient");
        assert_eq!(out.characteristics[0].rank, None);
    }
    let state = fixture(&[[Some(f64::MAX); 4], [Some(-f64::MAX); 4]]);
    let out = ProcessScreeningService::new(&state)
        .run(request(&["A"]))
        .unwrap();
    assert_eq!(out.characteristics[0].status, "calculationError");
    assert!(out.characteristics[0]
        .error
        .as_ref()
        .unwrap()
        .contains("overflow"));
    assert_eq!(out.characteristics[0].rank, None);
}

#[test]
fn screening_rejects_stale_roles_generation_and_missing_order() {
    let state = fixture(&[[Some(1.0); 4], [Some(2.0), Some(2.0), Some(2.0), None]]);
    for change in [
        "duplicate",
        "order",
        "unknown",
        "columnId",
        "generation",
        "kind",
        "revision",
        "empty",
        "limit",
    ] {
        let mut req = request(&["A", "B"]);
        match change {
            "duplicate" => req.definition.responses[1] = field("A"),
            "order" => req.definition.order = Some(field("Order")),
            "unknown" => req.definition.responses[0] = field("Missing"),
            "columnId" => req.definition.responses[0].column_id = Some("stale".into()),
            "generation" => req.generation = 1,
            "kind" => req.definition.kind = "controlChart".into(),
            "revision" => req.config_revision = 0,
            "empty" => req.definition.responses.clear(),
            "limit" => {
                req.definition.responses = (0..65).map(|i| field(&format!("C{i}"))).collect()
            }
            _ => unreachable!(),
        }
        assert!(
            ProcessScreeningService::new(&state).run(req).is_err(),
            "{change}"
        );
    }
}

#[test]
fn screening_ranks_signals_before_names_and_keeps_calculation_errors_visible() {
    let rows = (0..21)
        .map(|i| {
            [
                Some((i % 2) as f64),
                Some(if i == 10 { 20.0 } else { (i % 2) as f64 }),
                Some(if i % 2 == 0 { f64::MAX } else { -f64::MAX }),
                Some(i as f64),
            ]
        })
        .collect::<Vec<_>>();
    let state = fixture(&rows);
    let out = ProcessScreeningService::new(&state)
        .run(request(&["C", "A", "B"]))
        .unwrap();
    assert_eq!(
        out.characteristics
            .iter()
            .map(|c| c.field.name.as_str())
            .collect::<Vec<_>>(),
        ["B", "A", "C"]
    );
    assert_eq!(out.characteristics[0].rank, Some(1));
    assert_eq!(out.characteristics[1].individuals_signals, Some(0));
    assert_eq!(out.characteristics[2].status, "calculationError");
    assert!(out.characteristics[2]
        .error
        .as_ref()
        .unwrap()
        .contains("overflow"));
    assert_eq!(out.characteristics[2].rank, None);
}

#[test]
fn screening_honors_nontrivial_order_and_preserves_short_baseline_warning() {
    let state = fixture(&[
        [Some(0.0), Some(1.0), Some(1.0), Some(0.0)],
        [Some(10.0), Some(1.0), Some(1.0), Some(2.0)],
        [Some(1.0), Some(1.0), Some(1.0), Some(1.0)],
    ]);
    let mut req = request(&["A"]);
    let natural = ProcessScreeningService::new(&state)
        .run(req.clone())
        .unwrap();
    req.definition.order = Some(field("Order"));
    let ordered = ProcessScreeningService::new(&state).run(req).unwrap();
    assert!((natural.characteristics[0].moving_range_upper.unwrap() - 3.267 * 9.5).abs() < 1e-12);
    assert!((ordered.characteristics[0].moving_range_upper.unwrap() - 3.267 * 5.0).abs() < 1e-12);
    assert!(ordered.characteristics[0]
        .warnings
        .contains(&"shortBaseline".into()));
}

#[test]
fn screening_enforces_actual_row_limit_without_truncating() {
    let state = fixture(&[]);
    let table =
        DuckDbEngine::quote_identifier(&DuckDbEngine::internal_table_name("screening-data"));
    {
        let db = state.db.lock().unwrap();
        db.conn()
            .execute_batch(&format!(
                "INSERT INTO {table} (_row_id,\"A\") SELECT range+1,range%2 FROM range(100000)"
            ))
            .unwrap();
    }
    let out = ProcessScreeningService::new(&state)
        .run(request(&["A"]))
        .unwrap();
    assert_eq!(out.total_rows, 100000);
    assert_eq!(out.characteristics[0].observations, 100000);
    {
        let db = state.db.lock().unwrap();
        db.conn()
            .execute_batch(&format!(
                "INSERT INTO {table} (_row_id,\"A\") VALUES (100001,1)"
            ))
            .unwrap();
    }
    assert!(ProcessScreeningService::new(&state)
        .run(request(&["A"]))
        .unwrap_err()
        .to_string()
        .contains("100000"));
}
