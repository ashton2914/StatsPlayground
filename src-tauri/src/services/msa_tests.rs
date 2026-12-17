use super::msa_service::*;
use crate::engine::duckdb_engine::DuckDbEngine;
use crate::models::msa::*;

fn field(name: &str, numeric: bool) -> MsaField {
    MsaField {
        column_id: None,
        name: name.into(),
        field_type: if numeric { "continuous" } else { "nominal" }.into(),
    }
}
fn request(study: MsaStudy, model: MsaModel) -> MsaRequest {
    let grouping = matches!(
        study,
        MsaStudy::Crossed
            | MsaStudy::Advanced
            | MsaStudy::Expanded
            | MsaStudy::Destructive
            | MsaStudy::Attribute
    );
    MsaRequest {
        analysis_kind: "msa".into(),
        analysis_id: "msa-1".into(),
        dataset_id: "msa-data".into(),
        generation: 0,
        config_revision: 1,
        request_fingerprint: "fixture".into(),
        definition: MsaDefinition {
            kind: "msa".into(),
            study,
            roles: MsaRoles {
                response: field("y", true),
                part: grouping.then(|| field("part", false)),
                operator: grouping.then(|| field("op", false)),
                third: None,
                reference: None,
                order: None,
            },
            settings: MsaSettings {
                type_i_criteria: None,
                emp_reports: None,
                method: None,
                model,
                estimator: MsaEstimator::Reml,
                chart_dispersion_type: MsaChartDispersionType::Range,
                calculation_mode: None,
                confidence_level: 0.95,
                sigma_multiplier: 6.0,
                tolerance: Some(30.0),
                reference_value: Some(10.0),
                tolerance_portion: 0.2,
                historical_sigma: Some(5.0),
                max_iterations: 200,
                convergence_limit: 1e-6,
                missing_policy: "exclude".into(),
            },
        },
    }
}

fn range_request() -> MsaRequest {
    let mut req = request(MsaStudy::Crossed, MsaModel::Crossed);
    req.definition.settings.calculation_mode = Some(MsaCalculationMode::DispersionMethodV1);
    req.definition.settings.estimator = MsaEstimator::AverageRange;
    req
}

fn emp_request() -> MsaRequest {
    let mut req = request(MsaStudy::Crossed, MsaModel::Crossed);
    req.definition.settings.calculation_mode = Some(MsaCalculationMode::JmpMethodV1);
    req.definition.settings.method = Some(MsaMethod::Emp);
    req.definition.settings.estimator = MsaEstimator::Auto;
    req
}

fn emp_component_fixture() -> Vec<MsaRow> {
    let mut rows = vec![];
    for (operator, a) in [("a", -1.0), ("b", 1.0)] {
        for (part, b) in [("p", -1.0), ("q", 1.0)] {
            for replicate in [-1.0, 1.0] {
                rows.push(row(
                    10.0 + (9.0_f64 / 8.0).sqrt() * a
                        + (41.0_f64 / 8.0).sqrt() * b
                        + (5.0_f64 / 8.0).sqrt() * a * b
                        + (0.5_f64).sqrt() * replicate,
                    part,
                    operator,
                    rows.len() + 1,
                ));
            }
        }
    }
    rows
}

fn emp_options(request: &MsaRequest, include_interactions: bool) -> MsaRequest {
    let mut value = serde_json::to_value(request).unwrap();
    value["definition"]["settings"]["empReports"] = serde_json::json!({
        "schemaVersion": 1,
        "alpha": 0.05,
        "includeInteractionsInReproducibility": include_interactions,
        "measurementIncrement": 0.1,
        "lowerTolerance": null,
        "upperTolerance": null
    });
    serde_json::from_value(value).expect("Versioned EMP report settings should be accepted")
}

pub(super) fn shift_service_fixture() -> (crate::state::AppState,MsaRequest) {
    let state = crate::state::AppState::new().unwrap();
    let req = emp_request();
    seed_shift_fixture(&state,&req);
    (state,req)
}

fn seed_shift_fixture(state:&crate::state::AppState,req:&MsaRequest) {
    let db = state.db.lock().unwrap();
    db.create_empty_table(&req.dataset_id,"EMP shift",&["y".into(),"part".into(),"op".into()],
        &["DOUBLE".into(),"VARCHAR".into(),"VARCHAR".into()]).unwrap();
    let table = DuckDbEngine::quote_identifier(&DuckDbEngine::internal_table_name(&req.dataset_id));
    let sql = format!("INSERT INTO {table} (_row_id,y,part,op) VALUES ($1,$2,$3,$4)");
    for (i,r) in emp_component_fixture().iter().enumerate() {
        db.conn().execute(&sql,duckdb::params![i as i64+1,r.y,&r.part,&r.operator]).unwrap();
    }
}

pub(super) fn shift_request(response:&MsaResponse,id:&str)->crate::models::msa_emp_shift::MsaEmpShiftRequest {
    use crate::models::msa_emp_shift::*;
    let basis = response.emp_shift_basis.as_ref().expect("EMP run must issue a server-owned fitted basis");
    MsaEmpShiftRequest {
        identity:MsaEmpShiftIdentity{
            analysis_kind:response.analysis_kind.clone(),analysis_id:response.analysis_id.clone(),
            dataset_id:response.dataset_id.clone(),generation:response.generation,
            config_revision:response.config_revision,request_fingerprint:response.request_fingerprint.clone(),
            basis_token:basis.token.clone(),profile_request_id:id.into(),
        },settings:basis.defaults.clone(),
    }
}

#[test]
fn msa_emp_shift_service_basis_defaults_and_reuse() {
    let (state,mut req) = shift_service_fixture();
    let service = MsaService::new(&state);
    let first = service.run(req.clone()).unwrap();
    let input = shift_request(&first,"first");
    assert!((input.settings.shifted_part_sd-3.0).abs()<1e-10);
    assert!((input.settings.bias_sd-3.0_f64.sqrt()).abs()<1e-10,"include full reproducibility");
    assert!((input.settings.repeatability_sd-1.0).abs()<1e-10);
    let output = service.profile_shift(input.clone()).unwrap();
    assert_eq!(output.identity,input.identity);
    assert_eq!(output.settings,input.settings);
    req.config_revision += 1;
    req.request_fingerprint = "profile-save".into();
    let mut options = crate::models::msa_emp::MsaEmpReportSettings::default();
    let mut profile = input.settings.clone();
    profile.mean_shift=1.0;
    options.shift_profile=Some(profile);
    // Keep every other report input identical to the original optional defaults.
    req.definition.settings.emp_reports=Some(options.clone());
    let baseline_with_options = service.run(req.clone()).unwrap();
    options.shift_profile.as_mut().unwrap().mean_shift=2.0;
    req.definition.settings.emp_reports=Some(options);
    req.config_revision += 1;
    req.request_fingerprint = "profile-save-2".into();
    let reused=service.run(req.clone()).unwrap();
    assert!(reused.emp_shift_basis.as_ref().unwrap().fit_reused,"profiler-only save must not refit");
    assert_ne!(baseline_with_options.emp_shift_basis.as_ref().unwrap().token,reused.emp_shift_basis.as_ref().unwrap().token);
    assert!(service.profile_shift(shift_request(&baseline_with_options,"old-revision")).is_err());
    req.definition.settings.confidence_level=0.9;
    req.config_revision+=1;
    req.request_fingerprint="other-statistical-input".into();
    assert!(!service.run(req).unwrap().emp_shift_basis.as_ref().unwrap().fit_reused,
        "every other statistical input must miss the profiler-only fit cache");
}

#[test]
fn msa_emp_shift_service_rejects_mismatched_fences_and_missing_basis() {
    let (state,req)=shift_service_fixture();
    let service=MsaService::new(&state);
    let response=service.run(req).unwrap();
    let input=shift_request(&response,"fence");
    for field in ["analysisKind","analysisId","datasetId","generation","configRevision","requestFingerprint","basisToken"] {
        let mut value=serde_json::to_value(&input).unwrap();
        value["identity"][field]=if matches!(field,"generation"|"configRevision"){serde_json::json!(999)}else{serde_json::json!("wrong")};
        let bad=serde_json::from_value(value).unwrap();
        assert!(service.profile_shift(bad).is_err(),"must reject {field}");
    }
}

#[test]
fn msa_emp_shift_service_cancellation_before_registration_is_fenced() {
    let (state,req)=shift_service_fixture();
    let service=MsaService::new(&state);
    let response=service.run(req).unwrap();
    let input=shift_request(&response,"cancel-before-register");
    service.cancel_shift(input.identity.clone()).unwrap();
    assert!(service.profile_shift(input.clone()).is_err(),"cancellation cannot lose a scheduling race");
    let mut other=input;
    other.identity.profile_request_id="different-request".into();
    assert!(service.profile_shift(other).is_ok(),"a tombstone cannot cancel a different request");
}

#[test]
fn msa_emp_shift_service_invalidates_reused_project_and_table_ids() {
    let (state,req)=shift_service_fixture();
    let first=MsaService::new(&state).run(req.clone()).unwrap();
    let old=shift_request(&first,"old-project");
    state.reset_db().unwrap();
    seed_shift_fixture(&state,&req);
    assert!(MsaService::new(&state).profile_shift(old).is_err(),"project incarnation defeats reused IDs/generation");
    let second=MsaService::new(&state).run(req.clone()).unwrap();
    let old=shift_request(&second,"old-physical-table");
    {
        let db=state.db.lock().unwrap();
        db.delete_dataset(&req.dataset_id).unwrap();
    }
    seed_shift_fixture(&state,&req);
    assert!(MsaService::new(&state).profile_shift(old).is_err(),"physical incarnation defeats reused IDs/generation");
}

#[test]
fn msa_emp_shift_service_bounds_basis_cache_and_checks_dataset_versions() {
    let (state,mut req)=shift_service_fixture();
    let service=MsaService::new(&state);
    let original=service.run(req.clone()).unwrap();
    for i in 0..17 {
        req.analysis_id=format!("other-{i}");
        service.run(req.clone()).unwrap();
    }
    assert!(service.profile_shift(shift_request(&original,"evicted")).is_err(),"bounded cache must evict old bases");
    let current=service.run(req.clone()).unwrap();
    {
        let db=state.db.lock().unwrap();
        db.conn().execute("UPDATE _meta_datasets SET updated_at=? WHERE id=?",duckdb::params!["replacement-version",&req.dataset_id]).unwrap();
    }
    assert!(service.profile_shift(shift_request(&current,"old-version")).is_err());
}

