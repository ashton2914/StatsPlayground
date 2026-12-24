import type { AnalysisDocumentPatch, OcCurveAnalysisDocument } from "@/types/analysis";
import type { OcCurveDefinition } from "@/types/ocCurve";
import { cloneValue } from "@/utils/cloneValue";

export interface OcCurveEditorItem { sourceDatasetId: string; definition: OcCurveDefinition }
export function createOcCurveDocument(id: string, name: string, item: OcCurveEditorItem,
  now = new Date().toISOString()): OcCurveAnalysisDocument {
  return { schemaVersion: 1, documentType: "analysis", analysisKind: "ocCurve", id, name, configRevision: 1,
    source: { datasetId: item.sourceDatasetId }, definition: cloneValue(item.definition),
    presentation: { schemaVersion: 1, layout: "oc-curve-v1" }, createdAt: now, updatedAt: now };
}
export function toOcCurveEditor(document: OcCurveAnalysisDocument): OcCurveEditorItem {
  return { sourceDatasetId: document.source.datasetId, definition: cloneValue(document.definition) };
}
export function patchOcCurveDocument(document: OcCurveAnalysisDocument, item: OcCurveEditorItem,
  updatedAt: string): AnalysisDocumentPatch {
  const changed = document.source.datasetId !== item.sourceDatasetId
    || JSON.stringify(document.definition) !== JSON.stringify(item.definition);
  return { source: { datasetId: item.sourceDatasetId }, definition: cloneValue(item.definition),
    configRevision: document.configRevision + Number(changed), updatedAt };
}
