import { invoke } from "@tauri-apps/api/core";

import { isPartialLeastSquaresResponse, type PartialLeastSquaresRequest, type PartialLeastSquaresResponse } from "@/types/partialLeastSquares";

export const partialLeastSquaresService = {
  async run(request: PartialLeastSquaresRequest): Promise<PartialLeastSquaresResponse> {
    const response: unknown = await invoke("run_partial_least_squares", { request });
    if (!isPartialLeastSquaresResponse(response, request)) throw new Error("PartialLeastSquares response identity or shape did not match the request.");
    return response;
  },
};
