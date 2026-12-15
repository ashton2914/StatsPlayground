export const ENGINEERING_CONTEXT_FIELDS = [
  "partNumber", "subPartNumber", "devicePartNumber", "description", "dimId", "projectCodeName",
  "revisionNumber", "developmentStage", "drawingNumber", "drawingRevision", "requirement", "contributors", "contributesTo",
] as const;

export type EngineeringContextField = typeof ENGINEERING_CONTEXT_FIELDS[number];

export const EDITABLE_ENGINEERING_CONTEXT_FIELDS = ["partNumber", "description", "revisionNumber", "developmentStage"] as const;
export type EditableEngineeringContextField = typeof EDITABLE_ENGINEERING_CONTEXT_FIELDS[number];
export type EngineeringContextEdits = Partial<Record<EditableEngineeringContextField, string>>;
export interface EngineeringContextManualRecord { revision: number; values: EngineeringContextEdits }
export interface EngineeringContextEditRequest {
  source: EngineeringContextRequest;
  contextId: string;
  expectedRevision: number | null;
  values: EngineeringContextEdits;
}

export interface EngineeringContextRequest {
  datasetId: string;
  generation: number;
  offset: number;
  limit: number;
}

export interface EngineeringContext {
  schemaVersion: 1;
  datasetId: string;
  generation: number;
  offset: number;
  limit: number;
  totalContexts: number;
  totalRows: number;
  columns: Array<{ field: EngineeringContextField; columnId: string; columnName: string }>;
  contexts: Array<{
    contextId: string;
    sourceRowId: string;
    rowCount: number;
    values: Array<{ columnId: string; value: string | null; truncated: boolean }>;
  }>;
  manualValues: Record<string, EngineeringContextManualRecord>;
}
