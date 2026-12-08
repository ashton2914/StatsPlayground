use std::collections::{BTreeMap, BTreeSet};

use statrs::function::gamma::ln_gamma;

use crate::error::AppError;
use crate::models::msa::*;

use super::{mean, variance, MsaRow};

pub(super) fn gauge(d: &MsaDefinition, rows: &[MsaRow]) -> Result<MsaGaugeCharts, AppError> {
    let nested = matches!(
        d.settings.model,
        MsaModel::Nested | MsaModel::NestedThenCrossed
    );
    let mut groups = BTreeMap::new();
    for row in rows {
        groups
            .entry((&row.operator, &row.part, &row.third))
            .or_insert_with(Vec::new)
            .push(row);
    }
    let mut subgroups = Vec::new();
    for ((operator, part, third), group) in groups {
        let values = group.iter().map(|r| r.y).collect::<Vec<_>>();
        let id = serde_json::to_string(&(operator, part, third))
            .map_err(|e| AppError::Stats(e.to_string()))?;
        let part_id = serde_json::to_string(&(nested.then_some(operator), part))
            .map_err(|e| AppError::Stats(e.to_string()))?;
        let series_id = serde_json::to_string(&(operator, third))
            .map_err(|e| AppError::Stats(e.to_string()))?;
        subgroups.push(MsaChartSubgroup {
            id,
            part_id,
            series_id,
            operator: operator.clone(),
            part: part.clone(),
            third: d.roles.third.as_ref().map(|_| third.clone()),
            count: values.len(),
            mean: mean(&values),
            range: (values.len() > 1).then(|| {
                values.iter().copied().fold(f64::NEG_INFINITY, f64::max)
                    - values.iter().copied().fold(f64::INFINITY, f64::min)
            }),
            standard_deviation: (values.len() > 1).then(|| variance(&values).sqrt()),
            observations: group
                .iter()
                .map(|r| MsaChartObservation {
                    row_id: r.id.clone(),
                    value: r.y,
                })
                .collect(),
        });
    }
    let n = subgroups.first().map_or(0, |g| g.count);
    let one_factor = d.settings.method == Some(MsaMethod::Emp) && d.roles.operator.is_none();
    let reason = if d.roles.third.is_some()
        || (d.settings.model != MsaModel::Crossed
            && !(one_factor && d.settings.model == MsaModel::Main))
    {
        Some("modelLimitsUnsupported")
    } else if n < 2 || subgroups.iter().any(|g| g.count < 2) {
        Some("singletonLimits")
    } else if subgroups.iter().any(|g| g.count != n) {
        Some("unbalancedLimits")
    } else if d.settings.chart_dispersion_type == MsaChartDispersionType::Range && n > 10 {
        Some("rangeConstantsUnsupported")
    } else {
        let ops = rows.iter().map(|r| &r.operator).collect::<BTreeSet<_>>();
        let parts = rows.iter().map(|r| &r.part).collect::<BTreeSet<_>>();
        ((!one_factor && ops.len() < 2)
            || parts.len() < 2
            || subgroups.len() != ops.len() * parts.len())
        .then_some("incompleteLimits")
    };
    let dispersion_values = subgroups
        .iter()
        .filter_map(|g| match d.settings.chart_dispersion_type {
            MsaChartDispersionType::Range => g.range,
            MsaChartDispersionType::StandardDeviation => g.standard_deviation,
        })
        .collect::<Vec<_>>();
    let mut operators = BTreeMap::new();
    for row in rows {
        operators
            .entry((&row.operator, &row.third))
            .or_insert_with(Vec::new)
            .push(row.y);
    }
    let thirds = subgroups
        .iter()
        .map(|g| g.third.clone())
        .collect::<BTreeSet<_>>();
    let facet_centers = thirds
        .into_iter()
        .map(|third| {
            let groups = subgroups
                .iter()
                .filter(|g| g.third == third)
                .collect::<Vec<_>>();
            let means = groups.iter().map(|g| g.mean).collect::<Vec<_>>();
            let dispersion = groups
                .iter()
                .filter_map(|g| match d.settings.chart_dispersion_type {
                    MsaChartDispersionType::Range => g.range,
                    MsaChartDispersionType::StandardDeviation => g.standard_deviation,
                })
                .collect::<Vec<_>>();
            MsaFacetCenter {
                third,
                mean: mean(&means),
                dispersion: (!dispersion.is_empty()).then(|| mean(&dispersion)),
            }
        })
        .collect();
    let mut out = MsaGaugeCharts {
        facet_centers,
        mean_center: mean(&subgroups.iter().map(|g| g.mean).collect::<Vec<_>>()),
        dispersion_center: (!dispersion_values.is_empty()).then(|| mean(&dispersion_values)),
        operator_means: operators
            .into_iter()
            .map(|((operator, third), values)| MsaOperatorMean {
                operator: operator.clone(),
                third: d.roles.third.as_ref().map(|_| third.clone()),
                mean: mean(&values),
                count: values.len(),
            })
            .collect(),
        subgroups,
        nested_parts: nested,
        interaction_supported: !nested && d.settings.model != MsaModel::CrossedThenNested,
        mean_limits: None,
        dispersion_limits: None,
        limits_unavailable_reason: reason.map(str::to_owned),
    };
    if reason.is_none() {
        let center = mean(&dispersion_values);
        if center == 0.0 {
            out.limits_unavailable_reason = Some("zeroDispersionLimits".into());
            return Ok(out);
        }
        let (a, low, high) = match d.settings.chart_dispersion_type {
            MsaChartDispersionType::Range => {
                // NIST/SEMATECH X-bar/R constants, n = 2..10.
                const A2: [f64; 9] = [
                    1.880, 1.023, 0.729, 0.577, 0.483, 0.419, 0.373, 0.337, 0.308,
                ];
                const D3: [f64; 9] = [0.0, 0.0, 0.0, 0.0, 0.0, 0.076, 0.136, 0.184, 0.223];
                const D4: [f64; 9] = [
                    3.267, 2.575, 2.282, 2.115, 2.004, 1.924, 1.864, 1.816, 1.777,
                ];
                (A2[n - 2], D3[n - 2], D4[n - 2])
            }
            MsaChartDispersionType::StandardDeviation => {
                let nf = n as f64;
                let c4 = (2.0 / (nf - 1.0)).sqrt()
                    * (ln_gamma(nf / 2.0) - ln_gamma((nf - 1.0) / 2.0)).exp();
                let delta = 3.0 * (1.0 - c4 * c4).max(0.0).sqrt() / c4;
                (3.0 / (c4 * nf.sqrt()), (1.0 - delta).max(0.0), 1.0 + delta)
            }
        };
        let grand_mean = mean(&out.subgroups.iter().map(|g| g.mean).collect::<Vec<_>>());
        out.mean_limits = Some(MsaChartLimits {
            center: grand_mean,
            lower: grand_mean - a * center,
            upper: grand_mean + a * center,
        });
        out.dispersion_limits = Some(MsaChartLimits {
            center,
            lower: low * center,
            upper: high * center,
        });
    }
    Ok(out)
}

