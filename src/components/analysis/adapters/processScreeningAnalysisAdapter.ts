import type { AnalysisDocumentPatch, ProcessScreeningAnalysisDocument } from "@/types/analysis";
import type { ProcessScreeningDefinition } from "@/types/processScreening";
import { cloneValue } from "@/utils/cloneValue";

export interface ProcessScreeningEditorItem {
  sourceDatasetId: string;
  definition: ProcessScreeningDefinition;
}

export function createProcessScreeningDocument(
  id: string, name: string, item: ProcessScreeningEditorItem, now = new Date().toISOString(),
): ProcessScreeningAnalysisDocument {
  return {
    schemaVersion: 1, documentType: "analysis", analysisKind: "processScreening", id, name, configRevision: 1,
    source: { datasetId: item.sourceDatasetId }, definition: cloneValue(item.definition),
    presentation: { schemaVersion: 1, layout: "process-screening-v1" }, createdAt: now, updatedAt: now,
  };
}

export function toProcessScreeningEditor(document: ProcessScreeningAnalysisDocument): ProcessScreeningEditorItem {
  return { sourceDatasetId: document.source.datasetId, definition: cloneValue(document.definition) };
}

export function patchProcessScreeningDocument(
  document: ProcessScreeningAnalysisDocument, item: ProcessScreeningEditorItem, now: string,
): AnalysisDocumentPatch {
  const definition = cloneValue(item.definition);
  const changed = document.source.datasetId !== item.sourceDatasetId
    || JSON.stringify(document.definition) !== JSON.stringify(definition);
  return {
    source: { datasetId: item.sourceDatasetId }, definition,
    configRevision: document.configRevision + Number(changed), updatedAt: now,
  };
}
