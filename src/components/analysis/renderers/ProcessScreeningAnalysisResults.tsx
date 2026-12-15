import { useTranslation } from "react-i18next";

import { describeAnalysisDocument } from "@/components/analysis/analysisEditorRegistry";
import type { AnalysisKindViewProps } from "@/components/analysis/analysisViewRegistry";
import { AnalysisFrame, AnalysisGraph, AnalysisMethods, AnalysisShell, AnalysisStack, AnalysisTable, AnalysisText } from "@/components/analysis/presentation";
import { useAnalysisExecution } from "@/components/analysis/useAnalysisExecution";
import { MsaChart } from "./MsaChart";
import { processScreeningOption } from "./processScreeningOptions";

export function ProcessScreeningAnalysisResults({ item, dataset, runtime, canEditInputs, onEditInputs }: AnalysisKindViewProps<"processScreening">) {
  const { t, i18n } = useTranslation();
  const state = useAnalysisExecution(item, dataset ?? null, runtime);
  const f = (value: number | null) => value === null ? "\u2014"
    : new Intl.NumberFormat(i18n.language, { maximumFractionDigits: 4 }).format(value);
  const result = state.status === "success" && state.analysisKind === "processScreening" ? state.result : null;
  const eligible = result?.characteristics.filter((c) => c.rank !== null).length ?? 0;
  return <AnalysisShell title={item.name} sourceName={dataset?.name ?? t("workspace.analysisSourceMissing")}
    summary={describeAnalysisDocument(item, dataset ?? null, t)} canEditInputs={!!canEditInputs && dataset != null} onEditInputs={onEditInputs}>
    {!dataset ? <AnalysisText role="alert">{t("workspace.analysisSourceMissing")}</AnalysisText>
      : state.status === "error" ? <AnalysisText role="alert">{state.error}</AnalysisText>
      : !result ? <AnalysisText role="status">{t("processScreening.running")}</AnalysisText>
      : <AnalysisStack data-screening-report>
        <AnalysisFrame title={t("processScreening.summary")}>
          <AnalysisText>{t("processScreening.overview", { rows: f(result.totalRows), eligible: f(eligible), total: f(result.characteristics.length) })}</AnalysisText>
        </AnalysisFrame>
        {eligible > 0 && <AnalysisGraph title={t("processScreening.chart")} graphRole="processScreening" strategy={{ mode: "custom", render: () =>
          <MsaChart title={t("processScreening.chart")} option={processScreeningOption(result, t("processScreening.signalPercent"), i18n.language)} /> }} />}
        {eligible === 0 && <AnalysisText role="alert">{t("processScreening.noneAssessable")}</AnalysisText>}
        <AnalysisFrame title={t("processScreening.rankedCharacteristics")}>
          <AnalysisTable title={t("processScreening.rankedCharacteristics")} ariaLabel={t("processScreening.rankedCharacteristics")}
            framed={false} width="wide" columns={[
              { key: "rank", label: t("processScreening.rank"), numeric: true },
              { key: "characteristic", label: t("processScreening.characteristic"), rowHeader: true },
              { key: "status", label: t("processScreening.status") },
              ...["observations", "missing", "nonFinite", "individualsSignals", "signalPercent", "movingRangeSignals", "mean", "lower", "upper", "movingRangeUpper"]
                .map((key) => ({ key, label: t(`processScreening.${key}`), numeric: true })),
            ]} rows={result.characteristics.map((c) => ({
              key: c.field.name,
              cells: [f(c.rank), c.field.name, [
                t(`processScreening.statuses.${c.status}`), c.error,
                ...c.warnings.map((warning) => t(`controlChart.warnings.${warning}`)),
              ].filter(Boolean).join("; "),
                f(c.observations), f(c.missing), f(c.nonFinite), f(c.individualsSignals),
                c.signalPercent === null ? "\u2014" : `${f(c.signalPercent)}%`, f(c.movingRangeSignals),
                f(c.mean), f(c.lower), f(c.upper), f(c.movingRangeUpper)],
            }))} />
        </AnalysisFrame>
        <AnalysisMethods>
          <AnalysisText>{t("processScreening.baselineHint")}</AnalysisText>
          <AnalysisText>{t("processScreening.rankingHint")}</AnalysisText>
          <AnalysisText>{t("processScreening.missingHint")}</AnalysisText>
          <AnalysisText>{t("processScreening.interpretationHint")}</AnalysisText>
        </AnalysisMethods>
      </AnalysisStack>}
  </AnalysisShell>;
}
