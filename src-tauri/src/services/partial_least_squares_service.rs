use std::collections::BTreeSet;

use crate::engine::multivariate_validation::ValidationDefinition;
use crate::engine::partial_least_squares::compute;
use crate::error::AppError;
use crate::models::partial_least_squares::*;
use crate::state::AppState;

use super::multivariate_data::read_numeric_snapshot;

pub(crate) fn validate_definition(d: &PartialLeastSquaresDefinition) -> Result<(), AppError> {
    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    if d.kind != "partialLeastSquares"
        || d.algorithm != "nipals"
        || d.responses.is_empty()
        || d.predictors.is_empty()
        || d.predictors.len() + d.responses.len() > 64
        || matches!(d.validation,ValidationDefinition::KFold{folds,..} if !(2..=100000).contains(&folds))
        || match d.components {
            Components::Fixed { count } => !(1..=d.predictors.len()).contains(&count),
            Components::CrossValidated { max_count } => {
                matches!(d.validation, ValidationDefinition::None)
                    || !(1..=d.predictors.len()).contains(&max_count)
            }
        }
        || d.predictors.iter().chain(&d.responses).any(|f| {
            f.field_type != "continuous"
                || f.name.trim().is_empty()
                || f.column_id.trim().is_empty()
                || !ids.insert(&f.column_id)
                || !names.insert(&f.name)
        })
    {
        return Err(AppError::InvalidParam("PLS requires distinct continuous predictors and responses, valid component limits and validation settings".into()));
    }
    Ok(())
}

pub struct PartialLeastSquaresService<'a> {
    state: &'a AppState,
}

impl<'a> PartialLeastSquaresService<'a> {
    pub fn new(state: &'a AppState) -> Self {
        Self { state }
    }

    pub fn run(
        &self,
        request: PartialLeastSquaresRequest,
    ) -> Result<PartialLeastSquaresResponse, AppError> {
        validate_definition(&request.definition)?;
        if request.analysis_kind != "partialLeastSquares"
            || request.analysis_id.trim().is_empty()
            || request.dataset_id.trim().is_empty()
            || request.config_revision == 0
            || request.request_fingerprint.trim().is_empty()
        {
            return Err(AppError::InvalidParam(
                "Invalid pls request identity".into(),
            ));
        }
        let d = &request.definition;
        let fields = d
            .predictors
            .iter()
            .chain(&d.responses)
            .cloned()
            .collect::<Vec<_>>();
        let snapshot = {
            let db = self
                .state
                .db
                .lock()
                .map_err(|e| AppError::Database(e.to_string()))?;
            read_numeric_snapshot(&db, &request.dataset_id, request.generation, &fields, None)?
        };
        let result = compute(
            &snapshot,
            d.predictors.len(),
            &PlsSettings {
                scale_x: d.scale_x,
                scale_y: d.scale_y,
                components: d.components,
                validation: d.validation,
            },
        )?;
        Ok(PartialLeastSquaresResponse {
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
