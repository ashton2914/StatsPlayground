import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { AnalysisKindViewProps } from "@/components/analysis/analysisViewRegistry";
import { describeAnalysisDocument } from "@/components/analysis/analysisEditorRegistry";
import { AnalysisShell } from "@/components/analysis/presentation";
import { useAnalysisExecution } from "@/components/analysis/useAnalysisExecution";
import type { MsaChartPreferences } from "@/types/msa";
import { MSA_EMP_REPORT_DEFAULTS } from "@/types/msaEmp";
import type { MsaEmpShiftSettings } from "@/types/msaEmpShift";

import { MsaAnalysisReport } from "./MsaAnalysisReport";
import { createMsaChartPresentationPatch } from "../analysisGraphPolicies";

type PreferenceSave = {
  analysisId: string;
  charts: MsaChartPreferences;
  status: "saving" | "failed";
};

export function MsaAnalysisResults({ item, dataset, runtime, canEditInputs, onEditInputs, onDefinitionChange }: AnalysisKindViewProps<"msa">) {
  const { t } = useTranslation();
  const state = useAnalysisExecution(item, dataset ?? null, runtime);
  const [preferenceSave, setPreferenceSave] = useState<PreferenceSave | null>(null);
  const saveAttempt = useRef(0);
  const saving = useRef(false);
  const owner = JSON.stringify([item.id,item.source.datasetId,dataset?.generation,dataset?.updatedAt]);
  const savedSettings = item.definition.settings.empReports?.shiftProfile;
  const savedKey = JSON.stringify(savedSettings ?? null);
  const activeOwner = useRef(owner);
  activeOwner.current = owner;
  const [shiftDraft,setShiftDraft] = useState<{owner:string;savedKey:string;value:MsaEmpShiftSettings}|null>(null);
  const [shiftSave,setShiftSave] = useState<{owner:string;value:MsaEmpShiftSettings;status:"saving"|"failed"}|null>(null);
  const shiftAttempt = useRef(0);
  const shiftSaving = useRef(false);
  useEffect(()=>{
    shiftAttempt.current++;
    shiftSaving.current=false;
    return ()=>{shiftAttempt.current++;};
  },[owner]);
  const currentShiftSave = shiftSave?.owner === owner ? shiftSave : null;
  const shiftSettings = currentShiftSave?.value ?? (shiftDraft?.owner === owner && shiftDraft.savedKey === savedKey ? shiftDraft.value : savedSettings);
  const saveShift = async (value:MsaEmpShiftSettings)=>{
    if (!onDefinitionChange || shiftSaving.current) return;
    const attempt=++shiftAttempt.current;
    shiftSaving.current=true;
    setShiftDraft({owner,savedKey,value});
    setShiftSave({owner,value,status:"saving"});
    try {
      await onDefinitionChange({
        definition:{...item.definition,settings:{...item.definition.settings,empReports:{
          ...MSA_EMP_REPORT_DEFAULTS,...item.definition.settings.empReports,shiftProfile:structuredClone(value),
        }}},configRevision:item.configRevision+1,updatedAt:new Date().toISOString(),
      });
      if (attempt === shiftAttempt.current && activeOwner.current === owner) setShiftSave(null);
    } catch (error) {
      console.error("MSA profiler settings update failed",error);
      if (attempt === shiftAttempt.current && activeOwner.current === owner) setShiftSave({owner,value,status:"failed"});
    } finally {
      if (attempt === shiftAttempt.current && activeOwner.current === owner) shiftSaving.current=false;
    }
  };
  useEffect(() => {
    saveAttempt.current++;
    saving.current = false;
    setPreferenceSave(null);
    return () => { saveAttempt.current++; };
  }, [item.id]);
  const currentSave = preferenceSave?.analysisId === item.id ? preferenceSave : null;
  const savePreferences = async (charts: MsaChartPreferences) => {
    if (!onDefinitionChange || saving.current) return;
    const attempt = ++saveAttempt.current;
    saving.current = true;
    setPreferenceSave({ analysisId: item.id, charts, status: "saving" });
    try {
      await onDefinitionChange(createMsaChartPresentationPatch(item, charts, new Date().toISOString()).patch);
      if (attempt === saveAttempt.current) setPreferenceSave(null);
    } catch (error) {
      console.error("MSA chart preference update failed", error);
      if (attempt === saveAttempt.current) setPreferenceSave({ analysisId: item.id, charts, status: "failed" });
    } finally {
      if (attempt === saveAttempt.current) saving.current = false;
    }
  };
  return <AnalysisShell title={item.name} sourceName={dataset?.name ?? t("workspace.analysisSourceMissing")}
    summary={describeAnalysisDocument(item, dataset ?? null, t)}
    canEditInputs={!!canEditInputs && dataset != null} onEditInputs={onEditInputs}>
    <MsaAnalysisReport key={item.id} state={state} datasetMissing={dataset == null}
      preferences={currentSave?.charts ?? item.presentation.charts}
      preferenceSaveStatus={currentSave?.status}
      onRetryPreferences={onDefinitionChange && currentSave ? () => { void savePreferences(currentSave.charts); } : undefined}
      onPreferencesChange={onDefinitionChange ? (charts) => { void savePreferences(charts); } : undefined}
      shift={{
        settings:shiftSettings,sourceVersion:owner,runtime,saveStatus:currentShiftSave?.status,
        defaultExpanded:shiftDraft?.owner === owner,
        onChange:onDefinitionChange ? (value)=>{
          setShiftDraft({owner,savedKey,value});
          if (currentShiftSave?.status === "failed") setShiftSave({owner,value,status:"failed"});
        } : undefined,
        onSave:onDefinitionChange ? (value)=>{void saveShift(value);} : undefined,
        onRetry:onDefinitionChange && currentShiftSave ? ()=>{void saveShift(currentShiftSave.value);} : undefined,
      }} />
  </AnalysisShell>;
}
