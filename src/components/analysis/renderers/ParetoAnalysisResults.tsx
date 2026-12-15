import { useState } from "react";
import { useTranslation } from "react-i18next";

import { describeAnalysisDocument } from "@/components/analysis/analysisEditorRegistry";
import type { AnalysisKindViewProps } from "@/components/analysis/analysisViewRegistry";
import { AnalysisButton, AnalysisFrame, AnalysisGraph, AnalysisMethods, AnalysisShell, AnalysisStack, AnalysisTable, AnalysisText } from "@/components/analysis/presentation";
import { useAnalysisExecution } from "@/components/analysis/useAnalysisExecution";
import { MsaChart } from "./MsaChart";
import { paretoOption } from "./paretoOptions";

const PAGE_SIZE = 50;

export function ParetoAnalysisResults({ item, dataset, runtime, canEditInputs, onEditInputs, embedded = false }: AnalysisKindViewProps<"pareto"> & { embedded?: boolean }) {
  const { t, i18n } = useTranslation();
  const state = useAnalysisExecution(item, dataset ?? null, runtime);
  const [page, setPage] = useState(0);
  const f = (value: number) => new Intl.NumberFormat(i18n.language, { maximumFractionDigits: 2 }).format(value);
  const result = state.status === "success" && state.analysisKind === "pareto" ? state.result : null;
  const currentPage = result ? Math.min(page, Math.max(0, Math.ceil(result.categories.length / PAGE_SIZE) - 1)) : 0;
  const content = !dataset ? <AnalysisText role="alert">{t("workspace.analysisSourceMissing")}</AnalysisText>
      : state.status === "error" ? <AnalysisText role="alert">{state.error}</AnalysisText>
      : !result ? <AnalysisText role="status">{t("pareto.running")}</AnalysisText>
      : <AnalysisStack data-pareto-report>
        <AnalysisFrame title={t("pareto.summary")}>
          <AnalysisText>{t("pareto.overview", { rows: f(result.observations), count: f(result.totalCount), categories: f(result.categories.length) })}</AnalysisText>
          <AnalysisText>{t("pareto.leadingSummary", { categories: f(result.leadingCategoryCount), percent: f(result.leadingPercent) })}</AnalysisText>
        </AnalysisFrame>
        <AnalysisGraph title={t("pareto.chart")} graphRole="pareto" strategy={{ mode: "custom", render: () =>
          <MsaChart title={t("pareto.chart")} option={paretoOption(result, {
            count: t("pareto.count"), cumulative: t("pareto.cumulativePercent"), reference: t("pareto.reference"),
          }, i18n.language)} /> }} />
        <AnalysisFrame title={t("pareto.rankedCategories")}>
          <AnalysisTable title={t("pareto.rankedCategories")} ariaLabel={t("pareto.rankedCategories")} framed={false} width="wide" columns={[
            { key: "category", label: t("pareto.category"), rowHeader: true },
            { key: "count", label: t("pareto.count"), numeric: true },
            { key: "percent", label: t("pareto.percent"), numeric: true },
            { key: "cumulativeCount", label: t("pareto.cumulativeCount"), numeric: true },
            { key: "cumulativePercent", label: t("pareto.cumulativePercent"), numeric: true },
            { key: "leading", label: t("pareto.leading") },
          ]} rows={result.categories.slice(currentPage * PAGE_SIZE, (currentPage + 1) * PAGE_SIZE).map((c) => ({
            key: c.category, cells: [c.category, f(c.count), `${f(c.percent)}%`, f(c.cumulativeCount),
              `${f(c.cumulativePercent)}%`, c.leadingContributor ? t("msa.yes") : "—"],
          }))} />
          {result.categories.length > PAGE_SIZE && <>
            <AnalysisText>{t("pareto.page", { page: currentPage + 1, pages: Math.ceil(result.categories.length / PAGE_SIZE) })}</AnalysisText>
            <AnalysisButton disabled={currentPage === 0} onClick={() => setPage(currentPage - 1)}>{t("pareto.previous")}</AnalysisButton>
            <AnalysisButton disabled={(currentPage + 1) * PAGE_SIZE >= result.categories.length} onClick={() => setPage(currentPage + 1)}>{t("pareto.next")}</AnalysisButton>
          </>}
        </AnalysisFrame>
        <AnalysisMethods>
          <AnalysisText>{t("pareto.guideHint")}</AnalysisText>
        </AnalysisMethods>
      </AnalysisStack>;
  if (embedded) return <AnalysisFrame title={item.name}>
    <AnalysisText>{dataset?.name ?? t("workspace.analysisSourceMissing")}</AnalysisText>
    {content}
  </AnalysisFrame>;
  return <AnalysisShell title={item.name} sourceName={dataset?.name ?? t("workspace.analysisSourceMissing")}
    summary={describeAnalysisDocument(item, dataset ?? null, t)} canEditInputs={!!canEditInputs && dataset != null} onEditInputs={onEditInputs}>
    {content}
  </AnalysisShell>;
}
