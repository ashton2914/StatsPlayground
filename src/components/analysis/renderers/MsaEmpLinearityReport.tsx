import { useTranslation } from "react-i18next";

import { AnalysisFrame, AnalysisGraph, AnalysisStack, AnalysisTable, AnalysisText } from "@/components/analysis/presentation";
import { Checkbox } from "@/components/ui";
import type { MsaLinearityDisplay, MsaLinearityReport } from "@/types/msaEmp";
import { MsaChart } from "./MsaChart";
import { linearityOption } from "./msaChartOptions";

export function MsaEmpLinearityReport({ report, display, disabled, onDisplayChange, format }: {
  report: MsaLinearityReport;
  display?: MsaLinearityDisplay;
  disabled?: boolean;
  onDisplayChange?: (patch: Partial<MsaLinearityDisplay>) => void;
  format: (value: number | null) => string;
}) {
  const { t } = useTranslation();
  const label = (key: string) => t(`msa.empLinearity.${key}`);
  const graphLabel = (key: string) => ["averageBias", "overallMeanBias"].includes(key)
    ? label(key) : t(`msa.charts.${key}`);
  const biases = [...(report.overallBias ? [report.overallBias] : []), ...report.averageBias];
  return <AnalysisFrame title={label("title")} defaultExpanded={false}>
    <AnalysisStack>
      <AnalysisText>{t("msa.empLinearity.completePairs", { count: report.observations })}</AnalysisText>
      <AnalysisText>{t("msa.empLinearity.excludedPairs", { count: report.exclusions.length })}</AnalysisText>
      <AnalysisText>{label("scope")}</AnalysisText>
      {report.unavailableReason ? <AnalysisText role="status">{label(`reasons.${report.unavailableReason}`)}</AnalysisText> : <>
        <AnalysisText>{t("msa.settings.confidenceLevel")}: {format(report.confidenceLevel)}</AnalysisText>
        {report.warnings.map((warning) => <AnalysisText key={warning} role="status">{t(`msa.warnings.${warning}`)}</AnalysisText>)}
        <div className="analysis-msa-controls">
          {(["rawObservations", "fit", "confidenceCurves", "overallMeanBias", "averageBias"] as const).map((option) => <Checkbox key={option}
            disabled={disabled || !onDisplayChange} checked={display?.[option] ?? option !== "overallMeanBias"}
            onChange={(event) => onDisplayChange?.({ [option]: event.target.checked })}>
            {label(option)}
          </Checkbox>)}
        </div>
        <AnalysisGraph title={label("plot")} graphRole="msa-emp-linearity"
          strategy={{ mode:"custom", render:() => <MsaChart title={label("plot")} option={linearityOption(report, display, graphLabel)} /> }} />
        <AnalysisTable title={label("coefficients")} columns={[
          {key:"statistic",label:t("msa.metric"),rowHeader:true},{key:"value",label:t("msa.value"),numeric:true},
        ]} rows={report.statistics.filter((metric) => !metric.code.includes(":")).map((metric)=>({
          key:metric.code,cells:[["slopeTRatio","interceptTRatio"].includes(metric.code) ? label(metric.code) : t(`msa.metrics.${metric.code}`),format(metric.value)],
        }))} />
        <AnalysisTable title={label("anova")} width="wide" columns={[
          {key:"source",label:t("msa.columns.source"),rowHeader:true},
          ...["degreesOfFreedom","sumSquares","meanSquare","fRatio","pValue"].map((key)=>({key,label:label(key),numeric:true})),
        ]} rows={report.anova.map((row)=>({key:row.source,cells:[
          label(row.source),format(row.degreesOfFreedom),format(row.sumSquares),format(row.meanSquare),format(row.fRatio),format(row.pValue),
        ]}))} />
        <AnalysisTable title={label("biasTests")} width="wide" columns={[
          {key:"reference",label:t("msa.roles.reference"),rowHeader:true},
          ...["observations","bias","standardError","degreesOfFreedom","tRatio","lower","upper","pValue"].map((key)=>({key,label:label(key),numeric:true})),
        ]} rows={biases.map((row,index)=>({key:String(index),cells:[
          row.reference == null ? label("overall") : format(row.reference),format(row.observations),format(row.bias),
          format(row.standardError),format(row.degreesOfFreedom),format(row.tRatio),format(row.lower),format(row.upper),format(row.pValue),
        ]}))} />
        <AnalysisText>{label("testScope")}</AnalysisText>
      </>}
      {report.exclusions.length > 0 && <AnalysisFrame title={label("exclusions")} defaultExpanded={false}>
        <AnalysisTable title={label("exclusions")} columns={[
          {key:"row",label:t("msa.row"),rowHeader:true},{key:"reason",label:t("msa.reason")},
        ]} rows={report.exclusions.map((row)=>({key:row.rowId,cells:[row.rowId,t(`msa.exclusionReasons.${row.reason}`)]}))} />
      </AnalysisFrame>}
    </AnalysisStack>
  </AnalysisFrame>;
}
