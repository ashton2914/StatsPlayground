import type { FieldRef } from "@/graphCore/types";

export const CONTROL_CHART_TYPES = ["imr", "xbarR", "xbarS", "run", "p", "np", "c", "u"] as const;
export type ControlChartType = typeof CONTROL_CHART_TYPES[number];
export interface ControlChartDefinition {
  kind: "controlChart";
  chartType: ControlChartType;
  response: FieldRef;
  subgroup: FieldRef | null;
  order: FieldRef | null;
  sampleSizeColumn: FieldRef | null;
  sampleSize: number;
}
export interface ControlChartPresentation { schemaVersion: 1; layout: "control-chart-v1" }
export interface ControlChartRequest {
  analysisKind: "controlChart"; analysisId: string; datasetId: string;
  generation: number; configRevision: number; requestFingerprint: string;
  definition: ControlChartDefinition;
}
export interface ControlChartPoint {
  label: string; rowIds: string[]; value: number; center: number;
  lower: number | null; upper: number | null; count: number; beyondLimits: boolean;
}
export interface ControlChartSeries { code: string; points: ControlChartPoint[] }
export interface ControlChartResponse extends Omit<ControlChartRequest, "definition"> {
  chartType: ControlChartType; observations: number;
  charts: ControlChartSeries[]; warnings: string[];
}
export function createControlChartDefinition(response: FieldRef): ControlChartDefinition {
  return { kind: "controlChart", chartType: "imr", response, subgroup: null,
    order: null, sampleSizeColumn: null, sampleSize: 1 };
}
