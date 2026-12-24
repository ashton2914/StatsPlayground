use super::multivariate::MultivariateField;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Basis {
    Correlation,
    Covariance,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Retention {
    Count { count: usize },
    CumulativeVariance { percent: f64 },
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PrincipalComponentsDefinition {
    pub kind: String,
    pub variables: Vec<MultivariateField>,
    pub basis: Basis,
    pub retention: Retention,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PrincipalComponentsRequest {
    pub analysis_kind: String,
    pub analysis_id: String,
    pub dataset_id: String,
    pub generation: u64,
    pub config_revision: u64,
    pub request_fingerprint: String,
    pub definition: PrincipalComponentsDefinition,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrincipalComponentsResponse {
    pub analysis_kind: String,
    pub analysis_id: String,
    pub dataset_id: String,
    pub generation: u64,
    pub config_revision: u64,
    pub request_fingerprint: String,
    pub result: PrincipalComponentsResult,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrincipalComponentsResult {
    pub total_rows: usize,
    pub row_ids: Vec<String>,
    pub missing_counts: Vec<usize>,
    pub non_finite_counts: Vec<usize>,
    pub means: Vec<f64>,
    pub scales: Vec<f64>,
    pub rank: usize,
    pub retained: usize,
    pub eigenvalues: Vec<f64>,
    pub explained: Vec<f64>,
    pub cumulative: Vec<f64>,
    pub coefficients: Vec<Vec<f64>>,
    pub loadings: Vec<Vec<f64>>,
    pub scores: Vec<Vec<f64>>,
    pub biplot_rows: Vec<Vec<f64>>,
    pub biplot_variables: Vec<Vec<f64>>,
}
