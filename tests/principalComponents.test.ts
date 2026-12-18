import assert from "node:assert/strict";
import { analysisKindDescriptors } from "@/components/analysis/analysisKindDescriptors";
import { createPrincipalComponentsDefinition, isPrincipalComponentsDefinition, isPrincipalComponentsResponse,
  type PrincipalComponentsRequest } from "@/types/principalComponents";
import { extractReportDependencies, formatReportEmbed } from "@/utils/reportParser";

const definition = createPrincipalComponentsDefinition(["A","B"].map(name => ({ name, columnId: name, type: "continuous" })));
assert.ok(isPrincipalComponentsDefinition(definition));
for (const patch of [{ basis: "raw" }, { retention: { type: "count", count: 3 } },
  { retention: { type: "cumulativeVariance", percent: 0 } }, { variables: definition.variables.slice(1) },
  { variables: [definition.variables[0], definition.variables[0]] }, { scores: [] }]) {
  assert.equal(isPrincipalComponentsDefinition({ ...definition, ...patch }), false);
}
const request: PrincipalComponentsRequest = { analysisKind: "principalComponents", analysisId: "pca", datasetId: "data",
  generation: 1, configRevision: 1, requestFingerprint: "abc", definition };
const result = { totalRows: 3, rowIds: ["1","4","7"], missingCounts: [0,0], nonFiniteCounts: [0,0],
  means: [2,2], scales: [1,1], rank: 1, retained: 1, eigenvalues: [2,0], explained: [100,0], cumulative: [100,100],
  coefficients: [[Math.SQRT1_2],[Math.SQRT1_2]], loadings: [[1],[1]], scores: [[-Math.SQRT2],[0],[Math.SQRT2]],
  biplotRows: [[-1],[0],[1]], biplotVariables: [[1],[1]] };
const response = { ...request, result };
assert.ok(isPrincipalComponentsResponse(response, request));
for (const patch of [{ generation: 2 }, { analysisKind: "multivariateCorrelation" }, { requestFingerprint: "old" }])
  assert.equal(isPrincipalComponentsResponse({ ...response,...patch }, request), false);
for (const patch of [{ retained: 2 }, { loadings: [[1]] }, { scores: [[1],[0],[NaN]] },
  { rowIds: ["1","1","2"] }, { scales: [0,1] }, { eigenvalues: [0,2] }])
  assert.equal(isPrincipalComponentsResponse({ ...response, result: { ...result,...patch } }, request), false);
const dep = { kind: request.analysisKind, documentId: request.analysisId };
assert.deepEqual(extractReportDependencies(formatReportEmbed(dep)), [dep]);
assert.equal(analysisKindDescriptors.principalComponents.capabilities.reportEmbedding, true);
