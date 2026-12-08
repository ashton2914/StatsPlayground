use super::*;

fn request(chart_type: ControlChartType) -> ControlChartRequest {
    ControlChartRequest {
        analysis_kind: "controlChart".into(),
        analysis_id: "spc-1".into(),
        dataset_id: "spc-data".into(),
        generation: 0,
        config_revision: 1,
        request_fingerprint: "fixture".into(),
        definition: ControlChartDefinition {
            kind: "controlChart".into(),
            chart_type,
            response: field("y"),
            subgroup: matches!(
                chart_type,
                ControlChartType::XbarR | ControlChartType::XbarS
            )
            .then(|| ControlChartField {
                field_type: "nominal".into(),
                ..field("group")
            }),
            order: None,
            sample_size_column: None,
            sample_size: 10.0,
        },
    }
}
fn field(name: &str) -> ControlChartField {
    ControlChartField {
        name: name.into(),
        field_type: "continuous".into(),
        column_id: None,
    }
}
fn rows(values: &[f64]) -> Vec<Observation> {
    values
        .iter()
        .enumerate()
        .map(|(i, v)| Observation {
            id: (i + 1).to_string(),
            value: *v,
            subgroup: Some((i / 2 + 1).to_string()),
            size: 10.0,
        })
        .collect()
}
fn near(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-9, "{actual} != {expected}");
}

#[test]
fn control_chart_imr_and_run_use_ordered_pairs_and_median() {
    let data = rows(&[10., 12., 11., 13.]);
    let out = compute(&request(ControlChartType::Imr), &data).unwrap();
    near(out.charts[0].points[0].center, 11.5);
    near(
        out.charts[0].points[0].upper.unwrap(),
        11.5 + 3. * (5. / 3.) / 1.128,
    );
    near(out.charts[1].points[0].value, 2.);
    near(out.charts[1].points[0].upper.unwrap(), 3.267 * 5. / 3.);
    assert_eq!(out.charts[1].points.len(), 3);
    assert_eq!(out.charts[1].points[0].row_ids, ["1", "2"]);
    let out = compute(&request(ControlChartType::Run), &rows(&[1., 2., 3., 100.])).unwrap();
    near(out.charts[0].points[0].center, 2.5);
    assert!(out.charts[0]
        .points
        .iter()
        .all(|p| p.lower.is_none() && p.upper.is_none() && !p.beyond_limits));
}

#[test]
fn control_chart_xbar_range_and_standard_deviation_reference() {
    let data = rows(&[1., 3., 5., 7.]);
    let out = compute(&request(ControlChartType::XbarR), &data).unwrap();
    near(out.charts[0].points[0].center, 4.);
    near(out.charts[0].points[0].lower.unwrap(), 4. - 1.880 * 2.);
    near(out.charts[1].points[0].upper.unwrap(), 3.267 * 2.);
    let out = compute(&request(ControlChartType::XbarS), &data).unwrap();
    let c4 = (2. / std::f64::consts::PI).sqrt();
    near(out.charts[0].points[0].upper.unwrap(), 4. + 3. / c4);
    near(out.charts[1].points[0].value, 2_f64.sqrt());
    near(
        out.charts[1].points[0].upper.unwrap(),
        2_f64.sqrt() * (1. + 3. * (1. - c4 * c4).sqrt() / c4),
    );
}

#[test]
fn control_chart_attribute_weighting_variable_limits_and_np_constraints() {
    let mut data = rows(&[1., 9.]);
    data[1].size = 90.;
    let out = compute(&request(ControlChartType::P), &data).unwrap();
    near(out.charts[0].points[0].center, 0.1);
    near(out.charts[0].points[1].value, 0.1);
    near(
        out.charts[0].points[1].upper.unwrap(),
        0.1 + 3. * (0.1_f64 * 0.9 / 90.).sqrt(),
    );
    assert!(out.charts[0].points[0].upper > out.charts[0].points[1].upper);
    assert!(compute(&request(ControlChartType::Np), &data).is_err());
    data[1].size = 10.;
    let out = compute(&request(ControlChartType::Np), &data).unwrap();
    near(out.charts[0].points[0].center, 5.);
    near(
        out.charts[0].points[0].upper.unwrap(),
        5. + 3. * 2.5_f64.sqrt(),
    );
    assert_eq!(
        compute(&request(ControlChartType::P), &rows(&[0., 0.]))
            .unwrap()
            .charts[0]
            .points[0]
            .upper,
        Some(0.)
    );
}

