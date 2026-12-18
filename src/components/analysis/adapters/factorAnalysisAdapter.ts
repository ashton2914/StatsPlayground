import type { AnalysisDocumentPatch, FactorAnalysisDocument } from "@/types/analysis";
import type { FactorAnalysisDefinition } from "@/types/factorAnalysis";
import { cloneValue } from "@/utils/cloneValue";

export interface FactorAnalysisEditorItem {
  sourceDatasetId: string;
  definition: FactorAnalysisDefinition;
}

export function createFactorAnalysisDocument(
  id: string, name: string, item: FactorAnalysisEditorItem, now = new Date().toISOString(),
): FactorAnalysisDocument {
  return {
    schemaVersion: 1, documentType: "analysis", analysisKind: "factorAnalysis", id, name, configRevision: 1,
    source: { datasetId: item.sourceDatasetId }, definition: cloneValue(item.definition),
    presentation: { schemaVersion: 1, layout: "factor-analysis-v1" }, createdAt: now, updatedAt: now,
  };
}
export function toFactorAnalysisEditor(document: FactorAnalysisDocument): FactorAnalysisEditorItem {
  return { sourceDatasetId: document.source.datasetId, definition: cloneValue(document.definition) };
}
export function patchFactorAnalysisDocument(
  document: FactorAnalysisDocument, item: FactorAnalysisEditorItem, now: string,
): AnalysisDocumentPatch {
  const definition = cloneValue(item.definition);
  const changed = document.source.datasetId !== item.sourceDatasetId || JSON.stringify(document.definition) !== JSON.stringify(definition);
  return { source: { datasetId: item.sourceDatasetId }, definition, configRevision: document.configRevision + Number(changed), updatedAt: now };
}
