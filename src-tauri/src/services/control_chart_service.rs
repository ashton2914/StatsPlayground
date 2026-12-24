use std::collections::BTreeSet;

use statrs::function::gamma::ln_gamma;

use crate::engine::duckdb_engine::{is_numeric_type, DuckDbEngine, NATURAL_ORDER_SQL};
use crate::error::AppError;
use crate::models::control_chart::*;
use crate::state::AppState;

#[path = "control_chart_rules.rs"]
mod imr_rules;
use imr_rules::evaluate_imr_rules;
#[path = "control_chart_diagnostics.rs"]
mod spc_diagnostics;

fn invalid(message: impl Into<String>) -> AppError {
    AppError::InvalidParam(message.into())
}

pub(crate) fn validate_definition(d: &ControlChartDefinition) -> Result<(), AppError> {
    use ControlChartType::*;
    if d.imr.is_some() && (d.chart_type != Imr || d.spc.is_some()) {
        return Err(invalid(
            "Legacy I-MR settings cannot conflict with chart-wide settings",
        ));
    }
    if let Some(s) = d.imr.as_ref().or(d.spc.as_ref()) {
        if s.rules
            .iter()
            .any(|r| !eligible_rules(d.chart_type).contains(r))
            || (d.chart_type != Imr && (s.lsl.is_some() || s.usl.is_some()))
            || s.rules.iter().collect::<BTreeSet<_>>().len() != s.rules.len()
            || [&s.measurement, &s.units, &s.source]
                .iter()
                .any(|v| v.chars().count() > 256)
            || s.lsl.is_some_and(|v| !v.is_finite())
            || s.usl.is_some_and(|v| !v.is_finite())
            || s.lsl.zip(s.usl).is_some_and(|(lo, hi)| lo >= hi)
            || s.metadata.len() > 6
            || s.metadata
                .iter()
                .map(|f| &f.name)
                .collect::<BTreeSet<_>>()
                .len()
                != s.metadata.len()
            || s.metadata.iter().any(|f| {
                f.name.trim().is_empty()
                    || f.name.chars().count() > 256
                    || !matches!(f.field_type.as_str(), "continuous" | "nominal" | "ordinal")
            })
        {
            return Err(invalid(
                "Invalid or unsupported chart rules, context, metadata or specification limits",
            ));
        }

        fn eligible_rules(chart_type: ControlChartType) -> &'static [SpcRule] {
            use ControlChartType::*;
            use SpcRule::*;
            match chart_type {
                Imr | XbarR | XbarS => &[
                    Beyond3,
                    Run9,
                    Trend6,
                    Alternating14,
                    TwoOfThree2,
                    FourOfFive1,
                    Within15,
                    Outside8,
                    Run8,
                ],
                Run => &[Run9, Trend6, Alternating14, Run8],
                P | Np | C | U => &[Beyond3, Trend6, Alternating14],
                Ewma | Cusum => &[],
            }
        }
    }
    let positive = |v: f64| v.is_finite() && v > 0.0;
    let valid_memory = match (&d.chart_type, &d.memory) {
        (
            Ewma,
            Some(MemoryChartSettings::Ewma {
                target_mean,
                sigma,
                lambda,
                limit_multiplier,
            }),
        ) => {
            target_mean.is_finite()
                && positive(*sigma)
                && positive(*lambda)
                && *lambda <= 1.0
                && positive(*limit_multiplier)
        }
        (
            Cusum,
            Some(MemoryChartSettings::Cusum {
                target_mean,
                sigma,
                reference_value,
                decision_interval,
            }),
        ) => {
            target_mean.is_finite()
                && positive(*sigma)
                && positive(*reference_value)
                && positive(*decision_interval)
        }
        (Ewma | Cusum, _) => false,
        (_, None) => true,
        _ => false,
    };
    if !valid_memory {
        return Err(invalid("EWMA/CUSUM require matching historical settings: finite target mean, positive sigma and method parameters; EWMA lambda must be at most 1"));
    }
    if d.kind != "controlChart" || !d.sample_size.is_finite() || d.sample_size <= 0.0 {
        return Err(invalid("Invalid control-chart identity or sample size"));
    }
    let grouped = matches!(d.chart_type, XbarR | XbarS);
    let denominator = matches!(d.chart_type, P | Np | U);
    if grouped != d.subgroup.is_some() || (!denominator && d.sample_size_column.is_some()) {
        return Err(invalid(
            "X-bar charts require a subgroup; sample size columns are only valid for P, NP and U",
        ));
    }
    let mut names = BTreeSet::new();
    for (field, numeric) in [
        (Some(&d.response), true),
        (d.subgroup.as_ref(), false),
        (d.order.as_ref(), true),
        (d.sample_size_column.as_ref(), true),
    ] {
        if let Some(f) = field {
            if f.name.trim().is_empty()
                || !names.insert(&f.name)
                || !matches!(f.field_type.as_str(), "continuous" | "nominal" | "ordinal")
                || (numeric && f.field_type != "continuous")
            {
                return Err(invalid("Control-chart roles must be distinct, valid columns; measurements, order and sample sizes must be numeric"));
            }
        }
    }
    if matches!(d.chart_type, P | Np)
        && d.sample_size_column.is_none()
        && (d.sample_size.fract() != 0.0 || d.sample_size > 9_007_199_254_740_991.0)
    {
        return Err(invalid(
            "Binomial sample sizes must be positive safe integers",
        ));
    }
    Ok(())
}

