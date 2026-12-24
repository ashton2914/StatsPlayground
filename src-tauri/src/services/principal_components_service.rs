use std::collections::BTreeSet;

use crate::engine::principal_components::compute;
use crate::error::AppError;
use crate::models::principal_components::*;
use crate::state::AppState;

use super::multivariate_data::read_numeric_snapshot;

pub(crate) fn validate_definition(d: &PrincipalComponentsDefinition) -> Result<(), AppError> {
    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    if d.kind != "principalComponents"
        || !(2..=64).contains(&d.variables.len())
        || match d.retention {
            Retention::Count { count } => !(1..=d.variables.len()).contains(&count),
            Retention::CumulativeVariance { percent } => !(percent > 0. && percent <= 100.),
        }
        || d.variables.iter().any(|f| {
            f.field_type != "continuous"
                || f.name.trim().is_empty()
                || f.column_id.trim().is_empty()
                || !ids.insert(&f.column_id)
                || !names.insert(&f.name)
        })
    {
        return Err(AppError::InvalidParam("PCA requires 2 to 64 distinct continuous columns and a valid component count or variance target".into()));
    }
    Ok(())
}

pub struct PrincipalComponentsService<'a> {
    state: &'a AppState,
}

impl<'a> PrincipalComponentsService<'a> {
    pub fn new(state: &'a AppState) -> Self {
        Self { state }
    }

    pub fn run(
        &self,
        request: PrincipalComponentsRequest,
    ) -> Result<PrincipalComponentsResponse, AppError> {
        validate_definition(&request.definition)?;
        if request.analysis_kind != "principalComponents"
            || request.analysis_id.trim().is_empty()
            || request.dataset_id.trim().is_empty()
            || request.config_revision == 0
            || request.request_fingerprint.trim().is_empty()
        {
            return Err(AppError::InvalidParam(
                "Invalid pca request identity".into(),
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
        let names = request
            .definition
            .variables
            .iter()
            .map(|f| f.name.as_str())
            .collect::<Vec<_>>();
        let result = compute(
            &snapshot,
            &names,
            request.definition.basis,
            request.definition.retention,
        )?;
        Ok(PrincipalComponentsResponse {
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
