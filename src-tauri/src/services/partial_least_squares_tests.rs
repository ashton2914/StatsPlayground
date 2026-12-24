use crate::engine::multivariate_validation::{make_validation_folds, ValidationDefinition};
use crate::engine::partial_least_squares::{compute, fit};
use crate::models::partial_least_squares::{Components, PlsSettings};
use crate::services::multivariate_data::NumericSnapshot;
use nalgebra::DMatrix;

#[derive(serde::Deserialize)]
struct Reference {
    x: Vec<Vec<f64>>,
    y: Vec<Vec<f64>>,
    single: Vec<Vec<f64>>,
    multiple: Vec<Vec<f64>>,
    prediction: Vec<f64>,
}
fn reference() -> Reference {
    serde_json::from_str(include_str!(
        "../../../tests/fixtures/multivariate/pls.json"
    ))
    .unwrap()
}
fn settings() -> PlsSettings {
    PlsSettings {
        scale_x: true,
        scale_y: true,
        components: Components::Fixed { count: 2 },
        validation: ValidationDefinition::KFold {
            folds: 4,
            seed: 1729,
        },
    }
}
fn snapshot() -> NumericSnapshot {
    let r = reference();
    let mut columns: Vec<Vec<Option<f64>>> = (0..5)
        .map(|j| {
            (0..8)
                .map(|i| Some(if j < 3 { r.x[i][j] } else { r.y[i][j - 3] }))
                .collect()
        })
        .collect();
    for (c, v) in columns
        .iter_mut()
        .zip([Some(5.), Some(4.), Some(3.), None, None])
    {
        c.push(v)
    }
    NumericSnapshot {
        row_ids: (0..9).map(|i| format!("row{}", i * 7)).collect(),
        columns,
        missing_counts: vec![0, 0, 0, 1, 1],
        non_finite_counts: vec![0; 5],
        group_labels: None,
    }
}
fn check(q: usize) {
    let r = reference();
    let x = DMatrix::from_fn(8, 3, |i, j| r.x[i][j]);
    let y = DMatrix::from_fn(8, q, |i, j| r.y[i][j]);
    let model = fit(&x, &y, true, true, 2, 1000).unwrap();
    let coefficients = if q == 1 { r.single } else { r.multiple };
    for a in 0..q {
        for j in 0..3 {
            assert!((model.coefficients[(j, a)] - coefficients[a][j]).abs() < 1e-8);
        }
    }
    assert!((model.vip.iter().map(|v| v * v).sum::<f64>() - 3.).abs() < 1e-9);
}
#[test]
fn dominant_response_is_not_chosen_by_column_order() {
    let x = DMatrix::from_column_slice(4, 2, &[-1., -1., 1., 1., -1., 1., -1., 1.]);
    let mut y = x.clone();
    y.column_mut(1).scale_mut(10.);
    for j in [1, 0] {
        let model = fit(&x, &y, false, false, 1, 1000).unwrap();
        assert!((model.coefficients[(1, j)] - 10.).abs() < 1e-10);
        y.swap_columns(0, 1);
    }
}
#[test]
fn single_response_nipals_reference() {
    check(1)
}
#[test]
fn multi_response_nipals_reference_and_vip_normalization() {
    check(2)
}
#[test]
fn original_unit_predictions_missing_y_is_prediction_only() {
    let data = snapshot();
    let result = compute(&data, 3, &settings()).unwrap();
    assert_eq!(result.prediction_ids, ["row56"]);
    assert_eq!(result.row_ids.len(), 8);
    for (v, w) in result.predictions[0].iter().zip(reference().prediction) {
        assert!((v - w).abs() < 1e-8);
    }
    assert_eq!(result.validation.len(), 2);
}
#[test]
fn incomplete_x_excluded() {
    let mut data = snapshot();
    data.columns[0][8] = None;
    let result = compute(&data, 3, &settings()).unwrap();
    assert!(result.prediction_ids.is_empty());
    assert_eq!(result.excluded, 1);
}
#[test]
fn training_fold_only_scaling() {
    let mut data = snapshot();
    let before = compute(&data, 3, &settings()).unwrap();
    data.columns[3][0] = Some(240.);
    let after = compute(&data, 3, &settings()).unwrap();
    for k in 0..2 {
        assert_eq!(
            before.validation[k].predictions[0],
            after.validation[k].predictions[0]
        );
    }
}
#[test]
fn shuffled_row_ids_keep_oof_mapping() {
    let mut data = snapshot();
    let before = compute(&data, 3, &settings()).unwrap();
    data.row_ids.reverse();
    for column in &mut data.columns {
        column.reverse();
    }
    let after = compute(&data, 3, &settings()).unwrap();
    for (i, id) in before.row_ids.iter().enumerate() {
        let j = after.row_ids.iter().position(|x| x == id).unwrap();
        assert!(
            (before.validation[0].predictions[i][0] - after.validation[0].predictions[j][0]).abs()
                < 1e-9
        );
    }
    for config in [settings().validation, ValidationDefinition::LeaveOneOut] {
        let folds = make_validation_folds(&before.row_ids, &config, None).unwrap();
        let mut held = Vec::new();
        for fold in folds {
            assert!(fold.train.iter().all(|i| !fold.test.contains(i)));
            held.extend(fold.test);
        }
        held.sort();
        assert_eq!(held, (0..8).collect::<Vec<_>>());
    }
}
#[test]
fn constant_training_fold_rejected() {
    let mut data = snapshot();
    data.columns[3][1..8].fill(Some(3.));
    assert!(compute(&data, 3, &settings()).is_err());
}
#[test]
fn infeasible_component_count() {
    let mut s = settings();
    s.components = Components::Fixed { count: 4 };
    assert!(compute(&snapshot(), 3, &s).is_err());
}
#[test]
fn exhausted_covariance_and_nonconvergence() {
    let x = DMatrix::from_row_slice(4, 2, &[1., 2., 2., 1., 3., 4., 4., 3.]);
    let y = x.columns(0, 1).into_owned();
    assert!(fit(&x, &y, true, true, 1, 0).is_err());
    let orthogonal = DMatrix::from_column_slice(4, 1, &[1., -1., -1., 1.]);
    assert!(fit(&x, &orthogonal, false, false, 1, 1000).is_err());
}
