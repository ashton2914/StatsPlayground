import type { AnalysisDocumentPatch, DiscriminantAnalysisDocument } from "@/types/analysis";
import type { DiscriminantDefinition } from "@/types/discriminant";
import { cloneValue } from "@/utils/cloneValue";

export interface DiscriminantEditorItem {
  sourceDatasetId: string;
  definition: DiscriminantDefinition;
}

export function createDiscriminantDocument(
  id: string, name: string, item: DiscriminantEditorItem, now = new Date().toISOString(),
): DiscriminantAnalysisDocument {
  return {
    schemaVersion: 1, documentType: "analysis", analysisKind: "discriminant", id, name, configRevision: 1,
    source: { datasetId: item.sourceDatasetId }, definition: cloneValue(item.definition),
    presentation: { schemaVersion: 1, layout: "discriminant-v1" }, createdAt: now, updatedAt: now,
  };
}
export function toDiscriminantEditor(document: DiscriminantAnalysisDocument): DiscriminantEditorItem {
  return { sourceDatasetId: document.source.datasetId, definition: cloneValue(document.definition) };
}
export function patchDiscriminantDocument(
  document: DiscriminantAnalysisDocument, item: DiscriminantEditorItem, now: string,
): AnalysisDocumentPatch {
  const definition = cloneValue(item.definition);
  const changed = document.source.datasetId !== item.sourceDatasetId || JSON.stringify(document.definition) !== JSON.stringify(definition);
  return { source: { datasetId: item.sourceDatasetId }, definition, configRevision: document.configRevision + Number(changed), updatedAt: now };
}
