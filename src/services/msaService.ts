import { invoke } from "@tauri-apps/api/core";
import type { MsaRequest, MsaResponse } from "@/types/msa";

export const msaService = {
  run: (request: MsaRequest) => invoke<MsaResponse>("run_msa", { request }),
};
