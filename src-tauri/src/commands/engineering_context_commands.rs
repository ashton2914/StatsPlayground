use tauri::State;

use crate::error::AppError;
use crate::models::engineering_context::{EngineeringContext, EngineeringContextRequest};
use crate::services::engineering_context_service::EngineeringContextService;
use crate::state::AppState;

#[tauri::command]
pub fn get_engineering_context(
    state: State<'_, AppState>,
    request: EngineeringContextRequest,
) -> Result<EngineeringContext, AppError> {
    EngineeringContextService::new(&state).read(&request)
}
