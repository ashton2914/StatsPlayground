import { useTranslation } from "react-i18next";

import { AnalysisFrame, AnalysisStack, AnalysisTable, AnalysisText } from "@/components/analysis/presentation";
import type { MsaEmpResolutionReport as ResolutionReport } from "@/types/msaEmp";

export function MsaEmpResolutionReport({ report, format }: {
  report: ResolutionReport;
  format: (value: number | null) => string;
}) {
  const { t } = useTranslation();
  const title = t("msa.empReports.resolution");
  return <AnalysisFrame title={title} defaultExpanded={false}>
    <AnalysisStack>
      <AnalysisTable title={title} columns={[
        { key: "metric", label: t("msa.metric"), rowHeader: true },
        { key: "value", label: t("msa.value"), numeric: true },
      ]} rows={([
        "currentIncrement", "lowerBoundIncrement", "smallestEffectiveIncrement", "largestEffectiveIncrement",
      ] as const).map((key) => ({
        key, cells: [t(`msa.empReports.${key}`), format(report[key])],
      }))} />
      {report.incrementSource && <AnalysisText>{t(`msa.empReports.incrementSources.${report.incrementSource}`)}</AnalysisText>}
      {report.incrementSource === "inferred" && <AnalysisText>{t("msa.empReports.inferredHint")}</AnalysisText>}
      <AnalysisText role={report.unavailableReason ? "status" : undefined}>
        {report.unavailableReason
          ? t(`msa.empReports.reasons.${report.unavailableReason}`)
          : t(`msa.empReports.recommendations.${report.recommendation}`)}
      </AnalysisText>
    </AnalysisStack>
  </AnalysisFrame>;
}
