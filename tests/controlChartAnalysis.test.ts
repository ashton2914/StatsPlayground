import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

import { createApplicationRuntime } from "@/applicationCommands/applicationRuntime";
import type { ApplicationCommand, ApplicationCommandRegistry } from "@/applicationCommands/types";
import { createControlChartDocument, patchControlChartDocument, toControlChartEditor } from "@/components/analysis/adapters/controlChartAnalysisAdapter";
import { analysisExecutors } from "@/components/analysis/analysisExecutors";
import { createAnalysisExecutionController, executeAnalysisWithFence } from "@/components/analysis/useAnalysisExecution";
import { controlChartOption } from "@/components/analysis/renderers/controlChartOptions";
import type { AnalysisDocument } from "@/types/analysis";
import { CONTROL_CHART_TYPES, createControlChartDefinition, type ControlChartDefinition, type ControlChartRequest, type ControlChartResponse } from "@/types/controlChart";
import type { DatasetMeta } from "@/types/data";
import { createImrSettings, isValidImrSettings, SPC_PRESETS, eligibleSpcRules, spcPresets, withControlChartType } from "@/types/controlChart";
import { formatControlChartNumber, createImrEvidence, createControlChartEvidence, groupImrRuleEvidence } from "@/components/analysis/renderers/controlChartDisplay";

const edgeLabels = { value: "Count", center: "Center line", lower: "Lower control limit", upper: "Upper control limit",
  signal: "Signal", edgeCenter: "CL", edgeLower: "LCL", edgeUpper: "UCL" };
const edgeOption = controlChartOption({ code: "np", points: [
  {label:"<lot&1>",rowIds:["7"],value:4,center:2,lower:0,upper:3,count:1,beyondLimits:true,sampleSize:100,sourceCount:4},
  {label:"lot2",rowIds:["8"],value:2,center:2,lower:0,upper:4,count:1,beyondLimits:false,sampleSize:200,sourceCount:2},
] }, edgeLabels);
assert.ok(Array.isArray(edgeOption.series));
const upperLine = edgeOption.series.find((series) => series.name === edgeLabels.upper);
assert.ok(upperLine && "endLabel" in upperLine && upperLine.endLabel?.show,
  "limit lines must identify their right-edge values");
assert.ok(upperLine.endLabel && typeof upperLine.endLabel.formatter === "function");
assert.equal(Reflect.apply(upperLine.endLabel.formatter, undefined, [{ value: 4 }]), "UCL = 4");
assert.ok(edgeOption.tooltip && !Array.isArray(edgeOption.tooltip) && typeof edgeOption.tooltip.formatter === "function");
const hover: unknown = Reflect.apply(edgeOption.tooltip.formatter, undefined, [{ dataIndex: 0 }, "", () => {}]);
assert.equal(typeof hover, "string");
assert.match(String(hover), /&lt;lot&amp;1&gt;/, "source labels must be escaped in HTML tooltips");
assert.match(String(hover), /100/);
assert.match(String(hover), /Upper control limit: 3/);
assert.match(String(hover), /Signal/);

const episodeHits = [
  { rule: "run9", start: 9, end: 17 },
  { rule: "beyond3", start: 34, end: 34 },
  { rule: "run9", start: 1, end: 9 },
  { rule: "trend6", start: 30, end: 35 },
  { rule: "run9", start: 0, end: 8 },
  { rule: "run9", start: 2, end: 8 },
  { rule: "beyond3", start: 35, end: 35 },
  { rule: "run9", start: 19, end: 27 },
  { rule: "twoOfThree2", start: 32, end: 34 },
  { rule: "twoOfThree2", start: 33, end: 35 },
] satisfies NonNullable<ControlChartResponse["imr"]>["hits"];
const originalEpisodeHits = structuredClone(episodeHits);
assert.deepEqual(groupImrRuleEvidence([]), []);
assert.deepEqual(groupImrRuleEvidence(episodeHits), [
  { rule: "beyond3", hitCount: 2, episodes: [
    { start: 34, end: 34, hitCount: 1, endpoints: [34] },
    { start: 35, end: 35, hitCount: 1, endpoints: [35] },
  ] },
  { rule: "run9", hitCount: 5, episodes: [
    { start: 0, end: 17, hitCount: 4, endpoints: [8, 9, 17] },
    { start: 19, end: 27, hitCount: 1, endpoints: [27] },
  ] },
  { rule: "trend6", hitCount: 1, episodes: [
    { start: 30, end: 35, hitCount: 1, endpoints: [35] },
  ] },
  { rule: "twoOfThree2", hitCount: 2, episodes: [
    { start: 32, end: 35, hitCount: 2, endpoints: [34, 35] },
  ] },
], "merge overlapping windows transitively within each rule without merging adjacent points or losing endpoints");
assert.deepEqual(episodeHits, originalEpisodeHits, "presentation grouping must not reorder or mutate raw AI evidence");