pub struct ControlChartService<'a> {
    state: &'a AppState,
}

impl<'a> ControlChartService<'a> {
    pub fn new(state: &'a AppState) -> Self {
        Self { state }
    }

    pub fn run(&self, request: ControlChartRequest) -> Result<ControlChartResponse, AppError> {
        validate_definition(&request.definition)?;
        if request.analysis_kind != "controlChart"
            || request.analysis_id.trim().is_empty()
            || request.dataset_id.trim().is_empty()
            || request.config_revision == 0
            || request.request_fingerprint.is_empty()
        {
            return Err(invalid("Invalid control-chart request identity"));
        }
        let rows = {
            let db = self
                .state
                .db
                .lock()
                .map_err(|e| AppError::Database(e.to_string()))?;
            if db.get_dataset_generation(&request.dataset_id)? != request.generation {
                return Err(invalid("Stale dataset generation"));
            }
            read_rows(&db, &request)?
        };
        compute(&request, &rows)
    }

    pub fn inspect(
        &self,
        request: ControlChartRequest,
        row_ids: Vec<String>,
    ) -> Result<ControlChartInspection, AppError> {
        if request.definition.chart_type != ControlChartType::Imr || row_ids.len() > 2 {
            return Err(invalid("Invalid I-MR inspection request"));
        }
        self.inspect_rows(request, row_ids)
    }

    pub fn inspect_selection(
        &self,
        request: ControlChartRequest,
        selection: ControlChartSelection,
    ) -> Result<ControlChartInspection, AppError> {
        validate_definition(&request.definition)?;
        let (row_ids, total) = {
            let db = self
                .state
                .db
                .lock()
                .map_err(|e| AppError::Database(e.to_string()))?;
            if db.get_dataset_generation(&request.dataset_id)? != request.generation {
                return Err(invalid("Stale dataset generation"));
            }
            let data = read_rows(&db, &request)?;
            let output = compute(&request, &data)?;
            let point = output
                .charts
                .iter()
                .find(|c| c.code == selection.code)
                .and_then(|c| c.points.get(selection.index))
                .ok_or_else(|| invalid("Selected chart point is unavailable"))?;
            if selection.offset >= point.row_ids.len() {
                return Err(invalid("Selected source-row page is unavailable"));
            }
            (
                point
                    .row_ids
                    .iter()
                    .skip(selection.offset)
                    .take(25)
                    .cloned()
                    .collect(),
                point.row_ids.len(),
            )
        };
        let mut output = self.inspect_rows(request, row_ids)?;
        output.selection = Some(selection);
        output.total_rows = Some(total);
        Ok(output)
    }

