use std::collections::{BTreeMap, BTreeSet};

use duckdb::types::Value;
use nalgebra::{DMatrix, DVector};
use statrs::distribution::{ContinuousCDF, Normal, StudentsT};

use crate::engine::duckdb_engine::{is_numeric_type, DuckDbEngine, NATURAL_ORDER_SQL};
use crate::error::AppError;
use crate::models::msa::*;
use crate::state::AppState;

#[path = "msa_charts.rs"]
mod charts;
#[path = "msa_emp.rs"]
mod emp;
#[path = "msa_emp_reports.rs"]
mod emp_reports;
#[path = "msa_emp_comparisons.rs"]
mod emp_comparisons;
#[path = "msa_emp_numerics.rs"]
mod emp_numerics;
#[path = "msa_linearity.rs"]
mod linearity;
#[path = "msa_emp_misclassification.rs"]
mod misclassification;
#[path = "msa_emp_shift.rs"]
mod shift;
#[path = "msa_emp_shift_runtime.rs"]
mod shift_runtime;
#[path = "msa_type_i.rs"]
mod type_i_diagnostics;
#[path = "msa_nested.rs"]
mod nested;
pub use shift_runtime::MsaEmpShiftRuntime;

#[derive(Debug, Clone)]
pub(crate) struct MsaRow {
    pub id: String,
    pub response: String,
    pub y: f64,
    pub part: String,
    pub operator: String,
    pub third: String,
    pub reference: Option<String>,
    pub standard: Option<f64>,
    pub order: f64,
}

pub struct MsaService<'a> {
    state: &'a AppState,
}

fn invalid(message: impl Into<String>) -> AppError {
    AppError::InvalidParam(message.into())
}

pub(crate) fn validate_definition(d: &MsaDefinition) -> Result<(), AppError> {
    let s = &d.settings;
    emp_reports::validate_settings(s)?;
    if let Some(criteria) = &s.type_i_criteria {
        if !criteria.conditional_minimum.is_finite()
            || criteria.conditional_minimum <= 0.0
            || !criteria.pass_minimum.is_finite()
            || criteria.pass_minimum < criteria.conditional_minimum
        {
            return Err(invalid("Invalid Type I acceptance criteria"));
        }
    }
    if d.kind != "msa" {
        return Err(invalid("MSA definition identity must be msa"));
    }
    if !(s.confidence_level.is_finite() && s.confidence_level > 0.0 && s.confidence_level < 1.0)
        || !(s.sigma_multiplier.is_finite() && s.sigma_multiplier > 0.0)
        || !(s.tolerance_portion.is_finite()
            && s.tolerance_portion > 0.0
            && s.tolerance_portion <= 1.0)
        || (matches!(s.estimator, MsaEstimator::Reml | MsaEstimator::Auto)
            && (!(s.convergence_limit.is_finite()
                && s.convergence_limit > 0.0
                && s.convergence_limit < 1.0)
                || s.max_iterations == 0
                || s.max_iterations > 10000))
    {
        return Err(invalid(
            "Invalid MSA confidence, sigma, tolerance portion or convergence settings",
        ));
    }
    for value in [s.tolerance, s.historical_sigma].into_iter().flatten() {
        if !value.is_finite() || value <= 0.0 {
            return Err(invalid(
                "Tolerance and historical sigma must be positive finite values",
            ));
        }
    }
    if s.reference_value.is_some_and(|v| !v.is_finite()) {
        return Err(invalid("Reference must be finite"));
    }
    if !matches!(s.missing_policy.as_str(), "exclude" | "error") {
        return Err(invalid("Missing policy must be exclude or error"));
    }
    let r = &d.roles;
    let mut names = BTreeSet::new();
    for field in [
        Some(&r.response),
        r.part.as_ref(),
        r.operator.as_ref(),
        r.third.as_ref(),
        r.reference.as_ref(),
        r.order.as_ref(),
    ]
    .into_iter()
    .flatten()
    {
        if field.name.trim().is_empty() || !names.insert(&field.name) {
            return Err(invalid(
                "MSA roles must reference distinct nonempty columns",
            ));
        }
        if !matches!(
            field.field_type.as_str(),
            "continuous" | "nominal" | "ordinal"
        ) {
            return Err(invalid("Unsupported MSA field type"));
        }
    }
    if d.study == MsaStudy::Attribute {
        if !matches!(r.response.field_type.as_str(), "nominal" | "ordinal") {
            return Err(invalid("Attribute response must be categorical"));
        }
    } else if r.response.field_type != "continuous" {
        return Err(invalid("Measurement response must be numeric"));
    }
    let gauge = matches!(
        d.study,
        MsaStudy::Crossed | MsaStudy::Advanced | MsaStudy::Expanded | MsaStudy::Destructive
    );
    let jmp = s.calculation_mode == Some(MsaCalculationMode::JmpMethodV1);
    let is_emp = s.method == Some(MsaMethod::Emp);
    if jmp != s.method.is_some()
        || s.method.is_some_and(|method| match method {
            MsaMethod::Emp | MsaMethod::Grr => !gauge || d.study == MsaStudy::Destructive,
            MsaMethod::TypeI => d.study != MsaStudy::TypeI,
        })
        || (s.estimator == MsaEstimator::Auto && !is_emp)
        || (is_emp && s.estimator != MsaEstimator::Auto)
    {
        return Err(invalid(
            "MSA method and versioned workflow do not match this study or estimator",
        ));
    }
    if s.estimator == MsaEstimator::AverageRange
        && (s.calculation_mode.is_none() || !gauge || is_emp)
    {
        return Err(invalid(
            "Average-and-Range requires the explicit gauge dispersionMethodV1 workflow",
        ));
    }
    if gauge && s.calculation_mode == Some(MsaCalculationMode::DispersionMethodV1) {
        match s.chart_dispersion_type {
            MsaChartDispersionType::Range => {
                if s.estimator != MsaEstimator::AverageRange
                    || !matches!(d.study, MsaStudy::Crossed | MsaStudy::Advanced)
                    || s.model != MsaModel::Crossed
                    || r.third.is_some()
                {
                    return Err(range_invalid());
                }
            }
            MsaChartDispersionType::StandardDeviation => {
                if s.estimator == MsaEstimator::AverageRange {
                    return Err(invalid(
                        "Standard Deviation requires bounded REML or applicable ANOVA/EMS",
                    ));
                }
            }
        }
    }
    if jmp
        && s.estimator == MsaEstimator::AverageRange
        && (s.model != MsaModel::Crossed || r.third.is_some() || r.operator.is_none())
    {
        return Err(range_invalid());
    }
    if (!gauge
        && d.study != MsaStudy::Attribute
        && (r.part.is_some() || r.operator.is_some() || r.third.is_some()))
        || (!is_emp && !matches!(d.study, MsaStudy::Attribute | MsaStudy::LinearityBias)
            && r.reference.is_some())
        || (d.study != MsaStudy::Stability && r.order.is_some())
        || (d.study == MsaStudy::Attribute && r.third.is_some())
    {
        return Err(invalid("This study contains an unused role; remove it to avoid ambiguous missing-data handling"));
    }
    if (gauge || d.study == MsaStudy::Attribute)
        && (r.part.is_none() || (r.operator.is_none() && !is_emp))
    {
        return Err(invalid("This study requires part and operator roles"));
    }
    if is_emp
        && r.operator.is_none()
        && (r.third.is_some() || !matches!(s.model, MsaModel::Main | MsaModel::Crossed))
    {
        return Err(invalid(
            "One-factor EMP requires Main or Crossed with a part role and no other factors",
        ));
    }
    for field in [r.part.as_ref(), r.operator.as_ref(), r.third.as_ref()]
        .into_iter()
        .flatten()
    {
        if !matches!(field.field_type.as_str(), "nominal" | "ordinal") {
            return Err(invalid("Part and grouping roles must be categorical"));
        }
    }
    if d.study == MsaStudy::LinearityBias
        && r.reference
            .as_ref()
            .is_none_or(|f| f.field_type != "continuous")
    {
        return Err(invalid(
            "Linearity and bias requires a numeric reference column",
        ));
    }
    if is_emp && r.reference.as_ref().is_some_and(|f| f.field_type != "continuous") {
        return Err(invalid("EMP Standard must be numeric"));
    }
    if d.study == MsaStudy::Attribute
        && r.reference
            .as_ref()
            .is_some_and(|f| !matches!(f.field_type.as_str(), "nominal" | "ordinal"))
    {
        return Err(invalid("Attribute reference must be categorical"));
    }
    if d.study == MsaStudy::TypeI && s.reference_value.is_none() {
        return Err(invalid("Type I requires a reference value"));
    }
    if d.study == MsaStudy::Stability
        && r.order
            .as_ref()
            .is_none_or(|f| f.field_type != "continuous")
    {
        return Err(invalid(
            "Stability requires an explicit numeric chronological order column",
        ));
    }
    if gauge {
        if d.study == MsaStudy::Crossed && (s.model != MsaModel::Crossed || r.third.is_some()) {
            return Err(invalid(
                "Crossed study requires the two-factor crossed model",
            ));
        }
        if d.study == MsaStudy::Advanced
            && (r.third.is_some()
                || matches!(
                    s.model,
                    MsaModel::CrossedThenNested | MsaModel::NestedThenCrossed
                ))
        {
            return Err(invalid("Advanced is a two-factor study"));
        }
        if d.study == MsaStudy::Expanded && r.third.is_none() {
            return Err(invalid("Expanded requires a third grouping factor"));
        }
        if d.study == MsaStudy::Destructive && (s.model != MsaModel::Nested || r.third.is_some()) {
            return Err(invalid(
                "Destructive study requires parts nested within operators",
            ));
        }
        if s.estimator == MsaEstimator::Ems
            && (r.third.is_some() || !matches!(s.model, MsaModel::Crossed | MsaModel::Nested))
        {
            return Err(invalid("EMS is supported only for balanced two-factor crossed or nested studies; use REML for other models"));
        }
    }
    Ok(())
}

