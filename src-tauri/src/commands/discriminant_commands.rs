use tauri::Manager;

use crate::error::AppError;
use crate::models::discriminant::{DiscriminantRequest, DiscriminantResponse};
use crate::services::discriminant_service::DiscriminantService;
use crate::state::AppState;

#[tauri::command]
pub async fn run_discriminant(
    app: tauri::AppHandle,
    request: DiscriminantRequest,
) -> Result<DiscriminantResponse, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        DiscriminantService::new(&app.state::<AppState>()).run(request)
    })
    .await
    .map_err(|e| AppError::Stats(format!("Discriminant worker failed: {e}")))?
}
