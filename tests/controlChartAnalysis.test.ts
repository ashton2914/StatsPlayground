import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

import { createApplicationRuntime } from "@/applicationCommands/applicationRuntime";
import type { ApplicationCommand, ApplicationCommandRegistry } from "@/applicationCommands/types";
import { createControlChartDocument, patchControlChartDocument, toControlChartEditor } from "@/components/analysis/adapters/controlChartAnalysisAdapter";
import { analysisExecutors } from "@/components/analysis/analysisExecutors";
import { createAnalysisExecutionController, executeAnalysisWithFence } from "@/components/analysis/useAnalysisExecution";
import { controlChartOption } from "@/components/analysis/renderers/controlChartOptions";
import type { AnalysisDocument } from "@/types/analysis";
import { CONTROL_CHART_TYPES, createControlChartDefinition, type ControlChartRequest, type ControlChartResponse } from "@/types/controlChart";
import type { DatasetMeta } from "@/types/data";

const dataset: DatasetMeta = { id:"fixture",name:"Reference",sourcePath:null,sourceType:"manual",rowCount:4,colCount:1,
  generation:4,createdAt:"now",updatedAt:"now" };
const definition=createControlChartDefinition({name:"Measurement",type:"continuous"});
const doc=createControlChartDocument("spc-1","Control Chart",{sourceDatasetId:dataset.id,definition},"now");
function response(request: ControlChartRequest): ControlChartResponse {
  const { definition,...identity }=request;
  return { ...identity,chartType:definition.chartType,observations:4,charts:[{code:"individuals",points:[
    {label:"1",rowIds:["1"],value:1,center:2,lower:0,upper:4,count:1,beyondLimits:false},
    {label:"2",rowIds:["2"],value:5,center:2,lower:0,upper:4,count:1,beyondLimits:true},
  ]}],warnings:["phaseI"] };
}
const req=analysisExecutors.controlChart.createRequest(doc,4);
for (const key of ["analysisKind","analysisId","datasetId","generation","configRevision","requestFingerprint","chartType"] as const) {
  const bad={...response(req),[key]:typeof response(req)[key]==="number"?999:"wrong"};
  assert.equal(analysisExecutors.controlChart.responseMatches(bad as ControlChartResponse,req),false,key);
}
assert.equal(analysisExecutors.controlChart.responseMatches(response(req),req),true);
const executed=await executeAnalysisWithFence(doc,dataset,{getDatasetGeneration:async()=>4,runControlChart:async(r)=>response(r)});
assert.equal(executed.state.status,"success");
let release!: (value: ControlChartResponse)=>void;
let current=doc;
const controller=createAnalysisExecutionController({getDatasetGeneration:async()=>4,getCurrentAnalysis:()=>current,
  runControlChart:async()=>new Promise((resolve)=>{release=resolve;})});
const pending=controller.load(doc,dataset);
await Promise.resolve(); await Promise.resolve();
current={...doc,configRevision:2,definition:{...definition,chartType:"run"}};
release(response(req)); await pending;
assert.equal(controller.getState().status,"idle","input changes must reject an in-flight result");
controller.dispose();
assert.deepEqual(toControlChartEditor(JSON.parse(JSON.stringify(doc))),{sourceDatasetId:dataset.id,definition});
assert.equal(patchControlChartDocument(doc,{sourceDatasetId:dataset.id,definition:{...definition,chartType:"run"}},"later").configRevision,2);
const source=readFileSync(new URL("../src/components/analysis/renderers/ControlChartAnalysisResults.tsx",import.meta.url),"utf8");
for (const tag of ["AnalysisShell","AnalysisStack","AnalysisFrame","AnalysisGraph","AnalysisTable","AnalysisButton","AnalysisText"]) assert.ok(source.includes(`<${tag}`),tag);
assert.equal(/<(table|button)\b/.test(source),false);
assert.equal(/<MsaAnalysisReport|<DistributionReport/.test(source),false);
const option=controlChartOption(response(req).charts[0],{value:"Value",center:"CL",lower:"LCL",upper:"UCL",signal:"Signal"});
const series=option.series as {data:(number|null)[];clip:boolean}[];
assert.deepEqual(series[0].data,[1,5]);
assert.deepEqual(series[series.length-1]?.data,[null,5],"only backend-flagged points are highlighted");
assert.ok(series.every((s)=>s.clip));
const runOption=controlChartOption({code:"run",points:response(req).charts[0].points.map((p)=>({...p,lower:null,upper:null,beyondLimits:false}))},
  {value:"Value",center:"Median",lower:"LCL",upper:"UCL",signal:"Signal"});
