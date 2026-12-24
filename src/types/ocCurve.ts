export type OcCurveModel = { type: "binomial" } | { type: "hypergeometric"; lotSize: number };
export type OcQualityLevel = { kind: "fraction"; value: number } | { kind: "lotCount"; value: number };
export interface OcCurvePlan { id: string; name: string; sampleSize: number; acceptanceNumber: number }
export interface OcRiskPoints {
  aql: OcQualityLevel; ltpd: OcQualityLevel; alphaTarget: number | null; betaTarget: number | null;
}
export interface OcCurveDefinition {
  kind: "ocCurve"; model: OcCurveModel; plans: OcCurvePlan[];
  plotRange: { lowerPercent: number; upperPercent: number };
  evaluationPoints: OcQualityLevel[]; riskPoints: OcRiskPoints | null;
}
export interface OcCurvePresentation { schemaVersion: 1; layout: "oc-curve-v1" }
export interface OcProbability { value: number; logValue: number | null; underflowed: boolean }
export interface OcCurvePoint {
  fractionNonconforming: number; lotNonconforming: number | null;
  acceptance: OcProbability; rejection: OcProbability;
}
export interface OcRiskResult {
  aql: OcCurvePoint; ltpd: OcCurvePoint; alpha: OcProbability; beta: OcProbability;
  alphaMeetsTarget: boolean | null; betaMeetsTarget: boolean | null; meetsTargets: boolean | null;
}
export interface OcCurvePlanResult {
  planId: string; sampleSize: number; acceptanceNumber: number; rejectionNumber: number;
  curve: OcCurvePoint[]; evaluations: OcCurvePoint[]; risks: OcRiskResult | null;
}
export interface OcCurveComparison {
  leastInspectionPlanIds: string[]; lowestProducerRiskPlanIds: string[]; lowestConsumerRiskPlanIds: string[];
  plansMeetingTargets: string[] | null; inspectionProtectionTradeoff: boolean; producerConsumerTradeoff: boolean;
  recommendedPlanIds: string[] | null;
  inspectionProtectionTradeoffPlans: [string, string] | null;
  producerConsumerTradeoffPlans: [string, string] | null;
}
export interface OcCurveResult { plans: OcCurvePlanResult[]; comparison: OcCurveComparison }
export interface OcCurveRequest {
  analysisKind: "ocCurve"; analysisId: string; datasetId: string; generation: number;
  configRevision: number; requestFingerprint: string; definition: OcCurveDefinition;
}
export interface OcCurveResponse extends Omit<OcCurveRequest, "definition"> { result: OcCurveResult }

export function isOcCurveResponse(value: unknown, request: OcCurveRequest): value is OcCurveResponse {
  if (!record(value) || value.analysisKind !== request.analysisKind || value.analysisId !== request.analysisId
    || value.datasetId !== request.datasetId || value.generation !== request.generation
    || value.configRevision !== request.configRevision || value.requestFingerprint !== request.requestFingerprint
    || !record(value.result) || !Array.isArray(value.result.plans)
    || value.result.plans.length !== request.definition.plans.length) return false;
  const validProbability = (p: unknown): boolean => record(p) && probability(p.value) && (
    p.value === 0 && p.logValue === null && p.underflowed === false
    || typeof p.logValue === "number" && Number.isFinite(p.logValue) && p.logValue <= 0
      && (p.value === 0 ? p.underflowed === true && p.logValue < 0 : p.underflowed === false)
  );
  const validPoint = (p: unknown): p is OcCurvePoint => record(p) && probability(p.fractionNonconforming)
    && (request.definition.model.type === "binomial" ? p.lotNonconforming === null
      : integer(p.lotNonconforming, 0, request.definition.model.lotSize))
    && validProbability(p.acceptance) && validProbability(p.rejection);
  const matchesLevel = (p: OcCurvePoint, level: OcQualityLevel) => level.kind === "fraction"
    ? p.fractionNonconforming === level.value : p.lotNonconforming === level.value;
  const nullableBoolean = (b: unknown) => b === null || typeof b === "boolean";
  if (!value.result.plans.every((plan, index) => {
    const expected = request.definition.plans[index], risk = request.definition.riskPoints;
    if (!record(plan) || plan.planId !== expected.id || plan.sampleSize !== expected.sampleSize
      || plan.acceptanceNumber !== expected.acceptanceNumber || plan.rejectionNumber !== expected.acceptanceNumber + 1
      || !Array.isArray(plan.curve) || plan.curve.length < 1 || plan.curve.length > 203 || !plan.curve.every(validPoint)
      || !Array.isArray(plan.evaluations) || plan.evaluations.length !== request.definition.evaluationPoints.length
      || !plan.evaluations.every((p, i) => validPoint(p) && matchesLevel(p, request.definition.evaluationPoints[i]))) return false;
    if (!risk) return plan.risks === null;
    return record(plan.risks) && validPoint(plan.risks.aql) && matchesLevel(plan.risks.aql, risk.aql)
      && validPoint(plan.risks.ltpd) && matchesLevel(plan.risks.ltpd, risk.ltpd)
      && validProbability(plan.risks.alpha) && validProbability(plan.risks.beta)
      && nullableBoolean(plan.risks.alphaMeetsTarget) && nullableBoolean(plan.risks.betaMeetsTarget)
      && nullableBoolean(plan.risks.meetsTargets)
      && (risk.alphaTarget === null) === (plan.risks.alphaMeetsTarget === null)
      && (risk.betaTarget === null) === (plan.risks.betaMeetsTarget === null)
      && (risk.alphaTarget === null && risk.betaTarget === null) === (plan.risks.meetsTargets === null);
  })) return false;
  const comparison = value.result.comparison;
  const ids = new Set(request.definition.plans.map((p) => p.id));
  const validIds = (input: unknown): input is string[] => Array.isArray(input) && input.every((id) => typeof id === "string" && ids.has(id))
    && new Set(input).size === input.length;
  const validPair = (input: unknown, identified: unknown) => identified === true
    ? validIds(input) && input.length === 2 : identified === false && input === null;
  const risk = request.definition.riskPoints;
  const hasTargets = risk != null && (risk.alphaTarget !== null || risk.betaTarget !== null);
  if (!record(comparison)) return false;
  const qualifying = comparison.plansMeetingTargets, recommended = comparison.recommendedPlanIds;
  if (hasTargets ? !validIds(qualifying) || !validIds(recommended)
    || (qualifying.length === 0) !== (recommended.length === 0)
    || !recommended.every((id) => qualifying.includes(id))
    : qualifying !== null || recommended !== null) return false;
  return record(comparison) && validIds(comparison.leastInspectionPlanIds)
    && validIds(comparison.lowestProducerRiskPlanIds) && validIds(comparison.lowestConsumerRiskPlanIds)
    && validPair(comparison.inspectionProtectionTradeoffPlans, comparison.inspectionProtectionTradeoff)
    && validPair(comparison.producerConsumerTradeoffPlans, comparison.producerConsumerTradeoff);
}

