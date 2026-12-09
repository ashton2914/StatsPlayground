import type { FieldRef } from "@/graphCore/types";

export interface ProcessScreeningDefinition {
  kind: "processScreening";
  responses: FieldRef[];
  order: FieldRef | null;
}

export interface ProcessScreeningPresentation {
  schemaVersion: 1;
  layout: "process-screening-v1";
}

export interface ProcessScreeningRequest {
  analysisKind: "processScreening";
  analysisId: string;
  datasetId: string;
  generation: number;
  configRevision: number;
  requestFingerprint: string;
  definition: ProcessScreeningDefinition;
}

export type ScreeningStatus = "assessable" | "invalidValues" | "insufficient" | "zeroVariation" | "calculationError";

export interface ScreeningCharacteristic {
  field: FieldRef;
  rank: number | null;
  status: ScreeningStatus;
  error: string | null;
  warnings: string[];
  observations: number;
  missing: number;
  nonFinite: number;
  mean: number | null;
  lower: number | null;
  upper: number | null;
  movingRangeUpper: number | null;
  individualsSignals: number | null;
  movingRangeSignals: number | null;
  signalPercent: number | null;
}

export interface ProcessScreeningResponse extends Omit<ProcessScreeningRequest, "definition"> {
  totalRows: number;
  characteristics: ScreeningCharacteristic[];
}

export function createProcessScreeningDefinition(responses: FieldRef[]): ProcessScreeningDefinition {
  return { kind: "processScreening", responses: responses.map((f) => ({ ...f })), order: null };
}

export function isProcessScreeningDefinition(value: unknown): value is ProcessScreeningDefinition {
  if (!value || typeof value !== "object"
    || !("kind" in value) || value.kind !== "processScreening"
    || !("responses" in value) || !Array.isArray(value.responses)
    || value.responses.length < 1 || value.responses.length > 64
    || !("order" in value)
    || Object.keys(value).some((key) => !["kind", "responses", "order"].includes(key))) return false;
  const names = new Set<string>();
  return [...value.responses, ...(value.order === null ? [] : [value.order])].every((field: unknown) => {
    if (!field || typeof field !== "object"
      || !("name" in field) || typeof field.name !== "string" || !field.name.trim()
      || !("type" in field) || field.type !== "continuous"
      || ("columnId" in field && (typeof field.columnId !== "string" || !field.columnId.trim()))
      || Object.keys(field).some((key) => !["name", "type", "columnId"].includes(key))
      || names.has(field.name)) return false;
    names.add(field.name);
    return true;
  });
}
