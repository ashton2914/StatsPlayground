import { useEffect, useState } from "react";

import { AnalysisView } from "../src/components/analysis/AnalysisView";
import { ControlChartDialog } from "../src/components/controlChart/ControlChartDialog";
import { createControlChartDocument } from "../src/components/analysis/adapters/controlChartAnalysisAdapter";
import i18n from "../src/i18n";
import { dataService } from "../src/services/dataService";
import { createControlChartDefinition, type ControlChartResponse, type ControlChartType } from "../src/types/controlChart";
import type { DatasetMeta } from "../src/types/data";
import "../src/index.css";

const dataset: DatasetMeta={id:"spc-fixture",name:"Reference",sourcePath:null,sourceType:"manual",rowCount:4,colCount:4,generation:0,createdAt:"now",updatedAt:"now"};

export function ControlChartHarness({mode="view",locale="en",dark=false,fail=false,chartType="imr",initialChartType}: {
  mode?:"view"|"dialog"|"edit";locale?:string;dark?:boolean;fail?:boolean;chartType?:ControlChartType;initialChartType?:ControlChartType;
}) {
  const [ready,setReady]=useState(false);
  const [submitted,setSubmitted]=useState("");
  useEffect(()=>{
    const oldColumns=dataService.getColumns,oldProps=dataService.getColumnDisplayProps;
    dataService.getColumns=async()=>[["Measurement","DOUBLE"],["Group","VARCHAR"],["Order","DOUBLE"],["Inspected","DOUBLE"]];
    dataService.getColumnDisplayProps=async()=>[];
    document.documentElement.dataset.theme=dark?"dark":"light";
    void i18n.changeLanguage(locale).then(()=>setReady(true));
    return ()=>{dataService.getColumns=oldColumns;dataService.getColumnDisplayProps=oldProps;};
  },[locale,dark]);
  const definition={...createControlChartDefinition({name:"Measurement",type:"continuous"}),chartType,
    memory: chartType === "ewma" ? {method:"ewma" as const,targetMean:50,sigma:2.0539,lambda:0.3,limitMultiplier:3}
      : chartType === "cusum" ? {method:"cusum" as const,targetMean:325,sigma:0.635,referenceValue:0.5,decisionInterval:6.6077} : undefined};
  const item=createControlChartDocument("spc-1","Reference SPC",{sourceDatasetId:dataset.id,definition},"now");
  if(!ready)return null;
  return mode!=="view" ? <div>
    {!submitted && <ControlChartDialog dataset={dataset} defaultName="Reference SPC" onCancel={()=>setSubmitted("cancelled")}
      initialChartType={initialChartType}
      initialValue={mode==="edit"?{sourceDatasetId:dataset.id,definition}:undefined}
      onSubmit={async(_name,item)=>{if(fail)throw new Error("Cannot save this project");setSubmitted(JSON.stringify(item.definition));}} />}
    <output aria-label="Submitted definition">{submitted}</output>
  </div> : <AnalysisView item={item} dataset={dataset}
    runtime={{getDatasetGeneration:async()=>0,runControlChart:async(request):Promise<ControlChartResponse>=>{
      const {definition,...identity}=request;
      const points=[1,2,3,100].map((value,i)=>({label:String(i+1),rowIds:[String(i+1)],value,center:2,
        lower:definition.chartType==="run"?null:0,upper:definition.chartType==="run"?null:5,count:1,beyondLimits:definition.chartType!=="run"&&i===3}));
      if(definition.chartType==="ewma" || definition.chartType==="cusum") {
        const memoryPoints=points.map((point,index)=>({...point,
          value:definition.chartType==="ewma"?[50,50.4,50.8,53][index]:[0,2,4,7][index],
          center:definition.chartType==="ewma"?50:0,lower:definition.chartType==="ewma"?48:0,
          upper:definition.chartType==="ewma"?52:5}));
        return {...identity,chartType:definition.chartType,observations:4,charts:[
          {code:definition.chartType==="ewma"?"ewma":"cusumUpper",points:memoryPoints},
          ...(definition.chartType==="cusum"?[{code:"cusumLower",points:memoryPoints}]:[]),
        ],warnings:["historicalBaseline","memoryAssumptions",...(definition.chartType==="ewma"?["ewmaStartup"]:[])]};
      }
      return {...identity,chartType:definition.chartType,observations:4,charts:[
        {code:definition.chartType==="run"?"run":"individuals",points},
        ...(definition.chartType==="imr"?[{code:"movingRange",points:points.slice(1)}]:[]),
      ],warnings:definition.chartType==="run"?["phaseI","runMedianOnly"]:["phaseI","shortBaseline"]};
    }}} />;
}
