import { useEffect, useMemo, useState } from "react";

import { createApplicationRuntime } from "@/applicationCommands/applicationRuntime";
import { AnalysisView } from "@/components/analysis/AnalysisView";
import type { UseAnalysisExecutionRuntime } from "@/components/analysis/useAnalysisExecution";
import { OcCurveDialog } from "@/components/ocCurve/OcCurveDialog";
import { ReportEmbed } from "@/components/report/ReportEmbed";
import i18n from "@/i18n";
import { useAnalysisStore } from "@/stores/useAnalysisStore";
import { useDataStore } from "@/stores/useDataStore";
import { ocDataset as dataset, ocScenarioDocument, ocScenarioResponse, type OcScenario } from "./ocCurveFixtures";
import "@/index.css";
import "@/App.css";

export function OcCurveHarness({ mode = "view", locale = "en", dark = false, fail = false, pending = false, scenario = "default" }: {
  mode?: "view" | "dialog" | "report"; locale?: string; dark?: boolean; fail?: boolean; pending?: boolean;
  scenario?: OcScenario;
}) {
  const item = useMemo(() => ocScenarioDocument(scenario), [scenario]);
  const [ready, setReady] = useState(false), [open, setOpen] = useState(true);
  const [submitted, setSubmitted] = useState("");
  const runtime = useMemo<UseAnalysisExecutionRuntime>(() => ({
    getDatasetGeneration: async () => 4,
    runOcCurve: async (request) => {
      if (pending) return new Promise(() => {});
      if (fail) throw new Error("Sampling calculation failed");
      return ocScenarioResponse(request, scenario);
    },
  }), [pending, fail, scenario]);
  const commands = useMemo(() => createApplicationRuntime({ analysis: {
    listDatasets: () => [dataset], listAnalyses: () => useAnalysisStore.getState().items,
    createAnalysisId: () => "created-oc", createNowIso: () => "now",
    getColumns: async () => { throw new Error("OC must not request columns"); },
    getColumnDisplayProps: async () => { throw new Error("OC must not request column metadata"); },
    addAnalysis: (document) => useAnalysisStore.getState().addAnalysis(document),
    activateAnalysis: () => {}, markDirty: () => {}, recordAction: () => {},
  } }), []);
  useEffect(() => {
    document.documentElement.dataset.theme = dark ? "dark" : "light";
    useAnalysisStore.getState().loadAnalyses([item]);
    useDataStore.setState({ datasets: [dataset] });
    void i18n.changeLanguage(locale).then(() => setReady(true));
    return () => { void commands.shutdown(); };
  }, [locale, dark, commands, item]);
  if (!ready) return null;
  if (mode === "dialog") return <div>
    <button autoFocus onClick={() => setOpen(true)}>Open OC</button>
    {open && <OcCurveDialog dataset={dataset} defaultName="Sampling plans" onCancel={() => setOpen(false)}
      onSubmit={async (name, value) => {
        if (pending) await new Promise(() => {});
        if (fail) throw new Error("Cannot save this project");
        const outcome = await commands.execute({ type: "analysis.create", input: {
          analysisKind: "ocCurve", sourceDatasetId: dataset.id, draft: { name, definition: value.definition },
        } }, { kind: "ui" });
        setSubmitted(JSON.stringify(outcome.data.item.definition)); setOpen(false);
      }} />}
    <output aria-label="Submitted definition">{submitted}</output>
  </div>;
  if (mode === "report") return <ReportEmbed dependency={{ kind: "ocCurve", documentId: item.id }} runtime={{ ocCurve: runtime }} />;
  return <AnalysisView item={item} dataset={dataset} runtime={runtime} />;
}
