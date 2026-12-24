import { useTranslation } from "react-i18next";

import { AnalysisFrame, AnalysisMethods, AnalysisStack, AnalysisTable, AnalysisText } from "@/components/analysis/presentation";
import type { MsaEmpMisclassificationReport as ProbabilityReport } from "@/types/msaEmp";

export function MsaEmpMisclassificationReport({ report, format }: {
  report: ProbabilityReport;
  format: (value: number | null) => string;
}) {
  const { t } = useTranslation();
  const label = (key: string) => t(`msa.misclassification.${key}`);
  return <AnalysisFrame title={label("title")} defaultExpanded={false}>
    <AnalysisStack>
      {report.unavailableReason ? <AnalysisText role="status">{label(`reasons.${report.unavailableReason}`)}</AnalysisText> : <>
        <AnalysisTable title={label("basis")} columns={[
          { key: "metric", label: t("msa.metric"), rowHeader: true },
          { key: "value", label: t("msa.value"), numeric: true },
        ]} rows={(["mean", "partVariance", "measurementVariance", "lower", "upper", "toleranceWidth"] as const).map((key) => ({
          key, cells: [label(key), format(report[key])],
        }))} />
        <AnalysisTable title={label("title")} columns={[
          { key: "probability", label: t("msa.metric"), rowHeader: true },
          { key: "value", label: label("probability"), numeric: true },
          { key: "reason", label: t("msa.reason") },
        ]} rows={report.probabilities.map((p) => ({
          key: p.code, cells: [label(p.code), format(p.value),
            p.unavailableReason ? label(`reasons.${p.unavailableReason}`) : ""],
        }))} />
      </>}
      <AnalysisMethods>
        <AnalysisText>{label("assumptions")}</AnalysisText>
        <AnalysisText>{label("numerics")}</AnalysisText>
      </AnalysisMethods>
    </AnalysisStack>
  </AnalysisFrame>;
}
