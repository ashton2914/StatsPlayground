import { useEffect, useRef, useState } from "react";

import i18n, { type Locale } from "../src/i18n";
import { AnalysisView } from "../src/components/analysis/AnalysisView";
import { createAnalysisSampleDocument } from "../src/components/analysis/analysisSample";
import { createDefaultFitYByXGraphConfig } from "../src/components/fitYByX/fitYByXConfig";
import type { FieldRef } from "../src/graphCore/types";
import type { AnalysisDocument, FitYByXAnalysisDocument } from "../src/types/analysis";
import type { DatasetMeta } from "../src/types/data";
import type {
  DistributionFitComparisonDataV1,
  DistributionFitDataV1,
  DistributionGroupResult,
  DistributionGroupValueV1,
  ProcessCapabilityDataV1,
  DistributionReportResponse,
} from "../src/types/distribution";
import type { FitYByXResponse } from "../src/types/fitYByX";
import { DISTRIBUTION_GRAPH_ELEMENT_IDS } from "../src/types/graphData";
import type { GraphAggregatePacket, GraphDataFrame } from "../src/types/graphData";

function createDataset(): DatasetMeta {
  return {
    id: "dataset-1",
    name: "Incoming Data",
    sourcePath: null,
    sourceType: "manual",
    rowCount: 32,
    colCount: 1,
    generation: 4,
    createdAt: "2026-09-03T00:00:00.000Z",
    updatedAt: "2026-09-03T00:00:00.000Z",
  };
}

const MULTI_RESPONSE_FIELDS: FieldRef[] = [
  { columnId: "col-301A-F01", name: "301A-F01", type: "continuous" },
  { columnId: "col-301A-F02", name: "301A-F02", type: "continuous" },
  { columnId: "col-301A-F03", name: "301A-F03", type: "continuous" },
];

const SITE_BY_FIELD: FieldRef = { columnId: "col-site", name: "Site", type: "nominal" };

function createAnalysisDocument(options: {
  responseAxis?: "x" | "y";
  responses?: FieldRef[];
  by?: FieldRef[];
} = {}) {
  const {
    responseAxis = "x",
    responses,
    by,
  } = options;
  const document = createAnalysisSampleDocument({
    datasetId: "dataset-1",
    analysisId: "analysis-1",
    analysisName: "Strength Distribution",
    createdAt: "2026-09-03T00:00:00.000Z",
  });
  if (responses) {
    document.definition.responses = structuredClone(responses);
  }
  if (by) {
    document.definition.by = structuredClone(by);
  }
  document.definition.graphs.overview.modeStates.twoD.elements = [];
  if (responseAxis === "y") {
    const response = document.definition.responses[0];
    document.definition.graphs.overview.modeStates.twoD.encoding = {
      ...document.definition.graphs.overview.modeStates.twoD.encoding,
      x: undefined,
      y: response,
    };
  }
  return document;
}

function createUnsupportedPresentationDocument(): AnalysisDocument {
  return {
    ...createAnalysisDocument(),
    presentation: {
      schemaVersion: 2 as 1,
      layout: "distribution-v2" as "distribution-v1",
    },
  };
}

function createFrame(role: string, aggregates: GraphAggregatePacket[], generation: number): GraphDataFrame {
  return {
    requestId: `analysis:${role}`,
    datasetId: "dataset-1",
    generation,
    sourceRows: 32,
    processedRows: 32,
    sampling: { mode: "full" as const },
    dictionaries: {},
    extents: {},
    rawChunks: [],
    aggregates,
    rawPointDisposition: { status: "included" as const, validRows: 32, budget: 8000 },
  };
}

