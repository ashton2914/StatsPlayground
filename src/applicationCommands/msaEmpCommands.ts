import { analysisExecutors } from "@/components/analysis/analysisExecutors";
import { msaEmpShiftResponseMatches, resolveMsaEmpShiftDependencies } from "@/components/analysis/renderers/useMsaEmpShiftProfiler";
import i18n from "@/i18n";
import { useProjectStore } from "@/stores/useProjectStore";
import { isValidMsaEmpShiftSettings, type MsaEmpShiftRequest } from "@/types/msaEmpShift";
import { cloneValue } from "@/utils/cloneValue";

import type { AnalysisCommandDependencies } from "./analysisCommands";
import { CommandExecutionError } from "./runtime";
import type { AnalysisRunInput, AnalysisRunResult, ApplicationCommandRegistry } from "./types";

type Input = ApplicationCommandRegistry["analysis.msaShiftProfile"]["input"];

export async function runMsaEmpShiftCommand(input:Input, dependencies:AnalysisCommandDependencies & {
  runAnalysis:(input:AnalysisRunInput,controls?:{signal?:AbortSignal})=>Promise<AnalysisRunResult>;
}, signal?:AbortSignal) {
  if (input.settings !== undefined && !isValidMsaEmpShiftSettings(input.settings))
    throw new CommandExecutionError("invalid_input",i18n.t("msa.shift.invalidSettings"));
  const project = useProjectStore.getState();
  const assertProject = () => {
    const current = useProjectStore.getState();
    if (signal?.aborted || current.persistence !== project.persistence || current.project !== project.project)
      throw new CommandExecutionError("cancelled","EMP profiler project changed or request cancelled.");
  };
  assertProject();
  const analysis = await dependencies.runAnalysis({analysisId:input.analysisId},{signal});
  assertProject();
  const {item,dataset,state} = analysis;
  if (item.analysisKind !== "msa" || item.definition.settings.method !== "emp")
    throw new CommandExecutionError("invalid_input","Shift detection requires an EMP analysis.");
  if (state.status !== "success" || state.analysisKind !== "msa")
    throw new CommandExecutionError("execution_failed",state.status === "error" ? state.error : "EMP analysis became stale.",true);
  const basis = state.result.empShiftBasis;
  if (!basis) throw new CommandExecutionError("execution_failed","EMP profiler basis unavailable; rerun the analysis.",true);
  const fingerprint = analysisExecutors.msa.fingerprint(item);
  const assertCurrent = () => {
    assertProject();
    const current = dependencies.getCurrentAnalysis(item.id);
    const source = dependencies.getCurrentDataset(dataset.id);
    if (current?.analysisKind !== "msa" || analysisExecutors.msa.fingerprint(current) !== fingerprint
      || source?.id !== dataset.id || source.generation !== dataset.generation || source.updatedAt !== dataset.updatedAt)
      throw new CommandExecutionError("cancelled","EMP profiler analysis or dataset changed.");
  };
  assertCurrent();
  const settings = input.settings ?? item.definition.settings.empReports?.shiftProfile ?? basis.defaults;
  if (!isValidMsaEmpShiftSettings(settings))
    throw new CommandExecutionError("invalid_input",i18n.t("msa.shift.invalidSettings"));
  const request:MsaEmpShiftRequest = {
    identity:{
      analysisKind:"msa",analysisId:item.id,datasetId:dataset.id,generation:state.result.generation,
      configRevision:item.configRevision,requestFingerprint:state.result.requestFingerprint,
      basisToken:basis.token,profileRequestId:crypto.randomUUID(),
    },settings:cloneValue(settings),
  };
  const {runMsaEmpShift:run,cancelMsaEmpShift:cancel} =
    await resolveMsaEmpShiftDependencies(dependencies.executionRuntime);
  const onAbort = () => {
    void cancel(request.identity).catch((error:unknown)=>{console.warn("EMP command cancellation failed",error);});
  };
  signal?.addEventListener("abort",onAbort,{once:true});
  try {
    assertCurrent();
    const result = await run(request);
    assertCurrent();
    if (!msaEmpShiftResponseMatches(result,request))
      throw new CommandExecutionError("execution_failed","EMP profiler response identity did not match the request.");
    return result;
  } finally {
    signal?.removeEventListener("abort",onAbort);
  }
}