pub(super) fn histogram(rows: &[MsaRow], reference: f64) -> MsaHistogram {
    let values = rows.iter().map(|r| r.y).collect::<Vec<_>>();
    let lo = values.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let count = if hi == lo {
        1
    } else {
        (values.len() as f64).sqrt().ceil() as usize
    }
    .min(30);
    let width = if hi == lo {
        (lo.abs() * 0.01).max(1.0)
    } else {
        (hi - lo) / count as f64
    };
    let start = if hi == lo { lo - width / 2.0 } else { lo };
    let mut bins = (0..count)
        .map(|i| MsaHistogramBin {
            lower: start + i as f64 * width,
            upper: start + (i + 1) as f64 * width,
            count: 0,
        })
        .collect::<Vec<_>>();
    for value in &values {
        let i = (((value - start) / width).floor() as usize).min(count - 1);
        bins[i].count += 1;
    }
    MsaHistogram {
        bins,
        mean: mean(&values),
        reference,
    }
}

pub(super) fn confusion(rows: &[MsaRow]) -> Vec<MsaConfusionCell> {
    let mut counts = BTreeMap::new();
    for row in rows {
        if let Some(reference) = &row.reference {
            *counts
                .entry((&row.operator, reference, &row.response))
                .or_insert(0) += 1;
        }
    }
    counts
        .into_iter()
        .map(|((operator, reference, rating), count)| MsaConfusionCell {
            operator: operator.clone(),
            reference: reference.clone(),
            rating: rating.clone(),
            count,
        })
        .collect()
}

