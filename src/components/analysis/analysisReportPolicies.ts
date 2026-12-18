import type { AnalysisDocument, AnalysisDocumentByKind, AnalysisKind } from "@/types/analysis";

export interface AnalysisReportPolicy<Kind extends AnalysisKind> {
  dependencyKind: "distribution" | "fitYByX" | "hypothesisTest" | "msa" | "pareto" | "ocCurve" | "multivariateCorrelation" | "partialLeastSquares" | "discriminant" | "factorAnalysis" | "principalComponents";
  accepts: (document: AnalysisDocument) => document is AnalysisDocumentByKind[Kind];
}

export function isDistributionAnalysisDocument(
  document: AnalysisDocument,
): document is AnalysisDocumentByKind["distribution"] {
  return document.analysisKind === "distribution";
}

export function isFitYByXAnalysisDocument(
  document: AnalysisDocument,
): document is AnalysisDocumentByKind["fitYByX"] {
  return document.analysisKind === "fitYByX";
}

export function isHypothesisTestAnalysisDocument(
  document: AnalysisDocument,
): document is AnalysisDocumentByKind["hypothesisTest"] {
  return document.analysisKind === "hypothesisTest";
}

export const analysisReportPolicies = {
  partialLeastSquares: {
    dependencyKind: "partialLeastSquares",
    accepts: (document: AnalysisDocument): document is AnalysisDocumentByKind["partialLeastSquares"] => document.analysisKind === "partialLeastSquares",
  },
  discriminant: {
    dependencyKind: "discriminant",
    accepts: (document: AnalysisDocument): document is AnalysisDocumentByKind["discriminant"] => document.analysisKind === "discriminant",
  },
  factorAnalysis: {
    dependencyKind: "factorAnalysis",
    accepts: (document: AnalysisDocument): document is AnalysisDocumentByKind["factorAnalysis"] => document.analysisKind === "factorAnalysis",
  },
  principalComponents: {
    dependencyKind: "principalComponents",
    accepts: (document: AnalysisDocument): document is AnalysisDocumentByKind["principalComponents"] => document.analysisKind === "principalComponents",
  },
  multivariateCorrelation: {
    dependencyKind: "multivariateCorrelation",
    accepts: (document: AnalysisDocument): document is AnalysisDocumentByKind["multivariateCorrelation"] => document.analysisKind === "multivariateCorrelation",
  },
  ocCurve: {
    dependencyKind: "ocCurve",
    accepts: (document: AnalysisDocument): document is AnalysisDocumentByKind["ocCurve"] => document.analysisKind === "ocCurve",
  },
  processScreening: null,
  pareto: {
    dependencyKind: "pareto",
    accepts: (document: AnalysisDocument): document is AnalysisDocumentByKind["pareto"] => document.analysisKind === "pareto",
  },
  controlChart: null,
  msa: {
    dependencyKind: "msa",
    accepts: (document: AnalysisDocument): document is AnalysisDocumentByKind["msa"] => document.analysisKind === "msa",
  },
  distribution: {
    dependencyKind: "distribution",
    accepts: isDistributionAnalysisDocument,
  },
  fitYByX: {
    dependencyKind: "fitYByX",
    accepts: isFitYByXAnalysisDocument,
  },
  fitModel: null,
  hypothesisTest: {
    dependencyKind: "hypothesisTest",
    accepts: isHypothesisTestAnalysisDocument,
  },
} satisfies { [Kind in AnalysisKind]: AnalysisReportPolicy<Kind> | null };