import type { AnalysisDocumentPatch, MultivariateCorrelationAnalysisDocument } from "@/types/analysis";
import type { MultivariateCorrelationDefinition } from "@/types/multivariateCorrelation";
import { cloneValue } from "@/utils/cloneValue";

export interface MultivariateCorrelationEditorItem {
  sourceDatasetId: string;
  definition: MultivariateCorrelationDefinition;
}

export function createMultivariateCorrelationDocument(
  id: string, name: string, item: MultivariateCorrelationEditorItem, now = new Date().toISOString(),
): MultivariateCorrelationAnalysisDocument {
  return {
    schemaVersion: 1, documentType: "analysis", analysisKind: "multivariateCorrelation", id, name, configRevision: 1,
    source: { datasetId: item.sourceDatasetId }, definition: cloneValue(item.definition),
    presentation: { schemaVersion: 1, layout: "multivariate-correlation-v1" }, createdAt: now, updatedAt: now,
  };
}
export function toMultivariateCorrelationEditor(document: MultivariateCorrelationAnalysisDocument): MultivariateCorrelationEditorItem {
  return { sourceDatasetId: document.source.datasetId, definition: cloneValue(document.definition) };
}
export function patchMultivariateCorrelationDocument(
  document: MultivariateCorrelationAnalysisDocument, item: MultivariateCorrelationEditorItem, now: string,
): AnalysisDocumentPatch {
  const definition = cloneValue(item.definition);
  const changed = document.source.datasetId !== item.sourceDatasetId || JSON.stringify(document.definition) !== JSON.stringify(definition);
  return { source: { datasetId: item.sourceDatasetId }, definition, configRevision: document.configRevision + Number(changed), updatedAt: now };
}
