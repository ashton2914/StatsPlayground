use tauri::Manager;

use crate::error::AppError;
use crate::models::principal_components::{
    PrincipalComponentsRequest, PrincipalComponentsResponse,
};
use crate::services::principal_components_service::PrincipalComponentsService;
use crate::state::AppState;

#[tauri::command]
pub async fn run_principal_components(
    app: tauri::AppHandle,
    request: PrincipalComponentsRequest,
) -> Result<PrincipalComponentsResponse, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        PrincipalComponentsService::new(&app.state::<AppState>()).run(request)
    })
    .await
    .map_err(|e| AppError::Stats(format!("PrincipalComponents worker failed: {e}")))?
}
