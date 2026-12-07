use crate::error::AppError;
use crate::models::msa::{MsaRequest, MsaResponse};
use crate::services::msa_service::MsaService;
use crate::state::AppState;
use tauri::State;

#[tauri::command]
pub fn run_msa(state: State<'_, AppState>, request: MsaRequest) -> Result<MsaResponse, AppError> {
    MsaService::new(&state).run(request)
}
