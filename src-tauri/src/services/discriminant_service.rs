use std::collections::BTreeSet;

use crate::engine::discriminant::compute;
use crate::engine::multivariate_validation::ValidationDefinition;
use crate::error::AppError;
use crate::models::discriminant::*;
use crate::state::AppState;

use super::multivariate_data::read_numeric_snapshot;

pub(crate) fn validate_definition(d: &DiscriminantDefinition) -> Result<(), AppError> {
    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    if d.kind != "discriminant"
        || !(1..=63).contains(&d.predictors.len())
        || d.group.name.trim().is_empty()
        || d.group.column_id.trim().is_empty()
        || !matches!(d.group.field_type.as_str(), "nominal" | "ordinal")
        || matches!(d.validation,ValidationDefinition::KFold{folds,..} if !(2..=100000).contains(&folds))
        || matches!(&d.priors,Priors::Custom{probabilities_by_group:m} if !(2..=64).contains(&m.len()) || m.iter().any(|(k,v)|k.trim().is_empty() || !v.is_finite() || *v<=0.) || (m.values().sum::<f64>()-1.).abs()>1e-10)
        || d.predictors.iter().any(|f| {
            f.field_type != "continuous"
                || f.name == d.group.name
                || f.column_id == d.group.column_id
                || f.name.trim().is_empty()
                || f.column_id.trim().is_empty()
                || !ids.insert(&f.column_id)
                || !names.insert(&f.name)
        })
    {
        return Err(AppError::InvalidParam("Check the categorical group, distinct numeric predictors, priors and validation options".into()));
    }
    Ok(())
}

pub struct DiscriminantService<'a> {
    state: &'a AppState,
}

impl<'a> DiscriminantService<'a> {
    pub fn new(state: &'a AppState) -> Self {
        Self { state }
    }

    pub fn run(&self, request: DiscriminantRequest) -> Result<DiscriminantResponse, AppError> {
        validate_definition(&request.definition)?;
        if request.analysis_kind != "discriminant"
            || request.analysis_id.trim().is_empty()
            || request.dataset_id.trim().is_empty()
            || request.config_revision == 0
            || request.request_fingerprint.trim().is_empty()
        {
            return Err(AppError::InvalidParam(
                "Invalid discriminant request identity".into(),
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
                &request.definition.predictors,
                Some(&request.definition.group),
            )?
        };
        let names = request
            .definition
            .predictors
            .iter()
            .map(|f| f.name.as_str())
            .collect::<Vec<_>>();
        let result = compute(
            &snapshot,
            &names,
            request.definition.method,
            &request.definition.priors,
            &request.definition.validation,
        )?;
        Ok(DiscriminantResponse {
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
