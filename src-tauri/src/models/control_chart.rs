use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ControlChartType {
    Imr,
    XbarR,
    XbarS,
    Run,
    P,
    Np,
    C,
    U,
    Ewma,
    Cusum,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(
    tag = "method",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum MemoryChartSettings {
    Ewma {
        target_mean: f64,
        sigma: f64,
        lambda: f64,
        limit_multiplier: f64,
    },
    Cusum {
        target_mean: f64,
        sigma: f64,
        reference_value: f64,
        decision_interval: f64,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ControlChartField {
    pub name: String,
    #[serde(rename = "type")]
    pub field_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ControlChartDefinition {
    pub kind: String,
    pub chart_type: ControlChartType,
    pub response: ControlChartField,
    pub subgroup: Option<ControlChartField>,
    pub order: Option<ControlChartField>,
    pub sample_size_column: Option<ControlChartField>,
    pub sample_size: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory: Option<MemoryChartSettings>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ControlChartRequest {
    pub analysis_kind: String,
    pub analysis_id: String,
    pub dataset_id: String,
    pub generation: u64,
    pub config_revision: u64,
    pub request_fingerprint: String,
    pub definition: ControlChartDefinition,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlChartPoint {
    pub label: String,
    pub row_ids: Vec<String>,
    pub value: f64,
    pub center: f64,
    pub lower: Option<f64>,
    pub upper: Option<f64>,
    pub count: usize,
    pub beyond_limits: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlChartSeries {
    pub code: String,
    pub points: Vec<ControlChartPoint>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlChartResponse {
    pub analysis_kind: String,
    pub analysis_id: String,
    pub dataset_id: String,
    pub generation: u64,
    pub config_revision: u64,
    pub request_fingerprint: String,
    pub chart_type: ControlChartType,
    pub observations: usize,
    pub charts: Vec<ControlChartSeries>,
    pub warnings: Vec<String>,
}
