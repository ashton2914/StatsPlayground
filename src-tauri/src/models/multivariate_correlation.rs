use serde::{Deserialize, Serialize};

use super::multivariate::MultivariateField;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum CorrelationMethod {
    Pearson,
    Spearman,
    Kendall,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum MissingPolicy {
    Pairwise,
    Listwise,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum PAdjustment {
    None,
    Holm,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MultivariateCorrelationDefinition {
    pub kind: String,
    pub variables: Vec<MultivariateField>,
    pub method: CorrelationMethod,
    pub missing_policy: MissingPolicy,
    pub confidence_level: f64,
    pub p_adjustment: PAdjustment,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MultivariateCorrelationRequest {
    pub analysis_kind: String,
    pub analysis_id: String,
    pub dataset_id: String,
    pub generation: u64,
    pub config_revision: u64,
    pub request_fingerprint: String,
    pub definition: MultivariateCorrelationDefinition,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CorrelationCell {
    pub coefficient: Option<f64>,
    pub count: usize,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CorrelationPair {
    pub left: usize,
    pub right: usize,
    pub coefficient: Option<f64>,
    pub count: usize,
    pub reason: Option<String>,
    pub p_value: Option<f64>,
    pub p_reason: Option<String>,
    pub adjusted_p_value: Option<f64>,
    pub significant: Option<bool>,
    pub confidence_interval: Option<[f64; 2]>,
    pub interval_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CorrelationDisplayRow {
    pub row_id: String,
    pub values: Vec<Option<f64>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MultivariateCorrelationResult {
    pub total_rows: usize,
    pub complete_rows: usize,
    pub missing_counts: Vec<usize>,
    pub non_finite_counts: Vec<usize>,
    pub matrix: Vec<Vec<CorrelationCell>>,
    pub pairs: Vec<CorrelationPair>,
    pub test_family_size: usize,
    pub display_rows: Vec<CorrelationDisplayRow>,
    pub display_sampled: bool,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MultivariateCorrelationResponse {
    pub analysis_kind: String,
    pub analysis_id: String,
    pub dataset_id: String,
    pub generation: u64,
    pub config_revision: u64,
    pub request_fingerprint: String,
    pub result: MultivariateCorrelationResult,
}
