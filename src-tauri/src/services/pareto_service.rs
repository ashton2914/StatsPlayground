use std::collections::BTreeMap;

use crate::engine::duckdb_engine::{is_numeric_type, DuckDbEngine, NATURAL_ORDER_SQL};
use crate::error::AppError;
use crate::models::pareto::*;
use crate::state::AppState;

const MAX_SAFE_COUNT: u64 = 9_007_199_254_740_991;
const MAX_OBSERVATIONS: usize = 100_000;

fn invalid(message: impl Into<String>) -> AppError {
    AppError::InvalidParam(message.into())
}

pub(crate) fn validate_definition(d: &ParetoDefinition) -> Result<(), AppError> {
    if d.kind != "pareto"
        || d.category.name.trim().is_empty()
        || !matches!(d.category.field_type.as_str(), "nominal" | "ordinal")
        || d.category
            .column_id
            .as_ref()
            .is_some_and(|id| id.trim().is_empty())
        || d.frequency.as_ref().is_some_and(|f| {
            f.name.trim().is_empty()
                || f.name == d.category.name
                || f.field_type != "continuous"
                || f.column_id.as_ref().is_some_and(|id| id.trim().is_empty())
        })
    {
        return Err(invalid("Pareto requires a categorical column and an optional distinct numeric frequency column"));
    }
    Ok(())
}

pub struct ParetoService<'a> {
    state: &'a AppState,
}

impl<'a> ParetoService<'a> {
    pub fn new(state: &'a AppState) -> Self {
        Self { state }
    }

    pub fn run(&self, request: ParetoRequest) -> Result<ParetoResponse, AppError> {
        validate_definition(&request.definition)?;
        if request.analysis_kind != "pareto"
            || request.analysis_id.trim().is_empty()
            || request.dataset_id.trim().is_empty()
            || request.config_revision == 0
            || request.request_fingerprint.trim().is_empty()
        {
            return Err(invalid("Invalid Pareto request identity"));
        }
        let db = self
            .state
            .db
            .lock()
            .map_err(|e| AppError::Database(e.to_string()))?;
        if db.get_dataset_generation(&request.dataset_id)? != request.generation {
            return Err(invalid("Stale dataset generation"));
        }
        compute(&db, &request)
    }
}

fn compute(db: &DuckDbEngine, request: &ParetoRequest) -> Result<ParetoResponse, AppError> {
    let d = &request.definition;
    let columns = db.get_user_columns(&request.dataset_id)?;
    let descriptors = db.get_table_column_descriptors(&request.dataset_id)?;
    for (field, numeric) in [(Some(&d.category), false), (d.frequency.as_ref(), true)] {
        if let Some(f) = field {
            let (_, ty) = columns
                .iter()
                .find(|(name, _)| name == &f.name)
                .ok_or_else(|| invalid(format!("Unknown column: {}", f.name)))?;
            if (numeric && !is_numeric_type(ty))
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
    let category = DuckDbEngine::quote_identifier(&d.category.name);
    let frequency = d.frequency.as_ref().map(|f| {
        let name = DuckDbEngine::quote_identifier(&f.name);
        // Validate in the source numeric type before conversion, including exact DECIMAL values.
        format!("CASE WHEN {name} >= 0 AND {name} <= {MAX_SAFE_COUNT} AND {name} = FLOOR({name}) THEN CAST({name} AS UBIGINT) END")
    }).unwrap_or_else(|| "1::UBIGINT".into());
    let table =
        DuckDbEngine::quote_identifier(&DuckDbEngine::internal_table_name(&request.dataset_id));
    // Only schema-validated, quoted identifiers are interpolated; there are no user SQL values.
    let sql = format!("SELECT _row_id, CAST({category} AS VARCHAR), {frequency} FROM {table} ORDER BY {NATURAL_ORDER_SQL}, _row_id LIMIT 100001");
    let mut statement = db.conn().prepare(&sql)?;
    let mut rows = statement.query([])?;
    let mut counts = BTreeMap::<String, u64>::new();
    let mut observations = 0;
    let mut total_count = 0_u64;
    while let Some(row) = rows.next()? {
        observations += 1;
        if observations > MAX_OBSERVATIONS {
            return Err(invalid(
                "Pareto supports at most 100000 source rows; no rows were silently omitted",
            ));
        }
        let id: i64 = row.get(0)?;
        let label: Option<String> = row.get(1)?;
        let label = label.filter(|s| !s.trim().is_empty()).ok_or_else(|| {
            invalid(format!(
                "Row {id}: resolve the missing category; rows are not silently excluded"
            ))
        })?;
        let count: Option<u64> = row.get(2)?;
        let count = count.ok_or_else(|| invalid(format!("Row {id}: frequency must be a nonnegative safe integer; rows are not silently excluded")))?;
        total_count += count;
        if total_count > MAX_SAFE_COUNT {
            return Err(invalid(
                "Total frequency exceeds the maximum safe integer (9007199254740991)",
            ));
        }
        *counts.entry(label).or_default() += count;
    }
    summarize(request, observations, total_count, counts)
}

fn summarize(
    request: &ParetoRequest,
    observations: usize,
    total_count: u64,
    counts: BTreeMap<String, u64>,
) -> Result<ParetoResponse, AppError> {
    if total_count == 0 {
        return Err(invalid(
            "Pareto requires at least one observation with a positive count",
        ));
    }
    let mut ranked: Vec<_> = counts.into_iter().collect();
    ranked.sort_by(|(a, ac), (b, bc)| bc.cmp(ac).then_with(|| a.cmp(b)));
    let mut cumulative_count = 0;
    let mut leading_category_count = 0;
    let mut leading_percent = 0.0;
    let categories = ranked
        .into_iter()
        .map(|(category, count)| {
            // Integer comparison keeps exact 80% boundaries out of floating-point decisions.
            let leading_contributor = cumulative_count * 5 < total_count * 4;
            cumulative_count += count;
            let cumulative_percent = cumulative_count as f64 / total_count as f64 * 100.0;
            if leading_contributor {
                leading_category_count += 1;
                leading_percent = cumulative_percent;
            }
            ParetoCategory {
                category,
                count,
                percent: count as f64 / total_count as f64 * 100.0,
                cumulative_count,
                cumulative_percent,
                leading_contributor,
            }
        })
        .collect();
    Ok(ParetoResponse {
        analysis_kind: request.analysis_kind.clone(),
        analysis_id: request.analysis_id.clone(),
        dataset_id: request.dataset_id.clone(),
        generation: request.generation,
        config_revision: request.config_revision,
        request_fingerprint: request.request_fingerprint.clone(),
        observations,
        total_count,
        reference_percent: 80.0,
        leading_category_count,
        leading_percent,
        categories,
    })
}

#[cfg(test)]
#[path = "pareto_tests.rs"]
mod tests;
