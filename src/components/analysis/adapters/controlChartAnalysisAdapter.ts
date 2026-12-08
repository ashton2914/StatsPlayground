import type { AnalysisDocumentPatch, ControlChartAnalysisDocument } from "@/types/analysis";
import type { ControlChartDefinition } from "@/types/controlChart";
import { cloneValue } from "@/utils/cloneValue";

export interface ControlChartEditorItem { sourceDatasetId: string; definition: ControlChartDefinition }
export function createControlChartDocument(id: string, name: string, item: ControlChartEditorItem, now = new Date().toISOString()): ControlChartAnalysisDocument {
  return { schemaVersion: 1, documentType: "analysis", analysisKind: "controlChart", id, name, configRevision: 1,
    source: { datasetId: item.sourceDatasetId }, definition: cloneValue(item.definition),
    presentation: { schemaVersion: 1, layout: "control-chart-v1" }, createdAt: now, updatedAt: now };
}
export function toControlChartEditor(document: ControlChartAnalysisDocument): ControlChartEditorItem {
  return { sourceDatasetId: document.source.datasetId, definition: cloneValue(document.definition) };
}
export function patchControlChartDocument(document: ControlChartAnalysisDocument, item: ControlChartEditorItem, now: string): AnalysisDocumentPatch {
  return { source: { datasetId: item.sourceDatasetId }, definition: cloneValue(item.definition),
    configRevision: document.configRevision + 1, updatedAt: now };
}
