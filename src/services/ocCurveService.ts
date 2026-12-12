import { invoke } from "@tauri-apps/api/core";
import type { OcCurveRequest, OcCurveResponse } from "@/types/ocCurve";

export const ocCurveService = {
  run: (request: OcCurveRequest): Promise<OcCurveResponse> => invoke("run_oc_curve", { request }),
};
