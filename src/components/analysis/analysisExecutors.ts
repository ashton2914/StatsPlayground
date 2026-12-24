import {
  createDistributionRequest,
  normalizeDistributionReportError,
  stableDistributionReportValue,
  type DistributionReportDependencies,
} from "@/components/distribution/useDistributionReport";
import type {
  AnalysisDocumentByKind,
  AnalysisKind,
  DistributionAnalysisDocument,
  FitModelAnalysisDocument,
  FitYByXAnalysisDocument,
  HypothesisTestAnalysisDocument,
} from "@/types/analysis";
import type {
  DistributionItem,
  DistributionReportResponse,
  DistributionRequest,
} from "@/types/distribution";
import type { FitYByXRequest, FitYByXResponse } from "@/types/fitYByX";
import type { FitModelRequest, FitModelResult } from "@/types/fitModel";
import type { HypothesisTestRequest, HypothesisTestResponse } from "@/types/hypothesisTest";
import type { MsaRequest, MsaResponse } from "@/types/msa";
import type { MsaEmpShiftIdentity, MsaEmpShiftRequest, MsaEmpShiftResponse } from "@/types/msaEmpShift";
import type { ControlChartRequest, ControlChartResponse } from "@/types/controlChart";
import type { ParetoRequest, ParetoResponse } from "@/types/pareto";
import type { OcCurveRequest, OcCurveResponse } from "@/types/ocCurve";
import { isPartialLeastSquaresResponse, type PartialLeastSquaresRequest, type PartialLeastSquaresResponse } from "@/types/partialLeastSquares";
import { isDiscriminantResponse, type DiscriminantRequest, type DiscriminantResponse } from "@/types/discriminant";
import { isFactorAnalysisResponse, type FactorAnalysisRequest, type FactorAnalysisResponse } from "@/types/factorAnalysis";
import { isPrincipalComponentsResponse, type PrincipalComponentsRequest, type PrincipalComponentsResponse } from "@/types/principalComponents";
import { isMultivariateCorrelationResponse, type MultivariateCorrelationRequest, type MultivariateCorrelationResponse } from "@/types/multivariateCorrelation";
import { isOcCurveResponse } from "@/types/ocCurve";
import type { ProcessScreeningRequest, ProcessScreeningResponse } from "@/types/processScreening";
import { cloneValue } from "@/utils/cloneValue";

function normalizeDistributionAnalysisForFrontend(
  analysis: DistributionItem["analysis"],
): DistributionItem["analysis"] {
  return {
    ...cloneValue(analysis),
    specLimits: {},
    fitAll: analysis.fitAll ?? false,
  };
}

function normalizeFitYByXReportError(error: unknown): string {
  if (error instanceof Error && error.message.trim().length > 0) return error.message;
  if (typeof error === "object" && error !== null) {
    const message = Reflect.get(error, "message");
    if (typeof message === "string" && message.trim().length > 0) return message;
  }
  if (typeof error === "string" && error.trim().length > 0) return error;
  return "Failed to load Fit Y by X report.";
}

export interface AnalysisExecutionDependencies {
  runPartialLeastSquares?: (request: PartialLeastSquaresRequest) => Promise<PartialLeastSquaresResponse>;
  runDiscriminant?: (request: DiscriminantRequest) => Promise<DiscriminantResponse>;
  runFactorAnalysis?: (request: FactorAnalysisRequest) => Promise<FactorAnalysisResponse>;
  runPrincipalComponents?: (request: PrincipalComponentsRequest) => Promise<PrincipalComponentsResponse>;
  runMultivariateCorrelation?: (request: MultivariateCorrelationRequest) => Promise<MultivariateCorrelationResponse>;
  runOcCurve?: (request: OcCurveRequest) => Promise<OcCurveResponse>;
  getDatasetGeneration: DistributionReportDependencies["getDatasetGeneration"];
  compute?: DistributionReportDependencies["compute"];
  computeFitYByX?: (request: FitYByXRequest) => Promise<FitYByXResponse>;
  runFitModel?: (request: FitModelRequest) => Promise<FitModelResult>;
  runHypothesisTest?: (request: HypothesisTestRequest) => Promise<HypothesisTestResponse>;
  runMsa?: (request: MsaRequest) => Promise<MsaResponse>;
  runMsaEmpShift?: (request: MsaEmpShiftRequest) => Promise<MsaEmpShiftResponse>;
  cancelMsaEmpShift?: (identity: MsaEmpShiftIdentity) => Promise<void>;
  runControlChart?: (request: ControlChartRequest) => Promise<ControlChartResponse>;
  runPareto?: (request: ParetoRequest) => Promise<ParetoResponse>;
  runProcessScreening?: (request: ProcessScreeningRequest) => Promise<ProcessScreeningResponse>;
}

export type AnalysisExecutionRequestByKind = {
  partialLeastSquares: PartialLeastSquaresRequest;
  discriminant: DiscriminantRequest;
  factorAnalysis: FactorAnalysisRequest;
  principalComponents: PrincipalComponentsRequest;
  multivariateCorrelation: MultivariateCorrelationRequest;
  ocCurve: OcCurveRequest;
  processScreening: ProcessScreeningRequest;
  pareto: ParetoRequest;
  controlChart: ControlChartRequest;
  msa: MsaRequest;
  distribution: DistributionRequest;
  fitYByX: FitYByXRequest;
  fitModel: FitModelRequest;
  hypothesisTest: HypothesisTestRequest;
};