#[test]
fn msa_emp_misclassification_full_model_and_derived_tolerance() {
    let rows = emp_component_fixture();
    let mut req = emp_options(&emp_request(), false);
    req.definition.settings.tolerance = None;
    let options = req.definition.settings.emp_reports.as_mut().unwrap();
    options.lower_tolerance = Some(5.0);
    options.upper_tolerance = Some(14.0);
    let response = serde_json::to_value(compute(&req, &rows).unwrap()).unwrap();
    let report = &response["empReports"]["misclassification"];
    let probabilities = report["probabilities"].as_array().expect("EMP misclassification report");
    for (code, expected) in [
        ("trueGood", 0.8609984280013174),
        ("rejectedGood", 0.11710100652467703),
        ("acceptedBad", 0.03971490259743071),
        ("rejectGivenGood", 0.13600606309643326),
        ("acceptGivenBad", 0.2857154924680069),
    ] {
        let value = probabilities.iter().find(|p| p["code"] == code).unwrap()["value"].as_f64().unwrap();
        near(value, expected, 2e-10);
    }
    near(report["measurementVariance"].as_f64().unwrap(), 4.0, 1e-10);
    near(report["toleranceWidth"].as_f64().unwrap(), 9.0, 1e-12);
    let gauge = response["empReports"]["aiagGaugeRr"]["components"].as_array().unwrap()
        .iter().find(|c| c["source"] == "gaugeRR").unwrap();
    near(gauge["tolerancePercent"].as_f64().unwrap(), 100.0 * 6.0 * 2.0 / 9.0, 1e-10);
    req.definition.settings.emp_reports.as_mut().unwrap().include_interactions_in_reproducibility = true;
    let changed = serde_json::to_value(compute(&req, &rows).unwrap()).unwrap();
    assert_eq!(changed["empReports"]["misclassification"], *report, "EMP display convention must not change the probability model");
    req.definition.settings.emp_reports.as_mut().unwrap().upper_tolerance = None;
    let missing = serde_json::to_value(compute(&req, &rows).unwrap()).unwrap();
    assert_eq!(missing["empReports"]["misclassification"]["unavailableReason"], "absoluteLimitsRequired");
}

#[test]
fn msa_emp_misclassification_rejects_conflicting_width() {
    let mut req = emp_options(&emp_request(), false);
    let options = req.definition.settings.emp_reports.as_mut().unwrap();
    options.lower_tolerance = Some(5.0);
    options.upper_tolerance = Some(14.0);
    assert!(validate_definition(&req.definition).is_err(), "Explicit width30 conflicts with endpoints of width9");
    req.definition.settings.tolerance = Some(9.0);
    assert!(validate_definition(&req.definition).is_ok());
    req.definition.settings.emp_reports.as_mut().unwrap().lower_tolerance = None;
    assert!(validate_definition(&req.definition).is_ok(), "Legacy width-only configurations remain valid");
}

#[test]
fn msa_emp_optional_standard_does_not_change_core_fit() {
    let state = crate::state::AppState::new().unwrap();
    let mut req = emp_request();
    {
        let db = state.db.lock().unwrap();
        db.create_empty_table(&req.dataset_id, "Optional Standard", &["y".into(), "part".into(), "op".into(), "standard".into()],
            &["DOUBLE".into(), "VARCHAR".into(), "VARCHAR".into(), "DOUBLE".into()]).unwrap();
        let table = DuckDbEngine::quote_identifier(&DuckDbEngine::internal_table_name(&req.dataset_id));
        let sql = format!("INSERT INTO {table} (_row_id,y,part,op,standard) VALUES ($1,$2,$3,$4,$5)");
        for (i, r) in emp_component_fixture().iter().enumerate() {
            let standard = match i { 0 => None, 1 => Some(f64::NAN), _ => Some(if r.part == "p" { 0.0 } else { 10.0 }) };
            db.conn().execute(&sql, duckdb::params![i as i64 + 1, r.y, &r.part, &r.operator, standard]).unwrap();
        }
    }
    let service = MsaService::new(&state);
    let baseline = serde_json::to_value(service.run(req.clone()).unwrap()).unwrap();
    req.definition.roles.reference = Some(field("standard", true));
    for policy in ["exclude", "error"] {
        req.definition.settings.missing_policy = policy.into();
        let result = service.run(req.clone()).expect("Optional Standard cannot reject core EMP rows");
        let value = serde_json::to_value(result).unwrap();
        for key in ["observations", "components", "metrics", "exclusions", "emp", "charts"] {
            assert_eq!(value[key], baseline[key], "Standard must not alter core {key}");
        }
        let report = &value["empReports"]["linearity"];
        assert_eq!(report["observations"], 6);
        assert_eq!(report["exclusions"].as_array().unwrap().len(), 2);
        assert_eq!(report["exclusions"][0]["reason"], "missing");
        assert_eq!(report["exclusions"][1]["reason"], "nonFinite");
    }
    let mut rows = emp_component_fixture();
    for r in &mut rows { r.standard = Some(0.0); }
    let result = serde_json::to_value(compute(&req, &rows).unwrap()).unwrap();
    assert_eq!(result["empReports"]["linearity"]["unavailableReason"], "constantStandards");
    for r in &mut rows { r.standard = None; }
    rows[0].standard = Some(0.0);
    rows[1].standard = Some(1.0);
    let result = serde_json::to_value(compute(&req, &rows).unwrap()).unwrap();
    assert_eq!(result["observations"], rows.len());
    assert_eq!(result["empReports"]["linearity"]["unavailableReason"], "insufficientPairs");
    req.definition.roles.reference.as_mut().unwrap().field_type = "nominal".into();
    assert!(compute(&req, &rows).is_err(), "EMP Standard remains numeric");
}

#[test]
fn msa_emp_linearity_known_ols_and_anova() {
    let mut req = emp_request();
    req.definition.roles.reference = Some(field("standard", true));
    let mut rows = vec![];
    for op in ["a", "b"] {
        for x in [0.0, 10.0, 20.0] {
            for noise in [-1.0, 0.0, 1.0] {
                let mut r = row(x + 2.0 + 0.1*x + noise, &x.to_string(), op, rows.len()+1);
                r.standard = Some(x); rows.push(r);
            }
        }
    }
    let json = serde_json::to_value(compute(&req, &rows).unwrap()).unwrap();
    let report = &json["empReports"]["linearity"];
    let statistic = |code: &str| report["statistics"].as_array().expect("Integrated OLS statistics")
        .iter().find(|r| r["code"] == code).unwrap()["value"].as_f64().unwrap();
    near(statistic("slope"), 0.1, 1e-12);
    near(statistic("intercept"), 2.0, 1e-12);
    near(statistic("linearity"), 3.0, 1e-12);
    near(report["anova"][0]["sumSquares"].as_f64().unwrap(), 12.0, 1e-10);
    near(report["anova"][1]["sumSquares"].as_f64().unwrap(), 12.0, 1e-10);
    near(report["anova"][0]["fRatio"].as_f64().unwrap(), 16.0, 1e-10);
    near(report["anova"][0]["fRatio"].as_f64().unwrap(), statistic("slopeTRatio").powi(2), 1e-10);
    near(report["overallBias"]["bias"].as_f64().unwrap(), 3.0, 1e-12);
    assert!(report["overallBias"]["pValue"].as_f64().unwrap() < 0.001);
    assert_eq!(report["averageBias"].as_array().unwrap().len(), 3);
    assert!(report["points"].as_array().unwrap().iter().all(|p| p["lower"].as_f64().unwrap() < p["fitted"].as_f64().unwrap()
        && p["upper"].as_f64().unwrap() > p["fitted"].as_f64().unwrap()));
    req.definition.settings.historical_sigma = None;
    let json = serde_json::to_value(compute(&req, &rows).unwrap()).unwrap();
    let statistic = json["empReports"]["linearity"]["statistics"].as_array().unwrap().iter().find(|r| r["code"] == "linearity").unwrap();
    assert!(statistic["value"].is_null());
}

#[test]
fn msa_emp_anom_two_groups_matches_t_reference() {
    let out = compute(&emp_request(), &emp_component_fixture()).unwrap();
    let json = serde_json::to_value(out).unwrap();
    let bias = &json["empReports"]["comparisons"]["bias"];
    assert_eq!(bias["denominatorDf"], 1.0, "Crossed bias uses the interaction stratum");
    let groups = bias["groups"].as_array().expect("Formal bias comparisons must be returned");
    // Interaction MS = 5, b*n = 4, variance of a centered operator mean = 5/8.
    let half_width = 12.7062047364321 * (0.625_f64).sqrt();
    assert!((groups[0]["lower"].as_f64().unwrap() - (10.0 - half_width)).abs() < 1e-8);
    assert!((groups[0]["upper"].as_f64().unwrap() - (10.0 + half_width)).abs() < 1e-8);
    assert_eq!(groups[0]["decision"], "within");
    let mut changed_product = emp_component_fixture();
    for r in &mut changed_product {
        r.y += if r.part == "p" { -1000.0 } else { 1000.0 };
    }
    let changed = serde_json::to_value(compute(&emp_request(), &changed_product).unwrap()).unwrap();
    let next = &changed["empReports"]["comparisons"]["bias"]["groups"][0];
    assert!((next["lower"].as_f64().unwrap() - groups[0]["lower"].as_f64().unwrap()).abs() < 1e-7);
}

#[test]
fn msa_emp_variance_anom_two_groups_matches_f_reference() {
    let mut req = emp_request();
    req.definition.settings.chart_dispersion_type = MsaChartDispersionType::StandardDeviation;
    let out = serde_json::to_value(compute(&req, &emp_component_fixture()).unwrap()).unwrap();
    let report = &out["empReports"]["comparisons"]["testRetest"];
    assert_eq!(report["method"], "variance");
    assert_eq!(report["denominatorDf"], 2.0);
    // F(.975;2,2)=39. Each operator variance / pooled variance has bounds .05,1.95.
    let group = &report["groups"][0];
    assert!((group["lower"].as_f64().expect("variance ANOM limit") - 0.05).abs() < 1e-9);
    assert!((group["upper"].as_f64().unwrap() - 1.95).abs() < 1e-9);
}

fn emp_comparison_fixture(operators: usize, parts: usize, replicates: usize) -> Vec<MsaRow> {
    let mut rows = vec![];
    for a in 0..operators {
        for b in 0..parts {
            for r in 0..replicates {
                rows.push(row(100.0 + 10.0 * b as f64 + (a * b) as f64 / 10.0
                    + (r as f64 - (replicates - 1) as f64 / 2.0) * (a + 1) as f64,
                    &format!("p{b}"), &format!("a{a}"), rows.len() + 1));
            }
        }
    }
    rows
}