function record(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}
function keys(value: Record<string, unknown>, expected: string[]): boolean {
  return Object.keys(value).length === expected.length
    && expected.every((key) => Object.prototype.hasOwnProperty.call(value, key));
}
function integer(value: unknown, min: number, max: number): value is number {
  return typeof value === "number" && Number.isSafeInteger(value) && value >= min && value <= max;
}
function probability(value: unknown): value is number {
  return typeof value === "number" && Number.isFinite(value) && value >= 0 && value <= 1;
}
function modelValid(value: unknown): value is OcCurveModel {
  return record(value) && (value.type === "binomial" && keys(value, ["type"])
    || value.type === "hypergeometric" && keys(value, ["type", "lotSize"]) && integer(value.lotSize, 1, 1_000_000));
}
function levelValid(model: OcCurveModel, value: unknown): value is OcQualityLevel {
  return record(value) && keys(value, ["kind", "value"]) && (model.type === "binomial"
    ? value.kind === "fraction" && probability(value.value)
    : value.kind === "lotCount" && integer(value.value, 0, model.lotSize));
}
export function isOcCurveDefinition(value: unknown): value is OcCurveDefinition {
  if (!record(value) || !keys(value, ["kind", "model", "plans", "plotRange", "evaluationPoints", "riskPoints"])
    || value.kind !== "ocCurve" || !modelValid(value.model) || !Array.isArray(value.plans)
    || value.plans.length < 1 || value.plans.length > 8 || !record(value.plotRange)
    || !keys(value.plotRange, ["lowerPercent", "upperPercent"])) return false;
  const { model, plotRange: range, plans } = value;
  const { lowerPercent: lower, upperPercent: upper } = range;
  if (typeof lower !== "number" || typeof upper !== "number" || !Number.isFinite(lower) || !Number.isFinite(upper)
    || lower < 0 || upper > 100 || lower >= upper) return false;
  if (model.type === "hypergeometric") {
    const percent = (count: number) => 100 * count / model.lotSize;
    let first = Math.ceil(lower * model.lotSize / 100), last = Math.floor(upper * model.lotSize / 100);
    if (first > 0 && percent(first - 1) >= lower) first--;
    else if (percent(first) < lower) first++;
    if (last < model.lotSize && percent(last + 1) <= upper) last++;
    else if (percent(last) > upper) last--;
    if (first > last) return false;
  }
  const ids = new Set<string>();
  for (const plan of plans) {
    if (!record(plan) || !keys(plan, ["id", "name", "sampleSize", "acceptanceNumber"])
      || typeof plan.id !== "string" || !plan.id.trim() || Array.from(plan.id).length > 80 || ids.has(plan.id)
      || typeof plan.name !== "string" || !plan.name.trim() || Array.from(plan.name).length > 80
      || !integer(plan.sampleSize, 1, model.type === "hypergeometric" ? Math.min(10_000, model.lotSize) : 10_000)
      || !integer(plan.acceptanceNumber, 0, plan.sampleSize)) return false;
    ids.add(plan.id);
  }
  if (!Array.isArray(value.evaluationPoints) || value.evaluationPoints.length > 8) return false;
  const levels = new Set<number>();
  for (const level of value.evaluationPoints) {
    if (!levelValid(model, level) || levels.has(level.value)) return false;
    levels.add(level.value);
  }
  const risk = value.riskPoints;
  return risk === null || record(risk) && keys(risk, ["aql", "ltpd", "alphaTarget", "betaTarget"])
    && levelValid(model, risk.aql) && levelValid(model, risk.ltpd) && risk.aql.value < risk.ltpd.value
    && (risk.alphaTarget === null || probability(risk.alphaTarget))
    && (risk.betaTarget === null || probability(risk.betaTarget));
}
export function createOcCurveDefinition(): OcCurveDefinition {
  return { kind: "ocCurve", model: { type: "binomial" },
    plans: [{ id: "plan-1", name: "A", sampleSize: 50, acceptanceNumber: 1 }],
    plotRange: { lowerPercent: 0, upperPercent: 10 }, evaluationPoints: [], riskPoints: null };
}
