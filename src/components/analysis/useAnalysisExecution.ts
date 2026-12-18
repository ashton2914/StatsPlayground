import { useEffect, useState } from "react";
import type { AnalysisDocument, AnalysisKind } from "@/types/analysis";
import type { DatasetMeta } from "@/types/data";
import type {
  DistributionRequest,
} from "@/types/distribution";
import type { FitYByXRequest } from "@/types/fitYByX";
import type { FitModelRequest } from "@/types/fitModel";
import type { HypothesisTestRequest } from "@/types/hypothesisTest";
import type { MsaRequest, MsaResponse } from "@/types/msa";
import type { ControlChartRequest, ControlChartResponse } from "@/types/controlChart";
import type { ParetoRequest, ParetoResponse } from "@/types/pareto";
import type { OcCurveRequest, OcCurveResponse } from "@/types/ocCurve";
import type { PartialLeastSquaresRequest, PartialLeastSquaresResponse } from "@/types/partialLeastSquares";
import type { DiscriminantRequest, DiscriminantResponse } from "@/types/discriminant";
import type { FactorAnalysisRequest, FactorAnalysisResponse } from "@/types/factorAnalysis";
import type { PrincipalComponentsRequest, PrincipalComponentsResponse } from "@/types/principalComponents";
import type { MultivariateCorrelationRequest, MultivariateCorrelationResponse } from "@/types/multivariateCorrelation";
import type { ProcessScreeningRequest, ProcessScreeningResponse } from "@/types/processScreening";

import {
  analysisExecutors,
  createAnalysisExecutionRequest,
  distributionAnalysisDefinitionFingerprint,
  fitYByXAnalysisDefinitionFingerprint,
  fitModelAnalysisDefinitionFingerprint,
  hypothesisTestAnalysisDefinitionFingerprint,
  type AnalysisExecutionDependencies,
  type AnalysisExecutionRequestByKind,
  type AnalysisExecutionResponseByKind,
} from "./analysisExecutors";

export {
  createAnalysisExecutionRequest,
  distributionAnalysisDefinitionFingerprint,
  fitYByXAnalysisDefinitionFingerprint,
  fitModelAnalysisDefinitionFingerprint,
  hypothesisTestAnalysisDefinitionFingerprint,
};
export type { AnalysisExecutionDependencies };

interface AnalysisExecutionControllerDependencies extends AnalysisExecutionDependencies {
  getCurrentAnalysis?: () => AnalysisDocument | null | undefined;
  getCurrentDataset?: () => DatasetMeta | null | undefined;
}

type AnalysisExecutionActiveState<Kind extends AnalysisKind> =
  | {
      status: "loading";
      analysisKind: Kind;
      analysisId: string;
      datasetId: string;
      configRevision: number;
      request: AnalysisExecutionRequestByKind[Kind] | null;
    }
  | {
      status: "success";
      analysisKind: Kind;
      analysisId: string;
      datasetId: string;
      configRevision: number;
      request: AnalysisExecutionRequestByKind[Kind];
      result: AnalysisExecutionResponseByKind[Kind];
    }
  | {
      status: "error";
      analysisKind: Kind;
      analysisId: string;
      datasetId: string;
      configRevision: number;
      request: AnalysisExecutionRequestByKind[Kind] | null;
      error: string;
    };

export type AnalysisExecutionState = { status: "idle" } | {
  [Kind in AnalysisKind]: AnalysisExecutionActiveState<Kind>;
}[AnalysisKind];

export const ANALYSIS_EXECUTION_IDLE_STATE: AnalysisExecutionState = { status: "idle" };

interface AnalysisExecutionControllerOptions extends AnalysisExecutionControllerDependencies {
  onStateChange?: (state: AnalysisExecutionState, fence: AnalysisExecutionFence | null) => void;
}

interface AnalysisExecutionFence {
  analysisKind: AnalysisDocument["analysisKind"];
  analysisId: string;
  configRevision: number;
  datasetId: string;
  datasetGeneration: number;
  sourceDataVersion: string;
  fingerprint: string;
  requestIdentity: string | null;
}

