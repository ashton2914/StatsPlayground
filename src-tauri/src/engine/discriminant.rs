use super::multivariate_validation::{make_validation_folds, ValidationDefinition};
use crate::error::AppError;
use crate::models::discriminant::*;
use crate::services::multivariate_data::NumericSnapshot;
use nalgebra::{DMatrix, DVector};
use std::collections::BTreeSet;

struct Model {
    counts: Vec<usize>,
    means: Vec<DVector<f64>>,
    priors: Vec<f64>,
    precision: Vec<DMatrix<f64>>,
    offsets: Vec<f64>,
    center: DVector<f64>,
    axes: Vec<DVector<f64>>,
    eigenvalues: Vec<f64>,
}
struct Study<'a> {
    groups: &'a [String],
    names: &'a [&'a str],
    method: Method,
    priors: &'a Priors,
    values: &'a [DVector<f64>],
    truth: &'a [Option<usize>],
}
fn invalid(message: &str) -> AppError {
    AppError::InvalidParam(message.into())
}
impl Study<'_> {
    fn fit(&self, indices: &[usize], axes: bool) -> Result<Model, AppError> {
        let g = self.groups.len();
        let p = self.names.len();
        let mut counts = vec![0; g];
        let mut means = vec![DVector::zeros(p); g];
        let mut center = DVector::zeros(p);
        for &i in indices {
            let class = self.truth[i].ok_or_else(|| invalid("Training rows need labels"))?;
            counts[class] += 1;
            // Incremental means keep identical decimal observations exact.
            let change = (&self.values[i] - &means[class]) / counts[class] as f64;
            means[class] += change;
            center += &self.values[i];
        }
        center /= indices.len() as f64;
        for j in 0..g {
            if counts[j] == 0 || (self.method == Method::Qda && counts[j] <= p) {
                return Err(invalid(&format!(
                    "Insufficient training rows in class {} for {}",
                    self.groups[j],
                    self.names.join(", ")
                )));
            }
        }
        let priors = match self.priors {
            Priors::Equal => vec![1. / g as f64; g],
            Priors::Empirical => counts
                .iter()
                .map(|&n| n as f64 / indices.len() as f64)
                .collect(),
            Priors::Custom {
                probabilities_by_group: map,
            } => {
                if map.len() != g
                    || map.values().any(|v| !v.is_finite() || *v <= 0.)
                    || (map.values().sum::<f64>() - 1.).abs() > 1e-10
                {
                    return Err(invalid("Positive class priors must sum to one"));
                }
                self.groups
                    .iter()
                    .map(|name| {
                        map.get(name)
                            .copied()
                            .ok_or_else(|| invalid(&format!("Missing prior for {name}")))
                    })
                    .collect::<Result<Vec<_>, _>>()?
            }
        };
        let pooled = self.method == Method::Lda;
        let mut scatter = vec![DMatrix::zeros(p, p); if pooled { 1 } else { g }];
        for &i in indices {
            let class = self.truth[i].ok_or_else(|| invalid("Training rows need labels"))?;
            let delta = &self.values[i] - &means[class];
            scatter[if pooled { 0 } else { class }] += &delta * delta.transpose();
        }
        let mut precision = Vec::new();
        let mut logdet = Vec::new();
        let mut directions = Vec::new();
        let mut eigenvalues = Vec::new();
        for (j, mut covariance) in scatter.into_iter().enumerate() {
            let label = if pooled { "pooled" } else { &self.groups[j] };
            let singular = || {
                invalid(&format!(
                    "Singular covariance ({label}): {}",
                    self.names.join(", ")
                ))
            };
            let df = if pooled {
                indices.len() - g
            } else {
                counts[j] - 1
            };
            if df < p {
                return Err(singular());
            }
            covariance /= df as f64;
            let scales = covariance.diagonal().map(f64::sqrt);
            if scales.iter().any(|v| !v.is_finite() || *v <= 0.) {
                return Err(singular());
            }
            let chol = covariance.cholesky().ok_or_else(singular)?;
            let l = chol.l();
            if (0..p).any(|k| l[(k, k)] <= scales[k] * (f64::EPSILON * p as f64).sqrt()) {
                return Err(singular());
            }
            logdet.push(2. * l.diagonal().iter().map(|v| v.ln()).sum::<f64>());
            precision.push(chol.inverse());
            if pooled && axes {
                let inv = l.try_inverse().ok_or_else(singular)?;
                let mut between = DMatrix::zeros(p, p);
                for c in 0..g {
                    let z = &inv * (&means[c] - &center);
                    between += &z * z.transpose() * counts[c] as f64;
                }
                let eig = (between / df as f64)
                    .try_symmetric_eigen(f64::EPSILON, 1000)
                    .ok_or_else(singular)?;
                let mut order = (0..p).collect::<Vec<_>>();
                order.sort_by(|&a, &b| eig.eigenvalues[b].total_cmp(&eig.eigenvalues[a]));
                for &k in order.iter().take(2.min(g - 1)) {
                    if eig.eigenvalues[k]
                        <= eig.eigenvalues[order[0]].abs() * f64::EPSILON * p as f64
                    {
                        continue;
                    }
                    directions.push(inv.transpose() * eig.eigenvectors.column(k));
                    eigenvalues.push(eig.eigenvalues[k]);
                }
            }
        }
        let offsets = (0..g)
            .map(|j| priors[j].ln() - 0.5 * logdet[if pooled { 0 } else { j }])
            .collect();
        if pooled {
            precision.resize(g, precision[0].clone());
        }
        Ok(Model {
            counts,
            means,
            priors,
            precision,
            offsets,
            center,
            axes: directions,
            eigenvalues,
        })
    }
}
impl Model {
    fn classify(&self, x: &DVector<f64>) -> Result<(usize, Vec<f64>, bool), AppError> {
        let mut scores = Vec::new();
        let mut best = 0;
        for (j, mean) in self.means.iter().enumerate() {
            let delta = x - mean;
            let score = self.offsets[j] - 0.5 * delta.dot(&(&self.precision[j] * &delta));
            if !score.is_finite() {
                return Err(invalid("Discriminant score overflow"));
            }
            scores.push(score);
            if score > scores[best] {
                best = j;
            }
        }
        let peak = scores[best];
        let tie = scores.iter().filter(|&&v| v == peak).count() > 1;
        let sum: f64 = scores
            .iter_mut()
            .map(|v| {
                *v = (*v - peak).exp();
                *v
            })
            .sum();
        scores.iter_mut().for_each(|v| *v /= sum);
        Ok((best, scores, tie))
    }
}
fn metrics(matrix: Vec<Vec<usize>>) -> Metrics {
    let mut correct = 0;
    let by_class = matrix
        .iter()
        .enumerate()
        .map(|(j, row)| {
            correct += row[j];
            row[j] as f64 / row.iter().sum::<usize>() as f64
        })
        .collect();
    Metrics {
        accuracy: correct as f64 / matrix.iter().flatten().sum::<usize>() as f64,
        matrix,
        by_class,
    }
}
pub fn compute(
    data: &NumericSnapshot,
    names: &[&str],
    method: Method,
    priors: &Priors,
    validation: &ValidationDefinition,
) -> Result<DiscriminantResult, AppError> {
    let labels = data
        .group_labels
        .as_ref()
        .ok_or_else(|| invalid("Select a categorical group"))?;
    let mut values = Vec::new();
    let mut ids = Vec::new();
    let mut classes = Vec::new();
    for (i, label) in labels.iter().enumerate() {
        if let Some(row) = data
            .columns
            .iter()
            .map(|c| c[i])
            .collect::<Option<Vec<_>>>()
        {
            values.push(DVector::from_vec(row));
            ids.push(data.row_ids[i].clone());
            classes.push(label.clone().filter(|s| !s.trim().is_empty()));
        }
    }
    let groups = classes
        .iter()
        .flatten()
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let g = groups.len();
    let p = names.len();
    if !(2..=64).contains(&g) || p == 0 || values.len() * g * p * p > 80_000_000 {
        return Err(invalid(
            "Use 2–64 classes and at most 80000000 rows × classes × predictors²",
        ));
    }
    let truth = classes
        .iter()
        .map(|c| c.as_ref().and_then(|s| groups.binary_search(s).ok()))
        .collect::<Vec<_>>();
    let train = (0..ids.len())
        .filter(|&i| truth[i].is_some())
        .collect::<Vec<_>>();
    let study = Study {
        names,
        groups: &groups,
        values: &values,
        truth: &truth,
        method,
        priors,
    };
    let model = study.fit(&train, true)?;
    let mut matrix = vec![vec![0; g]; g];
    let mut rows = Vec::new();
    for (i, x) in values.iter().enumerate() {
        let (predicted, posterior, tie) = model.classify(x)?;
        if let Some(c) = truth[i] {
            matrix[c][predicted] += 1;
        }
        let scores = model
            .axes
            .iter()
            .map(|v| v.dot(&(x - &model.center)))
            .collect();
        rows.push(Classification {
            id: ids[i].clone(),
            truth: truth[i],
            predicted,
            posterior,
            tie,
            validated: None,
            validation_posterior: None,
            values: x.as_slice().to_vec(),
            scores,
        });
    }
    let validate = || -> Result<Vec<(usize, usize, Vec<f64>)>, AppError> {
        let row_ids = train.iter().map(|&i| ids[i].clone()).collect::<Vec<_>>();
        let strata = classes.iter().flatten().cloned().collect::<Vec<_>>();
        let folds = make_validation_folds(&row_ids, validation, Some(&strata))?;
        if folds.len() * train.len() * p * p > 80_000_000 {
            return Err(invalid(
                "Validation exceeds 80000000 row-fold-predictor² operations; reduce folds",
            ));
        }
        let mut predictions = Vec::new();
        for (k, fold) in folds.iter().enumerate() {
            let fit = study
                .fit(
                    &fold.train.iter().map(|&i| train[i]).collect::<Vec<_>>(),
                    false,
                )
                .map_err(|e| invalid(&format!("Fold {}: {e}", k + 1)))?;
            for &j in &fold.test {
                let i = train[j];
                let (best, posterior, _) = fit.classify(&values[i])?;
                predictions.push((i, best, posterior));
            }
        }
        Ok(predictions)
    };
    let (validation, validation_error) = match validate() {
        Ok(predictions) if predictions.is_empty() => (None, None),
        Ok(predictions) => {
            let mut confusion = vec![vec![0; g]; g];
            for (i, best, posterior) in predictions {
                let c = truth[i].ok_or_else(|| invalid("Missing validation label"))?;
                confusion[c][best] += 1;
                rows[i].validated = Some(best);
                rows[i].validation_posterior = Some(posterior);
            }
            (Some(metrics(confusion)), None)
        }
        Err(e) => (None, Some(e.to_string())),
    };
    let linear: Vec<Vec<f64>> = (0..g)
        .map(|j| (&model.precision[j] * &model.means[j]).as_slice().to_vec())
        .collect();
    let constants = (0..g)
        .map(|j| {
            model.offsets[j] - 0.5 * model.means[j].dot(&(&model.precision[j] * &model.means[j]))
        })
        .collect();
    Ok(DiscriminantResult {
        groups,
        counts: model.counts,
        means: model.means.iter().map(|v| v.as_slice().to_vec()).collect(),
        priors: model.priors,
        excluded: labels.len() - ids.len(),
        constants,
        linear,
        precision: model
            .precision
            .iter()
            .map(|a| a.row_iter().map(|r| r.iter().copied().collect()).collect())
            .collect(),
        eigenvalues: model.eigenvalues,
        training: metrics(matrix),
        validation,
        validation_error,
        rows,
    })
}
