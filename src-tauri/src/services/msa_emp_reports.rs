use crate::error::AppError;
use crate::models::msa::*;
use crate::models::msa_emp::*;

use super::{invalid, variance_component, MsaRow};

pub(super) struct MsaEmpBasis {
    pub part_variance: f64,
    pub bias_variance: f64,
    pub interaction_variance: f64,
    pub repeatability_variance: f64,
    pub model_variance: f64,
    factors: Vec<(String, f64)>,
}

fn finite(values: &[f64]) -> Result<(), AppError> {
    if values.iter().any(|v| !v.is_finite()) {
        return Err(AppError::Stats("EMP report numerical overflow".into()));
    }
    Ok(())
}

pub(super) fn validate_settings(settings: &MsaSettings) -> Result<(), AppError> {
    let Some(options) = &settings.emp_reports else {
        return Ok(());
    };
    if settings.method != Some(MsaMethod::Emp)
        || options.schema_version != 1
        || !options.alpha.is_finite()
        || options.alpha <= 0.0
        || options.alpha >= 1.0
        || options
            .measurement_increment
            .is_some_and(|v| !v.is_finite() || v <= 0.0)
        || [options.lower_tolerance, options.upper_tolerance]
            .into_iter()
            .flatten()
            .any(|v| !v.is_finite())
        || options
            .lower_tolerance
            .zip(options.upper_tolerance)
            .is_some_and(|(lower, upper)| lower >= upper || !(upper - lower).is_finite())
    {
        return Err(invalid("Invalid versioned EMP report settings"));
    }
    if options.lower_tolerance.zip(options.upper_tolerance).is_some_and(|(lower,upper)| {
        let width=upper-lower;
        settings.tolerance.is_some_and(|tolerance| !tolerance.is_finite()
            || (tolerance-width).abs() > 16.0*f64::EPSILON*tolerance.abs().max(width))
    }) {
        return Err(invalid("Explicit tolerance width conflicts with absolute EMP endpoints"));
    }
    if let Some(profile) = &options.shift_profile {
        super::shift::validate(profile)?;
    }
    Ok(())
}

pub(super) fn basis(
    _definition: &MsaDefinition,
    _rows: &[MsaRow],
    out: &MsaResponse,
) -> Result<MsaEmpBasis, AppError> {
    let component = |name| {
        out.components
            .iter()
            .find(|c| c.source == name)
            .map(|c| c.variance)
            .ok_or_else(|| AppError::Stats(format!("Missing EMP report component: {name}")))
    };
    let factors = out
        .components
        .iter()
        .filter(|c| {
            !matches!(
                c.source.as_str(),
                "repeatability" | "reproducibility" | "gaugeRR" | "partVariation" | "totalVariation"
            )
        })
        .map(|c| (c.source.clone(), c.variance))
        .collect::<Vec<_>>();
    let interaction_variance = factors
        .iter()
        .filter(|(name, _)| name.contains('*'))
        .map(|(_, v)| v)
        .sum::<f64>();
    let bias_variance = factors
        .iter()
        .filter(|(name, _)| !name.contains('*') && !matches!(name.as_str(), "part" | "part(operator)"))
        .map(|(_, v)| v)
        .sum::<f64>();
    let reproducibility = component("reproducibility")?;
    let model_variance = component("totalVariation")?;
    if interaction_variance > reproducibility + 1e-10 * model_variance.max(1.0) {
        return Err(AppError::Stats(
            "EMP interaction components exceed reproducibility".into(),
        ));
    }
    let result = MsaEmpBasis {
        part_variance: component("partVariation")?,
        bias_variance,
        interaction_variance,
        repeatability_variance: component("repeatability")?,
        model_variance,
        factors,
    };
    finite(&[
        result.part_variance,
        result.bias_variance,
        result.interaction_variance,
        result.repeatability_variance,
        result.model_variance,
    ])?;
    Ok(result)
}

fn statistic(code: &str, numerator: f64, denominator: f64, scale: f64) -> Result<MsaMetric, AppError> {
    finite(&[numerator, denominator, scale])?;
    let value = if denominator == 0.0 {
        None
    } else {
        let value = (numerator / denominator) * scale;
        finite(&[value])?;
        Some(value)
    };
    Ok(MsaMetric {
        code: code.into(),
        value,
        unavailable_reason: value.is_none().then(|| "zeroDenominator".into()),
    })
}

