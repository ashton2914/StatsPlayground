import { PrincipalComponentsAnalysisResults } from "@/components/analysis/renderers/PrincipalComponentsAnalysisResults";
import type { UseAnalysisExecutionRuntime } from "@/components/analysis/useAnalysisExecution";
import type { ReportResolvedSource } from "./ReportEmbed";

export function PrincipalComponentsAnalysisReportEmbed({ source, runtime }: {
  source: Extract<ReportResolvedSource, { kind: "principalComponents" }>; runtime?: UseAnalysisExecutionRuntime;
}) {
  return <section className="sp-report-embed-card" data-kind="principalComponents">
    <PrincipalComponentsAnalysisResults item={source.item} dataset={source.dataset} runtime={runtime} embedded />
  </section>;
}
