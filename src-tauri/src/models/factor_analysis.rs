use super::multivariate::MultivariateField;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Extraction {
    MaximumLikelihood,
    PrincipalAxis,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Rotation {
    None,
    Varimax,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FactorAnalysisDefinition {
    pub kind: String,
    pub variables: Vec<MultivariateField>,
    pub extraction: Extraction,
    pub factor_count: usize,
    pub rotation: Rotation,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FactorAnalysisRequest {
    pub analysis_kind: String,
    pub analysis_id: String,
    pub dataset_id: String,
    pub generation: u64,
    pub config_revision: u64,
    pub request_fingerprint: String,
    pub definition: FactorAnalysisDefinition,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FactorAnalysisResponse {
    pub analysis_kind: String,
    pub analysis_id: String,
    pub dataset_id: String,
    pub generation: u64,
    pub config_revision: u64,
    pub request_fingerprint: String,
    pub result: FactorAnalysisResult,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FitTest {
    pub statistic: f64,
    pub p_value: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FactorAnalysisResult {
    pub total_rows: usize,
    pub row_ids: Vec<String>,
    pub iterations: usize,
    pub converged: bool,
    pub boundary: bool,
    pub fit: Option<FitTest>,
    pub df: usize,
    pub eigenvalues: Vec<f64>,
    pub loadings: Vec<Vec<f64>>,
    pub unrotated: Vec<Vec<f64>>,
    pub communalities: Vec<f64>,
    pub uniqueness: Vec<f64>,
    pub ss: Vec<f64>,
    pub common: Vec<f64>,
    pub total: Vec<f64>,
    pub score_coefficients: Vec<Vec<f64>>,
    pub scores: Vec<Vec<f64>>,
    pub reproduced: Vec<Vec<f64>>,
    pub residual: Vec<Vec<f64>>,
    pub rms_residual: f64,
}
