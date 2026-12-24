import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import type { BarSeriesOption, LineSeriesOption } from "echarts";

import { createApplicationRuntime } from "@/applicationCommands/applicationRuntime";
import type { ApplicationCommand, ApplicationCommandRegistry } from "@/applicationCommands/types";
import { patchParetoDocument, toParetoEditor } from "@/components/analysis/adapters/paretoAnalysisAdapter";
import { analysisExecutors } from "@/components/analysis/analysisExecutors";
import { analysisReportPolicies } from "@/components/analysis/analysisReportPolicies";
import { createAnalysisExecutionController, executeAnalysisWithFence } from "@/components/analysis/useAnalysisExecution";
import { paretoOption } from "@/components/analysis/renderers/paretoOptions";
import { useAnalysisStore } from "@/stores/useAnalysisStore";
import type { AnalysisDocument } from "@/types/analysis";
import type { ParetoRequest, ParetoResponse } from "@/types/pareto";
import type { ReportItem } from "@/types/report";
import { extractReportDependencies, formatReportEmbed, parseReportMarkdown } from "@/utils/reportParser";
import { paretoDataset as dataset, paretoDefinition as definition, paretoDocument as doc, paretoResponse as response } from "./paretoFixtures";

const request = analysisExecutors.pareto.createRequest(doc, 4);
for (const key of ["analysisKind", "analysisId", "datasetId", "generation", "configRevision", "requestFingerprint"] as const) {
  const bad = { ...response(request), [key]: typeof request[key] === "number" ? 999 : "wrong" };
  assert.equal(analysisExecutors.pareto.responseMatches(bad as ParetoResponse, request), false, key);
}
assert.equal(analysisExecutors.pareto.responseMatches(response(request), request), true);
assert.equal((await executeAnalysisWithFence(doc, dataset, {
  getDatasetGeneration: async () => 4, runPareto: async (r) => response(r),
})).state.status, "success");
for (const change of ["revision", "definition", "datasetVersion", "datasetGeneration", "cancel"] as const) {
  let release!: (value: ParetoResponse) => void;
  let started!: () => void;
  const ready = new Promise<void>((resolve) => { started = resolve; });
  let current = structuredClone(doc);
  let currentDataset = { ...dataset };
  const controller = createAnalysisExecutionController({
    getDatasetGeneration: async () => currentDataset.generation,
    getCurrentAnalysis: () => current, getCurrentDataset: () => currentDataset,
    runPareto: async () => new Promise((resolve) => { release = resolve; started(); }),
  });
  const pending = controller.load(doc, dataset);
  await ready;
  if (change === "revision") current = { ...doc, configRevision: 2 };
  if (change === "definition") current = { ...doc, definition: { ...definition, frequency: null } };
  if (change === "datasetVersion") currentDataset = { ...dataset, updatedAt: "later" };
  if (change === "datasetGeneration") currentDataset = { ...dataset, generation: 5 };
  if (change === "cancel") controller.cancel();
  release(response(request)); await pending;
  assert.equal(controller.getState().status, "idle", change);
  controller.dispose();
}

assert.deepEqual(toParetoEditor(JSON.parse(JSON.stringify(doc))), { sourceDatasetId: dataset.id, definition });
assert.equal(patchParetoDocument(doc, toParetoEditor(doc), "later").configRevision, 1);
const patch = patchParetoDocument(doc, { sourceDatasetId: dataset.id, definition: { ...definition, frequency: null } }, "later");
assert.equal(patch.configRevision, 2);
useAnalysisStore.getState().loadAnalyses([doc]);
useAnalysisStore.getState().updateAnalysis(doc.id, patch);
assert.deepEqual(useAnalysisStore.getState().items[0].definition, { ...definition, frequency: null });
useAnalysisStore.getState().reset();
assert.equal(analysisReportPolicies.pareto.accepts(doc), true);
const directive = formatReportEmbed({ kind: "pareto", documentId: doc.id });
assert.equal(parseReportMarkdown(directive)[0]?.type, "embed");
assert.deepEqual(extractReportDependencies(directive), [{ kind: "pareto", documentId: doc.id }]);

