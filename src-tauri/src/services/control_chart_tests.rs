use super::*;

#[test]
fn control_chart_constant_decimals_do_not_create_rounding_signals() {
    for chart_type in [
        ControlChartType::Imr,
        ControlChartType::XbarR,
        ControlChartType::XbarS,
    ] {
        let output = compute(&request(chart_type), &rows(&[0.1; 20])).unwrap();
        for chart in &output.charts {
            assert!(
                chart.points.iter().all(|p| !p.beyond_limits),
                "{chart_type:?}"
            );
        }
        assert!(output.spc.iter().all(|d| d.hits.is_empty()));
        assert!(output.spc.iter().all(|d| d.flagged_points == 0));
    }
}
#[test]
fn control_chart_imr_rule_windows_boundaries_and_ties() {
    use SpcRule::*;
    let hits = |values: &[f64], rule| evaluate_imr_rules(values, 0.0, 1.0, &[rule]);
    assert!(hits(&[3.0, -3.0], Beyond3).is_empty());
    assert!(
        evaluate_imr_rules(&[10.0 + 3.0 * 0.1], 10.0, 0.1, &[Beyond3]).is_empty(),
        "a value exactly on the computed limit must not be a signal"
    );
    assert!(evaluate_imr_rules(&[10.0 + 2.0 * 0.1; 3], 10.0, 0.1, &[TwoOfThree2]).is_empty());
    assert_eq!(hits(&[3.01], Beyond3)[0].end, 0);
    assert!(hits(&[1.0; 8], Run9).is_empty());
    assert_eq!(hits(&[1.0; 9], Run9)[0].start, 0);
    assert_eq!(hits(&[-1.0; 8], Run8).len(), 1);
    assert!(hits(&[1.0, 1.0, 1.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0], Run9).is_empty());
    assert_eq!(hits(&[0., 1., 2., 3., 4., 5.], Trend6).len(), 1);
    assert!(hits(&[0., 1., 2., 2., 4., 5.], Trend6).is_empty());
    let alternate = (0..14).map(|i| (i % 2) as f64).collect::<Vec<_>>();
    assert_eq!(hits(&alternate, Alternating14).len(), 1);
    assert!(hits(&[2., 2., 0.], TwoOfThree2).is_empty());
    assert_eq!(hits(&[2.1, 0., 2.2], TwoOfThree2).len(), 1);
    assert!(hits(&[2.1, -2.2, 0.], TwoOfThree2).is_empty());
    assert_eq!(hits(&[1.1, 1.2, 0., 1.3, 1.4], FourOfFive1).len(), 1);
    assert_eq!(hits(&[0.5; 15], Within15).len(), 1);
    assert!(hits(&[1.0; 15], Within15).is_empty());
    assert_eq!(hits(&[1.1; 8], Outside8).len(), 1);
    assert!(hits(&[1.; 8], Outside8).is_empty());
    assert!(evaluate_imr_rules(&[0.; 20], 0., 0., &[Within15, Run9]).is_empty());
    let overlap = evaluate_imr_rules(&[1.1; 10], 0., 1., &[Run8, Run9]);
    assert_eq!(overlap.len(), 5);
    assert_eq!(
        overlap.iter().map(|h| h.end).collect::<BTreeSet<_>>().len(),
        3
    );
}

#[test]
fn control_chart_imr_summary_specs_are_not_signals_and_settings_validate() {
    let mut req = request(ControlChartType::Imr);
    req.definition.imr = Some(ImrSettings {
        rules: vec![SpcRule::Beyond3],
        lsl: Some(1.5),
        usl: Some(2.5),
        ..Default::default()
    });
    let output = compute(&req, &rows(&[1., 2., 3.])).unwrap();
    let summary = output.imr.unwrap();
    near(summary.mean, 2.);
    near(summary.average_mr, 1.);
    near(summary.sigma, 1. / 1.128);
    assert_eq!(summary.specification_exceedances, 2);
    assert_eq!(summary.flagged_points, 0);
    assert!(summary.hits.is_empty());
    req.definition.imr.as_mut().unwrap().lsl = Some(3.);
    assert!(validate_definition(&req.definition).is_err());
    req.definition.imr.as_mut().unwrap().lsl = None;
    req.definition.imr.as_mut().unwrap().rules = vec![SpcRule::Run9; 2];
    assert!(validate_definition(&req.definition).is_err());
    req.definition.imr.as_mut().unwrap().rules.clear();
    req.definition.chart_type = ControlChartType::Run;
    assert!(validate_definition(&req.definition).is_err());
}

