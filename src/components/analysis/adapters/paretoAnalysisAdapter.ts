import type { AnalysisDocumentPatch, ParetoAnalysisDocument } from "@/types/analysis";
import type { ParetoDefinition } from "@/types/pareto";
import { cloneValue } from "@/utils/cloneValue";

export interface ParetoEditorItem {
  sourceDatasetId: string;
  definition: ParetoDefinition;
}

export function createParetoDocument(id: string, name: string, item: ParetoEditorItem, now = new Date().toISOString()): ParetoAnalysisDocument {
  return {
    schemaVersion: 1, documentType: "analysis", analysisKind: "pareto", id, name, configRevision: 1,
    source: { datasetId: item.sourceDatasetId }, definition: cloneValue(item.definition),
    presentation: { schemaVersion: 1, layout: "pareto-v1" }, createdAt: now, updatedAt: now,
  };
}

export function toParetoEditor(document: ParetoAnalysisDocument): ParetoEditorItem {
  return { sourceDatasetId: document.source.datasetId, definition: cloneValue(document.definition) };
}

export function patchParetoDocument(document: ParetoAnalysisDocument, item: ParetoEditorItem, now: string): AnalysisDocumentPatch {
  const definition = cloneValue(item.definition);
  const changed = document.source.datasetId !== item.sourceDatasetId
    || JSON.stringify(document.definition) !== JSON.stringify(definition);
  return { source: { datasetId: item.sourceDatasetId }, definition,
    configRevision: document.configRevision + Number(changed), updatedAt: now };
}