#[test]
fn msa_emp_anom_published_replicated_range_reference_and_eligibility() {
    let req = emp_request();
    let rows = emp_comparison_fixture(2, 4, 4);
    let out = serde_json::to_value(compute(&req, &rows).unwrap()).unwrap();
    let report = &out["empReports"]["comparisons"]["testRetest"];
    let center = report["center"].as_f64().expect("range comparison center");
    let group = &report["groups"][0];
    assert!((group["lower"].as_f64().unwrap() / center - 0.703).abs() < 0.006);
    assert!((group["upper"].as_f64().unwrap() / center - 1.297).abs() < 0.006);
    assert_eq!(report["method"], "range");
    assert_eq!(report["criticalMethod"], "jointHalton");
    assert_eq!(report["groups"][0]["decision"], "below");
    assert_eq!(report["groups"][1]["decision"], "above");
    let out = serde_json::to_value(compute(&req, &rows[..rows.len()-1]).unwrap()).unwrap();
    assert_eq!(out["empReports"]["comparisons"]["bias"]["unavailableReason"], "balancedCrossedRequired");
    // Preserve the existing core rejection of incomplete crossings.
    assert!(compute(&req, &rows[..rows.len()-4]).is_err());
    let zero = emp_comparison_fixture(2, 4, 4).into_iter().map(|mut row| {
        row.y = row.part.trim_start_matches('p').parse::<f64>().unwrap(); row
    }).collect::<Vec<_>>();
    let out = serde_json::to_value(compute(&req, &zero).unwrap()).unwrap();
    assert_eq!(out["empReports"]["comparisons"]["testRetest"]["unavailableReason"], "zeroDispersion");
    let mut limited = emp_options(&req, false);
    limited.definition.settings.emp_reports.as_mut().unwrap().alpha = 0.9;
    let out = serde_json::to_value(compute(&limited, &rows).unwrap()).unwrap();
    assert_eq!(out["empReports"]["comparisons"]["testRetest"]["unavailableReason"], "calibrationScope");
    assert!(out["empReports"]["comparisons"]["bias"]["unavailableReason"].is_null(),
        "Exact two-group mean comparisons do not require a simulated tail");
}

#[test]
fn msa_emp_grr_conventions() {
    let mut req = emp_request();
    req.definition.settings.chart_dispersion_type = MsaChartDispersionType::StandardDeviation;
    let rows = emp_component_fixture();
    let out = compute(&req, &rows).unwrap();
    let json = serde_json::to_value(&out).unwrap();
    let reports = json
        .get("empReports")
        .expect("EMP must provide dedicated variance-based reports");
    let variance = |report: &str, source: &str| {
        reports[report]["components"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["source"] == source)
            .unwrap()["variance"]
            .as_f64()
            .unwrap()
    };
    near(variance("empGaugeRr", "repeatability"), 1.0, 1e-10);
    near(variance("empGaugeRr", "reproducibility"), 1.0, 1e-10);
    near(variance("empGaugeRr", "gaugeRR"), 2.0, 1e-10);
    near(variance("aiagGaugeRr", "reproducibility"), 3.0, 1e-10);
    near(variance("aiagGaugeRr", "gaugeRR"), 4.0, 1e-10);
    near(variance("aiagGaugeRr", "totalVariation"), 13.0, 1e-10);
    let ratios = reports["aiagGaugeRr"]["discriminationRatios"].as_array().unwrap();
    assert!(ratios.iter().any(|ratio|
        (ratio["value"].as_f64().unwrap() - 5.5_f64.sqrt()).abs() < 1e-10
    ), "Part discrimination must use sqrt(2*9/(13-9)+1)");
    let included = compute(&emp_options(&req, true), &rows).unwrap();
    let included = serde_json::to_value(included).unwrap();
    assert_eq!(
        included["empReports"]["empGaugeRr"]["components"],
        included["empReports"]["aiagGaugeRr"]["components"]
    );
    assert_eq!(
        serde_json::to_value(&out.components).unwrap(),
        included["components"]
    );
}

#[test]
fn msa_emp_grr_preserves_small_atomic_bias_with_large_interaction() {
    let mut req = emp_request();
    req.definition.settings.chart_dispersion_type = MsaChartDispersionType::StandardDeviation;
    let mut rows = Vec::new();
    for (operator, op) in [("a", -1.0), ("b", 1.0)] {
        for (part, pv) in [("p", -1.0), ("q", 1.0)] {
            for error in [-0.5, 0.5] {
                let y = 50_000_000.000000015 * op + 50_000_000.000000015 * pv
                    + 50_000_000.0 * op * pv + error;
                rows.push(row(y, part, operator, rows.len() + 1));
            }
        }
    }
    let out = compute(&req, &rows).unwrap();
    let operator = out.components.iter().find(|c| c.source == "operator").unwrap().variance;
    near(operator, 3.0, 1e-12);
    let reports = serde_json::to_value(&out).unwrap();
    let components = reports["empReports"]["empGaugeRr"]["components"].as_array().unwrap();
    let variance = |name| components.iter().find(|c| c["source"] == name).unwrap()["variance"].as_f64().unwrap();
    near(variance("reproducibility"), 3.0, 1e-12);
    near(variance("gaugeRR"), 3.5, 1e-12);
}

#[test]
fn msa_emp_effective_resolution() {
    let mut req = emp_options(&emp_request(), false);
    req.definition.roles.operator = None;
    req.definition.settings.chart_dispersion_type = MsaChartDispersionType::StandardDeviation;
    let delta = 2.0 / 0.6744897501960817 / 2.0_f64.sqrt();
    let rows = vec![
        row(100.0 - delta, "p", "", 1),
        row(100.0 + delta, "p", "", 2),
        row(140.0 - delta, "q", "", 3),
        row(140.0 + delta, "q", "", 4),
    ];
    let result = serde_json::to_value(compute(&req, &rows).unwrap()).unwrap();
    let resolution = &result["empReports"]["effectiveResolution"];
    for (name, value) in [
        ("lowerBoundIncrement", 0.2),
        ("smallestEffectiveIncrement", 0.44),
        ("largestEffectiveIncrement", 4.4),
        ("currentIncrement", 0.1),
    ] {
        near(resolution[name].as_f64().unwrap(), value, 1e-12);
    }
    assert_eq!(resolution["incrementSource"], "explicit");
}

#[test]
fn msa_emp_report_settings_reject_invalid_values_and_preserve_legacy() {
    let legacy = emp_request();
    let original = serde_json::to_value(&legacy).unwrap();
    assert!(original["definition"]["settings"].get("empReports").is_none());
    let request = emp_options(&legacy, false);
    validate_definition(&request.definition).unwrap();
    for (key, bad) in [
        ("schemaVersion", serde_json::json!(2)),
        ("alpha", serde_json::json!(0.0)),
        ("alpha", serde_json::json!(1.0)),
        ("measurementIncrement", serde_json::json!(0.0)),
        ("measurementIncrement", serde_json::json!(-1.0)),
        ("unexpected", serde_json::json!(true)),
    ] {
        let mut encoded = serde_json::to_value(&request).unwrap();
        encoded["definition"]["settings"]["empReports"][key] = bad;
        let invalid = serde_json::from_value::<MsaRequest>(encoded);
        assert!(
            invalid.is_err()
                || validate_definition(&invalid.unwrap().definition).is_err(),
            "Invalid EMP setting was accepted: {key}"
        );
    }
    let encoded = serde_json::to_value(&request.definition).unwrap();
    let decoded: MsaDefinition = serde_json::from_value(encoded).unwrap();
    assert_eq!(decoded, request.definition);
    let mut grr = request;
    grr.definition.settings.method = Some(MsaMethod::Grr);
    grr.definition.settings.estimator = MsaEstimator::Reml;
    assert!(validate_definition(&grr.definition).is_err());
}

#[test]
fn msa_emp_public_gasket_range_results_and_separate_variance_report() {
    // Public Wheeler example; the JMP Gasket EMP example reports the same
    // test-retest error and ICCs (rounded to four decimal places).
    let data = [
        [[67., 62.], [110., 113.], [87., 83.], [89., 96.], [56., 47.]],
        [[55., 57.], [106., 99.], [82., 79.], [84., 78.], [43., 42.]],
        [[52., 55.], [106., 103.], [80., 81.], [80., 82.], [46., 54.]],
    ];
    let mut rows = vec![];
    for (a, parts) in data.iter().enumerate() {
        for (b, trials) in parts.iter().enumerate() {
            for y in trials {
                rows.push(row(*y, &b.to_string(), &a.to_string(), rows.len() + 1));
            }
        }
    }
    let mut req = emp_request();
    let result = compute(&req, &rows).unwrap();
    let emp = result.emp.as_ref().unwrap();
    assert_eq!(emp.basis, "ranges");
    near(emp.test_retest_error, 3.7812, 0.00005);
    near(emp.probable_error, 2.5504, 0.00005);
    near(emp.intraclass_no_bias.unwrap(), 0.9745, 0.00005);
    near(emp.intraclass_with_bias.unwrap(), 0.9437, 0.00005);
    near(emp.bias_impact.unwrap(), 0.0308, 0.00005);
    // The approximation depends on the precision of the published d2/d3 table.
    near(emp.degrees_of_freedom.unwrap(), 13.39, 0.03);
    assert_eq!(emp.current_class, Some(1));
    assert_eq!(emp.potential_class, Some(1));
    assert!(emp.intraclass_with_interaction.is_none());
    req.definition.settings.chart_dispersion_type = MsaChartDispersionType::StandardDeviation;
    let sd = compute(&req, &rows).unwrap();
    assert_eq!(sd.emp.as_ref().unwrap().basis, "varianceComponents");
    assert!(sd
        .emp
        .as_ref()
        .unwrap()
        .intraclass_with_interaction
        .is_some());
    assert_eq!(
        serde_json::to_value(&result.components).unwrap(),
        serde_json::to_value(&sd.components).unwrap()
    );
    let encoded = serde_json::to_value(&req.definition).unwrap();
    let decoded: MsaDefinition = serde_json::from_value(encoded).unwrap();
    validate_definition(&decoded).unwrap();
    assert_eq!(decoded, req.definition);
}

