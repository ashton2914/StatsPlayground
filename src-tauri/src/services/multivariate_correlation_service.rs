use std::collections::BTreeSet;

use crate::engine::multivariate_correlation::compute;
use crate::error::AppError;
use crate::models::multivariate_correlation::*;
use crate::state::AppState;

use super::multivariate_data::read_numeric_snapshot;

pub(crate) fn validate_definition(d: &MultivariateCorrelationDefinition) -> Result<(), AppError> {
    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    if d.kind != "multivariateCorrelation"
        || !(2..=64).contains(&d.variables.len())
        || !d.confidence_level.is_finite()
        || !(0.5..=0.999).contains(&d.confidence_level)
        || d.variables.iter().any(|f| {
            f.field_type != "continuous"
                || f.name.trim().is_empty()
                || f.column_id.trim().is_empty()
                || !ids.insert(&f.column_id)
                || !names.insert(&f.name)
        })
    {
        return Err(AppError::InvalidParam("Correlation requires 2 to 64 distinct continuous columns with stable identities and confidence in [0.5, 0.999]".into()));
    }
    Ok(())
}

pub struct MultivariateCorrelationService<'a> {
    state: &'a AppState,
}

impl<'a> MultivariateCorrelationService<'a> {
    pub fn new(state: &'a AppState) -> Self {
        Self { state }
    }

    pub fn run(
        &self,
        request: MultivariateCorrelationRequest,
    ) -> Result<MultivariateCorrelationResponse, AppError> {
        validate_definition(&request.definition)?;
        if request.analysis_kind != "multivariateCorrelation"
            || request.analysis_id.trim().is_empty()
            || request.dataset_id.trim().is_empty()
            || request.config_revision == 0
            || request.request_fingerprint.trim().is_empty()
        {
            return Err(AppError::InvalidParam(
                "Invalid correlation request identity".into(),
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
        let result = compute(&request.definition, &snapshot)?;
        Ok(MultivariateCorrelationResponse {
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
