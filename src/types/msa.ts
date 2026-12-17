import type { FieldRef } from "@/graphCore/types";
import type { MsaEmpDisplayPreferences, MsaEmpReports, MsaEmpReportSettings } from "./msaEmp";

export function msaToleranceError(settings: MsaSettings): "invalidEndpoints" | "conflictingWidth" | null {
  const options = settings.empReports;
  if (!options) return null;
  const { lowerTolerance: lower, upperTolerance: upper } = options;
  if ([lower, upper].some((value) => value !== null && !Number.isFinite(value))) return "invalidEndpoints";
  if (lower === null || upper === null) return null;
  const width = upper - lower;
  if (!(width > 0) || !Number.isFinite(width)) return "invalidEndpoints";
  if (settings.tolerance !== null && (!Number.isFinite(settings.tolerance)
    || Math.abs(settings.tolerance - width) > 16 * Number.EPSILON * Math.max(Math.abs(settings.tolerance), width))) {
    return "conflictingWidth";
  }
  return null;
}

export type MsaStudy = "crossed" | "advanced" | "expanded" | "attribute" | "linearityBias" | "stability" | "destructive" | "typeI";
export type MsaModel = "main" | "crossed" | "twoFactorInteractions" | "nested" | "crossedThenNested" | "nestedThenCrossed";
export type MsaChartDispersionType = "range" | "standardDeviation";
export const MSA_METHODS = ["emp", "grr", "typeI"] as const;
export type MsaMethod = typeof MSA_METHODS[number];
export interface MsaRoles {
  response: FieldRef;
  part: FieldRef | null;
  operator: FieldRef | null;
  third: FieldRef | null;
  reference: FieldRef | null;
  order: FieldRef | null;
}
export interface MsaSettings {
  typeICriteria?: MsaTypeICriteria;
  empReports?: MsaEmpReportSettings;
  model: MsaModel;
  estimator: "reml" | "ems" | "averageRange" | "auto";
  method?: MsaMethod;
  chartDispersionType?: MsaChartDispersionType;
  calculationMode?: "dispersionMethodV1" | "jmpMethodV1";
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
export interface MsaTypeICriteria { conditionalMinimum: number; passMinimum: number }
export const MSA_TYPE_I_CRITERIA: Readonly<MsaTypeICriteria> = { conditionalMinimum: 1, passMinimum: 1.33 };
export interface MsaTypeIReport {
  status: "pass" | "conditional" | "fail" | "notAssessed";
  reason: string | null;
  criteria: MsaTypeICriteria;
  confidenceLevel: number;
  mean: number; reference: number; bias: number; standardDeviation: number;
  cg: number | null; cgk: number | null;
  endpointChange: number;
  trendSlope: number | null; trendLower: number | null; trendUpper: number | null; trendReason: string | null;
  qq: { quantile: number; value: number; rowId: string }[];
  skewness: number | null; excessKurtosis: number | null; distributionReason: string | null;
  recommendations: string[];
}
export interface MsaDefinition {
  kind: "msa";
  study: MsaStudy;
  roles: MsaRoles;
  settings: MsaSettings;
}
export interface MsaChartPreferences {
  comparisons?: import("./msaEmp").MsaEmpComparisonDisplay;
  linearity?: import("./msaEmp").MsaLinearityDisplay;
  diagnostics?: MsaDiagnosticDisplayOptions;
  emp?: MsaEmpDisplayPreferences;
  section?: "overview" | "pattern" | "diagnostics";
  percentage?: "contributionPercent" | "studyPercent";
  facet?: string;
  operator?: string;
}
export interface MsaDiagnosticDisplayOptions {
  centerLine?: boolean;
  connectPoints?: boolean;
  limits?: boolean;
  limitLabels?: boolean;
  shading?: boolean;
  separators?: boolean;
  rawObservations?: boolean;
}
export const MSA_DIAGNOSTIC_DEFAULTS: Required<MsaDiagnosticDisplayOptions> = {
  centerLine:true,connectPoints:true,limits:true,limitLabels:true,
  shading:false,separators:false,rawObservations:false,
};
export type MsaLauncher = "msa" | "variabilityGauge";
export interface MsaPresentation { schemaVersion: 1; layout: "msa-v1"; launcher?: MsaLauncher; charts?: MsaChartPreferences }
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
export interface MsaNestedAnovaRow {
  source: string;
  sumSquares: number;
  degreesOfFreedom: number;
  meanSquare: number | null;
  fRatio: number | null;
  denominatorSource: string | null;
  denominatorDegreesOfFreedom: number | null;
  pValue: number | null;
  significant: boolean | null;
  unavailableReason: string | null;
}
export interface MsaNestedReport {
  dominantMeasurementSource: "repeatability" | "reproducibility" | "equal";
  significanceLevel: number;
  anova: { rows: MsaNestedAnovaRow[]; unavailableReason: string | null };
}
export interface MsaResponse extends Omit<MsaRequest, "definition"> {
  nested?: MsaNestedReport;
  typeI?: MsaTypeIReport;
  study: MsaStudy;
  estimator: string;
  calculationMode?: MsaSettings["calculationMode"];
  model?: MsaModel;
  method?: MsaMethod;
  emp?: MsaEmpResults;
  empReports?: MsaEmpReports;
  empShiftBasis?: import("./msaEmpShift").MsaEmpShiftBasis;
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
export interface MsaEmpResults {
  basis: "ranges" | "varianceComponents";
  testRetestError: number;
  degreesOfFreedom: number | null;
  probableError: number;
  intraclassNoBias: number | null;
  intraclassWithBias: number | null;
  intraclassWithInteraction: number | null;
  biasImpact: number | null;
  biasInteractionImpact: number | null;
  potentialClass: number | null;
  currentClass: number | null;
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
export function msaMethod(definition: MsaDefinition): MsaMethod | undefined {
  return definition.settings.method ?? (msaCategory(definition.study) === "grr" ? "grr" : definition.study === "typeI" ? "typeI" : undefined);
}
export function hasDistinctMsaRoles(roles: MsaDefinition["roles"]): boolean {
  const fields = Object.values(roles).filter((field) => field != null);
  return fields.every((field) => field.name.trim().length > 0)
    && new Set(fields.map((field) => field.name)).size === fields.length;
}
export function withMsaMethod(definition: MsaDefinition, method: MsaMethod): MsaDefinition {
  const typeI = method === "typeI";
  const model = definition.settings.model;
  const third = !!definition.roles.third || ["crossedThenNested", "nestedThenCrossed"].includes(model);
  let estimator = definition.settings.estimator;
  if (method === "emp") estimator = "auto";
  else if (typeI || estimator === "auto"
    || estimator === "averageRange" && (definition.settings.method !== "grr" || model !== "crossed" || third)
    || estimator === "ems" && (third || !["crossed", "nested"].includes(model))) estimator = "reml";
  const settings: MsaSettings = {
    ...definition.settings,
    method,
    calculationMode: "jmpMethodV1",
    estimator,
  };
  if (method !== "emp") delete settings.empReports;
  if (!typeI) delete settings.typeICriteria;
  return {
    ...definition,
    study: typeI ? "typeI" : third ? "expanded" : model === "crossed" ? "crossed" : "advanced",
    roles: {
      ...definition.roles,
      part: typeI ? null : definition.roles.part,
      operator: typeI ? null : definition.roles.operator,
      third: typeI ? null : definition.roles.third,
      reference: method === "emp" && definition.roles.reference?.type === "continuous" ? definition.roles.reference : null,
      order: null,
    },
    settings,
  };
}
/** Explicit method edits opt in; unrelated edits must never call this conversion. */
export function withMsaDispersion(definition: MsaDefinition, dispersion: MsaChartDispersionType): MsaDefinition {
  if (definition.settings.calculationMode === "jmpMethodV1") {
    return { ...definition, settings: { ...definition.settings, chartDispersionType: dispersion } };
  }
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
