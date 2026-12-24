import type { FieldRef } from "@/graphCore/types";

export const CONTROL_CHART_TYPES = ["imr", "xbarR", "xbarS", "run", "p", "np", "c", "u", "ewma", "cusum"] as const;
export type ControlChartType = typeof CONTROL_CHART_TYPES[number];
export const SPC_RULES = ["beyond3", "run9", "trend6", "alternating14", "twoOfThree2", "fourOfFive1", "within15", "outside8", "run8"] as const;
export type SpcRule = typeof SPC_RULES[number];
export const SPC_PRESETS: Record<"basic" | "nelson" | "westernElectric", SpcRule[]> = {
  basic: ["beyond3"],
  nelson: SPC_RULES.slice(0, 8),
  westernElectric: ["beyond3", "twoOfThree2", "fourOfFive1", "run8"],
};
const RULES_BY_CHART: Record<ControlChartType, readonly SpcRule[]> = {
  imr: SPC_RULES, xbarR: SPC_RULES, xbarS: SPC_RULES,
  run: ["run9", "trend6", "alternating14", "run8"],
  p: ["beyond3", "trend6", "alternating14"], np: ["beyond3", "trend6", "alternating14"],
  c: ["beyond3", "trend6", "alternating14"], u: ["beyond3", "trend6", "alternating14"],
  ewma: [], cusum: [],
};
export function eligibleSpcRules(type: ControlChartType): SpcRule[] {
  return [...RULES_BY_CHART[type]];
}
export function spcPresets(type: ControlChartType): typeof SPC_PRESETS {
  const eligible = eligibleSpcRules(type);
  return {
    basic: SPC_PRESETS.basic.filter((r) => eligible.includes(r)),
    nelson: SPC_PRESETS.nelson.filter((r) => eligible.includes(r)),
    westernElectric: SPC_PRESETS.westernElectric.filter((r) => eligible.includes(r)),
  };
}
export function controlChartSettings(definition: ControlChartDefinition): ImrSettings | null | undefined {
  return definition.imr ?? definition.spc;
}
export interface ImrSettings {
  rules: SpcRule[]; measurement: string; units: string; source: string;
  lsl: number | null; usl: number | null; metadata: FieldRef[]; showNavigator: boolean;
}
export function createImrSettings(): ImrSettings {
  return { rules: [...SPC_PRESETS.basic], measurement: "", units: "", source: "", lsl: null, usl: null, metadata: [], showNavigator: false };
}
export function isValidImrSettings(definition: ControlChartDefinition): boolean {
  if (!CONTROL_CHART_TYPES.includes(definition.chartType)) return false;
  if (definition.imr != null && (definition.chartType !== "imr" || definition.spc != null)) return false;
  const s = controlChartSettings(definition);
  if (s == null) return true;
  if (typeof s !== "object" || Array.isArray(s)) return false;
  const keys = Object.keys(createImrSettings());
  return Object.keys(s).length === keys.length && Object.keys(s).every((k) => keys.includes(k))
    && Array.isArray(s.rules) && s.rules.every((r) => eligibleSpcRules(definition.chartType).includes(r)) && new Set(s.rules).size === s.rules.length
    && (definition.chartType === "imr" || s.lsl === null && s.usl === null)
    && [s.measurement, s.units, s.source].every((v) => typeof v === "string" && Array.from(v).length <= 256)
    && [s.lsl, s.usl].every((v) => v === null || typeof v === "number" && Number.isFinite(v))
    && (s.lsl === null || s.usl === null || s.lsl < s.usl)
    && typeof s.showNavigator === "boolean" && Array.isArray(s.metadata) && s.metadata.length <= 6
    && s.metadata.every((f) => f && typeof f.name === "string" && f.name.trim().length > 0 && Array.from(f.name).length <= 256
      && ["continuous", "nominal", "ordinal"].includes(f.type)
      && Object.keys(f).every((k) => ["name", "type", "columnId"].includes(k))
      && (f.columnId === undefined || typeof f.columnId === "string"))
    && new Set(s.metadata.map((f) => f.name)).size === s.metadata.length;
}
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
  imr?: ImrSettings | null;
  spc?: ImrSettings | null;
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
  sampleSize?: number; sourceCount?: number; standardizedValue?: number;
}
export interface ControlChartSummary {
  subgroupCount: number;
  sampleSize: { minimum: number; maximum: number; constant: boolean } | null;
  totalInspected: number | null; totalDefective: number | null; pooledP: number | null;
  totalDefects: number | null; totalOpportunity: number | null;
  validation: { code: string; status: "checked" | "requiresReview"; affectedCount: number; observations: number[] }[];
}
export interface ControlChartSeries { code: string; points: ControlChartPoint[] }
export interface ImrRuleHit { rule: SpcRule; start: number; end: number }
export interface ImrDiagnostics {
  mean: number; averageMr: number; sigma: number; flaggedPoints: number;
  movingRangeSignals: number; specificationExceedances: number; hits: ImrRuleHit[];
}
export interface SpcDiagnostics {
  code: string; rules: SpcRule[]; hits: ImrRuleHit[]; flaggedPoints: number;
  sigma: number | null; warnings: string[];
  criteria?: SpcRuleCriterion[];
}
export interface SpcRuleCriterion {
  rule: SpcRule; basis: "plotted" | "standardized" | "ordered";
  windowLength: number; lower: number | null; upper: number | null; available: boolean;
}
export interface ControlChartSelection { code: string; index: number; offset: number }
export interface ControlChartInspection {
  request: ControlChartRequest;
  rows: { rowId: string; values: { column: string; value: string | null; truncated: boolean }[] }[];
  selection?: ControlChartSelection;
  totalRows?: number;
}
export interface ControlChartResponse extends Omit<ControlChartRequest, "definition"> {
  chartType: ControlChartType; observations: number;
  charts: ControlChartSeries[]; warnings: string[];
  imr?: ImrDiagnostics | null;
  spc?: SpcDiagnostics[];
  summary?: ControlChartSummary;
}
export function withControlChartType(definition: ControlChartDefinition, chartType: ControlChartType): ControlChartDefinition {
  const { memory, imr, spc, ...base } = definition;
  const previous = imr ?? spc;
  const settings = previous ? { ...previous, rules: previous.rules.filter((r) => eligibleSpcRules(chartType).includes(r)),
    lsl: chartType === "imr" ? previous.lsl : null, usl: chartType === "imr" ? previous.usl : null } : null;
  const baseline = { targetMean: memory?.targetMean ?? NaN, sigma: memory?.sigma ?? NaN };
  return { ...base, chartType,
    ...(settings ? chartType === "imr" ? { imr: settings } : { spc: settings } : {}),
    ...(chartType === "ewma" ? { memory: { ...baseline, method: "ewma" as const, lambda: 0.2, limitMultiplier: 3 } }
      : chartType === "cusum" ? { memory: { ...baseline, method: "cusum" as const, referenceValue: 0.5, decisionInterval: 5 } } : {}),
    subgroup: ["xbarR", "xbarS"].includes(chartType) ? definition.subgroup : null,
    sampleSizeColumn: ["p", "np", "u"].includes(chartType) ? definition.sampleSizeColumn : null };
}
export function createControlChartDefinition(response: FieldRef, chartType: ControlChartType = "imr"): ControlChartDefinition {
  return withControlChartType({ kind: "controlChart", chartType: "imr", response, subgroup: null,
    order: null, sampleSizeColumn: null, sampleSize: 1 }, chartType);
}
