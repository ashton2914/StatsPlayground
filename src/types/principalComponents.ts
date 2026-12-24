import { isMultivariateField, multivariateKeys as keys, multivariateRecord as record, type MultivariateField } from "./multivariate";

export interface PrincipalComponentsDefinition {
  kind: "principalComponents";
  variables: MultivariateField[];
  basis: "correlation" | "covariance";
  retention: { type: "count"; count: number } | { type: "cumulativeVariance"; percent: number };
}
export interface PrincipalComponentsPresentation { schemaVersion: 1; layout: "principal-components-v1" }
export interface PrincipalComponentsRequest {
  analysisKind: "principalComponents"; analysisId: string; datasetId: string;
  generation: number; configRevision: number; requestFingerprint: string;
  definition: PrincipalComponentsDefinition;
}
export interface PrincipalComponentsResult {
  totalRows: number; rowIds: string[]; missingCounts: number[]; nonFiniteCounts: number[];
  means: number[]; scales: number[]; rank: number; retained: number;
  eigenvalues: number[]; explained: number[]; cumulative: number[];
  coefficients: number[][]; loadings: number[][]; scores: number[][];
  biplotRows: number[][]; biplotVariables: number[][];
}
export interface PrincipalComponentsResponse extends Omit<PrincipalComponentsRequest, "definition"> {
  result: PrincipalComponentsResult;
}
export function createPrincipalComponentsDefinition(variables: MultivariateField[]): PrincipalComponentsDefinition {
  return { kind: "principalComponents", variables: structuredClone(variables), basis: "correlation",
    retention: { type: "cumulativeVariance", percent: 95 } };
}
const integer = (x: unknown, max: number): x is number => typeof x === "number" && Number.isInteger(x) && x >= 1 && x <= max;
export function isPrincipalComponentsDefinition(v: unknown): v is PrincipalComponentsDefinition {
  if (!record(v) || !keys(v, ["kind", "variables", "basis", "retention"]) || v.kind !== "principalComponents"
    || (v.basis !== "correlation" && v.basis !== "covariance") || !Array.isArray(v.variables)
    || v.variables.length < 2 || v.variables.length > 64 || !v.variables.every(f => isMultivariateField(f) && f.type === "continuous")
    || new Set(v.variables.map(f => f.columnId)).size !== v.variables.length
    || new Set(v.variables.map(f => f.name)).size !== v.variables.length || !record(v.retention)) return false;
  const r = v.retention;
  return r.type === "count" ? keys(r, ["type", "count"]) && integer(r.count, v.variables.length)
    : r.type === "cumulativeVariance" && keys(r, ["type", "percent"]) && typeof r.percent === "number" && r.percent > 0 && r.percent <= 100;
}
export function isPrincipalComponentsResponse(v: unknown, request: PrincipalComponentsRequest): v is PrincipalComponentsResponse {
  if (!record(v) || v.analysisKind !== request.analysisKind || v.analysisId !== request.analysisId
    || v.datasetId !== request.datasetId || v.generation !== request.generation || v.configRevision !== request.configRevision
    || v.requestFingerprint !== request.requestFingerprint || !record(v.result)) return false;
  const r = v.result, p = request.definition.variables.length;
  if (!integer(r.totalRows, 100000) || !Array.isArray(r.rowIds) || r.rowIds.length < 2 || r.rowIds.length > r.totalRows
    || !r.rowIds.every(id => typeof id === "string" && !!id.trim()) || new Set(r.rowIds).size !== r.rowIds.length
    || !integer(r.rank, Math.min(p, r.rowIds.length - 1)) || !integer(r.retained, r.rank)) return false;
  const n = r.rowIds.length, k = r.retained, excluded = r.totalRows - n;
  const vector = (a: unknown, length = p): a is number[] => Array.isArray(a) && a.length === length && a.every(Number.isFinite);
  const matrix = (a: unknown, rows: number): a is number[][] => Array.isArray(a) && a.length === rows && a.every(row => vector(row, k));
  return [r.missingCounts, r.nonFiniteCounts].every(a => vector(a) && a.every(x => Number.isInteger(x) && x >= 0 && x <= excluded))
    && vector(r.means) && vector(r.scales) && r.scales.every(x => x > 0)
    && vector(r.eigenvalues) && r.eigenvalues.every((x,i,a) => x >= 0 && (!i || x <= a[i-1]))
    && vector(r.explained) && vector(r.cumulative) && r.cumulative[p-1] === 100
    && r.cumulative.every((x,i,a) => x >= 0 && x <= 100 && (!i || x >= a[i-1]))
    && matrix(r.coefficients,p) && matrix(r.loadings,p) && r.loadings.every(row => row.every(x => Math.abs(x) <= 1))
    && matrix(r.scores,n) && matrix(r.biplotRows,n) && matrix(r.biplotVariables,p);
}
