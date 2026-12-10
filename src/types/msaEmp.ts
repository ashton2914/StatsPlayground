import type { MsaResponse } from "./msa";

export interface MsaEmpReportSettings {
  schemaVersion: 1;
  alpha: number;
  includeInteractionsInReproducibility: boolean;
  measurementIncrement: number | null;
  lowerTolerance: number | null;
  upperTolerance: number | null;
}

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
}
