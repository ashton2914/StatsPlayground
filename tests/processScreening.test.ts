import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import type { BarSeriesOption } from "echarts";

import { createApplicationRuntime } from "@/applicationCommands/applicationRuntime";
import type { ApplicationCommand, ApplicationCommandRegistry } from "@/applicationCommands/types";
import { patchProcessScreeningDocument, toProcessScreeningEditor } from "@/components/analysis/adapters/processScreeningAnalysisAdapter";
import { analysisExecutors } from "@/components/analysis/analysisExecutors";
import { analysisReportPolicies } from "@/components/analysis/analysisReportPolicies";
import { createAnalysisExecutionController, executeAnalysisWithFence } from "@/components/analysis/useAnalysisExecution";
import { processScreeningOption } from "@/components/analysis/renderers/processScreeningOptions";
import { useAnalysisStore } from "@/stores/useAnalysisStore";
import type { AnalysisDocument } from "@/types/analysis";
import { isProcessScreeningDefinition, type ProcessScreeningRequest, type ProcessScreeningResponse } from "@/types/processScreening";
import { screeningDataset as dataset, screeningDefinition as definition, screeningDocument as doc, screeningResponse as response } from "./processScreeningFixtures";

const request = analysisExecutors.processScreening.createRequest(doc, 4);
for (const key of ["analysisKind", "analysisId", "datasetId", "generation", "configRevision", "requestFingerprint"] as const) {
  const bad = { ...response(request), [key]: typeof request[key] === "number" ? 999 : "wrong" };
  assert.equal(analysisExecutors.processScreening.responseMatches(bad as ProcessScreeningResponse, request), false, key);
}
assert.equal((await executeAnalysisWithFence(doc, dataset, {
  getDatasetGeneration: async () => 4, runProcessScreening: async (r) => response(r),
})).state.status, "success");
for (const change of ["revision", "definition", "datasetVersion", "datasetGeneration", "document", "cancel"] as const) {
  let release!: (value: ProcessScreeningResponse) => void;
  let started!: () => void;
  const ready = new Promise<void>((resolve) => { started = resolve; });
  let current = structuredClone(doc), currentDataset = { ...dataset };
  const controller = createAnalysisExecutionController({
    getDatasetGeneration: async () => currentDataset.generation,
    getCurrentAnalysis: () => current, getCurrentDataset: () => currentDataset,
    runProcessScreening: async () => new Promise((resolve) => { release = resolve; started(); }),
  });
  const pending = controller.load(doc, dataset);
  await ready;
  if (change === "revision") current = { ...doc, configRevision: 2 };
  if (change === "definition") current = { ...doc, definition: { ...definition, responses: definition.responses.slice(0, 1) } };
  if (change === "datasetVersion") currentDataset = { ...dataset, updatedAt: "later" };
  if (change === "datasetGeneration") currentDataset = { ...dataset, generation: 5 };
  if (change === "document") current = { ...doc, id: "different" };
  if (change === "cancel") controller.cancel();
  release(response(request)); await pending;
  assert.equal(controller.getState().status, "idle", change);
  controller.dispose();
}

assert.deepEqual(toProcessScreeningEditor(JSON.parse(JSON.stringify(doc))), { sourceDatasetId: dataset.id, definition });
assert.equal(patchProcessScreeningDocument(doc, toProcessScreeningEditor(doc), "later").configRevision, 1);
const patch = patchProcessScreeningDocument(doc, { sourceDatasetId: dataset.id,
  definition: { ...definition, responses: definition.responses.slice(0, 1) } }, "later");
assert.equal(patch.configRevision, 2);
useAnalysisStore.getState().loadAnalyses([doc]);
useAnalysisStore.getState().updateAnalysis(doc.id, patch);
assert.deepEqual(useAnalysisStore.getState().items[0].definition, patch.definition);
assert.equal("result" in useAnalysisStore.getState().items[0], false);
useAnalysisStore.getState().reset();
assert.equal(analysisReportPolicies.processScreening, null);
const series = processScreeningOption(response(request), "Signals (%)", "en").series as BarSeriesOption[];
assert.deepEqual(series[0].data, [5], "unranked/missing results must not become zero bars");
assert.equal(series[0].clip, true);
const source = readFileSync(new URL("../src/components/analysis/renderers/ProcessScreeningAnalysisResults.tsx", import.meta.url), "utf8");
for (const tag of ["AnalysisShell", "AnalysisStack", "AnalysisFrame", "AnalysisGraph", "AnalysisTable", "AnalysisText"]) {
  assert.ok(source.includes(`<${tag}`), tag);
}
assert.equal(/<(table|button)\b/.test(source), false);
for (const locale of ["en", "vi", "zh-CN", "zh-TW"]) {
  const copy = JSON.parse(readFileSync(new URL(`../src/i18n/locales/${locale}.json`, import.meta.url), "utf8")).processScreening;
  const english = JSON.parse(readFileSync(new URL("../src/i18n/locales/en.json", import.meta.url), "utf8")).processScreening;
  assert.deepEqual(Object.keys(copy).sort(), Object.keys(english).sort(), locale);
  assert.deepEqual(Object.keys(copy.statuses).sort(), Object.keys(english.statuses).sort());
  for (const key of Object.keys(english).filter((k) => k !== "statuses")) {
    assert.equal(typeof copy[key], "string");
    assert.ok(copy[key].trim());
    assert.deepEqual((copy[key].match(/\{\{[^}]+\}\}/g) ?? []).sort(), (english[key].match(/\{\{[^}]+\}\}/g) ?? []).sort(), `${locale}:${key}`);
  }
}