interface AnalysisExecutionSnapshot {
  state: AnalysisExecutionState;
  fence: AnalysisExecutionFence | null;
}

export interface AnalysisExecutionResult extends AnalysisExecutionSnapshot {}

interface ActiveAnalysisRequest {
  token: number;
  analysisKind: AnalysisDocument["analysisKind"];
  analysisId: string;
  configRevision: number;
  datasetId: string;
  sourceDataVersion: string;
  generation: number | null;
  fingerprint: string;
  requestIdentity: string | null;
}

export interface AnalysisExecutionController {
  getState: () => AnalysisExecutionState;
  load: (item: AnalysisDocument, dataset: DatasetMeta) => Promise<void>;
  cancel: () => void;
  dispose: () => void;
}

function analysisExecutionRequestIdentity(
  item: AnalysisDocument,
  request: AnalysisExecutionRequestByKind[AnalysisKind] | null,
): string | null {
  if (item.analysisKind === "partialLeastSquares") return analysisExecutors.partialLeastSquares.requestIdentity(request as PartialLeastSquaresRequest | null);
  if (item.analysisKind === "discriminant") return analysisExecutors.discriminant.requestIdentity(request as DiscriminantRequest | null);
  if (item.analysisKind === "factorAnalysis") return analysisExecutors.factorAnalysis.requestIdentity(request as FactorAnalysisRequest | null);
  if (item.analysisKind === "principalComponents") return analysisExecutors.principalComponents.requestIdentity(request as PrincipalComponentsRequest | null);
  if (item.analysisKind === "multivariateCorrelation") return analysisExecutors.multivariateCorrelation.requestIdentity(request as MultivariateCorrelationRequest | null);
  if (item.analysisKind === "ocCurve") return analysisExecutors.ocCurve.requestIdentity(request as OcCurveRequest | null);
  if (item.analysisKind === "processScreening") return analysisExecutors.processScreening.requestIdentity(request as ProcessScreeningRequest | null);
  if (item.analysisKind === "pareto") return analysisExecutors.pareto.requestIdentity(request as ParetoRequest | null);
  if (item.analysisKind === "controlChart") return analysisExecutors.controlChart.requestIdentity(request as ControlChartRequest | null);
  if (item.analysisKind === "msa") return analysisExecutors.msa.requestIdentity(request as MsaRequest | null);
  if (item.analysisKind === "distribution") {
    return analysisExecutors.distribution.requestIdentity(request as DistributionRequest | null);
  }
  if (item.analysisKind === "fitYByX") {
    return analysisExecutors.fitYByX.requestIdentity(request as FitYByXRequest | null);
  }
  if (item.analysisKind === "fitModel") {
    return analysisExecutors.fitModel.requestIdentity(request as FitModelRequest | null);
  }
  return analysisExecutors.hypothesisTest.requestIdentity(request as HypothesisTestRequest | null);
}

function analysisDefinitionFingerprint(item: AnalysisDocument): string {
  if (item.analysisKind === "partialLeastSquares") return analysisExecutors.partialLeastSquares.fingerprint(item);
  if (item.analysisKind === "discriminant") return analysisExecutors.discriminant.fingerprint(item);
  if (item.analysisKind === "factorAnalysis") return analysisExecutors.factorAnalysis.fingerprint(item);
  if (item.analysisKind === "principalComponents") return analysisExecutors.principalComponents.fingerprint(item);
  if (item.analysisKind === "multivariateCorrelation") return analysisExecutors.multivariateCorrelation.fingerprint(item);
  if (item.analysisKind === "ocCurve") return analysisExecutors.ocCurve.fingerprint(item);
  if (item.analysisKind === "processScreening") return analysisExecutors.processScreening.fingerprint(item);
  if (item.analysisKind === "pareto") return analysisExecutors.pareto.fingerprint(item);
  if (item.analysisKind === "controlChart") return analysisExecutors.controlChart.fingerprint(item);
  if (item.analysisKind === "msa") return analysisExecutors.msa.fingerprint(item);
  if (item.analysisKind === "distribution") return analysisExecutors.distribution.fingerprint(item);
  if (item.analysisKind === "fitYByX") return analysisExecutors.fitYByX.fingerprint(item);
  if (item.analysisKind === "fitModel") return analysisExecutors.fitModel.fingerprint(item);
  return analysisExecutors.hypothesisTest.fingerprint(item);
}

