import { projectDocumentNames, createPersistedDocumentSetter, withoutDocumentPersistence } from "./documentStore";
import { create } from "zustand";

import { useProjectStore } from "@/stores/useProjectStore";
import type { AnalysisDocument, AnalysisDocumentPatch } from "@/types/analysis";
import { assertProjectMutable } from "@/utils/saveReadOnly";
import { createNamedDocumentHelpers, removeDocumentById, updateDocumentById } from "./documentStore";

interface AnalysisStore {
  items: AnalysisDocument[];
  counter: number;
  addAnalysis: (analysis: AnalysisDocument) => void;
  updateAnalysis: (id: string, patch: AnalysisDocumentPatch) => void;
  removeAnalysis: (id: string) => void;
  loadAnalyses: (items: AnalysisDocument[]) => void;
  reset: () => void;
  nextName: () => string;
}

const ANALYSIS_HELPERS = createNamedDocumentHelpers("Analysis");

function normalizeDistributionAnalysisIdentity(analysis: AnalysisDocument): AnalysisDocument {
  if (analysis.analysisKind !== "distribution") return analysis;
  const configuration = analysis.definition.analysis;
  if (typeof configuration.fitAll === "boolean") return analysis;
  return {
    ...analysis,
    definition: {
      ...analysis.definition,
      analysis: {
        ...configuration,
        fitAll: false,
      },
    },
  };
}

export function normalizePersistedAnalysisDocument(analysis: AnalysisDocument): AnalysisDocument {
  return normalizeDistributionAnalysisIdentity(analysis);
}

function applyAnalysisPatch(analysis: AnalysisDocument, patch: AnalysisDocumentPatch): AnalysisDocument {
  const shared = {
    ...(patch.name !== undefined ? { name: patch.name } : {}),
    ...(patch.source !== undefined ? { source: patch.source } : {}),
    ...(patch.configRevision !== undefined ? { configRevision: patch.configRevision } : {}),
    ...(patch.updatedAt !== undefined ? { updatedAt: patch.updatedAt } : {}),
  };
  if (analysis.analysisKind === "partialLeastSquares") {
    return { ...analysis, ...shared,
      ...(patch.definition?.kind === "partialLeastSquares" ? { definition: patch.definition } : {}),
      ...(patch.presentation?.layout === "partial-least-squares-v1" ? { presentation: patch.presentation } : {}) };
  }
  if (analysis.analysisKind === "discriminant") {
    return { ...analysis, ...shared,
      ...(patch.definition?.kind === "discriminant" ? { definition: patch.definition } : {}),
      ...(patch.presentation?.layout === "discriminant-v1" ? { presentation: patch.presentation } : {}) };
  }
  if (analysis.analysisKind === "factorAnalysis") {
    return { ...analysis, ...shared,
      ...(patch.definition?.kind === "factorAnalysis" ? { definition: patch.definition } : {}),
      ...(patch.presentation?.layout === "factor-analysis-v1" ? { presentation: patch.presentation } : {}) };
  }
  if (analysis.analysisKind === "principalComponents") {
    return { ...analysis, ...shared,
      ...(patch.definition?.kind === "principalComponents" ? { definition: patch.definition } : {}),
      ...(patch.presentation?.layout === "principal-components-v1" ? { presentation: patch.presentation } : {}) };
  }
  if (analysis.analysisKind === "multivariateCorrelation") {
    return { ...analysis, ...shared,
      ...(patch.definition?.kind === "multivariateCorrelation" ? { definition: patch.definition } : {}),
      ...(patch.presentation?.layout === "multivariate-correlation-v1" ? { presentation: patch.presentation } : {}) };
  }
  if (analysis.analysisKind === "ocCurve") {
    return { ...analysis, ...shared,
      ...(patch.definition?.kind === "ocCurve" ? { definition: patch.definition } : {}),
      ...(patch.presentation?.layout === "oc-curve-v1" ? { presentation: patch.presentation } : {}) };
  }
  if (analysis.analysisKind === "pareto") {
    return { ...analysis, ...shared,
      ...(patch.definition?.kind === "pareto" ? { definition: patch.definition } : {}),
      ...(patch.presentation?.layout === "pareto-v1" ? { presentation: patch.presentation } : {}) };
  }
  if (analysis.analysisKind === "processScreening") {
    return { ...analysis, ...shared,
      ...(patch.definition?.kind === "processScreening" ? { definition: patch.definition } : {}),
      ...(patch.presentation?.layout === "process-screening-v1" ? { presentation: patch.presentation } : {}) };
  }
  if (analysis.analysisKind === "controlChart") {
    return { ...analysis, ...shared,
      ...(patch.definition?.kind === "controlChart" ? { definition: patch.definition } : {}),
      ...(patch.presentation?.layout === "control-chart-v1" ? { presentation: patch.presentation } : {}) };
  }
  if (analysis.analysisKind === "msa") {
    return {
      ...analysis, ...shared,
      ...(patch.definition?.kind === "msa" ? { definition: patch.definition } : {}),
      ...(patch.presentation?.layout === "msa-v1" ? { presentation: patch.presentation } : {}),
    };
  }
  if (analysis.analysisKind === "distribution") {
    return normalizeDistributionAnalysisIdentity({
      ...analysis,
      ...shared,
      ...(patch.definition?.kind === "distribution" ? { definition: patch.definition } : {}),
      ...(patch.presentation?.layout === "distribution-v1" ? { presentation: patch.presentation } : {}),
    });
  }
  if (analysis.analysisKind === "fitYByX") {
    return {
      ...analysis,
      ...shared,
      ...(patch.definition?.kind === "fitYByX" ? { definition: patch.definition } : {}),
      ...(patch.presentation?.layout === "fit-y-by-x-v1" ? { presentation: patch.presentation } : {}),
    };
  }
  if (analysis.analysisKind === "hypothesisTest") {
    return {
      ...analysis,
      ...shared,
      ...(patch.definition?.kind === "hypothesisTest" ? { definition: patch.definition } : {}),
      ...(patch.presentation?.layout === "hypothesis-test-v1" ? { presentation: patch.presentation } : {}),
    };
  }
  return {
    ...analysis,
    ...shared,
    ...(patch.definition?.kind === "fitModel" ? { definition: patch.definition } : {}),
    ...(patch.presentation?.layout === "fit-model-v1" ? { presentation: patch.presentation } : {}),
  };
}