function scenario() {
  let items: AnalysisDocument[] = [];
  const requests: ProcessScreeningRequest[] = [];
  const runtime = createApplicationRuntime({ initialRevision: 1, analysis: {
    listDatasets: () => [dataset], listAnalyses: () => items, createAnalysisId: () => doc.id, createNowIso: () => "now",
    getColumns: async () => [["Length", "DOUBLE"], ["Width", "DOUBLE"], ["Order", "INTEGER"]],
    getColumnDisplayProps: async () => [],
    addAnalysis: (item) => { items.push(item); },
    updateAnalysis: (id, patch) => { items = items.map((item) => item.id === id ? { ...item, ...patch } as AnalysisDocument : item); },
    getCurrentAnalysis: (id) => items.find((item) => item.id === id) ?? null, getCurrentDataset: () => dataset,
    activateAnalysis: () => {}, markDirty: () => {}, recordAction: () => {},
    executionRuntime: { getDatasetGeneration: async () => 4,
      runProcessScreening: async (r) => { requests.push(r); return response(r); } },
  } });
  return { runtime, requests, documents: () => items };
}
const ui = scenario(), mcp = scenario();
const edited = { ...definition, order: { name: "Order", type: "continuous" as const } };
const commands: ApplicationCommand<ApplicationCommandRegistry>[] = [
  { type: "analysis.create", input: { analysisKind: "processScreening", sourceDatasetId: dataset.id, draft: { name: doc.name, definition } } },
  { type: "analysis.run", input: { analysisId: doc.id } },
  { type: "analysis.update", input: { analysisId: doc.id, analysisKind: "processScreening", expectedConfigRevision: 1, draft: { definition: edited } } },
  { type: "analysis.run", input: { analysisId: doc.id } },
  { type: "analysis.update", input: { analysisId: doc.id, analysisKind: "processScreening", expectedConfigRevision: 2, draft: { definition: edited, presentation: doc.presentation } } },
];
for (const command of commands) {
  const direct = await ui.runtime.execute(structuredClone(command), { kind: "ui" });
  const remote = await mcp.runtime.execute(structuredClone(command), { kind: "mcp", sessionId: "screening-test" });
  assert.deepEqual(remote.data, direct.data); assert.equal(remote.projectRevision, direct.projectRevision);
}
assert.deepEqual(ui.requests, mcp.requests);
assert.equal(mcp.requests[1].configRevision, 2);
assert.equal(mcp.documents()[0].configRevision, 2);
assert.equal("result" in mcp.documents()[0], false);
for (const bad of [
  { ...definition, responses: [] },
  { ...definition, responses: [definition.responses[0], definition.responses[0]] },
  { ...definition, order: definition.responses[0] },
  { ...definition, responses: [{ name: "Length", type: "nominal" as const }] },
  { ...definition, result: { totalRows: 20 } },
]) {
  assert.equal(isProcessScreeningDefinition(bad), false);
  await assert.rejects(ui.runtime.execute({ type: "analysis.create", input: {
    analysisKind: "processScreening", sourceDatasetId: dataset.id, draft: { definition: bad },
  } }, { kind: "ui" }), /continuous|Process Screening|distinct/i);
}
await assert.rejects(ui.runtime.execute({ type: "analysis.update", input: {
  analysisId: doc.id, analysisKind: "processScreening", expectedConfigRevision: 1, draft: { definition },
} }, { kind: "ui" }), /revision/i);
await ui.runtime.shutdown(); await mcp.runtime.shutdown();
console.log("Process Screening stale fences, edits, chart exclusions, locales and UI/MCP command parity passed");
