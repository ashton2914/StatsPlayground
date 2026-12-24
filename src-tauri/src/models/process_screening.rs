use serde::{Deserialize, Serialize};

use super::control_chart::ControlChartField;

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProcessScreeningDefinition {
    pub kind: String,
    #[schemars(length(min = 1, max = 64))]
    pub responses: Vec<ControlChartField>,
    #[schemars(required)]
    pub order: Option<ControlChartField>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProcessScreeningRequest {
    pub analysis_kind: String,
    pub analysis_id: String,
    pub dataset_id: String,
    pub generation: u64,
    pub config_revision: u64,
    pub request_fingerprint: String,
    pub definition: ProcessScreeningDefinition,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreeningCharacteristic {
    pub field: ControlChartField,
    pub rank: Option<usize>,
    pub status: String,
    pub error: Option<String>,
    pub warnings: Vec<String>,
    pub observations: usize,
    pub missing: usize,
    pub non_finite: usize,
    pub mean: Option<f64>,
    pub lower: Option<f64>,
    pub upper: Option<f64>,
    pub moving_range_upper: Option<f64>,
    pub individuals_signals: Option<usize>,
    pub moving_range_signals: Option<usize>,
    pub signal_percent: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessScreeningResponse {
    pub analysis_kind: String,
    pub analysis_id: String,
    pub dataset_id: String,
    pub generation: u64,
    pub config_revision: u64,
    pub request_fingerprint: String,
    pub total_rows: usize,
    pub characteristics: Vec<ScreeningCharacteristic>,
}
