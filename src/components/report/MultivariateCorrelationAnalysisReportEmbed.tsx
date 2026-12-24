import { MultivariateCorrelationAnalysisResults } from "@/components/analysis/renderers/MultivariateCorrelationAnalysisResults";
import type { UseAnalysisExecutionRuntime } from "@/components/analysis/useAnalysisExecution";
import type { ReportResolvedSource } from "./ReportEmbed";

export function MultivariateCorrelationAnalysisReportEmbed({ source, runtime }: {
  source: Extract<ReportResolvedSource, { kind: "multivariateCorrelation" }>; runtime?: UseAnalysisExecutionRuntime;
}) {
  return <section className="sp-report-embed-card" data-kind="multivariateCorrelation">
    <MultivariateCorrelationAnalysisResults item={source.item} dataset={source.dataset} runtime={runtime} embedded />
  </section>;
}