#[test]
fn control_chart_shared_xbar_and_run_diagnostics() {
    for chart_type in [ControlChartType::XbarR, ControlChartType::XbarS] {
        let mut req = request(chart_type);
        req.definition.spc = Some(ImrSettings {
            rules: vec![SpcRule::Run9, SpcRule::Trend6],
            ..Default::default()
        });
        validate_definition(&req.definition).unwrap();
        let values = (0..20)
            .flat_map(|i| [i as f64 - 0.1, i as f64 + 0.1])
            .collect::<Vec<_>>();
        let out = compute(&req, &rows(&values)).unwrap();
        assert_eq!(out.spc.len(), 2);
        assert_eq!(out.spc[0].code, "xbar");
        assert_eq!(
            out.spc[0]
                .hits
                .iter()
                .filter(|h| h.rule == SpcRule::Trend6)
                .count(),
            15
        );
        assert_eq!(
            out.spc[0]
                .hits
                .iter()
                .filter(|h| h.rule == SpcRule::Run9)
                .count(),
            4
        );
        assert_eq!(out.spc[0].flagged_points, 15);
        assert_eq!(out.spc[1].rules, [SpcRule::Beyond3]);
        assert!(out.spc[1].hits.iter().all(|h| h.rule == SpcRule::Beyond3));
        req.definition.spc.as_mut().unwrap().rules = vec![
            SpcRule::Beyond3,
            SpcRule::Run9,
            SpcRule::Trend6,
            SpcRule::Alternating14,
            SpcRule::TwoOfThree2,
            SpcRule::FourOfFive1,
            SpcRule::Within15,
            SpcRule::Outside8,
        ];
        let nelson = compute(&req, &rows(&values)).unwrap();
        assert_eq!(nelson.spc[0].hits.len(), 84);
        assert_eq!(nelson.spc[0].flagged_points, 20);
        req.definition.spc.as_mut().unwrap().rules = vec![
            SpcRule::Beyond3,
            SpcRule::Run8,
            SpcRule::TwoOfThree2,
            SpcRule::FourOfFive1,
        ];
        let western = compute(&req, &rows(&values)).unwrap();
        assert_eq!(western.spc[0].hits.len(), 58);
        assert_eq!(western.spc[0].flagged_points, 20);
        let legacy = {
            req.definition.spc = None;
            compute(&req, &rows(&values)).unwrap()
        };
        assert_eq!(
            legacy.charts[0].points[0].upper,
            out.charts[0].points[0].upper
        );
        assert!(legacy.spc[0]
            .hits
            .iter()
            .all(|h| h.rule == SpcRule::Beyond3));
    }
    let mut req = request(ControlChartType::Run);
    req.definition.spc = Some(ImrSettings {
        rules: vec![SpcRule::Trend6],
        ..Default::default()
    });
    let out = compute(&req, &rows(&[1., 2., 3., 4., 5., 6., 7.])).unwrap();
    assert_eq!(out.spc[0].hits.len(), 2);
    assert_eq!(out.spc[0].sigma, None);
    assert!(out.charts[0].points.iter().all(|p| p.lower.is_none()));
    assert!(out.warnings.contains(&"runPatterns".into()));
}

