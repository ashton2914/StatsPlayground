import type { AnalysisDocumentPatch, PartialLeastSquaresAnalysisDocument } from "@/types/analysis";
import type { PartialLeastSquaresDefinition } from "@/types/partialLeastSquares";
import { cloneValue } from "@/utils/cloneValue";

export interface PartialLeastSquaresEditorItem {
  sourceDatasetId: string;
  definition: PartialLeastSquaresDefinition;
}

export function createPartialLeastSquaresDocument(
  id: string, name: string, item: PartialLeastSquaresEditorItem, now = new Date().toISOString(),
): PartialLeastSquaresAnalysisDocument {
  return {
    schemaVersion: 1, documentType: "analysis", analysisKind: "partialLeastSquares", id, name, configRevision: 1,
    source: { datasetId: item.sourceDatasetId }, definition: cloneValue(item.definition),
    presentation: { schemaVersion: 1, layout: "partial-least-squares-v1" }, createdAt: now, updatedAt: now,
  };
}
export function toPartialLeastSquaresEditor(document: PartialLeastSquaresAnalysisDocument): PartialLeastSquaresEditorItem {
  return { sourceDatasetId: document.source.datasetId, definition: cloneValue(document.definition) };
}
export function patchPartialLeastSquaresDocument(
  document: PartialLeastSquaresAnalysisDocument, item: PartialLeastSquaresEditorItem, now: string,
): AnalysisDocumentPatch {
  const definition = cloneValue(item.definition);
  const changed = document.source.datasetId !== item.sourceDatasetId || JSON.stringify(document.definition) !== JSON.stringify(definition);
  return { source: { datasetId: item.sourceDatasetId }, definition, configRevision: document.configRevision + Number(changed), updatedAt: now };
}