    fn inspect_rows(
        &self,
        request: ControlChartRequest,
        row_ids: Vec<String>,
    ) -> Result<ControlChartInspection, AppError> {
        validate_definition(&request.definition)?;
        if request.analysis_kind != "controlChart"
            || request.analysis_id.trim().is_empty()
            || request.dataset_id.trim().is_empty()
            || request.config_revision == 0
            || request.request_fingerprint.is_empty()
            || row_ids.is_empty()
            || row_ids.len() > 25
        {
            return Err(invalid("Invalid chart inspection request"));
        }
        let db = self
            .state
            .db
            .lock()
            .map_err(|e| AppError::Database(e.to_string()))?;
        if db.get_dataset_generation(&request.dataset_id)? != request.generation {
            return Err(invalid("Stale dataset generation"));
        }
        let descriptors = db.get_table_column_descriptors(&request.dataset_id)?;
        let mut fields = vec![&request.definition.response];
        fields.extend(request.definition.subgroup.iter());
        fields.extend(request.definition.order.iter());
        fields.extend(
            request
                .definition
                .imr
                .as_ref()
                .or(request.definition.spc.as_ref())
                .into_iter()
                .flat_map(|s| &s.metadata),
        );
        let mut seen = BTreeSet::new();
        fields.retain(|f| seen.insert(&f.name));
        for f in &fields {
            if !descriptors.iter().any(|c| {
                c.name == f.name && f.column_id.as_ref().is_none_or(|id| id == &c.column_id)
            }) {
                return Err(invalid("Invalid or stale inspection column"));
            }
        }
        let columns = fields
            .iter()
            .map(|f| {
                format!(
                    "LEFT(CAST({} AS VARCHAR), 257)",
                    DuckDbEngine::quote_identifier(&f.name)
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        let table =
            DuckDbEngine::quote_identifier(&DuckDbEngine::internal_table_name(&request.dataset_id));
        let mut statement = db
            .conn()
            .prepare(&format!("SELECT {columns} FROM {table} WHERE _row_id = ?"))?;
        let mut rows = Vec::new();
        for row_id in row_ids {
            let id = row_id
                .parse::<i64>()
                .map_err(|_| invalid("Invalid row identity"))?;
            if id < 0 || id.to_string() != row_id {
                return Err(invalid("Invalid row identity"));
            }
            let mut query = statement.query(duckdb::params![id])?;
            let row = query
                .next()?
                .ok_or_else(|| invalid("Source row is no longer available"))?;
            let mut values = Vec::new();
            for (index, field) in fields.iter().enumerate() {
                let value: Option<String> = row.get(index)?;
                let truncated = value.as_ref().is_some_and(|v| v.chars().count() > 256);
                values.push(ControlChartInspectionValue {
                    column: field.name.clone(),
                    value: value.map(|v| v.chars().take(256).collect()),
                    truncated,
                });
            }
            rows.push(ControlChartInspectionRow { row_id, values });
        }
        Ok(ControlChartInspection {
            request,
            rows,
            selection: None,
            total_rows: None,
        })
    }
}

#[derive(Debug)]
pub(crate) struct Observation {
    pub(crate) id: String,
    pub(crate) value: f64,
    pub(crate) subgroup: Option<String>,
    pub(crate) size: f64,
}

fn read_rows(
    db: &DuckDbEngine,
    request: &ControlChartRequest,
) -> Result<Vec<Observation>, AppError> {
    let d = &request.definition;
    let columns = db.get_user_columns(&request.dataset_id)?;
    let descriptors = db.get_table_column_descriptors(&request.dataset_id)?;
    for f in d
        .imr
        .as_ref()
        .or(d.spc.as_ref())
        .into_iter()
        .flat_map(|s| &s.metadata)
    {
        if !descriptors
            .iter()
            .any(|c| c.name == f.name && f.column_id.as_ref().is_none_or(|id| id == &c.column_id))
        {
            return Err(invalid("Invalid or stale metadata column"));
        }
    }
    for (field, numeric) in [
        (Some(&d.response), true),
        (d.subgroup.as_ref(), false),
        (d.order.as_ref(), true),
        (d.sample_size_column.as_ref(), true),
    ] {
        if let Some(f) = field {
            let ty = columns
                .iter()
                .find(|(name, _)| name == &f.name)
                .ok_or_else(|| invalid(format!("Unknown column: {}", f.name)))?;
            if (numeric && !is_numeric_type(&ty.1))
                || f.column_id.as_ref().is_some_and(|id| {
                    !descriptors
                        .iter()
                        .any(|c| c.column_id == *id && c.name == f.name)
                })
            {
                return Err(invalid(format!(
                    "Invalid or stale column identity/type: {}",
                    f.name
                )));
            }
        }
    }
    let numeric = |f: &ControlChartField| {
        format!(
            "CAST({} AS DOUBLE)",
            DuckDbEngine::quote_identifier(&f.name)
        )
    };
    let value = numeric(&d.response);
    let group = d
        .subgroup
        .as_ref()
        .map(|f| {
            format!(
                "CAST({} AS VARCHAR)",
                DuckDbEngine::quote_identifier(&f.name)
            )
        })
        .unwrap_or_else(|| "NULL".into());
    let size = d
        .sample_size_column
        .as_ref()
        .map(&numeric)
        .unwrap_or_else(|| "NULL".into());
    let order = d
        .order
        .as_ref()
        .map(&numeric)
        .unwrap_or_else(|| "NULL".into());
    let ordering = d
        .order
        .as_ref()
        .map(|f| format!("{}, ", DuckDbEngine::quote_identifier(&f.name)))
        .unwrap_or_default();
    let table =
        DuckDbEngine::quote_identifier(&DuckDbEngine::internal_table_name(&request.dataset_id));
    // Interpolate only schema-validated, quoted identifiers. No user values enter SQL.
    let sql = format!("SELECT _row_id, {value}, {group}, {size}, {order} FROM {table} ORDER BY {ordering}{NATURAL_ORDER_SQL}, _row_id LIMIT 100001");
    let mut statement = db.conn().prepare(&sql)?;
    let mut query = statement.query([])?;
    let mut rows = Vec::new();
    while let Some(row) = query.next()? {
        let id = row.get::<_, i64>(0)?.to_string();
        let value: Option<f64> = row.get(1)?;
        let subgroup: Option<String> = row.get(2)?;
        let size: Option<f64> = row.get(3)?;
        let order: Option<f64> = row.get(4)?;
        if value.is_none_or(|v| !v.is_finite())
            || (d.subgroup.is_some() && subgroup.as_ref().is_none_or(|s| s.trim().is_empty()))
            || (d.sample_size_column.is_some() && size.is_none_or(|v| !v.is_finite()))
            || (d.order.is_some() && order.is_none_or(|v| !v.is_finite()))
        {
            return Err(invalid(format!("Row {id}: resolve missing/non-finite role values before calculating; rows are not silently excluded")));
        }
        rows.push(Observation {
            id,
            value: value.ok_or_else(|| invalid("Missing measurement"))?,
            subgroup,
            size: size.unwrap_or(d.sample_size),
        });
    }
    if rows.len() > 100_000 {
        return Err(invalid(
            "Control charts support at most 100000 observations",
        ));
    }
    Ok(rows)
}

fn mean(values: &[f64]) -> f64 {
    if let Some(&first) = values
        .first()
        .filter(|first| values.iter().all(|v| v == *first))
    {
        return first;
    }
    values.iter().sum::<f64>() / values.len() as f64
}

fn point(
    label: String,
    rows: &[&Observation],
    value: f64,
    center: f64,
    limits: Option<(f64, f64)>,
) -> ControlChartPoint {
    ControlChartPoint {
        label,
        row_ids: rows.iter().map(|r| r.id.clone()).collect(),
        value,
        center,
        lower: limits.map(|v| v.0),
        upper: limits.map(|v| v.1),
        count: rows.len(),
        beyond_limits: limits.is_some_and(|(lo, hi)| value < lo || value > hi),
        sample_size: None,
        source_count: None,
        standardized_value: None,
    }
}

fn series(code: &str, points: Vec<ControlChartPoint>) -> ControlChartSeries {
    ControlChartSeries {
        code: code.into(),
        points,
    }
}

pub(crate) fn compute(
    request: &ControlChartRequest,
    rows: &[Observation],
) -> Result<ControlChartResponse, AppError> {
    use ControlChartType::*;
    let d = &request.definition;
    let memory_chart = matches!(d.chart_type, Ewma | Cusum);
    if rows.is_empty() || (!memory_chart && rows.len() < 2) {
        return Err(invalid(
            "At least two observations are required, or one for historical EWMA/CUSUM",
        ));
    }
    if rows
        .iter()
        .any(|r| !r.value.is_finite() || !r.size.is_finite() || r.size <= 0.0)
    {
        return Err(invalid(
            "Measurements and sample sizes must be finite; sample sizes must be positive",
        ));
    }
    let mut warnings = vec![if memory_chart {
        "historicalBaseline".into()
    } else {
        "phaseI".into()
    }];
    if matches!(d.chart_type, Imr | XbarR | XbarS) {
        warnings.push("measurementAssumptions".into());
    }
    let values = rows.iter().map(|r| r.value).collect::<Vec<_>>();
    let charts = match d.chart_type {
        Ewma | Cusum => {
            warnings.push("memoryAssumptions".into());
            if matches!(d.chart_type, Ewma) {
                warnings.push("ewmaStartup".into());
            }
            memory_charts(d, rows)?
        }
        Run => {
            let mut sorted = values.clone();
            sorted.sort_by(f64::total_cmp);
            let n = sorted.len();
            let median = if n % 2 == 0 {
                sorted[n / 2 - 1] / 2.0 + sorted[n / 2] / 2.0
            } else {
                sorted[n / 2]
            };
            warnings.push(
                if d.spc.as_ref().is_some_and(|s| !s.rules.is_empty()) {
                    "runPatterns"
                } else {
                    "runMedianOnly"
                }
                .into(),
            );
            vec![series(
                "run",
                rows.iter()
                    .map(|r| point(r.id.clone(), &[r], r.value, median, None))
                    .collect(),
            )]
        }
        Imr => {
            let center = mean(&values);
            let ranges = values
                .windows(2)
                .map(|w| (w[1] - w[0]).abs())
                .collect::<Vec<_>>();
            let mr = mean(&ranges);
            let sigma = mr / 1.128;
            vec![
                series(
                    "individuals",
                    rows.iter()
                        .map(|r| {
                            point(
                                r.id.clone(),
                                &[r],
                                r.value,
                                center,
                                Some((center - 3.0 * sigma, center + 3.0 * sigma)),
                            )
                        })
                        .collect(),
                ),
                series(
                    "movingRange",
                    ranges
                        .iter()
                        .enumerate()
                        .map(|(i, v)| {
                            point(
                                rows[i + 1].id.clone(),
                                &[&rows[i], &rows[i + 1]],
                                *v,
                                mr,
                                Some((0.0, 3.267 * mr)),
                            )
                        })
                        .collect(),
                ),
            ]
        }
        XbarR | XbarS => {
            let mut groups: Vec<(String, Vec<&Observation>)> = Vec::new();
            let mut seen = BTreeSet::new();
            for r in rows {
                let id = r
                    .subgroup
                    .as_ref()
                    .ok_or_else(|| invalid("A subgroup is required for every observation"))?;
                if groups.last().is_none_or(|(last, _)| last != id) {
                    if !seen.insert(id.clone()) {
                        return Err(invalid("Subgroup IDs must form contiguous blocks; a closed subgroup cannot reappear"));
                    }
                    groups.push((id.clone(), Vec::new()));
                }
                if let Some((_, group)) = groups.last_mut() {
                    group.push(r);
                }
            }
            let n = groups[0].1.len();
            if groups.len() < 2 || n < 2 || groups.iter().any(|(_, g)| g.len() != n) {
                return Err(invalid("X-bar charts require at least two equal-sized subgroups with at least two observations each"));
            }
            let means = groups
                .iter()
                .map(|(_, g)| mean(&g.iter().map(|r| r.value).collect::<Vec<_>>()))
                .collect::<Vec<_>>();
            let dispersions = groups
                .iter()
                .zip(&means)
                .map(|((_, g), m)| {
                    if d.chart_type == XbarR {
                        g.iter().map(|r| r.value).fold(f64::NEG_INFINITY, f64::max)
                            - g.iter().map(|r| r.value).fold(f64::INFINITY, f64::min)
                    } else {
                        (g.iter().map(|r| (r.value - m).powi(2)).sum::<f64>() / (n - 1) as f64)
                            .sqrt()
                    }
                })
                .collect::<Vec<_>>();
            let center = mean(&means);
            let dispersion = mean(&dispersions);
            let (a, low, high) = if d.chart_type == XbarR {
                range_factors(n)?
            } else {
                sd_factors(n)
            };
            vec![
                series(
                    "xbar",
                    groups
                        .iter()
                        .zip(&means)
                        .map(|((label, g), v)| {
                            point(
                                label.clone(),
                                g,
                                *v,
                                center,
                                Some((center - a * dispersion, center + a * dispersion)),
                            )
                        })
                        .collect(),
                ),
                series(
                    if d.chart_type == XbarR {
                        "range"
                    } else {
                        "standardDeviation"
                    },
                    groups
                        .iter()
                        .zip(&dispersions)
                        .map(|((label, g), v)| {
                            point(
                                label.clone(),
                                g,
                                *v,
                                dispersion,
                                Some((low * dispersion, high * dispersion)),
                            )
                        })
                        .collect(),
                ),
            ]
        }
        P | Np | C | U => {
            let binomial = matches!(d.chart_type, P | Np);
            if rows.iter().any(|r| {
                r.value < 0.0
                    || r.value.fract() != 0.0
                    || r.value > 9_007_199_254_740_991.0
                    || (binomial
                        && (r.size.fract() != 0.0
                            || r.size > 9_007_199_254_740_991.0
                            || r.value > r.size))
            }) {
                return Err(invalid("Counts must be nonnegative safe integers; binomial sample sizes must be integers not smaller than counts"));
            }
            if d.chart_type == Np && rows.iter().any(|r| r.size != rows[0].size) {
                return Err(invalid(
                    "NP requires a constant sample size; use P for variable sample sizes",
                ));
            }
            let sum = values.iter().sum::<f64>();
            let exposure = rows.iter().map(|r| r.size).sum::<f64>();
            if !sum.is_finite() || (matches!(d.chart_type, P | Np | U) && !exposure.is_finite()) {
                return Err(AppError::Stats("Control-chart numerical overflow".into()));
            }
            let base = if matches!(d.chart_type, P | Np | U) {
                sum / exposure
            } else {
                mean(&values)
            };
            warnings.push(
                if binomial {
                    "binomialApproximation"
                } else {
                    "poissonApproximation"
                }
                .into(),
            );
            if d.chart_type == C {
                warnings.push("constantOpportunity".into());
            }
            let points = rows
                .iter()
                .map(|r| {
                    let (value, center, sigma, maximum) = match d.chart_type {
                        P => (
                            r.value / r.size,
                            base,
                            (base * (1.0 - base) / r.size).max(0.0).sqrt(),
                            1.0,
                        ),
                        Np => (
                            r.value,
                            r.size * base,
                            (r.size * base * (1.0 - base)).max(0.0).sqrt(),
                            r.size,
                        ),
                        U => (
                            r.value / r.size,
                            base,
                            (base / r.size).sqrt(),
                            f64::INFINITY,
                        ),
                        _ => (r.value, base, base.sqrt(), f64::INFINITY),
                    };
                    let mut output = point(
                        r.id.clone(),
                        &[r],
                        value,
                        center,
                        Some((
                            (center - 3.0 * sigma).max(0.0),
                            (center + 3.0 * sigma).min(maximum),
                        )),
                    );
                    output.source_count = Some(r.value);
                    let model_variance = match d.chart_type {
                        P => center * (1.0 - center) / r.size,
                        Np => center * (1.0 - center / r.size),
                        U => center / r.size,
                        _ => center,
                    };
                    if model_variance > 0.0 && model_variance.is_finite() {
                        let standardized = (value - center) / model_variance.sqrt();
                        if standardized.is_finite() {
                            output.standardized_value = Some(standardized);
                        }
                    }
                    if d.chart_type != C {
                        output.sample_size = Some(r.size);
                    }
                    output
                })
                .collect();
            vec![series(
                match d.chart_type {
                    P => "p",
                    Np => "np",
                    C => "c",
                    _ => "u",
                },
                points,
            )]
        }
    };
    if charts.iter().flat_map(|c| &c.points).any(|p| {
        !p.value.is_finite()
            || !p.center.is_finite()
            || p.lower.is_some_and(|v| !v.is_finite())
            || p.upper.is_some_and(|v| !v.is_finite())
    }) {
        return Err(AppError::Stats("Control-chart numerical overflow".into()));
    }
    if !memory_chart && charts[0].points.len() < 20 {
        warnings.push("shortBaseline".into());
    }
    if charts.iter().any(|c| {
        c.points
            .iter()
            .all(|p| p.lower == Some(p.center) && p.upper == Some(p.center))
    }) {
        warnings.push("zeroVariation".into());
    }
    let spc = spc_diagnostics::diagnostics(d, &charts);
    let summary = spc_diagnostics::summary(d, &charts, rows);
    let imr = if d.chart_type == ControlChartType::Imr {
        let average_mr = charts[1].points[0].center;
        let sigma = average_mr / 1.128;
        let hits = spc[0].hits.clone();
        Some(ImrDiagnostics {
            mean: charts[0].points[0].center,
            average_mr,
            sigma,
            flagged_points: hits.iter().map(|h| h.end).collect::<BTreeSet<_>>().len(),
            moving_range_signals: charts[1].points.iter().filter(|p| p.beyond_limits).count(),
            specification_exceedances: values
                .iter()
                .filter(|&&v| {
                    d.imr.as_ref().or(d.spc.as_ref()).is_some_and(|s| {
                        s.lsl.is_some_and(|lo| v < lo) || s.usl.is_some_and(|hi| v > hi)
                    })
                })
                .count(),
            hits,
        })
    } else {
        None
    };
    Ok(ControlChartResponse {
        analysis_kind: "controlChart".into(),
        analysis_id: request.analysis_id.clone(),
        dataset_id: request.dataset_id.clone(),
        generation: request.generation,
        config_revision: request.config_revision,
        request_fingerprint: request.request_fingerprint.clone(),
        chart_type: d.chart_type,
        observations: rows.len(),
        charts,
        warnings,
        imr,
        spc,
        summary,
    })
}

fn memory_charts(
    definition: &ControlChartDefinition,
    rows: &[Observation],
) -> Result<Vec<ControlChartSeries>, AppError> {
    match definition
        .memory
        .as_ref()
        .ok_or_else(|| invalid("Historical settings are required"))?
    {
        MemoryChartSettings::Ewma {
            target_mean,
            sigma,
            lambda,
            limit_multiplier,
        } => {
            let mut statistic = *target_mean;
            let mut spread = 0.0_f64;
            let mut points = Vec::with_capacity(rows.len());
            for row in rows {
                statistic = lambda * row.value + (1.0 - lambda) * statistic;
                // Equivalent finite-time SD recurrence, without cancellation or squared underflow.
                spread = ((1.0 - lambda) * spread).hypot(*lambda);
                let mut factors = [*limit_multiplier, *sigma, spread];
                factors.sort_by(f64::total_cmp);
                // Pair extremes first so an intermediate product cannot overflow a finite width.
                let width = (factors[0] * factors[2]) * factors[1];
                if width == 0.0 || target_mean - width == target_mean + width {
                    return Err(AppError::Stats(
                        "EWMA settings exceed numerical precision; startup limits would collapse"
                            .into(),
                    ));
                }
                points.push(point(
                    row.id.clone(),
                    &[row],
                    statistic,
                    *target_mean,
                    Some((target_mean - width, target_mean + width)),
                ));
            }
            Ok(vec![series("ewma", points)])
        }
        MemoryChartSettings::Cusum {
            target_mean,
            sigma,
            reference_value,
            decision_interval,
        } => {
            let mut upward = 0.0_f64;
            let mut downward = 0.0_f64;
            let mut upper = Vec::with_capacity(rows.len());
            let mut lower = Vec::with_capacity(rows.len());
            for row in rows {
                let standardized = (row.value - target_mean) / sigma;
                if !standardized.is_finite() {
                    return Err(AppError::Stats("CUSUM standardization overflow".into()));
                }
                upward = (upward + standardized - reference_value).max(0.0);
                downward = (downward - standardized - reference_value).max(0.0);
                upper.push(point(
                    row.id.clone(),
                    &[row],
                    upward,
                    0.0,
                    Some((0.0, *decision_interval)),
                ));
                lower.push(point(
                    row.id.clone(),
                    &[row],
                    downward,
                    0.0,
                    Some((0.0, *decision_interval)),
                ));
            }
            Ok(vec![
                series("cusumUpper", upper),
                series("cusumLower", lower),
            ])
        }
    }
}

// NIST/SEMATECH X-bar/R three-sigma factors for subgroup sizes 2..10.
pub(crate) fn range_factors(n: usize) -> Result<(f64, f64, f64), AppError> {
    if !(2..=10).contains(&n) {
        return Err(invalid(
            "X-bar R supports subgroup sizes 2–10; use X-bar S for larger subgroups",
        ));
    }
    const A: [f64; 9] = [
        1.880, 1.023, 0.729, 0.577, 0.483, 0.419, 0.373, 0.337, 0.308,
    ];
    const L: [f64; 9] = [0.0, 0.0, 0.0, 0.0, 0.0, 0.076, 0.136, 0.184, 0.223];
    const U: [f64; 9] = [
        3.267, 2.575, 2.282, 2.115, 2.004, 1.924, 1.864, 1.816, 1.777,
    ];
    Ok((A[n - 2], L[n - 2], U[n - 2]))
}

pub(crate) fn sd_factors(n: usize) -> (f64, f64, f64) {
    let n = n as f64;
    let c4 = (2.0 / (n - 1.0)).sqrt() * (ln_gamma(n / 2.0) - ln_gamma((n - 1.0) / 2.0)).exp();
    let delta = 3.0 * (1.0 - c4 * c4).max(0.0).sqrt() / c4;
    (3.0 / (c4 * n.sqrt()), (1.0 - delta).max(0.0), 1.0 + delta)
}

#[cfg(test)]
#[path = "control_chart_tests.rs"]
mod tests;
