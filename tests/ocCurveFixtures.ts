import { createOcCurveDocument } from "@/components/analysis/adapters/ocCurveAnalysisAdapter";
import type { DatasetMeta } from "@/types/data";
import type { OcCurveDefinition, OcCurvePoint, OcCurveRequest, OcCurveResponse, OcProbability } from "@/types/ocCurve";

export const ocDataset: DatasetMeta = { id: "empty", name: "Sampling context", sourcePath: null,
  sourceType: "manual", rowCount: 0, colCount: 0, generation: 4, createdAt: "now", updatedAt: "now" };
export const ocDefinition: OcCurveDefinition = {
  kind: "ocCurve", model: { type: "binomial" },
  plans: [{ id: "a", name: "A", sampleSize: 1, acceptanceNumber: 0 }],
  plotRange: { lowerPercent: 0, upperPercent: 100 },
  evaluationPoints: [{ kind: "fraction", value: 0.25 }, { kind: "fraction", value: 0.5 }],
  riskPoints: { aql: { kind: "fraction", value: 0.25 }, ltpd: { kind: "fraction", value: 0.5 },
    alphaTarget: 0.25, betaTarget: 0.5 },
};
export const ocDocument = createOcCurveDocument("oc-1", "Sampling comparison",
  { sourceDatasetId: ocDataset.id, definition: ocDefinition }, "now");
const probability = (value: number): OcProbability => ({ value, logValue: value === 0 ? null : Math.log(value), underflowed: false });
const point = (fractionNonconforming: number, acceptance: number, rejection: number) => ({
  fractionNonconforming, lotNonconforming: null, acceptance: probability(acceptance), rejection: probability(rejection),
});
export function ocResponse(request: OcCurveRequest): OcCurveResponse {
  const { definition: _definition, ...identity } = request;
  const aql = point(0.25, 0.75, 0.25), ltpd = point(0.5, 0.5, 0.5);
  return { ...identity, result: { plans: [{
    planId: "a", sampleSize: 1, acceptanceNumber: 0, rejectionNumber: 1,
    curve: [point(0, 1, 0), aql, ltpd, point(1, 0, 1)], evaluations: [aql, ltpd],
    risks: { aql, ltpd, alpha: aql.rejection, beta: ltpd.acceptance,
      alphaMeetsTarget: true, betaMeetsTarget: true, meetsTargets: true },
  }], comparison: { leastInspectionPlanIds: ["a"], lowestProducerRiskPlanIds: ["a"],
    lowestConsumerRiskPlanIds: ["a"], plansMeetingTargets: ["a"],
    recommendedPlanIds: ["a"], inspectionProtectionTradeoffPlans: null, producerConsumerTradeoffPlans: null,
    inspectionProtectionTradeoff: false, producerConsumerTradeoff: false } } };
}

export type OcScenario = "default" | "comparison" | "noTargets" | "noMatch" | "oneTarget" | "noRisks" | "finite";
export function ocScenarioDocument(scenario: OcScenario) {
  const definition = structuredClone(ocDefinition);
  if (scenario === "comparison") {
    definition.plans = [
      { id: "a", name: "A", sampleSize: 1, acceptanceNumber: 0 },
      { id: "b", name: "B", sampleSize: 2, acceptanceNumber: 0 },
      { id: "c", name: "C", sampleSize: 2, acceptanceNumber: 0 },
      { id: "d", name: "D", sampleSize: 3, acceptanceNumber: 0 },
    ];
    definition.riskPoints!.alphaTarget = 0.5;
    definition.riskPoints!.betaTarget = 0.3;
  }
  if (scenario === "noTargets") {
    definition.riskPoints!.alphaTarget = null;
    definition.riskPoints!.betaTarget = null;
  }
  if (scenario === "oneTarget") definition.riskPoints!.betaTarget = null;
  if (scenario === "noMatch") definition.riskPoints!.betaTarget = 0.49;
  if (scenario === "noRisks") definition.riskPoints = null;
  if (scenario === "finite") {
    definition.model = { type: "hypergeometric", lotSize: 4 };
    definition.plotRange.upperPercent = 1;
    definition.evaluationPoints = [{ kind: "lotCount", value: 1 }, { kind: "lotCount", value: 2 }];
    definition.riskPoints!.aql = { kind: "lotCount", value: 1 };
    definition.riskPoints!.ltpd = { kind: "lotCount", value: 2 };
  }
  return { ...ocDocument, definition };
}

export function ocScenarioResponse(request: OcCurveRequest, scenario: OcScenario): OcCurveResponse {
  const response = ocResponse(request);
  if (scenario === "comparison") {
    const base = response.result.plans[0];
    response.result.plans = [
      base,
      ...([["b", 2, 0.4375, 0.25], ["c", 2, 0.4375, 0.25], ["d", 3, 0.578125, 0.125]] as const).map(
        ([id, n, alpha, beta]) => {
          const aql = point(0.25, 1 - alpha, alpha);
          const ltpd = point(0.5, beta, 1 - beta);
          return { ...base, planId: id, sampleSize: n,
            curve: [point(0, 1, 0), aql, ltpd, point(1, 0, 1)], evaluations: [aql, ltpd],
            risks: { aql, ltpd, alpha: aql.rejection, beta: ltpd.acceptance,
              alphaMeetsTarget: id !== "d", betaMeetsTarget: true, meetsTargets: id !== "d" } };
        }),
    ];
    base.risks!.betaMeetsTarget = false;
    base.risks!.meetsTargets = false;
    response.result.comparison = {
      leastInspectionPlanIds: ["a"], lowestProducerRiskPlanIds: ["a"], lowestConsumerRiskPlanIds: ["d"],
      plansMeetingTargets: ["b", "c"], recommendedPlanIds: ["b", "c"],
      inspectionProtectionTradeoff: true, producerConsumerTradeoff: true,
      inspectionProtectionTradeoffPlans: ["a", "b"], producerConsumerTradeoffPlans: ["a", "b"],
    };
  }
  const risks = response.result.plans[0].risks!;
  if (scenario === "noTargets" || scenario === "noRisks") {
    risks.alphaMeetsTarget = null;
    risks.betaMeetsTarget = null;
    risks.meetsTargets = null;
    response.result.comparison.plansMeetingTargets = null;
    response.result.comparison.recommendedPlanIds = null;
  }
  if (scenario === "oneTarget") risks.betaMeetsTarget = null;
  if (scenario === "noMatch") {
    risks.betaMeetsTarget = false;
    risks.meetsTargets = false;
    response.result.comparison.plansMeetingTargets = [];
    response.result.comparison.recommendedPlanIds = [];
  }
  if (scenario === "noRisks") {
    response.result.plans[0].risks = null;
    response.result.comparison.lowestProducerRiskPlanIds = [];
    response.result.comparison.lowestConsumerRiskPlanIds = [];
  }
  if (scenario === "finite") {
    const convert = (p: OcCurvePoint) => ({ ...p, lotNonconforming: p.fractionNonconforming * 4 });
    const plan = response.result.plans[0];
    plan.curve = [convert(plan.curve[0])];
    plan.evaluations = plan.evaluations.map(convert);
    risks.aql = convert(risks.aql);
    risks.ltpd = convert(risks.ltpd);
  }
  return response;
}