#[test]
fn msa_emp_one_factor_boundaries_and_unbalanced_range_routing() {
    let mut req = emp_request();
    req.definition.roles.operator = None;
    let rows = vec![
        row(1., "p", "", 1),
        row(3., "p", "", 2),
        row(9., "q", "", 3),
        row(11., "q", "", 4),
    ];
    let out = compute(&req, &rows).unwrap();
    assert_eq!(out.emp_reports.as_ref().unwrap().comparisons.bias.unavailable_reason.as_deref(), Some("operatorRequired"));
    assert!(out
        .charts
        .gauge
        .as_ref()
        .unwrap()
        .mean_limits
        .is_some());
    let emp = out.emp.unwrap();
    near(emp.test_retest_error, std::f64::consts::PI.sqrt(), 1e-12);
    near(emp.bias_impact.unwrap(), 0., 1e-12);
    let mut unbalanced = rows.clone();
    unbalanced.push(row(10., "q", "", 5));
    let out = compute(&req, &unbalanced).unwrap();
    assert_eq!(out.estimator, "boundedREML");
    assert_eq!(out.emp.as_ref().unwrap().basis, "varianceComponents");
    assert!(out.emp.unwrap().degrees_of_freedom.is_none());
    let perfect = vec![
        row(1., "p", "", 1),
        row(1., "p", "", 2),
        row(9., "q", "", 3),
        row(9., "q", "", 4),
    ];
    let emp = compute(&req, &perfect).unwrap().emp.unwrap();
    near(emp.probable_error, 0., 1e-12);
    near(emp.intraclass_no_bias.unwrap(), 1., 1e-12);
    req.definition.settings.model = MsaModel::NestedThenCrossed;
    assert!(validate_definition(&req.definition).is_err());
}

#[test]
fn msa_jmp_method_validation_and_grr_chart_dispersion_independence() {
    let mut req = emp_request();
    req.definition.settings.method = Some(MsaMethod::Grr);
    assert!(validate_definition(&req.definition).is_err());
    req.definition.settings.estimator = MsaEstimator::Reml;
    let r = compute(&req, &crossed()).unwrap();
    req.definition.settings.chart_dispersion_type = MsaChartDispersionType::StandardDeviation;
    let s = compute(&req, &crossed()).unwrap();
    assert_eq!(
        serde_json::to_value(r.components).unwrap(),
        serde_json::to_value(s.components).unwrap()
    );
    assert!(s.emp.is_none());
    req.definition.settings.calculation_mode = Some(MsaCalculationMode::DispersionMethodV1);
    assert!(validate_definition(&req.definition).is_err());
}

fn range_rows(operator_shift: f64, part_shift: f64, noise: f64) -> Vec<MsaRow> {
    let mut rows = vec![];
    for (a, op) in ["a", "b"].iter().enumerate() {
        for (b, part) in ["p", "q"].iter().enumerate() {
            for error in [-noise, noise] {
                rows.push(row(
                    10.0 + a as f64 * operator_shift + b as f64 * part_shift + error,
                    part,
                    op,
                    rows.len() + 1,
                ));
            }
        }
    }
    rows
}

#[test]
fn msa_average_range_independent_known_answer_and_finite_operator_correction() {
    let req = range_request();
    let out = compute(&req, &range_rows(4.0, 10.0, 1.0)).unwrap();
    // For N=2, E(R)=2/sqrt(pi), Var(R)=2-4/pi. Four independent
    // ranges of 2 give EV²=4/(1/2+3/pi); operator R=4, part R=10.
    let ev2 = 4.0 / (0.5 + 3.0 / std::f64::consts::PI);
    let av2 = 8.0 - ev2 / 4.0;
    let rr = ev2 + av2;
    let total = rr + 50.0;
    for (name, expected) in [
        ("repeatability", ev2),
        ("reproducibility", av2),
        ("partVariation", 50.0),
        ("gaugeRR", rr),
        ("totalVariation", total),
    ] {
        let actual = out.components.iter().find(|c| c.source == name).unwrap();
        near(actual.variance, expected, 1e-12);
        near(
            actual.contribution_percent.unwrap(),
            100.0 * expected / total,
            1e-12,
        );
        near(
            actual.study_percent.unwrap(),
            100.0 * (expected / total).sqrt(),
            1e-12,
        );
    }
    near(
        value(&out, "gaugeRRPercent"),
        100.0 * (rr / total).sqrt(),
        1e-12,
    );
    near(
        value(&out, "distinctCategories"),
        (1.41 * (50.0 / rr).sqrt()).floor(),
        1e-12,
    );
    assert_eq!(out.estimator, "averageRange");
    assert_eq!(
        out.calculation_mode,
        req.definition.settings.calculation_mode
    );
    assert_eq!(out.model, Some(MsaModel::Crossed));
    assert_eq!(out.iterations, 0);
    assert!(out.convergence_score.is_none());
    assert!(out
        .points
        .iter()
        .all(|p| p.fitted.is_none() && p.group != "residuals"));
}

#[test]
fn msa_average_range_boundaries_and_small_three_level_constants() {
    let req = range_request();
    for (shift, noise, expected_repeatability) in
        [(0.0, 1.0, true), (4.0, 0.0, false), (0.0, 0.0, false)]
    {
        let out = compute(&req, &range_rows(shift, 0.0, noise)).unwrap();
        let repeat = out
            .components
            .iter()
            .find(|c| c.source == "repeatability")
            .unwrap();
        assert_eq!(repeat.variance > 0.0, expected_repeatability);
        let av = out
            .components
            .iter()
            .find(|c| c.source == "reproducibility")
            .unwrap();
        if shift == 0.0 {
            assert_eq!(av.variance, 0.0);
            assert!(av.boundary);
        }
        if shift == 0.0 && noise == 0.0 {
            assert!(out
                .components
                .iter()
                .all(|c| c.variance == 0.0 && c.contribution_percent.is_none()));
            assert!(out
                .metrics
                .iter()
                .find(|m| m.code == "gaugeRRPercent")
                .unwrap()
                .value
                .is_none());
        }
        if noise == 0.0 && shift == 0.0 {
            assert!(out
                .metrics
                .iter()
                .find(|m| m.code == "distinctCategories")
                .unwrap()
                .value
                .is_none());
        }
    }
    // Exact E(R_3²)=2+3sqrt(3)/pi checks the independently tabulated
    // three-level moments through an actual study, not a copied constant.
    let mut rows = vec![];
    for a in 0..3 {
        for b in 0..3 {
            for noise in [-1.0, 0.0, 1.0] {
                rows.push(row(
                    10.0 * b as f64 + 4.0 * a as f64 + noise,
                    &format!("p{b}"),
                    &format!("o{a}"),
                    rows.len() + 1,
                ));
            }
        }
    }
    let out = compute(&req, &rows).unwrap();
    let pv = out
        .components
        .iter()
        .find(|c| c.source == "partVariation")
        .unwrap();
    near(
        pv.variance,
        400.0 / (2.0 + 3.0 * 3.0_f64.sqrt() / std::f64::consts::PI),
        1e-10,
    );
}

#[test]
fn msa_average_range_rejects_invalid_designs_and_never_falls_back() {
    let req = range_request();
    let rows = range_rows(4.0, 10.0, 1.0);
    let mut unbalanced = rows.clone();
    unbalanced.pop();
    let mut incomplete = rows.clone();
    incomplete.retain(|r| !(r.operator == "a" && r.part == "p"));
    let mut missing = rows.clone();
    missing[0].part.clear();
    for data in [unbalanced, incomplete, missing] {
        assert!(compute(&req, &data)
            .unwrap_err()
            .to_string()
            .contains("rangeRequiresBalancedCrossed"));
    }
    for (study, model) in [
        (MsaStudy::Advanced, MsaModel::Main),
        (MsaStudy::Advanced, MsaModel::Nested),
        (MsaStudy::Destructive, MsaModel::Nested),
        (MsaStudy::Expanded, MsaModel::Crossed),
    ] {
        let mut bad = req.clone();
        bad.definition.study = study;
        bad.definition.settings.model = model;
        assert!(compute(&bad, &rows)
            .unwrap_err()
            .to_string()
            .contains("rangeRequiresBalancedCrossed"));
    }
    let large = (0..21)
        .flat_map(|i| {
            range_rows(4.0, 10.0, 1.0).into_iter().map(move |mut r| {
                r.part = format!("p{i}-{}", r.part);
                r
            })
        })
        .collect::<Vec<_>>();
    assert!(compute(&req, &large)
        .unwrap_err()
        .to_string()
        .contains("rangeConstantsUnsupported"));
    let mut no_identity = req.clone();
    no_identity.definition.settings.calculation_mode = None;
    assert!(compute(&no_identity, &rows).is_err());
    let mut mismatch = req.clone();
    mismatch.definition.settings.chart_dispersion_type = MsaChartDispersionType::StandardDeviation;
    assert!(compute(&mismatch, &rows).is_err());
    mismatch.definition.settings.estimator = MsaEstimator::Reml;
    mismatch.definition.settings.chart_dispersion_type = MsaChartDispersionType::Range;
    assert!(compute(&mismatch, &rows).is_err());
}

#[test]
fn msa_average_range_rejects_missing_database_rows_under_both_policies() {
    let state = crate::state::AppState::new().unwrap();
    let mut req = range_request();
    {
        let db = state.db.lock().unwrap();
        db.create_empty_table(
            &req.dataset_id,
            "Synthetic range study",
            &["y".into(), "part".into(), "op".into()],
            &["DOUBLE".into(), "VARCHAR".into(), "VARCHAR".into()],
        )
        .unwrap();
        let table =
            DuckDbEngine::quote_identifier(&DuckDbEngine::internal_table_name(&req.dataset_id));
        let sql = format!("INSERT INTO {table} (_row_id,y,part,op) VALUES ($1,$2,$3,$4)");
        for (i, r) in range_rows(4.0, 10.0, 1.0).iter().enumerate() {
            db.conn()
                .execute(
                    &sql,
                    duckdb::params![i as i64 + 1, r.y, &r.part, &r.operator],
                )
                .unwrap();
        }
        db.conn()
            .execute(&sql, duckdb::params![9_i64, Option::<f64>::None, "p", "a"])
            .unwrap();
    }
    let service = MsaService::new(&state);
    for policy in ["exclude", "error"] {
        req.definition.settings.missing_policy = policy.into();
        assert!(service
            .run(req.clone())
            .unwrap_err()
            .to_string()
            .contains("rangeRequiresBalancedCrossed"));
    }
    req.definition.settings.calculation_mode = None;
    req.definition.settings.estimator = MsaEstimator::Reml;
    req.definition.settings.missing_policy = "exclude".into();
    let legacy = service.run(req).unwrap();
    assert_eq!(legacy.estimator, "boundedREML");
    assert_eq!(legacy.exclusions.len(), 1);
    assert!(legacy.calculation_mode.is_none());
}

