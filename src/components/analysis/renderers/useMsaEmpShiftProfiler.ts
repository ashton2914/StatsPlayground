import { useEffect, useRef, useState } from "react";

import { stableDistributionReportValue } from "@/components/distribution/useDistributionReport";
import { isValidMsaEmpShiftSettings, type MsaEmpShiftIdentity, type MsaEmpShiftRequest, type MsaEmpShiftResponse, type MsaEmpShiftSettings } from "@/types/msaEmpShift";

export type MsaEmpShiftState =
  | { status:"idle"; key:null }
  | { status:"loading"; key:string }
  | { status:"success"; key:string; result:MsaEmpShiftResponse }
  | { status:"error"; key:string; error:string };

export interface MsaEmpShiftDependencies {
  runMsaEmpShift: (request:MsaEmpShiftRequest) => Promise<MsaEmpShiftResponse>;
  cancelMsaEmpShift: (identity:MsaEmpShiftIdentity) => Promise<void>;
}

export async function resolveMsaEmpShiftDependencies(overrides?:Partial<MsaEmpShiftDependencies>):Promise<MsaEmpShiftDependencies> {
  if (overrides?.runMsaEmpShift && overrides.cancelMsaEmpShift)
    return {runMsaEmpShift:overrides.runMsaEmpShift,cancelMsaEmpShift:overrides.cancelMsaEmpShift};
  const {msaService} = await import("@/services/msaService");
  return {
    runMsaEmpShift:overrides?.runMsaEmpShift ?? msaService.profileShift,
    cancelMsaEmpShift:overrides?.cancelMsaEmpShift ?? msaService.cancelShift,
  };
}

export function useMsaEmpShiftProfiler(
  identity:Omit<MsaEmpShiftIdentity,"profileRequestId">,
  settings:MsaEmpShiftSettings,
  sourceVersion:string,
  overrides?:Partial<MsaEmpShiftDependencies>,
  debounceMs=300,
):MsaEmpShiftState {
  const key = isValidMsaEmpShiftSettings(settings)
    ? JSON.stringify(stableDistributionReportValue({identity,settings,sourceVersion})) : null;
  const currentKey = useRef(key);
  currentKey.current = key;
  const latest = useRef({identity,settings});
  latest.current = {identity,settings};
  const [snapshot,setSnapshot] = useState<MsaEmpShiftState>({status:"idle",key:null});
  const run = overrides?.runMsaEmpShift;
  const cancel = overrides?.cancelMsaEmpShift;
  useEffect(()=>{
    if (key === null) return;
    let mounted = true;
    let controller:ReturnType<typeof createMsaEmpShiftController>|null = null;
    const timer = setTimeout(()=>{
      void (async()=>{
        const dependencies = await resolveMsaEmpShiftDependencies({runMsaEmpShift:run,cancelMsaEmpShift:cancel});
        if (!mounted || currentKey.current !== key) return;
        controller = createMsaEmpShiftController({
          ...dependencies,getCurrentKey:()=>currentKey.current,
          onStateChange:(state)=>{if(mounted)setSnapshot(state);},
        });
        const input = latest.current;
        await controller.run({
          identity:{...input.identity,profileRequestId:crypto.randomUUID()},
          settings:structuredClone(input.settings),
        },key);
      })().catch((error:unknown)=>{
        if (mounted && currentKey.current === key)
          setSnapshot({status:"error",key,error:error instanceof Error ? error.message : String(error)});
      });
    },debounceMs);
    return ()=>{
      mounted = false;
      clearTimeout(timer);
      controller?.cancel();
    };
  },[key,run,cancel,debounceMs]);
  // Effects run after paint; the current full key masks the old estimate now.
  return snapshot.key === key ? snapshot : key === null ? {status:"idle",key:null} : {status:"loading",key};
}

export function msaEmpShiftResponseMatches(response:MsaEmpShiftResponse, request:MsaEmpShiftRequest):boolean {
  const keys = ["analysisKind","analysisId","datasetId","generation","configRevision",
    "requestFingerprint","basisToken","profileRequestId"] as const;
  return keys.every((key)=>response.identity[key] === request.identity[key])
    && JSON.stringify(stableDistributionReportValue(response.settings))
      === JSON.stringify(stableDistributionReportValue(request.settings));
}

export function createMsaEmpShiftController(dependencies:MsaEmpShiftDependencies & {
  getCurrentKey:()=>string|null;
  onStateChange?:(state:MsaEmpShiftState)=>void;
}) {
  let state:MsaEmpShiftState = {status:"idle",key:null};
  let active:{request:MsaEmpShiftRequest;token:number}|null = null;
  let serial = 0;
  const setState = (next:MsaEmpShiftState) => {
    state = next;
    dependencies.onStateChange?.(next);
  };
  const cancelActive = () => {
    const previous = active;
    active = null;
    serial++;
    if (previous) void dependencies.cancelMsaEmpShift(previous.request.identity)
      .catch((error:unknown)=>{console.warn("EMP profiler cancellation failed",error);});
  };
  return {
    getState:()=>state,
    run:async(request:MsaEmpShiftRequest,key:string)=>{
      cancelActive();
      if (dependencies.getCurrentKey() !== key) {
        setState({status:"idle",key:null});
        return;
      }
      const token = ++serial;
      const submitted = structuredClone(request);
      active = {request:submitted,token};
      setState({status:"loading",key});
      try {
        const result = await dependencies.runMsaEmpShift(submitted);
        if (active?.token !== token) return;
        if (dependencies.getCurrentKey() !== key) {
          setState({status:"idle",key:null});
          return;
        }
        if (!msaEmpShiftResponseMatches(result,submitted))
          throw new Error("EMP profiler response identity did not match the request.");
        setState({status:"success",key,result});
      } catch (error) {
        if (active?.token !== token) return;
        if (dependencies.getCurrentKey() !== key) {
          setState({status:"idle",key:null});
          return;
        }
        setState({status:"error",key,error:error instanceof Error ? error.message : String(error)});
      } finally {
        if (active?.token === token) active = null;
      }
    },
    cancel:()=>{
      cancelActive();
      setState({status:"idle",key:null});
    },
  };
}
