use super::multivariate_math::{fit_preprocessor, transform, ColumnPreprocessor};
use super::multivariate_validation::make_validation_folds;
use crate::error::AppError;
use crate::models::partial_least_squares::*;
use crate::services::multivariate_data::NumericSnapshot;
use nalgebra::DMatrix;

pub(crate) struct Model {
    pub coefficients: DMatrix<f64>,
    pub vip: Vec<f64>,
    intercept: Vec<f64>,
    x: ColumnPreprocessor,
    y: ColumnPreprocessor,
    weights: DMatrix<f64>,
    loadings: DMatrix<f64>,
    responses: DMatrix<f64>,
    scores: DMatrix<f64>,
    explained_x: Vec<f64>,
    explained_y: Vec<f64>,
}
fn invalid(msg: &str) -> AppError {
    AppError::InvalidParam(msg.into())
}
fn rows(a: &DMatrix<f64>) -> Vec<Vec<f64>> {
    a.row_iter()
        .map(|row| row.iter().copied().collect())
        .collect()
}

impl Model {
    fn predict(&self, x: &DMatrix<f64>) -> Result<DMatrix<f64>, AppError> {
        let mut y = x * &self.coefficients;
        for (j, mut col) in y.column_iter_mut().enumerate() {
            col.add_scalar_mut(self.intercept[j]);
        }
        if y.iter().any(|v| !v.is_finite()) {
            return Err(invalid("Non-finite PLS prediction"));
        }
        Ok(y)
    }
}

