import { useEffect, useMemo, useState } from "react";

import { AnalysisView } from "@/components/analysis/AnalysisView";
import { createMultivariateCorrelationDocument } from "@/components/analysis/adapters/multivariateCorrelationAnalysisAdapter";
import type { UseAnalysisExecutionRuntime } from "@/components/analysis/useAnalysisExecution";
import { CorrelationDialog } from "@/components/multivariate/CorrelationDialog";
import i18n from "@/i18n";
import { dataService } from "@/services/dataService";
import type { DatasetMeta } from "@/types/data";
import { createMultivariateCorrelationDefinition, type MultivariateCorrelationResponse } from "@/types/multivariateCorrelation";
import "@/index.css";
import "@/App.css";

const fields = [
  { columnId: "a", name: "Length", type: "continuous" as const },
  { columnId: "b", name: "Width", type: "continuous" as const },
  { columnId: "c", name: "Height", type: "continuous" as const },
];
const dataset: DatasetMeta = { id: "data", name: "Synthetic correlation", sourceType: "manual", sourcePath: null,
  rowCount: 6, colCount: 4, generation: 4, createdAt: "now", updatedAt: "now" };
const item = createMultivariateCorrelationDocument("corr", "Correlation study", {
  sourceDatasetId: dataset.id, definition: createMultivariateCorrelationDefinition(fields),
}, "now");

const sample = { columnId: "id", name: "Sample", type: "continuous" as const };
export function MultivariateCorrelationHarness({ mode = "view", fail = false, dark = false, locale = "en", scenario = "default" }: {
  mode?: "view" | "dialog" | "replaced" | "saved"; fail?: boolean; dark?: boolean; locale?: string;
  scenario?: "default" | "engineering" | "rank";
}) {
  const engineering = scenario === "engineering", rank = scenario === "rank";
  const study = useMemo(() => {
    const doc = structuredClone(item);
    if (engineering) doc.definition.variables = fields.map((f,i) => ({ ...f, name: ["Torque_Nm","Clamping_Force_N","Sample"][i] }));
    if (rank) {
      doc.definition.method = "spearman";
      doc.definition.pAdjustment = "holm";
    }
    return doc;
  }, [engineering, rank]);
  const [ready, setReady] = useState(false), [open, setOpen] = useState(true), [submitted, setSubmitted] = useState("");
  const runtime = useMemo<UseAnalysisExecutionRuntime>(() => ({
    getDatasetGeneration: async () => 4,
    runMultivariateCorrelation: async ({ definition: _definition, ...identity }): Promise<MultivariateCorrelationResponse> => ({
      ...identity, result: {
        totalRows: engineering ? 20 : 6, completeRows: engineering ? 20 : rank ? 5 : 6, missingCounts: [0, 0, rank ? 1 : 0], nonFiniteCounts: [0, 0, 0],
        matrix: fields.map((_, i) => fields.map((_, j) => ({
          coefficient: engineering && i !== j ? 0.999531 : 1,
          count: engineering ? 20 : rank && (i === 2 || j === 2) ? 5 : 6, reason: null,
        }))),
        pairs: [[0, 1], [0, 2], [1, 2]].map(([left, right]) => ({
          left, right, coefficient: engineering ? 0.999531 : 1, count: engineering ? 20 : rank && right === 2 ? 5 : 6, reason: null, pValue: engineering ? 1.04452e-28 : 0, pReason: null,
          adjustedPValue: engineering ? 1.04452e-28 : 0, significant: true, confidenceInterval: rank ? null : engineering ? [0.998786,0.999819] : [1, 1], intervalReason: rank ? "rankIntervalDeferred" : null,
        })),
        testFamilySize: 3, displaySampled: false,
        displayRows: [1, 2, 3, 4, 5, 6].map((x) => ({ rowId: String(x * 3), values: [x, x * 2, x * 3] })),
        warnings: rank ? ["pairwiseNotPsd"] : ["unadjustedTests", "pairwiseNotPsd"],
      },
    }),
  }), [engineering, rank]);
  useEffect(() => {
    const old = dataService.getColumnDescriptors, oldProps = dataService.getColumnDisplayProps;
    dataService.getColumnDescriptors = async () => [
      { columnId: sample.columnId, name: sample.name, sqlType: "BIGINT" },
      ...(engineering ? [{ columnId: "weight", name: "SampleWeight", sqlType: "DOUBLE" }] : []),
      ...fields.map((f) => ({ columnId: f.columnId, name: f.name, sqlType: "DOUBLE" })),
      { columnId: "label", name: "Label", sqlType: "VARCHAR" },
    ];
    dataService.getColumnDisplayProps = async () => [];
    document.documentElement.dataset.theme = dark ? "dark" : "light";
    void i18n.changeLanguage(locale).then(() => setReady(true));
    return () => { dataService.getColumnDescriptors = old; dataService.getColumnDisplayProps = oldProps; };
  }, [dark, locale, engineering]);
  if (!ready) return null;
  return mode === "view" ? <AnalysisView item={study} dataset={dataset} runtime={runtime} />
    : <div><button onClick={() => setOpen(true)}>Open correlation</button>
      {open && <CorrelationDialog dataset={dataset} defaultName="Correlation study" onCancel={() => setOpen(false)}
        initialValue={mode === "saved" ? { sourceDatasetId: dataset.id, definition: createMultivariateCorrelationDefinition([sample,fields[0]]) }
          : mode === "replaced" ? { sourceDatasetId: dataset.id,
          definition: createMultivariateCorrelationDefinition([{ ...fields[0], columnId: "deleted" },fields[1]]) } : undefined}
        onSubmit={async (_name, value) => {
          if (fail) throw new Error("Cannot save this project");
          setSubmitted(JSON.stringify(value.definition)); setOpen(false);
        }} />}
      <output aria-label="Submitted definition">{submitted}</output>
    </div>;
}
