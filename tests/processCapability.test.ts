import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

import { createApplicationRuntime } from "@/applicationCommands/applicationRuntime";
import { analysisUpdateValidators } from "@/applicationCommands/analysisCommands";
import { createDistributionAnalysisDocument } from "@/components/analysis/distributionAnalysisMigration";
import { analysisExecutors } from "@/components/analysis/analysisExecutors";
import { buildDistributionFieldInfo } from "@/components/tablePropertyManagerRequest";
import { capabilityCommandDraft, capabilitySpecification, createCapabilityItem } from "@/components/processCapability/processCapabilityConfig";
import type { AnalysisDocument, DistributionAnalysisDocument } from "@/types/analysis";
import type { DatasetMeta } from "@/types/data";

const columns = buildDistributionFieldInfo([["Measurement","DOUBLE"],["Group","VARCHAR"],["Subgroup","BIGINT"],["Numeric batch","DOUBLE"]],
  [{ colIndex: 0, extras: { spec: { lsl: 8, target: 10, usl: 12 } } }]);
for (const spec of [{ lsl: 8 }, { usl: 12 }, { lsl: 8, target: 10, usl: 12 }]) {
  assert.equal(capabilitySpecification({ ...columns[0], extras: { spec } }).valid, true);
}
for (const spec of [{}, { target: 10 }, { lsl: 12, usl: 8 }, { lsl: 8, usl: 8 },
  { usl: 12, target: 13 }, { lsl: 8, target: 7 }, { lsl: NaN }, { usl: Infinity }, { usl: "12" }, { usl: 12, extra: true }]) {
  assert.equal(capabilitySpecification({ ...columns[0], extras: { spec } }).valid, false, JSON.stringify(spec));
}
const item = createCapabilityItem({ datasetId: "fixture", name: "Capability", response: columns[0], by: null,
  subgroup: columns[2], confidenceLevel: 0.95, columns });
const groupedItem = createCapabilityItem({ datasetId: "fixture", name: "Numeric groups", response: columns[0],
  by: columns[3], subgroup: columns[2], confidenceLevel: 0.95, columns });
assert.deepEqual(groupedItem.by, [{ name: "Numeric batch", type: "continuous" }]);
assert.deepEqual(groupedItem.nestedSubgroup, { name: "Subgroup", type: "continuous" });
assert.equal(columns[2].field.type, "continuous", "assigning a subgroup must not change column metadata");
assert.throws(() => createCapabilityItem({ datasetId: "fixture", name: "Conflicting groups", response: columns[0],
  by: columns[2], subgroup: columns[2], confidenceLevel: 0.95, columns }), /duplicateRole/);
assert.deepEqual(item.analysis.specLimits, {});
assert.equal(item.analysis.fitAll, false);
assert.equal(item.weight, null);
assert.equal(item.frequency, null);
const original = createDistributionAnalysisDocument(item, "now") as DistributionAnalysisDocument;
const { name: _name, ...draft } = capabilityCommandDraft(item);
const next = analysisUpdateValidators.distribution.buildNext(original, {
  analysisId: item.id, analysisKind: "distribution", expectedConfigRevision: 1,
  draft: { ...draft, analysis: item.analysis, graphs: item.graphs },
}, "later");
assert.equal(next.configRevision, original.configRevision, "launcher is presentation-only");
assert.equal(analysisExecutors.distribution.fingerprint(next), analysisExecutors.distribution.fingerprint(original));
assert.deepEqual(analysisExecutors.distribution.createRequest(next, 4), analysisExecutors.distribution.createRequest(original, 4));
assert.equal(JSON.parse(JSON.stringify(next)).presentation.launcher, "processCapability");
const edited = createCapabilityItem({ datasetId: "fixture", name: item.name, response: columns[0], by: columns[1],
  subgroup: null, confidenceLevel: 0.99, columns, initial: item });
assert.deepEqual(edited.graphs, item.graphs, "Edit Inputs preserves graph preferences");

