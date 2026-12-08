import { invoke } from "@tauri-apps/api/core";

import type { ParetoRequest, ParetoResponse } from "@/types/pareto";

export const paretoService = {
  run: (request: ParetoRequest): Promise<ParetoResponse> => invoke("run_pareto", { request }),
};