function createResponse(quantile: number, generation: number): DistributionReportResponse {

  return {
    datasetId: "dataset-1",
    generation,
    groups: [{
      groupKey: [],
      yResults: [{
        yColumn: { columnId: "DIM1", modelingType: "continuous" },
        yName: "DIM1",
        quantiles: [
          { probability: 0, value: 87.4 },
          { probability: 0.25, value: 96.1 },
          { probability: 0.5, value: quantile },
          { probability: 0.75, value: 108.9 },
          { probability: 1, value: 121.3 },
        ],
        blocks: [{
          schemaVersion: "1",
          blockId: "summary-1",
          kind: "summary",
          titleKey: "distribution.report.summary",
          status: "available",
          reasonCode: null,
          summaryData: {
            n: 32,
            nMissing: 0,
            mean: 101.044792,
            stdDev: 5.125,
            stdError: 0.906,
            meanCiLower: 99.198,
            meanCiUpper: 102.891,
            minimum: 87.4,
            maximum: 121.3,
            median: quantile,
            primaryMode: 101.044792,
            modeIsUnique: true,
            range: 33.9,
            iqr: 12.8,
            mad: 4.4,
          },
          capabilityData: undefined,
          distributionFitData: undefined,
          distributionFitComparisonData: undefined,
          chartData: null,
        }],
      }],
    }],
    reportBlocks: [],
    graphFrames: {
      overview: createFrame("overview", [
        {
          kind: "histogram",
          yColumn: DISTRIBUTION_GRAPH_ELEMENT_IDS.overviewHistogram,
          binCount: 6,
          minValue: 85,
          maxValue: 121,
          missingCount: 0,
          binWidth: 6,
          totalCount: 32,
          bins: [4, 7, 9, 6, 4, 2].map((count, index) => ({
            binStart: 85 + index * 6,
            binEnd: 91 + index * 6,
            count,
          })),
        },
        {
          kind: "precomputedCurve",
          elementId: DISTRIBUTION_GRAPH_ELEMENT_IDS.overviewFittedCurves,
          seriesName: "DIM1 - Normal",
          interpolation: "linear",
          points: [
            { x: 85, y: 0.4 },
            { x: 91, y: 3.2 },
            { x: 97, y: 7.3 },
            { x: 103, y: 8.1 },
            { x: 109, y: 4.7 },
            { x: 115, y: 1.2 },
            { x: 121, y: 0.2 },
          ],
        },
      ], generation),
      boxPlot: createFrame("boxPlot", [{
        kind: "boxPlot",
        yColumn: DISTRIBUTION_GRAPH_ELEMENT_IDS.boxPlot,
        entries: [{
          count: 32,
          min: 87.4,
          q1: 96.1,
          median: quantile,
          q3: 108.9,
          max: 121.3,
          whiskerLow: 87.4,
          whiskerHigh: 121.3,
          outliers: [],
        }],
      }], generation),
      ecdf: createFrame("ecdf", [{
        kind: "precomputedCurve",
        elementId: DISTRIBUTION_GRAPH_ELEMENT_IDS.ecdf,
        interpolation: "stepEnd",
        points: [
          { x: 87.4, y: 0 },
          { x: 96.1, y: 0.25 },
          { x: quantile, y: 0.5 },
          { x: 108.9, y: 0.75 },
          { x: 121.3, y: 1 },
        ],
      }], generation),
      normalQuantile: createFrame("normalQuantile", [], generation),
    },
  };
}

function createMultiResponseResult(
  field: FieldRef,
  baseMedian: number,
  groupOffset: number,
  options: {
    resultColumnId?: string;
  } = {},
) {
  const median = baseMedian + groupOffset;
  const responseId = field.columnId ?? field.name;
  return {
    yColumn: {
      columnId: options.resultColumnId ?? field.columnId ?? field.name,
      modelingType: "continuous" as const,
    },
    yName: field.name,
    quantiles: [
      { probability: 0, value: median - 14 },
      { probability: 0.25, value: median - 5 },
      { probability: 0.5, value: median },
      { probability: 0.75, value: median + 6 },
      { probability: 1, value: median + 15 },
    ],
    blocks: [
      {
        schemaVersion: "1" as const,
        blockId: `summary:${responseId}:${groupOffset}`,
        kind: "summary" as const,
        titleKey: "distribution.report.summary",
        status: "available" as const,
        reasonCode: null,
        summaryData: {
          n: 32,
          nMissing: 0,
          mean: median + 0.125,
          stdDev: 5.25,
          stdError: 0.928,
          meanCiLower: median - 1.75,
          meanCiUpper: median + 2,
          minimum: median - 14,
          maximum: median + 15,
          median,
          primaryMode: median,
          modeIsUnique: true,
          range: 29,
          iqr: 11,
          mad: 4.2,
        },
        capabilityData: undefined,
        distributionFitData: undefined,
        distributionFitComparisonData: undefined,
        chartData: null,
      },
      {
        schemaVersion: "1" as const,
        blockId: `fit:${responseId}:${groupOffset}`,
        kind: "continuousFit" as const,
        titleKey: "distribution.report.continuousFit",
        status: "available" as const,
        reasonCode: null,
        capabilityData: undefined,
        distributionFitData: createContinuousFitData(median, responseId),
        distributionFitComparisonData: undefined,
        chartData: null,
      },
      {
        schemaVersion: "1" as const,
        blockId: `fit-cauchy:${responseId}:${groupOffset}`,
        kind: "continuousFit" as const,
        titleKey: "distribution.report.continuousFit",
        status: "available" as const,
        reasonCode: null,
        capabilityData: undefined,
        distributionFitData: createCauchyFitData(median, responseId),
        distributionFitComparisonData: undefined,
        chartData: null,
      },
      {
        schemaVersion: "1" as const,
        blockId: `fitComparison:${responseId}:${groupOffset}`,
        kind: "fitComparison" as const,
        titleKey: "distribution.report.fitComparison",
        status: "available" as const,
        reasonCode: null,
        summaryData: undefined,
        capabilityData: undefined,
        distributionFitData: undefined,
        distributionFitComparisonData: createFitComparisonData(responseId),
        chartData: null,
      },
      {
        schemaVersion: "1" as const,
        blockId: `capability:${responseId}:${groupOffset}`,
        kind: "processCapability" as const,
        titleKey: "distribution.report.processCapability",
        status: "available" as const,
        reasonCode: null,
        summaryData: undefined,
        capabilityData: createProcessCapabilityData(median),
        distributionFitData: undefined,
        distributionFitComparisonData: undefined,
        chartData: null,
      },
    ],
  };
}

