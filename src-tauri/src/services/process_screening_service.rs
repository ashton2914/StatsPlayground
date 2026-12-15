use std::collections::BTreeSet;

use crate::engine::duckdb_engine::{is_numeric_type, DuckDbEngine, NATURAL_ORDER_SQL};
use crate::error::AppError;
use crate::models::control_chart::{ControlChartDefinition, ControlChartRequest, ControlChartType};
use crate::models::process_screening::*;
use crate::state::AppState;

use super::control_chart_service::{compute, Observation};

fn invalid(message: impl Into<String>) -> AppError {
    AppError::InvalidParam(message.into())
}

pub(crate) fn validate_definition(d: &ProcessScreeningDefinition) -> Result<(), AppError> {
    if d.kind != "processScreening" || d.responses.is_empty() || d.responses.len() > 64 {
        return Err(invalid(
            "Process Screening requires 1 to 64 continuous responses",
        ));
    }
    let mut names = BTreeSet::new();
    for field in d.responses.iter().chain(d.order.iter()) {
        if field.field_type != "continuous"
            || field.name.trim().is_empty()
            || !names.insert(&field.name)
            || field
                .column_id
                .as_ref()
                .is_some_and(|id| id.trim().is_empty())
        {
            return Err(invalid("Screening responses and order must be distinct continuous columns with valid identities"));
        }
    }
    Ok(())
}

pub struct ProcessScreeningService<'a> {
    state: &'a AppState,
}

impl<'a> ProcessScreeningService<'a> {
    pub fn new(state: &'a AppState) -> Self {
        Self { state }
    }

