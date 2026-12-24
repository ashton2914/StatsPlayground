use statrs::distribution::{ContinuousCDF, Normal};

use super::{invalid, t_distribution, MsaRow};
use crate::error::AppError;
use crate::models::msa::*;

pub(super) fn compute(
    settings: &MsaSettings,
    rows: &[MsaRow],
    result: &MsaResponse,
) -> Result<MsaTypeIReport, AppError> {
    let metric = |code: &str| {
        result
            .metrics
            .iter()
            .find(|m| m.code == code)
            .and_then(|m| m.value)
    };
    let mean = metric("mean").ok_or_else(|| invalid("Type I mean unavailable"))?;
    let sd = metric("standardDeviation").ok_or_else(|| invalid("Type I deviation unavailable"))?;
    let reference = metric("reference").ok_or_else(|| invalid("Type I reference unavailable"))?;
    let bias = metric("bias").ok_or_else(|| invalid("Type I bias unavailable"))?;
    let endpoint_change =
        metric("endpointChange").ok_or_else(|| invalid("Type I endpoint change unavailable"))?;
    let cg = metric("cg");
    let cgk = metric("cgk");
    let criteria = settings.type_i_criteria.clone().unwrap_or_default();
    let reason = if settings.tolerance.is_none() {
        Some("toleranceRequired")
    } else if sd == 0.0 {
        Some("zeroVariation")
    } else if cg.is_none() || cgk.is_none() {
        Some("numericalUnavailable")
    } else {
        None
    };
    let status = match (reason, cg, cgk) {
        (None, Some(a), Some(b)) if a >= criteria.pass_minimum && b >= criteria.pass_minimum => {
            "pass"
        }
        (None, Some(a), Some(b))
            if a >= criteria.conditional_minimum && b >= criteria.conditional_minimum =>
        {
            "conditional"
        }
        (None, Some(_), Some(_)) => "fail",
        _ => "notAssessed",
    };
    let n = rows.len() as f64;
    let x_mean = (n - 1.0) / 2.0;
    let sxx = n * (n * n - 1.0) / 12.0;
    // Center translated values so a large measurement origin cannot erase small differences.
    let origin = rows[0].y;
    let translated_mean = rows.iter().map(|r| r.y - origin).sum::<f64>() / n;
    let scaled = rows
        .iter()
        .map(|r| {
            if sd > 0.0 {
                ((r.y - origin) - translated_mean) / sd
            } else {
                0.0
            }
        })
        .collect::<Vec<_>>();
    let scaled_slope = scaled
        .iter()
        .enumerate()
        .map(|(i, y)| (i as f64 - x_mean) * y)
        .sum::<f64>()
        / sxx;
    let slope = scaled_slope * sd;
    let residual = scaled
        .iter()
        .enumerate()
        .map(|(i, y)| (y - scaled_slope * (i as f64 - x_mean)).powi(2))
        .sum::<f64>();
    let mut trend_reason = if sd == 0.0 {
        Some("zeroVariation")
    } else if residual <= f64::EPSILON * n {
        Some("zeroResidualVariation")
    } else {
        None
    };
    let mut interval = None;
    if trend_reason.is_none() {
        let critical =
            t_distribution(rows.len() - 2)?.inverse_cdf((1.0 + settings.confidence_level) / 2.0);
        let margin = critical * (residual / (n - 2.0) / sxx).sqrt() * sd;
        if (slope - margin).is_finite() && (slope + margin).is_finite() {
            interval = Some((slope - margin, slope + margin));
        } else {
            trend_reason = Some("numericalUnavailable");
        }
    }
    if !slope.is_finite() {
        trend_reason = Some("numericalUnavailable");
    }
    let mut sorted = rows.iter().collect::<Vec<_>>();
    sorted.sort_by(|a, b| {
        a.y.total_cmp(&b.y)
            .then_with(|| a.order.total_cmp(&b.order))
    });
    let normal = Normal::new(0.0, 1.0).map_err(|e| AppError::Stats(e.to_string()))?;
    let qq = sorted
        .iter()
        .enumerate()
        .map(|(i, r)| MsaTypeIQqPoint {
            quantile: normal.inverse_cdf((i as f64 + 1.0 - 0.375) / (n + 0.25)),
            value: r.y,
            row_id: r.id.clone(),
        })
        .collect();
    let m2 = scaled.iter().map(|z| z * z).sum::<f64>() / n;
    let skewness = (sd > 0.0)
        .then(|| scaled.iter().map(|z| z.powi(3)).sum::<f64>() / n / m2.powf(1.5))
        .filter(|v| v.is_finite());
    let excess_kurtosis = (sd > 0.0)
        .then(|| scaled.iter().map(|z| z.powi(4)).sum::<f64>() / n / (m2 * m2) - 3.0)
        .filter(|v| v.is_finite());
    let mut recommendations = Vec::new();
    if settings.tolerance.is_none() {
        recommendations.push("provideTolerance".into());
    }
    if sd == 0.0 {
        recommendations.push("reviewResolution".into());
    }
    if cg.is_some_and(|v| v < criteria.pass_minimum) {
        recommendations.push("reviewRepeatability".into());
    }
    if bias != 0.0
        && cgk
            .zip(cg)
            .is_some_and(|(k, c)| k < c && k < criteria.pass_minimum)
    {
        recommendations.push("reviewBias".into());
    }
    if interval.is_some_and(|(lo, hi)| lo > 0.0 || hi < 0.0)
        || trend_reason == Some("zeroResidualVariation") && slope != 0.0
    {
        recommendations.push("reviewSequence".into());
    }
    recommendations.push("confirmProtocol".into());
    Ok(MsaTypeIReport {
        status: status.into(),
        reason: reason.map(str::to_string),
        criteria,
        confidence_level: settings.confidence_level,
        mean,
        reference,
        bias,
        standard_deviation: sd,
        cg,
        cgk,
        endpoint_change,
        trend_slope: slope.is_finite().then_some(slope),
        trend_lower: interval.map(|v| v.0),
        trend_upper: interval.map(|v| v.1),
        trend_reason: trend_reason.map(str::to_string),
        qq,
        skewness,
        excess_kurtosis,
        distribution_reason: if sd == 0.0 {
            Some("zeroVariation".into())
        } else if skewness.is_none() || excess_kurtosis.is_none() {
            Some("numericalUnavailable".into())
        } else {
            None
        },
        recommendations,
    })
}
