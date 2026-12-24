use super::factor_rotation::varimax;
use super::multivariate_math::{fit_preprocessor, transform};
use crate::error::AppError;
use crate::models::factor_analysis::{Extraction, FactorAnalysisResult, FitTest, Rotation};
use crate::services::multivariate_data::NumericSnapshot;
use nalgebra::{DMatrix, DVector, SymmetricEigen};
use statrs::distribution::{ChiSquared, ContinuousCDF};

pub(crate) fn degrees(p: usize, k: usize) -> Option<usize> {
    if !(3..=64).contains(&p) || k == 0 || k >= p {
        return None;
    }
    (p - k).pow(2).checked_sub(p + k).map(|v| v / 2)
}

fn spectrum(matrix: DMatrix<f64>) -> Result<(Vec<f64>, DMatrix<f64>), AppError> {
    let eig = SymmetricEigen::try_new(matrix, 1e-14, 5000)
        .ok_or_else(|| AppError::Stats("Factor eigendecomposition failed".into()))?;
    let mut order: Vec<_> = (0..eig.eigenvalues.len()).collect();
    order.sort_by(|&a, &b| eig.eigenvalues[b].total_cmp(&eig.eigenvalues[a]));
    Ok((
        order.iter().map(|&j| eig.eigenvalues[j]).collect(),
        DMatrix::from_fn(order.len(), order.len(), |i, j| {
            eig.eigenvectors[(i, order[j])]
        }),
    ))
}

fn rows(a: &DMatrix<f64>) -> Vec<Vec<f64>> {
    a.row_iter()
        .map(|row| row.iter().copied().collect())
        .collect()
}

pub fn compute(
    data: &NumericSnapshot,
    method: Extraction,
    k: usize,
    rotation: Rotation,
    limit: usize,
) -> Result<FactorAnalysisResult, AppError> {
    let p = data.columns.len();
    let df = degrees(p, k)
        .ok_or_else(|| AppError::InvalidParam("Reduce the factor count or add variables".into()))?;
    let total_rows = data.row_ids.len();
    if limit == 0 || data.columns.iter().any(|c| c.len() != total_rows) {
        return Err(AppError::InvalidParam(
            "Invalid factor analysis input".into(),
        ));
    }
    let mut row_ids = Vec::new();
    let mut cells = Vec::new();
    for (i, id) in data.row_ids.iter().enumerate() {
        if data.columns.iter().all(|col| col[i].is_some()) {
            row_ids.push(id.clone());
            cells.extend(data.columns.iter().filter_map(|col| col[i]));
        }
    }
    let n = row_ids.len();
    if n <= p {
        return Err(AppError::InvalidParam(
            "Factor analysis needs more complete rows than variables".into(),
        ));
    }
    let x = DMatrix::from_row_slice(n, p, &cells);
    let z = transform(&x, &fit_preprocessor(&x, true)?)?;
    let r = z.transpose() * &z / (n - 1) as f64;
    let (eigenvalues, _) = spectrum(r.clone())?;
    let singular = || {
        AppError::Stats(
            "Correlation matrix is singular or ill-conditioned; remove redundant variables".into(),
        )
    };
    if eigenvalues[p - 1] <= 1e-12 * eigenvalues[0] {
        return Err(singular());
    }
    let chol = r.clone().cholesky().ok_or_else(singular)?;
    let mut psi = chol.inverse().diagonal().map(|v| 1. / v);
    let ml = method == Extraction::MaximumLikelihood;
    let mut raw = DMatrix::zeros(p, k);
    let mut converged = false;
    let mut boundary = false;
    let mut iterations = 0;
    let mut discrepancy = 0.;
    for iteration in 1..=limit {
        iterations = iteration;
        // Profile ML diagonalizes the uniqueness-whitened correlation. Principal
        // axes instead replace the diagonal by the current communalities.
        let reduced = if ml {
            DMatrix::from_fn(p, p, |i, j| r[(i, j)] / (psi[i] * psi[j]).sqrt())
        } else {
            let mut a = r.clone();
            a.set_diagonal(&psi.map(|v| 1. - v));
            a
        };
        let (roots, vectors) = spectrum(reduced)?;
        let shift = if ml { 1. } else { 0. };
        if roots[k - 1] <= shift + 1e-12 {
            return Err(AppError::Stats(
                "Not enough positive common roots; reduce the number of factors".into(),
            ));
        }
        raw = DMatrix::from_fn(p, k, |i, j| {
            vectors[(i, j)] * ((roots[j] - shift) * if ml { psi[i] } else { 1. }).sqrt()
        });
        if ml {
            discrepancy = roots[k..]
                .iter()
                .map(|&v| (v - 1.) - (v - 1.).ln_1p())
                .sum();
        }
        let next = DVector::from_fn(p, |i, _| 1. - raw.row(i).norm_squared());
        let delta = (&next - &psi).amax();
        psi = next;
        boundary = psi.iter().any(|&v| v <= 1e-6 || v >= 1. - 1e-10);
        if boundary {
            break;
        }
        if delta < 1e-8 {
            converged = true;
            break;
        }
    }
    if converged {
        // Project diagonal perturbations off the loading space. Their Gram
        // matrix must have full rank for locally identifiable uniquenesses.
        let gram = (raw.transpose() * &raw).cholesky().ok_or_else(singular)?;
        let projection = DMatrix::identity(p, p) - &raw * gram.solve(&raw.transpose());
        let (information, _) = spectrum(projection.component_mul(&projection))?;
        if information[p - 1] <= 1e-10 * information[0] {
            return Err(AppError::Stats(
                "Factor uniquenesses are not locally identifiable; reduce the count or add indicators".into(),
            ));
        }
    }
    let l = if rotation == Rotation::Varimax && k > 1 {
        varimax(&raw)?
    } else {
        raw.clone()
    };
    let b = chol.solve(&l);
    let scores = z * &b;
    let ss: Vec<_> = l.column_iter().map(|col| col.norm_squared()).collect();
    let sum = ss.iter().sum::<f64>();
    let reproduced = &l * l.transpose() + DMatrix::from_diagonal(&psi);
    let residual = r - &reproduced;
    if !discrepancy.is_finite()
        || !scores.iter().chain(residual.iter()).all(|v| v.is_finite())
        || sum <= 0.
    {
        return Err(AppError::Stats("Invalid numerical factor solution".into()));
    }
    let fit = if ml && converged && !boundary && df > 0 {
        let statistic = ((n - 1) as f64 - (2 * p + 5 + 4 * k) as f64 / 6.) * discrepancy;
        let dist = ChiSquared::new(df as f64).map_err(|e| AppError::Stats(e.to_string()))?;
        Some(FitTest {
            statistic,
            p_value: dist.sf(statistic),
        })
    } else {
        None
    };
    Ok(FactorAnalysisResult {
        total_rows,
        row_ids,
        iterations,
        converged,
        boundary,
        fit,
        df,
        eigenvalues,
        loadings: rows(&l),
        unrotated: rows(&raw),
        communalities: psi.iter().map(|v| 1. - v).collect(),
        uniqueness: psi.as_slice().to_vec(),
        common: ss.iter().map(|v| 100. * v / sum).collect(),
        total: ss.iter().map(|v| 100. * v / p as f64).collect(),
        ss,
        score_coefficients: rows(&b),
        scores: rows(&scores),
        reproduced: rows(&reproduced),
        residual: rows(&residual),
        rms_residual: residual.norm() / ((p * (p - 1)) as f64).sqrt(),
    })
}
