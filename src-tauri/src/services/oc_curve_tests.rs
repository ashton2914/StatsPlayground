use crate::models::oc_curve::*;
use crate::services::oc_curve_service::compute_oc_curve;

fn definition() -> OcCurveDefinition {
    serde_json::from_value(serde_json::json!({
        "kind":"ocCurve","model":{"type":"binomial"},
        "plans":[{"id":"a","name":"A","sampleSize":10,"acceptanceNumber":1}],
        "plotRange":{"lowerPercent":0.0,"upperPercent":100.0},
        "evaluationPoints":[{"kind":"fraction","value":0.1}],
        "riskPoints":null
    }))
    .unwrap()
}

#[test]
fn oc_curve_service_uses_only_worksheet_identity_and_generation() {
    use crate::services::oc_curve_service::OcCurveService;
    let state = crate::state::AppState::new().unwrap();
    let generation = {
        let db = state.db.lock().unwrap();
        db.create_empty_table("oc-context", "OC context", &[], &[])
            .unwrap();
        db.get_dataset_generation("oc-context").unwrap()
    };
    let request = OcCurveRequest {
        analysis_kind: "ocCurve".into(),
        analysis_id: "oc-analysis".into(),
        dataset_id: "oc-context".into(),
        generation,
        config_revision: 2,
        request_fingerprint: "oc-fingerprint".into(),
        definition: definition(),
    };
    let service = OcCurveService::new(&state);
    let result = service.run(request.clone()).unwrap();
    assert_eq!(result.analysis_id, request.analysis_id);
    assert_eq!(result.generation, generation);
    close(
        result.result.plans[0].evaluations[0].acceptance.value,
        0.7360989291,
    );
    let mut bad = request.clone();
    bad.config_revision = 0;
    assert!(service.run(bad).is_err());
    let mut stale = request.clone();
    stale.generation += 1;
    assert!(service.run(stale).is_err());
    let mut missing = request.clone();
    missing.dataset_id = "missing".into();
    assert!(service.run(missing).is_err());
    for key in [
        "analysisKind",
        "analysisId",
        "datasetId",
        "requestFingerprint",
    ] {
        let mut bad = serde_json::to_value(&request).unwrap();
        bad[key] = serde_json::json!("");
        assert!(
            service.run(serde_json::from_value(bad).unwrap()).is_err(),
            "{key}"
        );
    }
}

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() <= 1e-10, "{actual} != {expected}");
}

#[test]
fn oc_curve_review_equal_decimal_target_is_met_but_lower_target_fails() {
    let mut d = definition();
    d.plans[0].sample_size = 1;
    d.plans[0].acceptance_number = 0;
    d.risk_points = Some(OcRiskPoints {
        aql: OcQualityLevel::Fraction { value: 0.1 },
        ltpd: OcQualityLevel::Fraction { value: 0.2 },
        alpha_target: Some(0.1),
        beta_target: None,
    });
    let result = compute_oc_curve(&d).unwrap();
    assert_eq!(
        result.plans[0].risks.as_ref().unwrap().alpha_meets_target,
        Some(true)
    );
    assert_eq!(
        result.comparison.plans_meeting_targets,
        Some(vec!["a".into()])
    );
    d.risk_points.as_mut().unwrap().alpha_target = Some(0.1 - 1e-12);
    assert_eq!(
        compute_oc_curve(&d).unwrap().plans[0]
            .risks
            .as_ref()
            .unwrap()
            .alpha_meets_target,
        Some(false)
    );
}

#[test]
fn oc_curve_review_finite_decimal_plot_boundary_is_attainable() {
    let mut d = definition();
    d.model = OcCurveModel::Hypergeometric { lot_size: 10_000 };
    d.evaluation_points.clear();
    d.plot_range = OcPlotRange {
        lower_percent: 0.07,
        upper_percent: 0.075,
    };
    let result = compute_oc_curve(&d).unwrap();
    assert_eq!(result.plans[0].curve.len(), 1);
    assert_eq!(result.plans[0].curve[0].lot_nonconforming, Some(7));
    d.plot_range.lower_percent = 0.07000000000001;
    assert!(compute_oc_curve(&d).is_err());
    d.plot_range = OcPlotRange {
        lower_percent: 0.065,
        upper_percent: 0.07,
    };
    assert_eq!(
        compute_oc_curve(&d).unwrap().plans[0].curve[0].lot_nonconforming,
        Some(7)
    );
    d.plot_range.upper_percent = 0.06999999999999;
    assert!(compute_oc_curve(&d).is_err());
}