const settings = createImrSettings();
assert.deepEqual(spcPresets("xbarR").nelson, SPC_PRESETS.nelson);
assert.deepEqual(spcPresets("xbarS").westernElectric, SPC_PRESETS.westernElectric);
assert.deepEqual(eligibleSpcRules("p"), ["beyond3", "trend6", "alternating14"]);
assert.deepEqual(eligibleSpcRules("cusum"), []);
assert.deepEqual(spcPresets("run").westernElectric, ["run8"]);
const sharedXbar = { ...createControlChartDefinition({ name: "Measurement", type: "continuous" }, "xbarR"),
  spc: { ...settings, rules: SPC_PRESETS.nelson, units: "mm" } };
assert.equal(isValidImrSettings(sharedXbar), true);
assert.equal(isValidImrSettings({ ...sharedXbar, imr: settings }), false, "conflicting settings must be rejected");
assert.equal(isValidImrSettings({ ...sharedXbar, chartType: "p" }), false, "unsupported rules must not be silently accepted");
assert.equal(isValidImrSettings({ ...sharedXbar, spc: { ...sharedXbar.spc, lsl: 0 } }), false,
  "individual specifications must not be reinterpreted as subgroup-mean specifications");
const switched = withControlChartType(sharedXbar, "p");
assert.deepEqual(switched.spc?.rules, ["beyond3", "trend6", "alternating14"]);
assert.equal(switched.spc?.units, "mm");
assert.deepEqual(toControlChartEditor(JSON.parse(JSON.stringify(createControlChartDocument("shared", "Shared",
  { sourceDatasetId: "fixture", definition: sharedXbar }, "now")))).definition, sharedXbar);
assert.deepEqual(settings.rules, ["beyond3"]);
assert.equal(isValidImrSettings({ ...definitionForSettings(), imr: settings }), true);
function definitionForSettings() { return createControlChartDefinition({ name: "Measurement", type: "continuous" }); }
for (const imr of [
  { ...settings, lsl: 2, usl: 1 }, { ...settings, usl: Infinity },
  { ...settings, rules: ["run9", "run9"] }, { ...settings, rules: ["notARule"] },
  { ...settings, units: "x".repeat(257) }, { ...settings, unexpected: true },
]) assert.equal(isValidImrSettings({ ...definitionForSettings(), imr } as ControlChartDefinition), false);
assert.equal(isValidImrSettings({ ...definitionForSettings(), chartType: "run", imr: settings }), false);
assert.ok(SPC_PRESETS.nelson.includes("run9"));
assert.ok(SPC_PRESETS.westernElectric.includes("run8"));
assert.equal(SPC_PRESETS.westernElectric.includes("run9"), false);
assert.equal(formatControlChartNumber(0.01837903225806446, "en"), "0.018379");
assert.equal(formatControlChartNumber(0.01837903225806446, "de"), "0,018379");

const dataset: DatasetMeta = { id:"fixture",name:"Reference",sourcePath:null,sourceType:"manual",rowCount:4,colCount:1,
  generation:4,createdAt:"now",updatedAt:"now" };