pub(super) fn gauge_rr(
    basis: &MsaEmpBasis,
    settings: &MsaSettings,
    convention: MsaGrrConvention,
) -> Result<MsaEmpGrrReport, AppError> {
    let includes_interactions = convention == MsaGrrConvention::Aiag
        || settings
            .emp_reports
            .as_ref()
            .is_some_and(|s| s.include_interactions_in_reproducibility);
    let included = if includes_interactions {
        basis.interaction_variance
    } else {
        0.0
    };
    let reproducibility = basis.bias_variance + included;
    let rr = basis.repeatability_variance + reproducibility;
    let components = [
        ("repeatability", basis.repeatability_variance),
        ("reproducibility", reproducibility),
        ("interaction", basis.interaction_variance),
        ("gaugeRR", rr),
        ("partVariation", basis.part_variance),
        ("totalVariation", basis.model_variance),
    ]
    .into_iter()
    .map(|(name, variance)| {
        let component = variance_component(name, variance, basis.model_variance, settings);
        finite(&[
            component.variance,
            component.standard_deviation,
            component.study_variation,
        ])?;
        if component.contribution_percent.is_none() && basis.model_variance > 0.0
            || component.study_percent.is_none() && basis.model_variance > 0.0
            || component.tolerance_percent.is_none() && settings.tolerance.is_some()
        {
            return Err(AppError::Stats("EMP report percentage overflow".into()));
        }
        Ok(component)
    })
    .collect::<Result<Vec<_>, AppError>>()?;
    let mut categories = statistic(
        "distinctCategories",
        basis.part_variance.sqrt(),
        rr.sqrt(),
        1.41,
    )?;
    categories.value = categories.value.map(f64::floor);
    let mut statistics = vec![
        categories,
        statistic("gaugeRRPercent", rr.sqrt(), basis.model_variance.sqrt(), 100.0)?,
    ];
    if let Some(tolerance) = settings.tolerance {
        let study_variation = settings.sigma_multiplier * rr.sqrt();
        statistics.push(statistic("precisionToToleranceRatio", study_variation, tolerance, 1.0)?);
        statistics.push(statistic("gaugeRRTolerancePercent", study_variation, tolerance, 100.0)?);
    }
    if let Some(sigma) = settings.historical_sigma {
        statistics.push(statistic("gaugeRRHistoricalPercent", rr.sqrt(), sigma, 100.0)?);
    }
    let discrimination_ratios = basis
        .factors
        .iter()
        .filter(|(name, _)| !name.contains('*'))
        .map(|(name, variance)| {
            // Sum the other components rather than subtracting nearly equal totals.
            let remaining = basis.repeatability_variance
                + basis
                    .factors
                    .iter()
                    .filter(|(other, _)| other != name)
                    .map(|(_, v)| v)
                    .sum::<f64>();
            let value = if remaining == 0.0 {
                None
            } else {
                let value = (std::f64::consts::SQRT_2 * variance.sqrt() / remaining.sqrt()).hypot(1.0);
                finite(&[value])?;
                Some(value)
            };
            Ok(MsaEmpDiscriminationRatio {
                source: name.clone(),
                value,
                unavailable_reason: value.is_none().then(|| "zeroRemainingVariance".into()),
            })
        })
        .collect::<Result<Vec<_>, AppError>>()?;
    Ok(MsaEmpGrrReport {
        convention,
        includes_interactions,
        model_variance: basis.model_variance,
        excluded_interaction_variance: basis.interaction_variance - included,
        components,
        statistics,
        discrimination_ratios,
    })
}

fn inferred_increment(values: &[f64]) -> Option<f64> {
    if values.is_empty() || values.iter().all(|v| *v == 0.0) {
        return None;
    }
    for exponent in (-12..=12).rev() {
        let increment = 10.0_f64.powi(exponent);
        if values.iter().all(|v| {
            let scaled = v / increment;
            scaled.abs() <= 2.0_f64.powi(40)
                && (scaled - scaled.round()).abs()
                    <= 4.0 * f64::EPSILON * scaled.abs().max(1.0)
        }) {
            return Some(increment);
        }
    }
    None
}

pub(super) fn effective_resolution(
    probable_error: f64,
    values: &[f64],
    increment: Option<f64>,
) -> Result<MsaEmpResolutionReport, AppError> {
    if probable_error < 0.0 || increment.is_some_and(|v| v <= 0.0 || !v.is_finite()) {
        return Err(invalid("EMP probable error and measurement increment must be valid"));
    }
    finite(&[probable_error])?;
    finite(values)?;
    let lower = 0.1 * probable_error;
    let smallest = 0.22 * probable_error;
    let largest = 2.2 * probable_error;
    finite(&[lower, smallest, largest])?;
    let current = increment.or_else(|| inferred_increment(values));
    let unavailable_reason = if probable_error == 0.0 {
        Some("zeroTestRetestError".into())
    } else if current.is_none() {
        Some("incrementNotInferable".into())
    } else {
        None
    };
    let recommendation = match current {
        _ if unavailable_reason.is_some() => "unavailable",
        Some(v) if v < lower => "belowLowerBound",
        Some(v) if v < smallest => "finerThanNecessary",
        Some(v) if v <= largest => "effective",
        Some(_) => "tooCoarse",
        None => "unavailable",
    };
    Ok(MsaEmpResolutionReport {
        current_increment: current,
        increment_source: current.map(|_| if increment.is_some() { "explicit" } else { "inferred" }.into()),
        lower_bound_increment: lower,
        smallest_effective_increment: smallest,
        largest_effective_increment: largest,
        recommendation: recommendation.into(),
        unavailable_reason,
    })
}