function createAnalysisExecutionFence(
  item: AnalysisDocument,
  dataset: DatasetMeta,
  request: AnalysisExecutionRequestByKind[AnalysisKind] | null,
): AnalysisExecutionFence {
  return {
    analysisKind: item.analysisKind,
    analysisId: item.id,
    configRevision: item.configRevision,
    datasetId: dataset.id,
    datasetGeneration: dataset.generation,
    sourceDataVersion: dataset.updatedAt,
    fingerprint: analysisDefinitionFingerprint(item),
    requestIdentity: analysisExecutionRequestIdentity(item, request),
  };
}

function fenceMatchesCurrentInputs(
  captured: AnalysisExecutionFence | null,
  current: AnalysisExecutionFence,
): boolean {
  return captured != null
    && captured.analysisKind === current.analysisKind
    && captured.analysisId === current.analysisId
    && captured.configRevision === current.configRevision
    && captured.datasetId === current.datasetId
    && captured.datasetGeneration === current.datasetGeneration
    && captured.sourceDataVersion === current.sourceDataVersion
    && captured.fingerprint === current.fingerprint
    && (captured.requestIdentity == null || captured.requestIdentity === current.requestIdentity);
}

function createMaskedLoadingState(
  item: AnalysisDocument,
  dataset: DatasetMeta,
): AnalysisExecutionState {
  return {
    status: "loading",
    analysisKind: item.analysisKind,
    analysisId: item.id,
    datasetId: dataset.id,
    configRevision: item.configRevision,
    request: null,
  };
}

function maskAnalysisExecutionState(
  snapshot: AnalysisExecutionSnapshot,
  item: AnalysisDocument | null | undefined,
  dataset: DatasetMeta | null | undefined,
): AnalysisExecutionState {
  if (item == null || dataset == null) {
    return snapshot.state.status === "idle" ? snapshot.state : ANALYSIS_EXECUTION_IDLE_STATE;
  }

  const currentFence = createAnalysisExecutionFence(
    item,
    dataset,
    createAnalysisExecutionRequest(item, dataset.generation),
  );
  if (fenceMatchesCurrentInputs(snapshot.fence, currentFence)) {
    return snapshot.state;
  }

  return createMaskedLoadingState(item, dataset);
}