#[test]
fn msa_dispersion_range_sample_sd_singletons_and_legacy_settings() {
    let mut req = request(MsaStudy::Crossed, MsaModel::Crossed);
    let rows = vec![
        row(5.0, "part/1", "op", 1),
        row(1.0, "part/1", "op", 2),
        row(3.0, "part/1", "op", 3),
        row(8.0, "singleton", "op", 4),
        row(9.0, "constant", "op", 5),
        row(9.0, "constant", "op", 6),
    ];
    let range = dispersion(&req.definition, &rows).unwrap();
    assert_eq!(range.subgroups.len(), 3);
    let group = range.subgroups.iter().find(|g| g.part == "part/1").unwrap();
    assert_eq!(group.count, 3);
    near(group.value.unwrap(), 4.0, 1e-12);
    near(range.average.unwrap(), 2.0, 1e-12);
    let singleton = range
        .subgroups
        .iter()
        .find(|g| g.part == "singleton")
        .unwrap();
    assert!(singleton.value.is_none());
    assert_eq!(
        singleton.unavailable_reason.as_deref(),
        Some("singletonSubgroup")
    );
    req.definition.settings.chart_dispersion_type = MsaChartDispersionType::StandardDeviation;
    let sd = dispersion(&req.definition, &rows).unwrap();
    near(
        sd.subgroups
            .iter()
            .find(|g| g.part == "part/1")
            .unwrap()
            .value
            .unwrap(),
        2.0,
        1e-12,
    );
    near(sd.average.unwrap(), 1.0, 1e-12);
    let mut legacy = serde_json::to_value(&req.definition).unwrap();
    legacy["settings"]
        .as_object_mut()
        .unwrap()
        .remove("chartDispersionType");
    let restored: MsaDefinition = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(
        restored.settings.chart_dispersion_type,
        MsaChartDispersionType::Range
    );
    legacy["settings"]["chartDispersionType"] = serde_json::json!("variance");
    assert!(serde_json::from_value::<MsaDefinition>(legacy).is_err());
    assert!(dispersion(
        &req.definition,
        &[row(-f64::MAX, "p", "a", 1), row(f64::MAX, "p", "a", 2),]
    )
    .is_err());
}

#[test]
fn msa_dispersion_preserves_gauge_estimator_and_expanded_subgroups() {
    let mut req = request(MsaStudy::Crossed, MsaModel::Crossed);
    for estimator in [MsaEstimator::Ems, MsaEstimator::Reml] {
        req.definition.settings.estimator = estimator;
        req.definition.settings.chart_dispersion_type = MsaChartDispersionType::Range;
        let range = compute(&req, &crossed()).unwrap();
        req.definition.settings.chart_dispersion_type = MsaChartDispersionType::StandardDeviation;
        let sd = compute(&req, &crossed()).unwrap();
        assert_eq!(range.estimator, sd.estimator);
        assert_eq!(
            serde_json::to_value(&range.components).unwrap(),
            serde_json::to_value(&sd.components).unwrap()
        );
        assert_eq!(
            serde_json::to_value(&range.metrics).unwrap(),
            serde_json::to_value(&sd.metrics).unwrap()
        );
        assert_eq!(range.iterations, sd.iterations);
        for (r, s) in range
            .dispersion
            .unwrap()
            .subgroups
            .iter()
            .zip(sd.dispersion.unwrap().subgroups.iter())
        {
            near(r.value.unwrap(), 1.0, 1e-12);
            near(s.value.unwrap(), 0.5_f64.sqrt(), 1e-12);
        }
    }
    req.definition.study = MsaStudy::Expanded;
    let mut rows = vec![
        row(1.0, "p", "a", 1),
        row(3.0, "p", "a", 2),
        row(100.0, "p", "a", 3),
        row(104.0, "p", "a", 4),
    ];
    for (i, row) in rows.iter_mut().enumerate() {
        row.third = if i < 2 { "x" } else { "y" }.into();
    }
    for model in [
        MsaModel::Main,
        MsaModel::Crossed,
        MsaModel::TwoFactorInteractions,
        MsaModel::Nested,
        MsaModel::CrossedThenNested,
        MsaModel::NestedThenCrossed,
    ] {
        req.definition.settings.model = model;
        let out = dispersion(&req.definition, &rows).unwrap();
        assert_eq!(out.subgroups.len(), 2);
        assert!(out
            .subgroups
            .iter()
            .all(|g| g.count == 2 && g.third.is_some()));
        near(out.subgroups[0].value.unwrap(), 2.0_f64.sqrt(), 1e-12);
        near(out.subgroups[1].value.unwrap(), 8.0_f64.sqrt(), 1e-12);
    }
}

#[test]
fn msa_service_validates_generation_types_column_identity_and_missingness() {
    let state = crate::state::AppState::new().unwrap();
    let mut req = request(MsaStudy::TypeI, MsaModel::Main);
    {
        let db = state.db.lock().unwrap();
        db.create_empty_table(
            &req.dataset_id,
            "MSA service fixture",
            &["y".into(), "label".into(), "ord".into()],
            &["DOUBLE".into(), "VARCHAR".into(), "DOUBLE".into()],
        )
        .unwrap();
        let table = crate::engine::duckdb_engine::DuckDbEngine::quote_identifier(
            &crate::engine::duckdb_engine::DuckDbEngine::internal_table_name(&req.dataset_id),
        );
        let sql = format!("INSERT INTO {table} (_row_id,y,label) VALUES ($1,$2,'a')");
        for (i, y) in [Some(10.0), Some(11.0), Some(12.0), None, Some(f64::NAN)]
            .into_iter()
            .enumerate()
        {
            db.conn()
                .execute(&sql, duckdb::params![i as i64 + 1, y])
                .unwrap();
        }
        db.conn()
            .execute(&format!("UPDATE {table} SET ord=_row_id"), [])
            .unwrap();
    }
    let service = MsaService::new(&state);
    let out = service.run(req.clone()).unwrap();
    assert_eq!(out.observations, 3);
    assert_eq!(out.exclusions.len(), 2);
    assert_eq!(out.exclusions[0].reason, "missing");
    assert_eq!(out.exclusions[1].reason, "nonFinite");
    near(value(&out, "cg"), 1.0, 1e-12);
    assert_eq!(
        out.charts
            .histogram
            .as_ref()
            .unwrap()
            .bins
            .iter()
            .map(|b| b.count)
            .sum::<usize>(),
        3
    );
    let mut stability_request = req.clone();
    stability_request.definition.study = MsaStudy::Stability;
    stability_request.definition.roles.order = Some(field("ord", true));
    let stability = service.run(stability_request).unwrap();
    let chart = stability.charts.stability.unwrap();
    assert_eq!(
        chart.limits_unavailable_reason.as_deref(),
        Some("excludedStability")
    );
    assert!(chart.moving_ranges.is_empty());
    assert!(stability.metrics.iter().all(|m| m.code == "mean"));
    req.definition.settings.missing_policy = "error".into();
    assert!(service
        .run(req.clone())
        .unwrap_err()
        .to_string()
        .contains("row 4"));
    req.definition.settings.missing_policy = "exclude".into();
    req.generation = 1;
    assert!(service
        .run(req.clone())
        .unwrap_err()
        .to_string()
        .contains("stale"));
    req.generation = 0;
    req.definition.roles.response.column_id = Some("wrong-column".into());
    assert!(service
        .run(req.clone())
        .unwrap_err()
        .to_string()
        .contains("identity"));
    req.definition.roles.response.column_id = None;
    req.definition.roles.response.name = "label".into();
    assert!(service
        .run(req)
        .unwrap_err()
        .to_string()
        .contains("numeric"));
}

#[test]
fn msa_expanded_balanced_crossed_models_match_orthogonal_mean_squares() {
    let mut rows = vec![];
    for a in [-1.0, 1.0] {
        for b in 0..3 {
            for c in [-1.0, 1.0] {
                for e in [-0.5, 0.5] {
                    let contrast = [1.0, -2.0, 1.0][b];
                    let y = 3.0 * a
                        + 4.0 * (b as f64 - 1.0)
                        + 2.0 * c
                        + a * contrast
                        + 1.5 * a * c
                        + (b as f64 - 1.0) * c
                        + 0.5 * a * contrast * c
                        + e;
                    let mut r = row(y, &format!("p{b}"), &a.to_string(), rows.len() + 1);
                    r.third = c.to_string();
                    rows.push(r);
                }
            }
        }
    }
    // Orthogonal ANOVA MS: A=216, B=128, C=96, AB=24, AC=54,
    // BC=8, ABC=6, E=.5. Omitted interactions pool into the residual.
    for (model, expected, residual) in [
        (
            MsaModel::Crossed,
            vec![
                ("operator", 12.0),
                ("part", 12.75),
                ("third", 10.0 / 3.0),
                ("operator*part", 4.5),
                ("operator*third", 8.0),
                ("part*third", 0.5),
                ("operator*part*third", 2.75),
            ],
            0.5,
        ),
        (
            MsaModel::TwoFactorInteractions,
            vec![
                ("operator", 325.0 / 28.0),
                ("part", 681.0 / 56.0),
                ("third", 247.0 / 84.0),
                ("operator*part", 159.0 / 28.0),
                ("operator*third", 123.0 / 14.0),
                ("part*third", 47.0 / 28.0),
            ],
            9.0 / 7.0,
        ),
        (
            MsaModel::Main,
            vec![
                ("operator", 992.0 / 57.0),
                ("part", 287.0 / 19.0),
                ("third", 422.0 / 57.0),
            ],
            136.0 / 19.0,
        ),
    ] {
        let mut req = request(MsaStudy::Expanded, model);
        req.definition.settings.calculation_mode = Some(MsaCalculationMode::DispersionMethodV1);
        req.definition.settings.chart_dispersion_type = MsaChartDispersionType::StandardDeviation;
        req.definition.roles.third = Some(field("third", false));
        let out = compute(&req, &rows).unwrap();
        if req.definition.settings.model == MsaModel::Nested {
            assert_eq!(out.nested.as_ref().unwrap().anova.unavailable_reason.as_deref(), Some("twoFactorRequired"));
        } else {
            assert!(out.nested.is_none());
        }
        for (source, v) in expected {
            near(
                out.components
                    .iter()
                    .find(|x| x.source == source)
                    .unwrap()
                    .variance,
                v,
                2e-3,
            );
        }
        near(
            out.components
                .iter()
                .find(|x| x.source == "repeatability")
                .unwrap()
                .variance,
            residual,
            2e-3,
        );
        assert!(out
            .points
            .iter()
            .filter(|p| p.group == "residuals")
            .all(|p| p.fitted == Some(0.0)));
        req.definition.settings.calculation_mode = Some(MsaCalculationMode::JmpMethodV1);
        req.definition.settings.method = Some(MsaMethod::Emp);
        req.definition.settings.estimator = MsaEstimator::Auto;
        let emp_out = compute(&req, &rows).unwrap();
        let emp = emp_out.emp.as_ref().unwrap();
        assert_eq!(emp.basis, "varianceComponents");
        near(emp.test_retest_error, residual.sqrt(), 2e-3);
        assert_eq!(emp.current_class, Some(3));
        assert!(emp.degrees_of_freedom.is_none());
    }
}

