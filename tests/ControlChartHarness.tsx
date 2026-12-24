import { useEffect, useRef, useState } from "react";
import { getInstanceByDom } from "echarts";

import { AnalysisView } from "../src/components/analysis/AnalysisView";
import { ControlChartDialog } from "../src/components/controlChart/ControlChartDialog";
import { createControlChartDocument } from "../src/components/analysis/adapters/controlChartAnalysisAdapter";
import i18n from "../src/i18n";
import { dataService } from "../src/services/dataService";
import { controlChartService } from "../src/services/controlChartService";
import { createControlChartDefinition, createImrSettings, type ControlChartDefinition, type ControlChartResponse, type ControlChartType, type ImrRuleHit, type ImrSettings, type SpcRuleCriterion } from "../src/types/controlChart";
import type { DatasetMeta } from "../src/types/data";
import "../src/index.css";
import "../src/App.css";

const dataset: DatasetMeta={id:"spc-fixture",name:"Reference",sourcePath:null,sourceType:"manual",rowCount:4,colCount:4,generation:0,createdAt:"now",updatedAt:"now"};

export function ControlChartHarness({mode="view",locale="en",dark=false,fail=false,chartType="imr",initialChartType,generation=0,inspectionDelay=0,inspectionFailOnce=false,zoomProbe=false,ruleHits,movingRangeHits,subgroupRows=2,metadata,attributeSampleSizes,ruleCriteria}: {
  mode?:"view"|"dialog"|"edit";locale?:string;dark?:boolean;fail?:boolean;chartType?:ControlChartType;initialChartType?:ControlChartType;
  generation?:number;inspectionDelay?:number;inspectionFailOnce?:boolean;zoomProbe?:boolean;ruleHits?:ImrRuleHit[];subgroupRows?:number;
  metadata?:ImrSettings["metadata"];
  attributeSampleSizes?:number[];
  ruleCriteria?:SpcRuleCriterion[];
  movingRangeHits?:ImrRuleHit[];
}) {
  const [ready,setReady]=useState(false);
  const [submitted,setSubmitted]=useState("");
  const zoomOutput=useRef<HTMLOutputElement>(null);
  useEffect(()=>{
    const oldColumns=dataService.getColumns,oldProps=dataService.getColumnDisplayProps;
    const oldInspect=controlChartService.inspect;
    const oldSelection=controlChartService.inspectSelection;
    let failedInspection=false;
    controlChartService.inspect=async(request,rowIds)=>{
      if(inspectionFailOnce&&!failedInspection){failedInspection=true;throw new Error("Inspection temporarily unavailable");}
      if(inspectionDelay)await new Promise((resolve)=>setTimeout(resolve,inspectionDelay));
      const {definition,...identity}=request;
      return {request:{definition,...identity},rows:rowIds.map((rowId)=>({
        rowId,values:[{column:"Lot",value:"lot-from-source",truncated:false},{column:"Timestamp",value:null,truncated:false},
          {column:"Source row",value:rowId,truncated:false}],
      }))};
    };
    controlChartService.inspectSelection=async(request,selection)=>{
      if(inspectionDelay)await new Promise((resolve)=>setTimeout(resolve,inspectionDelay));
      const rowIds=Array.from({length:subgroupRows},(_,i)=>String(selection.index*subgroupRows+i+1));
      return {request,selection,totalRows:subgroupRows,rows:rowIds.slice(selection.offset,selection.offset+25).map((rowId)=>({
        rowId,values:[{column:"Lot",value:"lot-from-source",truncated:false},{column:"Source row",value:rowId,truncated:false}],
      }))};
    };
    dataService.getColumns=async()=>[["Measurement","DOUBLE"],["Group","VARCHAR"],["Order","DOUBLE"],["Inspected","DOUBLE"]];
    dataService.getColumnDisplayProps=async()=>[];
    document.documentElement.dataset.theme=dark?"dark":"light";
    void i18n.changeLanguage(locale).then(()=>setReady(true));
    return ()=>{dataService.getColumns=oldColumns;dataService.getColumnDisplayProps=oldProps;controlChartService.inspect=oldInspect;controlChartService.inspectSelection=oldSelection;};
  },[locale,dark,inspectionDelay,inspectionFailOnce,subgroupRows]);
  const definition:ControlChartDefinition={...createControlChartDefinition({name:"Measurement",type:"continuous"}),chartType,
    sampleSize:["p","np"].includes(chartType)?100:1,
    sampleSizeColumn:attributeSampleSizes?{name:"Inspected",type:"continuous"}:null,
    subgroup: ["xbarR","xbarS"].includes(chartType)?{name:"Group",type:"nominal" as const}:null,
    memory: chartType === "ewma" ? {method:"ewma" as const,targetMean:50,sigma:2.0539,lambda:0.3,limitMultiplier:3}
      : chartType === "cusum" ? {method:"cusum" as const,targetMean:325,sigma:0.635,referenceValue:0.5,decisionInterval:6.6077} : undefined};
  if(metadata) definition[chartType==="imr"?"imr":"spc"]={...createImrSettings(),metadata};
  const item=createControlChartDocument("spc-1","Reference SPC",{sourceDatasetId:dataset.id,definition},"now");
  if(!ready)return null;
  return mode!=="view" ? <div>
    {!submitted && <ControlChartDialog dataset={dataset} defaultName="Reference SPC" onCancel={()=>setSubmitted("cancelled")}
      initialChartType={initialChartType}
      initialValue={mode==="edit"?{sourceDatasetId:dataset.id,definition}:undefined}
      onSubmit={async(_name,item)=>{if(fail)throw new Error("Cannot save this project");setSubmitted(JSON.stringify(item.definition));}} />}
    <output aria-label="Submitted definition">{submitted}</output>
  </div> : <>{zoomProbe && <div>
    <button onClick={()=>document.querySelectorAll<HTMLElement>(".analysis-msa-chart").forEach((node)=>
      getInstanceByDom(node)?.dispatchAction({type:"dataZoom",start:20,end:80}))}>Zoom charts</button>
    <button onClick={()=>{
      const node=document.querySelector<HTMLElement>(".analysis-msa-chart");
      if(node)getInstanceByDom(node)?.dispatchAction({type:"legendToggleSelect",name:i18n.t("controlChart.center")});
    }}>Toggle centerline</button>
    <button onClick={()=>{
      if(zoomOutput.current)zoomOutput.current.textContent=JSON.stringify(
        Array.from(document.querySelectorAll<HTMLElement>(".analysis-msa-chart"),node=>{
          const value=getInstanceByDom(node)?.getOption().dataZoom;
          return Array.isArray(value)?value.map((zoom)=>({start:zoom.start,end:zoom.end})):[];
        }));
    }}>Read chart zoom</button>
    <output ref={zoomOutput} aria-label="Chart zoom" />
  </div>}<AnalysisView item={item} dataset={{...dataset,generation}}
    runtime={{getDatasetGeneration:async()=>generation,runControlChart:async(request):Promise<ControlChartResponse>=>{
      const {definition,...identity}=request;
      const hits=ruleHits??[{rule:"beyond3" as const,start:3,end:3}];
      const values=ruleHits?Array.from({length:Math.max(4,...hits.map((hit)=>hit.end+1))},(_,i)=>i+1):[1,2,3,100];
      const points=values.map((value,i)=>({label:String(i+1),rowIds:[String(i+1)],value,center:2,
        lower:definition.chartType==="run"?null:0,upper:definition.chartType==="run"?null:5,count:1,beyondLimits:definition.chartType!=="run"&&i===3}));
      const binomial=["p","np"].includes(definition.chartType);
      const sizes=points.map((_,i)=>attributeSampleSizes?.[i]??100);
      const total=values.reduce((sum,value)=>sum+value,0);
      const inspected=sizes.reduce((sum,value)=>sum+value,0);
      const summary:NonNullable<ControlChartResponse["summary"]>={subgroupCount:points.length,
        sampleSize:{minimum:binomial?Math.min(...sizes):["xbarR","xbarS"].includes(chartType)?subgroupRows:1,
          maximum:binomial?Math.max(...sizes):["xbarR","xbarS"].includes(chartType)?subgroupRows:1,
          constant:!attributeSampleSizes||sizes.every((n)=>n===sizes[0])},
        totalInspected:binomial?inspected:null,totalDefective:binomial?total:null,pooledP:binomial?total/inspected:null,
        totalDefects:null,totalOpportunity:null,
        validation:binomial?[
          {code:"binomialCounts",status:"checked",affectedCount:0,observations:[]},
          {code:definition.chartType==="np"?"constantSampleSize":"variableSampleSize",status:"checked",affectedCount:0,observations:[]},
          {code:"binomialAssumptions",status:"requiresReview",affectedCount:0,observations:[]},
        ]:[]};
      if(definition.chartType==="xbarR" || definition.chartType==="xbarS"){
        const subgroupPoints=points.map((point,index)=>({...point,label:`Batch ${index+1}`,count:subgroupRows,
          rowIds:Array.from({length:subgroupRows},(_,i)=>String(index*subgroupRows+i+1))}));
        const code=definition.chartType==="xbarR"?"range":"standardDeviation";
        return {...identity,summary,chartType:definition.chartType,observations:points.length*subgroupRows,
          charts:[{code:"xbar",points:subgroupPoints},{code,points:subgroupPoints.map((p)=>({...p,value:1,beyondLimits:false}))}],
          warnings:["phaseI","shortBaseline"],spc:[
            {code:"xbar",rules:["beyond3"],sigma:1,flaggedPoints:new Set(hits.map((h)=>h.end)).size,hits,warnings:[]},
            {code,rules:["beyond3"],sigma:null,flaggedPoints:0,hits:[],warnings:[]},
          ]};
      }
      if(definition.chartType==="ewma" || definition.chartType==="cusum") {
        const memoryPoints=points.map((point,index)=>({...point,
          value:definition.chartType==="ewma"?[50,50.4,50.8,53][index]:[0,2,4,7][index],
          center:definition.chartType==="ewma"?50:0,lower:definition.chartType==="ewma"?48:0,
          upper:definition.chartType==="ewma"?52:5}));
        return {...identity,summary,chartType:definition.chartType,observations:4,charts:[
          {code:definition.chartType==="ewma"?"ewma":"cusumUpper",points:memoryPoints},
          ...(definition.chartType==="cusum"?[{code:"cusumLower",points:memoryPoints}]:[]),
        ],spc:(definition.chartType==="ewma"?["ewma"]:["cusumUpper","cusumLower"]).map((code)=>({
          code,rules:["beyond3"],sigma:null,flaggedPoints:1,hits:[{rule:"beyond3",start:3,end:3}],warnings:[],
        })),warnings:["historicalBaseline","memoryAssumptions",...(definition.chartType==="ewma"?["ewmaStartup"]:[])]};
      }
      const code=definition.chartType==="imr"?"individuals":definition.chartType;
      return {...identity,summary,chartType:definition.chartType,observations:points.length,
        ...(definition.chartType==="imr"?{imr:{mean:2,averageMr:1,sigma:1/1.128,flaggedPoints:new Set(hits.map((hit)=>hit.end)).size,movingRangeSignals:1,specificationExceedances:0,
          hits}}:{spc:[{code,rules:ruleCriteria?.map((criterion)=>criterion.rule)??(definition.chartType==="run"?[]:["beyond3"]),criteria:ruleCriteria,sigma:null,
            flaggedPoints:definition.chartType==="run"?0:new Set(hits.map((hit)=>hit.end)).size,hits:definition.chartType==="run"?[]:hits,warnings:[]}]}),
        ...(definition.chartType==="imr"&&movingRangeHits?{spc:[
          {code,rules:["beyond3" as const],sigma:1/1.128,flaggedPoints:new Set(hits.map((hit)=>hit.end)).size,hits,warnings:[]},
          {code:"movingRange",rules:["beyond3" as const],sigma:null,flaggedPoints:new Set(movingRangeHits.map((hit)=>hit.end)).size,hits:movingRangeHits,warnings:[]},
        ]}:{}),charts:[
        {code,points:binomial?points.map((point,index)=>({...point,sampleSize:sizes[index],sourceCount:values[index],
          upper:definition.chartType==="p"?0.3+index*0.01:5})):points},
        ...(definition.chartType==="imr"?[{code:"movingRange",points:points.slice(1)}]:[]),
      ],warnings:definition.chartType==="run"?["phaseI","runMedianOnly"]:["phaseI","shortBaseline"]};
    }}} /></>;
}
