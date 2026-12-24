use crate::engine::principal_components::compute;
use crate::models::principal_components::{Basis, Retention};
use crate::services::multivariate_data::NumericSnapshot;
use nalgebra::DMatrix;

fn snapshot(rows: &[[f64; 3]]) -> NumericSnapshot {
    NumericSnapshot {
        row_ids: (0..rows.len()).map(|i| (10 + i * 3).to_string()).collect(),
        columns: (0..3)
            .map(|j| rows.iter().map(|r| Some(r[j])).collect())
            .collect(),
        missing_counts: vec![0; 3],
        non_finite_counts: vec![0; 3],
        group_labels: None,
    }
}

const NAMES: [&str; 3] = ["Width", "Height", "Depth"];
const ALL: Retention = Retention::CumulativeVariance { percent: 100. };

fn check_reference(basis: Basis) {
    #[derive(serde::Deserialize)]
    struct Reference {
        rows: Vec<[f64; 3]>,
        correlation: Vec<f64>,
        covariance: Vec<f64>,
    }
    let reference: Reference = serde_json::from_str(include_str!(
        "../../../tests/fixtures/multivariate/pca.json"
    ))
    .unwrap();
    let expected = if basis == Basis::Correlation {
        reference.correlation
    } else {
        reference.covariance
    };
    let data = snapshot(&reference.rows);
    let result = compute(&data, &NAMES, basis, ALL).unwrap();
    assert_eq!(result.retained, 3);
    assert_eq!(result.row_ids, data.row_ids);
    assert!((result.explained.iter().sum::<f64>() - 100.).abs() < 1e-10);
    let v = DMatrix::from_fn(3, 3, |i, j| result.coefficients[i][j]);
    assert!((v.transpose() * &v - DMatrix::identity(3, 3)).norm() < 1e-10);
    for (k, eigenvalue) in expected.iter().enumerate() {
        assert!((result.eigenvalues[k] - eigenvalue).abs() < 1e-10);
        for (i, row) in reference.rows.iter().enumerate() {
            let score: f64 = (0..3)
                .map(|j| (row[j] - result.means[j]) / result.scales[j] * v[(j, k)])
                .sum();
            assert!((score - result.scores[i][k]).abs() < 1e-10);
        }
    }
}

#[test]
fn principal_components_standardized_reference() {
    check_reference(Basis::Correlation)
}
#[test]
fn covariance_reference() {
    check_reference(Basis::Covariance)
}

#[test]
fn rank_deficient_reconstruction() {
    let rows = [[1., 2., 3.], [2., 1., 3.], [3., 4., 7.], [5., 3., 8.]];
    let r = compute(&snapshot(&rows), &NAMES, Basis::Covariance, ALL).unwrap();
    assert_eq!((r.rank, r.retained), (2, 2));
    for (i, row) in rows.iter().enumerate() {
        for j in 0..3 {
            let z: f64 = (0..2)
                .map(|k| r.biplot_rows[i][k] * r.biplot_variables[j][k])
                .sum();
            assert!((z + r.means[j] - row[j]).abs() < 1e-10);
        }
    }
}

#[test]
fn repeated_eigenvalue_subspace() {
    let data = snapshot(&[[1., 1., 1.], [1., -1., -1.], [-1., 1., -1.], [-1., -1., 1.]]);
    let r = compute(&data, &NAMES, Basis::Correlation, ALL).unwrap();
    let l = DMatrix::from_fn(3, 3, |i, j| r.loadings[i][j]);
    assert!((&l * l.transpose() - DMatrix::identity(3, 3)).norm() < 1e-10);
}

#[test]
fn one_available_component() {
    let mut data = snapshot(&[[1., 2., 3.], [3., 4., 5.], [4., 5., 6.], [5., 6., 7.]]);
    data.columns[0][1] = None;
    data.missing_counts[0] = 1;
    let r = compute(&data, &NAMES, Basis::Correlation, ALL).unwrap();
    assert_eq!(r.row_ids, ["10", "16", "19"]);
    assert_eq!(r.rank, 1);
    assert_eq!(r.scores[0].len(), 1);
    assert!(r.biplot_rows[0].get(1).is_none());
}

#[test]
fn constant_scale_error() {
    let data = snapshot(&[[1., 2., 3.], [3., 2., 5.], [4., 2., 6.]]);
    assert!(compute(&data, &NAMES, Basis::Correlation, ALL)
        .unwrap_err()
        .to_string()
        .contains("Height"));
}

#[test]
fn retention_bounds() {
    let data = snapshot(&[[1., 2., 3.], [3., 4., 5.], [4., 5., 6.]]);
    for retention in [
        Retention::Count { count: 0 },
        Retention::Count { count: 2 },
        Retention::CumulativeVariance { percent: 101. },
    ] {
        assert!(compute(&data, &NAMES, Basis::Correlation, retention).is_err());
    }
}