function createCapabilityValue(value: number | null, reasonCode: string | null = null) {
  return {
    state: value === null ? "unavailable" as const : "available" as const,
    value,
    reasonCode,
  };
}

function createCapabilityCount(value: number | null, reasonCode: string | null = null) {
  return {
    state: value === null ? "unavailable" as const : "available" as const,
    value,
    reasonCode,
  };
}

function createFitParameter(parameterId: string, estimate: number, standardError: number) {
  const interval = standardError * 1.959963984540054;
  return {
    parameterId,
    estimate: createCapabilityValue(estimate),
    standardError: createCapabilityValue(standardError),
    lowerConfidence: createCapabilityValue(estimate - interval),
    upperConfidence: createCapabilityValue(estimate + interval),
  };
}

function createContinuousFitData(median: number, responseId: string): DistributionFitDataV1 {
  return {
    schemaVersion: "1",
    fitId: `fit-normal:${responseId}`,
    distributionId: "normal",
    parameterizationId: "normal.locationScale.v1",
    status: "available",
    reasonCode: null,
    parameters: [
      createFitParameter("location", median, 0.85),
      createFitParameter("scale", 5.25, 0.22),
    ],
    estimatedParameterCount: 2,
    effectiveN: 32,
    logLikelihood: createCapabilityValue(-12.4),
    aic: createCapabilityValue(28.8),
    aicc: createCapabilityValue(29.2),
    bic: createCapabilityValue(31.1),
    goodnessOfFit: [],
    fittedCurve: {
      schemaVersion: "1",
      points: [
        { x: median - 15, y: 0.5 },
        { x: median, y: 6.5 },
        { x: median + 15, y: 0.6 },
      ],
      provenance: {
        methodId: "fit.normal.mle.v1",
        methodVersion: "1",
        parameterizationId: "normal.locationScale.v1",
        optimizerId: "closedForm",
        optimizerVersion: "1",
        initializationStrategyId: "closedForm",
        convergenceTolerance: 0,
        iterationLimit: 0,
        dependencyVersions: { statrs: "0.18.0" },
        computationId: `computation:${responseId}`,
        candidateRegistryIds: ["normal"],
        compatibilityStatus: "compatibilityPending",
      },
    },
    diagnostics: [],
    convergence: {
      status: "converged",
      reasonCode: null,
      optimizerId: "closedForm",
      optimizerVersion: "1",
      iterations: 0,
      tolerance: 0,
    },
    provenance: {
      methodId: "fit.normal.mle.v1",
      methodVersion: "1",
      parameterizationId: "normal.locationScale.v1",
      optimizerId: "closedForm",
      optimizerVersion: "1",
      initializationStrategyId: "closedForm",
      convergenceTolerance: 0,
      iterationLimit: 0,
      dependencyVersions: { statrs: "0.18.0" },
      computationId: `computation:${responseId}`,
      candidateRegistryIds: ["normal", "gamma"],
      compatibilityStatus: "compatibilityPending",
    },
    warnings: [],
  };
}

function createCauchyFitData(median: number, responseId: string): DistributionFitDataV1 {
  const normal = createContinuousFitData(median, responseId);
  return {
    ...normal,
    fitId: `fit-cauchy:${responseId}`,
    distributionId: "cauchy",
    parameterizationId: "cauchy.locationScale.v1",
    parameters: [
      createFitParameter("location", median, 0.95),
      createFitParameter("scale", 4.75, 0.3),
    ],
    provenance: {
      ...normal.provenance,
      methodId: "fit.cauchy.mle.v1",
      parameterizationId: "cauchy.locationScale.v1",
      candidateRegistryIds: ["normal", "cauchy"],
    },
  };
}

function createFitComparisonData(responseId: string): DistributionFitComparisonDataV1 {
  return {
    schemaVersion: "1",
    comparisonId: `fit-comparison:${responseId}`,
    candidateRegistryIds: ["normal", "gamma"],
    rows: [
      {
        distributionId: "normal",
        status: "available",
        reasonCode: null,
        aic: createCapabilityValue(28.8),
        aicc: createCapabilityValue(29.2),
        bic: createCapabilityValue(31.1),
      },
      {
        distributionId: "gamma",
        status: "available",
        reasonCode: null,
        aic: createCapabilityValue(30.4),
        aicc: createCapabilityValue(31.1),
        bic: createCapabilityValue(33.7),
      },
    ],
  };
}

