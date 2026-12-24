import { ParetoAnalysisResults } from "@/components/analysis/renderers/ParetoAnalysisResults";
import type { UseAnalysisExecutionRuntime } from "@/components/analysis/useAnalysisExecution";
import type { ReportResolvedSource } from "./ReportEmbed";

export function ParetoAnalysisReportEmbed({ source, runtime }: {
  source: Extract<ReportResolvedSource, { kind: "pareto" }>;
  runtime?: UseAnalysisExecutionRuntime;
}) {
  return <section className="sp-report-embed-card" data-kind="pareto">
    <ParetoAnalysisResults item={source.item} dataset={source.dataset} runtime={runtime} embedded />
  </section>;
}
