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

export function ControlChartHarness({mode="view",locale="en",dark=false,fail=false,chartType="imr"}: {
  mode?:"view"|"dialog";locale?:string;dark?:boolean;fail?:boolean;chartType?:ControlChartType;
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
  const definition={...createControlChartDefinition({name:"Measurement",type:"continuous"}),chartType};
  const item=createControlChartDocument("spc-1","Reference SPC",{sourceDatasetId:dataset.id,definition},"now");
  if(!ready)return null;
  return mode==="dialog" ? <div>
    {!submitted && <ControlChartDialog dataset={dataset} defaultName="Reference SPC" onCancel={()=>setSubmitted("cancelled")}
      onSubmit={async(_name,item)=>{if(fail)throw new Error("Cannot save this project");setSubmitted(JSON.stringify(item.definition));}} />}
    <output aria-label="Submitted definition">{submitted}</output>
  </div> : <AnalysisView item={item} dataset={dataset}
    runtime={{getDatasetGeneration:async()=>0,runControlChart:async(request):Promise<ControlChartResponse>=>{
      const {definition,...identity}=request;
      const points=[1,2,3,100].map((value,i)=>({label:String(i+1),rowIds:[String(i+1)],value,center:2,
        lower:definition.chartType==="run"?null:0,upper:definition.chartType==="run"?null:5,count:1,beyondLimits:definition.chartType!=="run"&&i===3}));
      return {...identity,chartType:definition.chartType,observations:4,charts:[
        {code:definition.chartType==="run"?"run":"individuals",points},
        ...(definition.chartType==="imr"?[{code:"movingRange",points:points.slice(1)}]:[]),
      ],warnings:definition.chartType==="run"?["phaseI","runMedianOnly"]:["phaseI","shortBaseline"]};
    }}} />;
}