function createProcessCapabilityData(median: number): ProcessCapabilityDataV1 {
  const observedBelow = 0.015;
  const observedAbove = 0.01;
  const expectedWithinBelow = 0.012;
  const expectedWithinAbove = 0.009;
  const expectedOverallBelow = 0.017;
  const expectedOverallAbove = 0.013;
  return {
    specification: {
      lsl: median - 12,
      target: median,
      usl: median + 12,
      source: "analysisOverride",
    },
    processSummary: {
      n: 32,
      mean: median + 0.125,
      movingRangeAverage: 4.1,
      d2: 1.128,
      withinSigma: 3.64,
      overallSigma: 5.25,
      stabilityIndex: {
        value: createCapabilityValue(1.443),
        methodId: "sigmaRatio.overallWithin.v1",
      },
    },
    indices: {
      cp: createCapabilityValue(1.101),
      cpk: createCapabilityValue(1.088),
      cpl: createCapabilityValue(1.12),
      cpu: createCapabilityValue(1.056),
      cpmWithin: createCapabilityValue(1.044),
      pp: createCapabilityValue(0.762),
      ppk: createCapabilityValue(0.751),
      ppl: createCapabilityValue(0.774),
      ppu: createCapabilityValue(0.728),
      cpmOverall: createCapabilityValue(0.72),
    },
    intervals: {
      confidenceLevel: 0.95,
      cp: createCapabilityInterval(1.101),
      cpk: createCapabilityInterval(1.088),
      cpl: createCapabilityInterval(1.12),
      cpu: createCapabilityInterval(1.056),
      cpmWithin: createCapabilityInterval(1.044),
      pp: createCapabilityInterval(0.762),
      ppk: createCapabilityInterval(0.751),
      ppl: createCapabilityInterval(0.774),
      ppu: createCapabilityInterval(0.728),
      cpmOverall: createCapabilityInterval(0.72),
      provenance: {
        distributionCrate: "statrs",
        distributionCrateVersion: "0.18.0",
        parameterization: "normal.locationScale.v1",
        inverseCdfAlgorithmId: "normal.inverseCdf.v1",
        methodVersion: "1",
        withinEffectiveDegreesOfFreedom: 31,
      },
    },
    nonconformance: {
      observed: {
        below: createObservedTail(1, observedBelow),
        above: createObservedTail(1, observedAbove),
        total: createObservedTail(2, observedBelow + observedAbove),
      },
      expectedWithin: {
        below: createExpectedTail(expectedWithinBelow),
        above: createExpectedTail(expectedWithinAbove),
        total: createExpectedTail(expectedWithinBelow + expectedWithinAbove),
      },
      expectedOverall: {
        below: createExpectedTail(expectedOverallBelow),
        above: createExpectedTail(expectedOverallAbove),
        total: createExpectedTail(expectedOverallBelow + expectedOverallAbove),
      },
    },
    warnings: [],
  };
}

function createCapabilityInterval(value: number) {
  return {
    lower: createCapabilityValue(Math.max(0, value - 0.1)),
    upper: createCapabilityValue(value + 0.1),
    intervalMethod: "approximateNormal",
    limitingSide: null,
    warnings: [],
  };
}

function createObservedTail(count: number, proportion: number) {
  return {
    count: createCapabilityCount(count),
    proportion: createCapabilityValue(proportion),
    ppm: createCapabilityValue(proportion * 1_000_000),
    proportionInterval: {
      lower: createCapabilityValue(Math.max(0, proportion - 0.005)),
      upper: createCapabilityValue(proportion + 0.005),
      intervalMethod: "wilson",
    },
  };
}

function createExpectedTail(proportion: number) {
  return {
    proportion: createCapabilityValue(proportion),
    ppm: createCapabilityValue(proportion * 1_000_000),
  };
}

function createGraphSeriesName(responseName: string, groupName: string): string {
  return groupName === "Overall" ? responseName : `${responseName} | ${groupName}`;
}

function createGroupResult(
  groupKey: DistributionGroupValueV1[],
  groupNames: string[],
  groupOffset: number,
  responseOrder: FieldRef[] = MULTI_RESPONSE_FIELDS,
  responseColumnIds: Partial<Record<string, string>> = {},
): DistributionGroupResult {
  return {
    groupKey,
    groupNames,
    yResults: responseOrder.map((field, index) => createMultiResponseResult(
      field,
      100 + MULTI_RESPONSE_FIELDS.findIndex((candidate) => candidate.name === field.name) * 10,
      groupOffset,
      { resultColumnId: responseColumnIds[field.name] },
    )),
  };
}

