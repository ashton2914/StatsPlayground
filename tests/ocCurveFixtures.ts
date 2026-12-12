import { createOcCurveDocument } from "@/components/analysis/adapters/ocCurveAnalysisAdapter";
import type { DatasetMeta } from "@/types/data";
import type { OcCurveDefinition, OcCurveRequest, OcCurveResponse, OcProbability } from "@/types/ocCurve";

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
    inspectionProtectionTradeoff: false, producerConsumerTradeoff: false } } };
}
