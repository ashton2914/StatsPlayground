use std::collections::BTreeMap;

use statrs::distribution::{ContinuousCDF, Normal};

use crate::error::AppError;
use crate::models::msa::*;

use super::{data_range, invalid, mean, normal_range_moments, range_constant, ratio, MsaRow};

fn cells(rows: &[MsaRow]) -> BTreeMap<(&str, &str, &str), Vec<f64>> {
    let mut groups = BTreeMap::new();
    for r in rows {
        groups
            .entry((r.operator.as_str(), r.part.as_str(), r.third.as_str()))
            .or_insert_with(Vec::new)
            .push(r.y);
    }
    groups
}

pub(super) fn ems_applicable(d: &MsaDefinition, rows: &[MsaRow]) -> bool {
    let groups = cells(rows);
    let n = groups.values().next().map_or(0, Vec::len);
    if n < 2 || groups.values().any(|v| v.len() != n) || d.roles.third.is_some() {
        return false;
    }
    if d.roles.operator.is_none() {
        return true;
    }
    match d.settings.model {
        MsaModel::Crossed => true,
        MsaModel::Nested => {
            let mut counts = BTreeMap::new();
            for (op, _, _) in groups.keys() {
                *counts.entry(op).or_insert(0) += 1;
            }
            counts.values().all(|n| Some(n) == counts.values().next())
        }
        _ => false,
    }
}

pub(super) fn one_factor_ems(rows: &[MsaRow]) -> Result<Vec<f64>, AppError> {
    let groups = cells(rows);
    let n = groups.values().next().map_or(0, Vec::len);
    if groups.len() < 2 || n < 2 || groups.values().any(|v| v.len() != n) {
        return Err(invalid(
            "One-factor EMS requires equal replicated part counts",
        ));
    }
    let within = groups
        .values()
        .map(|v| v.iter().map(|y| (y - mean(v)).powi(2)).sum::<f64>())
        .sum::<f64>()
        / (groups.len() * (n - 1)) as f64;
    let center = mean(&rows.iter().map(|r| r.y).collect::<Vec<_>>());
    let between = groups
        .values()
        .map(|v| n as f64 * (mean(v) - center).powi(2))
        .sum::<f64>()
        / (groups.len() - 1) as f64;
    Ok(vec![((between - within) / n as f64).max(0.0), within])
}

pub(super) fn compute(
    d: &MsaDefinition,
    rows: &[MsaRow],
    out: &MsaResponse,
) -> Result<MsaEmpResults, AppError> {
    let groups = cells(rows);
    let n = groups.values().next().map_or(0, Vec::len);
    let ranges = d.settings.chart_dispersion_type == MsaChartDispersionType::Range
        && (d.roles.operator.is_none() || d.settings.model == MsaModel::Crossed)
        && d.roles.third.is_none()
        && n >= 2
        && groups.values().all(|v| v.len() == n);
    let component = |name: &str| {
        out.components
            .iter()
            .find(|c| c.source == name)
            .map(|c| c.variance)
            .ok_or_else(|| AppError::Stats(format!("Missing EMP variance component: {name}")))
    };
    let (within, product, bias, interaction, df) = if ranges {
        let (d2, d3_squared) = normal_range_moments(n)?;
        let within =
            (mean(&groups.values().map(|v| data_range(v)).collect::<Vec<_>>()) / d2).powi(2);
        let mut operators = BTreeMap::new();
        let mut parts = BTreeMap::new();
        for r in rows {
            operators
                .entry(&r.operator)
                .or_insert_with(Vec::new)
                .push(r.y);
            parts.entry(&r.part).or_insert_with(Vec::new).push(r.y);
        }
        let a = operators.len();
        let b = parts.len();
        let product = ((data_range(&parts.values().map(|v| mean(v)).collect::<Vec<_>>())
            / range_constant(1, b)?)
        .powi(2)
            - within / (a * n) as f64)
            .max(0.0);
        let bias = if a == 1 {
            0.0
        } else {
            ((data_range(&operators.values().map(|v| mean(v)).collect::<Vec<_>>())
                / range_constant(1, a)?)
            .powi(2)
                - within / (b * n) as f64)
                .max(0.0)
        };
        // JMP's David approximation for information in m independent ranges.
        let aa = 2.0 * d3_squared / (groups.len() as f64 * d2 * d2);
        let df = 1.0 / aa - 3.0 * aa / 16.0 + 3.0 * aa * aa / 64.0 + 0.25;
        (within, product, bias, 0.0, Some(df))
    } else {
        let interaction = out
            .components
            .iter()
            .filter(|c| c.source.contains('*'))
            .map(|c| c.variance)
            .sum::<f64>();
        let bias = (component("reproducibility")? - interaction).max(0.0);
        let df = (out.estimator == "balancedEMS").then_some((rows.len() - groups.len()) as f64);
        (
            component("repeatability")?,
            component("partVariation")?,
            bias,
            interaction,
            df,
        )
    };
    let no_bias = ratio(product, product + within);
    let with_bias = ratio(product, product + bias + within);
    let crossed = matches!(
        d.settings.model,
        MsaModel::Crossed | MsaModel::TwoFactorInteractions
    );
    let with_interaction = if !ranges && crossed && d.roles.operator.is_some() {
        ratio(product, product + bias + interaction + within)
    } else {
        None
    };
    let classification = |icc: f64| {
        if icc >= 0.8 {
            1
        } else if icc >= 0.5 {
            2
        } else if icc >= 0.2 {
            3
        } else {
            4
        }
    };
    let sd = within.sqrt();
    let probable_error = Normal::new(0.0, 1.0)
        .map_err(|e| AppError::Stats(e.to_string()))?
        .inverse_cdf(0.75)
        * sd;
    let result = MsaEmpResults {
        basis: if ranges {
            "ranges"
        } else {
            "varianceComponents"
        }
        .into(),
        test_retest_error: sd,
        degrees_of_freedom: df,
        probable_error,
        intraclass_no_bias: no_bias,
        intraclass_with_bias: with_bias,
        intraclass_with_interaction: with_interaction,
        bias_impact: no_bias.zip(with_bias).map(|(a, b)| a - b),
        bias_interaction_impact: no_bias.zip(with_interaction).map(|(a, b)| a - b),
        potential_class: no_bias.map(classification),
        current_class: with_interaction.or(with_bias).map(classification),
    };
    if [
        Some(sd),
        Some(probable_error),
        df,
        no_bias,
        with_bias,
        with_interaction,
    ]
    .into_iter()
    .flatten()
    .any(|v| !v.is_finite())
    {
        return Err(AppError::Stats("EMP numerical overflow".into()));
    }
    Ok(result)
}
