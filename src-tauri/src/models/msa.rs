use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MsaStudy {
    Crossed,
    Advanced,
    Expanded,
    Attribute,
    LinearityBias,
    Stability,
    Destructive,
    TypeI,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MsaModel {
    Main,
    Crossed,
    TwoFactorInteractions,
    Nested,
    CrossedThenNested,
    NestedThenCrossed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MsaEstimator {
    Reml,
    Ems,
    AverageRange,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MsaCalculationMode {
    DispersionMethodV1,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MsaChartDispersionType {
    #[default]
    Range,
    StandardDeviation,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MsaField {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column_id: Option<String>,
    pub name: String,
    #[serde(rename = "type")]
    pub field_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MsaRoles {
    pub response: MsaField,
    pub part: Option<MsaField>,
    pub operator: Option<MsaField>,
    pub third: Option<MsaField>,
    pub reference: Option<MsaField>,
    pub order: Option<MsaField>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MsaSettings {
    pub model: MsaModel,
    pub estimator: MsaEstimator,
    #[serde(default)]
    pub chart_dispersion_type: MsaChartDispersionType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calculation_mode: Option<MsaCalculationMode>,
    pub confidence_level: f64,
    pub sigma_multiplier: f64,
    pub tolerance: Option<f64>,
    pub reference_value: Option<f64>,
    pub tolerance_portion: f64,
    pub historical_sigma: Option<f64>,
    pub max_iterations: usize,
    pub convergence_limit: f64,
    pub missing_policy: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MsaDefinition {
    pub kind: String,
    pub study: MsaStudy,
    pub roles: MsaRoles,
    pub settings: MsaSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaRequest {
    pub analysis_kind: String,
    pub analysis_id: String,
    pub dataset_id: String,
    pub generation: u64,
    pub config_revision: u64,
    pub request_fingerprint: String,
    pub definition: MsaDefinition,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaMetric {
    pub code: String,
    pub value: Option<f64>,
    pub unavailable_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaComponent {
    pub source: String,
    pub variance: f64,
    pub standard_deviation: f64,
    pub study_variation: f64,
    pub contribution_percent: Option<f64>,
    pub study_percent: Option<f64>,
    pub tolerance_percent: Option<f64>,
    pub boundary: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaAgreement {
    pub comparison: String,
    pub inspected: usize,
    pub matched: usize,
    pub agreement: f64,
    pub lower: f64,
    pub upper: f64,
    pub kappa: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaPoint {
    pub row_id: String,
    pub x: f64,
    pub y: f64,
    pub group: String,
    pub fitted: Option<f64>,
    pub lower: Option<f64>,
    pub upper: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaExclusion {
    pub row_id: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaDispersionSubgroup {
    pub operator: String,
    pub part: String,
    pub third: Option<String>,
    pub count: usize,
    pub value: Option<f64>,
    pub unavailable_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaDispersion {
    pub chart_type: MsaChartDispersionType,
    pub average: Option<f64>,
    pub subgroups: Vec<MsaDispersionSubgroup>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaResponse {
    pub analysis_kind: String,
    pub analysis_id: String,
    pub dataset_id: String,
    pub generation: u64,
    pub config_revision: u64,
    pub request_fingerprint: String,
    pub study: MsaStudy,
    pub estimator: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub calculation_mode: Option<MsaCalculationMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<MsaModel>,
    pub observations: usize,
    pub metrics: Vec<MsaMetric>,
    pub components: Vec<MsaComponent>,
    pub agreements: Vec<MsaAgreement>,
    pub points: Vec<MsaPoint>,
    pub dispersion: Option<MsaDispersion>,
    pub exclusions: Vec<MsaExclusion>,
    pub warnings: Vec<String>,
    pub iterations: usize,
    pub convergence_score: Option<f64>,
}