const option = paretoOption(response(request), { count: "Count", cumulative: "Cumulative %", reference: "80% guide" }, "en");
const series = option.series as [BarSeriesOption, LineSeriesOption];
assert.deepEqual((series[0].data as { value: number }[]).map((d) => d.value), [55, 20, 15, 10, 0]);
assert.deepEqual(series[1].data, [55, 75, 90, 100, 100]);
assert.equal(series[1].yAxisIndex, 1);
assert.deepEqual(series[1].markLine?.data, [{ yAxis: 80 }]);
const colors = (series[0].data as { itemStyle: { color: string } }[]).map((d) => d.itemStyle.color);
assert.equal(colors[0], colors[2]); assert.notEqual(colors[2], colors[3]);
assert.ok(series.every((s) => s.clip));
const source = readFileSync(new URL("../src/components/analysis/renderers/ParetoAnalysisResults.tsx", import.meta.url), "utf8");
for (const tag of ["AnalysisShell", "AnalysisStack", "AnalysisFrame", "AnalysisGraph", "AnalysisTable", "AnalysisButton", "AnalysisText"]) {
  assert.ok(source.includes(`<${tag}`), tag);
}
assert.equal(/<(table|button)\b/.test(source), false);
assert.equal(/<MsaAnalysisReport|<DistributionReport/.test(source), false);
for (const locale of ["en", "vi", "zh-CN", "zh-TW"]) {
  const copy = JSON.parse(readFileSync(new URL(`../src/i18n/locales/${locale}.json`, import.meta.url), "utf8")).pareto;
  const english = JSON.parse(readFileSync(new URL("../src/i18n/locales/en.json", import.meta.url), "utf8")).pareto;
  assert.deepEqual(Object.keys(copy).sort(), Object.keys(english).sort(), locale);
  for (const key of Object.keys(english)) {
    assert.equal(typeof copy[key], "string");
    assert.deepEqual(copy[key].match(/\{\{[^}]+\}\}/g), english[key].match(/\{\{[^}]+\}\}/g), `${locale}:${key}`);
  }
}

function scenario() {
  let items: AnalysisDocument[] = [];
  const reports: ReportItem[] = [];
  const requests: ParetoRequest[] = [];
  const runtime = createApplicationRuntime({ initialRevision: 1, analysis: {
    listDatasets: () => [dataset], listAnalyses: () => items, createAnalysisId: () => doc.id, createNowIso: () => "now",
    getColumns: async () => [["Defect", "VARCHAR"], ["Count", "BIGINT"]], getColumnDisplayProps: async () => [],
    addAnalysis: (item) => { items.push(item); },
    updateAnalysis: (id, patch) => { items = items.map((item) => item.id === id ? { ...item, ...patch } as AnalysisDocument : item); },
    getCurrentAnalysis: (id) => items.find((item) => item.id === id) ?? null, getCurrentDataset: () => dataset,
    activateAnalysis: () => {}, markDirty: () => {}, recordAction: () => {},
    executionRuntime: { getDatasetGeneration: async () => 4, runPareto: async (r) => { requests.push(r); return response(r); } },
  }, report: {
    listDatasets: () => [dataset], listAnalyses: () => items, listReports: () => reports,
    listGraphs: () => [], listTabulates: () => [], listReportNamesForAllocation: () => [],
    createReportId: () => "report-1", createNowIso: () => "now", nextReportName: () => "Priorities",
    addReport: (report) => { reports.push(report); }, activateReport: () => {}, markDirty: () => {}, recordAction: () => {},
  } });
  return { runtime, requests, documents: () => items, reports };
}
const ui = scenario(), mcp = scenario();
const commands: ApplicationCommand<ApplicationCommandRegistry>[] = [
  { type: "analysis.create", input: { analysisKind: "pareto", sourceDatasetId: dataset.id, draft: { name: doc.name, definition } } },
  { type: "analysis.run", input: { analysisId: doc.id } },
  { type: "analysis.update", input: { analysisId: doc.id, analysisKind: "pareto", expectedConfigRevision: 1, draft: { definition: { ...definition, frequency: null } } } },
  { type: "analysis.run", input: { analysisId: doc.id } },
  { type: "analysis.update", input: { analysisId: doc.id, analysisKind: "pareto", expectedConfigRevision: 2, draft: { definition: { ...definition, frequency: null }, presentation: doc.presentation } } },
  { type: "report.create", input: { name: "Priorities", markdown: directive } },
];
for (const command of commands) {
  const direct = await ui.runtime.execute(structuredClone(command), { kind: "ui" });
  const remote = await mcp.runtime.execute(structuredClone(command), { kind: "mcp", sessionId: "pareto-test" });
  assert.deepEqual(remote.data, direct.data); assert.equal(remote.projectRevision, direct.projectRevision);
}
assert.deepEqual(ui.requests, mcp.requests);
assert.equal(mcp.requests[1].configRevision, 2);
assert.equal(mcp.documents()[0].configRevision, 2, "unchanged presentation must not advance statistical revision");
assert.equal("result" in mcp.documents()[0], false);
assert.deepEqual(mcp.reports, ui.reports);
for (const bad of [
  { ...definition, category: { name: "Defect", type: "continuous" as const } },
  { ...definition, frequency: { name: "Defect", type: "continuous" as const } },
  { ...definition, result: { totalCount: 100 } },
]) {
  await assert.rejects(ui.runtime.execute({ type: "analysis.create", input: {
    analysisKind: "pareto", sourceDatasetId: dataset.id, draft: { definition: bad },
  } }, { kind: "ui" }), /valid category|Pareto/i);
}
await assert.rejects(ui.runtime.execute({ type: "analysis.update", input: {
  analysisId: doc.id, analysisKind: "pareto", expectedConfigRevision: 1, draft: { definition },
} }, { kind: "ui" }), /revision/i);
await ui.runtime.shutdown(); await mcp.runtime.shutdown();
console.log("Pareto request/stale fences, persisted edits, chart data, locales, UI/MCP commands and report dependencies passed");
