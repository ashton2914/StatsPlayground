use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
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

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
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

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imr: Option<ImrSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spc: Option<ImrSettings>,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum SpcRule {
    Beyond3,
    Run9,
    Trend6,
    Alternating14,
    TwoOfThree2,
    FourOfFive1,
    Within15,
    Outside8,
    Run8,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ImrSettings {
    pub rules: Vec<SpcRule>,
    pub measurement: String,
    pub units: String,
    pub source: String,
    pub lsl: Option<f64>,
    pub usl: Option<f64>,
    pub metadata: Vec<ControlChartField>,
    pub show_navigator: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImrRuleHit {
    pub rule: SpcRule,
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpcDiagnostics {
    pub code: String,
    pub rules: Vec<SpcRule>,
    pub hits: Vec<ImrRuleHit>,
    pub flagged_points: usize,
    pub sigma: Option<f64>,
    pub warnings: Vec<String>,
    pub criteria: Vec<SpcRuleCriterion>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SpcEvaluationBasis {
    Plotted,
    Standardized,
    Ordered,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpcRuleCriterion {
    pub rule: SpcRule,
    pub basis: SpcEvaluationBasis,
    pub window_length: usize,
    pub lower: Option<f64>,
    pub upper: Option<f64>,
    pub available: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImrDiagnostics {
    pub mean: f64,
    pub average_mr: f64,
    pub sigma: f64,
    pub flagged_points: usize,
    pub moving_range_signals: usize,
    pub specification_exceedances: usize,
    pub hits: Vec<ImrRuleHit>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlChartInspection {
    pub request: ControlChartRequest,
    pub rows: Vec<ControlChartInspectionRow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selection: Option<ControlChartSelection>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_rows: Option<usize>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ControlChartSelection {
    pub code: String,
    pub index: usize,
    pub offset: usize,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlChartInspectionRow {
    pub row_id: String,
    pub values: Vec<ControlChartInspectionValue>,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlChartInspectionValue {
    pub column: String,
    pub value: Option<String>,
    pub truncated: bool,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sample_size: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_count: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub standardized_value: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlChartSampleSize {
    pub minimum: f64,
    pub maximum: f64,
    pub constant: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ControlChartValidationStatus {
    Checked,
    RequiresReview,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlChartValidation {
    pub code: String,
    pub status: ControlChartValidationStatus,
    pub affected_count: usize,
    pub observations: Vec<usize>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlChartSummary {
    pub subgroup_count: usize,
    pub sample_size: Option<ControlChartSampleSize>,
    pub total_inspected: Option<f64>,
    pub total_defective: Option<f64>,
    pub pooled_p: Option<f64>,
    pub total_defects: Option<f64>,
    pub total_opportunity: Option<f64>,
    pub validation: Vec<ControlChartValidation>,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub imr: Option<ImrDiagnostics>,
    pub spc: Vec<SpcDiagnostics>,
    pub summary: ControlChartSummary,
}
