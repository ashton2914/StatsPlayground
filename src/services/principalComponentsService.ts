import { invoke } from "@tauri-apps/api/core";

import { isPrincipalComponentsResponse, type PrincipalComponentsRequest, type PrincipalComponentsResponse } from "@/types/principalComponents";

export const principalComponentsService = {
  async run(request: PrincipalComponentsRequest): Promise<PrincipalComponentsResponse> {
    const response: unknown = await invoke("run_principal_components", { request });
    if (!isPrincipalComponentsResponse(response, request)) throw new Error("PrincipalComponents response identity or shape did not match the request.");
    return response;
  },
};
