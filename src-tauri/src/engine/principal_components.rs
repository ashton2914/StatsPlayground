use super::multivariate_math::{fit_preprocessor, transform};
use crate::error::AppError;
use crate::models::principal_components::{Basis, PrincipalComponentsResult, Retention};
use crate::services::multivariate_data::NumericSnapshot;
use nalgebra::DMatrix;

pub fn compute(
    data: &NumericSnapshot,
    names: &[&str],
    basis: Basis,
    retention: Retention,
) -> Result<PrincipalComponentsResult, AppError> {
    let p = data.columns.len();
    let total_rows = data.row_ids.len();
    if p < 2 || names.len() != p || data.columns.iter().any(|c| c.len() != total_rows) {
        return Err(AppError::InvalidParam(
            "PCA requires at least two matching columns".into(),
        ));
    }
    let mut row_ids = Vec::new();
    let mut cells = Vec::new();
    for (i, id) in data.row_ids.iter().enumerate() {
        if data.columns.iter().all(|c| c[i].is_some()) {
            row_ids.push(id.clone());
            cells.extend(data.columns.iter().filter_map(|c| c[i]));
        }
    }
    let n = row_ids.len();
    if n < 2 {
        return Err(AppError::InvalidParam(
            "PCA requires at least two complete rows".into(),
        ));
    }
    let x = DMatrix::from_row_slice(n, p, &cells);
    for (j, column) in x.column_iter().enumerate() {
        if column.iter().all(|x| *x == column[0]) {
            return Err(AppError::InvalidParam(format!(
                "Constant variable: {}",
                names[j]
            )));
        }
    }
    let prep = fit_preprocessor(&x, basis == Basis::Correlation)?;
    let z = transform(&x, &prep)?;
    let invalid = || AppError::Stats("PCA decomposition failed; check the data scale".into());
    let norms: Vec<_> = z.column_iter().map(|c| c.norm()).collect();
    if norms.iter().any(|s| !s.is_finite() || *s == 0.) {
        return Err(invalid());
    }
    let svd = z
        .clone()
        .try_svd(false, true, f64::EPSILON, 1000)
        .ok_or_else(invalid)?;
    let d = svd.singular_values;
    let vt = svd.v_t.ok_or_else(invalid)?;
    let tolerance = d[0] * f64::EPSILON * n.max(p) as f64;
    let rank = d.iter().take_while(|s| **s > tolerance).count().min(n - 1);
    let mut eigenvalues = vec![0.; p];
    for k in 0..rank {
        eigenvalues[k] = d[k].powi(2) / (n - 1) as f64;
    }
    let total: f64 = eigenvalues.iter().sum();
    if rank == 0 || !total.is_finite() || eigenvalues[rank - 1] <= 0. {
        return Err(invalid());
    }
    let explained: Vec<_> = eigenvalues.iter().map(|v| v / total * 100.).collect();
    let mut sum = 0.;
    let cumulative: Vec<_> = explained
        .iter()
        .enumerate()
        .map(|(k, value)| {
            sum += value;
            if k + 1 >= rank {
                100.
            } else {
                sum.min(100.)
            }
        })
        .collect();
    let retained = match retention {
        Retention::Count { count } if (1..=rank).contains(&count) => count,
        Retention::CumulativeVariance { percent } if percent > 0. && percent <= 100. => {
            if percent == 100. {
                rank
            } else {
                cumulative
                    .iter()
                    .take(rank)
                    .position(|v| *v >= percent)
                    .ok_or_else(invalid)?
                    + 1
            }
        }
        _ => {
            return Err(AppError::InvalidParam(format!(
                "Use 1 to {rank} components or a variance target in (0,100]"
            )))
        }
    };
    let mut v = vt.rows(0, retained).transpose();
    for mut column in v.column_iter_mut() {
        if column[column.iamax()] < 0. {
            column *= -1.;
        }
    }
    let t = &z * &v;
    let matrix =
        |rows: usize, element: &dyn Fn(usize, usize) -> f64| -> Result<Vec<Vec<f64>>, AppError> {
            (0..rows)
                .map(|i| {
                    (0..retained)
                        .map(|k| {
                            let value = element(i, k);
                            value.is_finite().then_some(value).ok_or_else(invalid)
                        })
                        .collect()
                })
                .collect()
        };
    Ok(PrincipalComponentsResult {
        total_rows,
        row_ids,
        missing_counts: data.missing_counts.clone(),
        non_finite_counts: data.non_finite_counts.clone(),
        means: prep.means,
        scales: prep.scales,
        rank,
        retained,
        eigenvalues,
        explained,
        cumulative,
        coefficients: matrix(p, &|j, k| v[(j, k)])?,
        loadings: matrix(p, &|j, k| (v[(j, k)] * d[k] / norms[j]).clamp(-1., 1.))?,
        scores: matrix(n, &|i, k| t[(i, k)])?,
        biplot_rows: matrix(n, &|i, k| t[(i, k)] / d[k].sqrt())?,
        biplot_variables: matrix(p, &|j, k| v[(j, k)] * d[k].sqrt())?,
    })
}
