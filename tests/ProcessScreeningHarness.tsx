import { useEffect, useMemo, useState } from "react";

import { AnalysisView } from "@/components/analysis/AnalysisView";
import type { UseAnalysisExecutionRuntime } from "@/components/analysis/useAnalysisExecution";
import { ProcessScreeningDialog } from "@/components/processScreening/ProcessScreeningDialog";
import i18n from "@/i18n";
import { dataService } from "@/services/dataService";
import { screeningDataset as dataset, screeningDocument as item, screeningResponse } from "./processScreeningFixtures";
import "@/index.css";
import "@/App.css";

export function ProcessScreeningHarness({ mode = "view", locale = "en", dark = false, fail = false, pending = false, unavailable = false }: {
  mode?: "view" | "dialog"; locale?: string; dark?: boolean; fail?: boolean; pending?: boolean; unavailable?: boolean;
}) {
  const [ready, setReady] = useState(false);
  const [open, setOpen] = useState(true);
  const [submitted, setSubmitted] = useState("");
  const runtime = useMemo<UseAnalysisExecutionRuntime>(() => ({
    getDatasetGeneration: async () => 4,
    runProcessScreening: async (request) => {
      if (pending) return new Promise(() => {});
      if (fail) throw new Error("Resolve missing observation-order values");
      const result = screeningResponse(request);
      return !unavailable ? result : { ...result, characteristics: result.characteristics.slice(1) };
    },
  }), [pending, fail, unavailable]);
  useEffect(() => {
    const oldColumns = dataService.getColumns, oldProps = dataService.getColumnDisplayProps;
    dataService.getColumns = async () => [["Length", "DOUBLE"], ["Width", "DOUBLE"], ["Order", "INTEGER"], ["Label", "VARCHAR"]];
    dataService.getColumnDisplayProps = async () => [];
    document.documentElement.dataset.theme = dark ? "dark" : "light";
    void i18n.changeLanguage(locale).then(() => setReady(true));
    return () => { dataService.getColumns = oldColumns; dataService.getColumnDisplayProps = oldProps; };
  }, [locale, dark]);
  if (!ready) return null;
  if (mode === "dialog") return <div>
    <button onClick={() => setOpen(true)}>Open screening</button>
    {open && <ProcessScreeningDialog dataset={dataset} defaultName="Synthetic priorities" onCancel={() => setOpen(false)}
      onSubmit={async (_name, value) => {
        if (pending) await new Promise(() => {});
        if (fail) throw new Error("Cannot save this project");
        setSubmitted(JSON.stringify(value.definition)); setOpen(false);
      }} />}
    <output aria-label="Submitted definition">{submitted}</output>
  </div>;
  return <AnalysisView item={item} dataset={dataset} runtime={runtime} />;
}
