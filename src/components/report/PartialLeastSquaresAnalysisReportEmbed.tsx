import { PartialLeastSquaresAnalysisResults } from "@/components/analysis/renderers/PartialLeastSquaresAnalysisResults";
import type { UseAnalysisExecutionRuntime } from "@/components/analysis/useAnalysisExecution";
import type { ReportResolvedSource } from "./ReportEmbed";

export function PartialLeastSquaresAnalysisReportEmbed({ source, runtime }: {
  source: Extract<ReportResolvedSource, { kind: "partialLeastSquares" }>; runtime?: UseAnalysisExecutionRuntime;
}) {
  return <section className="sp-report-embed-card" data-kind="partialLeastSquares">
    <PartialLeastSquaresAnalysisResults item={source.item} dataset={source.dataset} runtime={runtime} embedded />
  </section>;
}
