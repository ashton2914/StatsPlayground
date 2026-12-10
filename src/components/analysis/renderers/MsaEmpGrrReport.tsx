import { useTranslation } from "react-i18next";

import { AnalysisFrame, AnalysisStack, AnalysisTable, AnalysisText } from "@/components/analysis/presentation";
import { Checkbox } from "@/components/ui";
import type { MsaEmpDisplayPreferences, MsaEmpGrrReport as GrrReport } from "@/types/msaEmp";

const AIAG_LABELS: Record<string, string> = {
  repeatability: "EV", reproducibility: "AV", interaction: "IV",
  gaugeRR: "RR", partVariation: "PV", totalVariation: "TV",
};

export function MsaEmpGrrReport({ report, format, display, disabled, onDisplayChange }: {
  report: GrrReport;
  format: (value: number | null) => string;
  display?: MsaEmpDisplayPreferences;
  disabled?: boolean;
  onDisplayChange?: (patch: MsaEmpDisplayPreferences) => void;
}) {
  const { t } = useTranslation();
  const aiag = report.convention === "aiag";
  const title = t(`msa.empReports.${aiag ? "aiagGaugeRr" : "empGaugeRr"}`);
  const labels = aiag && !!display?.aiagLabels;
  const source = (key: string) => key === "interaction"
    ? t("msa.empReports.interaction") : t(`msa.sources.${key}`, { defaultValue: key });
  const reasons = [...new Set(report.statistics.flatMap((m) => m.unavailableReason ? [m.unavailableReason] : []))];
  return <AnalysisFrame title={title} defaultExpanded={false}>
    <AnalysisStack>
      <AnalysisText>{t("msa.empReports.varianceBasis")}</AnalysisText>
      <AnalysisText>{report.includesInteractions
        ? t("msa.empReports.interactionsIncluded")
        : t("msa.empReports.excludedInteractions", { value: format(report.excludedInteractionVariance) })}</AnalysisText>
      {aiag && onDisplayChange && <div className="analysis-msa-controls">
        <Checkbox checked={!!display?.aiagLabels} disabled={disabled}
          onChange={(e) => onDisplayChange({ aiagLabels: e.target.checked })}>{t("msa.empReports.aiagLabels")}</Checkbox>
        <Checkbox checked={!!display?.discriminationRatio} disabled={disabled}
          onChange={(e) => onDisplayChange({ discriminationRatio: e.target.checked })}>{t("msa.empReports.discriminationRatio")}</Checkbox>
      </div>}
      <AnalysisTable title={title} width="wide" columns={[
        { key: "source", label: t("msa.columns.source"), rowHeader: true },
        ...(labels ? [{ key: "aiag", label: t("msa.empReports.aiagLabel") }] : []),
        ...(["variance", "standardDeviation", "studyVariation", "contributionPercent", "studyPercent", "tolerancePercent"] as const)
          .map((key) => ({ key, label: t(`msa.columns.${key}`), numeric: true })),
      ]} rows={report.components.map((c) => ({
        key: c.source, cells: [
          source(c.source),
          ...(labels ? [AIAG_LABELS[c.source] ?? format(null)] : []),
          format(c.variance), format(c.standardDeviation), format(c.studyVariation),
          format(c.contributionPercent), format(c.studyPercent), format(c.tolerancePercent),
        ],
      }))} />
      <AnalysisText>{t("msa.empReports.componentScope")}</AnalysisText>
      <AnalysisTable title={t("msa.summary")} columns={[
        { key: "metric", label: t("msa.metric"), rowHeader: true },
        { key: "value", label: t("msa.value"), numeric: true },
      ]} rows={report.statistics.map((m) => ({
        key: m.code, cells: [
          t(m.code === "precisionToToleranceRatio" ? "msa.empReports.precisionToToleranceRatio" : `msa.metrics.${m.code}`),
          format(m.value),
        ],
      }))} />
      {reasons.map((reason) => <AnalysisText key={reason} role="status">{t(`msa.empReports.reasons.${reason}`)}</AnalysisText>)}
      {aiag && display?.discriminationRatio && <>
        <AnalysisTable title={t("msa.empReports.discriminationRatio")} columns={[
          { key: "source", label: t("msa.columns.source"), rowHeader: true },
          { key: "value", label: t("msa.value"), numeric: true },
        ]} rows={report.discriminationRatios.map((ratio) => ({
          key: ratio.source, cells: [source(ratio.source), format(ratio.value)],
        }))} />
        {report.discriminationRatios.some((r) => r.unavailableReason) &&
          <AnalysisText role="status">{t("msa.empReports.reasons.zeroRemainingVariance")}</AnalysisText>}
      </>}
    </AnalysisStack>
  </AnalysisFrame>;
}
