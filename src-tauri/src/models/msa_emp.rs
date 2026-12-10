use serde::{Deserialize, Serialize};

use super::msa::{MsaComponent, MsaExclusion, MsaMetric, MsaPoint};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MsaEmpReportSettings {
    pub schema_version: u8,
    pub alpha: f64,
    pub include_interactions_in_reproducibility: bool,
    pub measurement_increment: Option<f64>,
    pub lower_tolerance: Option<f64>,
    pub upper_tolerance: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shift_profile: Option<super::msa_emp_shift::MsaEmpShiftSettings>,
}

impl Default for MsaEmpReportSettings {
    fn default() -> Self {
        Self {
            schema_version: 1,
            alpha: 0.05,
            include_interactions_in_reproducibility: false,
            measurement_increment: None,
            lower_tolerance: None,
            upper_tolerance: None,
            shift_profile: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MsaGrrConvention {
    Emp,
    Aiag,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaEmpDiscriminationRatio {
    pub source: String,
    pub value: Option<f64>,
    pub unavailable_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaEmpGrrReport {
    pub convention: MsaGrrConvention,
    pub includes_interactions: bool,
    pub model_variance: f64,
    pub excluded_interaction_variance: f64,
    pub components: Vec<MsaComponent>,
    pub statistics: Vec<MsaMetric>,
    pub discrimination_ratios: Vec<MsaEmpDiscriminationRatio>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaEmpResolutionReport {
    pub current_increment: Option<f64>,
    pub increment_source: Option<String>,
    pub lower_bound_increment: f64,
    pub smallest_effective_increment: f64,
    pub largest_effective_increment: f64,
    pub recommendation: String,
    pub unavailable_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaEmpReports {
    pub schema_version: u8,
    pub emp_gauge_rr: MsaEmpGrrReport,
    pub aiag_gauge_rr: MsaEmpGrrReport,
    pub effective_resolution: MsaEmpResolutionReport,
    pub comparisons: MsaEmpComparisons,
    pub linearity: MsaLinearityReport,
    pub misclassification: MsaEmpMisclassificationReport,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaEmpMisclassificationReport {
    pub mean: f64,
    pub part_variance: f64,
    pub measurement_variance: f64,
    pub lower: Option<f64>,
    pub upper: Option<f64>,
    pub tolerance_width: Option<f64>,
    pub method: String,
    pub probabilities: Vec<MsaMetric>,
    pub unavailable_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaBiasTest {
    pub reference: Option<f64>,
    pub observations: usize,
    pub bias: f64,
    pub standard_error: Option<f64>,
    pub degrees_of_freedom: usize,
    pub t_ratio: Option<f64>,
    pub lower: Option<f64>,
    pub upper: Option<f64>,
    pub p_value: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaLinearityAnovaRow {
    pub source: String,
    pub degrees_of_freedom: usize,
    pub sum_squares: f64,
    pub mean_square: Option<f64>,
    pub f_ratio: Option<f64>,
    pub p_value: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaLinearityReport {
    pub confidence_level: f64,
    pub observations: usize,
    pub exclusions: Vec<MsaExclusion>,
    pub statistics: Vec<MsaMetric>,
    pub anova: Vec<MsaLinearityAnovaRow>,
    pub overall_bias: Option<MsaBiasTest>,
    pub average_bias: Vec<MsaBiasTest>,
    pub points: Vec<MsaPoint>,
    pub warnings: Vec<String>,
    pub unavailable_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaEmpComparisonLevel {
    pub level: String,
    pub value: f64,
    pub lower: f64,
    pub upper: f64,
    pub decision: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaEmpComparison {
    pub factor: String,
    pub method: String,
    pub alpha: f64,
    pub denominator_df: Option<f64>,
    pub center: Option<f64>,
    pub critical_method: Option<String>,
    pub calibration_samples: usize,
    pub groups: Vec<MsaEmpComparisonLevel>,
    pub unavailable_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaEmpComparisons {
    pub bias: MsaEmpComparison,
    pub test_retest: MsaEmpComparison,
}