impl<'a> MsaService<'a> {
    pub fn new(state: &'a AppState) -> Self {
        Self { state }
    }

    pub fn profile_shift(
        &self,
        request: crate::models::msa_emp_shift::MsaEmpShiftRequest,
    ) -> Result<crate::models::msa_emp_shift::MsaEmpShiftResponse, AppError> {
        self.state.msa_emp_shift.profile(self.state, request)
    }

    pub fn cancel_shift(
        &self,
        identity: crate::models::msa_emp_shift::MsaEmpShiftIdentity,
    ) -> Result<(), AppError> {
        self.state.msa_emp_shift.cancel(identity)
    }

    pub fn run(&self, request: MsaRequest) -> Result<MsaResponse, AppError> {
        validate_definition(&request.definition)?;
        if request.analysis_kind != "msa"
            || request.analysis_id.trim().is_empty()
            || request.request_fingerprint.is_empty()
        {
            return Err(invalid("Invalid MSA request identity"));
        }
        let (rows, exclusions, source, fit_key) = {
            let db = self
                .state
                .db
                .lock()
                .map_err(|e| AppError::Database(e.to_string()))?;
            if db.get_dataset_generation(&request.dataset_id)? != request.generation {
                return Err(invalid("stale dataset generation"));
            }
            let source = shift_runtime::SourceStamp::capture(self.state, &db, &request.dataset_id)?;
            let fit_key = shift_runtime::FitKey::new(&source, &request)?;
            if request.definition.settings.method == Some(MsaMethod::Emp) {
                if let Some(cached) = self.state.msa_emp_shift.reuse(&fit_key)? {
                    let mut result = (*cached).clone();
                    result.analysis_id = request.analysis_id.clone();
                    result.config_revision = request.config_revision;
                    result.request_fingerprint = request.request_fingerprint.clone();
                    self.state.msa_emp_shift.issue(self.state, source, fit_key, &mut result, true)?;
                    return Ok(result);
                }
            }
            let (rows, exclusions) = read_rows(&db, &request)?;
            (rows, exclusions, source, fit_key)
        };
        if request.definition.settings.estimator == MsaEstimator::AverageRange
            && !exclusions.is_empty()
        {
            return Err(range_invalid());
        }
        let mut result = compute(&request, &rows)?;
        if request.definition.study == MsaStudy::Stability && !exclusions.is_empty() {
            result.charts.stability = Some(charts::stability(&result.points, true));
            result.points.retain(|p| p.group == "individuals");
            for point in &mut result.points {
                point.fitted = None;
                point.lower = None;
                point.upper = None;
            }
            result.metrics.retain(|m| m.code == "mean");
            result
                .warnings
                .retain(|w| w != "stabilityPhaseILimitsThreeSigma");
        }
        result.exclusions = exclusions;
        // Reject any overflow before it can become an ambiguous JSON null.
        let encoded = serde_json::to_value(&result).map_err(|e| AppError::Stats(e.to_string()))?;
        if result
            .metrics
            .iter()
            .any(|m| m.value.is_some_and(|v| !v.is_finite()))
            || result
                .components
                .iter()
                .any(|c| !c.variance.is_finite() || !c.study_variation.is_finite())
            || encoded.is_null()
        {
            return Err(AppError::Stats("MSA numerical overflow".into()));
        }
        if request.definition.settings.method == Some(MsaMethod::Emp) {
            let db = self.state.db.lock().map_err(|error| AppError::Database(error.to_string()))?;
            if shift_runtime::SourceStamp::capture(self.state, &db, &request.dataset_id)? != source {
                return Err(invalid("EMP source changed during fit; rerun the analysis"));
            }
            self.state.msa_emp_shift.issue(self.state, source, fit_key, &mut result, false)?;
        }
        Ok(result)
    }
}

fn read_rows(
    db: &DuckDbEngine,
    request: &MsaRequest,
) -> Result<(Vec<MsaRow>, Vec<MsaExclusion>), AppError> {
    let columns = db.get_user_columns(&request.dataset_id)?;
    let descriptors = db.get_table_column_descriptors(&request.dataset_id)?;
    let d = &request.definition;
    let roles = &d.roles;
    let fields = [
        Some(&roles.response),
        roles.part.as_ref(),
        roles.operator.as_ref(),
        roles.third.as_ref(),
        roles.reference.as_ref(),
        roles.order.as_ref(),
    ];
    for field in fields.into_iter().flatten() {
        if field.column_id.as_ref().is_some_and(|id| {
            !descriptors
                .iter()
                .any(|c| c.column_id == *id && c.name == field.name)
        }) {
            return Err(invalid("MSA column identity is stale or mismatched"));
        }
        let sql_type = columns
            .iter()
            .find(|(name, _)| name == &field.name)
            .map(|(_, t)| t)
            .ok_or_else(|| invalid(format!("Unknown MSA column: {}", field.name)))?;
        if field.field_type == "continuous" && !is_numeric_type(sql_type) {
            return Err(invalid(format!(
                "MSA column must be numeric: {}",
                field.name
            )));
        }
    }
    let projection = fields
        .iter()
        .map(|field| {
            field
                .map(|f| DuckDbEngine::quote_identifier(&f.name))
                .unwrap_or_else(|| "NULL".into())
        })
        .collect::<Vec<_>>()
        .join(", ");
    let table =
        DuckDbEngine::quote_identifier(&DuckDbEngine::internal_table_name(&request.dataset_id));
    // Only validated, quoted identifiers enter SQL; no user values are interpolated.
    let sql =
        format!("SELECT _row_id, {projection} FROM {table} ORDER BY {NATURAL_ORDER_SQL}, _row_id");
    let mut statement = db.conn().prepare(&sql)?;
    let mut query = statement.query([])?;
    let mut rows = Vec::new();
    let mut exclusions = Vec::new();
    while let Some(row) = query.next()? {
        let id = row.get::<_, i64>(0)?.to_string();
        let values = (1..=6)
            .map(|i| row.get::<_, Value>(i))
            .collect::<Result<Vec<_>, _>>()?;
        let texts = values.iter().map(display_value).collect::<Vec<_>>();
        let bad = fields.iter().enumerate().find_map(|(i, f)| {
            if i == 4 && d.settings.method == Some(MsaMethod::Emp) { return None; }
            f.and_then(|field| {
                if texts[i].is_none() {
                    Some("missing")
                } else if field.field_type == "continuous" && numeric_value(&values[i]).is_none() {
                    Some("nonFinite")
                } else {
                    None
                }
            })
        });
        if let Some(reason) = bad {
            if d.settings.estimator == MsaEstimator::AverageRange {
                return Err(range_invalid());
            }
            if d.settings.missing_policy == "error" {
                return Err(invalid(format!("MSA row {id}: {reason}")));
            }
            exclusions.push(MsaExclusion {
                row_id: id,
                reason: reason.into(),
            });
            continue;
        }
        rows.push(MsaRow {
            id,
            response: texts[0].clone().unwrap_or_default(),
            y: numeric_value(&values[0]).unwrap_or(0.0),
            part: texts[1].clone().unwrap_or_default(),
            operator: texts[2].clone().unwrap_or_default(),
            third: texts[3].clone().unwrap_or_default(),
            reference: texts[4].clone(),
            standard: numeric_value(&values[4]),
            order: numeric_value(&values[5]).unwrap_or(rows.len() as f64 + 1.0),
        });
    }
    Ok((rows, exclusions))
}