pub(crate) fn fit(
    x: &DMatrix<f64>,
    y: &DMatrix<f64>,
    scale_x: bool,
    scale_y: bool,
    k: usize,
    iterations: usize,
) -> Result<Model, AppError> {
    let (n, p) = x.shape();
    let q = y.ncols();
    if k == 0 || k > p || k >= n || y.nrows() != n || q == 0 {
        return Err(invalid("PLS component count exceeds training dimensions"));
    }
    for (block, matrix) in [("X", x), ("Y", y)] {
        for (j, col) in matrix.column_iter().enumerate() {
            if col.iter().all(|v| *v == col[0]) {
                return Err(AppError::InvalidParam(format!(
                    "Constant training {block} column {}",
                    j + 1
                )));
            }
        }
    }
    let xp = fit_preprocessor(x, scale_x)?;
    let yp = fit_preprocessor(y, scale_y)?;
    let mut e = transform(x, &xp)?;
    let mut f = transform(y, &yp)?;
    let (ssx, ssy) = (e.norm_squared(), f.norm_squared());
    if !ssx.is_finite() || !ssy.is_finite() || ssx == 0. || ssy == 0. {
        return Err(invalid("Invalid PLS variance; check column scales"));
    }
    let mut weights = DMatrix::zeros(p, k);
    let mut loadings = DMatrix::zeros(p, k);
    let mut responses = DMatrix::zeros(q, k);
    let mut scores = DMatrix::zeros(n, k);
    let mut explained_x = Vec::new();
    let mut explained_y = Vec::new();
    let mut vip = vec![0.; p];
    let mut total = 0.;
    let exhausted =
        || invalid("Training rank or X–Y covariance exhausted; reduce the component count");
    for a in 0..k {
        let cross = e.transpose() * &f;
        let tolerance = f64::EPSILON * n.max(p) as f64 * ssx.sqrt() * ssy.sqrt();
        // A single response can be exactly orthogonal to the dominant
        // direction. Seed multi-response NIPALS from the full cross-product.
        let mut w = if q == 1 {
            cross
                .column(0)
                .try_normalize(tolerance)
                .ok_or_else(exhausted)?
        } else {
            let svd = cross
                .clone()
                .try_svd(true, false, f64::EPSILON, iterations.max(1))
                .ok_or_else(|| AppError::Stats("PLS initialization did not converge".into()))?;
            if svd.singular_values[0] <= tolerance {
                return Err(exhausted());
            }
            svd.u.ok_or_else(exhausted)?.column(0).into_owned()
        };
        let mut converged = false;
        for _ in 0..iterations {
            let direction = cross.transpose() * &w;
            let next = (&cross * direction.normalize())
                .try_normalize(tolerance)
                .ok_or_else(exhausted)?;
            let delta = (&next - &w).norm_squared();
            w = next;
            if delta < 1e-24 {
                converged = true;
                break;
            }
        }
        if !converged {
            return Err(AppError::Stats(format!(
                "NIPALS failed to converge at component {}",
                a + 1
            )));
        }
        if w[w.iamax()] < 0. {
            w *= -1.;
        }
        let t = &e * &w;
        let tt = t.norm_squared();
        if tt.sqrt() <= ssx.sqrt() * f64::EPSILON * n.max(p) as f64 {
            return Err(exhausted());
        }
        let l = e.transpose() * &t / tt;
        let c = f.transpose() * &t / tt;
        let sy = tt * c.norm_squared();
        total += sy;
        for j in 0..p {
            vip[j] += sy * w[j].powi(2);
        }
        explained_x.push(100. * (tt * l.norm_squared() / ssx));
        explained_y.push(100. * (sy / ssy));
        weights.set_column(a, &w);
        loadings.set_column(a, &l);
        responses.set_column(a, &c);
        scores.set_column(a, &t);
        e -= &t * l.transpose();
        f -= &t * c.transpose();
    }
    for v in &mut vip {
        *v = (*v * p as f64 / total).sqrt();
    }
    let rotation = (loadings.transpose() * &weights)
        .try_inverse()
        .ok_or_else(exhausted)?;
    let mut coefficients = &weights * rotation * responses.transpose();
    for j in 0..p {
        for h in 0..q {
            coefficients[(j, h)] *= yp.scales[h] / xp.scales[j];
        }
    }
    let intercept: Vec<_> = (0..q)
        .map(|h| {
            yp.means[h]
                - (0..p)
                    .map(|j| xp.means[j] * coefficients[(j, h)])
                    .sum::<f64>()
        })
        .collect();
    if coefficients
        .iter()
        .chain(&intercept)
        .chain(&vip)
        .chain(&explained_x)
        .chain(&explained_y)
        .any(|v| !v.is_finite())
    {
        return Err(exhausted());
    }
    Ok(Model {
        coefficients,
        vip,
        intercept,
        x: xp,
        y: yp,
        weights,
        loadings,
        responses,
        scores,
        explained_x,
        explained_y,
    })
}

