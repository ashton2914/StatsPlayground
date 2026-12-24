import { useEffect, useMemo, useState } from "react";
import { createPartialLeastSquaresDocument } from "@/components/analysis/adapters/partialLeastSquaresAnalysisAdapter";
import { AnalysisView } from "@/components/analysis/AnalysisView";
import type { UseAnalysisExecutionRuntime } from "@/components/analysis/useAnalysisExecution";
import { PartialLeastSquaresDialog } from "@/components/multivariate/PartialLeastSquaresDialog";
import i18n from "@/i18n";
import { dataService } from "@/services/dataService";
import type { DatasetMeta } from "@/types/data";
import { createPartialLeastSquaresDefinition } from "@/types/partialLeastSquares";
import "@/index.css";
import "@/App.css";

const variables = ["Length","Width"].map(name => ({ name, columnId: name, type: "continuous" as const }));
const dataset: DatasetMeta = { id: "data", name: "Dimensions", sourceType: "manual", sourcePath: null,
  rowCount: 3, colCount: 2, generation: 4, createdAt: "now", updatedAt: "now" };
const item = createPartialLeastSquaresDocument("pls","PLS", {sourceDatasetId: dataset.id,
  definition: {...createPartialLeastSquaresDefinition(variables),components:{type:"fixed",count:1},validation:{type:"none"}}});
export function PartialLeastSquaresHarness({dialog=false}:{dialog?:boolean}) {
  const [ready,setReady] = useState(false), [saved,setSaved] = useState("");
  const runtime = useMemo<UseAnalysisExecutionRuntime>(() => ({
    getDatasetGeneration: async () => 4,
    runPartialLeastSquares: async ({ definition: _, ...identity }) => ({...identity,result:{
      rowIds:["10","13"],predictionIds:["19"],excluded:0,selected:1,validation:[],xMeans:[1],xScales:[1],
      yMeans:[1],yScales:[1],intercept:[0],coefficients:[[1]],vip:[1],weights:[[1]],xLoadings:[[1]],yLoadings:[[1]],
      scores:[[-1],[1]],explainedX:[100],explainedY:[100],observed:[[0],[2]],fitted:[[0],[2]],residuals:[[0],[0]],
      predictions:[[3]],rSquared:[1],rmse:[0]}}),
  }), []);
  useEffect(() => {
    const old = dataService.getColumnDescriptors, props = dataService.getColumnDisplayProps;
    dataService.getColumnDescriptors = async () => variables.map(({name,columnId}) => ({name,columnId,sqlType:"DOUBLE"}));
    dataService.getColumnDisplayProps = async () => [];
    void i18n.changeLanguage("en").then(() => setReady(true));
    return () => { dataService.getColumnDescriptors = old; dataService.getColumnDisplayProps = props; };
  }, []);
  if (!ready) return null;
  return dialog ? <div><PartialLeastSquaresDialog dataset={dataset} defaultName="PLS" onCancel={() => {}}
    onSubmit={async (_,value) => setSaved(JSON.stringify(value.definition))} /><output>{saved}</output></div>
    : <AnalysisView item={item} dataset={dataset} runtime={runtime} />;
}
