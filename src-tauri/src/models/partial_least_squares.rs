use super::multivariate::MultivariateField;
use crate::engine::multivariate_validation::ValidationDefinition;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PartialLeastSquaresDefinition {
    pub kind: String,
    pub algorithm: String,
    pub predictors: Vec<MultivariateField>,
    pub responses: Vec<MultivariateField>,
    pub scale_x: bool,
    pub scale_y: bool,
    pub components: Components,
    pub validation: ValidationDefinition,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PartialLeastSquaresRequest {
    pub analysis_kind: String,
    pub analysis_id: String,
    pub dataset_id: String,
    pub generation: u64,
    pub config_revision: u64,
    pub request_fingerprint: String,
    pub definition: PartialLeastSquaresDefinition,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PartialLeastSquaresResponse {
    pub analysis_kind: String,
    pub analysis_id: String,
    pub dataset_id: String,
    pub generation: u64,
    pub config_revision: u64,
    pub request_fingerprint: String,
    pub result: PartialLeastSquaresResult,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Components {
    Fixed {
        count: usize,
    },
    CrossValidated {
        #[serde(rename = "maxCount")]
        max_count: usize,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlsSettings {
    pub scale_x: bool,
    pub scale_y: bool,
    pub components: Components,
    pub validation: ValidationDefinition,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidationPoint {
    pub count: usize,
    pub mse: f64,
    pub rmse: Vec<f64>,
    pub predictions: Vec<Vec<f64>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PartialLeastSquaresResult {
    pub row_ids: Vec<String>,
    pub prediction_ids: Vec<String>,
    pub excluded: usize,
    pub selected: usize,
    pub validation: Vec<ValidationPoint>,
    pub x_means: Vec<f64>,
    pub x_scales: Vec<f64>,
    pub y_means: Vec<f64>,
    pub y_scales: Vec<f64>,
    pub intercept: Vec<f64>,
    pub coefficients: Vec<Vec<f64>>,
    pub vip: Vec<f64>,
    pub weights: Vec<Vec<f64>>,
    pub x_loadings: Vec<Vec<f64>>,
    pub y_loadings: Vec<Vec<f64>>,
    pub scores: Vec<Vec<f64>>,
    pub explained_x: Vec<f64>,
    pub explained_y: Vec<f64>,
    pub observed: Vec<Vec<f64>>,
    pub fitted: Vec<Vec<f64>>,
    pub residuals: Vec<Vec<f64>>,
    pub predictions: Vec<Vec<f64>>,
    pub r_squared: Vec<f64>,
    pub rmse: Vec<f64>,
}