function createMultiResponseGraphFrames(groups: DistributionGroupResult[], generation: number) {
  const overviewAggregates: GraphAggregatePacket[] = [];
  const boxPlotEntries: NonNullable<Extract<GraphAggregatePacket, { kind: "boxPlot" }> ["entries"]> = [];

  groups.forEach((group, groupIndex) => {
    const groupName = group.groupKey.length === 0
      ? "Overall"
      : group.groupNames.map((name, index) => {
          const value = group.groupKey[index];
          if (!value || value.kind === "missing") return `${name}=Missing`;
          if (value.kind === "text") return `${name}=${value.value}`;
          if (value.kind === "number") return `${name}=${value.value}`;
          if (value.kind === "boolean") return `${name}=${String(value.value)}`;
          return `${name}=${value.utcMillis}`;
        }).join(", ");

    group.yResults.forEach((result, responseIndex) => {
      const responseName = result.yName;
      const sourceColumn = result.yColumn.columnId;
      const median = result.quantiles[2]?.value ?? 0;
      const seriesName = createGraphSeriesName(responseName, groupName);

      overviewAggregates.push({
        kind: "histogram",
        yColumn: DISTRIBUTION_GRAPH_ELEMENT_IDS.overviewHistogram,
        sourceColumn: "responseColumn",
        binCount: 3,
        minValue: median - 15,
        maxValue: median + 15,
        missingCount: 0,
        binWidth: 10,
        totalCount: 32,
        bins: [0, 1, 2].map((binIndex) => ({
          group: seriesName,
          category: groupName,
          sourceColumn,
          binStart: median - 15 + binIndex * 10,
          binEnd: median - 5 + binIndex * 10,
          count: 6 + responseIndex + groupIndex + binIndex,
        })),
      });
      overviewAggregates.push({
        kind: "precomputedCurve",
        elementId: DISTRIBUTION_GRAPH_ELEMENT_IDS.overviewFittedCurves,
        seriesId: `${sourceColumn}:fit:normal`,
        sourceColumn,
        category: groupName,
        group: seriesName,
        seriesName: `${seriesName} - Normal`,
        interpolation: "linear",
        points: [
          { x: median - 15, y: 0.5 + responseIndex },
          { x: median, y: 6.5 + groupIndex },
          { x: median + 15, y: 0.75 + responseIndex },
        ],
      });
      overviewAggregates.push({
        kind: "precomputedCurve",
        elementId: DISTRIBUTION_GRAPH_ELEMENT_IDS.overviewFittedCurves,
        seriesId: `${sourceColumn}:fit:cauchy`,
        sourceColumn,
        category: groupName,
        group: seriesName,
        seriesName: `${seriesName} - Cauchy`,
        interpolation: "linear",
        points: [
          { x: median - 15, y: 1.1 + responseIndex },
          { x: median, y: 5.5 + groupIndex },
          { x: median + 15, y: 1.25 + responseIndex },
        ],
      });
      boxPlotEntries.push({
        group: seriesName,
        category: groupName,
        sourceColumn,
        count: 32,
        min: median - 14,
        q1: median - 5,
        median,
        q3: median + 6,
        max: median + 15,
        whiskerLow: median - 14,
        whiskerHigh: median + 15,
        outliers: [],
      });
    });
  });

  return {
    overview: createFrame("overview", overviewAggregates, generation),
    boxPlot: createFrame("boxPlot", [{
      kind: "boxPlot",
      yColumn: DISTRIBUTION_GRAPH_ELEMENT_IDS.boxPlot,
      sourceColumn: "responseColumn",
      entries: boxPlotEntries,
    }], generation),
    ecdf: createFrame("ecdf", [], generation),
    normalQuantile: createFrame("normalQuantile", [], generation),
  };
}

function createMultiResponseDistributionResponse(
  by: boolean,
  options: {
    responseOrder?: FieldRef[];
    responseColumnIds?: Partial<Record<string, string>>;
  } = {},
): DistributionReportResponse {
  const responseOrder = options.responseOrder ?? MULTI_RESPONSE_FIELDS;
  const responseColumnIds = options.responseColumnIds ?? {};
  const groups = by
    ? [
        createGroupResult([], [], 0, responseOrder, responseColumnIds),
        createGroupResult([{ kind: "text", value: "A" }], ["Site"], 4, responseOrder, responseColumnIds),
        createGroupResult([{ kind: "text", value: "B" }], ["Site"], 8, responseOrder, responseColumnIds),
        createGroupResult([{ kind: "missing" }], ["Site"], 12, responseOrder, responseColumnIds),
      ]
    : [createGroupResult([], [], 0, responseOrder, responseColumnIds)];

  return {
    datasetId: "dataset-1",
    generation: 4,
    groups,
    reportBlocks: [],
    graphFrames: createMultiResponseGraphFrames(groups, 4),
  };
}

function collectGraphSources(frame: GraphDataFrame | null | undefined): string[] {
  if (!frame) return [];
  const sources = new Set<string>();
  for (const packet of frame.aggregates) {
    if (packet.sourceColumn && packet.sourceColumn !== "responseColumn" && packet.sourceColumn !== "__sp_variable__") {
      sources.add(packet.sourceColumn);
    }
    if (packet.kind === "histogram") {
      for (const bin of packet.bins) {
        if (bin.sourceColumn) sources.add(bin.sourceColumn);
      }
    }
    if (packet.kind === "boxPlot") {
      for (const entry of packet.entries) {
        if (entry.sourceColumn) sources.add(entry.sourceColumn);
      }
    }
  }
  return [...sources];
}

