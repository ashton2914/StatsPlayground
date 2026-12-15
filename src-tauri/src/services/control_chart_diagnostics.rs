use super::{evaluate_imr_rules, Observation};
use crate::models::control_chart::*;
use std::collections::BTreeSet;

pub(super) fn diagnostics(
    definition: &ControlChartDefinition,
    charts: &[ControlChartSeries],
    rows: &[Observation],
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
                for ((value, point), row) in values.iter_mut().zip(&chart.points).zip(rows) {
                    let variance = match definition.chart_type {
                        P => point.center * (1.0 - point.center) / row.size,
                        Np => point.center * (1.0 - point.center / row.size),
                        U => point.center / row.size,
                        _ => point.center,
                    };
                    *value = if variance > 0.0 && variance.is_finite() {
                        (point.value - point.center) / variance.sqrt()
                    } else {
                        f64::NAN
                    };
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
            SpcDiagnostics {
                code: chart.code.clone(),
                rules: rules.to_vec(),
                flagged_points: hits.iter().map(|h| h.end).collect::<BTreeSet<_>>().len(),
                sigma,
                hits,
                warnings,
            }
        })
        .collect()
}
