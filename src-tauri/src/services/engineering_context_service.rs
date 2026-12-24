use crate::engine::duckdb_engine::DuckDbEngine;
use crate::error::AppError;
use crate::models::engineering_context::{
    EngineeringContext, EngineeringContextColumn, EngineeringContextField, EngineeringContextGroup,
    EngineeringContextRequest, EngineeringContextValue,
    EngineeringContextEdits, EngineeringContextManualRecord,
};
use crate::state::AppState;
use duckdb::OptionalExt;

fn classify_header(header: &str) -> Option<EngineeringContextField> {
    use EngineeringContextField::*;
    let normalized = header
        .chars()
        .filter(|ch| {
            !ch.is_whitespace() && !matches!(ch, '-' | '_' | '/' | '.' | '(' | ')' | '（' | '）')
        })
        .flat_map(char::to_lowercase)
        .collect::<String>();
    Some(match normalized.as_str() {
        "partnumber" | "partno" | "pn" | "零件号" | "零件號" | "料号" | "料號" => {
            PartNumber
        }
        "subpartnumber" | "subpartno" | "subpartpn" | "子零件号" | "子零件號" => {
            SubPartNumber
        }
        "devicepartnumber" | "devicepartno" | "devicepn" | "设备零件号" | "裝置零件號" => {
            DevicePartNumber
        }
        "description" | "partdescription" | "描述" | "零件描述" => Description,
        "revision" | "revisionnumber" | "rev" | "partrevision" | "partrev" | "零件版本" | "版本号" | "版本號" => RevisionNumber,
        "developmentstage" | "developmentphase" | "开发阶段" | "開發階段" | "研发阶段" | "研發階段" => DevelopmentStage,
        "dimid" | "dimensionid" | "dimensionnumber" | "尺寸编号" | "尺寸編號" => DimId,
        "projectcodename" | "projectcode" | "项目代号" | "專案代號" => ProjectCodeName,
        "drawingnumber" | "drawingno" | "drawingid" | "图纸编号" | "圖面編號" => {
            DrawingNumber
        }
        "drawingrevision" | "drawingrev" | "图纸版本" | "圖面版本" => DrawingRevision,
        "requirement" | "requirements" | "drawingrequirement" | "要求" | "图纸要求"
        | "圖面要求" => Requirement,
        "contributors" | "contributor" | "贡献来源" | "貢獻來源" => Contributors,
        "contributesto" | "贡献对象" | "貢獻對象" => ContributesTo,
        _ => return None,
    })
}

pub struct EngineeringContextService<'a> {
    state: &'a AppState,
}

impl<'a> EngineeringContextService<'a> {
    pub fn new(state: &'a AppState) -> Self {
        Self { state }
    }