fn display_value(value: &Value) -> Option<String> {
    match value {
        Value::Null => None,
        Value::Text(s) => Some(s.clone()),
        v => Some(format!("{v:?}")),
    }
}

fn numeric_value(value: &Value) -> Option<f64> {
    let n = match value {
        Value::Double(v) => *v,
        Value::Float(v) => *v as f64,
        Value::TinyInt(v) => *v as f64,
        Value::SmallInt(v) => *v as f64,
        Value::Int(v) => *v as f64,
        Value::BigInt(v) => *v as f64,
        Value::HugeInt(v) => *v as f64,
        Value::Decimal(v) => v.to_string().parse().ok()?,
        _ => return None,
    };
    n.is_finite().then_some(n)
}

fn metric(out: &mut MsaResponse, code: &str, value: Option<f64>) {
    let value = value.filter(|v| v.is_finite());
    out.metrics.push(MsaMetric {
        code: code.into(),
        value,
        unavailable_reason: value.is_none().then(|| "undefinedOrNotConfigured".into()),
    });
}

pub(super) fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len() as f64
}
pub(super) fn variance(values: &[f64]) -> f64 {
    let m = mean(values);
    values.iter().map(|v| (v - m).powi(2)).sum::<f64>() / (values.len() - 1) as f64
}
fn ratio(a: f64, b: f64) -> Option<f64> {
    (b > 0.0).then_some(a / b).filter(|v| v.is_finite())
}
fn t_distribution(df: usize) -> Result<StudentsT, AppError> {
    StudentsT::new(0.0, 1.0, df as f64).map_err(|e| AppError::Stats(e.to_string()))
}

pub(crate) fn compute(request: &MsaRequest, rows: &[MsaRow]) -> Result<MsaResponse, AppError> {
    validate_definition(&request.definition)?;
    let mut request = request.clone();
    if let Some((lower,upper))=request.definition.settings.emp_reports.as_ref()
        .and_then(|s| s.lower_tolerance.zip(s.upper_tolerance)) {
        request.definition.settings.tolerance=Some(upper-lower);
    }
    if rows.len() < 3 {
        return Err(invalid("MSA requires at least three retained observations"));
    }
    if !rows
        .iter()
        .all(|r| r.y.is_finite() && r.order.is_finite()
            && (request.definition.settings.method == Some(MsaMethod::Emp)
                || r.standard.is_none_or(f64::is_finite)))
    {
        return Err(invalid("MSA observations must be finite"));
    }
    let mut out = MsaResponse {
        nested: None,
        type_i: None,
        analysis_kind: request.analysis_kind.clone(),
        analysis_id: request.analysis_id.clone(),
        dataset_id: request.dataset_id.clone(),
        generation: request.generation,
        config_revision: request.config_revision,
        request_fingerprint: request.request_fingerprint.clone(),
        study: request.definition.study.clone(),
        estimator: String::new(),
        method: request.definition.settings.method,
        emp: None,
        emp_reports: None,
        emp_shift_basis: None,
        calculation_mode: request.definition.settings.calculation_mode,
        model: matches!(
            request.definition.study,
            MsaStudy::Crossed | MsaStudy::Advanced | MsaStudy::Expanded | MsaStudy::Destructive
        )
        .then(|| request.definition.settings.model.clone()),
        observations: rows.len(),
        metrics: vec![],
        components: vec![],
        agreements: vec![],
        points: vec![],
        dispersion: None,
        charts: MsaCharts::default(),
        exclusions: vec![],
        warnings: vec![],
        iterations: 0,
        convergence_score: None,
    };
    match request.definition.study {
        MsaStudy::TypeI => type_i(&request.definition, rows, &mut out)?,
        MsaStudy::LinearityBias => linearity(&request.definition, rows, &mut out)?,
        MsaStudy::Stability => stability(&request.definition, rows, &mut out)?,
        MsaStudy::Attribute => attribute(&request.definition, rows, &mut out)?,
        _ => gauge(&request.definition, rows, &mut out)?,
    }
    out.nested = nested::report(&request.definition, rows, &out)?;
    if request.definition.settings.method == Some(MsaMethod::Emp) {
        out.emp = Some(emp::compute(&request.definition, rows, &out)?);
        out.emp_reports = Some(emp_reports::compute(&request.definition, rows, &out)?);
        out.metrics.clear();
    }
    match request.definition.study {
        MsaStudy::TypeI => {
            out.charts.histogram = Some(charts::histogram(
                rows,
                request
                    .definition
                    .settings
                    .reference_value
                    .ok_or_else(|| invalid("Reference required"))?,
            ));
        }
        MsaStudy::Attribute => out.charts.confusion = charts::confusion(rows),
        MsaStudy::Stability => out.charts.stability = Some(charts::stability(&out.points, false)),
        MsaStudy::LinearityBias => {}
        _ => out.charts.gauge = Some(charts::gauge(&request.definition, rows)?),
    }
    charts::validate(&out.charts)?;
    if out.points.iter().any(|p| {
        !p.x.is_finite()
            || !p.y.is_finite()
            || [p.fitted, p.lower, p.upper]
                .into_iter()
                .flatten()
                .any(|v| !v.is_finite())
    }) || out.components.iter().any(|c| {
        !c.variance.is_finite()
            || !c.standard_deviation.is_finite()
            || !c.study_variation.is_finite()
    }) {
        return Err(AppError::Stats("MSA numerical overflow".into()));
    }
    Ok(out)
}

