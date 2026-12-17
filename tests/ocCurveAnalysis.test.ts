import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { init, type LineSeriesOption } from "echarts";

import { createApplicationRuntime } from "@/applicationCommands/applicationRuntime";
import { createOcCurveDocument, patchOcCurveDocument, toOcCurveEditor } from "@/components/analysis/adapters/ocCurveAnalysisAdapter";
import { analysisExecutors } from "@/components/analysis/analysisExecutors";
import { analysisReportPolicies } from "@/components/analysis/analysisReportPolicies";
import { createAnalysisExecutionController } from "@/components/analysis/useAnalysisExecution";
import { formatOcProbability, formatOcQuality, ocCurveOption, ocPlanColor, ocPlanColors } from "@/components/analysis/renderers/ocCurveOptions";
import type { AnalysisDocument } from "@/types/analysis";
import type { DatasetMeta } from "@/types/data";
import { createOcCurveDefinition, isOcCurveDefinition, type OcCurveResponse } from "@/types/ocCurve";
import type { ReportItem } from "@/types/report";
import { extractReportDependencies, formatReportEmbed, parseReportMarkdown } from "@/utils/reportParser";
import { ocDefinition, ocDocument, ocResponse, ocScenarioDocument, ocScenarioResponse } from "./ocCurveFixtures";

const definition = createOcCurveDefinition();
assert.ok(analysisReportPolicies.ocCurve, "OC report embedding must be registered");
assert.ok(isOcCurveDefinition(definition));
const finiteBoundary = { ...definition, model: { type: "hypergeometric" as const, lotSize: 10_000 },
  plotRange: { lowerPercent: 0.07, upperPercent: 0.075 } };
assert.ok(isOcCurveDefinition(finiteBoundary), "exact D=7 must remain attainable");
assert.equal(isOcCurveDefinition({ ...finiteBoundary,
  plotRange: { lowerPercent: 0.07000000000001, upperPercent: 0.075 } }), false);
for (const bad of [
  { ...definition, result: {} },
  { ...definition, model: { type: "binomial", lotSize: 1_000 } },
  { ...definition, plans: [] },
  { ...definition, plans: [{ ...definition.plans[0], sampleSize: 10_001 }] },
  { ...definition, evaluationPoints: [{ kind: "lotCount", value: 1 }] },
  { ...definition, riskPoints: { aql: { kind: "fraction", value: 0.1 }, ltpd: { kind: "fraction", value: 0.05 }, alphaTarget: null, betaTarget: null } },
]) assert.equal(isOcCurveDefinition(bad), false, JSON.stringify(bad));

const dataset: DatasetMeta = { id: "empty", name: "Context only", sourcePath: null, sourceType: "manual",
  rowCount: 0, colCount: 0, generation: 4, createdAt: "now", updatedAt: "now" };
