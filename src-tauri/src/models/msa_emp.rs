use serde::{Deserialize, Serialize};

use super::msa::{MsaComponent, MsaMetric};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MsaEmpReportSettings {
    pub schema_version: u8,
    pub alpha: f64,
    pub include_interactions_in_reproducibility: bool,
    pub measurement_increment: Option<f64>,
    pub lower_tolerance: Option<f64>,
    pub upper_tolerance: Option<f64>,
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
