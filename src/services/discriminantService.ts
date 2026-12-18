import { invoke } from "@tauri-apps/api/core";

import { isDiscriminantResponse, type DiscriminantRequest, type DiscriminantResponse } from "@/types/discriminant";

export const discriminantService = {
  async run(request: DiscriminantRequest): Promise<DiscriminantResponse> {
    const response: unknown = await invoke("run_discriminant", { request });
    if (!isDiscriminantResponse(response, request)) throw new Error("Discriminant response identity or shape did not match the request.");
    return response;
  },
};
