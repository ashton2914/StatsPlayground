use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum EngineeringContextField {
    PartNumber,
    SubPartNumber,
    DevicePartNumber,
    Description,
    RevisionNumber,
    DevelopmentStage,
    DimId,
    ProjectCodeName,
    DrawingNumber,
    DrawingRevision,
    Requirement,
    Contributors,
    ContributesTo,
}

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EngineeringContextRequest {
    pub dataset_id: String,
    pub generation: u64,
    pub offset: usize,
    pub limit: usize,
}

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EngineeringContextColumn {
    pub field: EngineeringContextField,
    pub column_id: String,
    pub column_name: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EngineeringContextValue {
    pub column_id: String,
    pub value: Option<String>,
    pub truncated: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EngineeringContextGroup {
    pub context_id: String,
    pub source_row_id: String,
    pub row_count: u64,
    pub values: Vec<EngineeringContextValue>,
}

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EngineeringContext {
    pub schema_version: u8,
    pub dataset_id: String,
    pub generation: u64,
    pub offset: usize,
    pub limit: usize,
    pub total_contexts: u64,
    pub total_rows: u64,
    pub columns: Vec<EngineeringContextColumn>,
    pub contexts: Vec<EngineeringContextGroup>,
    pub manual_values: BTreeMap<String, EngineeringContextManualRecord>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EngineeringContextEdits {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_number: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision_number: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub development_stage: Option<String>,
}

impl EngineeringContextEdits {
    pub fn validate(&self) -> Result<(), crate::error::AppError> {
        if [&self.part_number, &self.description, &self.revision_number, &self.development_stage]
            .into_iter().flatten().any(|text| text.len() > 256)
        {
            return Err(crate::error::AppError::InvalidParam("Engineering context edits must not exceed 256 UTF-8 bytes per field".into()));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EngineeringContextManualRecord {
    pub revision: u64,
    pub values: EngineeringContextEdits,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EngineeringContextEditWrite {
    pub source_generation: u64,
    pub values: EngineeringContextEdits,
}
