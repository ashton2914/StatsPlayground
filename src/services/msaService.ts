import { invoke } from "@tauri-apps/api/core";
import type { MsaRequest, MsaResponse } from "@/types/msa";
import type { MsaEmpShiftIdentity, MsaEmpShiftRequest, MsaEmpShiftResponse } from "@/types/msaEmpShift";

export const msaService = {
  run: (request: MsaRequest) => invoke<MsaResponse>("run_msa", { request }),
  profileShift: (request:MsaEmpShiftRequest) => invoke<MsaEmpShiftResponse>("run_msa_emp_shift",{request}),
  cancelShift: (identity:MsaEmpShiftIdentity) => invoke<void>("cancel_msa_emp_shift",{identity}),
};