fn type_i(d: &MsaDefinition, rows: &[MsaRow], out: &mut MsaResponse) -> Result<(), AppError> {
    out.estimator = "sampleStandardDeviation".into();
    let s = &d.settings;
    let ys = rows.iter().map(|r| r.y).collect::<Vec<_>>();
    let m = mean(&ys);
    let sd = variance(&ys).sqrt();
    if !m.is_finite() || !sd.is_finite() {
        return Err(AppError::Stats("MSA numerical overflow".into()));
    }
    let reference = s
        .reference_value
        .ok_or_else(|| invalid("Reference required"))?;
    let bias = m - reference;
    let se = sd / (rows.len() as f64).sqrt();
    let t = t_distribution(rows.len() - 1)?;
    let q = t.inverse_cdf((1.0 + s.confidence_level) / 2.0);
    for (code, value) in [
        ("mean", Some(m)),
        ("standardDeviation", Some(sd)),
        ("reference", Some(reference)),
        ("bias", Some(bias)),
        ("biasLower", Some(bias - q * se)),
        ("biasUpper", Some(bias + q * se)),
        ("biasPValue", ratio(bias.abs(), se).map(|v| 2.0 * t.sf(v))),
        ("studyVariation", Some(s.sigma_multiplier * sd)),
        ("endpointChange", Some(ys[ys.len() - 1] - ys[0])),
        (
            "cg",
            s.tolerance
                .and_then(|tol| ratio(s.tolerance_portion * tol, s.sigma_multiplier * sd)),
        ),
        (
            "cgk",
            s.tolerance.and_then(|tol| {
                ratio(
                    s.tolerance_portion * tol - 2.0 * bias.abs(),
                    s.sigma_multiplier * sd,
                )
            }),
        ),
        (
            "repeatabilityTolerancePercent",
            s.tolerance
                .and_then(|tol| ratio(100.0 * s.sigma_multiplier * sd, tol)),
        ),
        (
            "biasTolerancePercent",
            s.tolerance.and_then(|tol| ratio(100.0 * bias, tol)),
        ),
    ] {
        metric(out, code, value);
    }
    out.metrics.push(MsaMetric {
        code: "hysteresis".into(),
        value: None,
        unavailable_reason: Some("directionalDataRequired".into()),
    });
    out.type_i = Some(type_i_diagnostics::compute(s, rows, out)?);
    if sd == 0.0 {
        out.warnings.push("zeroVariation".into());
    }
    out.points = rows
        .iter()
        .enumerate()
        .map(|(i, r)| MsaPoint {
            row_id: r.id.clone(),
            x: i as f64 + 1.0,
            y: r.y,
            group: "measurements".into(),
            fitted: Some(reference),
            lower: s
                .tolerance
                .map(|tol| reference - 0.5 * s.tolerance_portion * tol),
            upper: s
                .tolerance
                .map(|tol| reference + 0.5 * s.tolerance_portion * tol),
        })
        .collect();
    Ok(())
}

fn linearity(d: &MsaDefinition, rows: &[MsaRow], out: &mut MsaResponse) -> Result<(), AppError> {
    out.estimator = "ordinaryLeastSquaresBiasOnReference".into();
    if rows.iter().any(|r| r.standard.is_none()) {
        return Err(invalid("Missing numeric reference"));
    }
    let report = linearity::compute(rows, &d.settings)?;
    if let Some(reason) = report.unavailable_reason {
        return Err(invalid(if reason == "constantStandards" {
            "Linearity requires at least two distinct reference values"
        } else { "Linearity requires at least three complete pairs" }));
    }
    out.metrics.extend(report.statistics);
    out.points = report.points;
    out.warnings.extend(report.warnings);
    Ok(())
}

fn stability(_d: &MsaDefinition, rows: &[MsaRow], out: &mut MsaResponse) -> Result<(), AppError> {
    out.estimator = "individualsMovingRange".into();
    let mut sorted = rows.to_vec();
    sorted.sort_by(|a, b| a.order.total_cmp(&b.order));
    if sorted.windows(2).any(|w| w[0].order == w[1].order) {
        return Err(invalid("Individuals stability requires unique chronological order values; subgroup charts are not supported"));
    }
    let ys = sorted.iter().map(|r| r.y).collect::<Vec<_>>();
    let center = mean(&ys);
    let mr = ys
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .collect::<Vec<_>>();
    let mr_mean = mean(&mr);
    let sigma = mr_mean / 1.128;
    let lower = center - 3.0 * sigma;
    let upper = center + 3.0 * sigma;
    let outside = ys.iter().filter(|&&v| v < lower || v > upper).count();
    for (code, v) in [
        ("mean", center),
        ("withinSigma", sigma),
        ("individualLower", lower),
        ("individualUpper", upper),
        ("movingRangeMean", mr_mean),
        ("movingRangeUpper", 3.267 * mr_mean),
        ("outsideLimits", outside as f64),
    ] {
        let is_limit = matches!(
            code,
            "individualLower" | "individualUpper" | "movingRangeUpper" | "outsideLimits"
        );
        metric(out, code, (!is_limit || sigma > 0.0).then_some(v));
    }
    out.points = sorted
        .iter()
        .map(|r| MsaPoint {
            row_id: r.id.clone(),
            x: r.order,
            y: r.y,
            group: "individuals".into(),
            fitted: Some(center),
            lower: (sigma > 0.0).then_some(lower),
            upper: (sigma > 0.0).then_some(upper),
        })
        .collect();
    out.points
        .extend(sorted.iter().skip(1).zip(&mr).map(|(r, v)| MsaPoint {
            row_id: r.id.clone(),
            x: r.order,
            y: *v,
            group: "movingRange".into(),
            fitted: Some(mr_mean),
            lower: (sigma > 0.0).then_some(0.0),
            upper: (sigma > 0.0).then_some(3.267 * mr_mean),
        }));
    if sigma > 0.0 {
        out.warnings.push("stabilityPhaseILimitsThreeSigma".into());
    }
    if sigma == 0.0 {
        out.warnings.push("zeroVariation".into());
    }
    Ok(())
}

fn score_interval(matched: usize, n: usize, confidence: f64) -> Result<(f64, f64), AppError> {
    let z = Normal::new(0.0, 1.0)
        .map_err(|e| AppError::Stats(e.to_string()))?
        .inverse_cdf((1.0 + confidence) / 2.0);
    let p = matched as f64 / n as f64;
    let denom = 1.0 + z * z / n as f64;
    let center = (p + z * z / (2.0 * n as f64)) / denom;
    let half = z * (p * (1.0 - p) / n as f64 + z * z / (4.0 * (n * n) as f64)).sqrt() / denom;
    Ok(((center - half).max(0.0), (center + half).min(1.0)))
}

fn cohen(a: &[String], b: &[String]) -> Option<f64> {
    let n = a.len() as f64;
    let levels = a.iter().chain(b).collect::<BTreeSet<_>>();
    let observed = a.iter().zip(b).filter(|(x, y)| x == y).count() as f64 / n;
    let chance = levels
        .iter()
        .map(|level| {
            a.iter().filter(|v| *v == *level).count() as f64
                * b.iter().filter(|v| *v == *level).count() as f64
                / (n * n)
        })
        .sum::<f64>();
    ratio(observed - chance, 1.0 - chance)
}

fn agreement(
    out: &mut MsaResponse,
    label: String,
    matched: usize,
    n: usize,
    kappa: Option<f64>,
    confidence: f64,
    operators: &[&str],
) -> Result<(), AppError> {
    let (lower, upper) = score_interval(matched, n, confidence)?;
    out.agreements.push(MsaAgreement {
        id: serde_json::to_string(&(label.split(':').next(), operators))
            .map_err(|e| AppError::Stats(e.to_string()))?,
        operators: operators.iter().map(|s| (*s).to_owned()).collect(),
        comparison: label,
        inspected: n,
        matched,
        agreement: matched as f64 / n as f64,
        lower,
        upper,
        kappa,
    });
    Ok(())
}

