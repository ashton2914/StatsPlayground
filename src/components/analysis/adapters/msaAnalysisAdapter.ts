import type { MsaAnalysisDocument, AnalysisDocumentPatch } from "@/types/analysis";
import type { MsaDefinition, MsaLauncher, MsaPresentation } from "@/types/msa";
import { cloneValue } from "@/utils/cloneValue";

export interface MsaEditorItem { sourceDatasetId: string; definition: MsaDefinition; launcher?: MsaLauncher }
export function createMsaDocument(id: string, name: string, item: MsaEditorItem, now = new Date().toISOString()): MsaAnalysisDocument {
  return {
    schemaVersion: 1, documentType: "analysis", analysisKind: "msa", id, name, configRevision: 1,
    source: { datasetId: item.sourceDatasetId }, definition: cloneValue(item.definition),
    presentation: { schemaVersion: 1, layout: "msa-v1", ...(item.launcher ? { launcher: item.launcher } : {}) }, createdAt: now, updatedAt: now,
  };
}
export function toMsaEditor(document: MsaAnalysisDocument): MsaEditorItem {
  return { sourceDatasetId: document.source.datasetId, definition: cloneValue(document.definition),
    ...(document.presentation.launcher ? { launcher: document.presentation.launcher } : {}) };
}
export function patchMsaDocument(document: MsaAnalysisDocument, item: MsaEditorItem, now: string): AnalysisDocumentPatch {
  return {
    source: { datasetId: item.sourceDatasetId }, definition: cloneValue(item.definition),
    configRevision: document.configRevision + 1, updatedAt: now,
  };
}
export function msaReportUpdateDraft(document: MsaAnalysisDocument, patch: AnalysisDocumentPatch): {
  definition: MsaDefinition; presentation?: MsaPresentation;
} {
  return {
    definition: patch.definition?.kind === "msa" ? patch.definition : document.definition,
    ...(patch.presentation?.layout === "msa-v1" ? { presentation: patch.presentation } : {}),
  };
}
