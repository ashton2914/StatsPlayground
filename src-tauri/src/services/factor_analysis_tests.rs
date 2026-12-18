use crate::engine::factor_analysis::compute;
use crate::models::factor_analysis::{Extraction, Rotation};
use crate::services::multivariate_data::NumericSnapshot;
use nalgebra::DMatrix;

#[derive(serde::Deserialize)]
struct Reference {
    loadings: Vec<Vec<f64>>,
    uniqueness: Vec<f64>,
}
fn reference() -> Reference {
    serde_json::from_str(include_str!(
        "../../../tests/fixtures/multivariate/factor-analysis.json"
    ))
    .unwrap()
}
fn correlation() -> DMatrix<f64> {
    let data = reference();
    let l = DMatrix::from_fn(6, 2, |i, j| data.loadings[i][j]);
    let mut r = &l * l.transpose();
    r.fill_diagonal(1.);
    r
}
fn snapshot(r: DMatrix<f64>) -> NumericSnapshot {
    let p = r.nrows();
    let a = r.cholesky().unwrap().l() * (((2 * p - 1) as f64) / 2.).sqrt();
    NumericSnapshot {
        row_ids: (0..2 * p).map(|i| format!("id{i}")).collect(),
        columns: (0..p)
            .map(|j| {
                (0..2 * p)
                    .map(|i| Some(if i < p { a[(j, i)] } else { -a[(j, i - p)] }))
                    .collect()
            })
            .collect(),
        missing_counts: vec![0; p],
        non_finite_counts: vec![0; p],
        group_labels: None,
    }
}
fn check(method: Extraction) {
    let r = correlation();
    let data = snapshot(r.clone());
    let out = compute(&data, method, 2, Rotation::Varimax, 2000).unwrap();
    assert!(out.converged && !out.boundary);
    assert_eq!(out.fit.is_some(), method == Extraction::MaximumLikelihood);
    for (a, b) in out.uniqueness.iter().zip(reference().uniqueness) {
        assert!((a - b).abs() < 1e-5, "{a} vs {b}");
    }
    let l = DMatrix::from_fn(6, 2, |i, j| out.loadings[i][j]);
    let raw = DMatrix::from_fn(6, 2, |i, j| out.unrotated[i][j]);
    assert!((&l * l.transpose() - &raw * raw.transpose()).norm() < 1e-9);
    let b = DMatrix::from_fn(6, 2, |i, j| out.score_coefficients[i][j]);
    assert!((&r * &b - l).norm() < 1e-9);
    for i in 0..12 {
        for j in 0..2 {
            let expected: f64 = (0..6)
                .map(|h| data.columns[h][i].unwrap() * b[(h, j)])
                .sum();
            assert!((out.scores[i][j] - expected).abs() < 1e-9);
        }
    }
    assert_eq!(out.row_ids, data.row_ids);
    assert!(out.rms_residual < 1e-5);
}
#[test]
fn ml_common_factor_reference_varimax_preserves_reproduction() {
    check(Extraction::MaximumLikelihood)
}
#[test]
fn principal_axis_reference_regression_scores_use_rotation_no_ml_test() {
    check(Extraction::PrincipalAxis)
}
#[test]
fn isolated_two_indicator_factor_has_no_identifiable_uniquenesses() {
    let mut r = DMatrix::identity(6, 6);
    for i in 0..6 {
        for j in 0..i {
            if (i < 2) == (j < 2) {
                r[(i, j)] = 0.6;
                r[(j, i)] = 0.6;
            }
        }
    }
    let result = compute(
        &snapshot(r),
        Extraction::MaximumLikelihood,
        2,
        Rotation::None,
        2000,
    );
    assert!(
        matches!(result, Err(crate::error::AppError::Stats(message)) if message.contains("identifiable"))
    );
}
#[test]
fn one_factor_no_fake_axis() {
    let r = compute(
        &snapshot(correlation()),
        Extraction::MaximumLikelihood,
        1,
        Rotation::Varimax,
        2000,
    )
    .unwrap();
    assert_eq!(r.scores[0].len(), 1);
}
#[test]
fn nonconvergence_not_success() {
    let r = compute(
        &snapshot(correlation()),
        Extraction::MaximumLikelihood,
        2,
        Rotation::None,
        1,
    )
    .unwrap();
    assert!(!r.converged && r.fit.is_none());
}
#[test]
fn invalid_factor_df_and_nonpositive_definite_matrix() {
    let mut data = snapshot(correlation());
    assert!(compute(&data, Extraction::PrincipalAxis, 4, Rotation::None, 100).is_err());
    data.columns[1] = data.columns[0].clone();
    assert!(compute(&data, Extraction::MaximumLikelihood, 1, Rotation::None, 100).is_err());
}
#[test]
fn heywood_solution_reported() {
    let r = DMatrix::from_row_slice(3, 3, &[1., 0.7, 0.7, 0.7, 1., 0.3, 0.7, 0.3, 1.]);
    let out = compute(
        &snapshot(r),
        Extraction::PrincipalAxis,
        1,
        Rotation::None,
        2000,
    )
    .unwrap();
    assert!(out.boundary && out.fit.is_none());
}
