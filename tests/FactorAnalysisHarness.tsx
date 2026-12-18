import { useEffect, useMemo, useState } from "react";
import { createFactorAnalysisDocument } from "@/components/analysis/adapters/factorAnalysisAdapter";
import { AnalysisView } from "@/components/analysis/AnalysisView";
import { FactorAnalysisResults } from "@/components/analysis/renderers/FactorAnalysisResults";
import type { UseAnalysisExecutionRuntime } from "@/components/analysis/useAnalysisExecution";
import { FactorAnalysisDialog } from "@/components/multivariate/FactorAnalysisDialog";
import i18n from "@/i18n";
import { dataService } from "@/services/dataService";
import type { DatasetMeta } from "@/types/data";
import { createFactorAnalysisDefinition } from "@/types/factorAnalysis";
import "@/index.css";
import "@/App.css";

const variables = ["Length","Width","Height"].map(name => ({ name, columnId: name, type: "continuous" as const }));
const dataset: DatasetMeta = { id: "data", name: "Dimensions", sourceType: "manual", sourcePath: null,
  rowCount: 4, colCount: 3, generation: 4, createdAt: "now", updatedAt: "now" };

export function FactorAnalysisHarness({ dialog = false, single = false }: { dialog?: boolean; single?: boolean }) {
  const [ready,setReady] = useState(false), [saved,setSaved] = useState("");
  const item = useMemo(() => createFactorAnalysisDocument("fa","FA", {
    sourceDatasetId: dataset.id, definition: createFactorAnalysisDefinition(variables),
  }), []);
  const runtime = useMemo<UseAnalysisExecutionRuntime>(() => ({
    getDatasetGeneration: async () => 4,
    runFactorAnalysis: async ({ definition: _, ...identity }) => {
      const loadings = [[1],[0.7],[0.7]], matrix = [[1,0.7,0.7],[0.7,1,0.49],[0.7,0.49,1]];
      return { ...identity, result: { totalRows: 4, rowIds: ["10","13","16","19"], iterations: 7,
        converged: false, boundary: true, fit: null, df: 0, eigenvalues: [2.3,0.51,0.19],
        loadings, unrotated: loadings, communalities: [1,0.49,0.49], uniqueness: [0,0.51,0.51],
        ss: [1.98], common: [100], total: [66], scoreCoefficients: loadings, scores: [[1],[0],[0],[-1]],
        reproduced: matrix, residual: matrix.map(row => row.map(() => 0)), rmsResidual: 0 } };
    },
  }), []);
  useEffect(() => {
    const old = dataService.getColumnDescriptors, props = dataService.getColumnDisplayProps;
    dataService.getColumnDescriptors = async () => variables.map(({name,columnId}) => ({name,columnId,sqlType:"DOUBLE"}));
    dataService.getColumnDisplayProps = async () => [];
    void i18n.changeLanguage("en").then(() => setReady(true));
    return () => { dataService.getColumnDescriptors = old; dataService.getColumnDisplayProps = props; };
  }, []);
  if (!ready) return null;
  if (dialog) return <div><FactorAnalysisDialog dataset={dataset} defaultName="FA" onCancel={() => {}}
    onSubmit={async (_,value) => setSaved(JSON.stringify(value.definition))} /><output>{saved}</output></div>;
  return single ? <FactorAnalysisResults item={item} dataset={dataset} runtime={runtime} embedded />
    : <AnalysisView item={item} dataset={dataset} runtime={runtime} />;
}
