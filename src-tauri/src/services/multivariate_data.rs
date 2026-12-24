use std::collections::BTreeSet;

use crate::engine::duckdb_engine::{is_numeric_type, DuckDbEngine, NATURAL_ORDER_SQL};
use crate::error::AppError;
use crate::models::multivariate::MultivariateField;

pub struct NumericSnapshot {
    pub row_ids: Vec<String>,
    pub columns: Vec<Vec<Option<f64>>>,
    pub missing_counts: Vec<usize>,
    pub non_finite_counts: Vec<usize>,
    pub group_labels: Option<Vec<Option<String>>>,
}

pub fn read_numeric_snapshot(
    db: &DuckDbEngine,
    dataset_id: &str,
    generation: u64,
    fields: &[MultivariateField],
    group: Option<&MultivariateField>,
) -> Result<NumericSnapshot, AppError> {
    let invalid = |message: &str| AppError::InvalidParam(message.into());
    if fields.is_empty() || fields.len() > 64 {
        return Err(invalid(
            "Multivariate analysis requires 1 to 64 numeric columns",
        ));
    }
    if db.get_dataset_generation(dataset_id)? != generation {
        return Err(invalid("Stale dataset generation"));
    }
    let metadata = db.get_user_columns(dataset_id)?;
    let descriptors = db.get_table_column_descriptors(dataset_id)?;
    let mut identities = BTreeSet::new();
    for (field, numeric) in fields
        .iter()
        .map(|f| (f, true))
        .chain(group.map(|f| (f, false)))
    {
        if field.column_id.trim().is_empty()
            || field.name.trim().is_empty()
            || !identities.insert(&field.column_id)
            || !descriptors
                .iter()
                .any(|d| d.column_id == field.column_id && d.name == field.name)
            || !metadata
                .iter()
                .any(|(name, ty)| name == &field.name && (!numeric || is_numeric_type(ty)))
            || (numeric && field.field_type != "continuous")
            || (!numeric && !["nominal", "ordinal"].contains(&field.field_type.as_str()))
        {
            return Err(AppError::InvalidParam(format!(
                "Invalid or stale multivariate column identity/type: {}",
                field.name
            )));
        }
    }
    let mut expressions = fields
        .iter()
        .map(|f| {
            format!(
                "CAST({} AS DOUBLE)",
                DuckDbEngine::quote_identifier(&f.name)
            )
        })
        .collect::<Vec<_>>();
    if let Some(field) = group {
        let column = DuckDbEngine::quote_identifier(&field.name);
        let numeric = metadata
            .iter()
            .any(|(name, ty)| name == &field.name && is_numeric_type(ty));
        expressions.push(if numeric {
            format!("CASE WHEN isfinite({column}::DOUBLE) THEN CAST({column} AS VARCHAR) END")
        } else {
            format!("CAST({column} AS VARCHAR)")
        });
    }
    let table = DuckDbEngine::quote_identifier(&DuckDbEngine::internal_table_name(dataset_id));
    // Interpolate only metadata-validated, quoted identifiers; no user SQL expressions.
    let sql = format!(
        "SELECT _row_id, {} FROM {table} ORDER BY {NATURAL_ORDER_SQL}, _row_id LIMIT 100001",
        expressions.join(", ")
    );
    let mut statement = db.conn().prepare(&sql)?;
    let mut rows = statement.query([])?;
    let mut snapshot = NumericSnapshot {
        row_ids: Vec::new(),
        columns: vec![Vec::new(); fields.len()],
        missing_counts: vec![0; fields.len()],
        non_finite_counts: vec![0; fields.len()],
        group_labels: group.map(|_| Vec::new()),
    };
    while let Some(row) = rows.next()? {
        if snapshot.row_ids.len() >= 100_000
            || (snapshot.row_ids.len() + 1) * fields.len() > 2_000_000
        {
            return Err(invalid("Multivariate input exceeds 100000 rows or 2000000 numeric cells; select a smaller worksheet explicitly"));
        }
        snapshot.row_ids.push(row.get::<_, i64>(0)?.to_string());
        for i in 0..fields.len() {
            let value = match row.get::<_, Option<f64>>(i + 1)? {
                None => {
                    snapshot.missing_counts[i] += 1;
                    None
                }
                Some(value) if !value.is_finite() => {
                    snapshot.non_finite_counts[i] += 1;
                    None
                }
                value => value,
            };
            snapshot.columns[i].push(value);
        }
        if let Some(labels) = snapshot.group_labels.as_mut() {
            labels.push(row.get::<_, Option<String>>(fields.len() + 1)?);
        }
    }
    Ok(snapshot)
}
