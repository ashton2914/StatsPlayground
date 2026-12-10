use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MsaEmpThresholdRule {
    pub enabled: bool,
    pub threshold: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MsaEmpWindowRule {
    pub enabled: bool,
    pub window: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MsaEmpWindowThresholdRule {
    pub enabled: bool,
    pub window: usize,
    pub threshold: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MsaEmpCountRule {
    pub enabled: bool,
    pub window: usize,
    pub count: usize,
    pub threshold: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MsaEmpShiftRules {
    pub rule1: MsaEmpThresholdRule,
    pub rule2: MsaEmpWindowRule,
    pub rule3: MsaEmpWindowRule,
    pub rule4: MsaEmpWindowRule,
    pub rule5: MsaEmpCountRule,
    pub rule6: MsaEmpCountRule,
    pub rule7: MsaEmpWindowThresholdRule,
    pub rule8: MsaEmpWindowThresholdRule,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum MsaEmpShiftAxis {
    MeanShift,
    ShiftedPartSd,
    BiasSd,
    RepeatabilitySd,
    InControlPartSd,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MsaEmpShiftCurve {
    pub input: MsaEmpShiftAxis,
    pub lower: f64,
    pub upper: f64,
    pub points: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MsaEmpShiftSettings {
    pub schema_version: u8,
    pub mean_shift: f64,
    pub shifted_part_sd: f64,
    pub bias_sd: f64,
    pub repeatability_sd: f64,
    pub in_control_part_sd: f64,
    pub subgroup_size: usize,
    pub subgroup_count: usize,
    pub rules: MsaEmpShiftRules,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub curve: Option<MsaEmpShiftCurve>,
}

impl MsaEmpShiftSettings {
    pub fn from_components(part_sd: f64, bias_sd: f64, repeatability_sd: f64) -> Self {
        Self {
            schema_version: 1,
            mean_shift: 0.0,
            shifted_part_sd: part_sd,
            bias_sd,
            repeatability_sd,
            in_control_part_sd: part_sd,
            subgroup_size: 1,
            subgroup_count: 10,
            curve: None,
            rules: MsaEmpShiftRules {
                rule1: MsaEmpThresholdRule {
                    enabled: true,
                    threshold: 3.0,
                },
                rule2: MsaEmpWindowRule {
                    enabled: false,
                    window: 9,
                },
                rule3: MsaEmpWindowRule {
                    enabled: false,
                    window: 6,
                },
                rule4: MsaEmpWindowRule {
                    enabled: false,
                    window: 14,
                },
                rule5: MsaEmpCountRule {
                    enabled: false,
                    window: 3,
                    count: 2,
                    threshold: 2.0,
                },
                rule6: MsaEmpCountRule {
                    enabled: false,
                    window: 5,
                    count: 4,
                    threshold: 1.0,
                },
                rule7: MsaEmpWindowThresholdRule {
                    enabled: false,
                    window: 15,
                    threshold: 1.0,
                },
                rule8: MsaEmpWindowThresholdRule {
                    enabled: false,
                    window: 8,
                    threshold: 1.0,
                },
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MsaEmpShiftIdentity {
    pub analysis_kind: String,
    pub analysis_id: String,
    pub dataset_id: String,
    pub generation: u64,
    pub config_revision: u64,
    pub request_fingerprint: String,
    pub basis_token: String,
    pub profile_request_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MsaEmpShiftRequest {
    pub identity: MsaEmpShiftIdentity,
    pub settings: MsaEmpShiftSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MsaEmpShiftEstimate {
    pub probability: f64,
    pub standard_error: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MsaEmpShiftPoint {
    pub input: f64,
    pub detection: MsaEmpShiftEstimate,
    pub false_alarm: MsaEmpShiftEstimate,
    pub chart_sigma: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MsaEmpShiftResponse {
    pub identity: MsaEmpShiftIdentity,
    pub settings: MsaEmpShiftSettings,
    pub detection: MsaEmpShiftEstimate,
    pub false_alarm: MsaEmpShiftEstimate,
    pub chart_sigma: f64,
    pub method: String,
    pub paths: usize,
    pub batches: usize,
    pub work: usize,
    pub fresh_history: bool,
    pub curve: Vec<MsaEmpShiftPoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaEmpShiftBasis {
    pub token: String,
    pub defaults: MsaEmpShiftSettings,
    pub fit_reused: bool,
}