#[test]
fn control_chart_shared_attribute_rules_use_unclipped_variance() {
    let mut req = request(ControlChartType::U);
    req.definition.spc = Some(ImrSettings {
        rules: vec![SpcRule::Trend6],
        ..Default::default()
    });
    let mut data = rows(&[1., 1., 1., 1., 1., 1.]);
    for (row, size) in data.iter_mut().zip([100., 90., 80., 70., 60., 50.]) {
        row.size = size;
    }
    let out = compute(&req, &data).unwrap();
    assert_eq!(out.spc[0].hits.len(), 1);
    assert!(out.spc[0]
        .warnings
        .contains(&"attributeRuleQualification".into()));
    assert!(out.charts[0].points.iter().all(|p| p.lower == Some(0.)));
    let zero = compute(&req, &rows(&[0.; 20])).unwrap();
    assert!(zero.spc[0].hits.is_empty());
    assert!(zero.spc[0]
        .warnings
        .contains(&"supplementaryUnavailable".into()));
    req.definition.spc.as_mut().unwrap().rules = vec![SpcRule::Run9];
    assert!(validate_definition(&req.definition).is_err());
}

#[test]
fn control_chart_shared_legacy_and_memory_eligibility() {
    for chart_type in [
        ControlChartType::P,
        ControlChartType::Np,
        ControlChartType::C,
        ControlChartType::U,
    ] {
        let req = request(chart_type);
        let out = compute(&req, &rows(&[1., 2., 3., 1., 2., 8.])).unwrap();
        assert_eq!(out.spc[0].rules, [SpcRule::Beyond3]);
        assert_eq!(
            out.spc[0].flagged_points,
            out.charts[0]
                .points
                .iter()
                .filter(|p| p.beyond_limits)
                .count()
        );
    }
    for chart_type in [ControlChartType::Ewma, ControlChartType::Cusum] {
        let mut req = memory_request(chart_type, 0., 1.);
        req.definition.spc = Some(ImrSettings::default());
        validate_definition(&req.definition).unwrap();
        let out = compute(&req, &rows(&[0., 0., 20.])).unwrap();
        for (chart, diagnostic) in out.charts.iter().zip(&out.spc) {
            assert_eq!(
                diagnostic.flagged_points,
                chart.points.iter().filter(|p| p.beyond_limits).count()
            );
            assert!(diagnostic.hits.iter().all(|h| h.rule == SpcRule::Beyond3));
        }
        req.definition.spc.as_mut().unwrap().rules = vec![SpcRule::Beyond3];
        assert!(validate_definition(&req.definition).is_err());
    }
}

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
            memory: None,
            imr: None,
            spc: None,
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

fn memory_request(
    chart_type: ControlChartType,
    target_mean: f64,
    sigma: f64,
) -> ControlChartRequest {
    let mut req = request(chart_type);
    req.definition.memory = Some(if chart_type == ControlChartType::Ewma {
        MemoryChartSettings::Ewma {
            target_mean,
            sigma,
            lambda: 0.2,
            limit_multiplier: 3.0,
        }
    } else {
        MemoryChartSettings::Cusum {
            target_mean,
            sigma,
            reference_value: 0.5,
            decision_interval: 5.0,
        }
    });
    req
}

