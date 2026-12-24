use super::multivariate::MultivariateField;
use crate::engine::multivariate_validation::ValidationDefinition;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Method {
    Lda,
    Qda,
}
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Priors {
    Equal,
    Empirical,
    Custom {
        #[serde(rename = "probabilitiesByGroup")]
        probabilities_by_group: BTreeMap<String, f64>,
    },
}
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiscriminantDefinition {
    pub kind: String,
    pub predictors: Vec<MultivariateField>,
    pub group: MultivariateField,
    pub method: Method,
    pub priors: Priors,
    pub validation: ValidationDefinition,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiscriminantRequest {
    pub analysis_kind: String,
    pub analysis_id: String,
    pub dataset_id: String,
    pub generation: u64,
    pub config_revision: u64,
    pub request_fingerprint: String,
    pub definition: DiscriminantDefinition,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscriminantResponse {
    pub analysis_kind: String,
    pub analysis_id: String,
    pub dataset_id: String,
    pub generation: u64,
    pub config_revision: u64,
    pub request_fingerprint: String,
    pub result: DiscriminantResult,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Metrics {
    pub matrix: Vec<Vec<usize>>,
    pub accuracy: f64,
    pub by_class: Vec<f64>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Classification {
    pub id: String,
    pub truth: Option<usize>,
    pub predicted: usize,
    pub posterior: Vec<f64>,
    pub tie: bool,
    pub validated: Option<usize>,
    pub validation_posterior: Option<Vec<f64>>,
    pub values: Vec<f64>,
    pub scores: Vec<f64>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscriminantResult {
    pub groups: Vec<String>,
    pub counts: Vec<usize>,
    pub means: Vec<Vec<f64>>,
    pub priors: Vec<f64>,
    pub excluded: usize,
    pub constants: Vec<f64>,
    pub linear: Vec<Vec<f64>>,
    pub precision: Vec<Vec<Vec<f64>>>,
    pub eigenvalues: Vec<f64>,
    pub training: Metrics,
    pub validation: Option<Metrics>,
    pub validation_error: Option<String>,
    pub rows: Vec<Classification>,
}