fn attribute(d: &MsaDefinition, rows: &[MsaRow], out: &mut MsaResponse) -> Result<(), AppError> {
    out.estimator = "cohenAndFleissKappaWilsonScore".into();
    let mut cells: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
    let mut standards: BTreeMap<String, String> = BTreeMap::new();
    let parts = rows.iter().map(|r| r.part.clone()).collect::<BTreeSet<_>>();
    let operators = rows
        .iter()
        .map(|r| r.operator.clone())
        .collect::<BTreeSet<_>>();
    if parts.len() < 2 || operators.len() < 2 {
        return Err(invalid(
            "Attribute agreement requires at least two items and raters",
        ));
    }
    for r in rows {
        cells
            .entry((r.part.clone(), r.operator.clone()))
            .or_default()
            .push(r.response.clone());
        if let Some(reference) = &r.reference {
            if standards
                .insert(r.part.clone(), reference.clone())
                .is_some_and(|old| old != *reference)
            {
                return Err(invalid(
                    "Attribute standard must be constant within each item",
                ));
            }
        }
    }
    let repeats = cells.values().next().map(Vec::len).unwrap_or(0);
    if repeats < 2
        || cells.len() != parts.len() * operators.len()
        || cells.values().any(|v| v.len() != repeats)
    {
        return Err(invalid("Attribute agreement requires complete crossed items/raters with equal repeat counts of at least two"));
    }
    let confidence = d.settings.confidence_level;
    for operator in &operators {
        let matched = parts
            .iter()
            .filter(|p| {
                cells[&((*p).clone(), operator.clone())]
                    .windows(2)
                    .all(|w| w[0] == w[1])
            })
            .count();
        agreement(
            out,
            format!("within:{operator}"),
            matched,
            parts.len(),
            None,
            confidence,
            &[operator.as_str()],
        )?;
        if !standards.is_empty() {
            let actual = parts
                .iter()
                .flat_map(|p| cells[&(p.clone(), operator.clone())].clone())
                .collect::<Vec<_>>();
            let reference = parts
                .iter()
                .flat_map(|p| vec![standards[p].clone(); repeats])
                .collect::<Vec<_>>();
            let matched = actual
                .iter()
                .zip(&reference)
                .filter(|(a, b)| a == b)
                .count();
            agreement(
                out,
                format!("reference:{operator}"),
                matched,
                actual.len(),
                cohen(&actual, &reference),
                confidence,
                &[operator.as_str()],
            )?;
        }
    }
    let unanimous = parts
        .iter()
        .filter(|p| {
            let values = operators
                .iter()
                .flat_map(|o| cells[&((*p).clone(), o.clone())].clone())
                .collect::<Vec<_>>();
            values.windows(2).all(|w| w[0] == w[1])
        })
        .count();
    agreement(
        out,
        "betweenAllRaters".into(),
        unanimous,
        parts.len(),
        None,
        confidence,
        &[],
    )?;
    let ops = operators.iter().collect::<Vec<_>>();
    for i in 0..ops.len() {
        for j in i + 1..ops.len() {
            // All repeat combinations avoid inventing a trial pairing from row order.
            let mut a = Vec::new();
            let mut b = Vec::new();
            for part in &parts {
                for av in &cells[&(part.clone(), ops[i].clone())] {
                    for bv in &cells[&(part.clone(), ops[j].clone())] {
                        a.push(av.clone());
                        b.push(bv.clone());
                    }
                }
            }
            let matched = a.iter().zip(&b).filter(|(a, b)| a == b).count();
            agreement(
                out,
                format!("pair:{}:{}", ops[i], ops[j]),
                matched,
                a.len(),
                cohen(&a, &b),
                confidence,
                &[ops[i].as_str(), ops[j].as_str()],
            )?;
        }
    }
    let categories = rows
        .iter()
        .map(|r| r.response.clone())
        .collect::<BTreeSet<_>>();
    let ratings = (operators.len() * repeats) as f64;
    let mut overall = 0.0;
    let mut marginals: BTreeMap<String, f64> = BTreeMap::new();
    for part in &parts {
        let vals = operators
            .iter()
            .flat_map(|op| cells[&(part.clone(), op.clone())].clone())
            .collect::<Vec<_>>();
        overall += categories
            .iter()
            .map(|c| {
                let count = vals.iter().filter(|v| *v == c).count() as f64;
                *marginals.entry(c.clone()).or_default() += count;
                count * (count - 1.0)
            })
            .sum::<f64>()
            / (ratings * (ratings - 1.0));
    }
    let chance = marginals
        .values()
        .map(|n| (n / (parts.len() as f64 * ratings)).powi(2))
        .sum::<f64>();
    metric(
        out,
        "fleissKappa",
        ratio(overall / parts.len() as f64 - chance, 1.0 - chance),
    );
    out.warnings
        .push("attributePairwiseAllRepeatCombinations".into());
    Ok(())
}

struct Effect {
    name: String,
    keys: Vec<Vec<String>>,
    part: bool,
}

fn effects(d: &MsaDefinition, rows: &[MsaRow]) -> Result<Vec<Effect>, AppError> {
    if d.settings.method == Some(MsaMethod::Emp) && d.roles.operator.is_none() {
        let mut counts = BTreeMap::new();
        for r in rows {
            *counts.entry(&r.part).or_insert(0) += 1;
        }
        if counts.len() < 2 || counts.values().all(|n| *n < 2) {
            return Err(invalid(
                "One-factor EMP requires at least two parts and replicated measurements",
            ));
        }
        return Ok(vec![Effect {
            name: "part".into(),
            part: true,
            keys: rows.iter().map(|r| vec![r.part.clone()]).collect(),
        }]);
    }
    // A=operator, B=part, C=third. Order is explicit, including nesting.
    let factors = if d.roles.third.is_some() { 3 } else { 2 };
    let mut specs: Vec<(&str, Vec<usize>, bool)> = vec![];
    match d.settings.model {
        MsaModel::Main => {
            specs.push(("operator", vec![0], false));
            specs.push(("part", vec![1], true));
            if factors == 3 {
                specs.push(("third", vec![2], false));
            }
        }
        MsaModel::Crossed | MsaModel::TwoFactorInteractions => {
            for mask in 1usize..(1 << factors) {
                if d.settings.model == MsaModel::TwoFactorInteractions && mask.count_ones() > 2 {
                    continue;
                }
                let indices = (0..factors)
                    .filter(|i| mask & (1 << i) != 0)
                    .collect::<Vec<_>>();
                let name = match mask {
                    1 => "operator",
                    2 => "part",
                    3 => "operator*part",
                    4 => "third",
                    5 => "operator*third",
                    6 => "part*third",
                    _ => "operator*part*third",
                };
                specs.push((name, indices, mask == 2));
            }
        }
        MsaModel::Nested => {
            specs.extend([
                ("operator", vec![0], false),
                ("part(operator)", vec![0, 1], true),
            ]);
            if factors == 3 {
                specs.push(("third(operator,part)", vec![0, 1, 2], false));
            }
        }
        MsaModel::CrossedThenNested => specs.extend([
            ("operator", vec![0], false),
            ("part", vec![1], true),
            ("operator*part", vec![0, 1], false),
            ("third(operator,part)", vec![0, 1, 2], false),
        ]),
        MsaModel::NestedThenCrossed => specs.extend([
            ("operator", vec![0], false),
            ("part(operator)", vec![0, 1], true),
            ("third", vec![2], false),
            ("operator*third", vec![0, 2], false),
            ("third*part(operator)", vec![0, 1, 2], false),
        ]),
    }
    let parts = rows.iter().map(|r| &r.part).collect::<BTreeSet<_>>();
    let ops = rows.iter().map(|r| &r.operator).collect::<BTreeSet<_>>();
    if parts.len() < 2 || ops.len() < 2 {
        return Err(invalid(
            "Gauge R&R requires at least two parts and operators",
        ));
    }
    if factors == 3 && rows.iter().map(|r| &r.third).collect::<BTreeSet<_>>().len() < 2 {
        return Err(invalid("Third factor requires at least two levels"));
    }
    let nested = matches!(
        d.settings.model,
        MsaModel::Nested | MsaModel::NestedThenCrossed
    );
    if nested {
        let mut parents: BTreeMap<&str, &str> = BTreeMap::new();
        for r in rows {
            if parents
                .insert(&r.part, &r.operator)
                .is_some_and(|p| p != r.operator)
            {
                return Err(invalid(
                    "Nested part IDs must identify unique parts within a single operator",
                ));
            }
        }
        for op in &ops {
            if rows
                .iter()
                .filter(|r| &r.operator == *op)
                .map(|r| &r.part)
                .collect::<BTreeSet<_>>()
                .len()
                < 2
            {
                return Err(invalid("Each operator requires at least two nested parts"));
            }
        }
    }
    if matches!(
        d.settings.model,
        MsaModel::CrossedThenNested | MsaModel::Nested
    ) && factors == 3
    {
        let mut parents: BTreeMap<&str, (&str, &str)> = BTreeMap::new();
        for r in rows {
            if parents
                .insert(&r.third, (&r.operator, &r.part))
                .is_some_and(|p| p != (&r.operator, &r.part))
            {
                return Err(invalid(
                    "Nested third IDs must have a unique operator/part parent",
                ));
            }
        }
    }
    let crossed = matches!(
        d.settings.model,
        MsaModel::Crossed | MsaModel::TwoFactorInteractions | MsaModel::Main
    );
    if crossed {
        let cells = rows
            .iter()
            .map(|r| {
                vec![
                    &r.operator,
                    &r.part,
                    if factors == 3 { &r.third } else { &r.operator },
                ]
            })
            .collect::<BTreeSet<_>>();
        let third = if factors == 3 {
            rows.iter().map(|r| &r.third).collect::<BTreeSet<_>>().len()
        } else {
            1
        };
        if cells.len() != parts.len() * ops.len() * third {
            return Err(invalid("Crossed models require every factor-level combination; unequal replication is supported by REML"));
        }
    }
    if d.settings.model == MsaModel::NestedThenCrossed {
        let third = rows.iter().map(|r| &r.third).collect::<BTreeSet<_>>().len();
        if rows
            .iter()
            .map(|r| (&r.part, &r.third))
            .collect::<BTreeSet<_>>()
            .len()
            != parts.len() * third
        {
            return Err(invalid(
                "Nested-then-crossed requires every nested part at every third-factor level",
            ));
        }
    }
    let mut cells: BTreeMap<(&str, &str, &str), usize> = BTreeMap::new();
    for r in rows {
        *cells.entry((&r.operator, &r.part, &r.third)).or_default() += 1;
    }
    if cells.values().all(|n| *n < 2) {
        return Err(invalid(
            "Replicates are required to identify repeatability separately from interactions",
        ));
    }
    Ok(specs
        .into_iter()
        .map(|(name, indices, part)| Effect {
            name: name.into(),
            part,
            keys: rows
                .iter()
                .map(|r| {
                    let levels = [&r.operator, &r.part, &r.third];
                    indices.iter().map(|i| levels[*i].clone()).collect()
                })
                .collect(),
        })
        .collect())
}

