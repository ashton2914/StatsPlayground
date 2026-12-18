import { useEffect, useMemo, useState } from "react";
import { createPrincipalComponentsDocument } from "@/components/analysis/adapters/principalComponentsAnalysisAdapter";
import { AnalysisView } from "@/components/analysis/AnalysisView";
import { PrincipalComponentsAnalysisResults } from "@/components/analysis/renderers/PrincipalComponentsAnalysisResults";
import type { UseAnalysisExecutionRuntime } from "@/components/analysis/useAnalysisExecution";
import { PrincipalComponentsDialog } from "@/components/multivariate/PrincipalComponentsDialog";
import i18n from "@/i18n";
import { dataService } from "@/services/dataService";
import type { DatasetMeta } from "@/types/data";
import { createPrincipalComponentsDefinition } from "@/types/principalComponents";
import "@/index.css";
import "@/App.css";

const variables = ["Length","Width"].map(name => ({ name, columnId: name, type: "continuous" as const }));
const dataset: DatasetMeta = { id: "data", name: "Dimensions", sourceType: "manual", sourcePath: null,
  rowCount: 4, colCount: 2, generation: 4, createdAt: "now", updatedAt: "now" };

export function PrincipalComponentsHarness({ dialog = false, single = false }: { dialog?: boolean; single?: boolean }) {
  const [ready,setReady] = useState(false), [saved,setSaved] = useState("");
  const item = useMemo(() => createPrincipalComponentsDocument("pca","PCA", {
    sourceDatasetId: dataset.id, definition: { ...createPrincipalComponentsDefinition(variables),
      retention: { type: "count", count: single ? 1 : 2 } },
  }), [single]);
  const runtime = useMemo<UseAnalysisExecutionRuntime>(() => ({
    getDatasetGeneration: async () => 4,
    runPrincipalComponents: async ({ definition: _, ...identity }) => {
      const vectors = [[1,0],[0,1]].map(row => row.slice(0,single ? 1 : 2));
      const scores = [[1,1],[-1,1],[1,-1],[-1,-1]].map(row => row.slice(0,single ? 1 : 2));
      return { ...identity, result: { totalRows: 4, rowIds: ["10","13","16","19"], means: [0,0], scales: [1,1],
        missingCounts: [0,0], nonFiniteCounts: [0,0], rank: 2, retained: single ? 1 : 2, eigenvalues: [1,1],
        explained: [50,50], cumulative: [50,100], coefficients: vectors, loadings: vectors, scores,
        biplotRows: scores, biplotVariables: vectors } };
    },
  }), [single]);
  useEffect(() => {
    const old = dataService.getColumnDescriptors, props = dataService.getColumnDisplayProps;
    dataService.getColumnDescriptors = async () => variables.map(({name,columnId}) => ({name,columnId,sqlType:"DOUBLE"}));
    dataService.getColumnDisplayProps = async () => [];
    void i18n.changeLanguage("en").then(() => setReady(true));
    return () => { dataService.getColumnDescriptors = old; dataService.getColumnDisplayProps = props; };
  }, []);
  if (!ready) return null;
  if (dialog) return <div><PrincipalComponentsDialog dataset={dataset} defaultName="PCA" onCancel={() => {}}
    onSubmit={async (_,value) => setSaved(JSON.stringify(value.definition))} /><output>{saved}</output></div>;
  return single ? <PrincipalComponentsAnalysisResults item={item} dataset={dataset} runtime={runtime} embedded />
    : <AnalysisView item={item} dataset={dataset} runtime={runtime} />;
}