#[test]
fn oc_curve_review_binomial_grid_preserves_requested_endpoints() {
    let mut d = definition();
    d.plot_range = OcPlotRange {
        lower_percent: 0.003,
        upper_percent: 100.0,
    };
    let result = compute_oc_curve(&d).unwrap();
    let curve = &result.plans[0].curve;
    assert_eq!(curve.first().unwrap().fraction_nonconforming, 0.003 / 100.0);
    assert_eq!(curve.last().unwrap().fraction_nonconforming, 1.0);
    assert!(curve.iter().all(|p| p.fraction_nonconforming <= 1.0));
}

#[test]
fn oc_curve_binomial_matches_closed_form() {
    let result = compute_oc_curve(&definition()).unwrap();
    close(
        result.plans[0].evaluations[0].acceptance.value,
        0.7360989291,
    );
    assert_eq!(result.comparison.least_inspection_plan_ids, vec!["a"]);
    assert!(result.plans[0].risks.is_none());
}

#[test]
fn oc_curve_finite_lot_matches_exact_enumeration() {
    let mut d = definition();
    d.model = OcCurveModel::Hypergeometric { lot_size: 10 };
    d.plans[0].sample_size = 3;
    d.plans[0].acceptance_number = 0;
    d.evaluation_points = vec![OcQualityLevel::LotCount { value: 2 }];
    close(
        compute_oc_curve(&d).unwrap().plans[0].evaluations[0]
            .acceptance
            .value,
        7.0 / 15.0,
    );
    d.plans[0].acceptance_number = 1;
    d.evaluation_points = vec![OcQualityLevel::LotCount { value: 8 }];
    close(
        compute_oc_curve(&d).unwrap().plans[0].evaluations[0]
            .acceptance
            .value,
        1.0 / 15.0,
    );
}

#[test]
fn oc_curve_preserves_underflow_against_zero_target() {
    let mut d = definition();
    d.plans[0].sample_size = 10_000;
    d.plans[0].acceptance_number = 0;
    d.evaluation_points = vec![OcQualityLevel::Fraction { value: 0.5 }];
    let result = compute_oc_curve(&d).unwrap();
    let p = &result.plans[0].evaluations[0].acceptance;
    assert_eq!(p.value, 0.0);
    assert!(p.underflowed);
    assert!((p.log_value.unwrap() + 10_000.0 * 2.0_f64.ln()).abs() < 1e-7);
    d.plans[0].acceptance_number = 9_999;
    d.risk_points = Some(OcRiskPoints {
        aql: OcQualityLevel::Fraction { value: 0.5 },
        ltpd: OcQualityLevel::Fraction { value: 0.75 },
        alpha_target: Some(0.0),
        beta_target: None,
    });
    let result = compute_oc_curve(&d).unwrap();
    let risk = result.plans[0].risks.as_ref().unwrap();
    assert!(risk.alpha.underflowed);
    assert_eq!(risk.alpha_meets_target, Some(false));
    assert_eq!(risk.meets_targets, Some(false));
    assert_eq!(result.comparison.recommended_plan_ids, Some(vec![]));
    d.risk_points.as_mut().unwrap().alpha_target = Some(1e-300);
    assert_eq!(
        compute_oc_curve(&d)
            .unwrap()
            .comparison
            .recommended_plan_ids,
        Some(vec!["a".into()])
    );
    d.risk_points.as_mut().unwrap().alpha_target = Some(0.0);
    d.plans[0].acceptance_number = 10_000;
    assert_eq!(
        compute_oc_curve(&d)
            .unwrap()
            .comparison
            .recommended_plan_ids,
        Some(vec!["a".into()])
    );
}