export function createAnalysisExecutionController(
  options: AnalysisExecutionControllerOptions,
): AnalysisExecutionController {
  let state: AnalysisExecutionState = ANALYSIS_EXECUTION_IDLE_STATE;
  let active: ActiveAnalysisRequest | null = null;
  let nextToken = 0;
  let disposed = false;

  const emit = (nextState: AnalysisExecutionState, fence: AnalysisExecutionFence | null = null) => {
    state = nextState;
    options.onStateChange?.(nextState, fence);
  };

  const isActive = (candidate: ActiveAnalysisRequest) =>
    !disposed
      && active?.token === candidate.token
      && active.analysisKind === candidate.analysisKind
      && active.analysisId === candidate.analysisId
      && active.configRevision === candidate.configRevision
      && active.datasetId === candidate.datasetId
      && active.sourceDataVersion === candidate.sourceDataVersion
      && active.generation === candidate.generation
      && active.fingerprint === candidate.fingerprint
      && active.requestIdentity === candidate.requestIdentity;

  const invalidate = () => {
    nextToken += 1;
    active = null;
  };

  return {
    getState: () => state,
    cancel: () => {
      if (disposed) return;
      invalidate();
      emit(ANALYSIS_EXECUTION_IDLE_STATE, null);
    },
    dispose: () => {
      disposed = true;
      invalidate();
    },
    load: async (item, dataset) => {
      if (item.analysisKind === "fitModel" && item.definition.migrationIssue) {
        invalidate();
        emit({
          status: "error",
          analysisKind: "fitModel",
          analysisId: item.id,
          datasetId: dataset.id,
          configRevision: item.configRevision,
          request: null,
          error: item.definition.migrationIssue.detail,
        }, createAnalysisExecutionFence(item, dataset, null));
        return;
      }
      const pendingFence = createAnalysisExecutionFence(item, dataset, null);
      const pending: ActiveAnalysisRequest = {
        token: ++nextToken,
        analysisKind: item.analysisKind,
        analysisId: item.id,
        configRevision: item.configRevision,
        datasetId: dataset.id,
        sourceDataVersion: dataset.updatedAt,
        generation: null,
        fingerprint: analysisDefinitionFingerprint(item),
        requestIdentity: null,
      };
      active = pending;
      emit({
        status: "loading",
        analysisKind: pending.analysisKind,
        analysisId: pending.analysisId,
        datasetId: pending.datasetId,
        configRevision: pending.configRevision,
        request: null,
      }, pendingFence);

      let request: AnalysisExecutionRequestByKind[AnalysisKind] | null = null;
      try {
        const generation = await options.getDatasetGeneration(pending.datasetId);
        if (!isActive(pending)) return;

        request = createAnalysisExecutionRequest(item, generation);
        const running = {
          ...pending,
          generation,
          requestIdentity: analysisExecutionRequestIdentity(item, request),
        };
        active = running;
        const runningFence = createAnalysisExecutionFence(item, dataset, request);
        emit({
          status: "loading",
          analysisKind: running.analysisKind,
          analysisId: running.analysisId,
          datasetId: running.datasetId,
          configRevision: running.configRevision,
          request,
        } as AnalysisExecutionState, runningFence);

        const result = item.analysisKind === "partialLeastSquares"
          ? await analysisExecutors.partialLeastSquares.compute(options, request as PartialLeastSquaresRequest)
          : item.analysisKind === "discriminant"
          ? await analysisExecutors.discriminant.compute(options, request as DiscriminantRequest)
          : item.analysisKind === "factorAnalysis"
          ? await analysisExecutors.factorAnalysis.compute(options, request as FactorAnalysisRequest)
          : item.analysisKind === "principalComponents"
          ? await analysisExecutors.principalComponents.compute(options, request as PrincipalComponentsRequest)
          : item.analysisKind === "multivariateCorrelation"
          ? await analysisExecutors.multivariateCorrelation.compute(options, request as MultivariateCorrelationRequest)
          : item.analysisKind === "ocCurve"
          ? await analysisExecutors.ocCurve.compute(options, request as OcCurveRequest)
          : item.analysisKind === "processScreening"
          ? await analysisExecutors.processScreening.compute(options, request as ProcessScreeningRequest)
          : item.analysisKind === "pareto"
          ? await analysisExecutors.pareto.compute(options, request as ParetoRequest)
          : item.analysisKind === "controlChart"
          ? await analysisExecutors.controlChart.compute(options, request as ControlChartRequest)
          : item.analysisKind === "msa"
          ? await analysisExecutors.msa.compute(options, request as MsaRequest)
          : item.analysisKind === "distribution"
          ? await analysisExecutors.distribution.compute(options, request as DistributionRequest)
          : item.analysisKind === "fitYByX"
            ? await analysisExecutors.fitYByX.compute(options, request as FitYByXRequest)
            : item.analysisKind === "fitModel"
              ? await analysisExecutors.fitModel.compute(options, request as FitModelRequest)
              : await analysisExecutors.hypothesisTest.compute(options, request as HypothesisTestRequest);
        if (!isActive(running)) return;

        const currentAnalysis = options.getCurrentAnalysis?.();
        if (currentAnalysis != null && (
          currentAnalysis.analysisKind !== running.analysisKind
          || currentAnalysis.id !== running.analysisId
          || currentAnalysis.configRevision !== running.configRevision
          || currentAnalysis.source.datasetId !== running.datasetId
          || analysisDefinitionFingerprint(currentAnalysis) !== running.fingerprint
        )) {
          invalidate();
          emit(ANALYSIS_EXECUTION_IDLE_STATE, null);
          return;
        }

        const currentDataset = options.getCurrentDataset?.();
        if (currentDataset != null && (
          currentDataset.id !== running.datasetId
          || currentDataset.updatedAt !== running.sourceDataVersion
          || currentDataset.generation !== running.generation
        )) {
          invalidate();
          emit(ANALYSIS_EXECUTION_IDLE_STATE, null);
          return;
        }

        const currentGeneration = await options.getDatasetGeneration(running.datasetId);
        if (!isActive(running)) return;
        if (currentGeneration !== running.generation) {
          invalidate();
          emit(ANALYSIS_EXECUTION_IDLE_STATE, null);
          return;
        }

        const responseMatches = item.analysisKind === "partialLeastSquares"
          ? analysisExecutors.partialLeastSquares.responseMatches(result as PartialLeastSquaresResponse, request as PartialLeastSquaresRequest)
          : item.analysisKind === "discriminant"
          ? analysisExecutors.discriminant.responseMatches(result as DiscriminantResponse, request as DiscriminantRequest)
          : item.analysisKind === "factorAnalysis"
          ? analysisExecutors.factorAnalysis.responseMatches(result as FactorAnalysisResponse, request as FactorAnalysisRequest)
          : item.analysisKind === "principalComponents"
          ? analysisExecutors.principalComponents.responseMatches(result as PrincipalComponentsResponse, request as PrincipalComponentsRequest)
          : item.analysisKind === "multivariateCorrelation"
          ? analysisExecutors.multivariateCorrelation.responseMatches(result as MultivariateCorrelationResponse, request as MultivariateCorrelationRequest)
          : item.analysisKind === "ocCurve"
          ? analysisExecutors.ocCurve.responseMatches(result as OcCurveResponse, request as OcCurveRequest)
          : item.analysisKind === "processScreening"
          ? analysisExecutors.processScreening.responseMatches(result as ProcessScreeningResponse, request as ProcessScreeningRequest)
          : item.analysisKind === "pareto"
          ? analysisExecutors.pareto.responseMatches(result as ParetoResponse, request as ParetoRequest)
          : item.analysisKind === "controlChart"
          ? analysisExecutors.controlChart.responseMatches(result as ControlChartResponse, request as ControlChartRequest)
          : item.analysisKind === "msa"
          ? analysisExecutors.msa.responseMatches(result as MsaResponse, request as MsaRequest)
          : item.analysisKind === "distribution"
          ? analysisExecutors.distribution.responseMatches(
            result as AnalysisExecutionResponseByKind["distribution"],
            request as DistributionRequest,
          )
          : item.analysisKind === "fitYByX"
            ? analysisExecutors.fitYByX.responseMatches(
              result as AnalysisExecutionResponseByKind["fitYByX"],
              request as FitYByXRequest,
            )
            : item.analysisKind === "fitModel"
              ? analysisExecutors.fitModel.responseMatches(
                result as AnalysisExecutionResponseByKind["fitModel"],
                request as FitModelRequest,
              )
              : analysisExecutors.hypothesisTest.responseMatches(
                result as AnalysisExecutionResponseByKind["hypothesisTest"],
                request as HypothesisTestRequest,
              );
        if (!responseMatches) {
          active = null;
          emit({
            status: "error",
            analysisKind: running.analysisKind,
            analysisId: running.analysisId,
            datasetId: running.datasetId,
            configRevision: running.configRevision,
            request,
            error: item.analysisKind === "partialLeastSquares" ? analysisExecutors.partialLeastSquares.responseIdentityError : item.analysisKind === "discriminant" ? analysisExecutors.discriminant.responseIdentityError : item.analysisKind === "factorAnalysis" ? analysisExecutors.factorAnalysis.responseIdentityError : item.analysisKind === "principalComponents" ? analysisExecutors.principalComponents.responseIdentityError : item.analysisKind === "multivariateCorrelation" ? analysisExecutors.multivariateCorrelation.responseIdentityError : item.analysisKind === "ocCurve" ? analysisExecutors.ocCurve.responseIdentityError : item.analysisKind === "processScreening" ? analysisExecutors.processScreening.responseIdentityError : item.analysisKind === "pareto" ? analysisExecutors.pareto.responseIdentityError : item.analysisKind === "controlChart" ? analysisExecutors.controlChart.responseIdentityError : item.analysisKind === "msa" ? analysisExecutors.msa.responseIdentityError : item.analysisKind === "distribution"
              ? analysisExecutors.distribution.responseIdentityError
              : item.analysisKind === "fitYByX"
                ? analysisExecutors.fitYByX.responseIdentityError
                : item.analysisKind === "fitModel"
                  ? analysisExecutors.fitModel.responseIdentityError
                  : analysisExecutors.hypothesisTest.responseIdentityError,
              } as AnalysisExecutionState, createAnalysisExecutionFence(item, dataset, request));
          return;
        }

        active = null;
        emit({
          status: "success",
          analysisKind: running.analysisKind,
          analysisId: running.analysisId,
          datasetId: running.datasetId,
          configRevision: running.configRevision,
          request,
          result,
        } as AnalysisExecutionState, createAnalysisExecutionFence(item, dataset, request));
      } catch (error) {
        if (disposed || active?.token !== pending.token) return;
        active = null;
        emit({
          status: "error",
          analysisKind: pending.analysisKind,
          analysisId: pending.analysisId,
          datasetId: pending.datasetId,
          configRevision: pending.configRevision,
          request,
          error: item.analysisKind === "partialLeastSquares" ? analysisExecutors.partialLeastSquares.normalizeError(error) : item.analysisKind === "discriminant" ? analysisExecutors.discriminant.normalizeError(error) : item.analysisKind === "factorAnalysis" ? analysisExecutors.factorAnalysis.normalizeError(error) : item.analysisKind === "principalComponents" ? analysisExecutors.principalComponents.normalizeError(error) : item.analysisKind === "multivariateCorrelation" ? analysisExecutors.multivariateCorrelation.normalizeError(error) : item.analysisKind === "ocCurve" ? analysisExecutors.ocCurve.normalizeError(error) : item.analysisKind === "processScreening" ? analysisExecutors.processScreening.normalizeError(error) : item.analysisKind === "pareto" ? analysisExecutors.pareto.normalizeError(error) : item.analysisKind === "controlChart" ? analysisExecutors.controlChart.normalizeError(error) : item.analysisKind === "msa" ? analysisExecutors.msa.normalizeError(error) : item.analysisKind === "distribution"
            ? analysisExecutors.distribution.normalizeError(error)
            : item.analysisKind === "fitYByX"
              ? analysisExecutors.fitYByX.normalizeError(error)
              : item.analysisKind === "fitModel"
                ? analysisExecutors.fitModel.normalizeError(error)
                : analysisExecutors.hypothesisTest.normalizeError(error),
        } as AnalysisExecutionState, createAnalysisExecutionFence(item, dataset, request));
      }
    },
  };
}

