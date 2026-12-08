import { useEffect, useMemo, useState } from "react";

import { AnalysisView } from "@/components/analysis/AnalysisView";
import { ParetoDialog } from "@/components/pareto/ParetoDialog";
import { ReportEmbed } from "@/components/report/ReportEmbed";
import type { UseAnalysisExecutionRuntime } from "@/components/analysis/useAnalysisExecution";
import i18n from "@/i18n";
import { dataService } from "@/services/dataService";
import { useAnalysisStore } from "@/stores/useAnalysisStore";
import { useDataStore } from "@/stores/useDataStore";
import { paretoDataset as dataset, paretoDocument as item, paretoResponse } from "./paretoFixtures";
import "@/index.css";
import "@/App.css";

export function ParetoHarness({ mode = "view", locale = "en", dark = false, fail = false, pending = false, many = false }: {
  mode?: "view" | "dialog" | "report"; locale?: string; dark?: boolean; fail?: boolean; pending?: boolean; many?: boolean;
}) {
  const [ready, setReady] = useState(false);
  const [open, setOpen] = useState(true);
  const [submitted, setSubmitted] = useState("");
  const runtime = useMemo<UseAnalysisExecutionRuntime>(() => ({
    getDatasetGeneration: async () => 4,
    runPareto: async (request) => {
      if (pending) return new Promise(() => {});
      if (fail) throw new Error("Resolve missing frequency values");
      const result = paretoResponse(request);
      return !many ? result : { ...result, observations: 100, totalCount: 100, leadingCategoryCount: 80, leadingPercent: 80,
        categories: Array.from({ length: 100 }, (_, i) => ({ category: `Category ${i + 1}`, count: 1, percent: 1,
          cumulativeCount: i + 1, cumulativePercent: i + 1, leadingContributor: i < 80 })) };
    },
  }), [pending, fail, many]);
  useEffect(() => {
    const oldColumns = dataService.getColumns, oldProps = dataService.getColumnDisplayProps;
    dataService.getColumns = async () => [["Defect", "VARCHAR"], ["Count", "BIGINT"], ["Other count", "DOUBLE"]];
    dataService.getColumnDisplayProps = async () => [];
    document.documentElement.dataset.theme = dark ? "dark" : "light";
    useAnalysisStore.getState().loadAnalyses([item]);
    useDataStore.setState({ datasets: [dataset] });
    void i18n.changeLanguage(locale).then(() => setReady(true));
    return () => { dataService.getColumns = oldColumns; dataService.getColumnDisplayProps = oldProps; };
  }, [locale, dark]);
  if (!ready) return null;
  if (mode === "dialog") return <div>
    <button onClick={() => setOpen(true)}>Open Pareto</button>
    {open && <ParetoDialog dataset={dataset} defaultName="Defect priorities" onCancel={() => { setOpen(false); setSubmitted("cancelled"); }}
      onSubmit={async (_name, value) => {
        if (pending) await new Promise(() => {});
        if (fail) throw new Error("Cannot save this project");
        setSubmitted(JSON.stringify(value.definition)); setOpen(false);
      }} />}
    <output aria-label="Submitted definition">{submitted}</output>
  </div>;
  if (mode === "report") return <ReportEmbed dependency={{ kind: "pareto", documentId: item.id }} runtime={{ pareto: runtime }} />;
  return <AnalysisView item={item} dataset={dataset} runtime={runtime} />;
}