#[test]
fn msa_expanded_hierarchical_models_match_balanced_expected_mean_squares() {
    for (model, expected) in [
        (
            MsaModel::Nested,
            vec![
                ("operator", 146.0 / 3.0),
                ("part(operator)", 3.0),
                ("third(operator,part)", 1.75),
            ],
        ),
        (
            MsaModel::CrossedThenNested,
            vec![
                ("operator", 16.0),
                ("part", 13.0),
                ("operator*part", 5.0),
                ("third(operator,part)", 1.75),
            ],
        ),
        (
            MsaModel::NestedThenCrossed,
            vec![
                ("operator", 44.25),
                ("part(operator)", 3.75),
                ("third", 3.5),
                ("operator*third", 53.0 / 6.0),
                ("third*part(operator)", 0.25),
            ],
        ),
    ] {
        let mut rows = vec![];
        for a in [-1.0, 1.0] {
            for b in 0..3 {
                for c in [-1.0, 1.0] {
                    for e in [-0.5, 0.5] {
                        let y = match model {
                            MsaModel::Nested => 5.0 * a + 2.0 * (b as f64 - 1.0) + c + e,
                            MsaModel::CrossedThenNested => {
                                3.0 * a + 4.0 * (b as f64 - 1.0) + a * [1.0, -2.0, 1.0][b] + c + e
                            }
                            _ => {
                                5.0 * a
                                    + 2.0 * (b as f64 - 1.0)
                                    + 2.0 * c
                                    + 1.5 * a * c
                                    + 0.5 * (b as f64 - 1.0) * c
                                    + e
                            }
                        };
                        let p = if model == MsaModel::CrossedThenNested {
                            format!("p{b}")
                        } else {
                            format!("{a}:p{b}")
                        };
                        let mut r = row(y, &p, &a.to_string(), rows.len() + 1);
                        r.third = if model == MsaModel::NestedThenCrossed {
                            c.to_string()
                        } else {
                            format!("{a}:{b}:{c}")
                        };
                        rows.push(r);
                    }
                }
            }
        }
        let mut req = request(MsaStudy::Expanded, model);
        req.definition.settings.calculation_mode = Some(MsaCalculationMode::DispersionMethodV1);
        req.definition.settings.chart_dispersion_type = MsaChartDispersionType::StandardDeviation;
        req.definition.roles.third = Some(field("third", false));
        let out = compute(&req, &rows).unwrap();
        for (source, v) in expected {
            near(
                out.components
                    .iter()
                    .find(|x| x.source == source)
                    .unwrap()
                    .variance,
                v,
                2e-3,
            );
        }
        near(
            out.components
                .iter()
                .find(|x| x.source == "repeatability")
                .unwrap()
                .variance,
            0.5,
            2e-3,
        );
        req.definition.settings.method = Some(MsaMethod::Emp);
        req.definition.settings.estimator = MsaEstimator::Auto;
        req.definition.settings.calculation_mode = Some(MsaCalculationMode::JmpMethodV1);
        req.definition.settings.chart_dispersion_type = MsaChartDispersionType::Range;
        let emp = compute(&req, &rows).unwrap();
        assert_eq!(emp.emp.as_ref().unwrap().basis, "varianceComponents");
        assert_eq!(
            serde_json::to_value(&emp.components).unwrap(),
            serde_json::to_value(&out.components).unwrap()
        );
    }
}
fn row(y: f64, part: &str, op: &str, id: usize) -> MsaRow {
    MsaRow {
        id: id.to_string(),
        response: y.to_string(),
        y,
        part: part.into(),
        operator: op.into(),
        third: String::new(),
        reference: None,
        standard: None,
        order: id as f64,
    }
}
fn value(out: &MsaResponse, code: &str) -> f64 {
    out.metrics
        .iter()
        .find(|m| m.code == code)
        .unwrap()
        .value
        .unwrap()
}
fn near(actual: f64, expected: f64, tol: f64) {
    assert!((actual - expected).abs() < tol, "{actual} != {expected}");
}
fn crossed() -> Vec<MsaRow> {
    let mut rows = vec![];
    for op in 0..2 {
        for p in 0..3 {
            for rep in 0..2 {
                let sign = if op == 0 { -1.0 } else { 1.0 };
                let y = sign * 3.0
                    + (p as f64 - 1.0) * 4.0
                    + sign * [1.0, -2.0, 1.0][p]
                    + if rep == 0 { -0.5 } else { 0.5 };
                rows.push(row(y, &format!("p{p}"), &format!("o{op}"), rows.len() + 1));
            }
        }
    }
    rows
}
#[test]
fn msa_type_i_assessment_boundaries_and_missing_tolerance() {
    let rows = [row(9.0, "", "", 1), row(10.0, "", "", 2), row(11.0, "", "", 3)];
    for (index, expected) in [(1.33, "pass"), (1.32, "conditional"), (1.0, "conditional"), (0.99, "fail")] {
        let mut req = request(MsaStudy::TypeI, MsaModel::Main);
        req.definition.settings.tolerance = Some(index * 30.0);
        let out = compute(&req, &rows).unwrap();
        let json = serde_json::to_value(&out).unwrap();
        assert_eq!(json["typeI"]["status"], expected);
        assert_eq!(json["typeI"]["criteria"]["passMinimum"], 1.33);
        near(value(&out, "endpointChange"), 2.0, 1e-12);
        let hysteresis = out.metrics.iter().find(|m| m.code == "hysteresis").unwrap();
        assert_eq!(hysteresis.value, None);
        assert_eq!(hysteresis.unavailable_reason.as_deref(), Some("directionalDataRequired"));
    }
    let mut req = request(MsaStudy::TypeI, MsaModel::Main);
    req.definition.settings.tolerance = None;
    let json = serde_json::to_value(compute(&req, &rows).unwrap()).unwrap();
    assert_eq!(json["typeI"]["status"], "notAssessed");
    assert_eq!(json["typeI"]["reason"], "toleranceRequired");
    let constant = [row(10.0, "", "", 1), row(10.0, "", "", 2), row(10.0, "", "", 3)];
    req.definition.settings.tolerance = Some(30.0);
    let json = serde_json::to_value(compute(&req, &constant).unwrap()).unwrap();
    assert_eq!(json["typeI"]["reason"], "zeroVariation");
    assert_eq!(json["typeI"]["status"], "notAssessed");
    assert_eq!(json["typeI"]["distributionReason"], "zeroVariation");
}

#[test]
fn msa_type_i_custom_criteria_validate_and_roundtrip() {
    let req = request(MsaStudy::TypeI, MsaModel::Main);
    let mut json = serde_json::to_value(&req.definition).unwrap();
    json["settings"]["typeICriteria"] = serde_json::json!({"conditionalMinimum":0.8,"passMinimum":1.0});
    let definition: MsaDefinition = serde_json::from_value(json.clone()).unwrap();
    assert!(validate_definition(&definition).is_ok());
    assert_eq!(serde_json::to_value(definition).unwrap()["settings"]["typeICriteria"]["passMinimum"], 1.0);
    for (conditional, pass) in [(0.0,1.0), (1.5,1.0), (-1.0,1.0)] {
        json["settings"]["typeICriteria"] = serde_json::json!({"conditionalMinimum":conditional,"passMinimum":pass});
        let definition: MsaDefinition = serde_json::from_value(json.clone()).unwrap();
        assert!(validate_definition(&definition).is_err());
    }
}

#[test]
fn msa_type_i_trend_is_not_endpoint_change_and_qq_uses_blom_positions() {
    let req = request(MsaStudy::TypeI, MsaModel::Main);
    let rows = [0.0, 0.0, 10.0, 10.0, 0.0].iter().enumerate()
        .map(|(i,y)| row(*y, "", "", i+1)).collect::<Vec<_>>();
    let out = compute(&req, &rows).unwrap();
    near(value(&out, "endpointChange"), 0.0, 1e-12);
    let json = serde_json::to_value(out).unwrap();
    near(json["typeI"]["trendSlope"].as_f64().unwrap(), 1.0, 1e-12);
    let margin = 3.182446305284263 * (11.0f64 / 3.0).sqrt();
    near(json["typeI"]["trendLower"].as_f64().unwrap(), 1.0-margin, 1e-9);
    near(json["typeI"]["trendUpper"].as_f64().unwrap(), 1.0+margin, 1e-9);
    let qq = json["typeI"]["qq"].as_array().unwrap();
    assert_eq!(qq.len(), 5);
    near(qq[0]["quantile"].as_f64().unwrap(), -1.1797611176118612, 1e-9);
    assert_eq!(qq[0]["value"], 0.0);
    assert_eq!(qq[4]["value"], 10.0);
    let linear = [row(8.0, "", "", 1), row(10.0, "", "", 2), row(12.0, "", "", 3)];
    let json = serde_json::to_value(compute(&req, &linear).unwrap()).unwrap();
    near(json["typeI"]["trendSlope"].as_f64().unwrap(), 2.0, 1e-12);
    assert_eq!(json["typeI"]["trendReason"], "zeroResidualVariation");
    assert!(json["typeI"]["trendLower"].is_null());
}

#[test]
fn msa_type_i_diagnostics_are_invariant_to_large_origin() {
    let mut req = request(MsaStudy::TypeI,MsaModel::Main);
    for origin in [0.0,1e16] {
        req.definition.settings.reference_value = Some(origin);
        let rows = [0.0,2.0,4.0,6.0].iter().enumerate()
            .map(|(i,y)|row(origin+y,"","",i+1)).collect::<Vec<_>>();
        let report = compute(&req,&rows).unwrap().type_i.unwrap();
        near(report.skewness.unwrap(),0.0,1e-12);
        near(report.excess_kurtosis.unwrap(),-1.36,1e-12);
        near(report.trend_slope.unwrap(),2.0,1e-12);
        assert_eq!(report.trend_reason.as_deref(),Some("zeroResidualVariation"));
        assert_eq!(report.trend_lower,None);
        assert!(report.recommendations.iter().any(|v|v == "reviewSequence"));
    }
}

