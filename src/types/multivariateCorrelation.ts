import { isMultivariateField, multivariateKeys as keys, multivariateRecord as record, type MultivariateField } from "./multivariate";

export interface MultivariateCorrelationDefinition {
  kind: "multivariateCorrelation";
  variables: MultivariateField[];
  method: "pearson" | "spearman" | "kendall";
  missingPolicy: "pairwise" | "listwise";
  confidenceLevel: number;
  pAdjustment: "none" | "holm";
}
export interface MultivariateCorrelationPresentation { schemaVersion: 1; layout: "multivariate-correlation-v1" }
export interface MultivariateCorrelationRequest {
  analysisKind: "multivariateCorrelation"; analysisId: string; datasetId: string;
  generation: number; configRevision: number; requestFingerprint: string;
  definition: MultivariateCorrelationDefinition;
}
export type CorrelationReason = "insufficient" | "constant" | "numericalFailure";
export type CorrelationInferenceReason = CorrelationReason | "insufficientInference" | "insufficientInterval" | "rankIntervalDeferred";
export interface CorrelationCell { coefficient: number | null; count: number; reason: CorrelationReason | null }
export interface CorrelationPair extends CorrelationCell {
  left: number; right: number; pValue: number | null; pReason: CorrelationInferenceReason | null;
  adjustedPValue: number | null; significant: boolean | null;
  confidenceInterval: [number, number] | null; intervalReason: CorrelationInferenceReason | null;
}
export interface CorrelationDisplayRow { rowId: string; values: (number | null)[] }
export interface MultivariateCorrelationResult {
  totalRows: number; completeRows: number; missingCounts: number[]; nonFiniteCounts: number[];
  matrix: CorrelationCell[][]; pairs: CorrelationPair[]; testFamilySize: number;
  displayRows: CorrelationDisplayRow[]; displaySampled: boolean; warnings: string[];
}
export interface MultivariateCorrelationResponse extends Omit<MultivariateCorrelationRequest, "definition"> {
  result: MultivariateCorrelationResult;
}

export function createMultivariateCorrelationDefinition(variables: MultivariateField[]): MultivariateCorrelationDefinition {
  return { kind: "multivariateCorrelation", variables: variables.map((v) => ({ ...v })),
    method: "pearson", missingPolicy: "pairwise", confidenceLevel: 0.95, pAdjustment: "none" };
}
export function isMultivariateCorrelationDefinition(value: unknown): value is MultivariateCorrelationDefinition {
  if (!record(value) || !keys(value, ["kind", "variables", "method", "missingPolicy", "confidenceLevel", "pAdjustment"])
    || value.kind !== "multivariateCorrelation" || !Array.isArray(value.variables)
    || value.variables.length < 2 || value.variables.length > 64
    || !value.variables.every((v) => isMultivariateField(v) && v.type === "continuous")
    || typeof value.method !== "string" || !["pearson", "spearman", "kendall"].includes(value.method)
    || value.missingPolicy !== "pairwise" && value.missingPolicy !== "listwise"
    || value.pAdjustment !== "none" && value.pAdjustment !== "holm"
    || typeof value.confidenceLevel !== "number" || !Number.isFinite(value.confidenceLevel)
    || value.confidenceLevel < 0.5 || value.confidenceLevel > 0.999) return false;
  return new Set(value.variables.map((v: MultivariateField) => v.columnId)).size === value.variables.length
    && new Set(value.variables.map((v: MultivariateField) => v.name)).size === value.variables.length;
}

const integer = (v: unknown, max: number): v is number => typeof v === "number" && Number.isSafeInteger(v) && v >= 0 && v <= max;
const finite = (v: unknown): v is number => typeof v === "number" && Number.isFinite(v);
const coefficient = (v: unknown): v is number => finite(v) && Math.abs(v) <= 1;
const probability = (v: unknown): v is number => finite(v) && v >= 0 && v <= 1;
const reason = (v: unknown) => v === null || typeof v === "string" && ["insufficient", "constant", "numericalFailure",
  "insufficientInference", "insufficientInterval", "rankIntervalDeferred"].includes(v);