#[test]
fn oc_curve_selected_levels_and_risk_targets() {
    let mut d = definition();
    d.plans[0].sample_size = 1;
    d.plans[0].acceptance_number = 0;
    d.risk_points = Some(OcRiskPoints {
        aql: OcQualityLevel::Fraction { value: 0.25 },
        ltpd: OcQualityLevel::Fraction { value: 0.5 },
        alpha_target: Some(0.25),
        beta_target: Some(0.5),
    });
    let result = compute_oc_curve(&d).unwrap();
    let risks = result.plans[0].risks.as_ref().unwrap();
    close(risks.alpha.value, 0.25);
    close(risks.beta.value, 0.5);
    assert_eq!(risks.meets_targets, Some(true));
    d.risk_points.as_mut().unwrap().alpha_target = Some(0.249);
    assert_eq!(
        compute_oc_curve(&d).unwrap().plans[0]
            .risks
            .as_ref()
            .unwrap()
            .meets_targets,
        Some(false)
    );
}

#[test]
fn oc_curve_recommends_all_least_inspection_qualifying_candidates() {
    let mut d = definition();
    d.plans = [("a", 1), ("b", 2), ("c", 2), ("d", 3)]
        .into_iter()
        .map(|(id, n)| OcCurvePlan {
            id: id.into(),
            name: id.to_uppercase(),
            sample_size: n,
            acceptance_number: 0,
        })
        .collect();
    d.risk_points = Some(OcRiskPoints {
        aql: OcQualityLevel::Fraction { value: 0.25 },
        ltpd: OcQualityLevel::Fraction { value: 0.5 },
        alpha_target: Some(0.5),
        beta_target: Some(0.3),
    });
    let result = compute_oc_curve(&d).unwrap();
    assert_eq!(result.comparison.least_inspection_plan_ids, vec!["a"]);
    assert_eq!(result.comparison.lowest_consumer_risk_plan_ids, vec!["d"]);
    assert_eq!(
        result.comparison.recommended_plan_ids,
        Some(vec!["b".into(), "c".into()])
    );
    assert_eq!(
        result.comparison.inspection_protection_tradeoff_plans,
        Some(["a".into(), "b".into()])
    );
    assert_eq!(
        result.comparison.producer_consumer_tradeoff_plans,
        Some(["a".into(), "b".into()])
    );

    d.plans.reverse();
    d.plans[1].name = "Renamed".into();
    assert_eq!(
        compute_oc_curve(&d)
            .unwrap()
            .comparison
            .recommended_plan_ids,
        Some(vec!["c".into(), "b".into()])
    );
}

#[test]
fn oc_curve_recommendation_distinguishes_missing_single_and_unmet_targets() {
    let mut d = definition();
    d.plans[0].sample_size = 1;
    d.plans[0].acceptance_number = 0;
    assert_eq!(
        compute_oc_curve(&d)
            .unwrap()
            .comparison
            .recommended_plan_ids,
        None
    );
    d.risk_points = Some(OcRiskPoints {
        aql: OcQualityLevel::Fraction { value: 0.25 },
        ltpd: OcQualityLevel::Fraction { value: 0.5 },
        alpha_target: None,
        beta_target: None,
    });
    for (alpha, beta, expected) in [
        (None, None, None),
        (Some(0.25), None, Some(vec!["a".to_string()])),
        (None, Some(0.5), Some(vec!["a".to_string()])),
        (Some(0.25), Some(0.49), Some(vec![])),
    ] {
        let risks = d.risk_points.as_mut().unwrap();
        risks.alpha_target = alpha;
        risks.beta_target = beta;
        assert_eq!(
            compute_oc_curve(&d)
                .unwrap()
                .comparison
                .recommended_plan_ids,
            expected
        );
    }
}