#[test]
fn msa_type_i_edge_cases_and_selected_criteria() {
    let mut req = request(MsaStudy::TypeI, MsaModel::Main);
    let rows = [row(9.0, "", "", 1), row(10.0, "", "", 2), row(11.0, "", "", 3)];
    req.definition.settings.type_i_criteria = Some(MsaTypeICriteria { conditional_minimum:0.8,pass_minimum:1.0 });
    let report = compute(&req,&rows).unwrap().type_i.unwrap();
    assert_eq!(report.status, "pass");
    req.definition.settings.reference_value = Some(20.0);
    let report = compute(&req,&rows).unwrap().type_i.unwrap();
    assert!(report.cgk.unwrap() < 0.0);
    assert_eq!(report.status, "fail");
    assert!(report.recommendations.iter().any(|v| v == "reviewBias"));
    assert!(compute(&req,&rows[..2]).is_err(), "Existing minimum of three retained rows is preserved");
    for (conditional,pass) in [(f64::NAN,1.33),(1.0,f64::INFINITY)] {
        req.definition.settings.type_i_criteria = Some(MsaTypeICriteria { conditional_minimum:conditional,pass_minimum:pass });
        assert!(validate_definition(&req.definition).is_err());
    }
    req.definition.settings.type_i_criteria = None;
    req.definition.settings.reference_value = Some(0.0);
    let huge = [-1e150,0.0,1e150].iter().enumerate().map(|(i,y)|row(*y,"","",i+1)).collect::<Vec<_>>();
    let report = compute(&req,&huge).unwrap().type_i.unwrap();
    assert!(report.trend_slope.unwrap().is_finite());
    near(report.skewness.unwrap(),0.0,1e-12);
    near(report.excess_kurtosis.unwrap(),-1.5,1e-12);
    req.definition.settings.sigma_multiplier = 1e-300;
    let tiny = [-1e-100,0.0,1e-100].iter().enumerate().map(|(i,y)|row(*y,"","",i+1)).collect::<Vec<_>>();
    let report = compute(&req,&tiny).unwrap().type_i.unwrap();
    assert_eq!(report.status,"notAssessed");
    assert_eq!(report.reason.as_deref(),Some("numericalUnavailable"));
}

#[test]
fn msa_type_i_public_formula_known_answer_and_zero_variation() {
    let req = request(MsaStudy::TypeI, MsaModel::Main);
    let rows = [
        row(10.0, "", "", 1),
        row(11.0, "", "", 2),
        row(12.0, "", "", 3),
    ];
    let result = compute(&req, &rows).unwrap();
    near(value(&result, "cg"), 1.0, 1e-12);
    near(value(&result, "cgk"), 2.0 / 3.0, 1e-12);
    near(value(&result, "bias"), 1.0, 1e-12);
    near(
        value(&result, "biasLower"),
        1.0 - 4.302652729749464 / (3.0f64).sqrt(),
        1e-9,
    );
    let constant = vec![row(10.0, "", "", 1); 3];
    let zero = compute(&req, &constant).unwrap();
    assert!(zero
        .metrics
        .iter()
        .find(|m| m.code == "cg")
        .unwrap()
        .value
        .is_none());
    assert!(zero
        .metrics
        .iter()
        .find(|m| m.code == "biasPValue")
        .unwrap()
        .value
        .is_none());
}
#[test]
fn msa_crossed_ems_reml_match_independent_mean_square_fixture() {
    let mut req = request(MsaStudy::Crossed, MsaModel::Crossed);
    req.definition.settings.calculation_mode = Some(MsaCalculationMode::DispersionMethodV1);
    req.definition.settings.chart_dispersion_type = MsaChartDispersionType::StandardDeviation;
    req.definition.settings.estimator = MsaEstimator::Ems;
    let ems = compute(&req, &crossed()).unwrap();
    for (name, expected) in [
        ("operator", 16.0),
        ("part", 13.0),
        ("operator*part", 5.75),
        ("repeatability", 0.5),
    ] {
        near(
            ems.components
                .iter()
                .find(|c| c.source == name)
                .unwrap()
                .variance,
            expected,
            1e-10,
        );
    }
    req.definition.settings.estimator = MsaEstimator::Reml;
    let reml = compute(&req, &crossed()).unwrap();
    for c in &ems.components {
        near(
            reml.components
                .iter()
                .find(|r| r.source == c.source)
                .unwrap()
                .variance,
            c.variance,
            1e-4,
        );
    }
}
fn nested_anova_fixture() -> (MsaRequest, Vec<MsaRow>) {
    let mut rows = vec![];
    for op in 0..2 {
        for part in 0..3 {
            for rep in 0..2 {
                let y = if op == 0 { -5.0 } else { 5.0 }
                    + (part as f64 - 1.0) * 2.0
                    + if rep == 0 { -0.5 } else { 0.5 };
                rows.push(row(
                    y,
                    &format!("o{op}p{part}"),
                    &format!("o{op}"),
                    rows.len() + 1,
                ));
            }
        }
    }
    let mut req = request(MsaStudy::Destructive, MsaModel::Nested);
    req.definition.settings.calculation_mode = Some(MsaCalculationMode::DispersionMethodV1);
    req.definition.settings.chart_dispersion_type = MsaChartDispersionType::StandardDeviation;
    req.definition.settings.estimator = MsaEstimator::Ems;
    (req, rows)
}
#[test]
fn msa_nested_destructive_known_mean_squares() {
    let (mut req, rows) = nested_anova_fixture();
    let result = compute(&req, &rows).unwrap();
    near(result.components[0].variance, 292.0 / 6.0, 1e-10);
    near(result.components[1].variance, 3.75, 1e-10);
    req.definition.settings.estimator = MsaEstimator::Reml;
    let reml = compute(&req, &rows).unwrap();
    near(reml.components[0].variance, 292.0 / 6.0, 1e-4);
    near(reml.components[1].variance, 3.75, 1e-4);
}
#[test]
fn msa_nested_anova_known_balanced_strata() {
    let (mut req, rows) = nested_anova_fixture();
    for estimator in [MsaEstimator::Ems, MsaEstimator::Reml] {
        req.definition.settings.estimator = estimator;
        let report = serde_json::to_value(compute(&req, &rows).unwrap()).unwrap();
        let nested = &report["nested"];
        assert_eq!(nested["dominantMeasurementSource"], "reproducibility");
        assert!(nested["anova"]["unavailableReason"].is_null());
        let anova = nested["anova"]["rows"].as_array().expect("nested ANOVA rows");
        for (index, (ss, df)) in [(300.0, 1), (32.0, 4), (3.0, 6), (335.0, 11)].into_iter().enumerate() {
            near(anova[index]["sumSquares"].as_f64().unwrap(), ss, 1e-10);
            assert_eq!(anova[index]["degreesOfFreedom"], df);
        }
        near(anova[0]["fRatio"].as_f64().unwrap(), 37.5, 1e-10);
        near(anova[1]["fRatio"].as_f64().unwrap(), 16.0, 1e-10);
        near(anova[0]["pValue"].as_f64().unwrap(), 0.003602232609103917, 1e-12);
        near(anova[1]["pValue"].as_f64().unwrap(), 0.002357017909204498, 1e-12);
        assert_eq!(anova[0]["denominatorSource"], "part(operator)");
        assert_eq!(anova[0]["denominatorDegreesOfFreedom"], 4);
        assert_eq!(anova[1]["denominatorSource"], "repeatability");
        assert_eq!(anova[1]["denominatorDegreesOfFreedom"], 6);
        assert!(anova[2]["fRatio"].is_null());
        assert!(anova[3]["meanSquare"].is_null());
    }
}
#[test]
fn msa_nested_anova_unbalanced_retains_reml_results() {
    let (mut req, mut rows) = nested_anova_fixture();
    req.definition.settings.estimator = MsaEstimator::Reml;
    rows.pop();
    let report = serde_json::to_value(compute(&req, &rows).unwrap()).unwrap();
    assert!(!report["components"].as_array().unwrap().is_empty());
    assert_eq!(report["nested"]["anova"]["unavailableReason"], "balancedReplicationRequired");
    assert_eq!(report["nested"]["anova"]["rows"], serde_json::json!([]));
}
#[test]
fn msa_nested_anova_significance_tracks_configured_confidence() {
    let (mut req, rows) = nested_anova_fixture();
    for (confidence, alpha, significant) in [
        (0.95, 0.05, [true, true]),
        (0.997, 0.003, [false, true]),
        (0.999, 0.001, [false, false]),
    ] {
        req.definition.settings.confidence_level = confidence;
        let report = serde_json::to_value(compute(&req, &rows).unwrap()).unwrap();
        let nested = &report["nested"];
        near(nested["significanceLevel"].as_f64().expect("explicit alpha"), alpha, 1e-14);
        for index in 0..2 {
            assert_eq!(nested["anova"]["rows"][index]["significant"], significant[index]);
        }
        for index in 2..4 {
            assert!(nested["anova"]["rows"][index]["significant"].is_null());
        }
    }
}
#[test]
fn msa_nested_anova_does_not_change_crossed_reports() {
    let result = compute(&request(MsaStudy::Crossed, MsaModel::Crossed), &emp_component_fixture()).unwrap();
    assert!(result.nested.is_none());
}
#[test]
fn msa_nested_anova_translation_and_zero_denominator() {
    let (req, mut rows) = nested_anova_fixture();
    let original = serde_json::to_value(compute(&req, &rows).unwrap()).unwrap();
    for row in &mut rows { row.y += 1e12; }
    let translated = serde_json::to_value(compute(&req, &rows).unwrap()).unwrap();
    assert_eq!(original["nested"], translated["nested"]);
    for (index, row) in rows.iter_mut().enumerate() {
        row.y = (index / 2) as f64;
    }
    let mut reml = req;
    reml.definition.settings.estimator = MsaEstimator::Reml;
    let report = serde_json::to_value(compute(&reml, &rows).unwrap()).unwrap();
    let part = &report["nested"]["anova"]["rows"][1];
    assert!(part["fRatio"].is_null());
    assert!(part["pValue"].is_null());
    assert!(part["significant"].is_null());
    assert_eq!(part["unavailableReason"], "zeroDenominator");
}
#[test]
fn msa_nested_anova_dominance_is_origin_invariant() {
    let (mut req, _) = nested_anova_fixture();
    let mut rows = vec![];
    for (operator, parts) in [("A", [[3.0, 1.0], [19.0, 16.0]]), ("B", [[31.0, 25.0], [17.0, 13.0]])] {
        for (part, values) in parts.iter().enumerate() {
            for value in values {
                rows.push(row(*value, &format!("{operator}{part}"), operator, rows.len() + 1));
            }
        }
    }
    for method in [None, Some(MsaMethod::Emp)] {
        req.definition.settings.method = method;
        if method.is_some() {
            req.definition.study = MsaStudy::Advanced;
            req.definition.settings.calculation_mode = Some(MsaCalculationMode::JmpMethodV1);
            req.definition.settings.estimator = MsaEstimator::Auto;
        }
        let original = compute(&req, &rows).unwrap();
        let translated_rows = rows.iter().cloned().map(|mut row| {
            row.y += 4503599627370496.0;
            row
        }).collect::<Vec<_>>();
        let translated = compute(&req, &translated_rows).unwrap();
        assert_eq!(serde_json::to_value(&original.nested).unwrap(), serde_json::to_value(&translated.nested).unwrap());
        for (original, translated) in original.components.iter().zip(&translated.components) {
            near(original.variance, translated.variance, 1e-10);
        }
    }
}
#[test]
fn msa_linearity_preserves_scaled_exact_fit() {
    let mut req = request(MsaStudy::LinearityBias, MsaModel::Main);
    req.definition.roles.reference = Some(field("standard", true));
    req.definition.settings.historical_sigma = None;
    let unit = 2.0_f64.powi(-400);
    let slope = 2.0_f64.powi(800);
    let rows = [1.0, 2.0, 3.0].into_iter().enumerate().map(|(i, x)| {
        let standard = x*unit;
        let mut r = row(slope*standard, "", "", i+1);
        r.standard = Some(standard); r
    }).collect::<Vec<_>>();
    let result = compute(&req, &rows).expect("A finite scaled exact fit must remain available");
    near(value(&result, "slope") / slope, 1.0, 1e-12);
    assert!(result.points.iter().all(|p| p.fitted.is_some_and(f64::is_finite)));
}

