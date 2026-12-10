import assert from "node:assert/strict";

import { createApplicationRuntime } from "@/applicationCommands/applicationRuntime";
import type { ApplicationCommand, ApplicationCommandRegistry } from "@/applicationCommands/types";
import { createApplicationCommandBridge } from "@/services/applicationCommandBridge";
import type { AnalysisDocument } from "@/types/analysis";
import type { DatasetMeta } from "@/types/data";
import { createMsaDefinition, withMsaDispersion, withMsaMethod, type MsaRequest } from "@/types/msa";

const dataset:DatasetMeta={id:"msa-data",name:"Shareable fixture",sourcePath:null,sourceType:"manual",generation:4,rowCount:3,colCount:1,createdAt:"now",updatedAt:"now"};
type Command=ApplicationCommand<ApplicationCommandRegistry>;
const definition=createMsaDefinition({name:"Measurement",type:"continuous"});
definition.study="crossed";definition.roles.part={name:"Part",type:"nominal"};definition.roles.operator={name:"Operator",type:"nominal"};
const advancedEmp = withMsaMethod(definition, "emp");
advancedEmp.roles.reference = {name:"Standard",type:"continuous"};
advancedEmp.settings.empReports = {
  schemaVersion: 1, alpha: 0.05, includeInteractionsInReproducibility: true,
  measurementIncrement: 0.05, lowerTolerance: 5, upperTolerance: 35,
};
const commands:Command[]=[
  {type:"analysis.create",input:{analysisKind:"msa",sourceDatasetId:dataset.id,draft:{name:"Reference gauge",definition,presentation:{schemaVersion:1,layout:"msa-v1",launcher:"variabilityGauge"}}}},
  {type:"analysis.run",input:{analysisId:"msa-1"}},
  {type:"analysis.update",input:{analysisId:"msa-1",analysisKind:"msa",expectedConfigRevision:1,draft:{definition:withMsaDispersion(definition,"range")}}},
  {type:"analysis.run",input:{analysisId:"msa-1"}},
  {type:"analysis.update",input:{analysisId:"msa-1",analysisKind:"msa",expectedConfigRevision:2,draft:{
    definition:withMsaDispersion(definition,"range"),presentation:{schemaVersion:1,layout:"msa-v1",launcher:"variabilityGauge",charts:{section:"diagnostics",percentage:"studyPercent",facet:"",operator:"A"}},
  }}},
  {type:"analysis.update",input:{analysisId:"msa-1",analysisKind:"msa",expectedConfigRevision:2,draft:{definition:advancedEmp}}},
  {type:"analysis.run",input:{analysisId:"msa-1"}},
  {type:"analysis.update",input:{analysisId:"msa-1",analysisKind:"msa",expectedConfigRevision:3,draft:{
    definition:advancedEmp,presentation:{schemaVersion:1,layout:"msa-v1",launcher:"variabilityGauge",charts:{
      section:"diagnostics",percentage:"studyPercent",facet:"",operator:"A",emp:{aiagLabels:true,discriminationRatio:true},
      diagnostics:{connectPoints:false,rawObservations:true,shading:true},
      comparisons:{centerLine:false,limits:true,shading:true,style:"needles"},
      linearity:{rawObservations:false,fit:true,confidenceCurves:true,overallMeanBias:true,averageBias:false},
    }},
  }}},
];
function scenario() {
  let items:AnalysisDocument[]=[];
  const requests:MsaRequest[]=[];
  const runtime=createApplicationRuntime({initialRevision:1,analysis:{
    listDatasets:()=>[dataset],listAnalyses:()=>items,createAnalysisId:()=>"msa-1",createNowIso:()=>"2026-12-07T00:00:00Z",
    getColumns:async()=>[["Measurement","DOUBLE"]],getColumnDisplayProps:async()=>[],
    addAnalysis:(item)=>{items.push(item);},updateAnalysis:(id,patch)=>{items=items.map((item)=>item.id===id?{...item,...patch} as AnalysisDocument:item);},
    getCurrentAnalysis:(id)=>items.find((item)=>item.id===id)??null,getCurrentDataset:()=>dataset,
    activateAnalysis:()=>{},markDirty:()=>{},recordAction:()=>{},
    executionRuntime:{getDatasetGeneration:async()=>4,runMsa:async(request)=>{
      requests.push(request);const {definition,...identity}=request;
      return {...identity,study:definition.study,calculationMode:definition.settings.calculationMode,model:definition.settings.model,method:definition.settings.method,
        ...(definition.settings.method === "emp" ? {emp:{basis:"varianceComponents" as const,testRetestError:1,degreesOfFreedom:4,probableError:0.67449,
          intraclassNoBias:0.8,intraclassWithBias:0.6,intraclassWithInteraction:0.5,biasImpact:0.2,biasInteractionImpact:0.3,potentialClass:1,currentClass:2}}:{}),
        estimator:definition.settings.estimator==="averageRange"?"averageRange":"boundedREML",observations:3,iterations:0,convergenceScore:null,
        components:[],agreements:[],points:[],dispersion:{chartType:definition.settings.chartDispersionType??"range",average:2,subgroups:[{operator:"A",part:"P",third:null,count:3,value:2,unavailableReason:null}]},warnings:[],exclusions:[],
        metrics:[{code:"cg",value:definition.settings.tolerance!/30,unavailableReason:null}]};
    }},
  }});
  return {runtime,requests,documents:()=>items};
}
const ui=scenario(),mcp=scenario();
const listeners:Record<string,(event:{event:string;id:number;payload:any})=>void>={};
let complete:(response:any)=>void=()=>{};
const bridge=createApplicationCommandBridge({runtime:mcp.runtime,
  listen:async(name,listener)=>{listeners[name]=listener;return ()=>{};},
  invoke:async(name,args)=>{
    if(name==="complete_application_command" && (args as any).update.kind==="complete")complete((args as any).update.response);
    return undefined as never;
  },
});
const lease=await bridge.start();
for(const [index,command]of commands.entries()){
  const direct=await ui.runtime.execute(structuredClone(command),{kind:"ui"});
  const transported=new Promise<any>((resolve)=>{complete=resolve;});
  listeners["application-command-request"]!({event:"application-command-request",id:index,payload:{requestId:`msa-transport-${index}`,command:structuredClone(command)}});
  const remote=await transported;
  assert.equal(remote.kind,"success",JSON.stringify(remote));
  assert.deepEqual(remote.data,direct.data,command.type);
  assert.equal(remote.changed,direct.changed);assert.equal(remote.projectRevision,direct.projectRevision);
  if(index===4)assert.equal(mcp.documents()[0]?.configRevision,2,"Launcher/chart metadata must not change statistical revision");
}
assert.deepEqual(mcp.requests,ui.requests,"The Rust-bound compute request must be identical across UI and broker transport");
assert.equal(mcp.requests[1]?.configRevision,2);
assert.equal(mcp.requests[0]?.definition.settings.chartDispersionType,"standardDeviation");
assert.equal(mcp.requests[1]?.definition.settings.chartDispersionType,"range");
assert.equal(mcp.requests[1]?.definition.settings.estimator,"averageRange");
assert.equal(mcp.requests[1]?.definition.settings.calculationMode,"dispersionMethodV1");
assert.deepEqual(JSON.parse(JSON.stringify(mcp.documents())),ui.documents());
assert.equal("result" in mcp.documents()[0]!,false);
const persistedPresentation = mcp.documents()[0]?.presentation;
assert.equal(persistedPresentation?.layout === "msa-v1" && persistedPresentation.launcher, "variabilityGauge");
assert.equal(mcp.requests[2]?.definition.settings.method,"emp");
assert.equal(mcp.requests[2]?.definition.settings.estimator,"auto");
assert.deepEqual(mcp.requests[2]?.definition.settings.empReports, advancedEmp.settings.empReports);
assert.equal(mcp.requests[2]?.configRevision,3);
assert.equal(mcp.documents()[0]?.configRevision,3,"EMP method updates advance the statistical revision");
assert.deepEqual((mcp.documents()[0]?.presentation as {charts:unknown}).charts,{section:"diagnostics",percentage:"studyPercent",facet:"",operator:"A",emp:{aiagLabels:true,discriminationRatio:true},diagnostics:{connectPoints:false,rawObservations:true,shading:true},comparisons:{centerLine:false,limits:true,shading:true,style:"needles"},linearity:{rawObservations:false,fit:true,confidenceCurves:true,overallMeanBias:true,averageBias:false}});
const conflicting = structuredClone(advancedEmp);
conflicting.settings.tolerance = 20;
for (const command of [
  {type:"analysis.create",input:{analysisKind:"msa",sourceDatasetId:dataset.id,draft:{definition:conflicting}}},
  {type:"analysis.update",input:{analysisId:"msa-1",analysisKind:"msa",expectedConfigRevision:3,draft:{definition:conflicting}}},
] satisfies Command[]) {
  const before = JSON.stringify(ui.documents());
  await assert.rejects(ui.runtime.execute(command, {kind:"ui"}), (error: unknown) =>
    error instanceof Error && "code" in error && error.code === "invalid_input");
  const transported = new Promise<any>((resolve) => {complete = resolve;});
  listeners["application-command-request"]!({event:"application-command-request",id:100,
    payload:{requestId:`msa-conflicting-${command.type}`,command}});
  const remote = await transported;
  assert.equal(remote.kind,"error");
  assert.equal(remote.code,"invalid_input");
  assert.equal(JSON.stringify(ui.documents()),before);
  assert.deepEqual(mcp.documents(),ui.documents(),"Invalid endpoint width must not mutate either transport");
}
await lease.dispose();await ui.runtime.shutdown();await mcp.runtime.shutdown();
console.log("MSA UI/MCP broker create-update-run results and persisted-document parity passed");