export type AnalysisExecutionResponseByKind = {
  partialLeastSquares: PartialLeastSquaresResponse;
  discriminant: DiscriminantResponse;
  factorAnalysis: FactorAnalysisResponse;
  principalComponents: PrincipalComponentsResponse;
  multivariateCorrelation: MultivariateCorrelationResponse;
  ocCurve: OcCurveResponse;
  processScreening: ProcessScreeningResponse;
  pareto: ParetoResponse;
  controlChart: ControlChartResponse;
  msa: MsaResponse;
  distribution: DistributionReportResponse;
  fitYByX: FitYByXResponse;
  fitModel: FitModelResult;
  hypothesisTest: HypothesisTestResponse;
};

interface AnalysisExecutor<Kind extends AnalysisKind> {
  createRequest: (
    document: AnalysisDocumentByKind[Kind],
    generation: number,
  ) => AnalysisExecutionRequestByKind[Kind];
  fingerprint: (document: AnalysisDocumentByKind[Kind]) => string;
  requestIdentity: (request: AnalysisExecutionRequestByKind[Kind] | null) => string | null;
  resolveDependencies: (
    overrides?: Partial<AnalysisExecutionDependencies>,
  ) => Promise<AnalysisExecutionDependencies>;
  compute: (
    dependencies: AnalysisExecutionDependencies,
    request: AnalysisExecutionRequestByKind[Kind],
  ) => Promise<AnalysisExecutionResponseByKind[Kind]>;
  responseMatches: (
    response: AnalysisExecutionResponseByKind[Kind],
    request: AnalysisExecutionRequestByKind[Kind],
  ) => boolean;
  responseIdentityError: string;
  normalizeError: (error: unknown) => string;
}

function toDistributionItem(document: DistributionAnalysisDocument): DistributionItem {
  return {
    id: document.id,
    name: document.name,
    sourceDatasetId: document.source.datasetId,
    responses: document.definition.responses,
    weight: document.definition.weight,
    frequency: document.definition.frequency,
    by: document.definition.by,
    nestedSubgroup: document.definition.nestedSubgroup,
    analysis: normalizeDistributionAnalysisForFrontend(document.definition.analysis),
    graphs: document.definition.graphs,
    createdAt: document.createdAt,
  };
}

async function resolveDistributionDependencies(
  overrides?: Partial<AnalysisExecutionDependencies>,
): Promise<AnalysisExecutionDependencies> {
  if (overrides?.getDatasetGeneration && overrides.compute) {
    return overrides as AnalysisExecutionDependencies;
  }

  const [{ dataService }, { distributionService }] = await Promise.all([
    import("../../services/dataService"),
    import("../../services/distributionService"),
  ]);

  return {
    getDatasetGeneration: overrides?.getDatasetGeneration ?? dataService.getDatasetGeneration,
    compute: overrides?.compute ?? distributionService.compute,
  };
}

async function resolveFitYByXDependencies(
  overrides?: Partial<AnalysisExecutionDependencies>,
): Promise<AnalysisExecutionDependencies> {
  if (overrides?.getDatasetGeneration && overrides.computeFitYByX) {
    return overrides as AnalysisExecutionDependencies;
  }
  const [{ dataService }, { fitYByXService }] = await Promise.all([
    import("../../services/dataService"),
    import("../../services/fitYByXService"),
  ]);
  return {
    getDatasetGeneration: overrides?.getDatasetGeneration ?? dataService.getDatasetGeneration,
    computeFitYByX: overrides?.computeFitYByX ?? fitYByXService.compute,
  };
}

async function resolveFitModelDependencies(
  overrides?: Partial<AnalysisExecutionDependencies>,
): Promise<AnalysisExecutionDependencies> {
  if (overrides?.getDatasetGeneration && overrides.runFitModel) {
    return overrides as AnalysisExecutionDependencies;
  }
  const [{ dataService }, { fitModelService }] = await Promise.all([
    import("../../services/dataService"),
    import("../../services/fitModelService"),
  ]);
  return {
    getDatasetGeneration: overrides?.getDatasetGeneration ?? dataService.getDatasetGeneration,
    runFitModel: overrides?.runFitModel ?? fitModelService.run,
  };
}

async function resolveHypothesisTestDependencies(
  overrides?: Partial<AnalysisExecutionDependencies>,
): Promise<AnalysisExecutionDependencies> {
  if (overrides?.getDatasetGeneration && overrides.runHypothesisTest) {
    return overrides as AnalysisExecutionDependencies;
  }
  const [{ dataService }, { hypothesisTestService }] = await Promise.all([
    import("../../services/dataService"),
    import("../../services/hypothesisTestService"),
  ]);
  return {
    getDatasetGeneration: overrides?.getDatasetGeneration ?? dataService.getDatasetGeneration,
    runHypothesisTest: overrides?.runHypothesisTest ?? hypothesisTestService.run,
  };
}