export interface UseAnalysisExecutionRuntime extends Partial<AnalysisExecutionControllerDependencies> {
  signal?: AbortSignal;
}

export async function resolveAnalysisExecutionDependencies(
  item: AnalysisDocument,
  dependencies?: UseAnalysisExecutionRuntime,
): Promise<AnalysisExecutionDependencies> {
  if (item.analysisKind === "partialLeastSquares") return analysisExecutors.partialLeastSquares.resolveDependencies(dependencies);
  if (item.analysisKind === "discriminant") return analysisExecutors.discriminant.resolveDependencies(dependencies);
  if (item.analysisKind === "factorAnalysis") return analysisExecutors.factorAnalysis.resolveDependencies(dependencies);
  if (item.analysisKind === "principalComponents") return analysisExecutors.principalComponents.resolveDependencies(dependencies);
  if (item.analysisKind === "multivariateCorrelation") return analysisExecutors.multivariateCorrelation.resolveDependencies(dependencies);
  if (item.analysisKind === "ocCurve") return analysisExecutors.ocCurve.resolveDependencies(dependencies);
  if (item.analysisKind === "processScreening") return analysisExecutors.processScreening.resolveDependencies(dependencies);
  if (item.analysisKind === "pareto") return analysisExecutors.pareto.resolveDependencies(dependencies);
  if (item.analysisKind === "controlChart") return analysisExecutors.controlChart.resolveDependencies(dependencies);
  if (item.analysisKind === "msa") return analysisExecutors.msa.resolveDependencies(dependencies);
  if (item.analysisKind === "distribution") {
    return analysisExecutors.distribution.resolveDependencies({
      compute: dependencies?.compute,
      getDatasetGeneration: dependencies?.getDatasetGeneration,
    });
  }
  if (item.analysisKind === "fitYByX") {
    return analysisExecutors.fitYByX.resolveDependencies({
      computeFitYByX: dependencies?.computeFitYByX,
      getDatasetGeneration: dependencies?.getDatasetGeneration,
    });
  }
  if (item.analysisKind === "fitModel") {
    return analysisExecutors.fitModel.resolveDependencies({
      runFitModel: dependencies?.runFitModel,
      getDatasetGeneration: dependencies?.getDatasetGeneration,
    });
  }
  return analysisExecutors.hypothesisTest.resolveDependencies({
    runHypothesisTest: dependencies?.runHypothesisTest,
    getDatasetGeneration: dependencies?.getDatasetGeneration,
  });
}

