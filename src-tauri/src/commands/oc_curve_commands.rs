use tauri::State;

use crate::error::AppError;
use crate::models::oc_curve::{OcCurveRequest, OcCurveResponse};
use crate::services::oc_curve_service::OcCurveService;
use crate::state::AppState;

#[tauri::command]
pub fn run_oc_curve(
    state: State<'_, AppState>,
    request: OcCurveRequest,
) -> Result<OcCurveResponse, AppError> {
    OcCurveService::new(&state).run(request)
}
