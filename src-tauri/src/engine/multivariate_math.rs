use crate::error::AppError;
use nalgebra::DMatrix;

pub struct ColumnPreprocessor {
    pub means: Vec<f64>,
    pub scales: Vec<f64>,
}

pub fn fit_preprocessor(
    values: &DMatrix<f64>,
    scale: bool,
) -> Result<ColumnPreprocessor, AppError> {
    if values.nrows() < 2 || values.ncols() == 0 || !values.iter().all(|x| x.is_finite()) {
        return Err(AppError::InvalidParam(
            "At least two complete rows are required".into(),
        ));
    }
    let mut means = Vec::new();
    let mut scales = Vec::new();
    for (j, column) in values.column_iter().enumerate() {
        let mean = column.mean();
        let sd = if scale {
            column.map(|x| x - mean).norm() / ((values.nrows() - 1) as f64).sqrt()
        } else {
            1.
        };
        if !mean.is_finite()
            || !sd.is_finite()
            || sd <= 0.
            || (scale && column.iter().all(|x| *x == column[0]))
        {
            return Err(AppError::Stats(format!(
                "Invalid mean or scale for column {}",
                j + 1
            )));
        }
        means.push(mean);
        scales.push(sd);
    }
    Ok(ColumnPreprocessor { means, scales })
}

pub fn transform(
    values: &DMatrix<f64>,
    prep: &ColumnPreprocessor,
) -> Result<DMatrix<f64>, AppError> {
    if values.ncols() != prep.means.len()
        || values.ncols() != prep.scales.len()
        || prep.scales.iter().any(|s| !s.is_finite() || *s <= 0.)
    {
        return Err(AppError::InvalidParam(
            "Invalid preprocessing dimensions or scales".into(),
        ));
    }
    let z = DMatrix::from_fn(values.nrows(), values.ncols(), |i, j| {
        (values[(i, j)] - prep.means[j]) / prep.scales[j]
    });
    if z.iter().any(|x| !x.is_finite()) {
        return Err(AppError::Stats("Non-finite transformed data".into()));
    }
    Ok(z)
}