pub(crate) fn dispersion(d: &MsaDefinition, rows: &[MsaRow]) -> Result<MsaDispersion, AppError> {
    let mut groups: BTreeMap<(&str, &str, Option<&str>), Vec<f64>> = BTreeMap::new();
    for row in rows {
        groups
            .entry((
                &row.operator,
                &row.part,
                (d.study == MsaStudy::Expanded || d.roles.third.is_some())
                    .then_some(row.third.as_str()),
            ))
            .or_default()
            .push(row.y);
    }
    let mut subgroups = Vec::with_capacity(groups.len());
    for ((operator, part, third), values) in groups {
        let value = if values.len() < 2 {
            None
        } else {
            let value = match d.settings.chart_dispersion_type {
                MsaChartDispersionType::Range => {
                    values.iter().copied().fold(f64::NEG_INFINITY, f64::max)
                        - values.iter().copied().fold(f64::INFINITY, f64::min)
                }
                MsaChartDispersionType::StandardDeviation => variance(&values).sqrt(),
            };
            if !value.is_finite() {
                return Err(AppError::Stats("MSA dispersion numerical overflow".into()));
            }
            Some(value)
        };
        subgroups.push(MsaDispersionSubgroup {
            operator: operator.into(),
            part: part.into(),
            third: third.map(str::to_owned),
            count: values.len(),
            value,
            unavailable_reason: value.is_none().then(|| "singletonSubgroup".into()),
        });
    }
    let values = subgroups
        .iter()
        .filter_map(|group| group.value)
        .collect::<Vec<_>>();
    let average = (!values.is_empty()).then(|| mean(&values));
    if average.is_some_and(|value| !value.is_finite()) {
        return Err(AppError::Stats("MSA dispersion numerical overflow".into()));
    }
    Ok(MsaDispersion {
        chart_type: d.settings.chart_dispersion_type,
        average,
        subgroups,
    })
}

fn gauge(d: &MsaDefinition, rows: &[MsaRow], out: &mut MsaResponse) -> Result<(), AppError> {
    if d.settings.estimator == MsaEstimator::AverageRange {
        return average_range(d, rows, out);
    }
    if rows.len() > 500 {
        return Err(invalid(
            "Dense MSA mixed models currently support at most 500 retained observations",
        ));
    }
    let effects = effects(d, rows)?;
    out.dispersion = Some(dispersion(d, rows)?);
    let ys = rows.iter().map(|r| r.y).collect::<Vec<_>>();
    let scale = variance(&ys);
    if !scale.is_finite() || scale <= 0.0 {
        return Err(invalid("Gauge R&R requires nonzero finite total variation"));
    }
    let automatic_ems = d.settings.estimator == MsaEstimator::Auto && emp::ems_applicable(d, rows);
    let (estimates, iterations, score) =
        if d.settings.estimator == MsaEstimator::Ems || automatic_ems {
            (ems(d, rows)?, 0, 0.0)
        } else {
            reml(&effects, &ys, &d.settings)?
        };
    out.estimator = if d.settings.estimator == MsaEstimator::Ems || automatic_ems {
        "balancedEMS"
    } else {
        "boundedREML"
    }
    .into();
    out.iterations = iterations;
    out.convergence_score = Some(score);
    let total = estimates.iter().sum::<f64>();
    let part = effects
        .iter()
        .zip(&estimates)
        .filter(|(e, _)| e.part)
        .map(|(_, v)| v)
        .sum::<f64>();
    let repeatability = estimates[estimates.len() - 1];
    let reproducibility = (total - part - repeatability).max(0.0);
    let rr = repeatability + reproducibility;
    for (effect, v) in effects.iter().zip(&estimates) {
        component(out, &effect.name, *v, total, &d.settings);
    }
    for (name, v) in [
        ("repeatability", repeatability),
        ("reproducibility", reproducibility),
        ("gaugeRR", rr),
        ("partVariation", part),
        ("totalVariation", total),
    ] {
        component(out, name, v, total, &d.settings);
    }
    metric(
        out,
        "distinctCategories",
        ratio(part.sqrt(), rr.sqrt()).map(|r| (1.41 * r).floor()),
    );
    metric(
        out,
        "gaugeRRPercent",
        ratio(100.0 * rr.sqrt(), total.sqrt()),
    );
    metric(
        out,
        "gaugeRRTolerancePercent",
        d.settings
            .tolerance
            .and_then(|t| ratio(100.0 * d.settings.sigma_multiplier * rr.sqrt(), t)),
    );
    metric(
        out,
        "gaugeRRHistoricalPercent",
        d.settings
            .historical_sigma
            .and_then(|s| ratio(100.0 * rr.sqrt(), s)),
    );
    if d.settings.method == Some(MsaMethod::Emp) {
        out.points = rows
            .iter()
            .enumerate()
            .map(|(i, r)| MsaPoint {
                row_id: r.id.clone(),
                x: i as f64 + 1.0,
                y: r.y,
                group: r.operator.clone(),
                fitted: None,
                lower: None,
                upper: None,
            })
            .collect();
        out.warnings.push("randomEffectsNormalIndependent".into());
        out.warnings.push("empCoreScope".into());
        if automatic_ems && estimates.contains(&0.0) {
            out.warnings.push("empBoundaryComponents".into());
        }
        return Ok(());
    }
    let n = rows.len();
    let mut covariance = DMatrix::identity(n, n) * repeatability;
    let kernels = effects
        .iter()
        .map(|e| DMatrix::from_fn(n, n, |i, j| if e.keys[i] == e.keys[j] { 1.0 } else { 0.0 }))
        .collect::<Vec<_>>();
    for (kernel, v) in kernels.iter().zip(&estimates) {
        covariance += kernel * *v;
    }
    let factor = covariance.cholesky().ok_or_else(|| {
        AppError::Stats("Cannot compute gauge diagnostics from singular covariance".into())
    })?;
    let one = DVector::from_element(n, 1.0);
    let y = DVector::from_column_slice(&ys);
    let vi_one = factor.solve(&one);
    let center = one.dot(&factor.solve(&y)) / one.dot(&vi_one);
    let score = factor.solve(&(y - DVector::from_element(n, center)));
    let mut fitted = DVector::from_element(n, center);
    for (kernel, v) in kernels.iter().zip(&estimates) {
        fitted += kernel * &score * *v;
    }
    out.points = rows
        .iter()
        .enumerate()
        .map(|(i, r)| MsaPoint {
            row_id: r.id.clone(),
            x: i as f64 + 1.0,
            y: r.y,
            group: r.operator.clone(),
            fitted: Some(fitted[i]),
            lower: None,
            upper: None,
        })
        .collect();
    out.points
        .extend(rows.iter().enumerate().map(|(i, r)| MsaPoint {
            row_id: r.id.clone(),
            x: fitted[i],
            y: r.y - fitted[i],
            group: "residuals".into(),
            fitted: Some(0.0),
            lower: None,
            upper: None,
        }));
    out.warnings.push("randomEffectsNormalIndependent".into());
    out.warnings
        .push("varianceComponentIntervalsNotImplemented".into());
    if d.study == MsaStudy::Destructive {
        out.warnings
            .push("destructiveReplicatesMustBeHomogeneousSubsamples".into());
    }
    Ok(())
}