pub(super) fn stability(points: &[MsaPoint], excluded: bool) -> MsaStabilityCharts {
    let mut individuals = points
        .iter()
        .filter(|p| p.group == "individuals")
        .cloned()
        .collect::<Vec<_>>();
    let mut moving_ranges = points
        .iter()
        .filter(|p| p.group == "movingRange")
        .cloned()
        .collect::<Vec<_>>();
    let zero = moving_ranges.iter().all(|p| p.y == 0.0);
    let reason = if excluded {
        Some("excludedStability")
    } else if zero {
        Some("zeroDispersionLimits")
    } else {
        None
    };
    let limits = |points: &[MsaPoint]| {
        points.first().and_then(|p| {
            Some(MsaChartLimits {
                center: p.fitted?,
                lower: p.lower?,
                upper: p.upper?,
            })
        })
    };
    let individual_limits = reason.is_none().then(|| limits(&individuals)).flatten();
    let moving_range_limits = reason.is_none().then(|| limits(&moving_ranges)).flatten();
    if reason.is_some() {
        for p in individuals.iter_mut().chain(moving_ranges.iter_mut()) {
            p.fitted = None;
            p.lower = None;
            p.upper = None;
        }
    }
    if excluded {
        moving_ranges.clear();
    }
    MsaStabilityCharts {
        individuals,
        moving_ranges,
        individual_limits,
        moving_range_limits,
        limits_unavailable_reason: reason.map(str::to_owned),
    }
}