#[test]
fn msa_linearity_known_ols_reference_fixture() {
    let mut req = request(MsaStudy::LinearityBias, MsaModel::Main);
    req.definition.roles.reference = Some(field("standard", true));
    let mut rows = vec![];
    for x in [0.0, 10.0, 20.0] {
        for noise in [-1.0, 0.0, 1.0] {
            let mut r = row(x + 2.0 + 0.1 * x + noise, "", "", rows.len() + 1);
            r.standard = Some(x);
            rows.push(r);
        }
    }
    let result = compute(&req, &rows).unwrap();
    near(value(&result, "slope"), 0.1, 1e-12);
    near(value(&result, "intercept"), 2.0, 1e-12);
    near(
        value(&result, "residualStandardDeviation"),
        (6.0f64 / 7.0).sqrt(),
        1e-12,
    );
    near(value(&result, "linearity"), 3.0, 1e-12);
    for r in &mut rows {
        r.standard = Some(0.0);
    }
    assert!(compute(&req, &rows).is_err());
}
#[test]
fn msa_stability_imr_known_answer_and_order_validation() {
    let mut req = request(MsaStudy::Stability, MsaModel::Main);
    req.definition.roles.order = Some(field("order", true));
    let rows = [
        row(10.0, "", "", 1),
        row(12.0, "", "", 2),
        row(11.0, "", "", 3),
        row(13.0, "", "", 4),
    ];
    let result = compute(&req, &rows).unwrap();
    near(value(&result, "mean"), 11.5, 1e-12);
    near(value(&result, "withinSigma"), (5.0 / 3.0) / 1.128, 1e-12);
    near(value(&result, "movingRangeUpper"), 3.267 * 5.0 / 3.0, 1e-12);
    let mut reordered = rows.to_vec();
    for (row, order) in reordered.iter_mut().zip([10.0, 2.0, 11.0, 1.0]) {
        row.order = order;
    }
    let ordered = compute(&req, &reordered).unwrap();
    let chart = ordered.charts.stability.unwrap();
    assert_eq!(
        chart.individuals.iter().map(|p| p.x).collect::<Vec<_>>(),
        vec![1.0, 2.0, 10.0, 11.0]
    );
    assert_eq!(
        chart
            .individuals
            .iter()
            .map(|p| p.row_id.as_str())
            .collect::<Vec<_>>(),
        vec!["4", "2", "1", "3"]
    );
    assert_eq!(
        chart.moving_ranges.iter().map(|p| p.y).collect::<Vec<_>>(),
        vec![1.0, 2.0, 1.0]
    );
    let constant = rows
        .iter()
        .cloned()
        .map(|mut r| {
            r.y = 0.0;
            r
        })
        .collect::<Vec<_>>();
    let constant = compute(&req, &constant).unwrap();
    near(value(&constant, "movingRangeMean"), 0.0, 1e-12);
    assert!(constant
        .metrics
        .iter()
        .find(|m| m.code == "individualLower")
        .unwrap()
        .value
        .is_none());
    assert!(constant
        .charts
        .stability
        .as_ref()
        .unwrap()
        .individual_limits
        .is_none());
    let mut invalid = rows.to_vec();
    invalid[1].order = 1.0;
    assert!(compute(&req, &invalid).is_err());
}
#[test]
fn msa_attribute_cohen_fleiss_and_wilson_known_answer() {
    let mut req = request(MsaStudy::Attribute, MsaModel::Main);
    req.definition.roles.response = field("rating", false);
    req.definition.roles.reference = Some(field("standard", false));
    let mut rows = vec![];
    // 4 items, two raters, two repeats; one discordant item. Pairwise Cohen kappa=0.5.
    for p in 0..4 {
        for op in 0..2 {
            for _ in 0..2 {
                let actual = if p < 2 || p == 2 && op == 1 {
                    "yes"
                } else {
                    "no"
                };
                let mut r = row(0.0, &format!("p{p}"), &format!("o{op}"), rows.len() + 1);
                r.response = actual.into();
                r.reference = Some(if p < 2 { "yes" } else { "no" }.into());
                rows.push(r);
            }
        }
    }
    let result = compute(&req, &rows).unwrap();
    let pair = result
        .agreements
        .iter()
        .find(|a| a.comparison.starts_with("pair:"))
        .unwrap();
    near(pair.kappa.unwrap(), 0.5, 1e-12);
    near(pair.agreement, 0.75, 1e-12);
    near(value(&result, "fleissKappa"), 29.0 / 45.0, 1e-12);
    let within = &result.agreements[0];
    near(within.lower, 0.5101091635454027, 1e-9);
    let mut collision_rows = vec![];
    for op in ["a", "a:b", "b:c", "c"] {
        for part in ["p", "q"] {
            for _ in 0..2 {
                let mut r = row(0.0, part, op, collision_rows.len() + 1);
                r.response = part.into();
                collision_rows.push(r);
            }
        }
    }
    let mut no_reference = req.clone();
    no_reference.definition.roles.reference = None;
    let collisions = compute(&no_reference, &collision_rows).unwrap();
    assert_eq!(
        collisions
            .agreements
            .iter()
            .filter(|a| a.comparison == "pair:a:b:c")
            .count(),
        2
    );
    let ids = collisions
        .agreements
        .iter()
        .map(|a| &a.id)
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(
        ids.len(),
        collisions.agreements.len(),
        "Structured operator tuples disambiguate legacy comparison labels"
    );
    let mut missing = rows.clone();
    missing.pop();
    assert!(compute(&req, &missing).is_err());
}
#[test]
fn msa_advanced_boundary_unbalanced_and_no_silent_fallback() {
    let mut req = request(MsaStudy::Advanced, MsaModel::Main);
    let mut rows = crossed();
    for (i, r) in rows.iter_mut().enumerate() {
        r.y = (if r.operator == "o0" { -2.0 } else { 2.0 })
            + (r.part.as_bytes()[1] - b'0') as f64 * 10.0
            + (if i % 2 == 0 { -0.5 } else { 0.5 });
    }
    // Full crossed model has nonpositive interaction EMS, and must not silently switch.
    req.definition.settings.model = MsaModel::Crossed;
    req.definition.settings.estimator = MsaEstimator::Ems;
    assert!(compute(&req, &rows).is_err());
    req.definition.settings.estimator = MsaEstimator::Reml;
    let result = compute(&req, &rows).unwrap();
    assert!(result.components.iter().any(|c| c.boundary));
    let mut unbalanced = crossed();
    unbalanced.push(unbalanced[0].clone());
    assert!(compute(&req, &unbalanced).is_ok());
    req.definition.settings.max_iterations = 1;
    assert!(compute(&req, &crossed())
        .unwrap_err()
        .to_string()
        .contains("did not converge"));
}
#[test]
fn msa_expanded_effect_sets_are_not_crossed_proxies() {
    for model in [
        MsaModel::Main,
        MsaModel::Crossed,
        MsaModel::TwoFactorInteractions,
        MsaModel::Nested,
        MsaModel::CrossedThenNested,
        MsaModel::NestedThenCrossed,
    ] {
        let mut req = request(MsaStudy::Expanded, model.clone());
        req.definition.roles.third = Some(field("third", false));
        let mut rows = vec![];
        for op in 0..2 {
            for p in 0..2 {
                for c in 0..2 {
                    for rep in 0..2 {
                        let nested =
                            matches!(model, MsaModel::Nested | MsaModel::NestedThenCrossed);
                        let part = if nested {
                            format!("o{op}p{p}")
                        } else {
                            format!("p{p}")
                        };
                        let mut r = row(
                            op as f64 * 3.0 + p as f64 * 5.0 + c as f64 * 7.0 + rep as f64,
                            &part,
                            &format!("o{op}"),
                            rows.len() + 1,
                        );
                        r.third = if matches!(model, MsaModel::Nested | MsaModel::CrossedThenNested)
                        {
                            format!("o{op}p{p}c{c}")
                        } else {
                            format!("c{c}")
                        };
                        rows.push(r);
                    }
                }
            }
        }
        let result = compute(&req, &rows).unwrap();
        let expected = match model {
            MsaModel::Main | MsaModel::Nested => 3,
            MsaModel::Crossed => 7,
            MsaModel::TwoFactorInteractions => 6,
            MsaModel::CrossedThenNested => 4,
            MsaModel::NestedThenCrossed => 5,
        };
        assert_eq!(result.components.len(), expected + 5);
        assert!(result.convergence_score.unwrap() <= req.definition.settings.convergence_limit);
    }
}
