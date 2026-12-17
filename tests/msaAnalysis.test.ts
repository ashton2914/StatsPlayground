import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

import { analysisCommandFixtures, analysisCommandSchemas, analysisCreateAdapters, analysisUpdateValidators } from "../src/applicationCommands/analysisCommands";
import { createMsaDocument, patchMsaDocument, toMsaEditor } from "../src/components/analysis/adapters/msaAnalysisAdapter";
import { analysisExecutors } from "../src/components/analysis/analysisExecutors";
import { describeAnalysisDocument } from "../src/components/analysis/analysisEditorRegistry";
import { createMsaChartPresentationPatch } from "../src/components/analysis/analysisGraphPolicies";
import { biasOption, comparisonOption, componentOption, gaugePatternOption, histogramOption, stabilityOption, subgroupOption } from "../src/components/analysis/renderers/msaChartOptions";
import { init as initChart } from "echarts";
import { createAnalysisExecutionController, executeAnalysisWithFence } from "../src/components/analysis/useAnalysisExecution";
import { resolveReportDependency } from "../src/components/report/ReportEmbed";
import { parseReportMarkdown } from "../src/utils/reportParser";
import { createMsaDefinition, withMsaMethod, withMsaDispersion, type MsaRequest, type MsaResponse, type MsaChartSubgroup } from "../src/types/msa";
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
const criteriaDefinition = structuredClone(definition);
criteriaDefinition.settings.typeICriteria = {conditionalMinimum:0.8,passMinimum:1.5};
const criteriaDocument = createMsaDocument(document.id,document.name,{sourceDatasetId:"data-1",definition:criteriaDefinition},"later");
assert.notEqual(analysisExecutors.msa.fingerprint(criteriaDocument),analysisExecutors.msa.fingerprint(document));
assert.deepEqual(toMsaEditor(JSON.parse(JSON.stringify(criteriaDocument))).definition.settings.typeICriteria,criteriaDefinition.settings.typeICriteria);
assert.equal(withMsaMethod(criteriaDefinition,"grr").settings.typeICriteria,undefined);
const updated=analysisUpdateValidators.msa.buildNext(document,{analysisId:document.id,analysisKind:"msa",expectedConfigRevision:1,draft:{definition:current.definition}},"now");
assert.equal(updated.configRevision,2);
const created=await analysisCreateAdapters.msa.create(analysisCommandFixtures.msa.create,{
  analysisId:"fixture-msa",name:"Fixture",sourceDatasetId:"dataset-1",createdAt:"now",
  getColumns:async()=>[["DIM1","DOUBLE"]],getColumnDisplayProps:async()=>[],
});
assert.equal(created.analysisKind,"msa");assert.equal(created.presentation.layout,"msa-v1");
const gaugeLauncherDocument = createMsaDocument("variability", "Variable gauge", { sourceDatasetId: "data-1", definition, launcher: "variabilityGauge" });
assert.equal(toMsaEditor(JSON.parse(JSON.stringify(gaugeLauncherDocument))).launcher, "variabilityGauge");
assert.equal(analysisExecutors.msa.fingerprint(gaugeLauncherDocument), analysisExecutors.msa.fingerprint({ ...gaugeLauncherDocument, presentation: { schemaVersion: 1, layout: "msa-v1" } }));
const keptLauncher = createMsaChartPresentationPatch(gaugeLauncherDocument, { section: "pattern" }, "later");
assert.equal(keptLauncher.patch.presentation?.layout === "msa-v1" && keptLauncher.patch.presentation.launcher, "variabilityGauge");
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
assert.deepEqual(settingsSchema?.properties?.calculationMode.enum,["dispersionMethodV1","jmpMethodV1"]);
assert.equal(settingsSchema?.required?.includes("calculationMode"),false);
assert.deepEqual(settingsSchema?.properties?.estimator.enum,["reml","ems","averageRange","auto"]);
const empReportSettingsSchema = settingsSchema?.properties?.empReports;
assert.equal(empReportSettingsSchema?.additionalProperties, false, "EMP report settings must use a strict optional schema");
assert.equal(empReportSettingsSchema?.properties?.schemaVersion.const, 1);
assert.equal(settingsSchema?.required?.includes("empReports"), false, "Old MSA definitions must not require advanced settings");
const shiftSchema = empReportSettingsSchema?.properties?.shiftProfile;
assert.equal(shiftSchema?.additionalProperties, false, "Profiler settings require a strict versioned contract");
assert.equal(shiftSchema?.properties?.schemaVersion.const, 1);
assert.equal(shiftSchema?.properties?.rules.additionalProperties, false);
for (let rule = 1; rule <= 8; rule++) {
  assert.equal(shiftSchema?.properties?.rules.properties?.[`rule${rule}`]?.properties?.enabled.type, "boolean");
}
assert.equal(empReportSettingsSchema?.required?.includes("shiftProfile"), false, "Older EMP settings do not require a profiler");
const empReportPresentationSchema = schema.properties?.draft.properties?.presentation.properties?.charts.properties?.emp;
assert.equal(empReportPresentationSchema?.additionalProperties, false, "EMP display options must be validated independently of statistical settings");
assert.equal(empReportPresentationSchema?.properties?.aiagLabels.type, "boolean");
assert.equal(empReportPresentationSchema?.properties?.discriminationRatio.type, "boolean");
const diagnosticPresentationSchema = schema.properties?.draft.properties?.presentation.properties?.charts.properties?.diagnostics;
const linearitySchema = schema.properties?.draft.properties?.presentation.properties?.charts.properties?.linearity;
assert.equal(linearitySchema?.additionalProperties, false, "Linearity presentation is strict and separate from statistical inputs");
for (const option of ["rawObservations", "fit", "confidenceCurves", "overallMeanBias", "averageBias"]) {
  assert.equal(linearitySchema?.properties?.[option]?.type, "boolean");
}
const comparisonsSchema = schema.properties?.draft.properties?.presentation.properties?.charts.properties?.comparisons;
assert.equal(comparisonsSchema?.additionalProperties, false, "Comparison presentation must be strict and optional");
assert.deepEqual(comparisonsSchema?.properties?.style.enum, ["points", "needles", "connected"]);
for (const option of ["centerLine", "limits", "shading"]) assert.equal(comparisonsSchema?.properties?.[option]?.type, "boolean");
const comparisonData = {
  factor:"operator" as const, method:"mean" as const, alpha:0.05, denominatorDf:12, center:10,
  criticalMethod:"studentT" as const, calibrationSamples:0, unavailableReason:null,
  groups:[{level:"A",value:12,lower:9,upper:11,decision:"above" as const}],
};
const comparisonChart = JSON.parse(JSON.stringify(comparisonOption(comparisonData, {style:"needles",shading:true}, (key) => key)));
assert.equal(comparisonChart.series[0].type, "scatter");
const narrowComparison = initChart(null, undefined, { renderer:"svg", ssr:true, width:420, height:400 });
try {
  narrowComparison.setOption(comparisonOption(comparisonData, {}, (key) => key));
  narrowComparison.renderToSVGString();
  const labels = narrowComparison.getZr().storage.getDisplayList().filter((element) =>
    element.type === "tspan" && ["centerLine","lower","upper"].includes(element.style.text));
  assert.equal(labels.length,3,"Every comparison reference line must have a rendered label");
  for (const element of labels) {
    const bounds = element.getBoundingRect().clone();
    if (element.transform) bounds.applyTransform(element.transform);
    assert.ok(bounds.x >= 0 && bounds.x + bounds.width <= 420,
      `Comparison label ${element.style.text} must remain inside a narrow chart: ${bounds.x + bounds.width}`);
  }
} finally {
  narrowComparison.dispose();
}
assert.equal(comparisonChart.series[0].markArea.data[0][0].yAxis, 9);
assert.ok(comparisonChart.yAxis.min < 9 && comparisonChart.yAxis.max > 12,
  "ANOM axes must include both decision limits, not only observed statistics");
