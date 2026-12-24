use crate::error::AppError;
use crate::models::msa::{MsaRequest, MsaResponse};
use crate::models::msa_emp_shift::{MsaEmpShiftIdentity, MsaEmpShiftRequest, MsaEmpShiftResponse};
use crate::services::msa_service::MsaService;
use crate::state::AppState;
use tauri::{Manager, State};

#[tauri::command]
pub fn run_msa(state: State<'_, AppState>, request: MsaRequest) -> Result<MsaResponse, AppError> {
    MsaService::new(&state).run(request)
}

#[tauri::command]
pub async fn run_msa_emp_shift(
    app: tauri::AppHandle,
    request: MsaEmpShiftRequest,
) -> Result<MsaEmpShiftResponse, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        MsaService::new(&state).profile_shift(request)
    })
    .await
    .map_err(|error| AppError::Stats(format!("EMP profiler worker failed: {error}")))?
}

#[tauri::command]
pub fn cancel_msa_emp_shift(
    state: State<'_, AppState>,
    identity: MsaEmpShiftIdentity,
) -> Result<(), AppError> {
    MsaService::new(&state).cancel_shift(identity)
}