pub(super) fn compute(
    definition: &MsaDefinition,
    rows: &[MsaRow],
    out: &MsaResponse,
) -> Result<MsaEmpReports, AppError> {
    let basis = basis(definition, rows, out)?;
    let emp = out.emp.as_ref().ok_or_else(|| AppError::Stats("Missing EMP results".into()))?;
    Ok(MsaEmpReports {
        schema_version: 1,
        emp_gauge_rr: gauge_rr(&basis, &definition.settings, MsaGrrConvention::Emp)?,
        aiag_gauge_rr: gauge_rr(&basis, &definition.settings, MsaGrrConvention::Aiag)?,
        effective_resolution: effective_resolution(
            emp.probable_error,
            &rows.iter().map(|r| r.y).collect::<Vec<_>>(),
            definition.settings.emp_reports.as_ref().and_then(|s| s.measurement_increment),
        )?,
        comparisons: super::emp_comparisons::compute(
            definition, rows, &basis, definition.settings.emp_reports.as_ref().map_or(0.05, |settings| settings.alpha),
        )?,
        linearity: if definition.roles.reference.is_some() {
            super::linearity::compute(rows, &definition.settings)?
        } else { super::linearity::unavailable(&definition.settings, "standardRequired") },
        misclassification: {
            let mean=super::mean(&rows.iter().map(|r| r.y).collect::<Vec<_>>());
            let measurement_variance=basis.bias_variance+basis.interaction_variance+basis.repeatability_variance;
            let limits=definition.settings.emp_reports.as_ref()
                .and_then(|s| s.lower_tolerance.zip(s.upper_tolerance));
            if let Some((lower,upper))=limits {
                super::misclassification::compute(mean,basis.part_variance,measurement_variance,lower,upper)?
            } else { MsaEmpMisclassificationReport {
            mean,
            part_variance: basis.part_variance,
            measurement_variance,
            lower: definition.settings.emp_reports.as_ref().and_then(|s| s.lower_tolerance),
            upper: definition.settings.emp_reports.as_ref().and_then(|s| s.upper_tolerance),
            tolerance_width: None, method: "normal".into(),
            probabilities: vec![], unavailable_reason: Some("absoluteLimitsRequired".into()),
        } } },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn msa_emp_resolution_inference_and_explicit_boundaries() {
        let inferred = effective_resolution(2.0, &[1.1, 1.2, 1.3], None).unwrap();
        assert_eq!(inferred.current_increment, Some(0.1));
        assert_eq!(inferred.increment_source.as_deref(), Some("inferred"));
        let noisy = effective_resolution(2.0, &[1.0, 2.0, 3.0 + f64::EPSILON * 4.0], None).unwrap();
        assert_eq!(noisy.current_increment, Some(1.0));
        for (increment, recommendation) in [
            (0.1, "belowLowerBound"), (0.2, "finerThanNecessary"),
            (0.44, "effective"), (4.4, "effective"), (4.5, "tooCoarse"),
        ] {
            assert_eq!(effective_resolution(2.0, &[], Some(increment)).unwrap().recommendation, recommendation);
        }
        assert_eq!(effective_resolution(2.0, &[0.0], None).unwrap().unavailable_reason.as_deref(), Some("incrementNotInferable"));
        assert_eq!(effective_resolution(0.0, &[1.0], None).unwrap().unavailable_reason.as_deref(), Some("zeroTestRetestError"));
        assert!(effective_resolution(f64::MAX, &[1.0], None).is_err());
        assert!(effective_resolution(2.0, &[f64::NAN], None).is_err());
        assert!(effective_resolution(2.0, &[1.0], Some(f64::INFINITY)).is_err());
    }

    #[test]
    fn msa_emp_report_zero_denominators_and_overflow_are_explicit() {
        let basis = MsaEmpBasis {
            part_variance: 9.0, bias_variance: 0.0, interaction_variance: 0.0,
            repeatability_variance: 0.0, model_variance: 9.0,
            factors: vec![("part".into(), 9.0)],
        };
        let examples: serde_json::Value = serde_json::from_str(include_str!(
            "../../../built-in-skills/sp-msa-analyze/references/examples.json"
        )).unwrap();
        let mut settings: MsaSettings = serde_json::from_value(
            examples["examples"][0]["draft"]["definition"]["settings"].clone()
        ).unwrap();
        let report = gauge_rr(&basis, &settings, MsaGrrConvention::Aiag).unwrap();
        assert_eq!(report.statistics[0].value, None);
        assert_eq!(report.statistics[0].unavailable_reason.as_deref(), Some("zeroDenominator"));
        assert_eq!(report.discrimination_ratios[0].value, None);
        assert_eq!(report.discrimination_ratios[0].unavailable_reason.as_deref(), Some("zeroRemainingVariance"));
        settings.sigma_multiplier = f64::MAX;
        assert!(gauge_rr(&basis, &settings, MsaGrrConvention::Aiag).is_err());
    }
}