export const useAnalysisStore = create<AnalysisStore>((rawSet, get) => {
  const set = createPersistedDocumentSetter("analysis", rawSet, get, (state) => state.items);
return ({
  items: [],
  counter: 0,
  addAnalysis: (analysis) => {
    assertProjectMutable(useProjectStore.getState().readOnly);
    const normalizedAnalysis = normalizeDistributionAnalysisIdentity(analysis);
    set((state) => ({
      items: [...state.items, normalizedAnalysis],
      counter: Math.max(state.counter, ANALYSIS_HELPERS.maxSuffix([normalizedAnalysis])),
    }));
  },
  updateAnalysis: (id, patch) => {
    assertProjectMutable(useProjectStore.getState().readOnly);
    set((state) => {
      const items = updateDocumentById(state.items, id, (analysis) => applyAnalysisPatch(analysis, patch));
      return { items, counter: Math.max(state.counter, ANALYSIS_HELPERS.maxSuffix(items)) };
    });
  },
  removeAnalysis: (id) => {
    assertProjectMutable(useProjectStore.getState().readOnly);
    set((state) => ({
      items: removeDocumentById(state.items, id),
    }));
  },
  loadAnalyses: (items) => withoutDocumentPersistence(() => {
    const normalizedItems = items.map(normalizeDistributionAnalysisIdentity);
    set({ items: normalizedItems, counter: ANALYSIS_HELPERS.maxSuffix(normalizedItems) });
  }),
  reset: () => withoutDocumentPersistence(() => set({ items: [], counter: 0 })),
  nextName: () => {
    assertProjectMutable(useProjectStore.getState().readOnly);
    const nextCounter = Math.max(get().counter, ANALYSIS_HELPERS.maxSuffix(projectDocumentNames(["analysis"], []).map(name => ({name})))) + 1;
    set({ counter: nextCounter });
    return ANALYSIS_HELPERS.nextName(nextCounter - 1);
  },
});
});