    pub fn read(
        &self,
        request: &EngineeringContextRequest,
    ) -> Result<EngineeringContext, AppError> {
        if request.dataset_id.trim().is_empty()
            || !(1..=25).contains(&request.limit)
            || request.offset > 9_007_199_254_740_991
        {
            return Err(AppError::InvalidParam("Engineering context requires a dataset and a page size of 1–25 with a safe non-negative offset".into()));
        }
        let db = self
            .state
            .db
            .lock()
            .map_err(|error| AppError::Database(error.to_string()))?;
        if db.get_dataset_generation(&request.dataset_id)? != request.generation {
            return Err(AppError::InvalidParam("Stale dataset generation".into()));
        }
        let columns = db
            .get_table_column_descriptors(&request.dataset_id)?
            .into_iter()
            .filter_map(|column| {
                classify_header(&column.name).map(|field| EngineeringContextColumn {
                    field,
                    column_id: column.column_id,
                    column_name: column.name,
                })
            })
            .collect::<Vec<_>>();
        if columns.len() > 32 {
            return Err(AppError::InvalidParam(
                "Engineering context supports at most 32 recognized source columns".into(),
            ));
        }
        let table =
            DuckDbEngine::quote_identifier(&DuckDbEngine::internal_table_name(&request.dataset_id));
        let mut output = EngineeringContext {
            schema_version: 1,
            dataset_id: request.dataset_id.clone(),
            generation: request.generation,
            offset: request.offset,
            limit: request.limit,
            total_contexts: 0,
            total_rows: 0,
            columns,
            contexts: vec![],
            manual_values: Default::default(),
        };
        if output.columns.is_empty() {
            output.total_rows =
                db.conn()
                    .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                        row.get::<_, u64>(0)
                    })?;
        } else {
            let identifiers = output
                .columns
                .iter()
                .map(|column| DuckDbEngine::quote_identifier(&column.column_name))
                .collect::<Vec<_>>();
            let group_by = identifiers.join(", ");
            // Group full stored values; shortening is only an outer display projection.
            let totals_sql = format!("SELECT COUNT(*)::BIGINT, COALESCE(SUM(n), 0)::BIGINT FROM (SELECT COUNT(*) AS n FROM {table} GROUP BY {group_by})");
            let (total_contexts, total_rows) = db.conn().query_row(&totals_sql, [], |row| {
                Ok((row.get::<_, u64>(0)?, row.get::<_, u64>(1)?))
            })?;
            output.total_contexts = total_contexts;
            output.total_rows = total_rows;
            let projections = identifiers
                .iter()
                .map(|name| format!("LEFT(CAST({name} AS VARCHAR), 257)"))
                .collect::<Vec<_>>()
                .join(", ");
            let identity_columns = serde_json::to_string(&output.columns.iter().map(|column| (&column.column_id, &column.field)).collect::<Vec<_>>())
                .map_err(|error| AppError::InvalidParam(error.to_string()))?;
            let identity_values = identifiers.iter().map(|name| format!("CAST({name} AS VARCHAR)")).collect::<Vec<_>>().join(", ");
            let sql = format!("SELECT MIN(_row_id)::VARCHAR, COUNT(*)::BIGINT, {projections}, sha256(? || to_json(list_value({identity_values}))) FROM {table} GROUP BY {group_by} ORDER BY MIN(_row_id) LIMIT ? OFFSET ?");
            let mut statement = db.conn().prepare(&sql)?;
            let mut rows =
                statement.query(duckdb::params![identity_columns, request.limit as i64, request.offset as i64])?;
            while let Some(row) = rows.next()? {
                let mut values = Vec::with_capacity(output.columns.len());
                for (index, column) in output.columns.iter().enumerate() {
                    let mut value: Option<String> = row.get(index + 2)?;
                    let truncated = value.as_ref().is_some_and(|text| text.len() > 256);
                    if let Some(text) = value.as_mut() {
                        let mut end = text.len().min(256);
                        while !text.is_char_boundary(end) {
                            end -= 1;
                        }
                        text.truncate(end);
                    }
                    values.push(EngineeringContextValue {
                        column_id: column.column_id.clone(),
                        value,
                        truncated,
                    });
                }
                output.contexts.push(EngineeringContextGroup {
                    context_id: row.get(output.columns.len() + 2)?,
                    source_row_id: row.get(0)?,
                    row_count: row.get(1)?,
                    values,
                });
            }
        }
        let has_settings: bool = db.conn().query_row(
            "SELECT EXISTS(SELECT 1 FROM information_schema.tables WHERE table_name='_project_settings')",
            [], |row| row.get(0),
        )?;
        if has_settings {
            let context_ids = if output.columns.is_empty() {
                vec!["unclassified".to_string()]
            } else {
                output.contexts.iter().map(|group| group.context_id.clone()).collect()
            };
            for context_id in context_ids {
                let key = format!("engineeringContext:{}:{context_id}", request.dataset_id);
                let record: Option<(u64, String)> = db.conn().query_row(
                    "SELECT revision,value_json FROM _project_settings WHERE key=?",
                    [&key], |row| Ok((row.get(0)?, row.get(1)?)),
                ).optional()?;
                if let Some((revision, json)) = record {
                    let values: EngineeringContextEdits = serde_json::from_str(&json)
                        .map_err(|error| AppError::InvalidParam(format!("Invalid engineering context edits: {error}")))?;
                    values.validate()?;
                    output.manual_values.insert(context_id, EngineeringContextManualRecord { revision, values });
                }
            }
        }
        let bytes = serde_json::to_vec(&output)
            .map_err(|error| AppError::InvalidParam(error.to_string()))?;
        if bytes.len() > 64 * 1024 {
            return Err(AppError::InvalidParam(
                "Engineering context exceeds 64 KiB; request a smaller page".into(),
            ));
        }
        Ok(output)
    }
}

#[cfg(test)]
#[path = "engineering_context_tests.rs"]
mod tests;