assert.ok(comparisonChart.series[0].markLine.data.some((line: unknown) => Array.isArray(line)
  && line[0].coord[1] === 10 && line[1].coord[1] === 12), "Needles connect each actual value to its comparison center");
const hiddenComparisonChart = JSON.parse(JSON.stringify(comparisonOption(comparisonData, {style:"connected",limits:false,centerLine:false,shading:true}, (key) => key)));
assert.equal(hiddenComparisonChart.series[0].type, "line");
assert.equal(hiddenComparisonChart.series[0].markLine, undefined);
assert.equal(hiddenComparisonChart.series[0].markArea, undefined, "Shading cannot imply decision limits after limits are hidden");
assert.equal(diagnosticPresentationSchema?.additionalProperties, false);
for (const option of ["centerLine","connectPoints","limits","limitLabels","shading","separators","rawObservations"]) {
  assert.equal(diagnosticPresentationSchema?.properties?.[option]?.type, "boolean");
}
const empDefinition = withMsaMethod(gaugeDefinition, "emp");
const advancedEmpDefinition = {
  ...empDefinition,
  settings: {
    ...empDefinition.settings,
    empReports: {
      schemaVersion: 1 as const, alpha: 0.05, includeInteractionsInReproducibility: true,
      measurementIncrement: 0.1, lowerTolerance: null, upperTolerance: null,
    },
  },
};
assert.equal(withMsaMethod(advancedEmpDefinition, "grr").settings.empReports, undefined, "Explicitly leaving EMP must remove its incompatible settings");
assert.equal(withMsaMethod(advancedEmpDefinition, "typeI").settings.empReports, undefined);
assert.deepEqual(withMsaMethod(advancedEmpDefinition, "emp").settings.empReports, advancedEmpDefinition.settings.empReports);
const standardEmp = { ...empDefinition, roles: { ...empDefinition.roles, reference: { name: "Standard", type: "continuous" as const } } };
assert.deepEqual(withMsaMethod(standardEmp, "emp").roles.reference, standardEmp.roles.reference, "EMP model edits retain its auxiliary Standard");
assert.deepEqual(withMsaDispersion(withMsaMethod(standardEmp, "emp"), "range").roles.reference, standardEmp.roles.reference);
assert.equal(withMsaMethod(standardEmp, "grr").roles.reference, null, "Leaving EMP clears unused Standard");
const empDocument = createMsaDocument("emp", "EMP", { sourceDatasetId: "data-1", definition: empDefinition });
assert.deepEqual(describeAnalysisDocument(empDocument, dataset, (key) => key)[0],
  { key: "study", label: "msa.methodLabel", value: "msa.methods.emp" }, "EMP must not be mislabeled as GR&R in the shared summary");
