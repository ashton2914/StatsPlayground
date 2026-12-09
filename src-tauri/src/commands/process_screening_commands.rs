use tauri::State;

use crate::error::AppError;
use crate::models::process_screening::{ProcessScreeningRequest, ProcessScreeningResponse};
use crate::services::process_screening_service::ProcessScreeningService;
use crate::state::AppState;

#[tauri::command]
pub fn run_process_screening(
    state: State<'_, AppState>,
    request: ProcessScreeningRequest,
) -> Result<ProcessScreeningResponse, AppError> {
    ProcessScreeningService::new(&state).run(request)
}