#[test]
fn oc_curve_finite_recommendation_uses_exact_count_risks_outside_plot() {
    let mut d = definition();
    d.model = OcCurveModel::Hypergeometric { lot_size: 4 };
    d.plans = [("a", 1), ("b", 2)]
        .into_iter()
        .map(|(id, n)| OcCurvePlan {
            id: id.into(),
            name: id.into(),
            sample_size: n,
            acceptance_number: 0,
        })
        .collect();
    d.plot_range.upper_percent = 1.0;
    d.evaluation_points = vec![];
    d.risk_points = Some(OcRiskPoints {
        aql: OcQualityLevel::LotCount { value: 1 },
        ltpd: OcQualityLevel::LotCount { value: 2 },
        alpha_target: Some(0.5),
        beta_target: Some(0.2),
    });
    let result = compute_oc_curve(&d).unwrap();
    close(
        result.plans[1].risks.as_ref().unwrap().beta.value,
        1.0 / 6.0,
    );
    assert_eq!(
        result.comparison.recommended_plan_ids,
        Some(vec!["b".into()])
    );
    assert_eq!(result.plans[1].curve.len(), 1);
}

#[test]
fn oc_curve_comparison_ties_and_crossing_plans() {
    let mut d = definition();
    d.plans.push(OcCurvePlan {
        id: "b".into(),
        name: "B".into(),
        ..d.plans[0].clone()
    });
    let result = compute_oc_curve(&d).unwrap();
    assert_eq!(result.comparison.least_inspection_plan_ids, vec!["a", "b"]);
    let a = serde_json::to_value(&result.plans[0]).unwrap();
    d.plans.reverse();
    let reversed = compute_oc_curve(&d).unwrap();
    assert_eq!(serde_json::to_value(&reversed.plans[1]).unwrap(), a);
    assert!(!result.comparison.inspection_protection_tradeoff);
    assert!(!result.comparison.producer_consumer_tradeoff);

    d.plans[0].sample_size = 20;
    d.plans[1].acceptance_number = 0;
    d.plans.push(OcCurvePlan {
        id: "c".into(),
        name: "C".into(),
        sample_size: 20,
        acceptance_number: 0,
    });
    d.evaluation_points = vec![
        OcQualityLevel::Fraction { value: 0.01 },
        OcQualityLevel::Fraction { value: 0.3 },
    ];
    d.risk_points = Some(OcRiskPoints {
        aql: d.evaluation_points[0].clone(),
        ltpd: d.evaluation_points[1].clone(),
        alpha_target: None,
        beta_target: None,
    });
    let crossing = compute_oc_curve(&d).unwrap();
    let b = &crossing.plans[0];
    let a = &crossing.plans[1];
    assert!(a.evaluations[0].acceptance.value < b.evaluations[0].acceptance.value);
    assert!(a.evaluations[1].acceptance.value > b.evaluations[1].acceptance.value);
    assert_eq!(crossing.comparison.least_inspection_plan_ids, vec!["a"]);
    assert_eq!(crossing.comparison.lowest_producer_risk_plan_ids, vec!["b"]);
    assert_eq!(crossing.comparison.lowest_consumer_risk_plan_ids, vec!["c"]);
    assert!(crossing.comparison.inspection_protection_tradeoff);
    assert!(crossing.comparison.producer_consumer_tradeoff);
    let retained = serde_json::to_value(b).unwrap();
    d.plans.retain(|p| p.id != "a");
    d.plans.reverse();
    assert_eq!(
        serde_json::to_value(&compute_oc_curve(&d).unwrap().plans[1]).unwrap(),
        retained
    );
}