const definition=createControlChartDefinition({name:"Measurement",type:"continuous"});
const launchedEwma=createControlChartDefinition({name:"Measurement",type:"continuous"},"ewma");
assert.equal(launchedEwma.chartType,"ewma","menu launch must preserve the selected chart type");
assert.equal(launchedEwma.memory?.method,"ewma");
assert.ok(Number.isNaN(launchedEwma.memory?.targetMean),"historical target must not be invented");
assert.ok(Number.isNaN(launchedEwma.memory?.sigma),"historical sigma must not be invented");
if(launchedEwma.memory?.method==="ewma") assert.equal(launchedEwma.memory.lambda,0.2);
const launchedCusum=createControlChartDefinition({name:"Measurement",type:"continuous"},"cusum");
if(launchedCusum.memory?.method==="cusum") {
  assert.equal(launchedCusum.memory.referenceValue,0.5);
  assert.equal(launchedCusum.memory.decisionInterval,5);
} else assert.fail("CUSUM launch must initialize its required settings");
const ewma = { ...definition, chartType: "ewma", memory: {
  method: "ewma", targetMean: 50, sigma: 2.0539, lambda: 0.3, limitMultiplier: 3,
} } satisfies ControlChartDefinition;
const cusum = { ...definition, chartType: "cusum", memory: {
  method: "cusum", targetMean: 325, sigma: 0.635, referenceValue: 0.5, decisionInterval: 6.6077,
} } satisfies ControlChartDefinition;
const doc=createControlChartDocument("spc-1","Control Chart",{sourceDatasetId:dataset.id,definition},"now");
function response(request: ControlChartRequest): ControlChartResponse {
  const { definition,...identity }=request;
  return { ...identity,chartType:definition.chartType,observations:4,charts:[{code:"individuals",points:[
    {label:"1",rowIds:["1"],value:1,center:2,lower:0,upper:4,count:1,beyondLimits:false},
    {label:"2",rowIds:["2"],value:5,center:2,lower:0,upper:4,count:1,beyondLimits:true},
  ]}],warnings:["phaseI"] };
}
const req=analysisExecutors.controlChart.createRequest(doc,4);
const evidenceResponse = { ...response(req), imr: { mean: 2, averageMr: 1, sigma: 1 / 1.128,
  flaggedPoints: 1, movingRangeSignals: 0, specificationExceedances: 2,
  hits: Array.from({ length: 40 }, () => ({ rule: "beyond3" as const, start: 1, end: 1 })) } };
