import { invoke } from "@tauri-apps/api/core";
import type { ControlChartRequest, ControlChartResponse } from "@/types/controlChart";

export const controlChartService = {
  run: (request: ControlChartRequest) => invoke<ControlChartResponse>("run_control_chart", { request }),
};
