import { useTranslation } from "react-i18next";
import type { AnalysisKindViewProps } from "@/components/analysis/analysisViewRegistry";
import { AnalysisShell } from "@/components/analysis/presentation";
import { useAnalysisExecution } from "@/components/analysis/useAnalysisExecution";
import { MsaAnalysisReport } from "./MsaAnalysisReport";
import { createMsaChartPresentationPatch } from "../analysisGraphPolicies";

export function MsaAnalysisResults({ item, dataset, runtime, canEditInputs, onEditInputs, onDefinitionChange }: AnalysisKindViewProps<"msa">) {
  const { t } = useTranslation();
  const state = useAnalysisExecution(item, dataset ?? null, runtime);
  return <AnalysisShell title={item.name} sourceName={dataset?.name ?? t("workspace.analysisSourceMissing")}
    summary={[{ key: "study", label: t("msa.studyLabel"), value: t(`msa.studies.${item.definition.study}`) },{ key: "response", label: t("msa.roles.response"), value: item.definition.roles.response.name }]}
    canEditInputs={!!canEditInputs && dataset != null} onEditInputs={onEditInputs}>
    <MsaAnalysisReport key={item.id} state={state} datasetMissing={dataset == null}
      preferences={item.presentation.charts}
      onPreferencesChange={onDefinitionChange ? (charts) => onDefinitionChange(createMsaChartPresentationPatch(item, charts, new Date().toISOString()).patch) : undefined} />
  </AnalysisShell>;
}