function collectGraphSignatures(frame: GraphDataFrame | null | undefined): string[] {
  if (!frame) return [];
  const signatures: string[] = [];
  for (const packet of frame.aggregates) {
    if (packet.kind === "histogram") {
      const source = new Set(packet.bins.map((bin) => bin.sourceColumn ?? ""));
      const category = new Set(packet.bins.map((bin) => bin.category ?? ""));
      const group = new Set(packet.bins.map((bin) => bin.group ?? ""));
      signatures.push(`histogram:${[...source].join("+")}|${[...category].join("+")}|${[...group].join("+")}`);
      continue;
    }
    if (packet.kind === "boxPlot") {
      const source = new Set(packet.entries.map((entry) => entry.sourceColumn ?? ""));
      const category = new Set(packet.entries.map((entry) => entry.category ?? ""));
      const group = new Set(packet.entries.map((entry) => entry.group ?? ""));
      signatures.push(`boxPlot:${[...source].join("+")}|${[...category].join("+")}|${[...group].join("+")}`);
      continue;
    }
    if (packet.kind === "precomputedCurve") {
      signatures.push(`precomputedCurve:${packet.sourceColumn ?? ""}|${packet.category ?? ""}|${packet.group ?? ""}|${packet.seriesName ?? ""}`);
    }
  }
  return signatures;
}

interface AnalysisViewHarnessProps {
  capabilityOnly?: boolean;
  mode?: "default" | "unsupportedPresentation" | "yBound" | "multiResponse" | "multiResponseBy" | "multiResponseMissingResult" | "loading" | "error";
  summaryConfidenceLevel?: number;
  locale?: Locale;
}

