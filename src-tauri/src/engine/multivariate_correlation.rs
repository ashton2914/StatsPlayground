use statrs::distribution::{ContinuousCDF, Normal, StudentsT};

use crate::engine::correlation::{correlate, StatisticalMethod};
use crate::error::AppError;
use crate::models::multivariate_correlation::*;
use crate::services::multivariate_data::NumericSnapshot;

fn tie_sums(values: &[f64]) -> (f64, f64, f64) {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let (mut pairs, mut triples, mut weighted) = (0., 0., 0.);
    let mut start = 0;
    while start < sorted.len() {
        let mut end = start + 1;
        while end < sorted.len() && sorted[end] == sorted[start] {
            end += 1;
        }
        let t = (end - start) as f64;
        pairs += t * (t - 1.) / 2.;
        triples += t * (t - 1.) * (t - 2.);
        weighted += t * (t - 1.) * (2. * t + 5.);
        start = end;
    }
    (pairs, triples, weighted)
}

pub fn compute(
    definition: &MultivariateCorrelationDefinition,
    snapshot: &NumericSnapshot,
) -> Result<MultivariateCorrelationResult, AppError> {
    let p = snapshot.columns.len();
    let n = snapshot.row_ids.len();
    if n.saturating_mul(p).saturating_mul(p) > 20_000_000 {
        return Err(AppError::InvalidParam("Correlation exceeds the 20000000 row-column-pair work budget; explicitly reduce rows or variables".into()));
    }
    let complete = (0..n)
        .map(|row| snapshot.columns.iter().all(|c| c[row].is_some()))
        .collect::<Vec<_>>();
    let columns = snapshot
        .columns
        .iter()
        .map(|column| {
            column
                .iter()
                .enumerate()
                .map(|(row, value)| {
                    if definition.missing_policy == MissingPolicy::Pairwise || complete[row] {
                        *value
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let method = match definition.method {
        CorrelationMethod::Pearson => StatisticalMethod::Pearson,
        CorrelationMethod::Spearman => StatisticalMethod::Spearman,
        CorrelationMethod::Kendall => StatisticalMethod::Kendall,
    };
    let normal = Normal::new(0., 1.).map_err(|e| AppError::Stats(e.to_string()))?;
    let mut matrix = vec![
        vec![
            CorrelationCell {
                coefficient: None,
                count: 0,
                reason: None
            };
            p
        ];
        p
    ];
    let mut pairs = Vec::new();
    let mut tied = false;
    let mut small_rank_sample = false;
    for left in 0..p {
        for right in left..p {
            let out = correlate(&columns[left], &columns[right], method);
            let values = columns[left]
                .iter()
                .zip(&columns[right])
                .filter_map(|(x, y)| Some(((*x)?, (*y)?)))
                .collect::<Vec<_>>();
            let count = values.len();
            let constant = values.first().is_some_and(|(x, y)| {
                values.iter().all(|(a, _)| a == x) || values.iter().all(|(_, b)| b == y)
            });
            let reason = if count < 2 {
                Some("insufficient")
            } else if constant {
                Some("constant")
            } else if out.coefficient.is_none() {
                Some("numericalFailure")
            } else {
                None
            }
            .map(str::to_string);
            let cell = CorrelationCell {
                coefficient: out.coefficient,
                count,
                reason: reason.clone(),
            };
            matrix[left][right] = cell.clone();
            matrix[right][left] = cell;
            if left == right {
                continue;
            }
            let mut pair = CorrelationPair {
                left,
                right,
                coefficient: out.coefficient,
                count,
                reason,
                p_value: None,
                p_reason: None,
                adjusted_p_value: None,
                significant: None,
                confidence_interval: None,
                interval_reason: None,
            };
            let (xs, ys): (Vec<_>, Vec<_>) = values.iter().copied().unzip();
            let tx = tie_sums(&xs);
            let ty = tie_sums(&ys);
            tied |= tx.0 > 0. || ty.0 > 0.;
            small_rank_sample |= count < 30;
            if let Some(r) = pair.coefficient {
                if count < 3 {
                    pair.p_reason = Some("insufficientInference".into());
                } else if definition.method == CorrelationMethod::Kendall {
                    let nf = count as f64;
                    let m = nf * (nf - 1.);
                    let variance = (m * (2. * nf + 5.) - tx.2 - ty.2) / 18.
                        + 2. * tx.0 * ty.0 / m
                        + tx.1 * ty.1 / (9. * m * (nf - 2.));
                    if variance > 0. && variance.is_finite() {
                        let score = r * ((m / 2. - tx.0) * (m / 2. - ty.0)).sqrt();
                        pair.p_value =
                            Some((2. * normal.sf(score.abs() / variance.sqrt())).min(1.));
                    } else {
                        pair.p_reason = Some("numericalFailure".into());
                    }
                } else if r.abs() == 1. {
                    pair.p_value = Some(0.);
                } else {
                    let t = StudentsT::new(0., 1., (count - 2) as f64)
                        .map_err(|e| AppError::Stats(e.to_string()))?;
                    let statistic = r.abs() * ((count - 2) as f64 / ((1. - r) * (1. + r))).sqrt();
                    pair.p_value = Some((2. * t.sf(statistic)).min(1.));
                }
                if definition.method != CorrelationMethod::Pearson {
                    pair.interval_reason = Some("rankIntervalDeferred".into());
                } else if count <= 3 {
                    pair.interval_reason = Some("insufficientInterval".into());
                } else if r.abs() == 1. {
                    pair.confidence_interval = Some([r, r]);
                } else {
                    let z = r.atanh();
                    let margin = normal.inverse_cdf((1. + definition.confidence_level) / 2.)
                        / ((count - 3) as f64).sqrt();
                    pair.confidence_interval = Some([(z - margin).tanh(), (z + margin).tanh()]);
                }
            } else {
                pair.p_reason = pair.reason.clone();
                pair.interval_reason = pair.reason.clone();
            }
            pairs.push(pair);
        }
    }
    let mut tests = pairs
        .iter()
        .enumerate()
        .filter_map(|(index, pair)| pair.p_value.map(|p| (index, p)))
        .collect::<Vec<_>>();
    tests.sort_by(|a, b| a.1.total_cmp(&b.1));
    // Unavailable planned comparisons remain in the family, conservatively.
    let test_family_size = pairs.len();
    let mut previous: f64 = 0.;
    for (rank, &(index, value)) in tests.iter().enumerate() {
        let adjusted = if definition.p_adjustment == PAdjustment::Holm {
            previous = previous.max((value * (test_family_size - rank) as f64).min(1.));
            previous
        } else {
            value
        };
        pairs[index].adjusted_p_value = Some(adjusted);
        pairs[index].significant = Some(adjusted <= 1. - definition.confidence_level);
    }
    let mut warnings = Vec::new();
    if definition.p_adjustment == PAdjustment::None {
        warnings.push("unadjustedTests".into());
    }
    if definition.missing_policy == MissingPolicy::Pairwise {
        warnings.push("pairwiseNotPsd".into());
    }
    if definition.method != CorrelationMethod::Pearson {
        warnings.push("approximateRankInference".into());
        if tied {
            warnings.push("tiedRanks".into());
        }
        if small_rank_sample {
            warnings.push("smallRankSample".into());
        }
    }
    if pairs.iter().any(|pair| pair.reason.is_some()) {
        warnings.push("unavailablePairs".into());
    }
    // Systematic display sample spans the worksheet; statistics above use every eligible row.
    let eligible = (0..n)
        .filter(|&i| definition.missing_policy == MissingPolicy::Pairwise || complete[i])
        .collect::<Vec<_>>();
    let display_count = eligible.len().min(500);
    let display_rows = (0..display_count)
        .map(|i| {
            let row = eligible[i * eligible.len() / display_count];
            CorrelationDisplayRow {
                row_id: snapshot.row_ids[row].clone(),
                values: columns.iter().map(|c| c[row]).collect(),
            }
        })
        .collect();
    Ok(MultivariateCorrelationResult {
        total_rows: n,
        complete_rows: complete.iter().filter(|&&b| b).count(),
        missing_counts: snapshot.missing_counts.clone(),
        non_finite_counts: snapshot.non_finite_counts.clone(),
        matrix,
        pairs,
        test_family_size,
        display_rows,
        display_sampled: eligible.len() > display_count,
        warnings,
    })
}
