import { useTranslation } from "react-i18next";

import { AnalysisFrame, AnalysisGraph, AnalysisStack, AnalysisTable, AnalysisText } from "@/components/analysis/presentation";
import { Checkbox, Select } from "@/components/ui";
import type { MsaEmpComparison, MsaEmpComparisonDisplay } from "@/types/msaEmp";
import { MsaChart } from "./MsaChart";
import { comparisonOption } from "./msaChartOptions";

export function MsaEmpComparisons({ reports, display, disabled, onDisplayChange, format }: {
  reports: { bias: MsaEmpComparison; testRetest: MsaEmpComparison };
  display?: MsaEmpComparisonDisplay;
  disabled?: boolean;
  onDisplayChange?: (patch: Partial<MsaEmpComparisonDisplay>) => void;
  format: (value: number | null) => string;
}) {
  const { t } = useTranslation();
  const label = (key: string) => t(`msa.empComparisons.${key}`);
  return <>{(["bias", "testRetest"] as const).map((key) => {
    const report = reports[key];
    const title = label(key);
    return <AnalysisFrame key={key} title={title} defaultExpanded={false}>
      <AnalysisStack>
        <AnalysisText>{label("alpha")}: {format(report.alpha)}</AnalysisText>
        {report.unavailableReason ? <AnalysisText role="status">{label(`reasons.${report.unavailableReason}`)}</AnalysisText> : <>
          <AnalysisText>{label(`bases.${report.method}`)}</AnalysisText>
          {report.denominatorDf != null && <AnalysisText>{label("denominatorDf")}: {format(report.denominatorDf)}</AnalysisText>}
          <AnalysisText>{report.criticalMethod === "jointHalton"
            ? t("msa.empComparisons.calibration", { count: report.calibrationSamples })
            : label(`critical.${report.criticalMethod}`)}</AnalysisText>
          {report.criticalMethod === "jointHalton" && <AnalysisText>{label("approximation")}</AnalysisText>}
          {(key === "bias" || reports.bias.unavailableReason) && <div className="analysis-msa-controls">
            {(["centerLine", "limits", "shading"] as const).map((option) => <Checkbox key={option}
              disabled={disabled || !onDisplayChange} checked={display?.[option] ?? option !== "shading"}
              onChange={(event) => onDisplayChange?.({ [option]: event.target.checked })}>
              {label(option)}
            </Checkbox>)}
            <Select label={label("style")} value={display?.style ?? "points"} disabled={disabled || !onDisplayChange}
              onChange={(event) => onDisplayChange?.({ style: event.target.value as MsaEmpComparisonDisplay["style"] })}>
              {(["points", "needles", "connected"] as const).map((style) => <option key={style} value={style}>{label(style)}</option>)}
            </Select>
          </div>}
          <AnalysisGraph title={label("plot")} graphRole={`msa-anom-${key}`}
            strategy={{ mode:"custom",render:() => <MsaChart title={title} option={comparisonOption(report, display, label)} /> }} />
          <AnalysisTable title={label("decisions")} width="wide" columns={[
            { key: "level", label: t("msa.roles.operator"), rowHeader: true },
            ...["value", "lower", "upper"].map((column) => ({ key: column, label: label(column), numeric: true })),
            { key: "decision", label: label("decision") },
          ]} rows={report.groups.map((group) => ({
            key: group.level, cells: [group.level, format(group.value), format(group.lower), format(group.upper), label(group.decision)],
          }))} />
        </>}
      </AnalysisStack>
    </AnalysisFrame>;
  })}</>;
}
