use tauri::State;

use crate::error::AppError;
use crate::models::pareto::{ParetoRequest, ParetoResponse};
use crate::services::pareto_service::ParetoService;
use crate::state::AppState;

#[tauri::command]
pub fn run_pareto(
    state: State<'_, AppState>,
    request: ParetoRequest,
) -> Result<ParetoResponse, AppError> {
    ParetoService::new(&state).run(request)
}
