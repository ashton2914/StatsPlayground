import { invoke } from "@tauri-apps/api/core";

import { isFactorAnalysisResponse, type FactorAnalysisRequest, type FactorAnalysisResponse } from "@/types/factorAnalysis";

export const factorAnalysisService = {
  async run(request: FactorAnalysisRequest): Promise<FactorAnalysisResponse> {
    const response: unknown = await invoke("run_factor_analysis", { request });
    if (!isFactorAnalysisResponse(response, request)) throw new Error("FactorAnalysis response identity or shape did not match the request.");
    return response;
  },
};
