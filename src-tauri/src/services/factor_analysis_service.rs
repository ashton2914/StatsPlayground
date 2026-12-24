use std::collections::BTreeSet;

use crate::engine::factor_analysis::compute;
use crate::error::AppError;
use crate::models::factor_analysis::*;
use crate::state::AppState;

use super::multivariate_data::read_numeric_snapshot;

pub(crate) fn validate_definition(d: &FactorAnalysisDefinition) -> Result<(), AppError> {
    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    if d.kind != "factorAnalysis"
        || crate::engine::factor_analysis::degrees(d.variables.len(), d.factor_count).is_none()
        || d.variables.iter().any(|f| {
            f.field_type != "continuous"
                || f.name.trim().is_empty()
                || f.column_id.trim().is_empty()
                || !ids.insert(&f.column_id)
                || !names.insert(&f.name)
        })
    {
        return Err(AppError::InvalidParam(
            "Select 3 to 64 distinct continuous columns and an identifiable factor count".into(),
        ));
    }
    Ok(())
}

pub struct FactorAnalysisService<'a> {
    state: &'a AppState,
}

impl<'a> FactorAnalysisService<'a> {
    pub fn new(state: &'a AppState) -> Self {
        Self { state }
    }

    pub fn run(&self, request: FactorAnalysisRequest) -> Result<FactorAnalysisResponse, AppError> {
        validate_definition(&request.definition)?;
        if request.analysis_kind != "factorAnalysis"
            || request.analysis_id.trim().is_empty()
            || request.dataset_id.trim().is_empty()
            || request.config_revision == 0
            || request.request_fingerprint.trim().is_empty()
        {
            return Err(AppError::InvalidParam(
                "Invalid factor request identity".into(),
            ));
        }
        let snapshot = {
            let db = self
                .state
                .db
                .lock()
                .map_err(|e| AppError::Database(e.to_string()))?;
            read_numeric_snapshot(
                &db,
                &request.dataset_id,
                request.generation,
                &request.definition.variables,
                None,
            )?
        };
        let result = compute(
            &snapshot,
            request.definition.extraction,
            request.definition.factor_count,
            request.definition.rotation,
            2000,
        )?;
        Ok(FactorAnalysisResponse {
            analysis_kind: request.analysis_kind,
            analysis_id: request.analysis_id,
            dataset_id: request.dataset_id,
            generation: request.generation,
            config_revision: request.config_revision,
            request_fingerprint: request.request_fingerprint,
            result,
        })
    }
}