#[test]
fn control_chart_ewma_exact_startup_limits_and_lambda_one() {
    let mut req = memory_request(ControlChartType::Ewma, 10.0, 2.0);
    req.definition.memory = Some(MemoryChartSettings::Ewma {
        target_mean: 10.0,
        sigma: 2.0,
        lambda: 0.5,
        limit_multiplier: 3.0,
    });
    let out = compute(&req, &rows(&[12.0, 8.0, 10.0])).unwrap();
    for (index, expected) in [11.0, 9.5, 9.75].iter().enumerate() {
        let p = &out.charts[0].points[index];
        near(p.value, *expected);
        near(p.center, 10.0);
        near(
            p.upper.unwrap(),
            10.0 + [3.0_f64, 11.25_f64.sqrt(), 11.8125_f64.sqrt()][index],
        );
        near(p.upper.unwrap() - 10.0, 10.0 - p.lower.unwrap());
        assert_eq!(p.row_ids, [(index + 1).to_string()]);
    }
    assert!(out.warnings.contains(&"historicalBaseline".into()));
    assert!(!out.warnings.contains(&"phaseI".into()));
    assert!(!out.warnings.contains(&"shortBaseline".into()));
    req.definition.memory = Some(MemoryChartSettings::Ewma {
        target_mean: 10.0,
        sigma: 2.0,
        lambda: 1.0,
        limit_multiplier: 3.0,
    });
    let out = compute(&req, &rows(&[16.0, 17.0, 3.0])).unwrap();
    assert_eq!(
        out.charts[0]
            .points
            .iter()
            .map(|p| p.value)
            .collect::<Vec<_>>(),
        [16.0, 17.0, 3.0]
    );
    assert_eq!(
        out.charts[0]
            .points
            .iter()
            .map(|p| p.beyond_limits)
            .collect::<Vec<_>>(),
        [false, true, true]
    );
    assert!(out.charts[0]
        .points
        .iter()
        .all(|p| p.lower == Some(4.0) && p.upper == Some(16.0)));
    req.definition.memory = Some(MemoryChartSettings::Ewma {
        target_mean: 0.0,
        sigma: 1.0,
        lambda: 1e-12,
        limit_multiplier: 3.0,
    });
    let out = compute(&req, &rows(&[0.0])).unwrap();
    assert!((out.charts[0].points[0].upper.unwrap() / 3e-12 - 1.0).abs() < 1e-12);
    req.definition.memory = Some(MemoryChartSettings::Ewma {
        target_mean: 0.0,
        sigma: 1e200,
        lambda: 1e-200,
        limit_multiplier: 3.0,
    });
    let out = compute(&req, &rows(&[0.0])).unwrap();
    near(out.charts[0].points[0].upper.unwrap(), 3.0);
}

#[test]
fn control_chart_ewma_nist_reference_and_historical_baseline_is_not_refitted() {
    // NIST/SEMATECH 6.3.2.4: rounded published EWMA statistics, not asymptotic limits.
    let values = [
        52.0, 47.0, 53.0, 49.3, 50.1, 47.0, 51.0, 50.1, 51.2, 50.5, 49.6, 47.6, 49.9, 51.3, 47.8,
        51.2, 52.6, 52.4, 53.6, 52.1,
    ];
    let expected = [
        50.60, 49.52, 50.56, 50.18, 50.16, 49.21, 49.75, 49.85, 50.26, 50.33, 50.11, 49.36, 49.52,
        50.05, 49.38, 49.92, 50.73, 51.23, 51.94, 51.99,
    ];
    let mut req = memory_request(ControlChartType::Ewma, 50.0, 2.0539);
    req.definition.memory = Some(MemoryChartSettings::Ewma {
        target_mean: 50.0,
        sigma: 2.0539,
        lambda: 0.3,
        limit_multiplier: 3.0,
    });
    let out = compute(&req, &rows(&values)).unwrap();
    for (p, expected) in out.charts[0].points.iter().zip(expected) {
        assert!((p.value - expected).abs() < 0.006);
    }
    near(
        out.charts[0].points[0].upper.unwrap(),
        50.0 + 3.0 * 2.0539 * 0.3,
    );
    let stable = compute(&req, &rows(&[50.0; 30])).unwrap();
    assert!(stable.charts[0]
        .points
        .iter()
        .all(|p| p.value == 50.0 && !p.beyond_limits));
    let shifted = compute(&req, &rows(&[55.0; 30])).unwrap();
    assert!(shifted.charts[0].points.iter().all(|p| p.center == 50.0));
    assert!(!shifted.charts[0].points[0].beyond_limits);
    assert!(shifted.charts[0].points[1..]
        .iter()
        .all(|p| p.beyond_limits));
}

