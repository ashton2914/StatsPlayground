use tauri::Manager;

use crate::error::AppError;
use crate::models::partial_least_squares::{
    PartialLeastSquaresRequest, PartialLeastSquaresResponse,
};
use crate::services::partial_least_squares_service::PartialLeastSquaresService;
use crate::state::AppState;

#[tauri::command]
pub async fn run_partial_least_squares(
    app: tauri::AppHandle,
    request: PartialLeastSquaresRequest,
) -> Result<PartialLeastSquaresResponse, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        PartialLeastSquaresService::new(&app.state::<AppState>()).run(request)
    })
    .await
    .map_err(|e| AppError::Stats(format!("PartialLeastSquares worker failed: {e}")))?
}
