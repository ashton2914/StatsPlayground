use serde::{Deserialize, Serialize};

fn required_nullable<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer)
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum OcCurveModel {
    Binomial {},
    Hypergeometric { lot_size: u64 },
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum OcQualityLevel {
    Fraction { value: f64 },
    LotCount { value: u64 },
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OcCurvePlan {
    pub id: String,
    pub name: String,
    pub sample_size: u64,
    pub acceptance_number: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OcPlotRange {
    pub lower_percent: f64,
    pub upper_percent: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OcRiskPoints {
    pub aql: OcQualityLevel,
    pub ltpd: OcQualityLevel,
    #[schemars(required)]
    #[serde(deserialize_with = "required_nullable")]
    pub alpha_target: Option<f64>,
    #[schemars(required)]
    #[serde(deserialize_with = "required_nullable")]
    pub beta_target: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OcCurveDefinition {
    pub kind: String,
    pub model: OcCurveModel,
    pub plans: Vec<OcCurvePlan>,
    pub plot_range: OcPlotRange,
    pub evaluation_points: Vec<OcQualityLevel>,
    #[schemars(required)]
    #[serde(deserialize_with = "required_nullable")]
    pub risk_points: Option<OcRiskPoints>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OcCurveRequest {
    pub analysis_kind: String,
    pub analysis_id: String,
    pub dataset_id: String,
    pub generation: u64,
    pub config_revision: u64,
    pub request_fingerprint: String,
    pub definition: OcCurveDefinition,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcCurveResponse {
    pub analysis_kind: String,
    pub analysis_id: String,
    pub dataset_id: String,
    pub generation: u64,
    pub config_revision: u64,
    pub request_fingerprint: String,
    pub result: OcCurveResult,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcProbability {
    pub value: f64,
    pub log_value: Option<f64>,
    pub underflowed: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcCurvePoint {
    pub fraction_nonconforming: f64,
    pub lot_nonconforming: Option<u64>,
    pub acceptance: OcProbability,
    pub rejection: OcProbability,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcRiskResult {
    pub aql: OcCurvePoint,
    pub ltpd: OcCurvePoint,
    pub alpha: OcProbability,
    pub beta: OcProbability,
    pub alpha_meets_target: Option<bool>,
    pub beta_meets_target: Option<bool>,
    pub meets_targets: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcCurvePlanResult {
    pub plan_id: String,
    pub sample_size: u64,
    pub acceptance_number: u64,
    pub rejection_number: u64,
    pub curve: Vec<OcCurvePoint>,
    pub evaluations: Vec<OcCurvePoint>,
    pub risks: Option<OcRiskResult>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcCurveComparison {
    pub least_inspection_plan_ids: Vec<String>,
    pub lowest_producer_risk_plan_ids: Vec<String>,
    pub lowest_consumer_risk_plan_ids: Vec<String>,
    pub plans_meeting_targets: Option<Vec<String>>,
    pub recommended_plan_ids: Option<Vec<String>>,
    pub inspection_protection_tradeoff: bool,
    pub producer_consumer_tradeoff: bool,
    pub inspection_protection_tradeoff_plans: Option<[String; 2]>,
    pub producer_consumer_tradeoff_plans: Option<[String; 2]>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcCurveResult {
    pub plans: Vec<OcCurvePlanResult>,
    pub comparison: OcCurveComparison,
}