#[test]
fn control_chart_cusum_two_sided_strict_boundaries_and_no_reset() {
    let mut req = memory_request(ControlChartType::Cusum, 0.0, 1.0);
    req.definition.memory = Some(MemoryChartSettings::Cusum {
        target_mean: 0.0,
        sigma: 1.0,
        reference_value: 0.5,
        decision_interval: 4.0,
    });
    let out = compute(&req, &rows(&[2.5, 2.5, 2.5, 0.0, -8.0])).unwrap();
    assert_eq!(out.charts[0].code, "cusumUpper");
    assert_eq!(out.charts[1].code, "cusumLower");
    assert_eq!(
        out.charts[0]
            .points
            .iter()
            .map(|p| p.value)
            .collect::<Vec<_>>(),
        [2.0, 4.0, 6.0, 5.5, 0.0]
    );
    assert_eq!(
        out.charts[1]
            .points
            .iter()
            .map(|p| p.value)
            .collect::<Vec<_>>(),
        [0.0, 0.0, 0.0, 0.0, 7.5]
    );
    assert_eq!(
        out.charts[0]
            .points
            .iter()
            .map(|p| p.beyond_limits)
            .collect::<Vec<_>>(),
        [false, false, true, true, false]
    );
    assert!(out.charts[1].points[4].beyond_limits);
    assert!(out
        .charts
        .iter()
        .flat_map(|c| &c.points)
        .all(|p| p.center == 0.0 && p.lower == Some(0.0) && p.upper == Some(4.0)));
    let stable = compute(&req, &rows(&[0.0])).unwrap();
    assert!(stable
        .charts
        .iter()
        .all(|c| c.points[0].value == 0.0 && !c.points[0].beyond_limits));
}

#[test]
fn control_chart_cusum_nist_reference_first_signal_fourteen() {
    // NIST/SEMATECH 6.3.1.3: sigma of the supplied observations is 0.635.
    let values = [
        324.925, 324.675, 324.725, 324.350, 325.350, 325.225, 324.125, 324.525, 325.225, 324.600,
        324.625, 325.150, 328.325, 327.250, 327.825, 328.500, 326.675, 327.775, 326.875, 328.350,
    ];
    let mut req = memory_request(ControlChartType::Cusum, 325.0, 0.635);
    req.definition.memory = Some(MemoryChartSettings::Cusum {
        target_mean: 325.0,
        sigma: 0.635,
        reference_value: 0.5,
        decision_interval: 6.6077,
    });
    let out = compute(&req, &rows(&values)).unwrap();
    assert_eq!(
        out.charts[0].points.iter().position(|p| p.beyond_limits),
        Some(13)
    );
    near(out.charts[0].points[12].value, 4.736220472440945);
    near(out.charts[0].points[13].value, 7.7795275590551185);
    assert!(out.charts[1].points.iter().all(|p| !p.beyond_limits));
}

