import type { AnalysisDocumentByKind, AnalysisKind } from "@/types/analysis";

export interface AnalysisKindDescriptor<Kind extends AnalysisKind> {
  identity: {
    analysisKind: Kind;
    definitionKind: AnalysisDocumentByKind[Kind]["definition"]["kind"];
  };
  schema: {
    document: AnalysisDocumentByKind[Kind]["schemaVersion"];
    presentation: AnalysisDocumentByKind[Kind]["presentation"]["schemaVersion"];
    layout: AnalysisDocumentByKind[Kind]["presentation"]["layout"];
  };
  locale: {
    title: string;
  };
  capabilities: {
    graphEditing: boolean;
    reportEmbedding: boolean;
  };
}

export const analysisKindDescriptors = {
  partialLeastSquares: {
    identity: { analysisKind: "partialLeastSquares", definitionKind: "partialLeastSquares" },
    schema: { document: 1, presentation: 1, layout: "partial-least-squares-v1" },
    locale: { title: "multivariate.pls.title" },
    capabilities: { graphEditing: false, reportEmbedding: true },
  },
  discriminant: {
    identity: { analysisKind: "discriminant", definitionKind: "discriminant" },
    schema: { document: 1, presentation: 1, layout: "discriminant-v1" },
    locale: { title: "multivariate.discriminant.title" },
    capabilities: { graphEditing: false, reportEmbedding: true },
  },
  factorAnalysis: {
    identity: { analysisKind: "factorAnalysis", definitionKind: "factorAnalysis" },
    schema: { document: 1, presentation: 1, layout: "factor-analysis-v1" },
    locale: { title: "multivariate.factor.title" },
    capabilities: { graphEditing: false, reportEmbedding: true },
  },
  principalComponents: {
    identity: { analysisKind: "principalComponents", definitionKind: "principalComponents" },
    schema: { document: 1, presentation: 1, layout: "principal-components-v1" },
    locale: { title: "multivariate.pca.title" },
    capabilities: { graphEditing: false, reportEmbedding: true },
  },
  multivariateCorrelation: {
    identity: { analysisKind: "multivariateCorrelation", definitionKind: "multivariateCorrelation" },
    schema: { document: 1, presentation: 1, layout: "multivariate-correlation-v1" },
    locale: { title: "multivariate.correlation.title" },
    capabilities: { graphEditing: false, reportEmbedding: true },
  },
  ocCurve: {
    identity: { analysisKind: "ocCurve", definitionKind: "ocCurve" },
    schema: { document: 1, presentation: 1, layout: "oc-curve-v1" },
    locale: { title: "ocCurve.title" },
    capabilities: { graphEditing: false, reportEmbedding: true },
  },
  processScreening: {
    identity: { analysisKind: "processScreening", definitionKind: "processScreening" },
    schema: { document: 1, presentation: 1, layout: "process-screening-v1" },
    locale: { title: "processScreening.title" },
    capabilities: { graphEditing: false, reportEmbedding: false },
  },
  pareto: {
    identity: { analysisKind: "pareto", definitionKind: "pareto" },
    schema: { document: 1, presentation: 1, layout: "pareto-v1" },
    locale: { title: "pareto.title" },
    capabilities: { graphEditing: false, reportEmbedding: true },
  },
  controlChart: {
    identity: { analysisKind: "controlChart", definitionKind: "controlChart" },
    schema: { document: 1, presentation: 1, layout: "control-chart-v1" },
    locale: { title: "controlChart.title" },
    capabilities: { graphEditing: false, reportEmbedding: false },
  },
  msa: {
    identity: { analysisKind: "msa", definitionKind: "msa" },
    schema: { document: 1, presentation: 1, layout: "msa-v1" },
    locale: { title: "msa.title" },
    capabilities: { graphEditing: false, reportEmbedding: true },
  },
  distribution: {
    identity: {
      analysisKind: "distribution",
      definitionKind: "distribution",
    },
    schema: {
      document: 1,
      presentation: 1,
      layout: "distribution-v1",
    },
    locale: {
      title: "distribution.title",
    },
    capabilities: {
      graphEditing: true,
      reportEmbedding: true,
    },
  },
  fitYByX: {
    identity: {
      analysisKind: "fitYByX",
      definitionKind: "fitYByX",
    },
    schema: {
      document: 1,
      presentation: 1,
      layout: "fit-y-by-x-v1",
    },
    locale: {
      title: "fitYByX.title",
    },
    capabilities: {
      graphEditing: true,
      reportEmbedding: true,
    },
  },
  fitModel: {
    identity: {
      analysisKind: "fitModel",
      definitionKind: "fitModel",
    },
    schema: {
      document: 1,
      presentation: 1,
      layout: "fit-model-v1",
    },
    locale: {
      title: "fitModel.title",
    },
    capabilities: {
      graphEditing: false,
      reportEmbedding: false,
    },
  },
  hypothesisTest: {
    identity: {
      analysisKind: "hypothesisTest",
      definitionKind: "hypothesisTest",
    },
    schema: {
      document: 1,
      presentation: 1,
      layout: "hypothesis-test-v1",
    },
    locale: {
      title: "hypothesisTest.title",
    },
    capabilities: {
      graphEditing: false,
      reportEmbedding: true,
    },
  },
} satisfies { [Kind in AnalysisKind]: AnalysisKindDescriptor<Kind> };