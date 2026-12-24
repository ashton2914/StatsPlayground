use crate::error::AppError;
use nalgebra::DMatrix;

pub fn varimax(raw: &DMatrix<f64>) -> Result<DMatrix<f64>, AppError> {
    let (p, k) = raw.shape();
    let mut normalized = raw.clone();
    for mut row in normalized.row_iter_mut() {
        let norm = row.norm();
        if norm > 0. {
            row /= norm;
        }
    }
    let mut rotation = DMatrix::identity(k, k);
    let mut previous = 0.;
    let error = || AppError::Stats("Varimax rotation did not converge".into());
    for _ in 0..500 {
        let a = &normalized * &rotation;
        let sums = a
            .column_iter()
            .map(|col| col.norm_squared() / p as f64)
            .collect::<Vec<_>>();
        let target = DMatrix::from_fn(p, k, |i, j| a[(i, j)] * (a[(i, j)].powi(2) - sums[j]));
        let svd = (normalized.transpose() * target)
            .try_svd(true, true, 1e-14, 1000)
            .ok_or_else(error)?;
        rotation = svd.u.ok_or_else(error)? * svd.v_t.ok_or_else(error)?;
        let objective = svd.singular_values.sum();
        if objective <= previous * (1. + 1e-8) {
            return Ok(raw * rotation);
        }
        previous = objective;
    }
    Err(error())
}
