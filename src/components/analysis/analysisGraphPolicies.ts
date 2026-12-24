import type { AnalysisDocumentByKind, AnalysisDocumentPatch, AnalysisKind } from "@/types/analysis";
import type { EmbeddedGraphConfig } from "@/types/graphBuilder";
import { cloneValue } from "@/utils/cloneValue";
import type { MsaChartPreferences } from "@/types/msa";

/** Custom MSA charts persist presentation, never their computed payload or statistical inputs. */
export function createMsaChartPresentationPatch(
  document: AnalysisDocumentByKind["msa"],
  charts: MsaChartPreferences,
  updatedAt: string,
): AnalysisGraphPersistenceResult {
  return {
    patch: { presentation: { ...document.presentation, charts: cloneValue(charts) }, updatedAt },
    statisticalInputsChanged: false,
  };
}

export type AnalysisGraphRoleByKind = {
  partialLeastSquares: never;
  discriminant: never;
  factorAnalysis: never;
  principalComponents: never;
  multivariateCorrelation: never;
  ocCurve: never;
  processScreening: never;
  pareto: never;
  controlChart: never;
  msa: never;
  distribution: "overview";
  fitYByX: "main";
  fitModel: never;
  hypothesisTest: never;
};

export interface AnalysisGraphPersistenceResult {
  patch: AnalysisDocumentPatch;
  statisticalInputsChanged: false;
}

interface AnalysisGraphPolicy<Kind extends AnalysisKind> {
  createPersistencePatch: (
    document: AnalysisDocumentByKind[Kind],
    role: AnalysisGraphRoleByKind[Kind],
    graph: EmbeddedGraphConfig,
    updatedAt: string,
  ) => AnalysisGraphPersistenceResult;
}

export const analysisGraphPolicies = {
  partialLeastSquares: null,
  discriminant: null,
  factorAnalysis: null,
  principalComponents: null,
  multivariateCorrelation: null,
  ocCurve: null,
  processScreening: null,
  pareto: null,
  controlChart: null,
  msa: null,
  distribution: {
    createPersistencePatch: (document, role, graph, updatedAt) => ({
      patch: {
        definition: {
          ...document.definition,
          graphs: { ...document.definition.graphs, [role]: graph },
        },
        updatedAt,
      },
      statisticalInputsChanged: false,
    }),
  },
  fitYByX: {
    createPersistencePatch: (document, _role, graph, updatedAt) => ({
      patch: {
        presentation: {
          ...document.presentation,
          graph: cloneValue(graph),
        },
        updatedAt,
      },
      statisticalInputsChanged: false,
    }),
  },
  fitModel: null,
  hypothesisTest: null,
} satisfies { [Kind in AnalysisKind]: AnalysisGraphPolicy<Kind> | null };

export function createAnalysisGraphPersistencePatch(
  document: AnalysisDocumentByKind["fitYByX"],
  role: AnalysisGraphRoleByKind["fitYByX"],
  graph: EmbeddedGraphConfig,
  updatedAt: string,
): AnalysisGraphPersistenceResult;
export function createAnalysisGraphPersistencePatch(
  document: AnalysisDocumentByKind["distribution"],
  role: AnalysisGraphRoleByKind["distribution"],
  graph: EmbeddedGraphConfig,
  updatedAt: string,
): AnalysisGraphPersistenceResult;
export function createAnalysisGraphPersistencePatch(
  document: AnalysisDocumentByKind["distribution"] | AnalysisDocumentByKind["fitYByX"],
  role: "overview" | "main",
  graph: EmbeddedGraphConfig,
  updatedAt: string,
): AnalysisGraphPersistenceResult {
  if (document.analysisKind === "distribution") {
    return analysisGraphPolicies.distribution.createPersistencePatch(document, role as "overview", graph, updatedAt);
  }
  return analysisGraphPolicies.fitYByX.createPersistencePatch(document, role as "main", graph, updatedAt);
}