const distributionExecutor = {
  createRequest: (document, generation) => createDistributionRequest(
    toDistributionItem(document),
    generation,
  ),
  fingerprint: (document) => JSON.stringify(stableDistributionReportValue({
    analysisKind: document.analysisKind,
    configRevision: document.configRevision,
    sourceDatasetId: document.source.datasetId,
    responses: document.definition.responses,
    weight: document.definition.weight,
    frequency: document.definition.frequency,
    by: document.definition.by,
    nestedSubgroup: document.definition.nestedSubgroup,
    analysis: normalizeDistributionAnalysisForFrontend(document.definition.analysis),
  })),
  requestIdentity: (request) => request == null
    ? null
    : JSON.stringify(stableDistributionReportValue(request)),
  resolveDependencies: resolveDistributionDependencies,
  compute: (dependencies, request) => {
    if (!dependencies.compute) throw new Error("Distribution compute dependency is unavailable.");
    return dependencies.compute(request);
  },
  responseMatches: (response, request) => response.datasetId === request.datasetId
    && response.generation === request.generation,
  responseIdentityError: "Distribution response identity did not match the request.",
  normalizeError: normalizeDistributionReportError,
} satisfies AnalysisExecutor<"distribution">;

const fitYByXExecutor = {
  createRequest: (document, generation) => ({
    datasetId: document.source.datasetId,
    generation,
    responseColumn: document.definition.response.name,
    factorColumn: document.definition.factor.name,
    personality: document.definition.personality,
    confidenceLevel: document.definition.confidenceLevel,
  }),
  fingerprint: (document) => JSON.stringify(stableDistributionReportValue({
    analysisKind: document.analysisKind,
    configRevision: document.configRevision,
    sourceDatasetId: document.source.datasetId,
    response: document.definition.response,
    factor: document.definition.factor,
    personality: document.definition.personality,
    confidenceLevel: document.definition.confidenceLevel,
  })),
  requestIdentity: (request) => request == null
    ? null
    : JSON.stringify(stableDistributionReportValue(request)),
  resolveDependencies: resolveFitYByXDependencies,
  compute: (dependencies, request) => {
    if (!dependencies.computeFitYByX) throw new Error("Fit Y by X compute dependency is unavailable.");
    return dependencies.computeFitYByX(request);
  },
  responseMatches: (response, request) => response.datasetId === request.datasetId
    && response.generation === request.generation,
  responseIdentityError: "Fit Y by X response identity did not match the request.",
  normalizeError: normalizeFitYByXReportError,
} satisfies AnalysisExecutor<"fitYByX">;

const fitModelExecutor = {
  createRequest: (document, generation) => ({
    datasetId: document.source.datasetId,
    generation,
    responseColumn: document.definition.response.name,
    terms: cloneValue(document.definition.terms),
    centeringMethod: document.definition.centeringMethod,
    confidenceLevel: document.definition.confidenceLevel,
  }),
  fingerprint: (document) => JSON.stringify(stableDistributionReportValue({
    analysisKind: document.analysisKind,
    configRevision: document.configRevision,
    sourceDatasetId: document.source.datasetId,
    response: document.definition.response,
    construct: document.definition.construct,
    terms: document.definition.terms,
    centeringMethod: document.definition.centeringMethod,
    confidenceLevel: document.definition.confidenceLevel,
    migrationIssue: document.definition.migrationIssue ?? null,
  })),
  requestIdentity: (request) => request == null
    ? null
    : JSON.stringify(stableDistributionReportValue(request)),
  resolveDependencies: resolveFitModelDependencies,
  compute: (dependencies, request) => {
    if (!dependencies.runFitModel) throw new Error("Fit Model compute dependency is unavailable.");
    return dependencies.runFitModel(request);
  },
  responseMatches: (response, request) => response.kind !== "fitted"
    || (response.responseColumn === request.responseColumn
      && response.confidenceLevel === request.confidenceLevel),
  responseIdentityError: "Fit Model response identity did not match the request.",
  normalizeError: (error) => {
    if (error instanceof Error && error.message.trim()) return error.message;
    if (typeof error === "string" && error.trim()) return error;
    const message = typeof error === "object" && error !== null ? Reflect.get(error, "message") : null;
    return typeof message === "string" && message.trim() ? message : "Failed to load Fit Model report.";
  },
} satisfies AnalysisExecutor<"fitModel">;

function hypothesisTestFingerprint(document: HypothesisTestAnalysisDocument): string {
  const definition = cloneValue(document.definition);
  if (definition.manualSelection) definition.manualSelection.reason = null;
  return JSON.stringify(stableDistributionReportValue({
    analysisKind: document.analysisKind,
    analysisId: document.id,
    configRevision: document.configRevision,
    sourceDatasetId: document.source.datasetId,
    definition,
  }));
}

