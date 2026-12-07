import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

import { analysisCommandFixtures, analysisCommandSchemas, analysisCreateAdapters, analysisUpdateValidators } from "../src/applicationCommands/analysisCommands";
import { createMsaDocument, patchMsaDocument } from "../src/components/analysis/adapters/msaAnalysisAdapter";
import { analysisExecutors } from "../src/components/analysis/analysisExecutors";
import { createAnalysisExecutionController, executeAnalysisWithFence } from "../src/components/analysis/useAnalysisExecution";
import { resolveReportDependency } from "../src/components/report/ReportEmbed";
import { parseReportMarkdown } from "../src/utils/reportParser";
import { createMsaDefinition, type MsaRequest, type MsaResponse } from "../src/types/msa";
import type { DatasetMeta } from "../src/types/data";

const definition = createMsaDefinition({name:"Measurement",type:"continuous"});
definition.study="typeI";definition.settings.referenceValue=10;
const document=createMsaDocument("msa-1","Reference gauge",{sourceDatasetId:"data-1",definition},"2026-12-07T00:00:00Z");
const dataset:DatasetMeta={id:"data-1",name:"Shareable fixture",sourcePath:null,sourceType:"manual",rowCount:3,colCount:1,generation:4,createdAt:"2026-12-07",updatedAt:"2026-12-07"};
function response(request:MsaRequest):MsaResponse {
  const {definition,...identity}=request;
  return {...identity,study:definition.study,calculationMode:definition.settings.calculationMode,estimator:"sampleStandardDeviation",observations:3,metrics:[{code:"cg",value:1,unavailableReason:null}],
    components:[],agreements:[],points:[],dispersion:null,exclusions:[],warnings:[],iterations:0,convergenceScore:null};
}
const req=analysisExecutors.msa.createRequest(document,4);
assert.equal(req.analysisId,document.id);assert.equal(req.definition.kind,"msa");
assert.equal(analysisExecutors.msa.responseMatches(response(req),req),true);
for(const key of ["analysisKind","analysisId","datasetId","generation","configRevision","requestFingerprint","study"] as const){
  const bad={...response(req),[key]:typeof response(req)[key]==="number"?999:"wrong"} as MsaResponse;
  assert.equal(analysisExecutors.msa.responseMatches(bad,req),false,key);
}
let captured:MsaRequest|undefined;
const successful=await executeAnalysisWithFence(document,dataset,{getDatasetGeneration:async()=>4,runMsa:async(r)=>{captured=r;return response(r);}});
assert.equal(successful.state.status,"success");
assert.deepEqual(captured,req,"UI and command execution must share the identical Rust request");

let release!:(response:MsaResponse)=>void;
let current=document;
const controller=createAnalysisExecutionController({getDatasetGeneration:async()=>4,getCurrentAnalysis:()=>current,getCurrentDataset:()=>dataset,
  runMsa:()=>new Promise((resolve)=>{release=resolve;})});
