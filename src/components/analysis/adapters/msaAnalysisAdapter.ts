import type { MsaAnalysisDocument, AnalysisDocumentPatch } from "@/types/analysis";
import type { MsaDefinition } from "@/types/msa";
import { cloneValue } from "@/utils/cloneValue";

export interface MsaEditorItem { sourceDatasetId: string; definition: MsaDefinition }
export function createMsaDocument(id: string, name: string, item: MsaEditorItem, now = new Date().toISOString()): MsaAnalysisDocument {
  return {
    schemaVersion: 1, documentType: "analysis", analysisKind: "msa", id, name, configRevision: 1,
    source: { datasetId: item.sourceDatasetId }, definition: cloneValue(item.definition),
    presentation: { schemaVersion: 1, layout: "msa-v1" }, createdAt: now, updatedAt: now,
  };
}
export function toMsaEditor(document: MsaAnalysisDocument): MsaEditorItem {
  return { sourceDatasetId: document.source.datasetId, definition: cloneValue(document.definition) };
}
export function patchMsaDocument(document: MsaAnalysisDocument, item: MsaEditorItem, now: string): AnalysisDocumentPatch {
  return {
    source: { datasetId: item.sourceDatasetId }, definition: cloneValue(item.definition),
    configRevision: document.configRevision + 1, updatedAt: now,
  };
}
