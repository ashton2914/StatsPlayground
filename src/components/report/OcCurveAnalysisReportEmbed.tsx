import { OcCurveAnalysisResults } from "@/components/analysis/renderers/OcCurveAnalysisResults";
import type { UseAnalysisExecutionRuntime } from "@/components/analysis/useAnalysisExecution";
import type { ReportResolvedSource } from "./ReportEmbed";

export function OcCurveAnalysisReportEmbed({ source, runtime }: {
  source: Extract<ReportResolvedSource, { kind: "ocCurve" }>; runtime?: UseAnalysisExecutionRuntime;
}) {
  return <section className="sp-report-embed-card" data-kind="ocCurve">
    <OcCurveAnalysisResults item={source.item} dataset={source.dataset} runtime={runtime} embedded />
  </section>;
}