fn range_invalid() -> AppError {
    invalid("msa.rangeRequiresBalancedCrossed: Range requires complete balanced two-factor crossed repeats without missing observations; switch to Standard Deviation for nested, expanded, incomplete or unbalanced designs")
}

// Normal-range moments, independently integrated from the joint normal min/max
// density to avoid rounding/typographical errors in published five-place tables.
// Gruska/MSA-workgroup: d2*(g,m)^2=d2(m)^2+Var(W_m)/g. See docs/msa.md.
fn range_constant(groups: usize, size: usize) -> Result<f64, AppError> {
    if groups == 0 {
        return Err(invalid("Range estimation requires at least one subgroup"));
    }
    let (d2, var) = normal_range_moments(size)?;
    Ok((d2 * d2 + var / groups as f64).sqrt())
}

fn normal_range_moments(size: usize) -> Result<(f64, f64), AppError> {
    const MOMENTS: [(f64, f64); 19] = [
        (1.128379167096, 0.726760455264),
        (1.692568750643, 0.789197711231),
        (2.058750746008, 0.774062473757),
        (2.325928947281, 0.746637600933),
        (2.534412721223, 0.719171309229),
        (2.704356751214, 0.694231131308),
        (2.847200612091, 0.672123671653),
        (2.970026324418, 0.652596215141),
        (3.077505461670, 0.635289776156),
        (3.172872703816, 0.619864311731),
        (3.258455279744, 0.606028527721),
        (3.335980354098, 0.593541124401),
        (3.406763108200, 0.582204244455),
        (3.471826889882, 0.571855726450),
        (3.531982786110, 0.562362142561),
        (3.587883961765, 0.553613057213),
        (3.640063757937, 0.545516448692),
        (3.688963023208, 0.537995104267),
        (3.734950119597, 0.530983790419),
    ];
    if !(2..=20).contains(&size) {
        return Err(invalid("msa.rangeConstantsUnsupported: Average-and-Range supports 2–20 parts, operators and trials; switch to Standard Deviation for larger designs"));
    }
    // Two- and three-observation moments have exact analytic values.
    let (d2, var) = if size == 2 {
        (
            2.0 / std::f64::consts::PI.sqrt(),
            2.0 - 4.0 / std::f64::consts::PI,
        )
    } else if size == 3 {
        let pi = std::f64::consts::PI;
        (3.0 / pi.sqrt(), 2.0 + (3.0 * 3.0_f64.sqrt() - 9.0) / pi)
    } else {
        MOMENTS[size - 2]
    };
    Ok((d2, var))
}

fn data_range(values: &[f64]) -> f64 {
    values.iter().copied().fold(f64::NEG_INFINITY, f64::max)
        - values.iter().copied().fold(f64::INFINITY, f64::min)
}

fn average_range(
    d: &MsaDefinition,
    rows: &[MsaRow],
    out: &mut MsaResponse,
) -> Result<(), AppError> {
    let mut cells: BTreeMap<(&str, &str), Vec<f64>> = BTreeMap::new();
    let mut ops: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
    let mut parts: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
    for r in rows {
        if r.part.is_empty() || r.operator.is_empty() || !r.third.is_empty() {
            return Err(range_invalid());
        }
        cells.entry((&r.operator, &r.part)).or_default().push(r.y);
        ops.entry(&r.operator).or_default().push(r.y);
        parts.entry(&r.part).or_default().push(r.y);
    }
    let repeats = cells.values().next().map(Vec::len).unwrap_or(0);
    if parts.len() < 2
        || ops.len() < 2
        || repeats < 2
        || cells.len() != parts.len() * ops.len()
        || cells.values().any(|v| v.len() != repeats)
    {
        return Err(range_invalid());
    }
    let ev = mean(&cells.values().map(|v| data_range(v)).collect::<Vec<_>>())
        / range_constant(cells.len(), repeats)?;
    let operator_range = data_range(&ops.values().map(|v| mean(v)).collect::<Vec<_>>());
    let av2 = ((operator_range / range_constant(1, ops.len())?).powi(2)
        - ev.powi(2) / (parts.len() * repeats) as f64)
        .max(0.0);
    let pv = data_range(&parts.values().map(|v| mean(v)).collect::<Vec<_>>())
        / range_constant(1, parts.len())?;
    let rr = ev * ev + av2;
    let total = rr + pv * pv;
    out.estimator = "averageRange".into();
    out.dispersion = Some(dispersion(d, rows)?);
    for (name, value) in [
        ("operator", av2),
        ("repeatability", ev * ev),
        ("reproducibility", av2),
        ("gaugeRR", rr),
        ("partVariation", pv * pv),
        ("totalVariation", total),
    ] {
        component(out, name, value, total, &d.settings);
    }
    metric(
        out,
        "distinctCategories",
        ratio(pv, rr.sqrt()).map(|v| (1.41 * v).floor()),
    );
    metric(
        out,
        "gaugeRRPercent",
        ratio(100.0 * rr.sqrt(), total.sqrt()),
    );
    metric(
        out,
        "gaugeRRTolerancePercent",
        d.settings
            .tolerance
            .and_then(|v| ratio(100.0 * d.settings.sigma_multiplier * rr.sqrt(), v)),
    );
    metric(
        out,
        "gaugeRRHistoricalPercent",
        d.settings
            .historical_sigma
            .and_then(|v| ratio(100.0 * rr.sqrt(), v)),
    );
    out.points = rows
        .iter()
        .enumerate()
        .map(|(i, r)| MsaPoint {
            row_id: r.id.clone(),
            x: i as f64 + 1.0,
            y: r.y,
            group: r.operator.clone(),
            fitted: None,
            lower: None,
            upper: None,
        })
        .collect();
    out.warnings.push("averageRangeConvention".into());
    Ok(())
}

fn component(out: &mut MsaResponse, name: &str, v: f64, total: f64, s: &MsaSettings) {
    out.components.push(variance_component(name, v, total, s));
}

fn variance_component(name: &str, v: f64, total: f64, s: &MsaSettings) -> MsaComponent {
    MsaComponent {
        source: name.into(),
        variance: v,
        standard_deviation: v.sqrt(),
        study_variation: s.sigma_multiplier * v.sqrt(),
        contribution_percent: ratio(100.0 * v, total),
        study_percent: ratio(100.0 * v.sqrt(), total.sqrt()),
        tolerance_percent: s
            .tolerance
            .and_then(|t| ratio(100.0 * s.sigma_multiplier * v.sqrt(), t)),
        boundary: v == 0.0,
    }
}

