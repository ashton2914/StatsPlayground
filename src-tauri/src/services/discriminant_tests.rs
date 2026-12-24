use crate::engine::discriminant::compute;
use crate::engine::multivariate_validation::ValidationDefinition;
use crate::models::discriminant::{Method, Priors};
use crate::services::multivariate_data::NumericSnapshot;

#[derive(serde::Deserialize)]
struct Reference {
    x: Vec<f64>,
    lda: f64,
    qda: f64,
}
fn reference() -> Reference {
    serde_json::from_str(include_str!(
        "../../../tests/fixtures/multivariate/discriminant.json"
    ))
    .unwrap()
}
fn data() -> NumericSnapshot {
    NumericSnapshot {
        columns: vec![reference().x.into_iter().map(Some).collect()],
        row_ids: (0..7).map(|i| format!("id-{i}")).collect(),
        missing_counts: vec![0],
        non_finite_counts: vec![0],
        group_labels: Some(
            vec![Some("01".into()); 3]
                .into_iter()
                .chain(vec![Some("2".into()); 3])
                .chain([None])
                .collect(),
        ),
    }
}
const LOO: ValidationDefinition = ValidationDefinition::LeaveOneOut;
#[test]
fn constant_decimal_classes_in_holdout_disable_validation() {
    let mut d = data();
    d.columns[0] = vec![
        Some(0.1),
        Some(0.1),
        Some(0.1),
        Some(0.2),
        Some(0.2),
        Some(0.2),
        Some(0.2),
    ];
    d.group_labels = Some(
        ["A", "A", "A", "A", "B", "B", "B"]
            .map(|s| Some(s.into()))
            .to_vec(),
    );
    let r = compute(&d, &["X"], Method::Lda, &Priors::Equal, &LOO).unwrap();
    assert!(r.validation.is_none() && r.validation_error.is_some());
    assert!(r.rows.iter().all(|row| row.validated.is_none()));
}
#[test]
fn lda_reference_numeric_group_labels_preserved() {
    let r = compute(&data(), &["X"], Method::Lda, &Priors::Equal, &LOO).unwrap();
    assert_eq!(r.groups, ["01", "2"]);
    assert!((r.rows[6].posterior[0] - reference().lda).abs() < 1e-10);
    assert_eq!(r.rows[6].id, "id-6");
    assert_eq!(r.rows[6].truth, None);
    assert_eq!(r.rows[6].validated, None);
    assert_eq!(r.training.matrix.iter().flatten().sum::<usize>(), 6);
    assert_eq!(
        r.validation.unwrap().matrix.iter().flatten().sum::<usize>(),
        6
    );
    assert_eq!(r.eigenvalues.len(), 1);
}
#[test]
fn qda_reference_and_stable_posterior_normalization() {
    let mut d = data();
    let r = compute(&d, &["X"], Method::Qda, &Priors::Equal, &LOO).unwrap();
    assert!((r.rows[6].posterior[0] - reference().qda).abs() < 1e-10);
    d.columns[0][6] = Some(1e6);
    let r = compute(&d, &["X"], Method::Qda, &Priors::Equal, &LOO).unwrap();
    assert_eq!(r.rows[6].posterior, [0., 1.]);
}
#[test]
fn unequal_and_custom_priors() {
    let priors = Priors::Custom {
        probabilities_by_group: [("01".into(), 0.1), ("2".into(), 0.9)].into(),
    };
    let r = compute(&data(), &["X"], Method::Lda, &priors, &LOO).unwrap();
    assert_eq!(r.rows[6].predicted, 1);
    let bad = Priors::Custom {
        probabilities_by_group: [("01".into(), 0.5), ("2".into(), 0.9)].into(),
    };
    assert!(compute(&data(), &["X"], Method::Lda, &bad, &LOO).is_err());
}
#[test]
fn empirical_priors_refit_per_fold() {
    let r = compute(&data(), &["X"], Method::Lda, &Priors::Empirical, &LOO).unwrap();
    let equal = compute(&data(), &["X"], Method::Lda, &Priors::Equal, &LOO).unwrap();
    let a = r.rows[1].validation_posterior.as_ref().unwrap();
    let b = equal.rows[1].validation_posterior.as_ref().unwrap();
    assert!((a[0] / a[1] * b[1] / b[0] - 2. / 3.).abs() < 1e-9);
}
#[test]
fn tiny_class_validation_unavailable_full_model_retained() {
    let mut d = data();
    d.group_labels.as_mut().unwrap()[2] = None;
    let r = compute(&d, &["X"], Method::Qda, &Priors::Equal, &LOO).unwrap();
    assert!(r.validation.is_none() && r.validation_error.is_some());
    assert!(r.rows.iter().all(|row| row.validated.is_none()));
    assert_eq!(r.counts, [2, 3]);
}
#[test]
fn singular_qda_not_regularized() {
    let mut d = data();
    d.columns[0][..3].fill(Some(1.));
    let err = compute(&d, &["Width"], Method::Qda, &Priors::Equal, &LOO)
        .unwrap_err()
        .to_string();
    assert!(err.contains("01") && err.contains("Width"));
}