assert.equal((runOption.series as unknown[]).length,3,"run charts must not invent limit lines");

function leaves(value: unknown,prefix=""): string[] {
  return value && typeof value==="object" ? Object.entries(value).flatMap(([k,v])=>leaves(v,`${prefix}${k}.`)) : [prefix];
}
const english=JSON.parse(readFileSync(new URL("../src/i18n/locales/en.json",import.meta.url),"utf8")).controlChart;
for(const locale of ["en","zh-CN","zh-TW","vi"]) {
  const copy=JSON.parse(readFileSync(new URL(`../src/i18n/locales/${locale}.json`,import.meta.url),"utf8")).controlChart;
  assert.deepEqual(leaves(copy).sort(),leaves(english).sort(),locale);
  for(const type of CONTROL_CHART_TYPES) assert.equal(typeof copy.types[type],"string");
}

function scenario() {
  let items: AnalysisDocument[]=[];
  const requests: ControlChartRequest[]=[];
  const runtime=createApplicationRuntime({initialRevision:1,analysis:{
    listDatasets:()=>[dataset],listAnalyses:()=>items,createAnalysisId:()=>"spc-1",createNowIso:()=>"now",
    getColumns:async()=>[["Measurement","DOUBLE"]],getColumnDisplayProps:async()=>[],
    addAnalysis:(item)=>{items.push(item);},updateAnalysis:(id,patch)=>{items=items.map((item)=>item.id===id?{...item,...patch} as AnalysisDocument:item);},
    getCurrentAnalysis:(id)=>items.find((item)=>item.id===id)??null,getCurrentDataset:()=>dataset,
    activateAnalysis:()=>{},markDirty:()=>{},recordAction:()=>{},
    executionRuntime:{getDatasetGeneration:async()=>4,runControlChart:async(r)=>{requests.push(r);return response(r);}},
  }});
  return {runtime,requests,documents:()=>items};
}
const ui=scenario(),mcp=scenario();
const commands: ApplicationCommand<ApplicationCommandRegistry>[]=[
  {type:"analysis.create",input:{analysisKind:"controlChart",sourceDatasetId:dataset.id,draft:{name:"Reference SPC",definition}}},
  {type:"analysis.run",input:{analysisId:"spc-1"}},
  {type:"analysis.update",input:{analysisId:"spc-1",analysisKind:"controlChart",expectedConfigRevision:1,draft:{definition:{...definition,chartType:"run"}}}},
  {type:"analysis.run",input:{analysisId:"spc-1"}},
];
for(const command of commands) {
  const direct=await ui.runtime.execute(structuredClone(command),{kind:"ui"});
  const remote=await mcp.runtime.execute(structuredClone(command),{kind:"mcp",sessionId:"test"});
  assert.deepEqual(remote.data,direct.data);
  assert.equal(remote.projectRevision,direct.projectRevision);
}
assert.deepEqual(mcp.requests,ui.requests);
assert.equal(mcp.requests[1].configRevision,2);
assert.deepEqual(JSON.parse(JSON.stringify(mcp.documents())),ui.documents());
assert.equal("result" in mcp.documents()[0],false);
await ui.runtime.shutdown(); await mcp.runtime.shutdown();
console.log("Control-chart request fences, persistence, rendering, locales and UI/MCP command parity passed");
