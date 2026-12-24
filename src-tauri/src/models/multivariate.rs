use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MultivariateField {
    pub column_id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub field_type: String,
}