const empRequest = analysisExecutors.msa.createRequest(empDocument, 4);
const { definition: empInputs, ...empIdentity } = empRequest;
const empResponse: MsaResponse = {
  ...gaugeResponse, ...empIdentity,
  method: "emp", calculationMode: empInputs.settings.calculationMode, estimator: "balancedEMS",
  emp: { basis: "varianceComponents", testRetestError: 1, probableError: 0.67449, degreesOfFreedom: 4,
    intraclassNoBias: 0.8, intraclassWithBias: 0.6, intraclassWithInteraction: 0.5,
    biasImpact: 0.2, biasInteractionImpact: 0.3, potentialClass: 1, currentClass: 2 },
};
assert.equal(analysisExecutors.msa.responseMatches(empResponse, empRequest), true);
assert.equal(analysisExecutors.msa.responseMatches({ ...empResponse, method: "grr" }, empRequest), false);
assert.equal(analysisExecutors.msa.responseMatches({ ...empResponse, emp: undefined }, empRequest), false);
assert.notEqual(analysisExecutors.msa.fingerprint(empDocument), analysisExecutors.msa.fingerprint(gaugeDocument));
assert.equal(withMsaDispersion(withMsaMethod(gaugeDefinition, "grr"), "range").settings.estimator, "reml");
const explicitAverageRange = withMsaMethod(gaugeDefinition, "grr");
explicitAverageRange.settings.estimator = "averageRange";
assert.equal(withMsaDispersion(withMsaMethod(explicitAverageRange, "grr"), "standardDeviation").settings.estimator, "averageRange");
assert.equal(withMsaMethod({ ...explicitAverageRange, settings: { ...explicitAverageRange.settings, model: "nested" } }, "grr").settings.estimator, "reml");
assert.deepEqual(JSON.parse(JSON.stringify(empDocument)).definition, empDefinition);
for(const example of examples.examples) {
  assert.equal(example.analysisKind,"msa");
  const def=example.draft.definition;
  assert.deepEqual(Object.keys(def.settings).filter((key) => !["method", "empReports"].includes(key)).sort(),Object.keys(definition.settings).sort());
  if (def.settings.empReports) {
    assert.equal(def.settings.method, "emp");
    assert.equal(def.settings.empReports.schemaVersion, 1);
    assert.equal(def.settings.empReports.measurementIncrement, 0.1);
  }
  assert.deepEqual(Object.keys(def.roles).sort(),Object.keys(definition.roles).sort());
}
for(const locale of ["en","zh-CN","zh-TW","vi"]){
  const content=JSON.parse(readFileSync(new URL(`../src/i18n/locales/${locale}.json`,import.meta.url),"utf8"));
  const baseline=JSON.parse(readFileSync(new URL("../src/i18n/locales/en.json",import.meta.url),"utf8")).msa;
  const paths=(value:Record<string,unknown>,prefix=""):string[]=>Object.entries(value).flatMap(([key,val])=>val&&typeof val==="object"?paths(val as Record<string,unknown>,`${prefix}${key}.`):[`${prefix}${key}`]);
  assert.deepEqual(paths(content.msa).sort(),paths(baseline).sort(),locale);
  const strings = (value: unknown): string[] => typeof value === "string" ? [value]
    : value && typeof value === "object" ? Object.values(value).flatMap(strings) : [];
  assert.equal(strings(content).some((text) => /jmp/i.test(text)), false, `${locale} app copy must remain vendor-neutral`);
}
const reportSource=readFileSync(new URL("../src/components/analysis/renderers/MsaAnalysisReport.tsx",import.meta.url),"utf8");
for(const primitive of ["AnalysisFrame","AnalysisStack","AnalysisText","AnalysisTable","AnalysisButton","AnalysisGraph"])assert.ok(reportSource.includes(`<${primitive}`),primitive);
assert.equal(/<(table|button)\b/.test(reportSource),false);
assert.equal(/DistributionView|FitYByXView/.test(reportSource),false);
const profilerSource=readFileSync(new URL("../src/components/analysis/renderers/MsaEmpShiftProfiler.tsx",import.meta.url),"utf8");
for(const primitive of ["AnalysisFrame","AnalysisStack","AnalysisText","AnalysisTable","AnalysisButton","AnalysisGraph"])
  assert.ok(profilerSource.includes(`<${primitive}`),`EMP profiler ${primitive}`);