pub(super) fn validate(charts: &MsaCharts) -> Result<(), AppError> {
    let finite_limits = |limits: &Option<MsaChartLimits>| {
        limits.as_ref().is_none_or(|l| {
            [l.center, l.lower, l.upper].iter().all(|v| v.is_finite())
                && l.lower <= l.center
                && l.center <= l.upper
        })
    };
    if charts.gauge.as_ref().is_some_and(|g| {
        !g.mean_center.is_finite()
            || g.dispersion_center.is_some_and(|v| !v.is_finite())
            || g.facet_centers
                .iter()
                .any(|m| !m.mean.is_finite() || m.dispersion.is_some_and(|v| !v.is_finite()))
            || g.operator_means.iter().any(|m| !m.mean.is_finite())
            || !finite_limits(&g.mean_limits)
            || !finite_limits(&g.dispersion_limits)
            || g.subgroups.iter().any(|s| {
                !s.mean.is_finite()
                    || [s.range, s.standard_deviation]
                        .into_iter()
                        .flatten()
                        .any(|v| !v.is_finite())
            })
    }) || charts.histogram.as_ref().is_some_and(|h| {
        !h.mean.is_finite()
            || !h.reference.is_finite()
            || h.bins
                .iter()
                .any(|b| !b.lower.is_finite() || !b.upper.is_finite() || b.upper <= b.lower)
    }) || charts.stability.as_ref().is_some_and(|s| {
        !finite_limits(&s.individual_limits) || !finite_limits(&s.moving_range_limits)
    }) {
        return Err(AppError::Stats("MSA chart numerical overflow".into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn definition() -> MsaDefinition {
        let examples: serde_json::Value = serde_json::from_str(include_str!(
            "../../../built-in-skills/sp-msa-analyze/references/examples.json"
        ))
        .unwrap();
        serde_json::from_value(examples["examples"][0]["draft"]["definition"].clone()).unwrap()
    }

    fn row(y: f64, op: &str, part: &str, id: usize) -> MsaRow {
        MsaRow {
            id: id.to_string(),
            response: y.to_string(),
            y,
            operator: op.into(),
            part: part.into(),
            third: String::new(),
            reference: None,
            standard: None,
            order: id as f64,
        }
    }

    fn balanced() -> Vec<MsaRow> {
        let mut rows = vec![];
        for (op, part, center) in [
            ("A", "P", 0.0),
            ("A", "Q", 10.0),
            ("B", "P", 20.0),
            ("B", "Q", 30.0),
        ] {
            for value in [center - 1.0, center + 1.0] {
                rows.push(row(value, op, part, rows.len() + 1));
            }
        }
        rows
    }

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-10, "{a} != {b}");
    }

    #[test]
    fn msa_chart_subgroups_xbar_r_and_s_independent_known_answers() {
        let mut d = definition();
        let rows = balanced();
        let r = gauge(&d, &rows).unwrap();
        assert_eq!(r.subgroups.len(), 4);
        assert_eq!(r.subgroups[0].observations[1].row_id, "2");
        near(r.subgroups[0].mean, 0.0);
        near(r.subgroups[0].range.unwrap(), 2.0);
        near(r.subgroups[0].standard_deviation.unwrap(), 2.0_f64.sqrt());
        near(r.operator_means[0].mean, 5.0);
        near(r.mean_limits.as_ref().unwrap().lower, 15.0 - 1.880 * 2.0);
        near(r.dispersion_limits.as_ref().unwrap().upper, 6.534);
        near(r.dispersion_limits.as_ref().unwrap().lower, 0.0);
        d.settings.chart_dispersion_type = MsaChartDispersionType::StandardDeviation;
        let s = gauge(&d, &rows).unwrap();
        let c4 = (2.0 / std::f64::consts::PI).sqrt();
        near(s.mean_limits.as_ref().unwrap().upper, 15.0 + 3.0 / c4);
        near(
            s.dispersion_limits.as_ref().unwrap().upper,
            2.0_f64.sqrt() * (1.0 + 3.0 * (1.0 - 2.0 / std::f64::consts::PI).sqrt() / c4),
        );
        near(s.dispersion_limits.as_ref().unwrap().lower, 0.0);
    }

    #[test]
    fn msa_chart_limits_reject_unbalanced_singleton_constant_and_unsupported_models() {
        let mut d = definition();
        let mut rows = balanced();
        rows.push(row(2.0, "A", "P", 9));
        let unequal = gauge(&d, &rows).unwrap();
        assert_eq!(
            unequal.limits_unavailable_reason.as_deref(),
            Some("unbalancedLimits")
        );
        assert!(unequal.mean_limits.is_none());
        rows.pop();
        rows.pop();
        assert_eq!(
            gauge(&d, &rows)
                .unwrap()
                .limits_unavailable_reason
                .as_deref(),
            Some("singletonLimits")
        );
        for row in &mut rows {
            row.y = 0.0;
        }
        rows.push(row(0.0, "B", "Q", 8));
        let zero = gauge(&d, &rows).unwrap();
        assert_eq!(
            zero.limits_unavailable_reason.as_deref(),
            Some("zeroDispersionLimits")
        );
        assert_eq!(zero.dispersion_center, Some(0.0));
        assert_eq!(zero.subgroups[0].range, Some(0.0));
        for model in [
            MsaModel::Main,
            MsaModel::Nested,
            MsaModel::CrossedThenNested,
            MsaModel::NestedThenCrossed,
        ] {
            d.settings.model = model;
            let chart = gauge(&d, &balanced()).unwrap();
            assert!(chart.mean_limits.is_none());
            assert_eq!(
                chart.limits_unavailable_reason.as_deref(),
                Some("modelLimitsUnsupported")
            );
        }
    }

    #[test]
    fn msa_chart_ids_are_collision_safe_and_third_factor_centers_are_separate() {
        let mut d = definition();
        d.settings.model = MsaModel::Nested;
        d.roles.third = Some(d.roles.part.clone().unwrap());
        let mut rows = vec![
            row(0.0, "A", "B/C", 1),
            row(2.0, "A", "B/C", 2),
            row(10.0, "A/B", "C", 3),
            row(14.0, "A/B", "C", 4),
        ];
        for row in rows.iter_mut().skip(2) {
            row.third = "second".into();
        }
        let charts = gauge(&d, &rows).unwrap();
        assert_ne!(charts.subgroups[0].id, charts.subgroups[1].id);
        assert_ne!(charts.subgroups[0].part_id, charts.subgroups[1].part_id);
        assert_ne!(charts.subgroups[0].series_id, charts.subgroups[1].series_id);
        assert!(!charts.interaction_supported);
        near(charts.facet_centers[0].mean, 1.0);
        near(charts.facet_centers[1].mean, 12.0);
        near(charts.facet_centers[1].dispersion.unwrap(), 4.0);
        assert_eq!(
            charts.subgroups.len(),
            2,
            "No Cartesian completion of missing cells"
        );
    }

    #[test]
    fn msa_histogram_endpoints_constant_small_samples_and_overflow() {
        let h = histogram(
            &[
                row(0.0, "", "", 1),
                row(1.0, "", "", 2),
                row(2.0, "", "", 3),
            ],
            0.0,
        );
        assert_eq!(
            h.bins.iter().map(|b| b.count).collect::<Vec<_>>(),
            vec![1, 2]
        );
        near(h.bins[0].lower, 0.0);
        near(h.bins[1].upper, 2.0);
        near(h.mean, 1.0);
        let h = histogram(
            &[
                row(0.0, "", "", 1),
                row(0.0, "", "", 2),
                row(0.0, "", "", 3),
            ],
            0.0,
        );
        assert_eq!(h.bins.len(), 1);
        assert_eq!(h.bins[0].count, 3);
        near(h.bins[0].lower, -0.5);
        near(h.bins[0].upper, 0.5);
        let overflow = histogram(&[row(-f64::MAX, "", "", 1), row(f64::MAX, "", "", 2)], 0.0);
        assert!(validate(&MsaCharts {
            histogram: Some(overflow),
            ..Default::default()
        })
        .is_err());
    }

    #[test]
    fn msa_confusion_uses_categorical_values_and_operator_identity() {
        let mut rows = vec![
            row(0.0, "A/B", "", 1),
            row(0.0, "A/B", "", 2),
            row(0.0, "A", "", 3),
        ];
        for row in &mut rows {
            row.reference = Some("1".into());
            row.response = "2".into();
        }
        let counts = confusion(&rows);
        assert_eq!(counts.len(), 2);
        assert_eq!(
            counts.iter().find(|c| c.operator == "A/B").unwrap().count,
            2
        );
        assert!(counts.iter().all(|c| c.reference == "1" && c.rating == "2"));
        rows.iter_mut().for_each(|r| r.reference = None);
        assert!(confusion(&rows).is_empty());
    }

    #[test]
    fn msa_stability_exclusions_never_bridge_gaps_or_claim_limits() {
        let point = |group: &str, x: f64, y: f64| MsaPoint {
            row_id: x.to_string(),
            x,
            y,
            group: group.into(),
            fitted: Some(1.0),
            lower: Some(0.0),
            upper: Some(2.0),
        };
        let points = vec![
            point("individuals", 2.0, 1.0),
            point("individuals", 10.0, 2.0),
            point("movingRange", 10.0, 1.0),
        ];
        let excluded = stability(&points, true);
        assert!(excluded.individual_limits.is_none());
        assert!(excluded.moving_range_limits.is_none());
        assert!(excluded.moving_ranges.is_empty());
        assert!(excluded
            .individuals
            .iter()
            .all(|p| p.fitted.is_none() && p.lower.is_none() && p.upper.is_none()));
        assert_eq!(
            excluded.limits_unavailable_reason.as_deref(),
            Some("excludedStability")
        );
        let zero = stability(
            &[
                point("individuals", 1.0, 0.0),
                point("movingRange", 2.0, 0.0),
            ],
            false,
        );
        assert!(zero.individual_limits.is_none());
        assert_eq!(zero.individuals[0].y, 0.0);
    }
}