const evidence = createImrEvidence(evidenceResponse, definition);
assert.equal(evidence.ruleHitCount, 40);
assert.equal(evidence.ruleHits.length, 30);
assert.equal(evidence.ruleHitsTruncated, true);
assert.equal(evidence.context.units, null);
assert.equal(evidence.summary.sigma, 1 / 1.128);
assert.equal("charts" in evidence, false);
assert.equal("sourcePath" in evidence, false);
const sharedEvidence = createControlChartEvidence({ ...response(req), chartType: "xbarR", spc: [
  { code: "xbar", sigma: 0.1, flaggedPoints: 1, rules: ["run9"], warnings: [],
    hits: Array.from({ length: 40 }, () => ({ rule: "run9" as const, start: 0, end: 8 })) },
] }, sharedXbar);
assert.equal(sharedEvidence.chartType, "xbarR");
assert.equal(sharedEvidence.series[0].ruleHitCount, 40);
assert.equal(sharedEvidence.series[0].hits.length, 30);
assert.equal(sharedEvidence.series[0].truncated, true);
assert.equal(sharedEvidence.context.units, "mm");
assert.equal("rowIds" in sharedEvidence.series[0].hits[0], false, "evidence must not expand an unbounded subgroup");
const attributeEvidenceResponse: ControlChartResponse = {
  ...response(req), chartType: "p",
  summary: { subgroupCount: 2, sampleSize: { minimum: 10, maximum: 30, constant: false },
    totalInspected: 40, totalDefective: 4, pooledP: 0.1, totalDefects: null, totalOpportunity: null, validation: [] },
  charts: [{ code: "p", points: [{ label: "lot", rowIds: ["7"], value: 0, center: 0.1,
    lower: 0, upper: 0.38460498941515414, sampleSize: 10, sourceCount: 0,
    standardizedValue: -1.0540925533894598, count: 1, beyondLimits: false }] }],
  spc: [{ code: "p", rules: ["trend6"], sigma: null, flaggedPoints: 1, warnings: [],
    criteria: [{ rule: "trend6", basis: "standardized", windowLength: 6, lower: null, upper: null, available: true }],
    hits: [{ rule: "trend6", start: 0, end: 0 }] }],
};
const attributeEvidence = createControlChartEvidence(attributeEvidenceResponse, sharedXbar);
assert.deepEqual(attributeEvidence.statisticalSummary, attributeEvidenceResponse.summary);
assert.deepEqual(attributeEvidence.series[0].criteria, attributeEvidenceResponse.spc?.[0].criteria);
assert.equal(attributeEvidence.series[0].points?.[0].sampleSize, 10);
assert.equal(attributeEvidence.series[0].hits[0].endPoint?.standardizedValue, -1.0540925533894598);
const largeLabelResponse: ControlChartResponse = {
  ...response(req), chartType: "xbarR",
  charts: [{ code: "xbar", points: Array.from({ length: 20 }, () => ({
    ...response(req).charts[0].points[0], label: "測".repeat(1024 * 1024),
  })) }],
  spc: [{ code: "xbar", sigma: 0.1, flaggedPoints: 20, rules: ["beyond3"], warnings: [],
    hits: Array.from({ length: 30 }, (_, end) => ({ rule: "beyond3", start: end % 20, end: end % 20 })) }],
};
const textBoundedEvidence = createControlChartEvidence(largeLabelResponse, sharedXbar);
assert.equal(textBoundedEvidence.textTruncated, true, "large labels must declare text truncation");
assert.ok(new TextEncoder().encode(JSON.stringify(textBoundedEvidence, null, 2)).length <= 64 * 1024);
assert.deepEqual(textBoundedEvidence.identity, sharedEvidence.identity, "never truncate the stale-fence identity");
assert.throws(() => createControlChartEvidence({
  ...largeLabelResponse, requestFingerprint: "x".repeat(128 * 1024),
}, sharedXbar), /evidence.*64 KiB/i, "oversize exact identities must fail explicitly, not be copied partially");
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
for (const definition of [ewma, cusum]) {
  const document = createControlChartDocument("memory-1", "Historical monitoring", { sourceDatasetId: dataset.id, definition }, "now");
  let latest = document;
  let resolve!: (value: ControlChartResponse) => void;
  const execution = createAnalysisExecutionController({
    getDatasetGeneration: async () => 4, getCurrentAnalysis: () => latest,
    runControlChart: async () => new Promise((done) => { resolve = done; }),
  });
  const pending = execution.load(document, dataset);
  await Promise.resolve(); await Promise.resolve();
  latest = { ...document, definition: { ...definition, memory: { ...definition.memory, sigma: 9 } } };
  resolve(response(analysisExecutors.controlChart.createRequest(document, 4)));
  await pending;
  assert.equal(execution.getState().status, "idle", "historical-parameter edits must fence an in-flight result");
  execution.dispose();
  assert.deepEqual(toControlChartEditor(JSON.parse(JSON.stringify(document))).definition, definition);
}
assert.deepEqual(toControlChartEditor(JSON.parse(JSON.stringify(doc))),{sourceDatasetId:dataset.id,definition});
assert.equal(patchControlChartDocument(doc,{sourceDatasetId:dataset.id,definition:{...definition,chartType:"run"}},"later").configRevision,2);
const source=readFileSync(new URL("../src/components/analysis/renderers/ControlChartAnalysisResults.tsx",import.meta.url),"utf8");
for (const tag of ["AnalysisShell","AnalysisStack","AnalysisFrame","AnalysisGraph","AnalysisTable","AnalysisButton","AnalysisText"]) assert.ok(source.includes(`<${tag}`),tag);
assert.equal(/<(table|button)\b/.test(source),false);
assert.equal(/<MsaAnalysisReport|<DistributionReport/.test(source),false);
const option=controlChartOption(response(req).charts[0],{value:"Value",center:"CL",lower:"LCL",upper:"UCL",signal:"Signal"});
const imrChartOptions = { locale: "en", legend: true, selected: { CL: false }, navigator: false,
  xLabel: "Order", yLabel: "Diameter (mm)", signalIndices: new Set([0]), lsl: -1, usl: 6,
  lslLabel: "LSL", uslLabel: "USL" };
