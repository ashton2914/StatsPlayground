import { DiscriminantAnalysisResults } from "@/components/analysis/renderers/DiscriminantAnalysisResults";
import type { UseAnalysisExecutionRuntime } from "@/components/analysis/useAnalysisExecution";
import type { ReportResolvedSource } from "./ReportEmbed";

export function DiscriminantAnalysisReportEmbed({ source, runtime }: {
  source: Extract<ReportResolvedSource, { kind: "discriminant" }>; runtime?: UseAnalysisExecutionRuntime;
}) {
  return <section className="sp-report-embed-card" data-kind="discriminant">
    <DiscriminantAnalysisResults item={source.item} dataset={source.dataset} runtime={runtime} embedded />
  </section>;
}
