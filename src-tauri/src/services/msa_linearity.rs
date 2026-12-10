use std::collections::BTreeMap;

use statrs::distribution::ContinuousCDF;

use crate::error::AppError;
use crate::models::msa::{MsaExclusion, MsaMetric, MsaPoint, MsaSettings};
use crate::models::msa_emp::{MsaBiasTest, MsaLinearityAnovaRow, MsaLinearityReport};

use super::{mean, ratio, t_distribution, variance, MsaRow};

pub(super) fn unavailable(settings: &MsaSettings, reason: &str) -> MsaLinearityReport {
    MsaLinearityReport {
        confidence_level: settings.confidence_level,
        observations: 0,
        exclusions: vec![],
        statistics: vec![],
        anova: vec![],
        overall_bias: None,
        average_bias: vec![],
        points: vec![],
        warnings: vec![],
        unavailable_reason: Some(reason.into()),
    }
}

fn finite(values: impl IntoIterator<Item = f64>) -> Result<(), AppError> {
    if values.into_iter().any(|v| !v.is_finite()) {
        return Err(AppError::Stats("Linearity numerical overflow".into()));
    }
    Ok(())
}

fn statistic(out: &mut MsaLinearityReport, code: &str, value: Option<f64>) -> Result<(), AppError> {
    finite(value)?;
    out.statistics.push(MsaMetric {
        code: code.into(),
        value,
        unavailable_reason: value.is_none().then(|| "undefinedOrNotConfigured".into()),
    });
    Ok(())
}

fn bias_test(
    values: &[f64],
    reference: Option<f64>,
    confidence: f64,
) -> Result<MsaBiasTest, AppError> {
    let bias = mean(values);
    let df = values.len() - 1;
    let se = (df > 0).then(|| (variance(values) / values.len() as f64).sqrt());
    let t = if df > 0 {
        Some(t_distribution(df)?)
    } else {
        None
    };
    let q = t.as_ref().map(|t| t.inverse_cdf((1.0 + confidence) / 2.0));
    let t_ratio = se.and_then(|se| ratio(bias.abs(), se));
    let lower = se.zip(q).map(|(se, q)| bias - q * se);
    let upper = se.zip(q).map(|(se, q)| bias + q * se);
    let p_value = t_ratio.zip(t).map(|(v, t)| 2.0 * t.sf(v));
    finite(
        [Some(bias), se, t_ratio, lower, upper, p_value]
            .into_iter()
            .flatten(),
    )?;
    Ok(MsaBiasTest {
        reference,
        observations: values.len(),
        bias,
        standard_error: se,
        degrees_of_freedom: df,
        t_ratio,
        lower,
        upper,
        p_value,
    })
}

