import assert from "node:assert/strict";

import { createApplicationRuntime } from "@/applicationCommands/applicationRuntime";
import type { ApplicationCommand, ApplicationCommandRegistry } from "@/applicationCommands/types";
import { createApplicationCommandBridge } from "@/services/applicationCommandBridge";
import type { AnalysisDocument } from "@/types/analysis";
import type { DatasetMeta } from "@/types/data";
import { createMsaDefinition, withMsaDispersion, type MsaRequest } from "@/types/msa";

const dataset:DatasetMeta={id:"msa-data",name:"Shareable fixture",sourcePath:null,sourceType:"manual",generation:4,rowCount:3,colCount:1,createdAt:"now",updatedAt:"now"};
type Command=ApplicationCommand<ApplicationCommandRegistry>;
const definition=createMsaDefinition({name:"Measurement",type:"continuous"});
definition.study="crossed";definition.roles.part={name:"Part",type:"nominal"};definition.roles.operator={name:"Operator",type:"nominal"};
const commands:Command[]=[
  {type:"analysis.create",input:{analysisKind:"msa",sourceDatasetId:dataset.id,draft:{name:"Reference gauge",definition}}},
  {type:"analysis.run",input:{analysisId:"msa-1"}},
  {type:"analysis.update",input:{analysisId:"msa-1",analysisKind:"msa",expectedConfigRevision:1,draft:{definition:withMsaDispersion(definition,"range")}}},
  {type:"analysis.run",input:{analysisId:"msa-1"}},
  {type:"analysis.update",input:{analysisId:"msa-1",analysisKind:"msa",expectedConfigRevision:2,draft:{
    definition:withMsaDispersion(definition,"range"),presentation:{schemaVersion:1,layout:"msa-v1",charts:{section:"diagnostics",percentage:"studyPercent",facet:"",operator:"A"}},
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
      return {...identity,study:definition.study,calculationMode:definition.settings.calculationMode,model:definition.settings.model,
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
}
assert.deepEqual(mcp.requests,ui.requests,"The Rust-bound compute request must be identical across UI and broker transport");
assert.equal(mcp.requests[1]?.configRevision,2);
assert.equal(mcp.requests[0]?.definition.settings.chartDispersionType,"standardDeviation");
assert.equal(mcp.requests[1]?.definition.settings.chartDispersionType,"range");
assert.equal(mcp.requests[1]?.definition.settings.estimator,"averageRange");
assert.equal(mcp.requests[1]?.definition.settings.calculationMode,"dispersionMethodV1");
assert.deepEqual(JSON.parse(JSON.stringify(mcp.documents())),ui.documents());
assert.equal("result" in mcp.documents()[0]!,false);
assert.equal(mcp.documents()[0]?.configRevision,2,"Presentation-only broker updates preserve the statistical revision");
assert.deepEqual((mcp.documents()[0]?.presentation as {charts:unknown}).charts,{section:"diagnostics",percentage:"studyPercent",facet:"",operator:"A"});
await lease.dispose();await ui.runtime.shutdown();await mcp.runtime.shutdown();
console.log("MSA UI/MCP broker create-update-run results and persisted-document parity passed");
