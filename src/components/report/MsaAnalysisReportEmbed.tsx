import { MsaAnalysisReport } from "@/components/analysis/renderers/MsaAnalysisReport";
import { useAnalysisExecution, type UseAnalysisExecutionRuntime } from "@/components/analysis/useAnalysisExecution";
import type { ReportResolvedSource } from "./ReportEmbed";

export function MsaAnalysisReportEmbed({ source,runtime }: {
  source: Extract<ReportResolvedSource,{kind:"msa"}>; runtime?: UseAnalysisExecutionRuntime;
}) {
  const state = useAnalysisExecution(source.item,source.dataset,runtime);
  return <section className="sp-report-embed-card" data-kind="msa">
    <div className="sp-report-embed-header"><span className="sp-report-embed-title">{source.name}</span></div>
    <MsaAnalysisReport state={state} datasetMissing={false} preferences={source.item.presentation.charts}
      shift={{settings:source.item.definition.settings.empReports?.shiftProfile,runtime,
        sourceVersion:JSON.stringify([source.dataset.id,source.dataset.generation,source.dataset.updatedAt])}} />
  </section>;
}