#[test]
fn oc_curve_sparse_grid_and_independent_evaluations_and_targets() {
    let mut d = definition();
    d.plans[0].sample_size = 1;
    d.plans[0].acceptance_number = 0;
    d.plot_range.upper_percent = 1.0;
    d.evaluation_points = vec![
        OcQualityLevel::Fraction { value: 0.3 },
        OcQualityLevel::Fraction { value: 0.99 },
    ];
    d.risk_points = Some(OcRiskPoints {
        aql: OcQualityLevel::Fraction { value: 0.25 },
        ltpd: OcQualityLevel::Fraction { value: 0.5 },
        alpha_target: None,
        beta_target: None,
    });
    for (alpha, beta, outcome) in [
        (None, None, None),
        (Some(0.25), None, Some(true)),
        (None, Some(0.49), Some(false)),
        (None, Some(0.5), Some(true)),
        (Some(0.25), Some(0.49), Some(false)),
    ] {
        let risk = d.risk_points.as_mut().unwrap();
        risk.alpha_target = alpha;
        risk.beta_target = beta;
        let result = compute_oc_curve(&d).unwrap();
        let plan = &result.plans[0];
        assert_eq!(plan.risks.as_ref().unwrap().meets_targets, outcome);
        assert_eq!(
            result.comparison.plans_meeting_targets,
            outcome.map(|pass| if pass { vec!["a".to_string()] } else { vec![] })
        );
        assert_eq!(plan.curve.len(), 201);
        assert!(plan.curve.iter().all(|p| p.fraction_nonconforming <= 0.01));
        close(plan.evaluations[0].fraction_nonconforming, 0.3);
        close(plan.evaluations[1].fraction_nonconforming, 0.99);
    }
    d.model = OcCurveModel::Hypergeometric { lot_size: 10 };
    d.plot_range = OcPlotRange {
        lower_percent: 1.0,
        upper_percent: 15.0,
    };
    d.evaluation_points = vec![OcQualityLevel::LotCount { value: 9 }];
    d.risk_points = Some(OcRiskPoints {
        aql: OcQualityLevel::LotCount { value: 2 },
        ltpd: OcQualityLevel::LotCount { value: 8 },
        alpha_target: None,
        beta_target: None,
    });
    let result = compute_oc_curve(&d).unwrap();
    assert_eq!(result.plans[0].curve.len(), 1);
    assert_eq!(result.plans[0].curve[0].lot_nonconforming, Some(1));
    close(result.plans[0].evaluations[0].acceptance.value, 0.1);
}

#[test]
fn oc_curve_nullable_fields_are_required_and_bounds_are_shared() {
    let mut value = serde_json::to_value(definition()).unwrap();
    value.as_object_mut().unwrap().remove("riskPoints");
    assert!(serde_json::from_value::<OcCurveDefinition>(value).is_err());
    for field in ["alphaTarget", "betaTarget"] {
        let mut value = serde_json::to_value(definition()).unwrap();
        value["riskPoints"] = serde_json::json!({
            "aql":{"kind":"fraction","value":0.1}, "ltpd":{"kind":"fraction","value":0.2},
            "alphaTarget":null, "betaTarget":null
        });
        value["riskPoints"].as_object_mut().unwrap().remove(field);
        assert!(
            serde_json::from_value::<OcCurveDefinition>(value).is_err(),
            "{field}"
        );
    }
    let mut d = definition();
    d.plans = (0..8)
        .map(|i| OcCurvePlan {
            id: i.to_string(),
            ..d.plans[0].clone()
        })
        .collect();
    d.evaluation_points = (0..8)
        .map(|i| OcQualityLevel::Fraction {
            value: i as f64 / 10.0,
        })
        .collect();
    assert_eq!(compute_oc_curve(&d).unwrap().plans.len(), 8);
    d.evaluation_points
        .push(OcQualityLevel::Fraction { value: 0.9 });
    assert!(compute_oc_curve(&d).is_err());
    d.evaluation_points.clear();
    d.plans.push(OcCurvePlan {
        id: "9".into(),
        ..d.plans[0].clone()
    });
    assert!(compute_oc_curve(&d).is_err());
}

#[test]
fn oc_curve_rejects_invalid_or_unattainable_inputs() {
    let mut d = definition();
    d.plans[0].sample_size = 0;
    assert!(compute_oc_curve(&d).is_err());
    d = definition();
    d.model = OcCurveModel::Hypergeometric { lot_size: 10 };
    assert!(
        compute_oc_curve(&d).is_err(),
        "fraction input must not silently become lot count"
    );
    d.evaluation_points.clear();
    d.plot_range.lower_percent = 1.0;
    d.plot_range.upper_percent = 2.0;
    assert!(
        compute_oc_curve(&d).is_err(),
        "no attainable finite-lot level"
    );
}