const labels = { value: "Value", center: "CL", lower: "LCL", upper: "UCL", signal: "SPC" };
const imrOption = controlChartOption(response(req).charts[0], labels, imrChartOptions);
assert.equal((imrOption.dataZoom as unknown[]).length, 1, "slider hidden but inside zoom retained");
assert.equal((controlChartOption(response(req).charts[0], labels, {...imrChartOptions, navigator:true}).dataZoom as unknown[]).length, 2);
const imrSeries = imrOption.series as {name:string;data:(number|null)[];lineStyle?:{type:string}}[];
assert.deepEqual(imrSeries[imrSeries.length - 1]?.data,[1,null],"supplementary backend endpoints, not beyondLimits flags, drive Individuals markers");
assert.equal(imrSeries.find((s)=>s.name==="LSL")?.lineStyle?.type,"dotted");
const mrOption=controlChartOption({...response(req).charts[0],code:"movingRange"},labels,{...imrChartOptions,legend:false});
assert.equal((mrOption.series as {name:string}[]).some((s)=>s.name==="LSL" || s.name==="USL"),false);
assert.equal((mrOption.legend as {show:boolean}).show,false);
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
const enhancedDefinition = {...definition,imr:{...settings,rules:SPC_PRESETS.nelson,units:"mm",lsl:0,usl:10}};
for (const definition of [ewma,cusum,enhancedDefinition,sharedXbar]) {
  const direct=scenario(),remote=scenario();
  for (const command of [
    {type:"analysis.create",input:{analysisKind:"controlChart",sourceDatasetId:dataset.id,draft:{definition}}},
    {type:"analysis.run",input:{analysisId:"spc-1"}},
  ] satisfies ApplicationCommand<ApplicationCommandRegistry>[]) {
    const local=await direct.runtime.execute(structuredClone(command),{kind:"ui"});
    const external=await remote.runtime.execute(structuredClone(command),{kind:"mcp",sessionId:"test"});
    assert.deepEqual(external.data,local.data);
  }
  assert.deepEqual(remote.requests,direct.requests);
  assert.deepEqual(remote.requests[0].definition,definition);
  assert.deepEqual(JSON.parse(JSON.stringify(remote.documents())),direct.documents());
  await direct.runtime.shutdown(); await remote.runtime.shutdown();
}
const commands: ApplicationCommand<ApplicationCommandRegistry>[]=[
  {type:"analysis.create",input:{analysisKind:"controlChart",sourceDatasetId:dataset.id,draft:{name:"Reference SPC",definition}}},
  {type:"analysis.run",input:{analysisId:"spc-1"}},
  {type:"analysis.update",input:{analysisId:"spc-1",analysisKind:"controlChart",expectedConfigRevision:1,draft:{definition:{...definition,chartType:"run"}}}},
  {type:"analysis.run",input:{analysisId:"spc-1"}},
  {type:"analysis.update",input:{analysisId:"spc-1",analysisKind:"controlChart",expectedConfigRevision:2,draft:{definition:ewma}}},
  {type:"analysis.run",input:{analysisId:"spc-1"}},
  {type:"analysis.update",input:{analysisId:"spc-1",analysisKind:"controlChart",expectedConfigRevision:3,draft:{
    definition:{...ewma,memory:{...ewma.memory,sigma:3}}}}},
  {type:"analysis.run",input:{analysisId:"spc-1"}},
  {type:"analysis.update",input:{analysisId:"spc-1",analysisKind:"controlChart",expectedConfigRevision:4,draft:{definition:cusum}}},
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
assert.deepEqual(mcp.requests[2].definition,ewma);
assert.equal(mcp.requests[3].configRevision,4);
assert.notEqual(mcp.requests[2].requestFingerprint,mcp.requests[3].requestFingerprint);
assert.deepEqual(mcp.requests[4].definition,cusum);
assert.deepEqual(JSON.parse(JSON.stringify(mcp.documents())),ui.documents());
assert.equal("result" in mcp.documents()[0],false);
for (const bad of [
  {...definition,chartType:"ewma" as const},
  {...ewma,memory:{...ewma.memory,sigma:0}},
  {...ewma,memory:{...ewma.memory,lambda:1.01}},
  {...ewma,memory:{...ewma.memory,targetMean:Infinity}},
  {...ewma,memory:{...ewma.memory,unexpected:1}},
  {...cusum,memory:{...cusum.memory,referenceValue:0}},
  {...cusum,memory:{...cusum.memory,decisionInterval:-1}},
  {...ewma,chartType:"cusum" as const},
  {...ewma,chartType:"imr" as const},
  {...ewma,subgroup:{name:"Group",type:"nominal" as const}},
  {...cusum,sampleSizeColumn:{name:"Size",type:"continuous" as const}},
]) {
  for (const [scenario, origin] of [
    [ui,{kind:"ui"}], [mcp,{kind:"mcp",sessionId:"test"}],
  ] as const) {
    await assert.rejects(scenario.runtime.execute({type:"analysis.create",input:{
      analysisKind:"controlChart",sourceDatasetId:dataset.id,draft:{definition:bad},
    }},origin),/historical target mean/i);
    await assert.rejects(scenario.runtime.execute({type:"analysis.update",input:{
      analysisKind:"controlChart",analysisId:"spc-1",expectedConfigRevision:5,draft:{definition:bad},
    }},origin),/historical target mean/i);
    assert.equal(scenario.documents().length,1,"invalid settings must not create a document");
    assert.equal(scenario.documents()[0].configRevision,5,"invalid settings must not mutate saved inputs");
  }
}
await ui.runtime.shutdown(); await mcp.runtime.shutdown();
console.log("Control-chart request fences, persistence, rendering, locales and UI/MCP command parity passed");
