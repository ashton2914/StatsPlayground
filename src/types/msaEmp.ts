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
}
