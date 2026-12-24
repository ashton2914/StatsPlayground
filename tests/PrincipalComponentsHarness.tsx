import { useEffect, useMemo, useState } from "react";
import { getInstanceByDom } from "echarts";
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

const studyFields = ["Length","Width","Temperature","Pressure","Mass","Humidity_at_the_chamber_outlet"].map(name => ({ name, columnId: name, type: "continuous" as const }));
export function PrincipalComponentsHarness({ dialog = false, single = false, target = false, edit = false, locale = "en" }: {
  dialog?: boolean; single?: boolean; target?: boolean; edit?: boolean; locale?: string;
}) {
  const [ready,setReady] = useState(false), [saved,setSaved] = useState("");
  const item = useMemo(() => createPrincipalComponentsDocument("pca","PCA", {
    sourceDatasetId: dataset.id, definition: target ? createPrincipalComponentsDefinition(studyFields) : { ...createPrincipalComponentsDefinition(variables),
      retention: { type: "count", count: single ? 1 : 2 } },
  }), [single,target]);
  const runtime = useMemo<UseAnalysisExecutionRuntime>(() => ({
    getDatasetGeneration: async () => 4,
    runPrincipalComponents: async ({ definition: _, ...identity }) => {
      if (target) {
        const vectors = [[.9,0,0,0],[-.9,0,0,0],[0,.95,0,0],[0,0,.92,0],[0,0,0,.8],[0,.2,0,.4]];
        const scores = Array.from({length: 8}, (_,i) => [i-3,i%3,i%4,i%5]);
        return { ...identity, result: { totalRows: 9, rowIds: scores.map((_,i)=>String(10+i)), means: Array(6).fill(0), scales: Array(6).fill(1),
          missingCounts: [1,0,0,0,0,0], nonFiniteCounts: Array(6).fill(0), rank: 6, retained: 4, eigenvalues: [2.4,1.8,1,.56,.18,.06],
          explained: [40,30,16.67,9.33,3,1], cumulative: [40,70,86.67,96,99,100], coefficients: vectors, loadings: vectors,
          scores, biplotRows: scores, biplotVariables: vectors } };
      }
      const vectors = [[1,0],[0,1]].map(row => row.slice(0,single ? 1 : 2));
      const scores = [[1,1],[-1,1],[1,-1],[-1,-1]].map(row => row.slice(0,single ? 1 : 2));
      return { ...identity, result: { totalRows: 4, rowIds: ["10","13","16","19"], means: [0,0], scales: [1,1],
        missingCounts: [0,0], nonFiniteCounts: [0,0], rank: 2, retained: single ? 1 : 2, eigenvalues: [1,1],
        explained: [50,50], cumulative: [50,100], coefficients: vectors, loadings: vectors, scores,
        biplotRows: scores, biplotVariables: vectors } };
    },
  }), [single,target]);
  useEffect(() => {
    const old = dataService.getColumnDescriptors, props = dataService.getColumnDisplayProps;
    dataService.getColumnDescriptors = async () => (target ? studyFields : variables).map(({name,columnId}) => ({name,columnId,sqlType:"DOUBLE"}));
    dataService.getColumnDisplayProps = async () => [];
    void i18n.changeLanguage(locale).then(() => setReady(true));
    return () => { dataService.getColumnDescriptors = old; dataService.getColumnDisplayProps = props; };
  }, [locale,target]);
  if (!ready) return null;
  if (dialog) return <div><PrincipalComponentsDialog dataset={target ? {...dataset,rowCount:100,colCount:6} : dataset}
    initialValue={edit ? { sourceDatasetId:dataset.id, definition:item.definition } : undefined} defaultName="PCA" onCancel={() => {}}
    onSubmit={async (_,value) => setSaved(JSON.stringify(value.definition))} /><output>{saved}</output></div>;
  return single ? <PrincipalComponentsAnalysisResults item={item} dataset={dataset} runtime={runtime} embedded />
    : <><AnalysisView item={item} dataset={dataset} runtime={runtime} />
      {target && <button onClick={() => {
        document.querySelectorAll<HTMLElement>(".sp-pca-plots [role=img]").forEach((node,i) =>
          getInstanceByDom(node)?.dispatchAction({ type:"showTip", seriesIndex:0, dataIndex:i === 0 ? 1 : 5 }));
      }}>Inspect plotted points</button>}</>;
}
