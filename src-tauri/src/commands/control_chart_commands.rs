use crate::error::AppError;
use crate::models::control_chart::{
    ControlChartInspection, ControlChartRequest, ControlChartResponse, ControlChartSelection,
};
use crate::services::control_chart_service::ControlChartService;
use crate::state::AppState;
use tauri::State;

#[tauri::command]
pub fn run_control_chart(
    state: State<'_, AppState>,
    request: ControlChartRequest,
) -> Result<ControlChartResponse, AppError> {
    ControlChartService::new(&state).run(request)
}

#[tauri::command]
pub fn inspect_control_chart_point(
    state: State<'_, AppState>,
    request: ControlChartRequest,
    row_ids: Vec<String>,
) -> Result<ControlChartInspection, AppError> {
    ControlChartService::new(&state).inspect(request, row_ids)
}

#[tauri::command]
pub fn inspect_control_chart_selection(
    state: State<'_, AppState>,
    request: ControlChartRequest,
    selection: ControlChartSelection,
) -> Result<ControlChartInspection, AppError> {
    ControlChartService::new(&state).inspect_selection(request, selection)
}
