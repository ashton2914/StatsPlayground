use std::collections::{BTreeMap, BTreeSet};

use crate::error::AppError;
use crate::models::msa::*;
use crate::models::msa_emp::*;

use super::emp_numerics::{self, CALIBRATION_SAMPLES};
use super::emp_reports::MsaEmpBasis;
use super::{data_range, mean, variance, MsaRow};

fn unavailable(method: &str, alpha: f64, reason: &str) -> MsaEmpComparison {
    MsaEmpComparison {
        factor: "operator".into(),
        method: method.into(),
        alpha,
        denominator_df: None,
        center: None,
        critical_method: None,
        calibration_samples: 0,
        groups: vec![],
        unavailable_reason: Some(reason.into()),
    }
}

fn levels(
    values: Vec<(String, f64)>,
    lower: f64,
    upper: f64,
) -> Result<Vec<MsaEmpComparisonLevel>, AppError> {
    if !lower.is_finite()
        || !upper.is_finite()
        || lower > upper
        || values.iter().any(|(_, v)| !v.is_finite())
    {
        return Err(AppError::Stats(
            "EMP ANOM decision-limit numerical overflow".into(),
        ));
    }
    Ok(values
        .into_iter()
        .map(|(level, value)| MsaEmpComparisonLevel {
            level,
            value,
            lower,
            upper,
            decision: if value < lower {
                "below"
            } else if value > upper {
                "above"
            } else {
                "within"
            }
            .into(),
        })
        .collect())
}

pub(super) fn compute(
    definition: &MsaDefinition,
    rows: &[MsaRow],
    _basis: &MsaEmpBasis,
    alpha: f64,
) -> Result<MsaEmpComparisons, AppError> {
    let ranges = definition.settings.chart_dispersion_type == MsaChartDispersionType::Range;
    let dispersion_method = if ranges { "range" } else { "variance" };
    let mut result = MsaEmpComparisons {
        bias: unavailable("mean", alpha, "balancedCrossedRequired"),
        test_retest: unavailable(dispersion_method, alpha, "balancedCrossedRequired"),
    };
    if definition.roles.operator.is_none() {
        result.bias.unavailable_reason = Some("operatorRequired".into());
        result.test_retest.unavailable_reason = Some("operatorRequired".into());
        return Ok(result);
    }
    if definition.roles.third.is_some() || definition.settings.model != MsaModel::Crossed {
        return Ok(result);
    }
    let operators = rows
        .iter()
        .map(|r| r.operator.as_str())
        .collect::<BTreeSet<_>>();
    let parts = rows
        .iter()
        .map(|r| r.part.as_str())
        .collect::<BTreeSet<_>>();
    let (a, b) = (operators.len(), parts.len());
    let Some(anchor) = rows.first().map(|r| r.y) else {
        return Ok(result);
    };
    let mut cells = BTreeMap::<(&str, &str), Vec<f64>>::new();
    for row in rows {
        let value = row.y - anchor;
        if !value.is_finite() {
            return Err(AppError::Stats("EMP ANOM centering overflow".into()));
        }
        cells
            .entry((&row.operator, &row.part))
            .or_default()
            .push(value);
    }
    let n = cells.values().next().map_or(0, Vec::len);
    if a < 2
        || b < 2
        || n < 2
        || cells.len() != a * b
        || cells.values().any(|values| values.len() != n)
    {
        return Ok(result);
    }
    let op_means = operators
        .iter()
        .map(|operator| {
            (
                *operator,
                cells
                    .iter()
                    .filter(|((op, _), _)| op == operator)
                    .map(|(_, values)| mean(values))
                    .sum::<f64>()
                    / b as f64,
            )
        })
        .collect::<BTreeMap<_, _>>();
    let part_means = parts
        .iter()
        .map(|part| {
            (
                *part,
                cells
                    .iter()
                    .filter(|((_, p), _)| p == part)
                    .map(|(_, values)| mean(values))
                    .sum::<f64>()
                    / a as f64,
            )
        })
        .collect::<BTreeMap<_, _>>();
    let grand = op_means.values().sum::<f64>() / a as f64;
    let df = ((a - 1) * (b - 1)) as f64;
    let interaction_ms = n as f64
        * cells
            .iter()
            .map(|((op, part), values)| {
                (mean(values) - op_means[op] - part_means[part] + grand).powi(2)
            })
            .sum::<f64>()
        / df;
    if !interaction_ms.is_finite() || !grand.is_finite() {
        return Err(AppError::Stats(
            "EMP ANOM interaction-stratum overflow".into(),
        ));
    }
    if interaction_ms == 0.0 {
        result.bias = unavailable("mean", alpha, "zeroErrorStratum");
    } else if a != 2 && !emp_numerics::calibration_supported(a, alpha) {
        result.bias = unavailable("mean", alpha, "calibrationScope");
    } else {
        let critical = emp_numerics::mean_critical(a, df, alpha)?;
        let half_width =
            critical * (interaction_ms / (b * n) as f64 * (1.0 - 1.0 / a as f64)).sqrt();
        let center = anchor + grand;
        result.bias = MsaEmpComparison {
            factor: "operator".into(),
            method: "mean".into(),
            alpha,
            denominator_df: Some(df),
            center: Some(center),
            critical_method: Some(if a == 2 { "studentT" } else { "jointHalton" }.into()),
            calibration_samples: if a == 2 { 0 } else { CALIBRATION_SAMPLES },
            groups: levels(
                op_means
                    .iter()
                    .map(|(op, value)| ((*op).into(), anchor + value))
                    .collect(),
                center - half_width,
                center + half_width,
            )?,
            unavailable_reason: None,
        };
    }
    let observed = operators
        .iter()
        .map(|operator| {
            let value = cells
                .iter()
                .filter(|((op, _), _)| op == operator)
                .map(|(_, values)| {
                    if ranges {
                        data_range(values)
                    } else {
                        variance(values)
                    }
                })
                .sum::<f64>()
                / b as f64;
            ((*operator).to_string(), value)
        })
        .collect::<Vec<_>>();
    let center = observed.iter().map(|(_, value)| value).sum::<f64>() / a as f64;
    if !center.is_finite() {
        return Err(AppError::Stats("EMP ANOM dispersion overflow".into()));
    }
    if center == 0.0 {
        result.test_retest = unavailable(dispersion_method, alpha, "zeroDispersion");
    } else if (ranges || a != 2)
        && (!emp_numerics::calibration_supported(a, alpha) || ranges && (a * b > 32 || n > 50))
    {
        result.test_retest = unavailable(dispersion_method, alpha, "calibrationScope");
    } else {
        let (lower, upper) = emp_numerics::dispersion_critical(a, b, n, alpha, ranges)?;
        let exact = !ranges && a == 2;
        result.test_retest = MsaEmpComparison {
            factor: "operator".into(),
            method: dispersion_method.into(),
            alpha,
            denominator_df: (!ranges).then_some((b * (n - 1)) as f64),
            center: Some(center),
            critical_method: Some(if exact { "fRatio" } else { "jointHalton" }.into()),
            calibration_samples: if exact { 0 } else { CALIBRATION_SAMPLES },
            groups: levels(observed, center * lower, center * upper)?,
            unavailable_reason: None,
        };
    }
    Ok(result)
}
