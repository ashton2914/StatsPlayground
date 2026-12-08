use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ParetoField {
    pub name: String,
    #[serde(rename = "type")]
    pub field_type: String,
    pub column_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ParetoDefinition {
    pub kind: String,
    pub category: ParetoField,
    pub frequency: Option<ParetoField>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ParetoRequest {
    pub analysis_kind: String,
    pub analysis_id: String,
    pub dataset_id: String,
    pub generation: u64,
    pub config_revision: u64,
    pub request_fingerprint: String,
    pub definition: ParetoDefinition,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParetoCategory {
    pub category: String,
    pub count: u64,
    pub percent: f64,
    pub cumulative_count: u64,
    pub cumulative_percent: f64,
    pub leading_contributor: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParetoResponse {
    pub analysis_kind: String,
    pub analysis_id: String,
    pub dataset_id: String,
    pub generation: u64,
    pub config_revision: u64,
    pub request_fingerprint: String,
    pub observations: usize,
    pub total_count: u64,
    pub reference_percent: f64,
    pub leading_category_count: usize,
    pub leading_percent: f64,
    pub categories: Vec<ParetoCategory>,
}