export async function executeAnalysisWithFence(
  item: AnalysisDocument,
  dataset: DatasetMeta,
  dependencies?: UseAnalysisExecutionRuntime,
): Promise<AnalysisExecutionResult> {
  const resolved = await resolveAnalysisExecutionDependencies(item, dependencies);
  let snapshot: AnalysisExecutionSnapshot = {
    state: ANALYSIS_EXECUTION_IDLE_STATE,
    fence: null,
  };

  const controller = createAnalysisExecutionController({
    ...resolved,
    getCurrentAnalysis: dependencies?.getCurrentAnalysis,
    getCurrentDataset: dependencies?.getCurrentDataset,
    onStateChange: (state, fence) => {
      snapshot = { state, fence };
    },
  });
  const cancellationSignal = dependencies?.signal;
  const abortPromise = cancellationSignal == null
    ? null
    : new Promise<never>((_resolve, reject) => {
      const abort = () => {
        controller.cancel();
        const error = new Error("Analysis execution cancelled");
        error.name = "AbortError";
        reject(error);
      };
      if (cancellationSignal.aborted) {
        abort();
        return;
      }
      cancellationSignal.addEventListener("abort", abort, { once: true });
    });

  try {
    await (abortPromise == null
      ? controller.load(item, dataset)
      : Promise.race([controller.load(item, dataset), abortPromise]));
  } finally {
    controller.dispose();
  }

  const currentAnalysis = dependencies?.getCurrentAnalysis?.() ?? item;
  const currentDataset = dependencies?.getCurrentDataset?.() ?? dataset;
  return {
    ...snapshot,
    state: maskAnalysisExecutionState(snapshot, currentAnalysis, currentDataset),
  };
}