    pub fn run(
        &self,
        request: ProcessScreeningRequest,
    ) -> Result<ProcessScreeningResponse, AppError> {
        validate_definition(&request.definition)?;
        if request.analysis_kind != "processScreening"
            || request.analysis_id.trim().is_empty()
            || request.dataset_id.trim().is_empty()
            || request.config_revision == 0
            || request.request_fingerprint.trim().is_empty()
        {
            return Err(invalid("Invalid Process Screening request identity"));
        }
        let d = &request.definition;
        let mut observations: Vec<Vec<Observation>> =
            d.responses.iter().map(|_| Vec::new()).collect();
        let mut missing = vec![0; d.responses.len()];
        let mut non_finite = vec![0; d.responses.len()];
        let mut total_rows = 0;
        {
            let db = self
                .state
                .db
                .lock()
                .map_err(|e| AppError::Database(e.to_string()))?;
            if db.get_dataset_generation(&request.dataset_id)? != request.generation {
                return Err(invalid("Stale dataset generation"));
            }
            let columns = db.get_user_columns(&request.dataset_id)?;
            let descriptors = db.get_table_column_descriptors(&request.dataset_id)?;
            for f in d.responses.iter().chain(d.order.iter()) {
                if !columns
                    .iter()
                    .any(|(name, ty)| name == &f.name && is_numeric_type(ty))
                    || f.column_id.as_ref().is_some_and(|id| {
                        !descriptors
                            .iter()
                            .any(|c| c.column_id == *id && c.name == f.name)
                    })
                {
                    return Err(invalid(format!(
                        "Invalid or stale screening column identity/type: {}",
                        f.name
                    )));
                }
            }
            let values = d
                .responses
                .iter()
                .map(|f| {
                    format!(
                        "CAST({} AS DOUBLE)",
                        DuckDbEngine::quote_identifier(&f.name)
                    )
                })
                .collect::<Vec<_>>()
                .join(", ");
            let order = d
                .order
                .as_ref()
                .map(|f| {
                    format!(
                        "CAST({} AS DOUBLE)",
                        DuckDbEngine::quote_identifier(&f.name)
                    )
                })
                .unwrap_or_else(|| "NULL".into());
            let ordering = d
                .order
                .as_ref()
                .map(|f| format!("{}, ", DuckDbEngine::quote_identifier(&f.name)))
                .unwrap_or_default();
            let table = DuckDbEngine::quote_identifier(&DuckDbEngine::internal_table_name(
                &request.dataset_id,
            ));
            // Only schema-validated, quoted identifiers are interpolated.
            let sql = format!("SELECT _row_id, {values}, {order} FROM {table} ORDER BY {ordering}{NATURAL_ORDER_SQL}, _row_id LIMIT 100001");
            let mut statement = db.conn().prepare(&sql)?;
            let mut rows = statement.query([])?;
            while let Some(row) = rows.next()? {
                total_rows += 1;
                if total_rows > 100_000 {
                    return Err(invalid("Process Screening supports at most 100000 rows"));
                }
                let id = row.get::<_, i64>(0)?.to_string();
                if d.order.is_some()
                    && row
                        .get::<_, Option<f64>>(d.responses.len() + 1)?
                        .is_none_or(|value| !value.is_finite())
                {
                    return Err(invalid(format!(
                        "Row {id}: resolve missing/non-finite observation-order values"
                    )));
                }
                for (i, series) in observations.iter_mut().enumerate() {
                    match row.get::<_, Option<f64>>(i + 1)? {
                        None => missing[i] += 1,
                        Some(value) if !value.is_finite() => non_finite[i] += 1,
                        Some(value) => series.push(Observation {
                            id: id.clone(),
                            value,
                            subgroup: None,
                            size: 1.0,
                        }),
                    }
                }
            }
        }
        let mut characteristics = Vec::new();
        for (i, rows) in observations.iter().enumerate() {
            let mut out = ScreeningCharacteristic {
                field: d.responses[i].clone(),
                rank: None,
                status: "assessable".into(),
                error: None,
                warnings: Vec::new(),
                observations: rows.len(),
                missing: missing[i],
                non_finite: non_finite[i],
                mean: None,
                lower: None,
                upper: None,
                moving_range_upper: None,
                individuals_signals: None,
                moving_range_signals: None,
                signal_percent: None,
            };
            if missing[i] > 0 || non_finite[i] > 0 {
                out.status = "invalidValues".into();
            } else if rows.len() < 2 {
                out.status = "insufficient".into();
            } else {
                let chart = match compute(
                    &ControlChartRequest {
                        analysis_kind: "controlChart".into(),
                        analysis_id: request.analysis_id.clone(),
                        dataset_id: request.dataset_id.clone(),
                        generation: request.generation,
                        config_revision: request.config_revision,
                        request_fingerprint: request.request_fingerprint.clone(),
                        definition: ControlChartDefinition {
                            imr: None,
                            spc: None,
                            kind: "controlChart".into(),
                            chart_type: ControlChartType::Imr,
                            response: d.responses[i].clone(),
                            order: d.order.clone(),
                            subgroup: None,
                            sample_size_column: None,
                            sample_size: 1.0,
                            memory: None,
                        },
                    },
                    rows,
                ) {
                    Ok(chart) => chart,
                    Err(AppError::Stats(message)) => {
                        out.status = "calculationError".into();
                        out.error = Some(message);
                        characteristics.push(out);
                        continue;
                    }
                    Err(error) => return Err(error),
                };
                out.warnings = chart.warnings;
                let individuals = chart
                    .charts
                    .iter()
                    .find(|c| c.code == "individuals")
                    .ok_or_else(|| {
                        AppError::Stats("I-MR Individuals series is unavailable".into())
                    })?;
                let moving_range = chart
                    .charts
                    .iter()
                    .find(|c| c.code == "movingRange")
                    .ok_or_else(|| {
                        AppError::Stats("I-MR moving-range series is unavailable".into())
                    })?;
                let first = individuals.points.first().ok_or_else(|| {
                    AppError::Stats("I-MR Individuals points are unavailable".into())
                })?;
                let range = moving_range.points.first().ok_or_else(|| {
                    AppError::Stats("I-MR moving-range points are unavailable".into())
                })?;
                if range.center <= 0.0 || first.lower == first.upper {
                    out.status = "zeroVariation".into();
                } else {
                    let signals = individuals
                        .points
                        .iter()
                        .filter(|p| p.beyond_limits)
                        .count();
                    out.mean = Some(first.center);
                    out.lower = first.lower;
                    out.upper = first.upper;
                    out.moving_range_upper = range.upper;
                    out.individuals_signals = Some(signals);
                    out.moving_range_signals = Some(
                        moving_range
                            .points
                            .iter()
                            .filter(|p| p.beyond_limits)
                            .count(),
                    );
                    out.signal_percent = Some(100.0 * signals as f64 / rows.len() as f64);
                }
            }
            characteristics.push(out);
        }
        characteristics.sort_by(|a, b| {
            b.signal_percent
                .is_some()
                .cmp(&a.signal_percent.is_some())
                .then_with(|| match (a.signal_percent, b.signal_percent) {
                    (Some(a), Some(b)) => b.total_cmp(&a),
                    _ => std::cmp::Ordering::Equal,
                })
                .then_with(|| b.individuals_signals.cmp(&a.individuals_signals))
                .then_with(|| a.field.name.cmp(&b.field.name))
        });
        for (i, characteristic) in characteristics.iter_mut().enumerate() {
            if characteristic.status == "assessable" {
                characteristic.rank = Some(i + 1);
            }
        }
        Ok(ProcessScreeningResponse {
            analysis_kind: request.analysis_kind,
            analysis_id: request.analysis_id,
            dataset_id: request.dataset_id,
            generation: request.generation,
            config_revision: request.config_revision,
            request_fingerprint: request.request_fingerprint,
            total_rows,
            characteristics,
        })
    }
}

#[cfg(test)]
#[path = "process_screening_tests.rs"]
mod tests;
