import type { FieldRef } from "@/graphCore/types";

export type MsaStudy = "crossed" | "advanced" | "expanded" | "attribute" | "linearityBias" | "stability" | "destructive" | "typeI";
export type MsaModel = "main" | "crossed" | "twoFactorInteractions" | "nested" | "crossedThenNested" | "nestedThenCrossed";
export type MsaChartDispersionType = "range" | "standardDeviation";
export interface MsaRoles {
  response: FieldRef;
  part: FieldRef | null;
  operator: FieldRef | null;
  third: FieldRef | null;
  reference: FieldRef | null;
  order: FieldRef | null;
}
export interface MsaSettings {
  model: MsaModel;
  estimator: "reml" | "ems";
  chartDispersionType?: MsaChartDispersionType;
  confidenceLevel: number;
  sigmaMultiplier: number;
  tolerance: number | null;
  referenceValue: number | null;
  tolerancePortion: number;
  historicalSigma: number | null;
  maxIterations: number;
  convergenceLimit: number;
  missingPolicy: "exclude" | "error";
}
export interface MsaDefinition {
  kind: "msa";
  study: MsaStudy;
  roles: MsaRoles;
  settings: MsaSettings;
}
export interface MsaPresentation { schemaVersion: 1; layout: "msa-v1" }
export interface MsaRequest {
  analysisKind: "msa";
  analysisId: string;
  datasetId: string;
  generation: number;
  configRevision: number;
  requestFingerprint: string;
  definition: MsaDefinition;
}
export interface MsaResponse extends Omit<MsaRequest, "definition"> {
  study: MsaStudy;
  estimator: string;
  observations: number;
  iterations: number;
  convergenceScore: number | null;
  metrics: { code: string; value: number | null; unavailableReason: string | null }[];
  components: {
    source: string; variance: number; standardDeviation: number; studyVariation: number;
    contributionPercent: number | null; studyPercent: number | null; tolerancePercent: number | null; boundary: boolean;
  }[];
  agreements: { comparison: string; inspected: number; matched: number; agreement: number; lower: number; upper: number; kappa: number | null }[];
  points: { rowId: string; x: number; y: number; group: string; fitted: number | null; lower: number | null; upper: number | null }[];
  dispersion: {
    chartType: MsaChartDispersionType;
    average: number | null;
    subgroups: { operator: string; part: string; third: string | null; count: number; value: number | null; unavailableReason: string | null }[];
  } | null;
  exclusions: { rowId: string; reason: string }[];
  warnings: string[];
}
export const MSA_STUDIES: readonly MsaStudy[] = ["crossed", "advanced", "expanded", "attribute", "linearityBias", "stability", "destructive", "typeI"];
export const MSA_MODELS: readonly MsaModel[] = ["main", "crossed", "twoFactorInteractions", "nested", "crossedThenNested", "nestedThenCrossed"];
export function createMsaDefinition(response: FieldRef): MsaDefinition {
  return {
    kind: "msa", study: "crossed",
    roles: { response, part: null, operator: null, third: null, reference: null, order: null },
    settings: {
      model: "crossed", estimator: "reml", chartDispersionType: "range", confidenceLevel: 0.95, sigmaMultiplier: 6,
      tolerance: null, referenceValue: null, tolerancePortion: 0.2, historicalSigma: null,
      maxIterations: 200, convergenceLimit: 0.000001, missingPolicy: "exclude",
    },
  };
}
