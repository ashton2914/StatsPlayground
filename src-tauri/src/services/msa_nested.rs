use std::collections::BTreeMap;

use statrs::distribution::{ContinuousCDF, FisherSnedecor};

use super::{mean, MsaRow};
use crate::error::AppError;
use crate::models::msa::*;

pub(super) fn report(
    definition: &MsaDefinition,
    rows: &[MsaRow],
    response: &MsaResponse,
) -> Result<Option<MsaNestedReport>, AppError> {
    if definition.settings.model != MsaModel::Nested
        || !matches!(
            definition.study,
            MsaStudy::Crossed | MsaStudy::Advanced | MsaStudy::Expanded | MsaStudy::Destructive
        )
        || definition.roles.operator.is_none()
        || definition.roles.part.is_none()
    {
        return Ok(None);
    }
    let component = |source: &str| {
        response
            .components
            .iter()
            .find(|value| value.source == source)
            .map(|value| value.variance)
            .ok_or_else(|| AppError::Stats(format!("Nested MSA component missing: {source}")))
    };
    let repeatability = component("repeatability")?;
    let reproducibility = component("reproducibility")?;
    let dominant = if repeatability > reproducibility {
        "repeatability"
    } else if reproducibility > repeatability {
        "reproducibility"
    } else {
        "equal"
    };
    let mut anova = if definition.roles.third.is_some() {
        unavailable("twoFactorRequired")
    } else {
        anova(rows)?
    };
    let significance_level = 1.0 - definition.settings.confidence_level;
    for row in &mut anova.rows {
        row.significant = row.p_value.map(|p| p <= significance_level);
    }
    Ok(Some(MsaNestedReport {
        dominant_measurement_source: dominant.into(),
        significance_level,
        anova,
    }))
}

fn unavailable(reason: &str) -> MsaNestedAnovaReport {
    MsaNestedAnovaReport {
        rows: vec![],
        unavailable_reason: Some(reason.into()),
    }
}

fn anova(rows: &[MsaRow]) -> Result<MsaNestedAnovaReport, AppError> {
    let mut cells: BTreeMap<(&str, &str), Vec<f64>> = BTreeMap::new();
    let mut operators: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
    let origin = rows
        .first()
        .ok_or_else(|| AppError::Stats("Nested ANOVA has no observations".into()))?
        .y;
    for row in rows {
        let value = row.y - origin;
        cells
            .entry((&row.operator, &row.part))
            .or_default()
            .push(value);
        operators.entry(&row.operator).or_default().push(value);
    }
    let a = operators.len();
    let repeats = cells.values().next().map(Vec::len).unwrap_or(0);
    if a < 2 || repeats < 2 || cells.len() / a < 2 {
        return Ok(unavailable("insufficientReplication"));
    }
    let parts = cells.len() / a;
    if cells.len() != a * parts
        || cells.values().any(|cell| cell.len() != repeats)
        || operators
            .values()
            .any(|values| values.len() != parts * repeats)
    {
        return Ok(unavailable("balancedReplicationRequired"));
    }
    let values = rows.iter().map(|row| row.y - origin).collect::<Vec<_>>();
    let grand = mean(&values);
    let ss_operator = operators
        .values()
        .map(|values| values.len() as f64 * (mean(values) - grand).powi(2))
        .sum::<f64>();
    let ss_part = cells
        .iter()
        .map(|((operator, _), values)| {
            repeats as f64 * (mean(values) - mean(&operators[operator])).powi(2)
        })
        .sum::<f64>();
    let ss_error = cells
        .values()
        .map(|values| {
            let center = mean(values);
            values
                .iter()
                .map(|value| (value - center).powi(2))
                .sum::<f64>()
        })
        .sum::<f64>();
    let ss_total = values
        .iter()
        .map(|value| (value - grand).powi(2))
        .sum::<f64>();
    if [ss_operator, ss_part, ss_error, ss_total]
        .iter()
        .any(|value| !value.is_finite())
    {
        return Ok(unavailable("numericalOverflow"));
    }
    let df_part = a * (parts - 1);
    let df_error = a * parts * (repeats - 1);
    let mut total = row("totalVariation", ss_total, rows.len() - 1, None)?;
    total.mean_square = None;
    Ok(MsaNestedAnovaReport {
        rows: vec![
            row(
                "operator",
                ss_operator,
                a - 1,
                Some(("part(operator)", ss_part / df_part as f64, df_part)),
            )?,
            row(
                "part(operator)",
                ss_part,
                df_part,
                Some(("repeatability", ss_error / df_error as f64, df_error)),
            )?,
            row("repeatability", ss_error, df_error, None)?,
            total,
        ],
        unavailable_reason: None,
    })
}

fn row(
    source: &str,
    sum_squares: f64,
    degrees_of_freedom: usize,
    denominator: Option<(&str, f64, usize)>,
) -> Result<MsaNestedAnovaRow, AppError> {
    let mean_square = sum_squares / degrees_of_freedom as f64;
    let mut result = MsaNestedAnovaRow {
        source: source.into(),
        sum_squares,
        degrees_of_freedom,
        mean_square: Some(mean_square),
        f_ratio: None,
        denominator_source: denominator.map(|value| value.0.into()),
        denominator_degrees_of_freedom: denominator.map(|value| value.2),
        p_value: None,
        significant: None,
        unavailable_reason: None,
    };
    if let Some((_, denominator_ms, denominator_df)) = denominator {
        if denominator_ms == 0.0 {
            result.unavailable_reason = Some("zeroDenominator".into());
        } else {
            let f = mean_square / denominator_ms;
            let distribution =
                FisherSnedecor::new(degrees_of_freedom as f64, denominator_df as f64)
                    .map_err(|error| AppError::Stats(error.to_string()))?;
            let p = distribution.sf(f);
            if f.is_finite() && p.is_finite() && (0.0..=1.0).contains(&p) {
                result.f_ratio = Some(f);
                result.p_value = Some(p);
            } else {
                result.unavailable_reason = Some("numericalOverflow".into());
            }
        }
    }
    Ok(result)
}
