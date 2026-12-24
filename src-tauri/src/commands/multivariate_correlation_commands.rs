use tauri::Manager;

use crate::error::AppError;
use crate::models::multivariate_correlation::{
    MultivariateCorrelationRequest, MultivariateCorrelationResponse,
};
use crate::services::multivariate_correlation_service::MultivariateCorrelationService;
use crate::state::AppState;

#[tauri::command]
pub async fn run_multivariate_correlation(
    app: tauri::AppHandle,
    request: MultivariateCorrelationRequest,
) -> Result<MultivariateCorrelationResponse, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        MultivariateCorrelationService::new(&app.state::<AppState>()).run(request)
    })
    .await
    .map_err(|e| AppError::Stats(format!("Correlation worker failed: {e}")))?
}
