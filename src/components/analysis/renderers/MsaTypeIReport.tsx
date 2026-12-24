import { useTranslation } from "react-i18next";

import { AnalysisFrame, AnalysisGraph, AnalysisStack, AnalysisTable, AnalysisText } from "@/components/analysis/presentation";
import type { MsaResponse } from "@/types/msa";
import { MsaChart } from "./MsaChart";
import { histogramOption, typeISequenceOption, typeIQqOption } from "./msaChartOptions";

export function MsaTypeIReport({ result }: { result: MsaResponse }) {
  const { t, i18n } = useTranslation();
  const report = result.typeI;
  if (!report) return <AnalysisText role="status">{t("msa.typeI.reportUnavailable")}</AnalysisText>;
  const f = (value: number | null, digits = 6) => value == null ? "—"
    : new Intl.NumberFormat(i18n.language, { maximumSignificantDigits: digits }).format(value);
  const capability = (value: number | null) => {
    if (value == null) return f(value);
    const rounded = Number(value.toPrecision(6));
    const crossesThreshold = [report.criteria.conditionalMinimum, report.criteria.passMinimum]
      .some((threshold) => (value >= threshold) !== (rounded >= threshold));
    return f(value, crossesThreshold ? 17 : 6);
  };
  const label = (key: string) => t(`msa.typeI.${key}`);
  const columns = [{ key:"metric", label:t("msa.metric"), rowHeader:true }, { key:"value", label:t("msa.value"), numeric:true }];
  const graph = (role: string, title: string, option: ReturnType<typeof typeISequenceOption>) =>
    <AnalysisGraph key={role} title={title} graphRole={`msa-typeI-${role}`} strategy={{mode:"custom",
      render:() => <MsaChart title={title} option={option} />}} />;
  return <>
    <AnalysisFrame title={label("assessment")} aria-label={label("assessment")}>
      <AnalysisText><strong>{label(report.status)}</strong></AnalysisText>
      <AnalysisText>{t("msa.typeI.selectedCriteria", {
        conditional:f(report.criteria.conditionalMinimum,17), pass:f(report.criteria.passMinimum,17),
      })}</AnalysisText>
      <AnalysisTable title={label("assessment")} framed={false} columns={columns} rows={[
        {key:"cg",cells:["Cg",capability(report.cg)]}, {key:"cgk",cells:["Cgk",capability(report.cgk)]},
      ]} />
      {report.reason && <AnalysisText role="status">{t(`msa.typeI.reasons.${report.reason}`)}</AnalysisText>}
      <AnalysisText>{label("capabilityScope")}</AnalysisText>
      <AnalysisText>{label("capabilityDifference")}</AnalysisText>
    </AnalysisFrame>
    <AnalysisTable title={label("findings")} columns={columns} rows={[
      {key:"reference",cells:[label("reference"),f(report.reference)]},
      {key:"mean",cells:[label("mean"),f(report.mean)]},
      {key:"bias",cells:[label("bias"),f(report.bias)]},
      {key:"endpoint",cells:[label("endpointChange"),f(report.endpointChange)]},
      {key:"trend",cells:[label("trendSlope"),f(report.trendSlope)]},
      {key:"trendCI",cells:[t("msa.typeI.trendCI",{confidence:f(report.confidenceLevel*100)}),
        report.trendLower == null || report.trendUpper == null ? "—" : `[${f(report.trendLower)}, ${f(report.trendUpper)}]`]},
      {key:"hysteresis",cells:[label("hysteresis"),label("hysteresisUnavailable")]},
    ]} />
    <AnalysisText>{label("sequenceScope")}</AnalysisText>
    {report.trendReason && <AnalysisText role="status">{t(`msa.typeI.reasons.${report.trendReason}`)}</AnalysisText>}
    {graph("sequence",label("sequence"),typeISequenceOption(result,label))}
    {result.charts?.histogram && graph("distribution",t("msa.charts.distribution"),
      histogramOption(result,(key)=>t(`msa.charts.${key}`)))}
    <AnalysisFrame title={label("diagnostics")} defaultExpanded={false}>
      <AnalysisStack>
        <AnalysisText>{label("distributionScope")}</AnalysisText>
        {report.distributionReason && <AnalysisText role="status">{t(`msa.typeI.reasons.${report.distributionReason}`)}</AnalysisText>}
        {graph("qq",label("qq"),typeIQqOption(report,label))}
        <AnalysisTable title={label("diagnostics")} framed={false} columns={columns} rows={[
          {key:"skew",cells:[label("skewness"),f(report.skewness)]},
          {key:"kurtosis",cells:[label("excessKurtosis"),f(report.excessKurtosis)]},
        ]} />
      </AnalysisStack>
    </AnalysisFrame>
    <AnalysisFrame title={label("nextSteps")}>
      {report.recommendations.map((code)=><AnalysisText key={code}>{t(`msa.typeI.actions.${code}`)}</AnalysisText>)}
      <AnalysisText>{label("actionScope")}</AnalysisText>
    </AnalysisFrame>
  </>;
}