export function AnalysisViewHarness({ mode = "default", summaryConfidenceLevel, locale = "en", capabilityOnly = false }: AnalysisViewHarnessProps) {
  useEffect(() => {
    const previousLanguage = i18n.language;
    void i18n.changeLanguage(locale);
    return () => { void i18n.changeLanguage(previousLanguage); };
  }, [locale]);
  const [dataset] = useState(createDataset());
  const [item, setItem] = useState(() => {
    const createItem = () => {
    if (mode === "unsupportedPresentation") return createUnsupportedPresentationDocument();
    if (mode === "multiResponse") {
      return createAnalysisDocument({ responses: MULTI_RESPONSE_FIELDS });
    }
    if (mode === "multiResponseMissingResult") {
      return createAnalysisDocument({ responses: MULTI_RESPONSE_FIELDS.slice(0, 2) });
    }
    if (mode === "multiResponseBy") {
      return createAnalysisDocument({ responses: MULTI_RESPONSE_FIELDS, by: [SITE_BY_FIELD] });
    }
    return createAnalysisDocument({ responseAxis: mode === "yBound" ? "y" : "x" });
    };
    const item = createItem();
    if (capabilityOnly && item.analysisKind === "distribution") item.presentation.launcher = "processCapability";
    return item;
  });
  const [current, setCurrent] = useState(() => {
    const createCurrent = () => {
    if (mode === "multiResponse") {
      return createMultiResponseDistributionResponse(false, {
        responseOrder: [MULTI_RESPONSE_FIELDS[2]!, MULTI_RESPONSE_FIELDS[0]!, MULTI_RESPONSE_FIELDS[1]!],
        responseColumnIds: { "301A-F02": "legacy-301A-F02" },
      });
    }
    if (mode === "multiResponseMissingResult") {
      return createMultiResponseDistributionResponse(false, {
        responseOrder: [MULTI_RESPONSE_FIELDS[0]!],
      });
    }
    if (mode === "multiResponseBy") {
      return createMultiResponseDistributionResponse(true, {
        responseOrder: [MULTI_RESPONSE_FIELDS[2]!, MULTI_RESPONSE_FIELDS[0]!, MULTI_RESPONSE_FIELDS[1]!],
        responseColumnIds: { "301A-F02": "legacy-301A-F02" },
      });
    }
    return createResponse(101.044792, 4);
    };
    const response = createCurrent();
    if (capabilityOnly) for (const group of response.groups) for (const result of group.yResults) for (const block of result.blocks) {
      if (!block.capabilityData) continue;
      const { specification, processSummary } = block.capabilityData;
      const mean = processSummary.mean;
      block.capabilityData.chartData = {
        bins: [{ lower: mean - 12, upper: mean, count: 16, probability: 0.5, density: 1 / 24, belowCount: 0, aboveCount: 0 },
          { lower: mean, upper: mean + 12, count: 16, probability: 0.5, density: 1 / 24, belowCount: 0, aboveCount: 0 }],
        specificationLines: specification,
        overallDensity: { state: "available", reasonCode: null, coordinates: [{ x: mean - 12, y: 0.01 }, { x: mean, y: 0.08 }, { x: mean + 12, y: 0.01 }] },
        withinDensity: null,
        provenance: { capabilityMethod: "capability.normal.individuals", normalDensityMethod: "normal.pdf.closedForm.v1",
          computationId: block.blockId, specFingerprint: "fixture" },
      };
    }
    return response;
  });
  const [computeCalls, setComputeCalls] = useState(0);
  const [generationCalls, setGenerationCalls] = useState(0);
  const [editInputsCalls, setEditInputsCalls] = useState(0);
  const [showAnalysis, setShowAnalysis] = useState(true);
  const [deferNextResponse, setDeferNextResponse] = useState(false);
  const currentResponseRef = useRef(current);
  const currentDatasetRef = useRef(dataset);
  const deferNextResponseRef = useRef(deferNextResponse);
  const pendingResolverRef = useRef<((value: DistributionReportResponse) => void) | null>(null);
  const runtimeRef = useRef<NonNullable<Parameters<typeof AnalysisView>[0]["runtime"]>>(null);
  const originalDefinition = JSON.stringify(item.definition);

  useEffect(() => {
    currentResponseRef.current = current;
  }, [current]);

  useEffect(() => {
    currentDatasetRef.current = dataset;
  }, [dataset]);

  useEffect(() => {
    deferNextResponseRef.current = deferNextResponse;
  }, [deferNextResponse]);

  if (runtimeRef.current == null) {
    runtimeRef.current = {
      getDatasetGeneration: async () => {
        setGenerationCalls((count) => count + 1);
        return currentDatasetRef.current.generation;
      },
      compute: async () => {
        setComputeCalls((count) => count + 1);
        if (mode === "loading") return await new Promise<DistributionReportResponse>(() => undefined);
        if (mode === "error") throw new Error("distribution failed");
        if (deferNextResponseRef.current) {
          deferNextResponseRef.current = false;
          setDeferNextResponse(false);
          return await new Promise<DistributionReportResponse>((resolve) => {
            pendingResolverRef.current = resolve;
          });
        }
        const response = structuredClone(currentResponseRef.current);
        if (summaryConfidenceLevel !== undefined) {
          for (const group of response.groups) {
            for (const result of group.yResults) {
              for (const block of result.blocks) {
                if (block.summaryData) block.summaryData = { ...block.summaryData, confidenceLevel: summaryConfidenceLevel };
              }
            }
          }
        }
        return response;
      },
      renderGraph: ({
        role,
        externalDataState,
        optionFactory,
        item: graphItem,
        onXAxisDblClick,
        onYAxisDblClick,
        onAxisRangeChange,
      }) => (
        <div>
          {`Distribution graph:${role}:${externalDataState?.status ?? "pipeline"}:${optionFactory ? "custom-option" : "native"}`}
          <output data-testid={`graph-sources:${graphItem.id}`}>
            {collectGraphSources(externalDataState?.frame).join(",")}
          </output>
          <output data-testid={`graph-signatures:${graphItem.id}`}>
            {collectGraphSignatures(externalDataState?.frame).join(",")}
          </output>
          {onXAxisDblClick && <button type="button" onClick={onXAxisDblClick}>{`Open ${role} X axis`}</button>}
          {onYAxisDblClick && <button type="button" onClick={onYAxisDblClick}>{`Open ${role} Y axis`}</button>}
          {role === "overview" && (
            <button type="button" onClick={() => onAxisRangeChange?.("y", 4, 20)}>
              Zoom overview response axis
            </button>
          )}
          {role === "overview" && (
            <>
              <output data-testid="composite-element-kinds">
                {graphItem.modeStates.twoD.elements.map((element) => element.kind).join(",")}
              </output>
              <output data-testid="composite-packet-kinds">
                {externalDataState?.frame?.aggregates.map((packet) => packet.kind).join(",") ?? "none"}
              </output>
            </>
          )}
        </div>
      ),
    };
  }

  return (
    <>
      <button
        type="button"
        onClick={() => {
          setCurrent(createResponse(88.5, 4));
          setDeferNextResponse(true);
          setItem((prev) => ({
            ...prev,
            configRevision: prev.configRevision + 1,
            updatedAt: "2026-09-03T00:05:00.000Z",
          }));
        }}
      >
        Bump config revision
      </button>
      <button
        type="button"
        onClick={() => {
          pendingResolverRef.current?.(currentResponseRef.current);
          pendingResolverRef.current = null;
        }}
      >
        Resolve pending response
      </button>
      <button type="button" onClick={() => setShowAnalysis(false)}>Navigate away</button>
      <button type="button" onClick={() => setShowAnalysis(true)}>Navigate back</button>
      <div>{JSON.stringify(item.definition) === originalDefinition ? "definition:unchanged" : "definition:mutated"}</div>
      <div>{`compute-calls:${computeCalls}`}</div>
      <div>{`generation-calls:${generationCalls}`}</div>
      <output data-testid="overview-x-min">{item.definition.graphs.overview.modeStates.twoD.xAxis?.min ?? "auto"}</output>
      <output data-testid="overview-y-min">{item.definition.graphs.overview.modeStates.twoD.yAxis?.min ?? "auto"}</output>
      <output data-testid="config-revision">{item.configRevision}</output>
      <output data-testid="edit-inputs-calls">{editInputsCalls}</output>
      {showAnalysis && (
        <AnalysisView
          item={item}
          dataset={dataset}
          runtime={runtimeRef.current}
          canEditInputs
          onEditInputs={() => setEditInputsCalls((count) => count + 1)}
          onGraphConfigChange={(role, graph) => setItem((previous) => ({
            ...previous,
            definition: {
              ...previous.definition,
              graphs: { ...previous.definition.graphs, [role]: graph },
            },
          }))}
        />
      )}
    </>
  );
}

