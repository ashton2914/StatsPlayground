import { invoke } from "@tauri-apps/api/core";

import { isMultivariateCorrelationResponse, type MultivariateCorrelationRequest, type MultivariateCorrelationResponse } from "@/types/multivariateCorrelation";

export const multivariateCorrelationService = {
  async run(request: MultivariateCorrelationRequest): Promise<MultivariateCorrelationResponse> {
    const response: unknown = await invoke("run_multivariate_correlation", { request });
    if (!isMultivariateCorrelationResponse(response, request)) throw new Error("Correlation response identity or shape did not match the request.");
    return response;
  },
};