assert.equal(/<(table|button)\b/.test(profilerSource),false);
const presentationChange=createMsaChartPresentationPatch(document,{section:"diagnostics",percentage:"studyPercent",facet:"A/B",operator:"rater",diagnostics:{rawObservations:true,limits:false},comparisons:{style:"connected",shading:true}},"later");
assert.equal(presentationChange.statisticalInputsChanged,false);
assert.equal(presentationChange.patch.definition,undefined);
assert.equal(presentationChange.patch.configRevision,undefined);
const presented=analysisUpdateValidators.msa.buildNext(document,{analysisId:document.id,analysisKind:"msa",expectedConfigRevision:document.configRevision,
  draft:{definition:document.definition,presentation:presentationChange.patch.presentation as typeof document.presentation}},"later");
assert.equal(presented.configRevision,document.configRevision,"Chart choices must not change statistical revision");
assert.equal(analysisExecutors.msa.fingerprint(presented),analysisExecutors.msa.fingerprint(document));
assert.deepEqual(JSON.parse(JSON.stringify(presented)).presentation.charts,{section:"diagnostics",percentage:"studyPercent",facet:"A/B",operator:"rater",diagnostics:{rawObservations:true,limits:false},comparisons:{style:"connected",shading:true}});

const subgroup=(id:string,partId:string,seriesId:string,mean:number):MsaChartSubgroup=>({
  id,partId,seriesId,operator:seriesId,part:partId,third:null,count:2,mean,range:2,standardDeviation:1.414,
  observations:[{rowId:`${id}-1`,value:mean-1},{rowId:`${id}-2`,value:mean+1}],
});
const pattern=gaugePatternOption([subgroup("ap","p","a",0),subgroup("aq","q","a",2),subgroup("bq","q","b",4)],false,true,true,(k)=>k);
const patternSeries=pattern.series as {type:string;connectNulls:boolean;data:{value:(number|null)[]}[]}[];
assert.equal(patternSeries[1].data[0].value[1],null,"Absent cells are gaps, not invented means or zeros");
assert.equal(patternSeries[0].data[0].value[1],0,"Genuine zero means must survive");
assert.equal(patternSeries.every((s)=>s.connectNulls===false),true);
const nested=gaugePatternOption([subgroup("ap","[a,p]","a",0),subgroup("bp","[b,p]","b",4)],true,true,false,(k)=>k);
assert.equal((nested.series as {type:string}[]).every((s)=>s.type==="scatter"),true);
const diagnosticGroups = [subgroup("ap","p","a",0),subgroup("aq","q","a",2),subgroup("bp","p","b",4)];
const diagnosticLimits = { center: 2, lower: -1, upper: 5 };
const hiddenDiagnostics = subgroupOption(diagnosticGroups, "mean", diagnosticLimits, (key) => key, 2, {
  centerLine:false, connectPoints:false, limits:false, limitLabels:false, shading:true,
});
const hiddenSeries = hiddenDiagnostics.series as { type:string; markLine?:{data:unknown[]};markArea?:unknown }[];
assert.equal(hiddenSeries[0].type, "scatter", "Diagnostic points must not remain connected when disabled");
assert.equal(hiddenSeries[0].markLine, undefined, "Hiding center/limits must remove their marks");
assert.equal(hiddenSeries[0].markArea, undefined, "Hidden limits must not leave a valid-looking shaded band");
const fullDiagnostics = subgroupOption(diagnosticGroups, "mean", diagnosticLimits, (key) => key, 2, {
  centerLine:true,connectPoints:true,limits:true,limitLabels:false,shading:true,separators:true,rawObservations:true,
});
const fullSeries = fullDiagnostics.series as { id:string;markLine?:{label:{show:boolean};data:{xAxis?:number}[]};markArea?:unknown;data:{name:string;value:number[]}[] }[];
assert.equal(fullSeries[0].markLine?.label.show,false);
assert.deepEqual(fullSeries[0].markLine?.data.filter((mark) => mark.xAxis != null).map((mark) => mark.xAxis), [1.5]);
assert.ok(fullSeries[0].markArea, "Eligible limits may shade the decision interval");
const rawDiagnostic = fullSeries.find((series) => series.id === "raw-observations");
assert.deepEqual(rawDiagnostic?.data.map((point) => point.value), [[0,-1],[0,1],[1,1],[1,3],[2,3],[2,5]]);
assert.ok(rawDiagnostic?.data[4].name.includes("bp-1"), "Raw points retain row/subgroup association");
const noLimits = subgroupOption(diagnosticGroups, "range", null, (key) => key, 2, {
  limits:true,shading:true,rawObservations:true,
});
const noLimitsSeries = noLimits.series as {id:string;markLine?:{data:{yAxis:number}[]};markArea?:unknown}[];
assert.deepEqual(noLimitsSeries[0].markLine?.data.map((mark) => mark.yAxis), [2]);
assert.equal(noLimitsSeries[0].markArea, undefined);
assert.equal(noLimitsSeries.some((series) => series.id === "raw-observations"), false, "Raw measurements belong only on the Average chart");
const composed={...response(req),components:["repeatability","reproducibility","partVariation","gaugeRR","totalVariation"].map((source,i)=>({
  source,variance:i,standardDeviation:i,studyVariation:i,contributionPercent:[0,20,80,20,100][i],studyPercent:[0,44.7,89.4,44.7,100][i],tolerancePercent:null,boundary:i===0,
}))};
assert.deepEqual((componentOption(composed,"contributionPercent",(k)=>k).series as {data:number[]}[])[0].data,[0,20,80]);
assert.deepEqual((componentOption(composed,"studyPercent",(k)=>k).series as {data:number[]}[])[0].data,[0,44.7,89.4]);
const biasResult={...response(req),points:[10,2,1].map((x)=>({rowId:String(x),x,y:x,group:"bias",fitted:x+3,lower:x+2,upper:x+4}))};
const bias=biasOption(biasResult,(k)=>k);
const biasSeries=bias.series as {data:number[][];markLine?:{data:{yAxis:number}[]}}[];
assert.equal(biasSeries[0].markLine!.data[0].yAxis,0,"The bias reference is zero, not the fitted intercept");
assert.deepEqual(biasSeries[1].data,[[1,4],[2,5],[10,13]],"Regressions sort numeric reference coordinates, never lexically");
const ordered=stabilityOption(biasResult.points,null,true,(k)=>k);
assert.equal((ordered.series as {type:string}[])[0].type,"scatter","Descriptive excluded series cannot connect gaps");
const histResult={...response(req),charts:{gauge:null,confusion:[],stability:null,histogram:{bins:[{lower:10,upper:11,count:1},{lower:11,upper:12,count:2}],mean:11,reference:10}}};
const hist=histogramOption(histResult,(k)=>k);
const histSeries=hist.series as {clip:boolean;encode?:unknown;data:number[][]}[];
assert.equal(histSeries[0].clip,true);
assert.equal(histSeries[0].encode,undefined);
assert.deepEqual(histSeries[0].data,[[10,1,11],[11,2,12]],"Histogram uses backend boundaries/counts verbatim");
assert.equal((hist.xAxis as {max:number}).max,12,"Custom histogram must include the last upper edge in the axis");
console.log("MSA contracts, request identities, stale execution, editor/persistence, report embedding, skill and locale parity passed");
