import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { AnalysisKindViewProps } from "@/components/analysis/analysisViewRegistry";
import { AnalysisShell } from "@/components/analysis/presentation";
import { useAnalysisExecution } from "@/components/analysis/useAnalysisExecution";
import type { MsaChartPreferences } from "@/types/msa";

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
    summary={[{ key: "study", label: t("msa.studyLabel"), value: t(`msa.studies.${item.definition.study}`) },{ key: "response", label: t("msa.roles.response"), value: item.definition.roles.response.name }]}
    canEditInputs={!!canEditInputs && dataset != null} onEditInputs={onEditInputs}>
    <MsaAnalysisReport key={item.id} state={state} datasetMissing={dataset == null}
      preferences={currentSave?.charts ?? item.presentation.charts}
      preferenceSaveStatus={currentSave?.status}
      onRetryPreferences={onDefinitionChange && currentSave ? () => { void savePreferences(currentSave.charts); } : undefined}
      onPreferencesChange={onDefinitionChange ? (charts) => { void savePreferences(charts); } : undefined} />
  </AnalysisShell>;
}