const doc = createOcCurveDocument("oc-1", "OC comparison", { sourceDatasetId: dataset.id, definition }, "now");
assert.equal(patchOcCurveDocument(doc, toOcCurveEditor(doc), "later").configRevision, 1);
const edited = { ...definition, plotRange: { lowerPercent: 0, upperPercent: 20 } };
assert.equal(patchOcCurveDocument(doc, { sourceDatasetId: dataset.id, definition: edited }, "later").configRevision, 2);
const request = analysisExecutors.ocCurve.createRequest(doc, 4);
const { definition: _definition, ...identity } = request;
const response: OcCurveResponse = { ...identity, result: { plans: [{
  planId: "plan-1", sampleSize: 50, acceptanceNumber: 1, rejectionNumber: 2,
  curve: [{ fractionNonconforming: 0, lotNonconforming: null,
    acceptance: { value: 1, logValue: 0, underflowed: false },
    rejection: { value: 0, logValue: null, underflowed: false } }],
  evaluations: [], risks: null,
}], comparison: {
  leastInspectionPlanIds: ["plan-1"], lowestProducerRiskPlanIds: [], lowestConsumerRiskPlanIds: [],
  plansMeetingTargets: null, recommendedPlanIds: null,
  inspectionProtectionTradeoffPlans: null, producerConsumerTradeoffPlans: null,
  inspectionProtectionTradeoff: false, producerConsumerTradeoff: false,
} } };
assert.equal(analysisExecutors.ocCurve.responseMatches(response, request), true);
for (const scenario of ["default", "comparison", "noTargets", "noMatch", "oneTarget", "noRisks", "finite"] as const) {
  const candidateRequest = analysisExecutors.ocCurve.createRequest(ocScenarioDocument(scenario), 4);
  const candidateResponse = ocScenarioResponse(candidateRequest, scenario);
  assert.equal(analysisExecutors.ocCurve.responseMatches(candidateResponse, candidateRequest), true, scenario);
}
const comparisonRequest = analysisExecutors.ocCurve.createRequest(ocScenarioDocument("comparison"), 4);
const comparisonResponse = ocScenarioResponse(comparisonRequest, "comparison");
for (const invalid of [
  { recommendedPlanIds: ["unknown"] },
  { recommendedPlanIds: ["b", "b"] },
  { recommendedPlanIds: ["a"] },
  { recommendedPlanIds: null },
  { inspectionProtectionTradeoffPlans: ["a", "unknown"] },
  { inspectionProtectionTradeoffPlans: ["a", "a"] },
  { inspectionProtectionTradeoffPlans: ["a"] },
  { inspectionProtectionTradeoffPlans: null },
  { producerConsumerTradeoffPlans: ["a", "b", "c"] },
]) {
  assert.equal(analysisExecutors.ocCurve.responseMatches({
    ...comparisonResponse, result: { ...comparisonResponse.result,
      comparison: { ...comparisonResponse.result.comparison, ...invalid } },
  }, comparisonRequest), false, JSON.stringify(invalid));
}
assert.equal(analysisExecutors.ocCurve.responseMatches({
  ...response, result: { ...response.result, comparison: { ...response.result.comparison, recommendedPlanIds: [] } },
}, request), false, "missing targets cannot become a failed recommendation");
assert.equal(analysisExecutors.ocCurve.responseMatches({ ...response,
  result: { ...response.result, plans: [] } }, request), false, "incomplete result must not paint");
assert.equal(analysisExecutors.ocCurve.responseMatches({ ...response,
  result: { ...response.result, plans: [{ ...response.result.plans[0], planId: "different-plan" }] } }, request),
false, "result plan identity must match the request");
for (const key of ["analysisKind", "analysisId", "datasetId", "generation", "configRevision", "requestFingerprint"] as const) {
  assert.equal(analysisExecutors.ocCurve.responseMatches({
    ...response, [key]: typeof request[key] === "number" ? 999 : "wrong",
  } as OcCurveResponse, request), false, key);
}
for (const change of ["revision", "definition", "datasetVersion", "datasetGeneration", "document", "cancel"] as const) {
  let release!: (response: OcCurveResponse) => void;
  let started!: () => void;
  const ready = new Promise<void>((resolve) => { started = resolve; });
  let current = structuredClone(doc), source = { ...dataset };
  const controller = createAnalysisExecutionController({
    getDatasetGeneration: async () => source.generation,
    getCurrentAnalysis: () => current, getCurrentDataset: () => source,
    runOcCurve: async () => new Promise((resolve) => { release = resolve; started(); }),
  });
  const pending = controller.load(doc, dataset);
  await ready;
  if (change === "revision") current = { ...doc, configRevision: 2 };
  if (change === "definition") current = { ...doc, definition: edited };
  if (change === "datasetVersion") source = { ...dataset, updatedAt: "later" };
  if (change === "datasetGeneration") source = { ...dataset, generation: 5 };
  if (change === "document") current = { ...doc, id: "other" };
  if (change === "cancel") controller.cancel();
  release(response); await pending;
  assert.equal(controller.getState().status, "idle", change);
  controller.dispose();
}

