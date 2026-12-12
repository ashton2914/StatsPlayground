import type { FieldRef } from "@/graphCore/types";

export const CONTROL_CHART_TYPES = ["imr", "xbarR", "xbarS", "run", "p", "np", "c", "u", "ewma", "cusum"] as const;
export type ControlChartType = typeof CONTROL_CHART_TYPES[number];
export type MemoryChartSettings = {
  method: "ewma"; targetMean: number; sigma: number; lambda: number; limitMultiplier: number;
} | {
  method: "cusum"; targetMean: number; sigma: number; referenceValue: number; decisionInterval: number;
};
export interface ControlChartDefinition {
  kind: "controlChart";
  chartType: ControlChartType;
  response: FieldRef;
  subgroup: FieldRef | null;
  order: FieldRef | null;
  sampleSizeColumn: FieldRef | null;
  sampleSize: number;
  memory?: MemoryChartSettings | null;
}
export function isValidControlChartMemory(definition: ControlChartDefinition): boolean {
  const { chartType, memory } = definition;
  if (chartType !== "ewma" && chartType !== "cusum") return memory == null;
  if (definition.subgroup != null || definition.sampleSizeColumn != null) return false;
  if (!memory || typeof memory !== "object" || Array.isArray(memory) || memory.method !== chartType) return false;
  const positive = (value: number) => Number.isFinite(value) && value > 0;
  if (!Number.isFinite(memory.targetMean) || !positive(memory.sigma)) return false;
  const keys = ["method", "targetMean", "sigma"];
  if (memory.method === "ewma") {
    keys.push("lambda", "limitMultiplier");
    if (!positive(memory.lambda) || memory.lambda > 1 || !positive(memory.limitMultiplier)) return false;
  } else {
    keys.push("referenceValue", "decisionInterval");
    if (!positive(memory.referenceValue) || !positive(memory.decisionInterval)) return false;
  }
  return Object.keys(memory).length === keys.length && Object.keys(memory).every((key) => keys.includes(key));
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
export function withControlChartType(definition: ControlChartDefinition, chartType: ControlChartType): ControlChartDefinition {
  const { memory, ...base } = definition;
  const baseline = { targetMean: memory?.targetMean ?? NaN, sigma: memory?.sigma ?? NaN };
  return { ...base, chartType,
    ...(chartType === "ewma" ? { memory: { ...baseline, method: "ewma" as const, lambda: 0.2, limitMultiplier: 3 } }
      : chartType === "cusum" ? { memory: { ...baseline, method: "cusum" as const, referenceValue: 0.5, decisionInterval: 5 } } : {}),
    subgroup: ["xbarR", "xbarS"].includes(chartType) ? definition.subgroup : null,
    sampleSizeColumn: ["p", "np", "u"].includes(chartType) ? definition.sampleSizeColumn : null };
}
export function createControlChartDefinition(response: FieldRef, chartType: ControlChartType = "imr"): ControlChartDefinition {
  return withControlChartType({ kind: "controlChart", chartType: "imr", response, subgroup: null,
    order: null, sampleSizeColumn: null, sampleSize: 1 }, chartType);
}
