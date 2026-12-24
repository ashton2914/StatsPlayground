import type { AnalysisDocumentPatch, PrincipalComponentsAnalysisDocument } from "@/types/analysis";
import type { PrincipalComponentsDefinition } from "@/types/principalComponents";
import { cloneValue } from "@/utils/cloneValue";

export interface PrincipalComponentsEditorItem {
  sourceDatasetId: string;
  definition: PrincipalComponentsDefinition;
}

export function createPrincipalComponentsDocument(
  id: string, name: string, item: PrincipalComponentsEditorItem, now = new Date().toISOString(),
): PrincipalComponentsAnalysisDocument {
  return {
    schemaVersion: 1, documentType: "analysis", analysisKind: "principalComponents", id, name, configRevision: 1,
    source: { datasetId: item.sourceDatasetId }, definition: cloneValue(item.definition),
    presentation: { schemaVersion: 1, layout: "principal-components-v1" }, createdAt: now, updatedAt: now,
  };
}
export function toPrincipalComponentsEditor(document: PrincipalComponentsAnalysisDocument): PrincipalComponentsEditorItem {
  return { sourceDatasetId: document.source.datasetId, definition: cloneValue(document.definition) };
}
export function patchPrincipalComponentsDocument(
  document: PrincipalComponentsAnalysisDocument, item: PrincipalComponentsEditorItem, now: string,
): AnalysisDocumentPatch {
  const definition = cloneValue(item.definition);
  const changed = document.source.datasetId !== item.sourceDatasetId || JSON.stringify(document.definition) !== JSON.stringify(definition);
  return { source: { datasetId: item.sourceDatasetId }, definition, configRevision: document.configRevision + Number(changed), updatedAt: now };
}