for (const kind of ["ui", "mcp"] as const) {
  let items: AnalysisDocument[] = [];
  const reports: ReportItem[] = [];
  let reportRevision = 0;
  const runtime = createApplicationRuntime({ initialRevision: 1, analysis: {
    listDatasets: () => [dataset], listAnalyses: () => items,
    createAnalysisId: () => "oc-1", createNowIso: () => "now",
    getColumns: async () => { throw new Error("OC must not read worksheet columns"); },
    getColumnDisplayProps: async () => { throw new Error("OC must not read worksheet metadata"); },
    addAnalysis: (item) => { items.push(item); },
    updateAnalysis: (id, patch) => { items = items.map((item) => item.id === id ? { ...item, ...patch } as AnalysisDocument : item); },
    activateAnalysis: () => {}, markDirty: () => {}, recordAction: () => {},
    getCurrentAnalysis: () => items[0] ?? null, getCurrentDataset: () => dataset,
    executionRuntime: { getDatasetGeneration: async () => 4, runOcCurve: async (request) => {
      const { definition: _definition, ...identity } = request;
      return { ...response, ...identity };
    } },
  }, report: {
    listDatasets: () => [dataset], listAnalyses: () => items, listReports: () => reports,
    listGraphs: () => [], listTabulates: () => [], listReportNamesForAllocation: () => [],
    createReportId: () => "oc-report", createNowIso: () => "now", nextReportName: () => "Sampling report",
    addReport: (report) => { reports.push(report); }, activateReport: () => {}, markDirty: () => {}, recordAction: () => {},
    updateMarkdown: (id, markdown) => { reports.find((report) => report.id === id)!.markdown = markdown; },
    getDocumentRevision: () => reportRevision, setDocumentRevision: (_id, revision) => { reportRevision = revision; },
    scheduleTimer: () => 0, cancelTimer: () => {},
  } });
  const origin = kind === "ui" ? { kind } : { kind, sessionId: "oc-test" };
  await runtime.execute({ type: "analysis.create", input: { analysisKind: "ocCurve", sourceDatasetId: dataset.id,
    draft: { definition } } }, origin);
  assert.equal(items[0].analysisKind, "ocCurve");
  assert.equal("result" in items[0], false);
  const firstUpdate = runtime.execute({ type: "analysis.update", input: { analysisKind: "ocCurve", analysisId: "oc-1",
    expectedConfigRevision: 1, draft: { definition: edited } } }, origin);
  const staleQueuedUpdate = assert.rejects(runtime.execute({ type: "analysis.update", input: {
    analysisKind: "ocCurve", analysisId: "oc-1", expectedConfigRevision: 1, draft: { definition },
  } }, origin), /revision/i);
  await firstUpdate;
  await staleQueuedUpdate;
  assert.deepEqual(items[0].definition, edited);
  assert.equal(items[0].configRevision, 2);
  const executed = await runtime.execute({ type: "analysis.run", input: { analysisId: "oc-1" } }, origin);
  assert.equal(executed.data.state.status, "success");
  const directive = formatReportEmbed({ kind: "ocCurve", documentId: "oc-1" });
  assert.equal(parseReportMarkdown(directive)[0]?.type, "embed");
  assert.deepEqual(extractReportDependencies(directive), [{ kind: "ocCurve", documentId: "oc-1" }]);
  await runtime.execute({ type: "report.create", input: {} }, origin);
  await runtime.execute({ type: "report.update", input: {
    reportId: "oc-report", expectedDocumentRevision: 1, markdown: directive,
  } }, origin);
  assert.equal(reports[0].markdown, directive);
  await assert.rejects(runtime.execute({ type: "analysis.update", input: {
    analysisKind: "ocCurve", analysisId: "oc-1", expectedConfigRevision: 1, draft: { definition },
  } }, origin), /revision/i);
  await runtime.shutdown();
}
const plotRequest = analysisExecutors.ocCurve.createRequest(ocDocument, 4);
const option = ocCurveOption(ocResponse(plotRequest).result, ocDefinition, { x: "Quality", y: "Acceptance", underflow: "Underflow" }, "en");
for (const width of [320, 460, 1100]) {
  const chart = init(null, undefined, { renderer: "svg", ssr: true, width, height: 380 });
  try {
    chart.setOption(ocCurveOption(ocResponse(plotRequest).result, ocDefinition,
      { x: "Nonconforming units (%)", y: "Acceptance probability (%)", underflow: "Underflow" }, "en"));
    chart.renderToSVGString();
    const title = chart.getZr().storage.getDisplayList().find((element) =>
      element.type === "tspan" && element.style.text === "Acceptance probability (%)");
    assert.ok(title, "the probability axis title must be rendered");
    const bounds = title.getBoundingRect().clone(), transform = title.getComputedTransform();
    if (transform) bounds.applyTransform(transform);
    assert.ok(bounds.x >= 0 && bounds.x + bounds.width <= width,
      `the probability axis title must fit inside the ${width}px chart`);
  } finally { chart.dispose(); }
}
const series = option.series as LineSeriesOption[];
assert.deepEqual(series[0].data, [[0, 100], [25, 75], [50, 50], [100, 0]]);
assert.equal(series[0].id, "a");
assert.equal(series[0].smooth, false);
assert.equal(series[0].clip, true);
assert.equal(series[0].itemStyle?.color, ocPlanColor("a"));
const duplicateNames = { ...ocDefinition, plans: [
  { ...ocDefinition.plans[0], id: "a", name: "Same" }, { ...ocDefinition.plans[0], id: "m", name: "Same" },
] };
const twoResults = { ...ocResponse(plotRequest).result, plans: [
  { ...ocResponse(plotRequest).result.plans[0], planId: "a" },
  { ...ocResponse(plotRequest).result.plans[0], planId: "m" },
] };
const twoSeries = ocCurveOption(twoResults, duplicateNames, { x: "Quality", y: "Acceptance", underflow: "Underflow" }, "en").series as LineSeriesOption[];
assert.notEqual(twoSeries[0].name, twoSeries[1].name, "duplicate names must retain independent legend selection");
assert.notEqual(twoSeries[0].itemStyle?.color, twoSeries[1].itemStyle?.color, "colliding IDs must have distinct curve/table colors");
const assigned = ocPlanColors(duplicateNames.plans);
assert.deepEqual(ocPlanColors([...duplicateNames.plans].reverse()), assigned);
assert.equal(ocPlanColors([duplicateNames.plans[1]], assigned).get("m"), assigned.get("m"));
const fullPalette = ocPlanColors(Array.from({ length: 8 }, (_, index) => ({ id: `plan-${index}` })));
assert.equal(new Set(fullPalette.values()).size, 8);
const finite = { ...ocDefinition, model: { type: "hypergeometric" as const, lotSize: 4 } };
const finiteOption = ocCurveOption(ocResponse(plotRequest).result, finite, { x: "Quality", y: "Acceptance", underflow: "Underflow" }, "en");
assert.equal((finiteOption.series as LineSeriesOption[])[0].step, "end");
assert.equal(formatOcQuality({ ...ocResponse(plotRequest).result.plans[0].curve[1], lotNonconforming: 1 }, finite, "en"), "1 / 4 (25%)");
assert.equal(formatOcProbability({ value: 0, logValue: -10000, underflowed: true }, "en", "Positive underflow"),
  "Positive underflow (log(P) = -10,000)");
