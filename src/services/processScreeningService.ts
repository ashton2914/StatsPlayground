import { invoke } from "@tauri-apps/api/core";

import type { ProcessScreeningRequest, ProcessScreeningResponse } from "@/types/processScreening";

export const processScreeningService = {
  run: (request: ProcessScreeningRequest) => invoke<ProcessScreeningResponse>("run_process_screening", { request }),
};
