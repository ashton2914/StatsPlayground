import { FactorAnalysisResults } from "@/components/analysis/renderers/FactorAnalysisResults";
import type { UseAnalysisExecutionRuntime } from "@/components/analysis/useAnalysisExecution";
import type { ReportResolvedSource } from "./ReportEmbed";

export function FactorAnalysisReportEmbed({ source, runtime }: {
  source: Extract<ReportResolvedSource, { kind: "factorAnalysis" }>; runtime?: UseAnalysisExecutionRuntime;
}) {
  return <section className="sp-report-embed-card" data-kind="factorAnalysis">
    <FactorAnalysisResults item={source.item} dataset={source.dataset} runtime={runtime} embedded />
  </section>;
}
