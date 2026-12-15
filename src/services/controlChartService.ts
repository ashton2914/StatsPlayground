import { invoke } from "@tauri-apps/api/core";
import type { ControlChartRequest, ControlChartResponse, ControlChartInspection } from "@/types/controlChart";

export const controlChartService = {
  run: (request: ControlChartRequest) => invoke<ControlChartResponse>("run_control_chart", { request }),
  inspect: (request: ControlChartRequest, rowIds: string[]) =>
    invoke<ControlChartInspection>("inspect_control_chart_point", { request, rowIds }),
};