const hypothesisTestExecutor = {
  createRequest: (document, generation) => {
    const requestFingerprint = hypothesisTestFingerprint(document);
    return {
      analysisKind: "hypothesisTest",
      analysisId: document.id,
      datasetId: document.source.datasetId,
      generation,
      configRevision: document.configRevision,
      definition: cloneValue(document.definition),
      requestFingerprint,
    };
  },
  fingerprint: hypothesisTestFingerprint,
  requestIdentity: (request) => request == null
    ? null
    : JSON.stringify(stableDistributionReportValue(request)),
  resolveDependencies: resolveHypothesisTestDependencies,
  compute: (dependencies, request) => {
    if (!dependencies.runHypothesisTest) throw new Error("Hypothesis Test compute dependency is unavailable.");
    return dependencies.runHypothesisTest(request);
  },
  responseMatches: (response, request) => response.analysisKind === request.analysisKind
    && response.analysisId === request.analysisId
    && response.datasetId === request.datasetId
    && response.generation === request.generation
    && response.configRevision === request.configRevision
    && response.selectorVersion === request.definition.selectorVersion
    && response.requestFingerprint === request.requestFingerprint,
  responseIdentityError: "Hypothesis Test response identity did not match the request.",
  normalizeError: (error) => {
    if (error instanceof Error && error.message.trim()) return error.message;
    if (typeof error === "string" && error.trim()) return error;
    const message = typeof error === "object" && error !== null ? Reflect.get(error, "message") : null;
    return typeof message === "string" && message.trim() ? message : "Failed to run Hypothesis Test.";
  },
} satisfies AnalysisExecutor<"hypothesisTest">;