const pending=controller.load(document,dataset);
await Promise.resolve();await Promise.resolve();
current={...document,configRevision:2,definition:{...definition,settings:{...definition.settings,tolerance:20}}};
release(response(req));await pending;
assert.equal(controller.getState().status,"idle","a definition change discards an in-flight result");
controller.dispose();
const patch=patchMsaDocument(document,{sourceDatasetId:"data-1",definition:current.definition},"now");
assert.equal(patch.configRevision,2);
const roundtrip=JSON.parse(JSON.stringify(document));
assert.deepEqual(roundtrip,document);assert.equal("result" in roundtrip,false);
const updated=analysisUpdateValidators.msa.buildNext(document,{analysisId:document.id,analysisKind:"msa",expectedConfigRevision:1,draft:{definition:current.definition}},"now");
assert.equal(updated.configRevision,2);
const created=await analysisCreateAdapters.msa.create(analysisCommandFixtures.msa.create,{
  analysisId:"fixture-msa",name:"Fixture",sourceDatasetId:"dataset-1",createdAt:"now",
  getColumns:async()=>[["DIM1","DOUBLE"]],getColumnDisplayProps:async()=>[],
});
assert.equal(created.analysisKind,"msa");assert.equal(created.presentation.layout,"msa-v1");
const legacyDefinition=structuredClone(definition);
delete legacyDefinition.settings.chartDispersionType;
delete legacyDefinition.settings.calculationMode;
const legacyDocument=createMsaDocument("legacy","Legacy",{sourceDatasetId:"data-1",definition:legacyDefinition});
assert.equal(analysisExecutors.msa.createRequest(legacyDocument,4).definition.settings.chartDispersionType,undefined);
const sdDocument={...document,definition:{...definition,settings:{...definition.settings,chartDispersionType:"range" as const}}};
assert.notEqual(analysisExecutors.msa.fingerprint(sdDocument),analysisExecutors.msa.fingerprint(document));
const gaugeDefinition=createMsaDefinition({name:"Measurement",type:"continuous"});
gaugeDefinition.roles.part={name:"Part",type:"nominal"};gaugeDefinition.roles.operator={name:"Operator",type:"nominal"};
const gaugeDocument=createMsaDocument("gauge","Gauge",{sourceDatasetId:"data-1",definition:gaugeDefinition});
const gaugeRequest=analysisExecutors.msa.createRequest(gaugeDocument,4);
const gaugeResponse={...response(gaugeRequest),model:gaugeDefinition.settings.model,estimator:"boundedREML",dispersion:{chartType:"standardDeviation" as const,average:0,subgroups:[]}};
assert.equal(analysisExecutors.msa.responseMatches(gaugeResponse,gaugeRequest),true);
assert.equal(analysisExecutors.msa.responseMatches({...gaugeResponse,dispersion:{...gaugeResponse.dispersion,chartType:"range"}},gaugeRequest),false);
assert.equal(analysisExecutors.msa.responseMatches({...gaugeResponse,calculationMode:undefined},gaugeRequest),false);
assert.equal(analysisExecutors.msa.responseMatches({...gaugeResponse,model:"main"},gaugeRequest),false);
assert.equal(analysisExecutors.msa.responseMatches({...gaugeResponse,estimator:"averageRange"},gaugeRequest),false);
const embed=resolveReportDependency({kind:"msa",documentId:document.id},{datasets:[dataset],analyses:[document]});
assert.equal(embed.status,"resolved");
const parsed=parseReportMarkdown(`{{sp-embed kind="msa" id="${document.id}"}}`);
assert.ok(JSON.stringify(parsed).includes('"msa"'));
const examples=JSON.parse(readFileSync(new URL("../built-in-skills/sp-msa-analyze/references/examples.json",import.meta.url),"utf8"));
const schema=analysisCommandSchemas.msa.create;
assert.equal(schema.properties?.analysisKind.const,"msa");
const settingsSchema=schema.properties?.draft.properties?.definition.properties?.settings;
assert.deepEqual(settingsSchema?.properties?.chartDispersionType.enum,["range","standardDeviation"]);
assert.equal(settingsSchema?.required?.includes("chartDispersionType"),false,"Legacy MCP definitions remain valid");
assert.deepEqual(settingsSchema?.properties?.calculationMode.enum,["dispersionMethodV1"]);
assert.equal(settingsSchema?.required?.includes("calculationMode"),false);
assert.deepEqual(settingsSchema?.properties?.estimator.enum,["reml","ems","averageRange"]);
for(const example of examples.examples) {
  assert.equal(example.analysisKind,"msa");
  const def=example.draft.definition;
  assert.deepEqual(Object.keys(def.settings).sort(),Object.keys(definition.settings).sort());
  assert.deepEqual(Object.keys(def.roles).sort(),Object.keys(definition.roles).sort());
}
for(const locale of ["en","zh-CN","zh-TW","vi"]){
  const content=JSON.parse(readFileSync(new URL(`../src/i18n/locales/${locale}.json`,import.meta.url),"utf8"));
  const baseline=JSON.parse(readFileSync(new URL("../src/i18n/locales/en.json",import.meta.url),"utf8")).msa;
  const paths=(value:Record<string,unknown>,prefix=""):string[]=>Object.entries(value).flatMap(([key,val])=>val&&typeof val==="object"?paths(val as Record<string,unknown>,`${prefix}${key}.`):[`${prefix}${key}`]);
  assert.deepEqual(paths(content.msa).sort(),paths(baseline).sort(),locale);
}
const reportSource=readFileSync(new URL("../src/components/analysis/renderers/MsaAnalysisReport.tsx",import.meta.url),"utf8");
for(const primitive of ["AnalysisFrame","AnalysisStack","AnalysisText","AnalysisTable","AnalysisButton","AnalysisGraph"])assert.ok(reportSource.includes(`<${primitive}`),primitive);
assert.equal(/<(table|button)\b/.test(reportSource),false);
assert.equal(/DistributionView|FitYByXView/.test(reportSource),false);
console.log("MSA contracts, request identities, stale execution, editor/persistence, report embedding, skill and locale parity passed");