#[test]
fn control_chart_memory_rejects_missing_mismatched_and_invalid_settings() {
    for chart in [ControlChartType::Ewma, ControlChartType::Cusum] {
        assert!(validate_definition(&request(chart).definition).is_err());
        let req = memory_request(chart, 10.0, 2.0);
        validate_definition(&req.definition).unwrap();
        let valid = serde_json::to_value(&req.definition).unwrap();
        let mut cases = vec![
            ("sigma", serde_json::json!(0)),
            ("sigma", serde_json::json!(-1)),
            ("targetMean", serde_json::json!(null)),
            ("sigma", serde_json::json!("2")),
            ("unexpected", serde_json::json!(1)),
        ];
        cases.extend(if chart == ControlChartType::Ewma {
            vec![
                ("lambda", serde_json::json!(0)),
                ("lambda", serde_json::json!(1.01)),
                ("limitMultiplier", serde_json::json!(-1)),
            ]
        } else {
            vec![
                ("referenceValue", serde_json::json!(0)),
                ("decisionInterval", serde_json::json!(-1)),
            ]
        });
        for (key, value) in cases {
            let mut bad = valid.clone();
            bad["memory"][key] = value;
            if let Ok(definition) = serde_json::from_value::<ControlChartDefinition>(bad) {
                assert!(validate_definition(&definition).is_err(), "{chart:?} {key}");
            }
        }
        let mut bad = req.definition.clone();
        bad.chart_type = if chart == ControlChartType::Ewma {
            ControlChartType::Cusum
        } else {
            ControlChartType::Imr
        };
        assert!(validate_definition(&bad).is_err());
        let mut bad = req.definition.clone();
        bad.subgroup = Some(field("group"));
        assert!(validate_definition(&bad).is_err());
        let mut bad = req.definition.clone();
        bad.sample_size_column = Some(field("size"));
        assert!(validate_definition(&bad).is_err());
        let mut bad = memory_request(chart, f64::INFINITY, 2.0);
        assert!(validate_definition(&bad.definition).is_err());
        bad = memory_request(chart, 0.0, f64::NAN);
        assert!(validate_definition(&bad.definition).is_err());
    }
    let mut overflow = memory_request(ControlChartType::Ewma, 0.0, f64::MAX);
    overflow.definition.memory = Some(MemoryChartSettings::Ewma {
        target_mean: 0.0,
        sigma: f64::MAX,
        lambda: 1.0,
        limit_multiplier: 3.0,
    });
    assert!(compute(&overflow, &rows(&[1.0])).is_err());
    assert!(compute(
        &memory_request(ControlChartType::Ewma, 1e100, 1e-100),
        &rows(&[1e100])
    )
    .is_err());
    assert!(compute(
        &memory_request(ControlChartType::Cusum, 0.0, f64::MIN_POSITIVE),
        &rows(&[f64::MAX])
    )
    .is_err());
    assert!(compute(
        &memory_request(ControlChartType::Cusum, 0.0, 1.0),
        &rows(&[f64::MAX, f64::MAX])
    )
    .is_err());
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
fn control_chart_imr_inspection_is_bounded_and_rejects_stale_bindings() {
    let state = AppState::new().unwrap();
    let mut req = request(ControlChartType::Imr);
    {
        let db = state.db.lock().unwrap();
        db.create_empty_table(
            &req.dataset_id,
            "inspection",
            &["y".into(), "lot".into()],
            &["DOUBLE".into(), "VARCHAR".into()],
        )
        .unwrap();
        let table =
            DuckDbEngine::quote_identifier(&DuckDbEngine::internal_table_name(&req.dataset_id));
        db.conn()
            .execute(
                &format!("INSERT INTO {table} (_row_id,y,lot) VALUES (?, ?, ?), (?, ?, ?)"),
                duckdb::params![
                    1_i64,
                    1.0,
                    "批".repeat(300),
                    2_i64,
                    2.0,
                    Option::<String>::None
                ],
            )
            .unwrap();
    }
    let mut lot = field("lot");
    lot.field_type = "nominal".into();
    req.definition.imr = Some(ImrSettings {
        metadata: vec![lot],
        ..Default::default()
    });
    let service = ControlChartService::new(&state);
    let output = service
        .inspect(req.clone(), vec!["1".into(), "2".into()])
        .unwrap();
    assert_eq!(output.rows.len(), 2);
    assert_eq!(output.rows[0].values.len(), 2);
    assert_eq!(
        output.rows[0].values[1]
            .value
            .as_ref()
            .unwrap()
            .chars()
            .count(),
        256
    );
    assert!(output.rows[0].values[1].truncated);
    assert!(output.rows[1].values[1].value.is_none());
    assert!(!output.rows[1].values[1].truncated);
    for row_ids in [
        vec![],
        vec!["1".into(); 3],
        vec!["1 OR 1=1".into()],
        vec!["999".into()],
    ] {
        assert!(service.inspect(req.clone(), row_ids).is_err());
    }
    req.generation = 99;
    assert!(service.inspect(req.clone(), vec!["1".into()]).is_err());
    req.generation = 0;
    req.definition.imr.as_mut().unwrap().metadata[0].column_id = Some("wrong".into());
    assert!(service.inspect(req.clone(), vec!["1".into()]).is_err());
    assert!(service.run(req).is_err());
}

#[test]
fn control_chart_subgroup_inspection_pages_verified_membership() {
    let state = AppState::new().unwrap();
    let mut req = request(ControlChartType::XbarS);
    {
        let db = state.db.lock().unwrap();
        db.create_empty_table(
            &req.dataset_id,
            "groups",
            &["y".into(), "group".into(), "lot".into()],
            &["DOUBLE".into(), "VARCHAR".into(), "VARCHAR".into()],
        )
        .unwrap();
        let table =
            DuckDbEngine::quote_identifier(&DuckDbEngine::internal_table_name(&req.dataset_id));
        for id in 1..=60_i64 {
            db.conn()
                .execute(
                    &format!("INSERT INTO {table} (_row_id,y,\"group\",lot) VALUES (?,?,?,?)"),
                    duckdb::params![
                        id,
                        (id % 30) as f64,
                        if id <= 30 { "A" } else { "B" },
                        "known lot"
                    ],
                )
                .unwrap();
        }
    }
    let mut lot = field("lot");
    lot.field_type = "nominal".into();
    req.definition.spc = Some(ImrSettings {
        metadata: vec![lot],
        ..Default::default()
    });
    let service = ControlChartService::new(&state);
    let selection = ControlChartSelection {
        code: "xbar".into(),
        index: 1,
        offset: 0,
    };
    let page = service
        .inspect_selection(req.clone(), selection.clone())
        .unwrap();
    assert_eq!(page.total_rows, Some(30));
    assert_eq!(page.rows.len(), 25);
    assert_eq!(page.rows[0].row_id, "31");
    assert_eq!(page.rows[24].row_id, "55");
    assert_eq!(
        page.rows[0]
            .values
            .iter()
            .find(|v| v.column == "group")
            .unwrap()
            .value
            .as_deref(),
        Some("B")
    );
    let page = service
        .inspect_selection(
            req.clone(),
            ControlChartSelection {
                offset: 25,
                ..selection.clone()
            },
        )
        .unwrap();
    assert_eq!(page.rows.len(), 5);
    assert_eq!(page.rows[0].row_id, "56");
    assert_eq!(page.rows[4].row_id, "60");
    for bad in [
        ControlChartSelection {
            offset: 30,
            ..selection.clone()
        },
        ControlChartSelection {
            index: 2,
            ..selection.clone()
        },
        ControlChartSelection {
            code: "individuals".into(),
            ..selection.clone()
        },
    ] {
        assert!(service.inspect_selection(req.clone(), bad).is_err());
    }
    req.generation = 99;
    assert!(service.inspect_selection(req, selection).is_err());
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
    for (chart, expected) in [
        (ControlChartType::Ewma, vec![12.0, 15.6, 14.48]),
        (ControlChartType::Cusum, vec![1.5, 5.0, 4.5]),
    ] {
        let mut memory = memory_request(chart, 10.0, 5.0);
        memory.definition.order = req.definition.order.clone();
        let out = service.run(memory.clone()).unwrap();
        for (p, expected) in out.charts[0].points.iter().zip(expected) {
            near(p.value, expected);
        }
        assert_eq!(
            out.charts[0]
                .points
                .iter()
                .map(|p| p.row_ids[0].clone())
                .collect::<Vec<_>>(),
            ["2", "3", "1"]
        );
        memory.generation = 999;
        assert!(service.run(memory.clone()).is_err());
        memory.generation = 0;
        memory.definition.response.column_id = Some("wrong".into());
        assert!(service.run(memory).is_err());
    }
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
#[test]
fn control_chart_summary_uses_pooled_counts_and_actual_subgroup_sizes() {
    let mut r = request(ControlChartType::P);
    let mut data = rows(&[1.0, 3.0]);
    data[0].size = 10.0;
    data[1].size = 30.0;
    let output = serde_json::to_value(compute(&r, &data).unwrap()).unwrap();
    assert_eq!(output["summary"]["subgroupCount"], 2);
    assert_eq!(output["summary"]["totalInspected"], 40.0);
    assert_eq!(output["summary"]["totalDefective"], 4.0);
    assert_eq!(output["summary"]["pooledP"], 0.1);
    assert_eq!(output["summary"]["sampleSize"]["minimum"], 10.0);
    assert_eq!(output["summary"]["sampleSize"]["maximum"], 30.0);
    assert_eq!(output["summary"]["sampleSize"]["constant"], false);
    assert_eq!(output["charts"][0]["points"][1]["sampleSize"], 30.0);
    assert_eq!(output["charts"][0]["points"][1]["sourceCount"], 3.0);
    r.definition.chart_type = ControlChartType::Np;
    assert!(compute(&r, &data)
        .unwrap_err()
        .to_string()
        .contains("constant"));
    data[1].size = 10.0;
    let np = serde_json::to_value(compute(&r, &data).unwrap()).unwrap();
    assert_eq!(np["summary"]["totalInspected"], 20.0);
    assert_eq!(np["summary"]["sampleSize"]["constant"], true);
    assert_eq!(np["summary"]["pooledP"], 0.2);
    let mut grouped = request(ControlChartType::XbarR);
    grouped.definition.subgroup = Some(field("Group"));
    let mut data = rows(&[1.0, 2.0, 3.0, 4.0]);
    for (i, row) in data.iter_mut().enumerate() {
        row.subgroup = Some((i / 2).to_string());
    }
    let summary = serde_json::to_value(compute(&grouped, &data).unwrap()).unwrap();
    assert_eq!(summary["summary"]["subgroupCount"], 2);
    assert_eq!(summary["summary"]["sampleSize"]["minimum"], 2.0);
    assert!(summary["summary"]["totalDefective"].is_null());
}

#[test]
fn control_chart_validation_distinguishes_numeric_checks_from_binomial_assumptions() {
    let r = request(ControlChartType::Np);
    for counts in [[0.0, 0.0], [10.0, 10.0], [1.0, 2.0]] {
        let mut data = rows(&counts);
        for row in &mut data {
            row.size = 10.0;
        }
        let output = serde_json::to_value(compute(&r, &data).unwrap()).unwrap();
        let findings = output["summary"]["validation"].as_array().unwrap();
        assert!(findings
            .iter()
            .any(|f| f["code"] == "constantSampleSize" && f["status"] == "checked"));
        assert!(findings
            .iter()
            .any(|f| f["code"] == "binomialAssumptions" && f["status"] == "requiresReview"));
        let sparse = findings
            .iter()
            .find(|f| f["code"] == "sparseBinomial")
            .unwrap();
        assert_eq!(sparse["affectedCount"], 2);
        assert_eq!(sparse["observations"], serde_json::json!([1, 2]));
    }

    for (count, size) in [
        (0.5, 10.0),
        (-1.0, 10.0),
        (11.0, 10.0),
        (1.0, 2.5),
        (1.0, 0.0),
    ] {
        let mut data = rows(&[count, 1.0]);
        for row in &mut data {
            row.size = size;
        }
        assert!(compute(&r, &data).is_err());
    }
}

#[test]
fn control_chart_rule_criteria_use_actual_unclipped_evaluation_scale() {
    let mut r = request(ControlChartType::P);
    r.definition.spc = Some(ImrSettings {
        rules: vec![SpcRule::Beyond3, SpcRule::Trend6],
        ..Default::default()
    });
    let mut data = rows(&[0.0, 4.0]);
    data[0].size = 10.0;
    data[1].size = 30.0;
    let output = serde_json::to_value(compute(&r, &data).unwrap()).unwrap();
    assert_eq!(output["spc"][0]["criteria"][0]["rule"], "beyond3");
    assert_eq!(output["spc"][0]["criteria"][0]["basis"], "plotted");
    assert_eq!(output["spc"][0]["criteria"][1]["basis"], "standardized");
    assert_eq!(output["spc"][0]["criteria"][1]["windowLength"], 6);
    near(
        output["charts"][0]["points"][0]["standardizedValue"]
            .as_f64()
            .unwrap(),
        -1.0540925533894598,
    );
    assert_eq!(output["charts"][0]["points"][0]["lower"], 0.0);
    r.definition.chart_type = ControlChartType::Imr;
    let output = serde_json::to_value(compute(&r, &rows(&[1.0, 2.0, 3.0])).unwrap()).unwrap();
    assert_eq!(output["spc"][0]["criteria"][1]["basis"], "ordered");
    assert_eq!(output["spc"][1]["criteria"][0]["basis"], "plotted");
    r.definition.chart_type = ControlChartType::P;
    let output = serde_json::to_value(compute(&r, &rows(&[0.0, 0.0])).unwrap()).unwrap();
    assert_eq!(output["spc"][0]["criteria"][1]["available"], false);
    assert!(output["charts"][0]["points"][0]["standardizedValue"].is_null());
}