export const analysisExecutors = {
  partialLeastSquares: {
    createRequest: (document, generation) => ({
      analysisKind: "partialLeastSquares", analysisId: document.id, datasetId: document.source.datasetId,
      generation, configRevision: document.configRevision, definition: cloneValue(document.definition),
      requestFingerprint: JSON.stringify(stableDistributionReportValue({
        analysisKind: document.analysisKind, analysisId: document.id,
        configRevision: document.configRevision, source: document.source, definition: document.definition,
      })),
    }),
    fingerprint: (document) => JSON.stringify(stableDistributionReportValue({
      analysisKind: document.analysisKind, analysisId: document.id,
      configRevision: document.configRevision, source: document.source, definition: document.definition,
    })),
    requestIdentity: (request) => request == null ? null : JSON.stringify(stableDistributionReportValue(request)),
    resolveDependencies: async (overrides) => {
      if (overrides?.getDatasetGeneration && overrides.runPartialLeastSquares) return {
        getDatasetGeneration: overrides.getDatasetGeneration, runPartialLeastSquares: overrides.runPartialLeastSquares,
      };
      const [{ dataService }, { partialLeastSquaresService }] = await Promise.all([
        import("../../services/dataService"), import("../../services/partialLeastSquaresService"),
      ]);
      return { getDatasetGeneration: overrides?.getDatasetGeneration ?? dataService.getDatasetGeneration,
        runPartialLeastSquares: overrides?.runPartialLeastSquares ?? partialLeastSquaresService.run };
    },
    compute: (dependencies, request) => {
      if (!dependencies.runPartialLeastSquares) throw new Error("PartialLeastSquares compute dependency is unavailable.");
      return dependencies.runPartialLeastSquares(request);
    },
    responseMatches: isPartialLeastSquaresResponse,
    responseIdentityError: "PartialLeastSquares response identity or result did not match the request.",
    normalizeError: (error) => error instanceof Error ? error.message : String(error),
  },
  discriminant: {
    createRequest: (document, generation) => ({
      analysisKind: "discriminant", analysisId: document.id, datasetId: document.source.datasetId,
      generation, configRevision: document.configRevision, definition: cloneValue(document.definition),
      requestFingerprint: JSON.stringify(stableDistributionReportValue({
        analysisKind: document.analysisKind, analysisId: document.id,
        configRevision: document.configRevision, source: document.source, definition: document.definition,
      })),
    }),
    fingerprint: (document) => JSON.stringify(stableDistributionReportValue({
      analysisKind: document.analysisKind, analysisId: document.id,
      configRevision: document.configRevision, source: document.source, definition: document.definition,
    })),
    requestIdentity: (request) => request == null ? null : JSON.stringify(stableDistributionReportValue(request)),
    resolveDependencies: async (overrides) => {
      if (overrides?.getDatasetGeneration && overrides.runDiscriminant) return {
        getDatasetGeneration: overrides.getDatasetGeneration, runDiscriminant: overrides.runDiscriminant,
      };
      const [{ dataService }, { discriminantService }] = await Promise.all([
        import("../../services/dataService"), import("../../services/discriminantService"),
      ]);
      return { getDatasetGeneration: overrides?.getDatasetGeneration ?? dataService.getDatasetGeneration,
        runDiscriminant: overrides?.runDiscriminant ?? discriminantService.run };
    },
    compute: (dependencies, request) => {
      if (!dependencies.runDiscriminant) throw new Error("Discriminant compute dependency is unavailable.");
      return dependencies.runDiscriminant(request);
    },
    responseMatches: isDiscriminantResponse,
    responseIdentityError: "Discriminant response identity or result did not match the request.",
    normalizeError: (error) => error instanceof Error ? error.message : String(error),
  },
  factorAnalysis: {
    createRequest: (document, generation) => ({
      analysisKind: "factorAnalysis", analysisId: document.id, datasetId: document.source.datasetId,
      generation, configRevision: document.configRevision, definition: cloneValue(document.definition),
      requestFingerprint: JSON.stringify(stableDistributionReportValue({
        analysisKind: document.analysisKind, analysisId: document.id,
        configRevision: document.configRevision, source: document.source, definition: document.definition,
      })),
    }),
    fingerprint: (document) => JSON.stringify(stableDistributionReportValue({
      analysisKind: document.analysisKind, analysisId: document.id,
      configRevision: document.configRevision, source: document.source, definition: document.definition,
    })),
    requestIdentity: (request) => request == null ? null : JSON.stringify(stableDistributionReportValue(request)),
    resolveDependencies: async (overrides) => {
      if (overrides?.getDatasetGeneration && overrides.runFactorAnalysis) return {
        getDatasetGeneration: overrides.getDatasetGeneration, runFactorAnalysis: overrides.runFactorAnalysis,
      };
      const [{ dataService }, { factorAnalysisService }] = await Promise.all([
        import("../../services/dataService"), import("../../services/factorAnalysisService"),
      ]);
      return { getDatasetGeneration: overrides?.getDatasetGeneration ?? dataService.getDatasetGeneration,
        runFactorAnalysis: overrides?.runFactorAnalysis ?? factorAnalysisService.run };
    },
    compute: (dependencies, request) => {
      if (!dependencies.runFactorAnalysis) throw new Error("FactorAnalysis compute dependency is unavailable.");
      return dependencies.runFactorAnalysis(request);
    },
    responseMatches: isFactorAnalysisResponse,
    responseIdentityError: "FactorAnalysis response identity or result did not match the request.",
    normalizeError: (error) => error instanceof Error ? error.message : String(error),
  },
  principalComponents: {
    createRequest: (document, generation) => ({
      analysisKind: "principalComponents", analysisId: document.id, datasetId: document.source.datasetId,
      generation, configRevision: document.configRevision, definition: cloneValue(document.definition),
      requestFingerprint: JSON.stringify(stableDistributionReportValue({
        analysisKind: document.analysisKind, analysisId: document.id,
        configRevision: document.configRevision, source: document.source, definition: document.definition,
      })),
    }),
    fingerprint: (document) => JSON.stringify(stableDistributionReportValue({
      analysisKind: document.analysisKind, analysisId: document.id,
      configRevision: document.configRevision, source: document.source, definition: document.definition,
    })),
    requestIdentity: (request) => request == null ? null : JSON.stringify(stableDistributionReportValue(request)),
    resolveDependencies: async (overrides) => {
      if (overrides?.getDatasetGeneration && overrides.runPrincipalComponents) return {
        getDatasetGeneration: overrides.getDatasetGeneration, runPrincipalComponents: overrides.runPrincipalComponents,
      };
      const [{ dataService }, { principalComponentsService }] = await Promise.all([
        import("../../services/dataService"), import("../../services/principalComponentsService"),
      ]);
      return { getDatasetGeneration: overrides?.getDatasetGeneration ?? dataService.getDatasetGeneration,
        runPrincipalComponents: overrides?.runPrincipalComponents ?? principalComponentsService.run };
    },
    compute: (dependencies, request) => {
      if (!dependencies.runPrincipalComponents) throw new Error("PrincipalComponents compute dependency is unavailable.");
      return dependencies.runPrincipalComponents(request);
    },
    responseMatches: isPrincipalComponentsResponse,
    responseIdentityError: "PrincipalComponents response identity or result did not match the request.",
    normalizeError: (error) => error instanceof Error ? error.message : String(error),
  },
  multivariateCorrelation: {
    createRequest: (document, generation) => ({
      analysisKind: "multivariateCorrelation", analysisId: document.id, datasetId: document.source.datasetId,
      generation, configRevision: document.configRevision, definition: cloneValue(document.definition),
      requestFingerprint: JSON.stringify(stableDistributionReportValue({
        analysisKind: document.analysisKind, analysisId: document.id,
        configRevision: document.configRevision, source: document.source, definition: document.definition,
      })),
    }),
    fingerprint: (document) => JSON.stringify(stableDistributionReportValue({
      analysisKind: document.analysisKind, analysisId: document.id,
      configRevision: document.configRevision, source: document.source, definition: document.definition,
    })),
    requestIdentity: (request) => request == null ? null : JSON.stringify(stableDistributionReportValue(request)),
    resolveDependencies: async (overrides) => {
      if (overrides?.getDatasetGeneration && overrides.runMultivariateCorrelation) return {
        getDatasetGeneration: overrides.getDatasetGeneration, runMultivariateCorrelation: overrides.runMultivariateCorrelation,
      };
      const [{ dataService }, { multivariateCorrelationService }] = await Promise.all([
        import("../../services/dataService"), import("../../services/multivariateCorrelationService"),
      ]);
      return { getDatasetGeneration: overrides?.getDatasetGeneration ?? dataService.getDatasetGeneration,
        runMultivariateCorrelation: overrides?.runMultivariateCorrelation ?? multivariateCorrelationService.run };
    },
    compute: (dependencies, request) => {
      if (!dependencies.runMultivariateCorrelation) throw new Error("Correlation compute dependency is unavailable.");
      return dependencies.runMultivariateCorrelation(request);
    },
    responseMatches: isMultivariateCorrelationResponse,
    responseIdentityError: "Correlation response identity or result did not match the request.",
    normalizeError: (error) => error instanceof Error ? error.message : String(error),
  },
  ocCurve: {
    createRequest: (document, generation) => ({
      analysisKind: "ocCurve", analysisId: document.id, datasetId: document.source.datasetId,
      generation, configRevision: document.configRevision, definition: cloneValue(document.definition),
      requestFingerprint: JSON.stringify(stableDistributionReportValue({
        analysisKind: document.analysisKind, analysisId: document.id,
        configRevision: document.configRevision, source: document.source, definition: document.definition,
      })),
    }),
    fingerprint: (document) => JSON.stringify(stableDistributionReportValue({
      analysisKind: document.analysisKind, analysisId: document.id,
      configRevision: document.configRevision, source: document.source, definition: document.definition,
    })),
    requestIdentity: (request) => request == null ? null : JSON.stringify(stableDistributionReportValue(request)),
    resolveDependencies: async (overrides) => {
      if (overrides?.getDatasetGeneration && overrides.runOcCurve) return {
        getDatasetGeneration: overrides.getDatasetGeneration, runOcCurve: overrides.runOcCurve,
      };
      const [{ dataService }, { ocCurveService }] = await Promise.all([
        import("../../services/dataService"), import("../../services/ocCurveService"),
      ]);
      return { getDatasetGeneration: overrides?.getDatasetGeneration ?? dataService.getDatasetGeneration,
        runOcCurve: overrides?.runOcCurve ?? ocCurveService.run };
    },
    compute: (dependencies, request) => {
      if (!dependencies.runOcCurve) throw new Error("OC compute dependency is unavailable.");
      return dependencies.runOcCurve(request);
    },
    responseMatches: isOcCurveResponse,
    responseIdentityError: "OC response identity or result did not match the request.",
    normalizeError: (error) => error instanceof Error ? error.message : String(error),
  },
  processScreening: {
    createRequest: (document, generation) => ({
      analysisKind: "processScreening", analysisId: document.id, datasetId: document.source.datasetId,
      generation, configRevision: document.configRevision, definition: cloneValue(document.definition),
      requestFingerprint: JSON.stringify(stableDistributionReportValue({
        analysisKind: document.analysisKind, analysisId: document.id,
        configRevision: document.configRevision, source: document.source, definition: document.definition,
      })),
    }),
    fingerprint: (document) => JSON.stringify(stableDistributionReportValue({
      analysisKind: document.analysisKind, analysisId: document.id,
      configRevision: document.configRevision, source: document.source, definition: document.definition,
    })),
    requestIdentity: (request) => request == null ? null : JSON.stringify(stableDistributionReportValue(request)),
    resolveDependencies: async (overrides) => {
      if (overrides?.getDatasetGeneration && overrides.runProcessScreening) return {
        getDatasetGeneration: overrides.getDatasetGeneration, runProcessScreening: overrides.runProcessScreening,
      };
      const [{ dataService }, { processScreeningService }] = await Promise.all([
        import("../../services/dataService"), import("../../services/processScreeningService"),
      ]);
      return { getDatasetGeneration: overrides?.getDatasetGeneration ?? dataService.getDatasetGeneration,
        runProcessScreening: overrides?.runProcessScreening ?? processScreeningService.run };
    },
    compute: (dependencies, request) => {
      if (!dependencies.runProcessScreening) throw new Error("Process Screening compute dependency is unavailable.");
      return dependencies.runProcessScreening(request);
    },
    responseMatches: (response, request) => response.analysisKind === request.analysisKind
      && response.analysisId === request.analysisId && response.datasetId === request.datasetId
      && response.generation === request.generation && response.configRevision === request.configRevision
      && response.requestFingerprint === request.requestFingerprint,
    responseIdentityError: "Process Screening response identity did not match the request.",
    normalizeError: (error) => error instanceof Error ? error.message : String(error),
  },
  pareto: {
    createRequest: (document, generation) => ({
      analysisKind: "pareto", analysisId: document.id, datasetId: document.source.datasetId,
      generation, configRevision: document.configRevision, definition: cloneValue(document.definition),
      requestFingerprint: JSON.stringify(stableDistributionReportValue({
        analysisKind: document.analysisKind, analysisId: document.id,
        configRevision: document.configRevision, source: document.source, definition: document.definition,
      })),
    }),
    fingerprint: (document) => JSON.stringify(stableDistributionReportValue({
      analysisKind: document.analysisKind, analysisId: document.id,
      configRevision: document.configRevision, source: document.source, definition: document.definition,
    })),
    requestIdentity: (request) => request == null ? null : JSON.stringify(stableDistributionReportValue(request)),
    resolveDependencies: async (overrides) => {
      if (overrides?.getDatasetGeneration && overrides.runPareto) return overrides as AnalysisExecutionDependencies;
      const [{ dataService }, { paretoService }] = await Promise.all([
        import("../../services/dataService"), import("../../services/paretoService"),
      ]);
      return { getDatasetGeneration: overrides?.getDatasetGeneration ?? dataService.getDatasetGeneration,
        runPareto: overrides?.runPareto ?? paretoService.run };
    },
    compute: (dependencies, request) => {
      if (!dependencies.runPareto) throw new Error("Pareto compute dependency is unavailable.");
      return dependencies.runPareto(request);
    },
    responseMatches: (response, request) => response.analysisKind === request.analysisKind
      && response.analysisId === request.analysisId && response.datasetId === request.datasetId
      && response.generation === request.generation && response.configRevision === request.configRevision
      && response.requestFingerprint === request.requestFingerprint,
    responseIdentityError: "Pareto response identity did not match the request.",
    normalizeError: (error) => error instanceof Error ? error.message : String(error),
  },
  controlChart: {
    createRequest: (document, generation) => ({
      analysisKind: "controlChart", analysisId: document.id, datasetId: document.source.datasetId,
      generation, configRevision: document.configRevision, definition: cloneValue(document.definition),
      requestFingerprint: JSON.stringify(stableDistributionReportValue({
        analysisKind: document.analysisKind, analysisId: document.id,
        configRevision: document.configRevision, source: document.source, definition: document.definition,
      })),
    }),
    fingerprint: (document) => JSON.stringify(stableDistributionReportValue({
      analysisKind: document.analysisKind, analysisId: document.id,
      configRevision: document.configRevision, source: document.source, definition: document.definition,
    })),
    requestIdentity: (request) => request == null ? null : JSON.stringify(stableDistributionReportValue(request)),
    resolveDependencies: async (overrides) => {
      if (overrides?.getDatasetGeneration && overrides.runControlChart) return overrides as AnalysisExecutionDependencies;
      const [{ dataService }, { controlChartService }] = await Promise.all([
        import("../../services/dataService"), import("../../services/controlChartService"),
      ]);
      return { getDatasetGeneration: overrides?.getDatasetGeneration ?? dataService.getDatasetGeneration,
        runControlChart: overrides?.runControlChart ?? controlChartService.run };
    },
    compute: (dependencies, request) => {
      if (!dependencies.runControlChart) throw new Error("Control-chart compute dependency is unavailable.");
      return dependencies.runControlChart(request);
    },
    responseMatches: (response, request) => response.analysisKind === request.analysisKind
      && response.analysisId === request.analysisId && response.datasetId === request.datasetId
      && response.generation === request.generation && response.configRevision === request.configRevision
      && response.requestFingerprint === request.requestFingerprint && response.chartType === request.definition.chartType,
    responseIdentityError: "Control-chart response identity did not match the request.",
    normalizeError: (error) => error instanceof Error ? error.message : String(error),
  },
  msa: {
    createRequest: (document, generation) => ({
      analysisKind: "msa", analysisId: document.id, datasetId: document.source.datasetId,
      generation, configRevision: document.configRevision, definition: cloneValue(document.definition),
      requestFingerprint: JSON.stringify(stableDistributionReportValue({
        analysisKind: document.analysisKind, analysisId: document.id,
        configRevision: document.configRevision, source: document.source, definition: document.definition,
      })),
    }),
    fingerprint: (document) => JSON.stringify(stableDistributionReportValue({
      analysisKind: document.analysisKind, analysisId: document.id,
      configRevision: document.configRevision, source: document.source, definition: document.definition,
    })),
    requestIdentity: (request) => request == null ? null : JSON.stringify(stableDistributionReportValue(request)),
    resolveDependencies: async (overrides) => {
      if (overrides?.getDatasetGeneration && overrides.runMsa) return overrides as AnalysisExecutionDependencies;
      const [{ dataService }, { msaService }] = await Promise.all([
        import("../../services/dataService"), import("../../services/msaService"),
      ]);
      return {
        getDatasetGeneration: overrides?.getDatasetGeneration ?? dataService.getDatasetGeneration,
        runMsa: overrides?.runMsa ?? msaService.run,
      };
    },
    compute: (dependencies, request) => {
      if (!dependencies.runMsa) throw new Error("MSA compute dependency is unavailable.");
      return dependencies.runMsa(request);
    },
    responseMatches: (response, request) => response.analysisKind === request.analysisKind
      && response.analysisId === request.analysisId && response.datasetId === request.datasetId
      && response.generation === request.generation && response.configRevision === request.configRevision
      && response.requestFingerprint === request.requestFingerprint && response.study === request.definition.study
      && response.calculationMode === request.definition.settings.calculationMode
      && response.method === request.definition.settings.method
      && (request.definition.settings.method !== "emp" || response.emp != null)
      && (!["crossed", "advanced", "expanded", "destructive"].includes(request.definition.study)
        || (response.dispersion?.chartType === (request.definition.settings.chartDispersionType ?? "range")
          && (!request.definition.settings.calculationMode || (
            response.model === request.definition.settings.model
            && (request.definition.settings.estimator === "auto"
              ? ["balancedEMS", "boundedREML"].includes(response.estimator)
              : response.estimator === ({ reml: "boundedREML", ems: "balancedEMS", averageRange: "averageRange" } as const)[request.definition.settings.estimator])
          )))),
    responseIdentityError: "MSA response identity did not match the request.",
    normalizeError: (error) => error instanceof Error ? error.message : String(error),
  },
  distribution: distributionExecutor,
  fitYByX: fitYByXExecutor,
  fitModel: fitModelExecutor,
  hypothesisTest: hypothesisTestExecutor,
} satisfies { [Kind in AnalysisKind]: AnalysisExecutor<Kind> };

