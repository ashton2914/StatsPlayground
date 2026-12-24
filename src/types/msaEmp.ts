import type { MsaResponse } from "./msa";

export interface MsaEmpReportSettings {
  schemaVersion: 1;
  alpha: number;
  includeInteractionsInReproducibility: boolean;
  measurementIncrement: number | null;
  lowerTolerance: number | null;
  upperTolerance: number | null;
  shiftProfile?: import("./msaEmpShift").MsaEmpShiftSettings;
}

export const MSA_EMP_REPORT_DEFAULTS:MsaEmpReportSettings = {
  schemaVersion:1,alpha:0.05,includeInteractionsInReproducibility:false,
  measurementIncrement:null,lowerTolerance:null,upperTolerance:null,
};

export interface MsaEmpDisplayPreferences {
  aiagLabels?: boolean;
  discriminationRatio?: boolean;
}

export interface MsaEmpComparisonDisplay {
  centerLine?: boolean;
  limits?: boolean;
  shading?: boolean;
  style?: "points" | "needles" | "connected";
}

export interface MsaLinearityDisplay {
  rawObservations?: boolean;
  fit?: boolean;
  confidenceCurves?: boolean;
  overallMeanBias?: boolean;
  averageBias?: boolean;
}

export interface MsaBiasTest {
  reference: number | null;
  observations: number;
  bias: number;
  standardError: number | null;
  degreesOfFreedom: number;
  tRatio: number | null;
  lower: number | null;
  upper: number | null;
  pValue: number | null;
}

export interface MsaLinearityReport {
  confidenceLevel: number;
  observations: number;
  exclusions: MsaResponse["exclusions"];
  statistics: MsaResponse["metrics"];
  anova: { source: string; degreesOfFreedom: number; sumSquares: number; meanSquare: number | null; fRatio: number | null; pValue: number | null }[];
  overallBias: MsaBiasTest | null;
  averageBias: MsaBiasTest[];
  points: MsaResponse["points"];
  warnings: string[];
  unavailableReason: string | null;
}

export interface MsaEmpComparison {
  factor: "operator";
  method: "mean" | "range" | "variance";
  alpha: number;
  denominatorDf: number | null;
  center: number | null;
  criticalMethod: "studentT" | "fRatio" | "jointHalton" | null;
  calibrationSamples: number;
  groups: { level: string; value: number; lower: number; upper: number; decision: "below" | "within" | "above" }[];
  unavailableReason: string | null;
}

export interface MsaEmpDiscriminationRatio {
  source: string;
  value: number | null;
  unavailableReason: string | null;
}

export interface MsaEmpGrrReport {
  convention: "emp" | "aiag";
  includesInteractions: boolean;
  modelVariance: number;
  excludedInteractionVariance: number;
  components: MsaResponse["components"];
  statistics: MsaResponse["metrics"];
  discriminationRatios: MsaEmpDiscriminationRatio[];
}

export interface MsaEmpResolutionReport {
  currentIncrement: number | null;
  incrementSource: "explicit" | "inferred" | null;
  lowerBoundIncrement: number;
  smallestEffectiveIncrement: number;
  largestEffectiveIncrement: number;
  recommendation: "belowLowerBound" | "finerThanNecessary" | "effective" | "tooCoarse" | "unavailable";
  unavailableReason: string | null;
}

export interface MsaEmpReports {
  schemaVersion: 1;
  empGaugeRr: MsaEmpGrrReport;
  aiagGaugeRr: MsaEmpGrrReport;
  effectiveResolution: MsaEmpResolutionReport;
  comparisons: { bias: MsaEmpComparison; testRetest: MsaEmpComparison };
  linearity: MsaLinearityReport;
  misclassification: MsaEmpMisclassificationReport;
}

export interface MsaEmpMisclassificationReport {
  mean: number;
  partVariance: number;
  measurementVariance: number;
  lower: number | null;
  upper: number | null;
  toleranceWidth: number | null;
  method: "normal" | "normalDegenerate" | "normalAdaptiveQuadrature";
  probabilities: MsaResponse["metrics"];
  unavailableReason: string | null;
}
