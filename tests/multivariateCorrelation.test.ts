import assert from "node:assert/strict";
import { createMultivariateCorrelationDocument, patchMultivariateCorrelationDocument,
  toMultivariateCorrelationEditor } from "@/components/analysis/adapters/multivariateCorrelationAnalysisAdapter";
import { extractReportDependencies, formatReportEmbed } from "@/utils/reportParser";
import { analysisKindDescriptors } from "@/components/analysis/analysisKindDescriptors";

import {
  createMultivariateCorrelationDefinition, isMultivariateCorrelationDefinition, isMultivariateCorrelationResponse,
  type MultivariateCorrelationRequest, type MultivariateCorrelationResponse,
} from "@/types/multivariateCorrelation";

const fields = [
  { columnId: "a", name: "A", type: "continuous" as const },
  { columnId: "b", name: "B", type: "continuous" as const },
];
const definition = createMultivariateCorrelationDefinition(fields);
const doc = createMultivariateCorrelationDocument("corr", "Correlation", { sourceDatasetId: "data-1", definition });
const edit = toMultivariateCorrelationEditor(doc);
assert.equal(patchMultivariateCorrelationDocument(doc, edit, doc.updatedAt).configRevision, 1);
edit.definition.method = "kendall";
assert.equal(doc.definition.method, "pearson");
assert.equal(patchMultivariateCorrelationDocument(doc, edit, doc.updatedAt).configRevision, 2);
const dependency = { kind: doc.analysisKind, documentId: doc.id };
assert.deepEqual(extractReportDependencies(formatReportEmbed(dependency)), [dependency]);
assert.ok(isMultivariateCorrelationDefinition(definition));
for (const bad of [
  { ...definition, variables: [fields[0]] },
  { ...definition, variables: [fields[0], fields[0]] },
  { ...definition, variables: [{ name: "A", type: "continuous" }, fields[1]] },
  { ...definition, confidenceLevel: 1 },
  { ...definition, method: "covariance" },
  { ...definition, method: ["pearson"] },
  { ...definition, missingPolicy: ["pairwise"] },
  { ...definition, pAdjustment: ["none"] },
  { ...definition, missingPolicy: "impute" },
  { ...definition, pAdjustment: "bonferroni" },
  { ...definition, result: [] },
]) assert.equal(isMultivariateCorrelationDefinition(bad), false, JSON.stringify(bad));

const request: MultivariateCorrelationRequest = {
  analysisKind: "multivariateCorrelation", analysisId: "analysis-1", datasetId: "data-1",
  generation: 3, configRevision: 1, requestFingerprint: "fingerprint", definition,
};
const cell = { coefficient: 1, count: 6, reason: null };
const pair = {
  left: 0, right: 1, ...cell, pValue: 0, pReason: null, adjustedPValue: 0,
  significant: true, confidenceInterval: [1, 1] as [number, number], intervalReason: null,
};
const response: MultivariateCorrelationResponse = {
  ...request, result: {
    totalRows: 6, completeRows: 6, missingCounts: [0, 0], nonFiniteCounts: [0, 0],
    matrix: [[cell, cell], [cell, cell]], pairs: [pair], testFamilySize: 1,
    displayRows: [{ rowId: "10", values: [1, 2] }], displaySampled: false,
    warnings: ["unadjustedTests", "pairwiseNotPsd"],
  },
};
assert.ok(isMultivariateCorrelationResponse(response, request));
for (const key of ["analysisKind", "analysisId", "datasetId", "generation", "configRevision", "requestFingerprint"] as const) {
  assert.equal(isMultivariateCorrelationResponse({ ...response, [key]: "stale" }, request), false, key);
}
for (const result of [
  { ...response.result, matrix: [[cell]] },
  { ...response.result, missingCounts: [0] },
  { ...response.result, pairs: [{ ...pair, pValue: Number.NaN }] },
  { ...response.result, pairs: [{ ...pair, right: 2 }] },
  { ...response.result, pairs: [] },
  { ...response.result, matrix: [[cell, { ...cell, coefficient: 2 }], [cell, cell]] },
  { ...response.result, displayRows: [{ rowId: "10", values: [1] }] },
  { ...response.result, completeRows: 7 },
  { ...response.result, warnings: ["unknownWarning"] },
  { ...response.result, pairs: [{ ...pair, significant: false }] },
  { ...response.result, pairs: [{ ...pair, intervalReason: ["constant"], confidenceInterval: null }] },
  { ...response.result, missingCounts: [1, 0] },
]) assert.equal(isMultivariateCorrelationResponse({ ...response, result }, request), false);
console.log("Multivariate correlation definition/identity/shape contracts passed.");
assert.equal(Reflect.get(analysisKindDescriptors, "multivariateCorrelation")?.capabilities.reportEmbedding, true);