export function distributionAnalysisDefinitionFingerprint(
  document: DistributionAnalysisDocument,
): string {
  return analysisExecutors.distribution.fingerprint(document);
}

export function fitYByXAnalysisDefinitionFingerprint(
  document: FitYByXAnalysisDocument,
): string {
  return analysisExecutors.fitYByX.fingerprint(document);
}

export function fitModelAnalysisDefinitionFingerprint(
  document: FitModelAnalysisDocument,
): string {
  return analysisExecutors.fitModel.fingerprint(document);
}

export function hypothesisTestAnalysisDefinitionFingerprint(
  document: HypothesisTestAnalysisDocument,
): string {
  return analysisExecutors.hypothesisTest.fingerprint(document);
}

export function createAnalysisExecutionRequest(
  document: AnalysisDocumentByKind["partialLeastSquares"],
  generation: number,
): AnalysisExecutionRequestByKind["partialLeastSquares"];
export function createAnalysisExecutionRequest(
  document: AnalysisDocumentByKind["discriminant"],
  generation: number,
): AnalysisExecutionRequestByKind["discriminant"];
export function createAnalysisExecutionRequest(
  document: AnalysisDocumentByKind["factorAnalysis"],
  generation: number,
): AnalysisExecutionRequestByKind["factorAnalysis"];
export function createAnalysisExecutionRequest(
  document: AnalysisDocumentByKind["principalComponents"],
  generation: number,
): AnalysisExecutionRequestByKind["principalComponents"];
export function createAnalysisExecutionRequest(
  document: AnalysisDocumentByKind["multivariateCorrelation"],
  generation: number,
): AnalysisExecutionRequestByKind["multivariateCorrelation"];
export function createAnalysisExecutionRequest(
  document: AnalysisDocumentByKind["ocCurve"],
  generation: number,
): AnalysisExecutionRequestByKind["ocCurve"];
export function createAnalysisExecutionRequest(
  document: AnalysisDocumentByKind["processScreening"],
  generation: number,
): AnalysisExecutionRequestByKind["processScreening"];
export function createAnalysisExecutionRequest(
  document: AnalysisDocumentByKind["pareto"],
  generation: number,
): AnalysisExecutionRequestByKind["pareto"];
export function createAnalysisExecutionRequest(
  document: AnalysisDocumentByKind["controlChart"],
  generation: number,
): AnalysisExecutionRequestByKind["controlChart"];
export function createAnalysisExecutionRequest(
  document: AnalysisDocumentByKind["msa"],
  generation: number,
): AnalysisExecutionRequestByKind["msa"];
export function createAnalysisExecutionRequest(
  document: AnalysisDocumentByKind["distribution"],
  generation: number,
): AnalysisExecutionRequestByKind["distribution"];
export function createAnalysisExecutionRequest(
  document: AnalysisDocumentByKind["fitYByX"],
  generation: number,
): AnalysisExecutionRequestByKind["fitYByX"];
export function createAnalysisExecutionRequest(
  document: AnalysisDocumentByKind["fitModel"],
  generation: number,
): AnalysisExecutionRequestByKind["fitModel"];
export function createAnalysisExecutionRequest(
  document: AnalysisDocumentByKind["hypothesisTest"],
  generation: number,
): AnalysisExecutionRequestByKind["hypothesisTest"];
export function createAnalysisExecutionRequest(
  document: AnalysisDocumentByKind[AnalysisKind],
  generation: number,
): AnalysisExecutionRequestByKind[AnalysisKind];
export function createAnalysisExecutionRequest(
  document: AnalysisDocumentByKind[AnalysisKind],
  generation: number,
): AnalysisExecutionRequestByKind[AnalysisKind] {
  if (document.analysisKind === "partialLeastSquares") return analysisExecutors.partialLeastSquares.createRequest(document, generation);
  if (document.analysisKind === "discriminant") return analysisExecutors.discriminant.createRequest(document, generation);
  if (document.analysisKind === "factorAnalysis") return analysisExecutors.factorAnalysis.createRequest(document, generation);
  if (document.analysisKind === "principalComponents") return analysisExecutors.principalComponents.createRequest(document, generation);
  if (document.analysisKind === "multivariateCorrelation") return analysisExecutors.multivariateCorrelation.createRequest(document, generation);
  if (document.analysisKind === "ocCurve") return analysisExecutors.ocCurve.createRequest(document, generation);
  if (document.analysisKind === "processScreening") return analysisExecutors.processScreening.createRequest(document, generation);
  if (document.analysisKind === "pareto") return analysisExecutors.pareto.createRequest(document, generation);
  if (document.analysisKind === "controlChart") return analysisExecutors.controlChart.createRequest(document, generation);
  if (document.analysisKind === "msa") return analysisExecutors.msa.createRequest(document, generation);
  if (document.analysisKind === "distribution") {
    return analysisExecutors.distribution.createRequest(document, generation);
  }
  if (document.analysisKind === "fitYByX") {
    return analysisExecutors.fitYByX.createRequest(document, generation);
  }
  if (document.analysisKind === "fitModel") {
    return analysisExecutors.fitModel.createRequest(document, generation);
  }
  return analysisExecutors.hypothesisTest.createRequest(document, generation);
}

export function createWorkflowAnalysisExecutionRequest(
  document: AnalysisDocumentByKind[AnalysisKind],
  sourceDatasetId: string,
  generation: number,
): AnalysisExecutionRequestByKind[AnalysisKind] {
  if (sourceDatasetId.trim().length === 0) {
    throw new Error("Workflow Analysis source dataset ID is required.");
  }
  const boundDocument = {
    ...document,
    source: { datasetId: sourceDatasetId },
  } as AnalysisDocumentByKind[AnalysisKind];
  return createAnalysisExecutionRequest(boundDocument, generation);
}