const warnings = new Set(["unadjustedTests", "pairwiseNotPsd", "approximateRankInference",
  "tiedRanks", "smallRankSample", "unavailablePairs"]);

export function isMultivariateCorrelationResponse(value: unknown, request: MultivariateCorrelationRequest): value is MultivariateCorrelationResponse {
  if (!record(value) || value.analysisKind !== request.analysisKind || value.analysisId !== request.analysisId
    || value.datasetId !== request.datasetId || value.generation !== request.generation
    || value.configRevision !== request.configRevision || value.requestFingerprint !== request.requestFingerprint
    || !record(value.result)) return false;
  const r = value.result, p = request.definition.variables.length;
  if (!integer(r.totalRows, 100_000) || !integer(r.completeRows, r.totalRows)) return false;
  const n = r.totalRows;
  const cell = (v: unknown): v is CorrelationCell => record(v) && integer(v.count, n)
    && (v.coefficient === null ? typeof v.reason === "string" && ["insufficient", "constant", "numericalFailure"].includes(v.reason)
      : coefficient(v.coefficient) && v.reason === null && v.count >= 2);
  if (![r.missingCounts, r.nonFiniteCounts].every((v) => Array.isArray(v) && v.length === p && v.every((c) => integer(c, n)))
    || !Array.isArray(r.matrix) || r.matrix.length !== p || !r.matrix.every((row) => Array.isArray(row) && row.length === p && row.every(cell))
    || !Array.isArray(r.pairs) || r.pairs.length !== p * (p - 1) / 2 || r.testFamilySize !== r.pairs.length
    || !Array.isArray(r.displayRows) || r.displayRows.length > 500 || typeof r.displaySampled !== "boolean"
    || !Array.isArray(r.warnings) || !r.warnings.every((w) => warnings.has(w))) return false;
  const missing = r.missingCounts as number[], nonFinite = r.nonFiniteCounts as number[];
  const matrix = r.matrix as CorrelationCell[][];
  let index = 0;
  for (let i = 0; i < p; i++) {
    const available = n - missing[i] - nonFinite[i];
    if (available < r.completeRows || matrix[i][i].count !==
      (request.definition.missingPolicy === "listwise" ? r.completeRows : available)) return false;
    for (let j = i; j < p; j++) {
      const a = matrix[i][j], b = matrix[j][i];
      if (a.coefficient !== b.coefficient || a.count !== b.count || a.reason !== b.reason) return false;
      if (i === j) continue;
      const pair: unknown = r.pairs[index++];
      if (!record(pair) || !cell(pair) || pair.left !== i || pair.right !== j
        || pair.count !== a.count || pair.coefficient !== a.coefficient || pair.reason !== a.reason
        || !reason(pair.pReason) || !reason(pair.intervalReason)
        || (pair.pValue === null ? pair.pReason === null || pair.adjustedPValue !== null || pair.significant !== null
          : !probability(pair.pValue) || pair.pReason !== null || !probability(pair.adjustedPValue)
            || pair.coefficient === null || pair.count < 3
            || pair.significant !== (pair.adjustedPValue <= 1 - request.definition.confidenceLevel))
        || (pair.confidenceInterval === null ? pair.intervalReason === null
          : !Array.isArray(pair.confidenceInterval) || pair.confidenceInterval.length !== 2
            || !pair.confidenceInterval.every(coefficient) || pair.confidenceInterval[0] > pair.confidenceInterval[1]
            || pair.intervalReason !== null)) return false;
    }
  }
  const ids = new Set<string>();
  return r.displayRows.every((row: unknown) => {
    if (!record(row) || typeof row.rowId !== "string" || !row.rowId.trim() || ids.has(row.rowId)
      || !Array.isArray(row.values) || row.values.length !== p || !row.values.every((v) => v === null || finite(v))) return false;
    ids.add(row.rowId);
    return true;
  });
}
