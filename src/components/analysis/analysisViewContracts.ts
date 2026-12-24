import type { AnalysisDocumentByKind, AnalysisKind } from "@/types/analysis";

interface AnalysisViewContract<Kind extends AnalysisKind> {
  presentationSchemaVersion: AnalysisDocumentByKind[Kind]["presentation"]["schemaVersion"];
  presentationLayout: AnalysisDocumentByKind[Kind]["presentation"]["layout"];
}

export const analysisViewContracts = {
  ocCurve: { presentationSchemaVersion: 1, presentationLayout: "oc-curve-v1" },
  partialLeastSquares: { presentationSchemaVersion: 1, presentationLayout: "partial-least-squares-v1" },
  discriminant: { presentationSchemaVersion: 1, presentationLayout: "discriminant-v1" },
  factorAnalysis: { presentationSchemaVersion: 1, presentationLayout: "factor-analysis-v1" },
  principalComponents: { presentationSchemaVersion: 1, presentationLayout: "principal-components-v1" },
  multivariateCorrelation: { presentationSchemaVersion: 1, presentationLayout: "multivariate-correlation-v1" },
  processScreening: { presentationSchemaVersion: 1, presentationLayout: "process-screening-v1" },
  pareto: { presentationSchemaVersion: 1, presentationLayout: "pareto-v1" },
  msa: { presentationSchemaVersion: 1, presentationLayout: "msa-v1" },
  controlChart: { presentationSchemaVersion: 1, presentationLayout: "control-chart-v1" },
  distribution: {
    presentationSchemaVersion: 1,
    presentationLayout: "distribution-v1",
  },
  fitYByX: {
    presentationSchemaVersion: 1,
    presentationLayout: "fit-y-by-x-v1",
  },
  fitModel: {
    presentationSchemaVersion: 1,
    presentationLayout: "fit-model-v1",
  },
  hypothesisTest: {
    presentationSchemaVersion: 1,
    presentationLayout: "hypothesis-test-v1",
  },
} satisfies { [Kind in AnalysisKind]: AnalysisViewContract<Kind> };