use std::collections::BTreeSet;

use statrs::function::gamma::ln_gamma;

use crate::engine::duckdb_engine::{is_numeric_type, DuckDbEngine, NATURAL_ORDER_SQL};
use crate::error::AppError;
use crate::models::control_chart::*;
use crate::state::AppState;

fn invalid(message: impl Into<String>) -> AppError {
    AppError::InvalidParam(message.into())
}

pub(crate) fn validate_definition(d: &ControlChartDefinition) -> Result<(), AppError> {
    use ControlChartType::*;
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
}

#[derive(Debug)]
struct Observation {
    id: String,
    value: f64,
    subgroup: Option<String>,
    size: f64,
}

fn read_rows(
    db: &DuckDbEngine,
    request: &ControlChartRequest,
) -> Result<Vec<Observation>, AppError> {
    let d = &request.definition;
    let columns = db.get_user_columns(&request.dataset_id)?;
    let descriptors = db.get_table_column_descriptors(&request.dataset_id)?;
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
    }
}

fn series(code: &str, points: Vec<ControlChartPoint>) -> ControlChartSeries {
    ControlChartSeries {
        code: code.into(),
        points,
    }
}

fn compute(
    request: &ControlChartRequest,
    rows: &[Observation],
) -> Result<ControlChartResponse, AppError> {
    use ControlChartType::*;
    let d = &request.definition;
    if rows.len() < 2 {
        return Err(invalid("At least two observations are required"));
    }
    if rows
        .iter()
        .any(|r| !r.value.is_finite() || !r.size.is_finite() || r.size <= 0.0)
    {
        return Err(invalid(
            "Measurements and sample sizes must be finite; sample sizes must be positive",
        ));
    }
    let mut warnings = vec!["phaseI".into()];
    if matches!(d.chart_type, Imr | XbarR | XbarS) {
        warnings.push("measurementAssumptions".into());
    }
    let values = rows.iter().map(|r| r.value).collect::<Vec<_>>();
    let charts = match d.chart_type {
        Run => {
            let mut sorted = values.clone();
            sorted.sort_by(f64::total_cmp);
            let n = sorted.len();
            let median = if n % 2 == 0 {
                sorted[n / 2 - 1] / 2.0 + sorted[n / 2] / 2.0
            } else {
                sorted[n / 2]
            };
            warnings.push("runMedianOnly".into());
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
                    point(
                        r.id.clone(),
                        &[r],
                        value,
                        center,
                        Some((
                            (center - 3.0 * sigma).max(0.0),
                            (center + 3.0 * sigma).min(maximum),
                        )),
                    )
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
    if charts[0].points.len() < 20 {
        warnings.push("shortBaseline".into());
    }
    if charts.iter().any(|c| {
        c.points
            .iter()
            .all(|p| p.lower == Some(p.center) && p.upper == Some(p.center))
    }) {
        warnings.push("zeroVariation".into());
    }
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
    })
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