const dataset: DatasetMeta = { id:"fixture",name:"Reference",sourcePath:null,sourceType:"manual",rowCount:4,colCount:4,
  generation:4,createdAt:"now",updatedAt:"now" };
function scenario() {
  let items: AnalysisDocument[] = [];
  const runtime = createApplicationRuntime({ initialRevision: 1, analysis: {
    listDatasets: () => [dataset], listAnalyses: () => items, createAnalysisId: () => "capability-1", createNowIso: () => "now",
    getColumns: async () => [["Measurement","DOUBLE"],["Group","VARCHAR"],["Subgroup","BIGINT"],["Numeric batch","DOUBLE"]],
    getColumnDisplayProps: async () => [{ colIndex: 0, extras: { spec: { lsl: 8, usl: 12 } } }],
    addAnalysis: (item) => { items.push(item); }, updateAnalysis: (id, patch) => {
      items = items.map((item) => item.id === id ? { ...item, ...patch } as AnalysisDocument : item);
    }, getCurrentAnalysis: (id) => items.find((item) => item.id === id) ?? null, getCurrentDataset: () => dataset,
    activateAnalysis: () => {}, markDirty: () => {}, recordAction: () => {},
  } });
  return { runtime, items: () => items };
}
const ui = scenario(), mcp = scenario();
for (const [test, caller] of [[ui, { kind: "ui" as const }], [mcp, { kind: "mcp" as const, sessionId: "test" }]] as const) {
  await test.runtime.execute({ type: "analysis.create", input: {
    analysisKind: "distribution", sourceDatasetId: dataset.id, draft: capabilityCommandDraft(groupedItem),
  } }, caller);
  const current = test.items()[0] as DistributionAnalysisDocument;
  assert.equal(current.presentation.launcher, "processCapability");
  assert.deepEqual(current.definition.by, [{ name: "Numeric batch", type: "continuous" }]);
  assert.deepEqual(current.definition.nestedSubgroup, { name: "Subgroup", type: "continuous" });
  const request = analysisExecutors.distribution.createRequest(current, 4);
  assert.deepEqual(request.byColumns, ["Numeric batch"]);
  assert.equal(request.nestedSubgroupColumn, "Subgroup");
  await test.runtime.execute({ type: "analysis.update", input: {
    analysisId: current.id, analysisKind: "distribution", expectedConfigRevision: 1,
    draft: { responses: item.responses, by: [], weight: null, frequency: null, nestedSubgroup: item.nestedSubgroup,
      analysis: { ...item.analysis, confidenceLevel: 0.99 }, graphs: item.graphs },
  } }, caller);
  const updated = test.items()[0] as DistributionAnalysisDocument;
  assert.equal(updated.configRevision, 2);
  assert.equal(updated.presentation.launcher, "processCapability", "updates without presentation retain launcher");
  await assert.rejects(test.runtime.execute(JSON.parse(JSON.stringify({ type: "analysis.create", input: {
    analysisKind: "distribution", sourceDatasetId: dataset.id,
    draft: { ...capabilityCommandDraft(item), presentation: { schemaVersion: 1, layout: "distribution-v1", launcher: "invalid" } },
  } })), caller));
}
assert.deepEqual(ui.items(), mcp.items(), "UI and MCP persist identical definitions and presentation");
for (const locale of ["zh-CN","zh-TW","vi"]) {
  const copy = JSON.parse(readFileSync(new URL(`../src/i18n/locales/${locale}.json`, import.meta.url), "utf8")).processCapability;
  const en = JSON.parse(readFileSync(new URL("../src/i18n/locales/en.json", import.meta.url), "utf8")).processCapability;
  assert.deepEqual(Object.keys(copy).sort(), Object.keys(en).sort(), locale);
  assert.ok(Object.values(copy).every((v) => typeof v === "string" && v.length > 0));
}
await ui.runtime.shutdown(); await mcp.runtime.shutdown();
console.log("Capability spec validation, presentation fingerprints, graph preservation and UI/MCP persistence passed");