#[test]
fn oc_curve_matches_independent_high_precision_references() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("tests")
        .join("fixtures")
        .join("oc-curve-reference.json");
    let fixtures: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    for case in fixtures["cases"].as_array().unwrap() {
        let mut d = definition();
        d.plans[0].sample_size = case["sampleSize"].as_u64().unwrap();
        d.plans[0].acceptance_number = case["acceptanceNumber"].as_u64().unwrap();
        if case["model"] == "binomial" {
            d.evaluation_points = vec![OcQualityLevel::Fraction {
                value: case["fraction"].as_f64().unwrap(),
            }];
        } else {
            d.model = OcCurveModel::Hypergeometric {
                lot_size: case["lotSize"].as_u64().unwrap(),
            };
            d.evaluation_points = vec![OcQualityLevel::LotCount {
                value: case["lotNonconforming"].as_u64().unwrap(),
            }];
        }
        let result = compute_oc_curve(&d).unwrap();
        let evaluated = &result.plans[0].evaluations[0];
        for (name, p) in [
            ("acceptance", &evaluated.acceptance),
            ("rejection", &evaluated.rejection),
        ] {
            let expected: f64 = case[name]["decimal"].as_str().unwrap().parse().unwrap();
            close(p.value, expected);
            if expected >= 1e-10 {
                assert!(
                    ((p.value - expected) / expected).abs() <= 1e-8,
                    "{case} {name}"
                );
            }
            if case[name]["decimal"] != "0" {
                let expected_log: f64 = case[name]["log"].as_str().unwrap().parse().unwrap();
                assert!(
                    (p.log_value.unwrap() - expected_log).abs() <= 1e-7,
                    "{case} {name}: {:?}",
                    p.log_value
                );
                assert_eq!(p.underflowed, expected == 0.0);
            } else {
                assert!(p.log_value.is_none());
                assert!(!p.underflowed);
            }
        }
        let curve = &result.plans[0].curve;
        assert!(curve.len() <= 203);
        assert!(curve
            .windows(2)
            .all(|pair| pair[0].acceptance.value + 1e-12 >= pair[1].acceptance.value));
    }
}

#[test]
fn oc_curve_enforces_plan_level_and_target_boundaries() {
    let base = serde_json::to_value(definition()).unwrap();
    let rejects = |change: fn(&mut serde_json::Value)| {
        let mut value = base.clone();
        change(&mut value);
        let input = value.to_string();
        let result = serde_json::from_value::<OcCurveDefinition>(value)
            .map_err(|e| e.to_string())
            .and_then(|d| compute_oc_curve(&d).map_err(|e| e.to_string()));
        assert!(result.is_err(), "unexpectedly accepted {input}");
    };
    rejects(|v| v["plans"][0]["sampleSize"] = 10_001.into());
    rejects(|v| v["plans"][0]["sampleSize"] = serde_json::json!(1.5));
    rejects(|v| v["plans"][0]["acceptanceNumber"] = 11.into());
    rejects(|v| v["model"] = serde_json::json!({"type":"hypergeometric","lotSize":1_000_001}));
    rejects(|v| v["plotRange"]["upperPercent"] = 101.into());
    rejects(|v| v["model"]["unexpected"] = true.into());
    rejects(|v| v["plans"] = serde_json::json!([]));
    rejects(|v| {
        let plan = v["plans"][0].clone();
        v["plans"].as_array_mut().unwrap().push(plan);
    });
    rejects(|v| {
        v["riskPoints"] = serde_json::json!({
            "aql":{"kind":"fraction","value":0.2},"ltpd":{"kind":"fraction","value":0.1},
            "alphaTarget":null,"betaTarget":null
        })
    });
    let mut d = definition();
    d.plans[0].acceptance_number = 10;
    let result = compute_oc_curve(&d).unwrap();
    assert_eq!(result.plans[0].rejection_number, 11);
    assert!(result.plans[0]
        .curve
        .iter()
        .all(|p| p.acceptance.value == 1.0 && p.rejection.value == 0.0));
    d.model = OcCurveModel::Hypergeometric { lot_size: 10 };
    d.evaluation_points = vec![OcQualityLevel::LotCount { value: 4 }];
    d.plans[0].acceptance_number = 3;
    let result = compute_oc_curve(&d).unwrap();
    assert_eq!(result.plans[0].evaluations[0].acceptance.value, 0.0);
    d.plans[0].acceptance_number = 4;
    assert_eq!(
        compute_oc_curve(&d).unwrap().plans[0].evaluations[0]
            .acceptance
            .value,
        1.0
    );
}