fn ems(d: &MsaDefinition, rows: &[MsaRow]) -> Result<Vec<f64>, AppError> {
    if d.settings.method == Some(MsaMethod::Emp) && d.roles.operator.is_none() {
        return emp::one_factor_ems(rows);
    }
    // Nested EMS depends on differences; retain their precision at large origins.
    let origin = if d.settings.model == MsaModel::Nested {
        rows.first().ok_or_else(|| invalid("Nested EMS requires observations"))?.y
    } else {
        0.0
    };
    let mut cells: BTreeMap<(&str, &str), Vec<f64>> = BTreeMap::new();
    for r in rows {
        cells.entry((&r.operator, &r.part)).or_default().push(r.y - origin);
    }
    let repeats = cells.values().next().map(Vec::len).unwrap_or(0);
    if repeats < 2 || cells.values().any(|v| v.len() != repeats) {
        return Err(invalid("EMS requires balanced replication"));
    }
    let mut operators: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
    let mut parts: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
    for r in rows {
        operators.entry(&r.operator).or_default().push(r.y - origin);
        parts.entry(&r.part).or_default().push(r.y - origin);
    }
    let a = operators.len() as f64;
    let ys = rows.iter().map(|r| r.y - origin).collect::<Vec<_>>();
    let grand = mean(&ys);
    let within = cells
        .values()
        .map(|v| v.iter().map(|y| (y - mean(v)).powi(2)).sum::<f64>())
        .sum::<f64>()
        / (cells.len() * (repeats - 1)) as f64;
    let result = if d.settings.model == MsaModel::Nested {
        let b = cells.len() as f64 / a;
        if operators.values().any(|v| v.len() != b as usize * repeats) {
            return Err(invalid(
                "Nested EMS requires equal part counts per operator",
            ));
        }
        let ms_part = cells
            .iter()
            .map(|((op, _), v)| repeats as f64 * (mean(v) - mean(&operators[op])).powi(2))
            .sum::<f64>()
            / (a * (b - 1.0));
        let ms_op = operators
            .values()
            .map(|v| v.len() as f64 * (mean(v) - grand).powi(2))
            .sum::<f64>()
            / (a - 1.0);
        vec![
            (ms_op - ms_part) / (b * repeats as f64),
            (ms_part - within) / repeats as f64,
            within,
        ]
    } else {
        let b = parts.len() as f64;
        let ms_op = operators
            .values()
            .map(|v| v.len() as f64 * (mean(v) - grand).powi(2))
            .sum::<f64>()
            / (a - 1.0);
        let ms_part = parts
            .values()
            .map(|v| v.len() as f64 * (mean(v) - grand).powi(2))
            .sum::<f64>()
            / (b - 1.0);
        let ms_interaction = cells
            .iter()
            .map(|((op, p), v)| {
                repeats as f64 * (mean(v) - mean(&operators[op]) - mean(&parts[p]) + grand).powi(2)
            })
            .sum::<f64>()
            / ((a - 1.0) * (b - 1.0));
        vec![
            (ms_op - ms_interaction) / (b * repeats as f64),
            (ms_part - ms_interaction) / (a * repeats as f64),
            (ms_interaction - within) / repeats as f64,
            within,
        ]
    };
    if d.settings.method == Some(MsaMethod::Emp) && result.iter().all(|v| v.is_finite()) {
        return Ok(result.into_iter().map(|v| v.max(0.0)).collect());
    }
    if result.iter().any(|v| *v < 0.0 || !v.is_finite()) {
        return Err(AppError::Stats("Negative EMS component; explicitly select bounded REML (no silent estimator replacement)".into()));
    }
    Ok(result)
}

struct RemlEvaluation {
    objective: f64,
    score: DVector<f64>,
    information: DMatrix<f64>,
}

fn evaluate(
    kernels: &[DMatrix<f64>],
    y: &DVector<f64>,
    v: &DVector<f64>,
) -> Result<RemlEvaluation, AppError> {
    let n = y.len();
    let mut covariance = DMatrix::zeros(n, n);
    for (kernel, var) in kernels.iter().zip(v.iter()) {
        covariance += kernel * *var;
    }
    let factor = covariance
        .cholesky()
        .ok_or_else(|| AppError::Stats("Singular REML covariance".into()))?;
    let logdet = 2.0 * factor.l().diagonal().iter().map(|x| x.ln()).sum::<f64>();
    let inverse = factor.inverse();
    let one = DVector::from_element(n, 1.0);
    let vi_one = &inverse * &one;
    let fixed = one.dot(&vi_one);
    let p = inverse - (&vi_one * vi_one.transpose()) / fixed;
    let py = &p * y;
    let objective = 0.5 * (logdet + fixed.ln() + y.dot(&py));
    let pk = kernels.iter().map(|k| &p * k).collect::<Vec<_>>();
    let score = DVector::from_iterator(
        kernels.len(),
        kernels
            .iter()
            .zip(&pk)
            .map(|(k, pk)| 0.5 * (py.dot(&(k * &py)) - pk.trace())),
    );
    let information = DMatrix::from_fn(kernels.len(), kernels.len(), |i, j| {
        0.5 * (&pk[i] * &pk[j]).trace()
    });
    if !objective.is_finite() || score.iter().any(|s| !s.is_finite()) {
        return Err(AppError::Stats("REML numerical overflow".into()));
    }
    Ok(RemlEvaluation {
        objective,
        score,
        information,
    })
}

fn reml(
    effects: &[Effect],
    values: &[f64],
    s: &MsaSettings,
) -> Result<(Vec<f64>, usize, f64), AppError> {
    let n = values.len();
    let scale = variance(values);
    let m = mean(values);
    let y = DVector::from_iterator(n, values.iter().map(|v| (v - m) / scale.sqrt()));
    let mut kernels = effects
        .iter()
        .map(|e| DMatrix::from_fn(n, n, |i, j| if e.keys[i] == e.keys[j] { 1.0 } else { 0.0 }))
        .collect::<Vec<_>>();
    kernels.push(DMatrix::identity(n, n));
    // Covariance kernels must be identifiable after removing the fixed intercept.
    let centering = DMatrix::identity(n, n) - DMatrix::from_element(n, n, 1.0 / n as f64);
    let centered = kernels
        .iter()
        .map(|k| &centering * k * &centering)
        .collect::<Vec<_>>();
    let gram = DMatrix::from_fn(kernels.len(), kernels.len(), |i, j| {
        centered[i].component_mul(&centered[j]).sum()
    });
    if gram.cholesky().is_none() {
        return Err(invalid("MSA variance components are confounded"));
    }
    let count = kernels.len();
    let mut v = DVector::from_element(count, 1.0 / count as f64);
    let floor = 1e-10;
    for iteration in 0..s.max_iterations {
        let current = evaluate(&kernels, &y, &v)?;
        let kkt = (0..count)
            .map(|i| {
                let score = if v[i] <= floor && current.score[i] < 0.0 {
                    0.0
                } else {
                    current.score[i]
                };
                score.abs() / current.information[(i, i)].sqrt().max(1.0)
            })
            .fold(0.0, f64::max);
        if kkt <= s.convergence_limit {
            return Ok((v.iter().map(|x| x * scale).collect(), iteration, kkt));
        }
        let active = (0..count)
            .filter(|i| v[*i] > floor || current.score[*i] > 0.0)
            .collect::<Vec<_>>();
        let info = DMatrix::from_fn(active.len(), active.len(), |i, j| {
            current.information[(active[i], active[j])]
        });
        let score = DVector::from_iterator(active.len(), active.iter().map(|i| current.score[*i]));
        let step = info
            .lu()
            .solve(&score)
            .ok_or_else(|| AppError::Stats("Singular REML information".into()))?;
        let mut accepted = false;
        let mut alpha = 1.0;
        for _ in 0..40 {
            let mut candidate = v.clone();
            for (i, idx) in active.iter().enumerate() {
                candidate[*idx] =
                    (v[*idx] + alpha * step[i]).max(if *idx == count - 1 { floor } else { 0.0 });
            }
            if let Ok(next) = evaluate(&kernels, &y, &candidate) {
                if next.objective < current.objective
                    || (next.objective - current.objective).abs() < 1e-12
                        && (candidate.clone() - &v).norm() < s.convergence_limit
                {
                    v = candidate;
                    accepted = true;
                    break;
                }
            }
            alpha *= 0.5;
        }
        if !accepted {
            return Err(AppError::Stats(format!("Bounded REML failed line search; convergence score {kkt}. No ANOVA fallback performed")));
        }
    }
    Err(AppError::Stats(format!(
        "Bounded REML did not converge within {} iterations; no ANOVA fallback performed",
        s.max_iterations
    )))
}
