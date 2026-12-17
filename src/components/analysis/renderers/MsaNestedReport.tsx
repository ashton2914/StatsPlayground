import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";

import { AnalysisFrame, AnalysisStack, AnalysisTable, AnalysisText } from "@/components/analysis/presentation";
import type { MsaResponse } from "@/types/msa";

export function MsaNestedReport({ result, format, children }: {
  result: MsaResponse;
  format: (value: number | null) => string;
  children: ReactNode;
}) {
  const { t, i18n } = useTranslation();
  const report = result.nested;
  if (!report) return null;
  const gauge = result.components.find((component) => component.source === "gaugeRR");
  const categories = result.metrics.find((metric) => metric.code === "distinctCategories")?.value
    ?? result.empReports?.aiagGaugeRr.statistics.find((metric) => metric.code === "distinctCategories")?.value;
  const source = (code: string) => t(`msa.sources.${code}`, { defaultValue: code });
  const reason = (code: string) => t(`msa.nested.reasons.${code}`);
  const statistic = (value: number | null) => value != null && value !== 0
    && (Math.abs(value) < 0.0001 || Math.abs(value) >= 1_000_000)
    ? new Intl.NumberFormat(i18n.language, { notation: "scientific", maximumSignificantDigits: 6 }).format(value)
    : format(value);
  return <AnalysisStack data-msa-nested>
    <AnalysisFrame title={t("msa.nested.conclusion")}>
      <AnalysisText>{t(`msa.nested.dominant.${report.dominantMeasurementSource}`)}</AnalysisText>
      <AnalysisTable title={t("msa.nested.evidence")} ariaLabel={t("msa.nested.evidence")} columns={[
        { key: "metric", label: t("msa.metric"), rowHeader: true },
        { key: "value", label: t("msa.value"), numeric: true },
      ]} rows={[
        { key: "study", cells: [t("msa.metrics.gaugeRRPercent"), format(gauge?.studyPercent ?? null)] },
        { key: "categories", cells: [t("msa.metrics.distinctCategories"), format(categories ?? null)] },
        { key: "tolerance", cells: [t("msa.metrics.gaugeRRTolerancePercent"), format(gauge?.tolerancePercent ?? null)] },
      ]} />
      {gauge?.tolerancePercent == null && <AnalysisText>{t("msa.nested.toleranceUnavailable")}</AnalysisText>}
      <AnalysisText>{t(`msa.nested.actions.${report.dominantMeasurementSource}`)}</AnalysisText>
      <AnalysisText>{t("msa.nested.confounding")}</AnalysisText>
    </AnalysisFrame>
    {children}
    <AnalysisFrame title={t("msa.nested.anova")}>
      {report.anova.unavailableReason ? <AnalysisText role="status">{reason(report.anova.unavailableReason)}</AnalysisText> : <>
        <AnalysisText>{t("msa.nested.classicalTests")}</AnalysisText>
        <AnalysisTable title={t("msa.nested.anova")} ariaLabel={t("msa.nested.anova")} framed={false} width="wide" columns={[
          { key: "source", label: t("msa.columns.source"), rowHeader: true },
          ...["sumSquares", "degreesOfFreedom", "meanSquare", "fRatio", "pValue"].map((key) => ({
            key, label: t(`msa.nested.columns.${key}`), numeric: true,
          })),
          { key: "denominator", label: t("msa.nested.columns.denominator") },
          { key: "denominatorDf", label: t("msa.nested.columns.denominatorDf"), numeric: true },
          { key: "reason", label: t("msa.reason") },
        ]} rows={report.anova.rows.map((row) => ({ key: row.source, cells: [
          source(row.source), statistic(row.sumSquares), row.degreesOfFreedom, statistic(row.meanSquare),
          statistic(row.fRatio), statistic(row.pValue), row.denominatorSource ? source(row.denominatorSource) : "—",
          format(row.denominatorDegreesOfFreedom), row.unavailableReason ? reason(row.unavailableReason) : "—",
        ] }))} />
      </>}
    </AnalysisFrame>
  </AnalysisStack>;
}