const source = readFileSync(new URL("../src/components/analysis/renderers/OcCurveAnalysisResults.tsx", import.meta.url), "utf8");
for (const tag of ["AnalysisShell", "AnalysisStack", "AnalysisFrame", "AnalysisGraph", "AnalysisTable", "AnalysisButton", "AnalysisText"]) {
  assert.ok(source.includes(`<${tag}`), tag);
}
assert.equal(/<(table|button)\b/.test(source), false);
assert.equal(/<MsaAnalysisReport|<DistributionReport/.test(source), false);
function localeKeys(value: Record<string, unknown>, prefix = ""): string[] {
  return Object.entries(value).flatMap(([key, entry]) => typeof entry === "string"
    ? [`${prefix}${key}:${entry.match(/\{\{[^}]+\}\}/g)?.sort().join(",") ?? ""}`]
    : localeKeys(entry as Record<string, unknown>, `${prefix}${key}.`)).sort();
}
const english: { ocCurve: Record<string, unknown> } = JSON.parse(readFileSync(new URL("../src/i18n/locales/en.json", import.meta.url), "utf8"));
for (const locale of ["vi", "zh-CN", "zh-TW"]) {
  const copy: typeof english = JSON.parse(readFileSync(new URL(`../src/i18n/locales/${locale}.json`, import.meta.url), "utf8"));
  assert.deepEqual(localeKeys(copy.ocCurve), localeKeys(english.ocCurve), locale);
}
console.log("OC model validation, worksheet-free parameters, revisions, UI/MCP creation and stale fences passed");