#[test]
fn control_chart_poisson_counts_and_opportunity_rates() {
    let data = rows(&[1., 9.]);
    let out = compute(&request(ControlChartType::C), &data).unwrap();
    near(out.charts[0].points[0].center, 5.);
    near(
        out.charts[0].points[0].upper.unwrap(),
        5. + 3. * 5_f64.sqrt(),
    );
    let mut data = data;
    data[0].size = 0.5;
    data[1].size = 4.5;
    let out = compute(&request(ControlChartType::U), &data).unwrap();
    near(out.charts[0].points[0].center, 2.);
    near(out.charts[0].points[1].value, 2.);
    near(out.charts[0].points[1].upper.unwrap(), 4.);
    assert!(out.charts[0].points[0].upper > out.charts[0].points[1].upper);
}

#[test]
fn control_chart_rejects_bad_counts_subgroups_and_overflow() {
    for kind in [
        ControlChartType::P,
        ControlChartType::Np,
        ControlChartType::C,
        ControlChartType::U,
    ] {
        for value in [-1., 1.5, f64::INFINITY] {
            assert!(compute(&request(kind), &rows(&[1., value])).is_err());
        }
    }
    assert!(compute(&request(ControlChartType::P), &rows(&[1., 11.])).is_err());
    assert!(compute(&request(ControlChartType::XbarR), &rows(&[1., 2., 3.])).is_err());
    let mut interleaved = rows(&[1., 2., 3., 4., 5., 6.]);
    interleaved[4].subgroup = Some("1".into());
    assert!(compute(&request(ControlChartType::XbarR), &interleaved).is_err());
    assert!(compute(&request(ControlChartType::Imr), &rows(&[1e308, -1e308])).is_err());
    let mut enormous_opportunity = rows(&[1., 2.]);
    for row in &mut enormous_opportunity {
        row.size = 1e308;
    }
    assert!(compute(&request(ControlChartType::U), &enormous_opportunity).is_err());
    let mut invalid = request(ControlChartType::Imr);
    invalid.definition.sample_size_column = Some(field("n"));
    assert!(validate_definition(&invalid.definition).is_err());
}

#[test]
fn control_chart_flags_only_points_strictly_beyond_limits() {
    let mut values = vec![0.; 30];
    values.push(100.);
    let out = compute(&request(ControlChartType::Imr), &rows(&values)).unwrap();
    assert!(out.charts[0].points.last().unwrap().beyond_limits);
    let out = compute(&request(ControlChartType::Imr), &rows(&[4., 4., 4.])).unwrap();
    assert!(!out.charts[0].points.iter().any(|p| p.beyond_limits));
    assert!(out.warnings.contains(&"zeroVariation".into()));
}

#[test]
fn control_chart_database_order_missing_and_stale_identity() {
    let state = AppState::new().unwrap();
    let mut req = request(ControlChartType::Imr);
    {
        let db = state.db.lock().unwrap();
        db.create_empty_table(
            &req.dataset_id,
            "SPC",
            &["y".into(), "ord".into()],
            &["DOUBLE".into(), "DOUBLE".into()],
        )
        .unwrap();
        let table =
            DuckDbEngine::quote_identifier(&DuckDbEngine::internal_table_name(&req.dataset_id));
        let sql = format!("INSERT INTO {table} (_row_id,y,ord) VALUES ($1,$2,$3)");
        for (i, (y, ord)) in [(10., 3.), (20., 1.), (30., 2.)].iter().enumerate() {
            db.conn()
                .execute(&sql, duckdb::params![i as i64 + 1, y, ord])
                .unwrap();
        }
    }
    req.definition.order = Some(field("ord"));
    let service = ControlChartService::new(&state);
    let out = service.run(req.clone()).unwrap();
    assert_eq!(
        out.charts[0]
            .points
            .iter()
            .map(|p| p.value)
            .collect::<Vec<_>>(),
        [20., 30., 10.]
    );
    req.generation = 999;
    assert!(service.run(req.clone()).is_err());
    req.generation = 0;
    req.definition.response.column_id = Some("wrong".into());
    assert!(service.run(req.clone()).is_err());
    req.definition.response.column_id = None;
    {
        let db = state.db.lock().unwrap();
        let table =
            DuckDbEngine::quote_identifier(&DuckDbEngine::internal_table_name(&req.dataset_id));
        db.conn()
            .execute(&format!("UPDATE {table} SET y=NULL WHERE _row_id=2"), [])
            .unwrap();
    }
    assert!(service
        .run(req)
        .unwrap_err()
        .to_string()
        .contains("not silently excluded"));
}
