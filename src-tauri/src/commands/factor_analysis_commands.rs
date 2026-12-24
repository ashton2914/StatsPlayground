use tauri::Manager;

use crate::error::AppError;
use crate::models::factor_analysis::{FactorAnalysisRequest, FactorAnalysisResponse};
use crate::services::factor_analysis_service::FactorAnalysisService;
use crate::state::AppState;

#[tauri::command]
pub async fn run_factor_analysis(
    app: tauri::AppHandle,
    request: FactorAnalysisRequest,
) -> Result<FactorAnalysisResponse, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        FactorAnalysisService::new(&app.state::<AppState>()).run(request)
    })
    .await
    .map_err(|e| AppError::Stats(format!("FactorAnalysis worker failed: {e}")))?
}
