use serde::{Deserialize, Serialize};
use super::msa_emp::{MsaEmpReports, MsaEmpReportSettings};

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
    Auto,
    Reml,
    Ems,
    AverageRange,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MsaCalculationMode {
    DispersionMethodV1,
    JmpMethodV1,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MsaMethod {
    Emp,
    Grr,
    TypeI,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub type_i_criteria: Option<MsaTypeICriteria>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emp_reports: Option<MsaEmpReportSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<MsaMethod>,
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
pub struct MsaTypeICriteria {
    pub conditional_minimum: f64,
    pub pass_minimum: f64,
}

impl Default for MsaTypeICriteria {
    fn default() -> Self {
        Self {
            conditional_minimum: 1.0,
            pass_minimum: 1.33,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaTypeIQqPoint {
    pub quantile: f64,
    pub value: f64,
    pub row_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaTypeIReport {
    pub status: String,
    pub reason: Option<String>,
    pub criteria: MsaTypeICriteria,
    pub confidence_level: f64,
    pub mean: f64,
    pub reference: f64,
    pub bias: f64,
    pub standard_deviation: f64,
    pub cg: Option<f64>,
    pub cgk: Option<f64>,
    pub endpoint_change: f64,
    pub trend_slope: Option<f64>,
    pub trend_lower: Option<f64>,
    pub trend_upper: Option<f64>,
    pub trend_reason: Option<String>,
    pub qq: Vec<MsaTypeIQqPoint>,
    pub skewness: Option<f64>,
    pub excess_kurtosis: Option<f64>,
    pub distribution_reason: Option<String>,
    pub recommendations: Vec<String>,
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
    pub id: String,
    pub operators: Vec<String>,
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
pub struct MsaChartObservation {
    pub row_id: String,
    pub value: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaChartSubgroup {
    pub id: String,
    pub part_id: String,
    pub series_id: String,
    pub operator: String,
    pub part: String,
    pub third: Option<String>,
    pub observations: Vec<MsaChartObservation>,
    pub count: usize,
    pub mean: f64,
    pub range: Option<f64>,
    pub standard_deviation: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaChartLimits {
    pub center: f64,
    pub lower: f64,
    pub upper: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaOperatorMean {
    pub operator: String,
    pub third: Option<String>,
    pub mean: f64,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaFacetCenter {
    pub third: Option<String>,
    pub mean: f64,
    pub dispersion: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaGaugeCharts {
    pub subgroups: Vec<MsaChartSubgroup>,
    pub nested_parts: bool,
    pub interaction_supported: bool,
    pub mean_center: f64,
    pub dispersion_center: Option<f64>,
    pub operator_means: Vec<MsaOperatorMean>,
    pub facet_centers: Vec<MsaFacetCenter>,
    pub mean_limits: Option<MsaChartLimits>,
    pub dispersion_limits: Option<MsaChartLimits>,
    pub limits_unavailable_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaConfusionCell {
    pub operator: String,
    pub reference: String,
    pub rating: String,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaHistogramBin {
    pub lower: f64,
    pub upper: f64,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaHistogram {
    pub bins: Vec<MsaHistogramBin>,
    pub mean: f64,
    pub reference: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaStabilityCharts {
    pub individuals: Vec<MsaPoint>,
    pub moving_ranges: Vec<MsaPoint>,
    pub individual_limits: Option<MsaChartLimits>,
    pub moving_range_limits: Option<MsaChartLimits>,
    pub limits_unavailable_reason: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaCharts {
    pub gauge: Option<MsaGaugeCharts>,
    pub confusion: Vec<MsaConfusionCell>,
    pub histogram: Option<MsaHistogram>,
    pub stability: Option<MsaStabilityCharts>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaNestedAnovaRow {
    pub source: String,
    pub sum_squares: f64,
    pub degrees_of_freedom: usize,
    pub mean_square: Option<f64>,
    pub f_ratio: Option<f64>,
    pub denominator_source: Option<String>,
    pub denominator_degrees_of_freedom: Option<usize>,
    pub p_value: Option<f64>,
    pub significant: Option<bool>,
    pub unavailable_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaNestedAnovaReport {
    pub rows: Vec<MsaNestedAnovaRow>,
    pub unavailable_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaNestedReport {
    pub dominant_measurement_source: String,
    pub significance_level: f64,
    pub anova: MsaNestedAnovaReport,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nested: Option<MsaNestedReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub type_i: Option<MsaTypeIReport>,
    pub analysis_kind: String,
    pub analysis_id: String,
    pub dataset_id: String,
    pub generation: u64,
    pub config_revision: u64,
    pub request_fingerprint: String,
    pub study: MsaStudy,
    pub estimator: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub method: Option<MsaMethod>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub emp: Option<MsaEmpResults>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub emp_reports: Option<MsaEmpReports>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub emp_shift_basis: Option<super::msa_emp_shift::MsaEmpShiftBasis>,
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
    pub charts: MsaCharts,
    pub exclusions: Vec<MsaExclusion>,
    pub warnings: Vec<String>,
    pub iterations: usize,
    pub convergence_score: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaEmpResults {
    pub basis: String,
    pub test_retest_error: f64,
    pub degrees_of_freedom: Option<f64>,
    pub probable_error: f64,
    pub intraclass_no_bias: Option<f64>,
    pub intraclass_with_bias: Option<f64>,
    pub intraclass_with_interaction: Option<f64>,
    pub bias_impact: Option<f64>,
    pub bias_interaction_impact: Option<f64>,
    pub potential_class: Option<u8>,
    pub current_class: Option<u8>,
}