export function useAnalysisExecution(
  item: AnalysisDocument | null | undefined,
  dataset: DatasetMeta | null | undefined,
  dependencies?: UseAnalysisExecutionRuntime,
): AnalysisExecutionState {
  const [snapshot, setSnapshot] = useState<AnalysisExecutionSnapshot>({
    state: ANALYSIS_EXECUTION_IDLE_STATE,
    fence: null,
  });
  const compute = dependencies?.compute;
  const computeFitYByX = dependencies?.computeFitYByX;
  const runFitModel = dependencies?.runFitModel;
  const runHypothesisTest = dependencies?.runHypothesisTest;
  const runMsa = dependencies?.runMsa;
  const runControlChart = dependencies?.runControlChart;
  const runPareto = dependencies?.runPareto;
  const runProcessScreening = dependencies?.runProcessScreening;
  const runOcCurve = dependencies?.runOcCurve;
  const runPartialLeastSquares = dependencies?.runPartialLeastSquares;
  const runDiscriminant = dependencies?.runDiscriminant;
  const runFactorAnalysis = dependencies?.runFactorAnalysis;
  const runPrincipalComponents = dependencies?.runPrincipalComponents;
  const runMultivariateCorrelation = dependencies?.runMultivariateCorrelation;
  const getCurrentAnalysis = dependencies?.getCurrentAnalysis;
  const getCurrentDataset = dependencies?.getCurrentDataset;
  const getDatasetGeneration = dependencies?.getDatasetGeneration;
  const fingerprint = item == null ? null : analysisDefinitionFingerprint(item);
  const datasetSignal = dataset == null ? null : `${dataset.id}:${dataset.generation}:${dataset.updatedAt}`;

  useEffect(() => {
    if (item == null || dataset == null) {
      setSnapshot({ state: ANALYSIS_EXECUTION_IDLE_STATE, fence: null });
      return undefined;
    }

    let mounted = true;
    let controller: AnalysisExecutionController | null = null;

    void (async () => {
      try {
        const resolved = await resolveAnalysisExecutionDependencies(item, {
          compute,
          computeFitYByX,
          runFitModel,
          runHypothesisTest,
          runMsa,
          runControlChart,
          runPareto,
          runProcessScreening,
          runOcCurve,
          runPartialLeastSquares,
          runDiscriminant,
          runFactorAnalysis,
          runPrincipalComponents,
          runMultivariateCorrelation,
          getDatasetGeneration,
        });
        if (!mounted) return;

        controller = createAnalysisExecutionController({
          ...resolved,
          getCurrentAnalysis,
          getCurrentDataset,
          onStateChange: (nextState, fence) => {
            setSnapshot({ state: nextState, fence });
          },
        });
        await controller.load(item, dataset);
      } catch (error) {
        if (!mounted) return;
        setSnapshot({
          state: {
            status: "error",
            analysisKind: item.analysisKind,
            analysisId: item.id,
            datasetId: dataset.id,
            configRevision: item.configRevision,
            request: null,
            error: item.analysisKind === "partialLeastSquares"
              ? analysisExecutors.partialLeastSquares.normalizeError(error)
              : item.analysisKind === "discriminant"
              ? analysisExecutors.discriminant.normalizeError(error)
              : item.analysisKind === "factorAnalysis"
              ? analysisExecutors.factorAnalysis.normalizeError(error)
              : item.analysisKind === "principalComponents"
              ? analysisExecutors.principalComponents.normalizeError(error)
              : item.analysisKind === "multivariateCorrelation"
              ? analysisExecutors.multivariateCorrelation.normalizeError(error)
              : item.analysisKind === "ocCurve"
              ? analysisExecutors.ocCurve.normalizeError(error)
              : item.analysisKind === "processScreening"
              ? analysisExecutors.processScreening.normalizeError(error)
              : item.analysisKind === "pareto"
              ? analysisExecutors.pareto.normalizeError(error)
              : item.analysisKind === "controlChart"
              ? analysisExecutors.controlChart.normalizeError(error)
              : item.analysisKind === "distribution"
              ? analysisExecutors.distribution.normalizeError(error)
              : item.analysisKind === "fitYByX"
                ? analysisExecutors.fitYByX.normalizeError(error)
                : item.analysisKind === "msa"
                  ? analysisExecutors.msa.normalizeError(error)
                : item.analysisKind === "fitModel"
                  ? analysisExecutors.fitModel.normalizeError(error)
                  : analysisExecutors.hypothesisTest.normalizeError(error),
          },
          fence: createAnalysisExecutionFence(item, dataset, null),
        });
      }
    })();

    return () => {
      mounted = false;
      controller?.dispose();
    };
  }, [
    compute,
    computeFitYByX,
    runFitModel,
    runHypothesisTest,
    runMsa,
    runControlChart,
    runPareto,
    runProcessScreening,
    runOcCurve,
    runPartialLeastSquares,
    runDiscriminant,
    runFactorAnalysis,
    runPrincipalComponents,
    runMultivariateCorrelation,
    datasetSignal,
    fingerprint,
    getCurrentAnalysis,
    getCurrentDataset,
    getDatasetGeneration,
    item?.analysisKind,
    item?.configRevision,
    item?.id,
    item?.source.datasetId,
  ]);

  return maskAnalysisExecutionState(snapshot, item, dataset);
}