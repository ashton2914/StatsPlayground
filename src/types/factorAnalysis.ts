import { isMultivariateField, multivariateKeys as keys, multivariateRecord as record, type MultivariateField } from "./multivariate";

export interface FactorAnalysisDefinition {
  kind: "factorAnalysis";
  variables: MultivariateField[];
  extraction: "maximumLikelihood" | "principalAxis";
  factorCount: number;
  rotation: "none" | "varimax";
}
export interface FactorAnalysisPresentation { schemaVersion: 1; layout: "factor-analysis-v1" }
export interface FactorAnalysisRequest {
  analysisKind: "factorAnalysis"; analysisId: string; datasetId: string;
  generation: number; configRevision: number; requestFingerprint: string;
  definition: FactorAnalysisDefinition;
}
export interface FactorAnalysisResult {
  totalRows: number; rowIds: string[]; iterations: number; converged: boolean; boundary: boolean;
  fit: { statistic: number; pValue: number } | null; df: number; eigenvalues: number[];
  loadings: number[][]; unrotated: number[][]; communalities: number[]; uniqueness: number[];
  ss: number[]; common: number[]; total: number[]; scoreCoefficients: number[][]; scores: number[][];
  reproduced: number[][]; residual: number[][]; rmsResidual: number;
}
export interface FactorAnalysisResponse extends Omit<FactorAnalysisRequest, "definition"> { result: FactorAnalysisResult }

export function createFactorAnalysisDefinition(variables: MultivariateField[]): FactorAnalysisDefinition {
  return { kind: "factorAnalysis", variables: structuredClone(variables), extraction: "maximumLikelihood", factorCount: 1, rotation: "varimax" };
}
const degrees = (p: number, k: number) => ((p-k)**2-p-k)/2;
const positive = (x: unknown): x is number => typeof x === "number" && Number.isSafeInteger(x) && x > 0;
export function isFactorAnalysisDefinition(v: unknown): v is FactorAnalysisDefinition {
  if (!record(v) || !keys(v, ["kind","variables","extraction","rotation","factorCount"]) || v.kind !== "factorAnalysis"
    || (v.extraction !== "maximumLikelihood" && v.extraction !== "principalAxis")
    || (v.rotation !== "varimax" && v.rotation !== "none") || !Array.isArray(v.variables)) return false;
  const p = v.variables.length;
  return p >= 3 && p <= 64 && positive(v.factorCount) && v.factorCount < p && degrees(p,v.factorCount) >= 0
    && v.variables.every(f => isMultivariateField(f) && f.type === "continuous")
    && new Set(v.variables.map(f => f.columnId)).size === p && new Set(v.variables.map(f => f.name)).size === p;
}
export function isFactorAnalysisResponse(v: unknown, q: FactorAnalysisRequest): v is FactorAnalysisResponse {
  if (!record(v) || v.analysisKind !== q.analysisKind || v.analysisId !== q.analysisId || v.datasetId !== q.datasetId
    || v.generation !== q.generation || v.configRevision !== q.configRevision || v.requestFingerprint !== q.requestFingerprint
    || !record(v.result)) return false;
  const r = v.result, p = q.definition.variables.length, k = q.definition.factorCount;
  if (!positive(r.totalRows) || r.totalRows > 100000 || !Array.isArray(r.rowIds) || r.rowIds.length <= p
    || r.rowIds.length > r.totalRows || !r.rowIds.every(id => typeof id === "string" && !!id.trim())
    || new Set(r.rowIds).size !== r.rowIds.length || !positive(r.iterations) || r.iterations > 2000
    || typeof r.converged !== "boolean" || typeof r.boundary !== "boolean" || r.df !== degrees(p,k)) return false;
  const vector = (a: unknown, size: number): a is number[] => Array.isArray(a) && a.length === size && a.every(Number.isFinite);
  const matrix = (a: unknown, n: number, m: number) => Array.isArray(a) && a.length === n && a.every(row => vector(row,m));
  const nonnegative = (x: unknown): x is number => typeof x === "number" && Number.isFinite(x) && x >= 0;
  const testable = q.definition.extraction === "maximumLikelihood" && r.converged && !r.boundary && r.df > 0;
  return (testable ? record(r.fit) && nonnegative(r.fit.statistic) && nonnegative(r.fit.pValue) && r.fit.pValue <= 1 : r.fit === null)
    && vector(r.eigenvalues,p) && r.eigenvalues.every((x,i,a) => x > 0 && (!i || x <= a[i-1]))
    && vector(r.communalities,p) && vector(r.uniqueness,p) && nonnegative(r.rmsResidual)
    && [r.ss,r.common,r.total].every(a => vector(a,k) && a.every(nonnegative))
    && [r.loadings,r.unrotated,r.scoreCoefficients].every(a => matrix(a,p,k))
    && matrix(r.scores,r.rowIds.length,k) && matrix(r.reproduced,p,p) && matrix(r.residual,p,p);
}
