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
  estimator: "reml" | "ems" | "averageRange";
  chartDispersionType?: MsaChartDispersionType;
  calculationMode?: "dispersionMethodV1";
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
export interface MsaChartPreferences {
  section?: "overview" | "pattern" | "diagnostics";
  percentage?: "contributionPercent" | "studyPercent";
  facet?: string;
  operator?: string;
}
export interface MsaPresentation { schemaVersion: 1; layout: "msa-v1"; charts?: MsaChartPreferences }
export interface MsaChartLimits { center: number; lower: number; upper: number }
export interface MsaChartSubgroup {
  id: string; partId: string; seriesId: string;
  operator: string; part: string; third: string | null;
  count: number; mean: number; range: number | null; standardDeviation: number | null;
  observations: { rowId: string; value: number }[];
}
export interface MsaCharts {
  gauge: {
    subgroups: MsaChartSubgroup[]; nestedParts: boolean; interactionSupported: boolean;
    meanCenter: number; dispersionCenter: number | null;
    operatorMeans: { operator: string; third: string | null; mean: number; count: number }[];
    facetCenters: { third: string | null; mean: number; dispersion: number | null }[];
    meanLimits: MsaChartLimits | null; dispersionLimits: MsaChartLimits | null;
    limitsUnavailableReason: string | null;
  } | null;
  confusion: { operator: string; reference: string; rating: string; count: number }[];
  histogram: { bins: { lower: number; upper: number; count: number }[]; mean: number; reference: number } | null;
  stability: {
    individuals: MsaResponse["points"]; movingRanges: MsaResponse["points"];
    individualLimits: MsaChartLimits | null; movingRangeLimits: MsaChartLimits | null;
    limitsUnavailableReason: string | null;
  } | null;
}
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
  calculationMode?: MsaSettings["calculationMode"];
  model?: MsaModel;
  observations: number;
  iterations: number;
  convergenceScore: number | null;
  metrics: { code: string; value: number | null; unavailableReason: string | null }[];
  components: {
    source: string; variance: number; standardDeviation: number; studyVariation: number;
    contributionPercent: number | null; studyPercent: number | null; tolerancePercent: number | null; boundary: boolean;
  }[];
  agreements: { id?: string; operators?: string[]; comparison: string; inspected: number; matched: number; agreement: number; lower: number; upper: number; kappa: number | null }[];
  points: { rowId: string; x: number; y: number; group: string; fitted: number | null; lower: number | null; upper: number | null }[];
  dispersion: {
    chartType: MsaChartDispersionType;
    average: number | null;
    subgroups: { operator: string; part: string; third: string | null; count: number; value: number | null; unavailableReason: string | null }[];
  } | null;
  charts?: MsaCharts;
  exclusions: { rowId: string; reason: string }[];
  warnings: string[];
}
export const MSA_STUDIES: readonly MsaStudy[] = ["crossed", "advanced", "expanded", "attribute", "linearityBias", "stability", "destructive", "typeI"];
export const MSA_MODELS: readonly MsaModel[] = ["main", "crossed", "twoFactorInteractions", "nested", "crossedThenNested", "nestedThenCrossed"];
export const MSA_CATEGORIES = ["grr", "attribute", "linearityBias", "stability", "destructive", "typeI"] as const;
export type MsaCategory = typeof MSA_CATEGORIES[number];
export function msaCategory(study: MsaStudy): MsaCategory {
  return ["crossed", "advanced", "expanded"].includes(study) ? "grr" : study as MsaCategory;
}
export function msaEmsApplicable(definition: MsaDefinition): boolean {
  return definition.study !== "expanded" && !definition.roles.third
    && ["crossed", "nested"].includes(definition.settings.model);
}
/** Explicit method edits opt in; unrelated edits must never call this conversion. */
export function withMsaDispersion(definition: MsaDefinition, dispersion: MsaChartDispersionType): MsaDefinition {
  const range = dispersion === "range";
  return {
    ...definition,
    settings: {
      ...definition.settings, calculationMode: "dispersionMethodV1", chartDispersionType: dispersion,
      estimator: range ? "averageRange" : definition.settings.estimator === "averageRange" ? "reml" : definition.settings.estimator,
    },
  };
}
export function createMsaDefinition(response: FieldRef): MsaDefinition {
  return {
    kind: "msa", study: "crossed",
    roles: { response, part: null, operator: null, third: null, reference: null, order: null },
    settings: {
      model: "crossed", estimator: "reml", chartDispersionType: "standardDeviation", calculationMode: "dispersionMethodV1", confidenceLevel: 0.95, sigmaMultiplier: 6,
      tolerance: null, referenceValue: null, tolerancePortion: 0.2, historicalSigma: null,
      maxIterations: 200, convergenceLimit: 0.000001, missingPolicy: "exclude",
    },
  };
}
