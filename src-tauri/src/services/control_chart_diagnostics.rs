use super::{evaluate_imr_rules, Observation};
use crate::models::control_chart::*;
use std::collections::BTreeSet;

pub(super) fn summary(
    definition: &ControlChartDefinition,
    charts: &[ControlChartSeries],
    rows: &[Observation],
) -> ControlChartSummary {
    use ControlChartType::*;
    use ControlChartValidationStatus::*;
    let chart_type = definition.chart_type;
    let binomial = matches!(chart_type, P | Np);
    let denominator = matches!(chart_type, P | Np | U);
    let grouped = matches!(chart_type, XbarR | XbarS);
    let total: f64 = rows.iter().map(|r| r.value).sum();
    let exposure: f64 = rows.iter().map(|r| r.size).sum();
    let sample_size = if denominator || grouped {
        let sizes = charts[0]
            .points
            .iter()
            .zip(rows)
            .map(|(p, r)| if grouped { p.count as f64 } else { r.size })
            .collect::<Vec<_>>();
        let minimum = sizes.iter().copied().fold(f64::INFINITY, f64::min);
        let maximum = sizes.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        Some(ControlChartSampleSize {
            minimum,
            maximum,
            constant: minimum == maximum,
        })
    } else {
        None
    };
    let mut validation = Vec::new();
    let mut add = |code: &str, status, observations: Vec<usize>| {
        validation.push(ControlChartValidation {
            code: code.into(),
            status,
            affected_count: observations.len(),
            observations: observations.into_iter().take(20).collect(),
        });
    };
    add("finiteData", Checked, vec![]);
    if binomial {
        add("binomialCounts", Checked, vec![]);
        add(
            if chart_type == Np {
                "constantSampleSize"
            } else {
                "variableSampleSize"
            },
            Checked,
            vec![],
        );
        add("binomialAssumptions", RequiresReview, vec![]);
        let p = total / exposure;
        let sparse = rows
            .iter()
            .enumerate()
            .filter_map(|(i, r)| (r.size * p < 5.0 || r.size * (1.0 - p) < 5.0).then_some(i + 1))
            .collect::<Vec<_>>();
        if !sparse.is_empty() {
            add("sparseBinomial", RequiresReview, sparse);
        }
        if total > 9_007_199_254_740_991.0 || exposure > 9_007_199_254_740_991.0 {
            add("aggregatePrecision", RequiresReview, vec![]);
        }
    } else if grouped {
        add("balancedSubgroups", Checked, vec![]);
        add("measurementAssumptions", RequiresReview, vec![]);
    } else if matches!(chart_type, C | U) {
        add("poissonCounts", Checked, vec![]);
        add(
            if chart_type == C {
                "equalOpportunity"
            } else {
                "poissonAssumptions"
            },
            RequiresReview,
            vec![],
        );
    } else {
        add(
            if matches!(chart_type, Ewma | Cusum) {
                "historicalBaseline"
            } else {
                "measurementAssumptions"
            },
            RequiresReview,
            vec![],
        );
    }
    ControlChartSummary {
        subgroup_count: charts[0].points.len(),
        sample_size,
        total_inspected: binomial.then_some(exposure),
        total_defective: binomial.then_some(total),
        pooled_p: binomial.then_some(total / exposure),
        total_defects: matches!(chart_type, C | U).then_some(total),
        total_opportunity: (chart_type == U).then_some(exposure),
        validation,
    }
}

pub(super) fn diagnostics(
    definition: &ControlChartDefinition,
    charts: &[ControlChartSeries],
) -> Vec<SpcDiagnostics> {
    use ControlChartType::*;
    use SpcRule::Beyond3;
    let settings = definition.imr.as_ref().or(definition.spc.as_ref());
    let default_rules: &[SpcRule] = if matches!(definition.chart_type, Run | Ewma | Cusum) {
        &[]
    } else {
        &[Beyond3]
    };
    let requested = settings
        .map(|s| s.rules.as_slice())
        .unwrap_or(default_rules);
    charts
        .iter()
        .enumerate()
        .map(|(index, chart)| {
            let own_limits = index > 0 || matches!(definition.chart_type, Ewma | Cusum);
            let rules = if own_limits {
                &[Beyond3][..]
            } else {
                requested
            };
            let first = &chart.points[0];
            let attribute = matches!(definition.chart_type, P | Np | C | U);
            let sigma = match definition.chart_type {
                Imr if index == 0 => Some(charts[1].points[0].center / 1.128),
                XbarR | XbarS if index == 0 => {
                    first.upper.map(|upper| (upper - first.center) / 3.0)
                }
                _ => None,
            };
            let mut warnings = Vec::new();
            let mut values = chart.points.iter().map(|p| p.value).collect::<Vec<_>>();
            let (center, scale, available) = if attribute {
                for (value, point) in values.iter_mut().zip(&chart.points) {
                    *value = point.standardized_value.unwrap_or(f64::NAN);
                }
                if rules.iter().any(|r| *r != Beyond3) {
                    warnings.push("attributeRuleQualification".into());
                }
                (0.0, 1.0, values.iter().all(|v| v.is_finite()))
            } else if definition.chart_type == Run {
                (first.center, 1.0, true)
            } else {
                (
                    first.center,
                    sigma.unwrap_or(0.0),
                    sigma.is_some_and(|s| s > 0.0 && s.is_finite()),
                )
            };
            let supplementary = rules
                .iter()
                .copied()
                .filter(|r| *r != Beyond3)
                .collect::<Vec<_>>();
            let mut hits = if available {
                evaluate_imr_rules(&values, center, scale, &supplementary)
            } else {
                if !supplementary.is_empty() {
                    warnings.push("supplementaryUnavailable".into());
                }
                Vec::new()
            };
            if rules.contains(&Beyond3) {
                hits.extend(
                    chart
                        .points
                        .iter()
                        .enumerate()
                        .filter(|(_, p)| p.beyond_limits)
                        .map(|(i, _)| ImrRuleHit {
                            rule: Beyond3,
                            start: i,
                            end: i,
                        }),
                );
            }
            hits.sort_by_key(|h| (h.end, h.rule));
            let criteria = rules
                .iter()
                .map(|&rule| {
                    use SpcRule::*;
                    let zone = match rule {
                        Run8 | Run9 => Some(0.0),
                        TwoOfThree2 => Some(2.0),
                        FourOfFive1 | Within15 | Outside8 => Some(1.0),
                        _ => None,
                    };
                    SpcRuleCriterion {
                        rule,
                        basis: if rule == Beyond3 {
                            SpcEvaluationBasis::Plotted
                        } else if attribute {
                            SpcEvaluationBasis::Standardized
                        } else if matches!(rule, Trend6 | Alternating14) {
                            SpcEvaluationBasis::Ordered
                        } else {
                            SpcEvaluationBasis::Plotted
                        },
                        window_length: super::imr_rules::rule_window_length(rule),
                        lower: zone.filter(|_| available).map(|zone| center - zone * scale),
                        upper: zone.filter(|_| available).map(|zone| center + zone * scale),
                        available: rule == Beyond3 || available,
                    }
                })
                .collect();
            SpcDiagnostics {
                code: chart.code.clone(),
                rules: rules.to_vec(),
                flagged_points: hits.iter().map(|h| h.end).collect::<BTreeSet<_>>().len(),
                sigma,
                hits,
                warnings,
                criteria,
            }
        })
        .collect()
}