pub fn compute(
    data: &NumericSnapshot,
    p: usize,
    settings: &PlsSettings,
) -> Result<PartialLeastSquaresResult, AppError> {
    if p == 0 || p >= data.columns.len() {
        return Err(invalid("Select predictors and responses"));
    }
    let q = data.columns.len() - p;
    let mut training = Vec::new();
    let mut prediction = Vec::new();
    for i in 0..data.row_ids.len() {
        if data.columns[..p].iter().any(|c| c[i].is_none()) {
            continue;
        }
        if data.columns[p..].iter().all(|c| c[i].is_some()) {
            training.push(i);
        } else {
            prediction.push(i);
        }
    }
    let n = training.len();
    let ids = |idx: &[usize]| {
        idx.iter()
            .map(|&i| data.row_ids[i].clone())
            .collect::<Vec<_>>()
    };
    let row_ids = ids(&training);
    let folds = make_validation_folds(&row_ids, &settings.validation, None)?;
    let max = match settings.components {
        Components::Fixed { count } => count,
        Components::CrossValidated { max_count } if !folds.is_empty() => max_count,
        _ => return Err(invalid("Component selection requires validation")),
    };
    if max == 0 || max > p || max >= n || folds.iter().any(|fold| max >= fold.train.len()) {
        return Err(invalid(
            "Reduce components or increase training rows in every fold",
        ));
    }
    if (folds.len() + 1)
        .saturating_mul(n)
        .saturating_mul(p + q)
        .saturating_mul(max * max)
        > 80_000_000
    {
        return Err(invalid(
            "PLS exceeds 80000000 weighted row-column operations; reduce rows, folds or components",
        ));
    }
    let block = |idx: &[usize], start: usize, width: usize| {
        let cells = idx
            .iter()
            .flat_map(|&i| {
                data.columns[start..start + width]
                    .iter()
                    .filter_map(move |c| c[i])
            })
            .collect::<Vec<_>>();
        DMatrix::from_row_slice(idx.len(), width, &cells)
    };
    let x = block(&training, 0, p);
    let y = block(&training, p, q);
    let mut validation = Vec::new();
    if !folds.is_empty() {
        for count in 1..=max {
            let mut predictions = DMatrix::zeros(n, q);
            let mut mse = 0.;
            for (index, fold) in folds.iter().enumerate() {
                let model = fit(
                    &x.select_rows(&fold.train),
                    &y.select_rows(&fold.train),
                    settings.scale_x,
                    settings.scale_y,
                    count,
                    1000,
                )
                .map_err(|e| {
                    AppError::Stats(format!("Fold {}, {count} components: {e}", index + 1))
                })?;
                let pred = model.predict(&x.select_rows(&fold.test))?;
                for (i, &row) in fold.test.iter().enumerate() {
                    predictions.set_row(row, &pred.row(i));
                    for h in 0..q {
                        mse += ((pred[(i, h)] - y[(row, h)]) / model.y.scales[h]).powi(2);
                    }
                }
            }
            if !mse.is_finite() {
                return Err(invalid("Validation error overflow"));
            }
            let rmse = (&predictions - &y)
                .column_iter()
                .map(|c| c.norm() / (n as f64).sqrt())
                .collect();
            validation.push(ValidationPoint {
                count,
                mse: mse / (n * q) as f64,
                rmse,
                predictions: rows(&predictions),
            });
        }
    }
    let selected = match settings.components {
        Components::Fixed { count } => count,
        Components::CrossValidated { .. } => {
            let min = validation
                .iter()
                .map(|v| v.mse)
                .fold(f64::INFINITY, f64::min);
            validation
                .iter()
                .find(|v| v.mse <= min + 1e-12 * min.abs().max(f64::EPSILON))
                .ok_or_else(|| invalid("No valid CV candidate"))?
                .count
        }
    };
    let model = fit(&x, &y, settings.scale_x, settings.scale_y, selected, 1000)?;
    let fitted = model.predict(&x)?;
    let residuals = &y - &fitted;
    let predictions = model.predict(&block(&prediction, 0, p))?;
    let rmse: Vec<_> = residuals
        .column_iter()
        .map(|c| c.norm() / (n as f64).sqrt())
        .collect();
    let r_squared: Vec<_> = (0..q)
        .map(|j| {
            1. - residuals.column(j).norm_squared()
                / y.column(j).map(|v| v - model.y.means[j]).norm_squared()
        })
        .collect();
    if rmse.iter().chain(&r_squared).any(|v| !v.is_finite()) {
        return Err(invalid("Invalid PLS fit statistics"));
    }
    Ok(PartialLeastSquaresResult {
        row_ids,
        prediction_ids: ids(&prediction),
        excluded: data.row_ids.len() - n - prediction.len(),
        selected,
        validation,
        x_means: model.x.means,
        x_scales: model.x.scales,
        y_means: model.y.means,
        y_scales: model.y.scales,
        intercept: model.intercept,
        coefficients: rows(&model.coefficients),
        vip: model.vip,
        weights: rows(&model.weights),
        x_loadings: rows(&model.loadings),
        y_loadings: rows(&model.responses),
        scores: rows(&model.scores),
        explained_x: model.explained_x,
        explained_y: model.explained_y,
        observed: rows(&y),
        fitted: rows(&fitted),
        residuals: rows(&residuals),
        predictions: rows(&predictions),
        r_squared,
        rmse,
    })
}