function createFitYByXAnalysisDocument(): FitYByXAnalysisDocument {
  const response = { name: "Strength", type: "continuous" as const };
  const factor = { name: "Site", type: "nominal" as const };
  return {
    schemaVersion: 1,
    documentType: "analysis",
    id: "fit-analysis-1",
    name: "Strength by Site",
    analysisKind: "fitYByX",
    configRevision: 1,
    source: { datasetId: "dataset-1" },
    definition: {
      kind: "fitYByX",
      response,
      factor,
      personality: "oneway",
      confidenceLevel: 0.95,
    },
    presentation: {
      schemaVersion: 1,
      layout: "fit-y-by-x-v1",
      graph: createDefaultFitYByXGraphConfig({ response, factor }),
    },
    createdAt: "2026-09-07T00:00:00.000Z",
    updatedAt: "2026-09-07T00:00:00.000Z",
  };
}

function createFitYByXResponse(): FitYByXResponse {
  return {
    datasetId: "dataset-1",
    generation: 4,
    result: {
      kind: "oneway",
      usedRows: 30,
      excludedRows: 2,
      confidenceLevel: 0.95,
      groupSummaries: [{
        group: "A",
        count: 15,
        mean: 10.5,
        standardDeviation: 1.2,
        standardError: 0.31,
        lowerConfidenceLimit: 9.84,
        upperConfidenceLimit: 11.16,
      }],
      anova: [{
        source: "BetweenGroups",
        degreesOfFreedom: 1,
        sumOfSquares: 12,
        meanSquare: 12,
        fRatio: 8,
        pValue: 0.008,
      }],
      effectSizes: { etaSquared: 0.22, omegaSquared: 0.18 },
    },
  };
}

export function FitYByXAnalysisViewHarness({
  mode = "success",
}: {
  mode?: "success" | "loading" | "error" | "notComputable" | "sourceMissing";
}) {
  const [dataset] = useState(createDataset);
  const [item, setItem] = useState(createFitYByXAnalysisDocument);
  const [editInputsCalls, setEditInputsCalls] = useState(0);
  const [computeCalls, setComputeCalls] = useState(0);
  const runtimeRef = useRef<NonNullable<Parameters<typeof AnalysisView>[0]["runtime"]>>(null);

  if (runtimeRef.current == null) {
    runtimeRef.current = {
      getDatasetGeneration: async () => 4,
      computeFitYByX: async () => {
        setComputeCalls((count) => count + 1);
        if (mode === "loading") return await new Promise<FitYByXResponse>(() => undefined);
        if (mode === "error") throw new Error("fit failed");
        if (mode === "notComputable") {
          return {
            datasetId: "dataset-1",
            generation: 4,
            result: {
              kind: "notComputable",
              personality: "oneway",
              reason: "insufficientGroups",
              usedRows: 4,
              excludedRows: 2,
              confidenceLevel: 0.95,
            },
          };
        }
        return createFitYByXResponse();
      },
      renderGraph: ({
        item: graphItem,
        onXAxisDblClick,
        onYAxisDblClick,
        onAxisRangeChange,
        onAxisContextMenu,
      }) => (
        <div>
          {`Fit Y by X graph:${graphItem.name}`}
          <button type="button" onClick={onXAxisDblClick}>Open main X axis</button>
          <button type="button" onClick={onYAxisDblClick}>Open main Y axis</button>
          <button type="button" onClick={() => onAxisRangeChange?.("x", 4, 20)}>Zoom main X axis</button>
          <button type="button" onClick={(event) => {
            event.stopPropagation();
            onAxisContextMenu?.("x", 10, 10);
          }}>Open main X axis menu</button>
        </div>
      ),
    };
  }

  return (
    <>
      <output data-testid="fit-edit-inputs-calls">{editInputsCalls}</output>
      <output data-testid="fit-compute-calls">{computeCalls}</output>
      <output data-testid="fit-main-x-min">{item.presentation.graph.modeStates.twoD.xAxis?.min ?? "auto"}</output>
      <div data-testid="fit-analysis-host" style={{ height: 480, minHeight: 0, overflow: "hidden" }}>
        <AnalysisView
          item={item}
          dataset={mode === "sourceMissing" ? undefined : dataset}
          runtime={runtimeRef.current}
          canEditInputs
          onEditInputs={() => setEditInputsCalls((count) => count + 1)}
          onGraphConfigChange={(_role, graph) => setItem((previous) => ({
            ...previous,
            presentation: { ...previous.presentation, graph },
          }))}
        />
      </div>
    </>
  );
}