pub(super) fn compute(
    rows: &[MsaRow],
    settings: &MsaSettings,
) -> Result<MsaLinearityReport, AppError> {
    let mut out = unavailable(settings, "insufficientPairs");
    let mut retained = vec![];
    let mut xs = vec![];
    for r in rows {
        if let Some(x) = r.standard.filter(|v| v.is_finite()) {
            retained.push(r);
            xs.push(x);
        } else {
            out.exclusions.push(MsaExclusion {
                row_id: r.id.clone(),
                reason: if r.standard.is_some() || r.reference.is_some() {
                    "nonFinite"
                } else {
                    "missing"
                }
                .into(),
            });
        }
    }
    out.observations = retained.len();
    if retained.len() < 3 {
        return Ok(out);
    }
    let ys = retained
        .iter()
        .zip(&xs)
        .map(|(r, x)| r.y - x)
        .collect::<Vec<_>>();
    let xm = mean(&xs);
    let ym = mean(&ys);
    let sxx = xs.iter().map(|x| (x - xm).powi(2)).sum::<f64>();
    finite([xm, ym, sxx])?;
    if sxx == 0.0 {
        out.unavailable_reason = Some("constantStandards".into());
        return Ok(out);
    }
    let sxy = xs
        .iter()
        .zip(&ys)
        .map(|(x, y)| (x - xm) * (y - ym))
        .sum::<f64>();
    let slope = sxy / sxx;
    let intercept = ym - slope * xm;
    let sse = xs
        .iter()
        .zip(&ys)
        .map(|(x, y)| (y - intercept - slope * x).powi(2))
        .sum::<f64>();
    let df = retained.len() - 2;
    let mse = sse / df as f64;
    finite([slope, intercept, mse])?;
    let t = t_distribution(df)?;
    let q = t.inverse_cdf((1.0 + settings.confidence_level) / 2.0);
    let slope_se = (mse / sxx).sqrt();
    let intercept_se = (mse * (1.0 / retained.len() as f64 + xm * xm / sxx)).sqrt();
    let slope_t = ratio(slope.abs(), slope_se);
    let intercept_t = ratio(intercept.abs(), intercept_se);
    for (code, value) in [
        ("slope", Some(slope)),
        ("intercept", Some(intercept)),
        ("averageBias", Some(ym)),
        ("slopeLower", Some(slope - q * slope_se)),
        ("slopeUpper", Some(slope + q * slope_se)),
        ("interceptLower", Some(intercept - q * intercept_se)),
        ("interceptUpper", Some(intercept + q * intercept_se)),
        ("slopePValue", slope_t.map(|v| 2.0 * t.sf(v))),
        ("interceptPValue", intercept_t.map(|v| 2.0 * t.sf(v))),
        ("residualStandardDeviation", Some(mse.sqrt())),
        (
            "linearity",
            settings
                .historical_sigma
                .map(|sigma| slope.abs() * settings.sigma_multiplier * sigma),
        ),
        (
            "linearityPercent",
            settings.historical_sigma.map(|_| 100.0 * slope.abs()),
        ),
    ] {
        statistic(&mut out, code, value)?;
    }
    out.points = retained
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let fitted = intercept + slope * xs[i];
            let se = (mse * (1.0 / retained.len() as f64 + (xs[i] - xm).powi(2) / sxx)).sqrt();
            finite([fitted, se, fitted - q * se, fitted + q * se])?;
            Ok(MsaPoint {
                row_id: r.id.clone(),
                x: xs[i],
                y: ys[i],
                group: r.part.clone(),
                fitted: Some(fitted),
                lower: Some(fitted - q * se),
                upper: Some(fitted + q * se),
            })
        })
        .collect::<Result<Vec<_>, AppError>>()?;
    let mut references: BTreeMap<String, (f64, Vec<f64>)> = BTreeMap::new();
    for (&x, &y) in xs.iter().zip(&ys) {
        references
            .entry(x.to_string())
            .or_insert_with(|| (x, vec![]))
            .1
            .push(y);
    }
    for (reference, (x, values)) in references {
        let bias = bias_test(&values, Some(x), settings.confidence_level)?;
        statistic(&mut out, &format!("biasAt:{reference}"), Some(bias.bias))?;
        if values.len() > 1 {
            statistic(&mut out, &format!("biasLowerAt:{reference}"), bias.lower)?;
            statistic(&mut out, &format!("biasUpperAt:{reference}"), bias.upper)?;
            statistic(&mut out, &format!("biasPValueAt:{reference}"), bias.p_value)?;
        }
        out.average_bias.push(bias);
    }
    statistic(&mut out, "slopeTRatio", slope_t)?;
    statistic(&mut out, "interceptTRatio", intercept_t)?;
    let ssr = slope * sxy;
    let sst = ys.iter().map(|y| (y - ym).powi(2)).sum::<f64>();
    finite([ssr, sst])?;
    let f_ratio = ratio(ssr, mse);
    out.anova = vec![
        MsaLinearityAnovaRow {
            source: "regression".into(),
            degrees_of_freedom: 1,
            sum_squares: ssr,
            mean_square: Some(ssr),
            f_ratio,
            p_value: slope_t.map(|v| 2.0 * t.sf(v)),
        },
        MsaLinearityAnovaRow {
            source: "error".into(),
            degrees_of_freedom: df,
            sum_squares: sse,
            mean_square: Some(mse),
            f_ratio: None,
            p_value: None,
        },
        MsaLinearityAnovaRow {
            source: "total".into(),
            degrees_of_freedom: retained.len() - 1,
            sum_squares: sst,
            mean_square: None,
            f_ratio: None,
            p_value: None,
        },
    ];
    out.overall_bias = Some(bias_test(&ys, None, settings.confidence_level)?);
    out.unavailable_reason = None;
    if mse == 0.0 {
        out.warnings.push("zeroResidualVariation".into());
    }
    out.warnings
        .push("linearityRequiresIndependentRepeatedStandards".into());
    Ok(out)
}
