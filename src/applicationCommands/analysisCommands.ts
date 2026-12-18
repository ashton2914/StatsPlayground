import {projectDocumentNames} from "@/stores/documentStore";
import { createMsaDocument } from "@/components/analysis/adapters/msaAnalysisAdapter";
import { createMsaDefinition, hasDistinctMsaRoles, MSA_STUDIES, MSA_MODELS, msaToleranceError } from "@/types/msa";
import { isValidMsaEmpShiftSettings } from "@/types/msaEmpShift";
import { runMsaEmpShiftCommand } from "./msaEmpCommands";
import { createControlChartDocument } from "@/components/analysis/adapters/controlChartAnalysisAdapter";
import { createControlChartDefinition, CONTROL_CHART_TYPES, isValidControlChartMemory, isValidImrSettings, SPC_RULES } from "@/types/controlChart";
import { createParetoDocument } from "@/components/analysis/adapters/paretoAnalysisAdapter";
import { createParetoDefinition, type ParetoDefinition, type ParetoPresentation } from "@/types/pareto";
import { createProcessScreeningDocument } from "@/components/analysis/adapters/processScreeningAnalysisAdapter";
import { createProcessScreeningDefinition, isProcessScreeningDefinition, type ProcessScreeningDefinition, type ProcessScreeningPresentation } from "@/types/processScreening";
import { createOcCurveDocument } from "@/components/analysis/adapters/ocCurveAnalysisAdapter";
import { createPartialLeastSquaresDocument } from "@/components/analysis/adapters/partialLeastSquaresAnalysisAdapter";
import { createPartialLeastSquaresDefinition, isPartialLeastSquaresDefinition, type PartialLeastSquaresDefinition, type PartialLeastSquaresPresentation } from "@/types/partialLeastSquares";
import { createDiscriminantDocument } from "@/components/analysis/adapters/discriminantAnalysisAdapter";
import { createDiscriminantDefinition, isDiscriminantDefinition, type DiscriminantDefinition, type DiscriminantPresentation } from "@/types/discriminant";
import { createFactorAnalysisDocument } from "@/components/analysis/adapters/factorAnalysisAdapter";
import { createFactorAnalysisDefinition, isFactorAnalysisDefinition, type FactorAnalysisDefinition, type FactorAnalysisPresentation } from "@/types/factorAnalysis";
import { createPrincipalComponentsDocument } from "@/components/analysis/adapters/principalComponentsAnalysisAdapter";
import { createPrincipalComponentsDefinition, isPrincipalComponentsDefinition, type PrincipalComponentsDefinition, type PrincipalComponentsPresentation } from "@/types/principalComponents";
import { createMultivariateCorrelationDocument } from "@/components/analysis/adapters/multivariateCorrelationAnalysisAdapter";
import { createMultivariateCorrelationDefinition, isMultivariateCorrelationDefinition, type MultivariateCorrelationDefinition, type MultivariateCorrelationPresentation } from "@/types/multivariateCorrelation";
import { createOcCurveDefinition, isOcCurveDefinition, type OcCurveDefinition, type OcCurvePresentation } from "@/types/ocCurve";
import { CommandExecutionError } from "@/applicationCommands/runtime";
import type {
  AnalysisCommandResult,
  AnalysisCreateInput,
  AnalysisCreateInputByKind,
  AnalysisRunInput,
  AnalysisRunResult,
  AnalysisUpdateInput,
  AnalysisUpdateInputByKind,
} from "@/applicationCommands/types";
import {
  createDistributionAnalysisDocument,
  createFitModelAnalysisDocument,
  createFitYByXAnalysisDocument,
  createHypothesisTestAnalysisDocument,
} from "@/components/analysis/adapters";
import {
  createDefaultDistributionAnalysisConfig,
  createDefaultDistributionGraphs,
  createDistributionItem,
} from "@/components/distribution/distributionConfig";
import {
  executeAnalysisWithFence,
  type UseAnalysisExecutionRuntime,
} from "@/components/analysis/useAnalysisExecution";
import { analysisExecutors } from "@/components/analysis/analysisExecutors";
import { selectWorkspaceDocument } from "@/components/analysis/analysisWorkspaceLifecycle";
import { createDefaultFitYByXGraphConfig, createFitYByXItem } from "@/components/fitYByX/fitYByXConfig";
import { createFitModelItem, toFitModelFieldInfo } from "@/components/fitModel";
import i18n from "@/i18n";
import { dataService } from "@/services/dataService";
import { buildDistributionFieldInfo } from "@/components/tablePropertyManagerRequest";
import { normalizePersistedAnalysisDocument, useAnalysisStore } from "@/stores/useAnalysisStore";
import { useDataStore } from "@/stores/useDataStore";
import { useHistoryStore } from "@/stores/useHistoryStore";
import { useProjectStore } from "@/stores/useProjectStore";
import { useWorkspaceSelectionStore } from "@/stores/useWorkspaceSelectionStore";
import type {
  AnalysisDocument,
  AnalysisDocumentByKind,
  AnalysisDocumentPatch,
  AnalysisKind,
  DistributionAnalysisPresentation,
  FitModelAnalysisDefinition,
  FitYByXAnalysisDefinition,
} from "@/types/analysis";
import type { ColumnDisplayProps, DatasetMeta } from "@/types/data";
import type { DistributionItem } from "@/types/distribution";
import type { HypothesisTestAnalysisPresentation } from "@/types/hypothesisTest";
import { cloneValue } from "@/utils/cloneValue";
import { resolveProjectBasenameForKind } from "@/utils/projectFileNaming";

interface AnalysisCreateAdapterContext {
  analysisId: string;
  name: string;
  sourceDatasetId: string;
  createdAt: string;
  getColumns: (datasetId: string) => Promise<Array<[string, string]>>;
  getColumnDisplayProps: (datasetId: string) => Promise<ColumnDisplayProps[]>;
}

interface AnalysisCreateAdapter<Kind extends AnalysisKind> {
  create: (
    input: AnalysisCreateInputByKind[Kind],
    context: AnalysisCreateAdapterContext,
  ) => Promise<AnalysisDocumentByKind[Kind]>;
}

interface AnalysisUpdateValidator<Kind extends AnalysisKind> {
  buildNext: (
    current: AnalysisDocumentByKind[Kind],
    input: AnalysisUpdateInputByKind[Kind],
    updatedAt: string,
  ) => AnalysisDocumentByKind[Kind];
}

export interface AnalysisCommandSchema<Kind extends AnalysisKind> {
  analysisKind: Kind;
  supportsGraphPresentation: boolean;
  supportsReportEmbedding: boolean;
  create: AnalysisCommandJsonSchema;
  update: AnalysisCommandJsonSchema;
  run: AnalysisCommandJsonSchema;
}

type AnalysisCommandJsonType = "object" | "array" | "string" | "number" | "integer" | "boolean" | "null";

export interface AnalysisCommandJsonSchema {
  type: AnalysisCommandJsonType | AnalysisCommandJsonType[];
  const?: unknown;
  enum?: unknown[];
  oneOf?: AnalysisCommandJsonSchema[];
  minLength?: number;
  minimum?: number;
  maximum?: number;
  minItems?: number;
  maxItems?: number;
  required?: string[];
  properties?: Record<string, AnalysisCommandJsonSchema>;
  items?: AnalysisCommandJsonSchema;
  additionalProperties?: boolean | AnalysisCommandJsonSchema;
}

export interface AnalysisCommandFixture<Kind extends AnalysisKind> {
  analysisKind: Kind;
  create: AnalysisCreateInputByKind[Kind];
  update: (analysisId: string, expectedConfigRevision: number) => AnalysisUpdateInputByKind[Kind];
  run: (analysisId: string) => AnalysisRunInput;
}

export interface AnalysisCommandDependencies {
  listDatasets: () => DatasetMeta[];
  listAnalyses: () => AnalysisDocument[];
  createAnalysisId: () => string;
  createNowIso: () => string;
  getColumns: (datasetId: string) => Promise<Array<[string, string]>>;
  getColumnDisplayProps: (datasetId: string) => Promise<ColumnDisplayProps[]>;
  addAnalysis: (analysis: AnalysisDocument) => void;
  updateAnalysis: (id: string, patch: AnalysisDocumentPatch) => void;
  activateAnalysis: (analysisId: string) => void;
  markDirty: () => void;
  recordAction: (description: string) => void;
  getCurrentAnalysis: (analysisId: string) => AnalysisDocument | null;
  getCurrentDataset: (datasetId: string) => DatasetMeta | null;
  executionRuntime: UseAnalysisExecutionRuntime;
}

function nextDistributionAnalysisName(items: readonly AnalysisDocument[]): string {
  let maximum = 0;
  for (const item of items) {
    const match = /^Distribution (\d+)$/.exec(item.name);
    if (match) maximum = Math.max(maximum, Number(match[1]));
  }
  return `Distribution ${maximum + 1}`;
}

function nextFitYByXAnalysisName(items: readonly AnalysisDocument[]): string {
  let maximum = 0;
  for (const item of items) {
    const match = /^Fit Y by X (\d+)$/.exec(item.name);
    if (match) maximum = Math.max(maximum, Number(match[1]));
  }
  return `Fit Y by X ${maximum + 1}`;
}

function nextFitModelAnalysisName(items: readonly AnalysisDocument[]): string {
  let maximum = 0;
  for (const item of items) {
    if (item.analysisKind !== "fitModel") continue;
    const match = /^Fit Model (\d+)$/.exec(item.name);
    if (match) maximum = Math.max(maximum, Number.parseInt(match[1], 10));
  }
  return `Fit Model ${maximum + 1}`;
}

function nextHypothesisTestAnalysisName(items: readonly AnalysisDocument[]): string {
  let maximum = 0;
  for (const item of items) {
    if (item.analysisKind !== "hypothesisTest") continue;
    const match = /^Hypothesis Test (\d+)$/.exec(item.name);
    if (match) maximum = Math.max(maximum, Number.parseInt(match[1], 10));
  }
  return `Hypothesis Test ${maximum + 1}`;
}

function defaultAnalysisName(kind: AnalysisKind, items: readonly AnalysisDocument[]): string {
  if (kind === "partialLeastSquares") return `${i18n.t("multivariate.pls.title")} ${items.filter((i) => i.analysisKind === kind).length + 1}`;
  if (kind === "discriminant") return `${i18n.t("multivariate.discriminant.title")} ${items.filter((i) => i.analysisKind === kind).length + 1}`;
  if (kind === "factorAnalysis") return `${i18n.t("multivariate.factor.title")} ${items.filter((i) => i.analysisKind === kind).length + 1}`;
  if (kind === "principalComponents") return `${i18n.t("multivariate.pca.title")} ${items.filter((i) => i.analysisKind === kind).length + 1}`;
  if (kind === "multivariateCorrelation") return `${i18n.t("multivariate.correlation.title")} ${items.filter((i) => i.analysisKind === kind).length + 1}`;
  if (kind === "ocCurve") return `${i18n.t("ocCurve.title")} ${items.filter((i) => i.analysisKind === "ocCurve").length + 1}`;
  if (kind === "processScreening") return `${i18n.t("processScreening.title")} ${items.filter((i) => i.analysisKind === "processScreening").length + 1}`;
  if (kind === "pareto") return `${i18n.t("pareto.title")} ${items.filter((i) => i.analysisKind === "pareto").length + 1}`;
  if (kind === "controlChart") return `${i18n.t("controlChart.title")} ${items.filter((i) => i.analysisKind === "controlChart").length + 1}`;
  if (kind === "msa") return `MSA ${items.filter((i) => i.analysisKind === "msa").length + 1}`;
  if (kind === "distribution") return nextDistributionAnalysisName(items);
  if (kind === "fitYByX") return nextFitYByXAnalysisName(items);
  if (kind === "fitModel") return nextFitModelAnalysisName(items);
  return nextHypothesisTestAnalysisName(items);
}

function resolveAnalysisName(
  kind: AnalysisKind,
  requestedName: string | undefined,
  items: readonly AnalysisDocument[],
): string {
  const name = requestedName?.trim() || defaultAnalysisName(kind, items);
  const resolved = resolveProjectBasenameForKind(name, "analysis", projectDocumentNames(["analysis"], items.map((item) => item.name)));
  if (resolved.error) {
    throw new CommandExecutionError("invalid_input", `Invalid analysis name: ${resolved.error}`);
  }
  return resolved.basename;
}

function resolveDataset(dependencies: AnalysisCommandDependencies, datasetId: string): DatasetMeta {
  const dataset = dependencies.listDatasets().find((entry) => entry.id === datasetId);
  if (!dataset) {
    throw new CommandExecutionError("not_found", `Dataset ${datasetId} was not found`);
  }
  return dataset;
}

function resolveAnalysis(dependencies: AnalysisCommandDependencies, analysisId: string): AnalysisDocument {
  const analysis = dependencies.listAnalyses().find((entry) => entry.id === analysisId);
  if (!analysis) {
    throw new CommandExecutionError("not_found", `Analysis ${analysisId} was not found`);
  }
  return analysis;
}

function clone<T>(value: T): T {
  return cloneValue(value);
}

function validateDistributionPresentation(presentation: DistributionAnalysisPresentation | undefined): void {
  if (presentation === undefined) return;
  if (!presentation || presentation.schemaVersion !== 1 || presentation.layout !== "distribution-v1"
    || ("launcher" in presentation && presentation.launcher !== "processCapability")
    || Object.keys(presentation).some((key) => !["schemaVersion", "layout", "launcher"].includes(key))) {
    throw new CommandExecutionError("invalid_input", "Unsupported Distribution presentation");
  }
}

function validateParetoDraft(definition: ParetoDefinition, presentation: ParetoPresentation | undefined): void {
  const fieldValid = (field: unknown, types: readonly string[]): boolean =>
    typeof field === "object" && field !== null
    && "name" in field && typeof field.name === "string" && field.name.trim().length > 0
    && "type" in field && typeof field.type === "string" && types.includes(field.type)
    && (!("columnId" in field) || typeof field.columnId === "string" && field.columnId.trim().length > 0)
    && Object.keys(field).every((key) => ["name", "type", "columnId"].includes(key));
  if (!definition || definition.kind !== "pareto"
    || !fieldValid(definition.category, ["nominal", "ordinal"])
    || !("frequency" in definition)
    || (definition.frequency !== null && (!fieldValid(definition.frequency, ["continuous"])
      || definition.frequency.name === definition.category.name))
    || Object.keys(definition).some((key) => !["kind", "category", "frequency"].includes(key))
    || (presentation !== undefined && (!presentation || presentation.schemaVersion !== 1
      || presentation.layout !== "pareto-v1"
      || Object.keys(presentation).some((key) => !["schemaVersion", "layout"].includes(key))))) {
    throw new CommandExecutionError("invalid_input", i18n.t("pareto.invalidDefinition"));
  }
}

function validateProcessScreeningDraft(definition: ProcessScreeningDefinition, presentation: ProcessScreeningPresentation | undefined): void {
  if (!isProcessScreeningDefinition(definition)
    || (presentation !== undefined && (!presentation || presentation.schemaVersion !== 1
      || presentation.layout !== "process-screening-v1"
      || Object.keys(presentation).some((key) => !["schemaVersion", "layout"].includes(key))))) {
    throw new CommandExecutionError("invalid_input", i18n.t("processScreening.invalidDefinition"));
  }
}

function validateOcCurveDraft(definition: OcCurveDefinition, presentation: OcCurvePresentation | undefined): void {
  if (!isOcCurveDefinition(definition) || presentation !== undefined && (!presentation
    || presentation.schemaVersion !== 1 || presentation.layout !== "oc-curve-v1"
    || Object.keys(presentation).some((key) => !["schemaVersion", "layout"].includes(key)))) {
    throw new CommandExecutionError("invalid_input", i18n.t("ocCurve.invalidDefinition"));
  }
}

function validatePartialLeastSquaresDraft(definition: PartialLeastSquaresDefinition, presentation: PartialLeastSquaresPresentation | undefined): void {
  if (!isPartialLeastSquaresDefinition(definition) || presentation !== undefined && (!presentation
    || presentation.schemaVersion !== 1 || presentation.layout !== "partial-least-squares-v1"
    || Object.keys(presentation).some((key) => !["schemaVersion", "layout"].includes(key)))) {
    throw new CommandExecutionError("invalid_input", i18n.t("multivariate.pls.invalid"));
  }
}

function validateDiscriminantDraft(definition: DiscriminantDefinition, presentation: DiscriminantPresentation | undefined): void {
  if (!isDiscriminantDefinition(definition) || presentation !== undefined && (!presentation
    || presentation.schemaVersion !== 1 || presentation.layout !== "discriminant-v1"
    || Object.keys(presentation).some((key) => !["schemaVersion", "layout"].includes(key)))) {
    throw new CommandExecutionError("invalid_input", i18n.t("multivariate.discriminant.invalid"));
  }
}

function validateFactorAnalysisDraft(definition: FactorAnalysisDefinition, presentation: FactorAnalysisPresentation | undefined): void {
  if (!isFactorAnalysisDefinition(definition) || presentation !== undefined && (!presentation
    || presentation.schemaVersion !== 1 || presentation.layout !== "factor-analysis-v1"
    || Object.keys(presentation).some((key) => !["schemaVersion", "layout"].includes(key)))) {
    throw new CommandExecutionError("invalid_input", i18n.t("multivariate.factor.invalid"));
  }
}

function validatePrincipalComponentsDraft(definition: PrincipalComponentsDefinition, presentation: PrincipalComponentsPresentation | undefined): void {
  if (!isPrincipalComponentsDefinition(definition) || presentation !== undefined && (!presentation
    || presentation.schemaVersion !== 1 || presentation.layout !== "principal-components-v1"
    || Object.keys(presentation).some((key) => !["schemaVersion", "layout"].includes(key)))) {
    throw new CommandExecutionError("invalid_input", i18n.t("multivariate.pca.invalid"));
  }
}

function validateMultivariateCorrelationDraft(definition: MultivariateCorrelationDefinition, presentation: MultivariateCorrelationPresentation | undefined): void {
  if (!isMultivariateCorrelationDefinition(definition) || presentation !== undefined && (!presentation
    || presentation.schemaVersion !== 1 || presentation.layout !== "multivariate-correlation-v1"
    || Object.keys(presentation).some((key) => !["schemaVersion", "layout"].includes(key)))) {
    throw new CommandExecutionError("invalid_input", i18n.t("multivariate.invalidDefinition"));
  }
}

function analysisExecutionFingerprint(document: AnalysisDocument): string {
  if (document.analysisKind === "partialLeastSquares") return analysisExecutors.partialLeastSquares.fingerprint(document);
  if (document.analysisKind === "discriminant") return analysisExecutors.discriminant.fingerprint(document);
  if (document.analysisKind === "factorAnalysis") return analysisExecutors.factorAnalysis.fingerprint(document);
  if (document.analysisKind === "principalComponents") return analysisExecutors.principalComponents.fingerprint(document);
  if (document.analysisKind === "multivariateCorrelation") return analysisExecutors.multivariateCorrelation.fingerprint(document);
  if (document.analysisKind === "ocCurve") return analysisExecutors.ocCurve.fingerprint(document);
  if (document.analysisKind === "processScreening") return analysisExecutors.processScreening.fingerprint(document);
  if (document.analysisKind === "pareto") return analysisExecutors.pareto.fingerprint(document);
  if (document.analysisKind === "controlChart") return analysisExecutors.controlChart.fingerprint(document);
  if (document.analysisKind === "msa") return analysisExecutors.msa.fingerprint(document);
  if (document.analysisKind === "distribution") return analysisExecutors.distribution.fingerprint(document);
  if (document.analysisKind === "fitYByX") return analysisExecutors.fitYByX.fingerprint(document);
  if (document.analysisKind === "fitModel") return analysisExecutors.fitModel.fingerprint(document);
  return analysisExecutors.hypothesisTest.fingerprint(document);
}

function createNextConfigRevision(current: AnalysisDocument, next: AnalysisDocument): number {
  return current.configRevision + (
    analysisExecutionFingerprint(current) === analysisExecutionFingerprint(next)
      ? 0
      : 1
  );
}

function createFitYByXDefinition(
  input: AnalysisUpdateInputByKind["fitYByX"]["draft"],
): FitYByXAnalysisDefinition {
  const item = createFitYByXItem({
    id: "fit-y-by-x-definition",
    name: "Fit Y by X",
    sourceDatasetId: "dataset",
    response: input.response,
    factor: input.factor,
    createdAt: "1970-01-01T00:00:00.000Z",
  });
  return {
    kind: "fitYByX",
    response: clone(input.response),
    factor: clone(input.factor),
    personality: item.personality,
    confidenceLevel: input.confidenceLevel,
  };
}

function createFitModelDefinition(
  input: AnalysisUpdateInputByKind["fitModel"]["draft"],
  current: AnalysisDocumentByKind["fitModel"],
): FitModelAnalysisDefinition {
  return {
    kind: "fitModel",
    response: clone(input.response),
    construct: clone(input.construct),
    terms: clone(input.terms),
    centeringMethod: input.centeringMethod,
    confidenceLevel: input.confidenceLevel ?? current.definition.confidenceLevel,
  };
}

function createAnalysisPatch(current: AnalysisDocument, next: AnalysisDocument): AnalysisDocumentPatch {
  const patch: AnalysisDocumentPatch = {};
  let changed = false;
  if (current.name !== next.name) {
    patch.name = next.name;
    changed = true;
  }
  if (JSON.stringify(current.source) !== JSON.stringify(next.source)) {
    patch.source = clone(next.source);
    changed = true;
  }
  if (JSON.stringify(current.definition) !== JSON.stringify(next.definition)) {
    patch.definition = clone(next.definition);
    changed = true;
  }
  if (JSON.stringify(current.presentation) !== JSON.stringify(next.presentation)) {
    patch.presentation = clone(next.presentation);
    changed = true;
  }
  if (current.configRevision !== next.configRevision) {
    patch.configRevision = next.configRevision;
    changed = true;
  }
  if (!changed) {
    return {};
  }
  patch.updatedAt = next.updatedAt;
  return patch;
}

function hasAnalysisPatchChanges(patch: AnalysisDocumentPatch): boolean {
  return Object.keys(patch).some((key) => key !== "updatedAt");
}

function stringSchema(minLength = 1): AnalysisCommandJsonSchema {
  return { type: "string", minLength };
}

function booleanSchema(): AnalysisCommandJsonSchema {
  return { type: "boolean" };
}

function numberSchema(options: { minimum?: number; maximum?: number } = {}): AnalysisCommandJsonSchema {
  return {
    type: "number",
    ...(options.minimum !== undefined ? { minimum: options.minimum } : {}),
    ...(options.maximum !== undefined ? { maximum: options.maximum } : {}),
  };
}

function enumSchema(values: readonly string[]): AnalysisCommandJsonSchema {
  return { type: "string", enum: [...values] };
}

function arraySchema(
  items: AnalysisCommandJsonSchema,
  options: { minItems?: number; maxItems?: number } = {},
): AnalysisCommandJsonSchema {
  return {
    type: "array",
    items,
    ...(options.minItems !== undefined ? { minItems: options.minItems } : {}),
    ...(options.maxItems !== undefined ? { maxItems: options.maxItems } : {}),
  };
}

function objectSchema(input: {
  required?: string[];
  properties?: Record<string, AnalysisCommandJsonSchema>;
  additionalProperties?: boolean | AnalysisCommandJsonSchema;
}): AnalysisCommandJsonSchema {
  return {
    type: "object",
    ...(input.required ? { required: input.required } : {}),
    ...(input.properties ? { properties: input.properties } : {}),
    ...(input.additionalProperties !== undefined ? { additionalProperties: input.additionalProperties } : {}),
  };
}

function nullableSchema(schema: AnalysisCommandJsonSchema): AnalysisCommandJsonSchema {
  return {
    oneOf: [schema, { type: "null" }],
    type: Array.isArray(schema.type) ? [...schema.type, "null"] : [schema.type, "null"],
  };
}

function fieldRefSchema(): AnalysisCommandJsonSchema {
  return objectSchema({
    required: ["name", "type"],
    properties: {
      columnId: stringSchema(),
      name: stringSchema(),
      type: enumSchema(["continuous", "nominal", "ordinal", "datetime", "id"]),
    },
    additionalProperties: false,
  });
}

function graphSchema(): AnalysisCommandJsonSchema {
  const chartElementSchema = objectSchema({
    required: ["kind", "enabled"],
    properties: {
      kind: enumSchema([
        "points",
        "line",
        "bar",
        "heatmap",
        "correlationMatrix",
        "histogram",
        "normalCurve",
        "boxplot",
        "smoother",
        "fitline",
        "surface",
        "contour3d",
        "scatter3d",
      ]),
      enabled: booleanSchema(),
      options: objectSchema({ additionalProperties: true }),
      correlationMethod: enumSchema(["pearson", "spearman", "kendall"]),
    },
    additionalProperties: false,
  });
  const filterRuleSchema = {
    type: ["object"],
    oneOf: [
      objectSchema({
        required: ["kind", "field", "min", "max"],
        properties: {
          kind: { type: "string", const: "continuous" },
          field: fieldRefSchema(),
          min: nullableSchema(numberSchema()),
          max: nullableSchema(numberSchema()),
        },
        additionalProperties: false,
      }),
      objectSchema({
        required: ["kind", "field", "selected"],
        properties: {
          kind: { type: "string", const: "categorical" },
          field: fieldRefSchema(),
          selected: arraySchema(stringSchema()),
          exclude: booleanSchema(),
        },
        additionalProperties: false,
      }),
      objectSchema({
        required: ["kind", "field", "start", "end"],
        properties: {
          kind: { type: "string", const: "date" },
          field: fieldRefSchema(),
          start: nullableSchema(stringSchema()),
          end: nullableSchema(stringSchema()),
        },
        additionalProperties: false,
      }),
    ],
  } satisfies AnalysisCommandJsonSchema;
  const filterRuleItemSchema = objectSchema({
    required: ["id", "op", "rule"],
    properties: {
      id: stringSchema(),
      op: enumSchema(["AND", "OR"]),
      rule: filterRuleSchema,
      height: numberSchema({ minimum: 0 }),
    },
    additionalProperties: false,
  });
  const twoDEncodingSchema = objectSchema({
    properties: {
      x: fieldRefSchema(),
      y: fieldRefSchema(),
      color: fieldRefSchema(),
      size: fieldRefSchema(),
      overlay: fieldRefSchema(),
      groupX: fieldRefSchema(),
      groupY: fieldRefSchema(),
      wrap: fieldRefSchema(),
    },
    additionalProperties: false,
  });
  const threeDEncodingSchema = objectSchema({
    properties: {
      x: fieldRefSchema(),
      y: fieldRefSchema(),
      z: fieldRefSchema(),
      color: fieldRefSchema(),
      size: fieldRefSchema(),
      overlay: fieldRefSchema(),
      groupX: fieldRefSchema(),
      groupY: fieldRefSchema(),
      groupZ: fieldRefSchema(),
      wrap: fieldRefSchema(),
    },
    additionalProperties: false,
  });
  const axisConfigSchema = objectSchema({
    properties: {
      min: numberSchema(),
      max: numberSchema(),
      tickInterval: numberSchema(),
      decimals: numberSchema({ minimum: 0 }),
      inverse: booleanSchema(),
      minorTickCount: numberSchema({ minimum: 0 }),
      showAxisLine: booleanSchema(),
      tickPosition: enumSchema(["inside", "outside"]),
    },
    additionalProperties: true,
  });
  const refLineSchema = objectSchema({
    required: ["id", "label", "style", "color", "width"],
    properties: {
      id: stringSchema(),
      x: numberSchema(),
      y: numberSchema(),
      label: { type: "string" },
      style: enumSchema(["solid", "dashed", "dotted"]),
      color: stringSchema(),
      width: numberSchema({ minimum: 0 }),
    },
    additionalProperties: false,
  });
  const twoDStateSchema = objectSchema({
    required: ["encoding", "multiX", "multiY", "elements", "smootherLambda"],
    properties: {
      encoding: twoDEncodingSchema,
      transposed: booleanSchema(),
      multiX: arraySchema(fieldRefSchema()),
      multiY: arraySchema(fieldRefSchema()),
      elements: arraySchema(chartElementSchema, { minItems: 1 }),
      smootherLambda: numberSchema(),
      groupStyles: objectSchema({ additionalProperties: true }),
      hiddenGroups: arraySchema(stringSchema()),
      refLinesY: arraySchema(refLineSchema),
      refLinesX: arraySchema(refLineSchema),
      autoSpecLinesY: booleanSchema(),
      autoSpecLinesX: booleanSchema(),
      autoSpecLines: booleanSchema(),
      yAxis: axisConfigSchema,
      xAxis: axisConfigSchema,
    },
    additionalProperties: false,
  });
  const threeDStateSchema = objectSchema({
    required: ["encoding", "elements", "smootherLambda"],
    properties: {
      encoding: threeDEncodingSchema,
      elements: arraySchema(chartElementSchema, { minItems: 1 }),
      smootherLambda: numberSchema(),
      groupStyles: objectSchema({ additionalProperties: true }),
      hiddenGroups: arraySchema(stringSchema()),
    },
    additionalProperties: false,
  });
  const multivariateStateSchema = objectSchema({
    required: ["columns", "chartType", "correlationMethod"],
    properties: {
      columns: arraySchema(fieldRefSchema()),
      chartType: { type: "string", const: "correlationMatrix" },
      correlationMethod: enumSchema(["pearson", "spearman", "kendall"]),
    },
    additionalProperties: false,
  });
  const samplingSchema = {
    type: ["object"],
    oneOf: [
      objectSchema({
        required: ["mode"],
        properties: {
          mode: { type: "string", const: "full" },
        },
        additionalProperties: false,
      }),
      objectSchema({
        required: ["mode", "size", "seed"],
        properties: {
          mode: { type: "string", const: "sample" },
          size: numberSchema({ minimum: 1 }),
          seed: numberSchema({ minimum: 0 }),
        },
        additionalProperties: false,
      }),
    ],
  } satisfies AnalysisCommandJsonSchema;
  return objectSchema({
    required: ["mode", "modeStates"],
    properties: {
      mode: enumSchema(["2d", "3d", "multivariate"]),
      modeStates: objectSchema({
        required: ["twoD", "threeD", "multivariate"],
        properties: {
          twoD: twoDStateSchema,
          threeD: threeDStateSchema,
          multivariate: multivariateStateSchema,
        },
        additionalProperties: false,
      }),
      filters: arraySchema(filterRuleItemSchema),
      sampling: samplingSchema,
      groupThemeSlots: objectSchema({ additionalProperties: true }),
    },
    additionalProperties: false,
  });
}

function creationHistoryMessage(kind: AnalysisKind, name: string, source: string): string {
  if (kind === "fitYByX") {
    return i18n.t("history.newFitYByX", { name, source });
  }
  if (kind === "fitModel") {
    return i18n.t("history.newFitModel", { name, source });
  }
  return i18n.t("history.newAnalysis", { defaultValue: "Created {{name}}", name, source });
}

function updateHistoryMessage(name: string): string {
  return i18n.t("history.updateAnalysisInputs", { name });
}

export function assertRegisteredAnalysisKind(kind: string): asserts kind is AnalysisKind {
  if (!Object.prototype.hasOwnProperty.call(analysisCreateAdapters, kind)) {
    throw new Error(`Unknown analysis kind: ${kind}`);
  }
}

export const analysisCreateAdapters = {
  partialLeastSquares: {
    async create(input, context) {
      validatePartialLeastSquaresDraft(input.draft.definition, input.draft.presentation);
      return createPartialLeastSquaresDocument(context.analysisId, context.name,
        { sourceDatasetId: input.sourceDatasetId, definition: input.draft.definition }, context.createdAt);
    },
  },
  discriminant: {
    async create(input, context) {
      validateDiscriminantDraft(input.draft.definition, input.draft.presentation);
      return createDiscriminantDocument(context.analysisId, context.name,
        { sourceDatasetId: input.sourceDatasetId, definition: input.draft.definition }, context.createdAt);
    },
  },
  factorAnalysis: {
    async create(input, context) {
      validateFactorAnalysisDraft(input.draft.definition, input.draft.presentation);
      return createFactorAnalysisDocument(context.analysisId, context.name,
        { sourceDatasetId: input.sourceDatasetId, definition: input.draft.definition }, context.createdAt);
    },
  },
  principalComponents: {
    async create(input, context) {
      validatePrincipalComponentsDraft(input.draft.definition, input.draft.presentation);
      return createPrincipalComponentsDocument(context.analysisId, context.name,
        { sourceDatasetId: input.sourceDatasetId, definition: input.draft.definition }, context.createdAt);
    },
  },
  multivariateCorrelation: {
    async create(input, context) {
      validateMultivariateCorrelationDraft(input.draft.definition, input.draft.presentation);
      return createMultivariateCorrelationDocument(context.analysisId, context.name,
        { sourceDatasetId: input.sourceDatasetId, definition: input.draft.definition }, context.createdAt);
    },
  },
  ocCurve: {
    async create(input, context) {
      validateOcCurveDraft(input.draft.definition, input.draft.presentation);
      return createOcCurveDocument(context.analysisId, context.name,
        { sourceDatasetId: input.sourceDatasetId, definition: input.draft.definition }, context.createdAt);
    },
  },
  processScreening: {
    async create(input, context) {
      validateProcessScreeningDraft(input.draft.definition, input.draft.presentation);
      return createProcessScreeningDocument(context.analysisId, context.name,
        { sourceDatasetId: input.sourceDatasetId, definition: input.draft.definition }, context.createdAt);
    },
  },
  pareto: {
    async create(input, context) {
      validateParetoDraft(input.draft.definition, input.draft.presentation);
      return createParetoDocument(context.analysisId, context.name,
        { sourceDatasetId: input.sourceDatasetId, definition: input.draft.definition }, context.createdAt);
    },
  },
  controlChart: {
    async create(input, context) {
      if (input.draft.definition && !isValidImrSettings(input.draft.definition))
        throw new CommandExecutionError("invalid_input", i18n.t("controlChart.spc.invalid"));
      if (!input.draft.definition || !isValidControlChartMemory(input.draft.definition))
        throw new CommandExecutionError("invalid_input", i18n.t("controlChart.invalidMemory"));
      return createControlChartDocument(context.analysisId, context.name,
        { sourceDatasetId: input.sourceDatasetId, definition: input.draft.definition }, context.createdAt);
    },
  },
  msa: {
    async create(input, context) {
      if (!hasDistinctMsaRoles(input.draft.definition.roles))
        throw new CommandExecutionError("invalid_input", i18n.t("msa.invalidRoles"));
      const error = msaToleranceError(input.draft.definition.settings);
      if (error) throw new CommandExecutionError("invalid_input", i18n.t(`msa.misclassification.reasons.${error}`));
      const profile = input.draft.definition.settings.empReports?.shiftProfile;
      if (profile !== undefined && !isValidMsaEmpShiftSettings(profile))
        throw new CommandExecutionError("invalid_input", i18n.t("msa.shift.invalidSettings"));
      const document = createMsaDocument(context.analysisId,context.name,{sourceDatasetId:input.sourceDatasetId,definition:input.draft.definition},context.createdAt);
      return input.draft.presentation ? { ...document, presentation: clone(input.draft.presentation) } : document;
    },
  },
  distribution: {
    async create(input, context) {
      const [columns, displayProps] = await Promise.all([
        context.getColumns(input.sourceDatasetId),
        context.getColumnDisplayProps(input.sourceDatasetId).catch(() => []),
      ]);
      const item: DistributionItem = createDistributionItem({
        id: context.analysisId,
        name: context.name,
        sourceDatasetId: input.sourceDatasetId,
        responses: clone(input.draft.responses),
        weight: clone(input.draft.weight),
        frequency: clone(input.draft.frequency),
        by: clone(input.draft.by),
        nestedSubgroup: clone(input.draft.nestedSubgroup),
        columns: buildDistributionFieldInfo(columns, displayProps),
        analysis: clone(input.draft.analysis ?? createDefaultDistributionAnalysisConfig()),
        createdAt: context.createdAt,
      });
      item.graphs = clone(input.draft.graphs ?? createDefaultDistributionGraphs(item.responses[0]!));
      validateDistributionPresentation(input.draft.presentation);
      const document = createDistributionAnalysisDocument(item, context.createdAt) as AnalysisDocumentByKind["distribution"];
      return input.draft.presentation ? { ...document, presentation: clone(input.draft.presentation) } : document;
    },
  },
  fitYByX: {
    async create(input, context) {
      const item = createFitYByXItem({
        id: context.analysisId,
        name: context.name,
        sourceDatasetId: input.sourceDatasetId,
        response: input.draft.response,
        factor: input.draft.factor,
        createdAt: context.createdAt,
      });
      if (input.draft.graph) {
        item.graph = clone(input.draft.graph);
      }
      return createFitYByXAnalysisDocument({
        item,
        confidenceLevel: input.draft.confidenceLevel,
        updatedAt: context.createdAt,
      });
    },
  },
  fitModel: {
    async create(input, context) {
      const [columns, displayProps] = await Promise.all([
        context.getColumns(input.sourceDatasetId),
        context.getColumnDisplayProps(input.sourceDatasetId).catch(() => []),
      ]);
      const displayPropsByIndex = new Map(displayProps.map((entry) => [entry.colIndex, entry]));
      const fields = columns.map(([name, sqlType], index) => (
        toFitModelFieldInfo(name, sqlType, displayPropsByIndex.get(index)).field
      ));
      const item = createFitModelItem({
        id: context.analysisId,
        name: context.name,
        sourceDatasetId: input.sourceDatasetId,
        response: input.draft.response,
        construct: clone(input.draft.construct),
        terms: clone(input.draft.terms),
        centeringMethod: input.draft.centeringMethod,
        createdAt: context.createdAt,
        fields,
      });
      return createFitModelAnalysisDocument({
        item,
        confidenceLevel: input.draft.confidenceLevel ?? 0.95,
        updatedAt: context.createdAt,
      });
    },
  },
  hypothesisTest: {
    async create(input, context) {
      return createHypothesisTestAnalysisDocument({
        id: context.analysisId,
        name: context.name,
        sourceDatasetId: input.sourceDatasetId,
        definition: clone(input.draft.definition),
        createdAt: context.createdAt,
      });
    },
  },
} satisfies { [Kind in AnalysisKind]: AnalysisCreateAdapter<Kind> };

export const analysisUpdateValidators = {
  partialLeastSquares: {
    buildNext(current, input, updatedAt) {
      validatePartialLeastSquaresDraft(input.draft.definition, input.draft.presentation);
      const next = { ...current, definition: clone(input.draft.definition), updatedAt };
      return { ...next, configRevision: createNextConfigRevision(current, next) };
    },
  },
  discriminant: {
    buildNext(current, input, updatedAt) {
      validateDiscriminantDraft(input.draft.definition, input.draft.presentation);
      const next = { ...current, definition: clone(input.draft.definition), updatedAt };
      return { ...next, configRevision: createNextConfigRevision(current, next) };
    },
  },
  factorAnalysis: {
    buildNext(current, input, updatedAt) {
      validateFactorAnalysisDraft(input.draft.definition, input.draft.presentation);
      const next = { ...current, definition: clone(input.draft.definition), updatedAt };
      return { ...next, configRevision: createNextConfigRevision(current, next) };
    },
  },
  principalComponents: {
    buildNext(current, input, updatedAt) {
      validatePrincipalComponentsDraft(input.draft.definition, input.draft.presentation);
      const next = { ...current, definition: clone(input.draft.definition), updatedAt };
      return { ...next, configRevision: createNextConfigRevision(current, next) };
    },
  },
  multivariateCorrelation: {
    buildNext(current, input, updatedAt) {
      validateMultivariateCorrelationDraft(input.draft.definition, input.draft.presentation);
      const next = { ...current, definition: clone(input.draft.definition), updatedAt };
      return { ...next, configRevision: createNextConfigRevision(current, next) };
    },
  },
  ocCurve: {
    buildNext(current, input, updatedAt) {
      validateOcCurveDraft(input.draft.definition, input.draft.presentation);
      const next = { ...current, definition: clone(input.draft.definition), updatedAt };
      return { ...next, configRevision: createNextConfigRevision(current, next) };
    },
  },
  processScreening: {
    buildNext(current, input, updatedAt) {
      validateProcessScreeningDraft(input.draft.definition, input.draft.presentation);
      const next = { ...current, definition: clone(input.draft.definition), updatedAt };
      return { ...next, configRevision: createNextConfigRevision(current, next) };
    },
  },
  pareto: {
    buildNext(current, input, updatedAt) {
      validateParetoDraft(input.draft.definition, input.draft.presentation);
      const next = { ...current, definition: clone(input.draft.definition), updatedAt };
      return { ...next, configRevision: createNextConfigRevision(current, next) };
    },
  },
  controlChart: {
    buildNext(current, input, updatedAt) {
      if (input.draft.definition && !isValidImrSettings(input.draft.definition))
        throw new CommandExecutionError("invalid_input", i18n.t("controlChart.spc.invalid"));
      if (!input.draft.definition || !isValidControlChartMemory(input.draft.definition))
        throw new CommandExecutionError("invalid_input", i18n.t("controlChart.invalidMemory"));
      const next = { ...current, definition: clone(input.draft.definition),
        presentation: clone(input.draft.presentation ?? current.presentation), updatedAt };
      return { ...next, configRevision: createNextConfigRevision(current, next) };
    },
  },
  msa: {
    buildNext(current,input,updatedAt) {
      if (!hasDistinctMsaRoles(input.draft.definition.roles))
        throw new CommandExecutionError("invalid_input", i18n.t("msa.invalidRoles"));
      const error = msaToleranceError(input.draft.definition.settings);
      if (error) throw new CommandExecutionError("invalid_input", i18n.t(`msa.misclassification.reasons.${error}`));
      const profile = input.draft.definition.settings.empReports?.shiftProfile;
      if (profile !== undefined && !isValidMsaEmpShiftSettings(profile))
        throw new CommandExecutionError("invalid_input", i18n.t("msa.shift.invalidSettings"));
      const next = { ...current,definition:clone(input.draft.definition),
        presentation:clone(input.draft.presentation ?? current.presentation),updatedAt };
      return { ...next,configRevision:createNextConfigRevision(current,next) };
    },
  },
  distribution: {
    buildNext(current, input, updatedAt) {
      validateDistributionPresentation(input.draft.presentation);
      const nextDefinition = {
        kind: "distribution" as const,
        responses: clone(input.draft.responses),
        weight: clone(input.draft.weight),
        frequency: clone(input.draft.frequency),
        by: clone(input.draft.by),
        nestedSubgroup: clone(input.draft.nestedSubgroup),
        analysis: clone(input.draft.analysis),
        graphs: clone(input.draft.graphs),
      };
      const next = {
        ...current,
        definition: nextDefinition,
        presentation: clone(input.draft.presentation ?? current.presentation),
        updatedAt,
      } as AnalysisDocumentByKind["distribution"];
      return {
        ...next,
        configRevision: createNextConfigRevision(current, next),
      };
    },
  },
  fitYByX: {
    buildNext(current, input, updatedAt) {
      const nextDefinition = createFitYByXDefinition(input.draft);
      const nextGraph = clone(input.draft.graph ?? current.presentation.graph);
      const definitionChanged = JSON.stringify(current.definition) !== JSON.stringify(nextDefinition);
      const presentationChanged = JSON.stringify(current.presentation.graph) !== JSON.stringify(nextGraph);
      const next = {
        ...current,
        definition: nextDefinition,
        presentation: presentationChanged
          ? { ...current.presentation, graph: nextGraph }
          : current.presentation,
        updatedAt,
      } as AnalysisDocumentByKind["fitYByX"];
      return {
        ...next,
        configRevision: definitionChanged ? createNextConfigRevision(current, next) : current.configRevision,
      };
    },
  },
  fitModel: {
    buildNext(current, input, updatedAt) {
      const nextDefinition = createFitModelDefinition(input.draft, current);
      const next = {
        ...current,
        definition: nextDefinition,
        updatedAt,
      } as AnalysisDocumentByKind["fitModel"];
      return {
        ...next,
        configRevision: createNextConfigRevision(current, next),
      };
    },
  },
  hypothesisTest: {
    buildNext(current, input, updatedAt) {
      const nextDefinition = clone(input.draft.definition);
      const nextPresentation: HypothesisTestAnalysisPresentation = clone(input.draft.presentation ?? current.presentation);
      const definitionChanged = JSON.stringify(current.definition) !== JSON.stringify(nextDefinition);
      const presentationChanged = JSON.stringify(current.presentation) !== JSON.stringify(nextPresentation);
      const next = {
        ...current,
        definition: nextDefinition,
        presentation: presentationChanged ? nextPresentation : current.presentation,
        updatedAt,
      } as AnalysisDocumentByKind["hypothesisTest"];
      return {
        ...next,
        configRevision: definitionChanged ? createNextConfigRevision(current, next) : current.configRevision,
      };
    },
  },
} satisfies { [Kind in AnalysisKind]: AnalysisUpdateValidator<Kind> };

export const analysisCommandSchemas = (() => {
  const ocLevel: AnalysisCommandJsonSchema = { oneOf: [
    objectSchema({ required: ["kind", "value"], properties: {
      kind: { type: "string", const: "fraction" }, value: { type: "number", minimum: 0, maximum: 1 },
    }, additionalProperties: false }),
    objectSchema({ required: ["kind", "value"], properties: {
      kind: { type: "string", const: "lotCount" }, value: { type: "integer", minimum: 0, maximum: 1_000_000 },
    }, additionalProperties: false }),
  ], type: "object" };
  const ocDefinition = objectSchema({
    required: ["kind", "model", "plans", "plotRange", "evaluationPoints", "riskPoints"],
    properties: {
      kind: { type: "string", const: "ocCurve" },
      model: { type: "object", oneOf: [
        objectSchema({ required: ["type"], properties: { type: { type: "string", const: "binomial" } }, additionalProperties: false }),
        objectSchema({ required: ["type", "lotSize"], properties: {
          type: { type: "string", const: "hypergeometric" }, lotSize: { type: "integer", minimum: 1, maximum: 1_000_000 },
        }, additionalProperties: false }),
      ] },
      plans: { type: "array", minItems: 1, maxItems: 8, items: objectSchema({
        required: ["id", "name", "sampleSize", "acceptanceNumber"], properties: {
          id: stringSchema(), name: stringSchema(), sampleSize: { type: "integer", minimum: 1, maximum: 10_000 },
          acceptanceNumber: { type: "integer", minimum: 0, maximum: 10_000 },
        }, additionalProperties: false,
      }) },
      plotRange: objectSchema({ required: ["lowerPercent", "upperPercent"], properties: {
        lowerPercent: { type: "number", minimum: 0, maximum: 100 }, upperPercent: { type: "number", minimum: 0, maximum: 100 },
      }, additionalProperties: false }),
      evaluationPoints: { type: "array", minItems: 0, maxItems: 8, items: ocLevel },
      riskPoints: nullableSchema(objectSchema({ required: ["aql", "ltpd", "alphaTarget", "betaTarget"], properties: {
        aql: ocLevel, ltpd: ocLevel,
        alphaTarget: nullableSchema({ type: "number", minimum: 0, maximum: 1 }),
        betaTarget: nullableSchema({ type: "number", minimum: 0, maximum: 1 }),
      }, additionalProperties: false })),
    }, additionalProperties: false,
  });
  const ocPresentation = objectSchema({ required: ["schemaVersion", "layout"], properties: {
    schemaVersion: { type: "number", const: 1 }, layout: { type: "string", const: "oc-curve-v1" },
  }, additionalProperties: false });
  const msaField = objectSchema({ required:["name","type"],properties:{ columnId:stringSchema(),name:stringSchema(),type:enumSchema(["continuous","nominal","ordinal"]) },additionalProperties:false });
  const screeningField = { ...msaField, properties: { ...msaField.properties, type: enumSchema(["continuous"]) } };
  const screeningDefinition = objectSchema({
    required: ["kind", "responses", "order"],
    properties: { kind: { type: "string", const: "processScreening" },
      responses: { ...arraySchema(screeningField), minItems: 1, maxItems: 64 },
      order: nullableSchema(screeningField) },
    additionalProperties: false,
  });
  const screeningPresentation = objectSchema({ required: ["schemaVersion", "layout"],
    properties: { schemaVersion: { type: "number", const: 1 }, layout: { type: "string", const: "process-screening-v1" } },
    additionalProperties: false });
  const paretoDefinition = objectSchema({
    required: ["kind", "category", "frequency"],
    properties: { kind: { type: "string", const: "pareto" },
      category: { ...msaField, properties: { ...msaField.properties, type: enumSchema(["nominal", "ordinal"]) } },
      frequency: nullableSchema({ ...msaField, properties: { ...msaField.properties, type: enumSchema(["continuous"]) } }) },
    additionalProperties: false,
  });
  const paretoPresentation = objectSchema({ required: ["schemaVersion", "layout"],
    properties: { schemaVersion: { type: "number", const: 1 }, layout: { type: "string", const: "pareto-v1" } },
    additionalProperties: false });
  const controlSettings = nullableSchema(objectSchema({ required: ["rules", "measurement", "units", "source", "lsl", "usl", "metadata", "showNavigator"],
    properties: { rules: { type: "array", items: enumSchema(SPC_RULES), maxItems: 9 },
      measurement: { type: "string" }, units: { type: "string" }, source: { type: "string" },
      lsl: nullableSchema(numberSchema()), usl: nullableSchema(numberSchema()),
      metadata: { type: "array", items: msaField, maxItems: 6 }, showNavigator: { type: "boolean" } },
    additionalProperties: false }));
  const controlDefinition = objectSchema({
    required: ["kind", "chartType", "response", "subgroup", "order", "sampleSizeColumn", "sampleSize"],
    properties: { kind: { type: "string", const: "controlChart" }, chartType: enumSchema(CONTROL_CHART_TYPES),
      response: msaField, subgroup: nullableSchema(msaField), order: nullableSchema(msaField),
      sampleSizeColumn: nullableSchema(msaField), sampleSize: numberSchema(),
      imr: controlSettings,
      spc: controlSettings,
      memory: nullableSchema({ type: "object", oneOf: [
        objectSchema({ required: ["method", "targetMean", "sigma", "lambda", "limitMultiplier"],
          properties: { method: { type: "string", const: "ewma" }, targetMean: numberSchema(),
            sigma: numberSchema({ minimum: Number.MIN_VALUE }), lambda: numberSchema({ minimum: Number.MIN_VALUE, maximum: 1 }),
            limitMultiplier: numberSchema({ minimum: Number.MIN_VALUE }) }, additionalProperties: false }),
        objectSchema({ required: ["method", "targetMean", "sigma", "referenceValue", "decisionInterval"],
          properties: { method: { type: "string", const: "cusum" }, targetMean: numberSchema(),
            sigma: numberSchema({ minimum: Number.MIN_VALUE }), referenceValue: numberSchema({ minimum: Number.MIN_VALUE }),
            decisionInterval: numberSchema({ minimum: Number.MIN_VALUE }) }, additionalProperties: false }),
      ] }) }, additionalProperties: false,
  });
  const controlPresentation = objectSchema({ required: ["schemaVersion", "layout"],
    properties: { schemaVersion: { type: "number", const: 1 }, layout: { type: "string", const: "control-chart-v1" } },
    additionalProperties: false });
  const msaRoles = objectSchema({ required:["response","part","operator","third","reference","order"],properties:{
    response:msaField,part:nullableSchema(msaField),operator:nullableSchema(msaField),third:nullableSchema(msaField),reference:nullableSchema(msaField),order:nullableSchema(msaField),
  },additionalProperties:false });
  const shiftThreshold = numberSchema({ minimum: Number.MIN_VALUE, maximum: 12 });
  const shiftWindow = { type: "integer" as const, minimum: 1, maximum: 256 };
  const shiftRule = (properties: Record<string, AnalysisCommandJsonSchema>) => objectSchema({
    required: ["enabled", ...Object.keys(properties)],
    properties: { enabled: booleanSchema(), ...properties }, additionalProperties: false,
  });
  const shiftProfile = objectSchema({
    required: ["schemaVersion","meanShift","shiftedPartSd","biasSd","repeatabilitySd","inControlPartSd","subgroupSize","subgroupCount","rules"],
    properties: {
      schemaVersion: { type: "number", const: 1 }, meanShift: numberSchema(),
      shiftedPartSd: numberSchema({minimum:0}), biasSd: numberSchema({minimum:0}),
      repeatabilitySd: numberSchema({minimum:0}), inControlPartSd: numberSchema({minimum:0}),
      subgroupSize: {type:"integer",minimum:1,maximum:10000}, subgroupCount: shiftWindow,
      rules: objectSchema({
        required: ["rule1","rule2","rule3","rule4","rule5","rule6","rule7","rule8"],
        properties: {
          rule1: shiftRule({threshold:shiftThreshold}), rule2: shiftRule({window:{...shiftWindow,minimum:2}}),
          rule3: shiftRule({window:{...shiftWindow,minimum:2}}), rule4: shiftRule({window:{...shiftWindow,minimum:3}}),
          rule5: shiftRule({window:shiftWindow,count:shiftWindow,threshold:shiftThreshold}),
          rule6: shiftRule({window:shiftWindow,count:shiftWindow,threshold:shiftThreshold}),
          rule7: shiftRule({window:shiftWindow,threshold:shiftThreshold}),
          rule8: shiftRule({window:shiftWindow,threshold:shiftThreshold}),
        }, additionalProperties:false,
      }),
      curve: objectSchema({
        required:["input","lower","upper","points"],
        properties:{input:enumSchema(["meanShift","shiftedPartSd","biasSd","repeatabilitySd","inControlPartSd"]),
          lower:numberSchema(),upper:numberSchema(),points:{type:"integer",minimum:2,maximum:21}},
        additionalProperties:false,
      }),
    }, additionalProperties:false,
  });
  const msaSettings = objectSchema({ required:["model","estimator","confidenceLevel","sigmaMultiplier","tolerance","referenceValue","tolerancePortion","historicalSigma","maxIterations","convergenceLimit","missingPolicy"],
    properties:{
      typeICriteria:objectSchema({
        required:["conditionalMinimum","passMinimum"],
        properties:{conditionalMinimum:numberSchema({minimum:Number.MIN_VALUE}),passMinimum:numberSchema({minimum:Number.MIN_VALUE})},
        additionalProperties:false,
      }),
      empReports: objectSchema({
        required: ["schemaVersion", "alpha", "includeInteractionsInReproducibility", "measurementIncrement", "lowerTolerance", "upperTolerance"],
        properties: {
          schemaVersion: { type: "number", const: 1 },
          alpha: numberSchema({ minimum: Number.MIN_VALUE, maximum: 1 }),
          includeInteractionsInReproducibility: booleanSchema(),
          measurementIncrement: nullableSchema(numberSchema({ minimum: Number.MIN_VALUE })),
          lowerTolerance: nullableSchema(numberSchema()),
          upperTolerance: nullableSchema(numberSchema()),
          shiftProfile,
        },
        additionalProperties: false,
      }),
      model:enumSchema(MSA_MODELS),estimator:enumSchema(["reml","ems","averageRange","auto"]),confidenceLevel:numberSchema({minimum:0,maximum:1}),
      method:enumSchema(["emp","grr","typeI"]),
      chartDispersionType:enumSchema(["range","standardDeviation"]),
      calculationMode:enumSchema(["dispersionMethodV1","jmpMethodV1"]),
      sigmaMultiplier:numberSchema({minimum:0}),tolerance:nullableSchema(numberSchema({minimum:0})),referenceValue:nullableSchema(numberSchema()),
      tolerancePortion:numberSchema({minimum:0,maximum:1}),historicalSigma:nullableSchema(numberSchema({minimum:0})),
      maxIterations:numberSchema({minimum:1,maximum:10000}),convergenceLimit:numberSchema({minimum:0,maximum:1}),missingPolicy:enumSchema(["exclude","error"]),
    },additionalProperties:false });
  const msaDefinition = objectSchema({required:["kind","study","roles","settings"],properties:{kind:{type:"string",const:"msa"},study:enumSchema(MSA_STUDIES),roles:msaRoles,settings:msaSettings},additionalProperties:false});
  const msaPresentation = objectSchema({required:["schemaVersion","layout"],properties:{
    schemaVersion:{type:"number",const:1},layout:{type:"string",const:"msa-v1"},
    launcher:enumSchema(["msa","variabilityGauge"]),
    charts:objectSchema({properties:{
      linearity: objectSchema({ properties: {
        rawObservations:booleanSchema(),fit:booleanSchema(),confidenceCurves:booleanSchema(),
        overallMeanBias:booleanSchema(),averageBias:booleanSchema(),
      }, additionalProperties:false }),
      comparisons: objectSchema({ properties: {
        centerLine:booleanSchema(),limits:booleanSchema(),shading:booleanSchema(),
        style:enumSchema(["points","needles","connected"]),
      }, additionalProperties:false }),
      diagnostics: objectSchema({ properties: {
        centerLine:booleanSchema(),connectPoints:booleanSchema(),limits:booleanSchema(),
        limitLabels:booleanSchema(),shading:booleanSchema(),separators:booleanSchema(),rawObservations:booleanSchema(),
      }, additionalProperties:false }),
      emp: objectSchema({ properties: {
        aiagLabels: booleanSchema(), discriminationRatio: booleanSchema(),
      }, additionalProperties: false }),
      section:enumSchema(["overview","pattern","diagnostics"]),percentage:enumSchema(["contributionPercent","studyPercent"]),
      facet:stringSchema(0),operator:stringSchema(0),
    },additionalProperties:false}),
  },additionalProperties:false});
  const specLimitsOverrideSchema = objectSchema({
    required: ["lsl", "target", "usl"],
    properties: {
      lsl: nullableSchema(numberSchema()),
      target: nullableSchema(numberSchema()),
      usl: nullableSchema(numberSchema()),
    },
    additionalProperties: false,
  });
  const distributionConfigSchema = objectSchema({
    required: ["confidenceLevel", "specLimits", "fitAll", "fitDistributions"],
    properties: {
      confidenceLevel: numberSchema(),
      specLimits: objectSchema({ additionalProperties: specLimitsOverrideSchema }),
      fitAll: booleanSchema(),
      fitDistributions: arraySchema(enumSchema(["normal", "lognormal", "exponential", "gamma", "weibull", "cauchy"]), { minItems: 1 }),
    },
    additionalProperties: false,
  });
  const distributionGraphsSchema = objectSchema({
    required: ["overview", "boxPlot", "ecdf", "normalQuantile"],
    properties: {
      overview: graphSchema(),
      boxPlot: graphSchema(),
      ecdf: graphSchema(),
      normalQuantile: graphSchema(),
    },
    additionalProperties: false,
  });
  const distributionPresentationSchema = objectSchema({
    required: ["schemaVersion", "layout"],
    properties: { schemaVersion: { type: "number", const: 1 }, layout: { type: "string", const: "distribution-v1" },
      launcher: enumSchema(["processCapability"]) }, additionalProperties: false,
  });
  const distributionDraftCreateSchema = objectSchema({
    required: ["responses", "weight", "frequency", "by", "nestedSubgroup"],
    properties: {
      name: stringSchema(),
      responses: arraySchema(fieldRefSchema(), { minItems: 1 }),
      weight: nullableSchema(fieldRefSchema()),
      frequency: nullableSchema(fieldRefSchema()),
      by: arraySchema(fieldRefSchema()),
      nestedSubgroup: nullableSchema(fieldRefSchema()),
      analysis: distributionConfigSchema,
      graphs: distributionGraphsSchema,
      presentation: distributionPresentationSchema,
    },
    additionalProperties: false,
  });
  const distributionDraftUpdateSchema = objectSchema({
    required: ["responses", "weight", "frequency", "by", "nestedSubgroup", "analysis", "graphs"],
    properties: {
      responses: arraySchema(fieldRefSchema(), { minItems: 1 }),
      weight: nullableSchema(fieldRefSchema()),
      frequency: nullableSchema(fieldRefSchema()),
      by: arraySchema(fieldRefSchema()),
      nestedSubgroup: nullableSchema(fieldRefSchema()),
      analysis: distributionConfigSchema,
      graphs: distributionGraphsSchema,
      presentation: distributionPresentationSchema,
    },
    additionalProperties: false,
  });
  const fitYByXDraftCreateSchema = objectSchema({
    required: ["response", "factor", "confidenceLevel"],
    properties: {
      name: stringSchema(),
      response: fieldRefSchema(),
      factor: fieldRefSchema(),
      confidenceLevel: numberSchema(),
      graph: graphSchema(),
    },
    additionalProperties: false,
  });
  const fitYByXDraftUpdateSchema = objectSchema({
    required: ["response", "factor", "confidenceLevel"],
    properties: {
      response: fieldRefSchema(),
      factor: fieldRefSchema(),
      confidenceLevel: numberSchema(),
      graph: graphSchema(),
    },
    additionalProperties: false,
  });
  const fitModelConstructSchema = {
    type: ["object"],
    oneOf: [
      objectSchema({
        required: ["kind"],
        properties: {
          kind: { type: "string", const: "manual" },
        },
        additionalProperties: false,
      }),
      objectSchema({
        required: ["kind"],
        properties: {
          kind: { type: "string", const: "fullFactorial" },
        },
        additionalProperties: false,
      }),
      objectSchema({
        required: ["kind", "degree"],
        properties: {
          kind: { type: "string", const: "factorialToDegree" },
          degree: numberSchema({ minimum: 1 }),
        },
        additionalProperties: false,
      }),
      objectSchema({
        required: ["kind"],
        properties: {
          kind: { type: "string", const: "responseSurface" },
        },
        additionalProperties: false,
      }),
    ],
  } satisfies AnalysisCommandJsonSchema;
  const fitModelTermSchema = {
    type: ["object"],
    oneOf: [
      objectSchema({
        required: ["kind", "columnNames"],
        properties: {
          kind: { type: "string", const: "main" },
          columnNames: arraySchema(stringSchema(), { minItems: 1, maxItems: 1 }),
        },
        additionalProperties: false,
      }),
      objectSchema({
        required: ["kind", "columnNames"],
        properties: {
          kind: { type: "string", const: "interaction" },
          columnNames: arraySchema(stringSchema(), { minItems: 2 }),
        },
        additionalProperties: false,
      }),
      objectSchema({
        required: ["kind", "columnNames", "exponent"],
        properties: {
          kind: { type: "string", const: "power" },
          columnNames: arraySchema(stringSchema(), { minItems: 1, maxItems: 1 }),
          exponent: { type: "number", const: 2 },
        },
        additionalProperties: false,
      }),
    ],
  } satisfies AnalysisCommandJsonSchema;
  const fitModelDraftCreateSchema = objectSchema({
    required: ["response", "construct", "terms", "centeringMethod"],
    properties: {
      name: stringSchema(),
      response: fieldRefSchema(),
      construct: fitModelConstructSchema,
      terms: arraySchema(fitModelTermSchema, { minItems: 1 }),
      centeringMethod: enumSchema(["none", "mean"]),
      confidenceLevel: numberSchema(),
    },
    additionalProperties: false,
  });
  const fitModelDraftUpdateSchema = objectSchema({
    required: ["response", "construct", "terms", "centeringMethod"],
    properties: {
      response: fieldRefSchema(),
      construct: fitModelConstructSchema,
      terms: arraySchema(fitModelTermSchema, { minItems: 1 }),
      centeringMethod: enumSchema(["none", "mean"]),
      confidenceLevel: numberSchema(),
    },
    additionalProperties: false,
  });
  const hypothesisRolesSchema = {
    type: ["object"],
    oneOf: [
      objectSchema({
        required: ["layout", "response", "condition", "subject"],
        properties: {
          layout: { type: "string", const: "long" },
          response: fieldRefSchema(),
          condition: fieldRefSchema(),
          subject: nullableSchema(fieldRefSchema()),
        },
        additionalProperties: false,
      }),
      objectSchema({
        required: ["layout", "measurements", "subject"],
        properties: {
          layout: { type: "string", const: "wide" },
          measurements: arraySchema(fieldRefSchema(), { minItems: 1 }),
          subject: nullableSchema(fieldRefSchema()),
        },
        additionalProperties: false,
      }),
    ],
  } satisfies AnalysisCommandJsonSchema;
  const hypothesisManualSelectionSchema = nullableSchema(objectSchema({
    required: ["methodId", "reason"],
    properties: {
      methodId: enumSchema([
        "studentTwoSampleT",
        "welchTwoSampleT",
        "mannWhitneyU",
        "oneWayAnova",
        "welchAnova",
        "kruskalWallis",
        "pairedT",
        "wilcoxonSignedRank",
        "randomizedBlockAnova",
        "friedman",
      ]),
      reason: nullableSchema(stringSchema()),
    },
    additionalProperties: false,
  }));
  const hypothesisDefinitionSchema = objectSchema({
    required: [
      "kind",
      "roles",
      "studyDesign",
      "selectionMode",
      "manualSelection",
      "alternative",
      "alpha",
      "confidenceLevel",
      "levelOrder",
      "referenceLevel",
      "postHoc",
      "selectorVersion",
    ],
    properties: {
      kind: { type: "string", const: "hypothesisTest" },
      roles: hypothesisRolesSchema,
      studyDesign: enumSchema(["independent", "pairedOrBlocked"]),
      selectionMode: enumSchema(["automatic", "guided", "manual"]),
      manualSelection: hypothesisManualSelectionSchema,
      alternative: enumSchema(["twoSided", "less", "greater"]),
      alpha: numberSchema({ minimum: 0, maximum: 1 }),
      confidenceLevel: numberSchema({ minimum: 0, maximum: 1 }),
      levelOrder: arraySchema(stringSchema()),
      referenceLevel: nullableSchema(stringSchema()),
      postHoc: enumSchema(["automatic", "off"]),
      selectorVersion: { type: "string", const: "1" },
    },
    additionalProperties: false,
  });
  const hypothesisPresentationSchema = objectSchema({
    required: ["schemaVersion", "layout", "activeResultTab", "collapsedSections", "graphs", "tableSort"],
    properties: {
      schemaVersion: { type: "number", const: 1 },
      layout: { type: "string", const: "hypothesis-test-v1" },
      activeResultTab: enumSchema(["results", "diagnostics", "audit"]),
      collapsedSections: arraySchema(enumSchema(["methodEvidence", "sensitivity", "postHoc", "exclusions", "audit"])),
      graphs: objectSchema({
        required: ["showRawData", "showIntervals", "showDiagnostics"],
        properties: {
          showRawData: booleanSchema(),
          showIntervals: booleanSchema(),
          showDiagnostics: booleanSchema(),
        },
        additionalProperties: false,
      }),
      tableSort: nullableSchema(objectSchema({
        required: ["key", "direction"],
        properties: {
          key: stringSchema(),
          direction: enumSchema(["ascending", "descending"]),
        },
        additionalProperties: false,
      })),
    },
    additionalProperties: false,
  });
  const continuousFields = arraySchema(objectSchema({ required: ["columnId", "name", "type"],
    properties: { columnId: stringSchema(), name: stringSchema(), type: { type: "string", const: "continuous" } },
    additionalProperties: false }), { minItems: 1, maxItems: 63 });
  const validationSchema: AnalysisCommandJsonSchema = { type: "object", oneOf: [
    objectSchema({ required: ["type"], properties: { type: enumSchema(["none","leaveOneOut"]) }, additionalProperties: false }),
    objectSchema({ required: ["type","folds","seed"], properties: { type: { type: "string", const: "kFold" },
      folds: { type: "integer", minimum: 2, maximum: 100000 }, seed: { type: "integer", minimum: 0, maximum: 4294967295 } }, additionalProperties: false }),
  ] };
  const plsDefinition = objectSchema({
    required: ["kind", "algorithm", "predictors", "responses", "scaleX", "scaleY", "components", "validation"],
    properties: {
      kind: { type: "string", const: "partialLeastSquares" },
      algorithm: { type: "string", const: "nipals" }, predictors: continuousFields, responses: continuousFields,
      scaleX: {type:"boolean"}, scaleY: {type:"boolean"}, validation: validationSchema,
      components: { type: "object", oneOf: [
        objectSchema({ required: ["type", "count"], properties: { type: { type: "string", const: "fixed" }, count: { type: "integer", minimum: 1, maximum: 63 } }, additionalProperties: false }),
        objectSchema({ required: ["type", "maxCount"], properties: { type: { type: "string", const: "crossValidated" }, maxCount: { type: "integer", minimum: 1, maximum: 63 } }, additionalProperties: false }),
      ] },
    }, additionalProperties: false,
  });
  const plsPresentation = objectSchema({ required: ["schemaVersion", "layout"], properties: {
    schemaVersion: { type: "number", const: 1 }, layout: { type: "string", const: "partial-least-squares-v1" },
  }, additionalProperties: false });
  const discriminantDefinition = objectSchema({
    required: ["kind", "predictors", "group", "method", "priors", "validation"],
    properties: {
      kind: { type: "string", const: "discriminant" },
      predictors: continuousFields, validation: validationSchema, method: enumSchema(["lda","qda"]),
      group: objectSchema({required:["columnId","name","type"],properties:{columnId:stringSchema(),name:stringSchema(),type:enumSchema(["nominal","ordinal"])},additionalProperties:false}),
      priors: { type: "object", oneOf: [
        objectSchema({ required: ["type"], properties: { type: enumSchema(["equal","empirical"]) }, additionalProperties: false }),
        objectSchema({ required: ["type","probabilitiesByGroup"], properties: { type: { type:"string", const:"custom" },
          probabilitiesByGroup:{type:"object",additionalProperties:numberSchema({minimum:0,maximum:1})} }, additionalProperties: false }),
      ] },
    }, additionalProperties: false,
  });
  const discriminantPresentation = objectSchema({ required: ["schemaVersion", "layout"], properties: {
    schemaVersion: { type: "number", const: 1 }, layout: { type: "string", const: "discriminant-v1" },
  }, additionalProperties: false });
  const factorDefinition = objectSchema({
    required: ["kind", "variables", "extraction", "factorCount", "rotation"],
    properties: {
      kind: { type: "string", const: "factorAnalysis" },
      variables: arraySchema(objectSchema({ required: ["columnId", "name", "type"],
        properties: { columnId: stringSchema(), name: stringSchema(), type: { type: "string", const: "continuous" } },
        additionalProperties: false }), { minItems: 3, maxItems: 64 }),
      extraction: enumSchema(["maximumLikelihood", "principalAxis"]),
      rotation: enumSchema(["none", "varimax"]),
      factorCount: { type: "integer", minimum: 1, maximum: 53 },
    }, additionalProperties: false,
  });
  const factorPresentation = objectSchema({ required: ["schemaVersion", "layout"], properties: {
    schemaVersion: { type: "number", const: 1 }, layout: { type: "string", const: "factor-analysis-v1" },
  }, additionalProperties: false });
  const pcaDefinition = objectSchema({
    required: ["kind", "variables", "basis", "retention"],
    properties: {
      kind: { type: "string", const: "principalComponents" },
      variables: arraySchema(objectSchema({ required: ["columnId", "name", "type"],
        properties: { columnId: stringSchema(), name: stringSchema(), type: { type: "string", const: "continuous" } },
        additionalProperties: false }), { minItems: 2, maxItems: 64 }),
      basis: enumSchema(["correlation", "covariance"]),
      retention: { type: "object", oneOf: [
        objectSchema({ required: ["type", "count"], properties: { type: { type: "string", const: "count" }, count: { type: "integer", minimum: 1, maximum: 64 } }, additionalProperties: false }),
        objectSchema({ required: ["type", "percent"], properties: { type: { type: "string", const: "cumulativeVariance" }, percent: numberSchema({ minimum: 0, maximum: 100 }) }, additionalProperties: false }),
      ] },
    }, additionalProperties: false,
  });
  const pcaPresentation = objectSchema({ required: ["schemaVersion", "layout"], properties: {
    schemaVersion: { type: "number", const: 1 }, layout: { type: "string", const: "principal-components-v1" },
  }, additionalProperties: false });
  const correlationDefinition = objectSchema({
    required: ["kind", "variables", "method", "missingPolicy", "confidenceLevel", "pAdjustment"],
    properties: {
      kind: { type: "string", const: "multivariateCorrelation" },
      variables: arraySchema(objectSchema({ required: ["columnId", "name", "type"],
        properties: { columnId: stringSchema(), name: stringSchema(), type: { type: "string", const: "continuous" } },
        additionalProperties: false }), { minItems: 2, maxItems: 64 }),
      method: enumSchema(["pearson", "spearman", "kendall"]), missingPolicy: enumSchema(["pairwise", "listwise"]),
      confidenceLevel: numberSchema({ minimum: 0.5, maximum: 0.999 }), pAdjustment: enumSchema(["none", "holm"]),
    }, additionalProperties: false,
  });
  const correlationPresentation = objectSchema({ required: ["schemaVersion", "layout"], properties: {
    schemaVersion: { type: "number", const: 1 }, layout: { type: "string", const: "multivariate-correlation-v1" },
  }, additionalProperties: false });
  return {
    partialLeastSquares: {
      analysisKind: "partialLeastSquares", supportsGraphPresentation: false, supportsReportEmbedding: true,
      create: objectSchema({ required: ["analysisKind", "sourceDatasetId", "draft"], properties: {
        analysisKind: { type: "string", const: "partialLeastSquares" }, sourceDatasetId: stringSchema(),
        draft: objectSchema({ required: ["definition"], properties: { name: stringSchema(), definition: plsDefinition, presentation: plsPresentation }, additionalProperties: false }),
      }, additionalProperties: false }),
      update: objectSchema({ required: ["analysisId", "analysisKind", "expectedConfigRevision", "draft"], properties: {
        analysisId: stringSchema(), analysisKind: { type: "string", const: "partialLeastSquares" }, expectedConfigRevision: numberSchema(),
        draft: objectSchema({ required: ["definition"], properties: { definition: plsDefinition, presentation: plsPresentation }, additionalProperties: false }),
      }, additionalProperties: false }),
      run: objectSchema({ required: ["analysisId"], properties: { analysisId: stringSchema() }, additionalProperties: false }),
    },
    discriminant: {
      analysisKind: "discriminant", supportsGraphPresentation: false, supportsReportEmbedding: true,
      create: objectSchema({ required: ["analysisKind", "sourceDatasetId", "draft"], properties: {
        analysisKind: { type: "string", const: "discriminant" }, sourceDatasetId: stringSchema(),
        draft: objectSchema({ required: ["definition"], properties: { name: stringSchema(), definition: discriminantDefinition, presentation: discriminantPresentation }, additionalProperties: false }),
      }, additionalProperties: false }),
      update: objectSchema({ required: ["analysisId", "analysisKind", "expectedConfigRevision", "draft"], properties: {
        analysisId: stringSchema(), analysisKind: { type: "string", const: "discriminant" }, expectedConfigRevision: numberSchema(),
        draft: objectSchema({ required: ["definition"], properties: { definition: discriminantDefinition, presentation: discriminantPresentation }, additionalProperties: false }),
      }, additionalProperties: false }),
      run: objectSchema({ required: ["analysisId"], properties: { analysisId: stringSchema() }, additionalProperties: false }),
    },
    factorAnalysis: {
      analysisKind: "factorAnalysis", supportsGraphPresentation: false, supportsReportEmbedding: true,
      create: objectSchema({ required: ["analysisKind", "sourceDatasetId", "draft"], properties: {
        analysisKind: { type: "string", const: "factorAnalysis" }, sourceDatasetId: stringSchema(),
        draft: objectSchema({ required: ["definition"], properties: { name: stringSchema(), definition: factorDefinition, presentation: factorPresentation }, additionalProperties: false }),
      }, additionalProperties: false }),
      update: objectSchema({ required: ["analysisId", "analysisKind", "expectedConfigRevision", "draft"], properties: {
        analysisId: stringSchema(), analysisKind: { type: "string", const: "factorAnalysis" }, expectedConfigRevision: numberSchema(),
        draft: objectSchema({ required: ["definition"], properties: { definition: factorDefinition, presentation: factorPresentation }, additionalProperties: false }),
      }, additionalProperties: false }),
      run: objectSchema({ required: ["analysisId"], properties: { analysisId: stringSchema() }, additionalProperties: false }),
    },
    principalComponents: {
      analysisKind: "principalComponents", supportsGraphPresentation: false, supportsReportEmbedding: true,
      create: objectSchema({ required: ["analysisKind", "sourceDatasetId", "draft"], properties: {
        analysisKind: { type: "string", const: "principalComponents" }, sourceDatasetId: stringSchema(),
        draft: objectSchema({ required: ["definition"], properties: { name: stringSchema(), definition: pcaDefinition, presentation: pcaPresentation }, additionalProperties: false }),
      }, additionalProperties: false }),
      update: objectSchema({ required: ["analysisId", "analysisKind", "expectedConfigRevision", "draft"], properties: {
        analysisId: stringSchema(), analysisKind: { type: "string", const: "principalComponents" }, expectedConfigRevision: numberSchema(),
        draft: objectSchema({ required: ["definition"], properties: { definition: pcaDefinition, presentation: pcaPresentation }, additionalProperties: false }),
      }, additionalProperties: false }),
      run: objectSchema({ required: ["analysisId"], properties: { analysisId: stringSchema() }, additionalProperties: false }),
    },
    multivariateCorrelation: {
      analysisKind: "multivariateCorrelation", supportsGraphPresentation: false, supportsReportEmbedding: true,
      create: objectSchema({ required: ["analysisKind", "sourceDatasetId", "draft"], properties: {
        analysisKind: { type: "string", const: "multivariateCorrelation" }, sourceDatasetId: stringSchema(),
        draft: objectSchema({ required: ["definition"], properties: { name: stringSchema(), definition: correlationDefinition, presentation: correlationPresentation }, additionalProperties: false }),
      }, additionalProperties: false }),
      update: objectSchema({ required: ["analysisId", "analysisKind", "expectedConfigRevision", "draft"], properties: {
        analysisId: stringSchema(), analysisKind: { type: "string", const: "multivariateCorrelation" }, expectedConfigRevision: numberSchema(),
        draft: objectSchema({ required: ["definition"], properties: { definition: correlationDefinition, presentation: correlationPresentation }, additionalProperties: false }),
      }, additionalProperties: false }),
      run: objectSchema({ required: ["analysisId"], properties: { analysisId: stringSchema() }, additionalProperties: false }),
    },
    ocCurve: {
      analysisKind: "ocCurve", supportsGraphPresentation: false, supportsReportEmbedding: true,
      create: objectSchema({ required: ["analysisKind", "sourceDatasetId", "draft"], properties: {
        analysisKind: { type: "string", const: "ocCurve" }, sourceDatasetId: stringSchema(),
        draft: objectSchema({ required: ["definition"], properties: {
          name: stringSchema(), definition: ocDefinition, presentation: ocPresentation,
        }, additionalProperties: false }),
      }, additionalProperties: false }),
      update: objectSchema({ required: ["analysisId", "analysisKind", "expectedConfigRevision", "draft"], properties: {
        analysisId: stringSchema(), analysisKind: { type: "string", const: "ocCurve" }, expectedConfigRevision: numberSchema(),
        draft: objectSchema({ required: ["definition"], properties: {
          definition: ocDefinition, presentation: ocPresentation,
        }, additionalProperties: false }),
      }, additionalProperties: false }),
      run: objectSchema({ required: ["analysisId"], properties: { analysisId: stringSchema() }, additionalProperties: false }),
    },
    processScreening: {
      analysisKind: "processScreening", supportsGraphPresentation: false, supportsReportEmbedding: false,
      create: objectSchema({ required: ["analysisKind", "sourceDatasetId", "draft"], properties: {
        analysisKind: { type: "string", const: "processScreening" }, sourceDatasetId: stringSchema(),
        draft: objectSchema({ required: ["definition"], properties: { name: stringSchema(), definition: screeningDefinition, presentation: screeningPresentation }, additionalProperties: false }),
      }, additionalProperties: false }),
      update: objectSchema({ required: ["analysisId", "analysisKind", "expectedConfigRevision", "draft"], properties: {
        analysisId: stringSchema(), analysisKind: { type: "string", const: "processScreening" }, expectedConfigRevision: numberSchema(),
        draft: objectSchema({ required: ["definition"], properties: { definition: screeningDefinition, presentation: screeningPresentation }, additionalProperties: false }),
      }, additionalProperties: false }),
      run: objectSchema({ required: ["analysisId"], properties: { analysisId: stringSchema() }, additionalProperties: false }),
    },
    pareto: {
      analysisKind: "pareto", supportsGraphPresentation: false, supportsReportEmbedding: true,
      create: objectSchema({ required: ["analysisKind", "sourceDatasetId", "draft"], properties: {
        analysisKind: { type: "string", const: "pareto" }, sourceDatasetId: stringSchema(),
        draft: objectSchema({ required: ["definition"], properties: { name: stringSchema(), definition: paretoDefinition, presentation: paretoPresentation }, additionalProperties: false }),
      }, additionalProperties: false }),
      update: objectSchema({ required: ["analysisId", "analysisKind", "expectedConfigRevision", "draft"], properties: {
        analysisId: stringSchema(), analysisKind: { type: "string", const: "pareto" }, expectedConfigRevision: numberSchema(),
        draft: objectSchema({ required: ["definition"], properties: { definition: paretoDefinition, presentation: paretoPresentation }, additionalProperties: false }),
      }, additionalProperties: false }),
      run: objectSchema({ required: ["analysisId"], properties: { analysisId: stringSchema() }, additionalProperties: false }),
    },
    controlChart: {
      analysisKind: "controlChart", supportsGraphPresentation: false, supportsReportEmbedding: false,
      create: objectSchema({ required: ["analysisKind", "sourceDatasetId", "draft"], properties: {
        analysisKind: { type: "string", const: "controlChart" }, sourceDatasetId: stringSchema(),
        draft: objectSchema({ required: ["definition"], properties: { name: stringSchema(), definition: controlDefinition, presentation: controlPresentation }, additionalProperties: false }),
      }, additionalProperties: false }),
      update: objectSchema({ required: ["analysisId", "analysisKind", "expectedConfigRevision", "draft"], properties: {
        analysisId: stringSchema(), analysisKind: { type: "string", const: "controlChart" }, expectedConfigRevision: numberSchema(),
        draft: objectSchema({ required: ["definition"], properties: { definition: controlDefinition, presentation: controlPresentation }, additionalProperties: false }),
      }, additionalProperties: false }),
      run: objectSchema({ required: ["analysisId"], properties: { analysisId: stringSchema() }, additionalProperties: false }),
    },
    msa: {
      analysisKind:"msa",supportsGraphPresentation:false,supportsReportEmbedding:true,
      create:objectSchema({required:["analysisKind","sourceDatasetId","draft"],properties:{
        analysisKind:{type:"string",const:"msa"},sourceDatasetId:stringSchema(),
        draft:objectSchema({required:["definition"],properties:{name:stringSchema(),definition:msaDefinition,presentation:msaPresentation},additionalProperties:false}),
      },additionalProperties:false}),
      update:objectSchema({required:["analysisId","analysisKind","expectedConfigRevision","draft"],properties:{
        analysisId:stringSchema(),analysisKind:{type:"string",const:"msa"},expectedConfigRevision:numberSchema(),
        draft:objectSchema({required:["definition"],properties:{definition:msaDefinition,presentation:msaPresentation},additionalProperties:false}),
      },additionalProperties:false}),
      run:objectSchema({required:["analysisId"],properties:{analysisId:stringSchema()},additionalProperties:false}),
    },
    distribution: {
      analysisKind: "distribution",
      supportsGraphPresentation: true,
      supportsReportEmbedding: true,
      create: objectSchema({
        required: ["analysisKind", "sourceDatasetId", "draft"],
        properties: {
          analysisKind: { type: "string", const: "distribution" },
          sourceDatasetId: stringSchema(),
          draft: distributionDraftCreateSchema,
        },
        additionalProperties: false,
      }),
      update: objectSchema({
        required: ["analysisId", "analysisKind", "expectedConfigRevision", "draft"],
        properties: {
          analysisId: stringSchema(),
          analysisKind: { type: "string", const: "distribution" },
          expectedConfigRevision: numberSchema(),
          draft: distributionDraftUpdateSchema,
        },
        additionalProperties: false,
      }),
      run: objectSchema({
        required: ["analysisId"],
        properties: {
          analysisId: stringSchema(),
        },
        additionalProperties: false,
      }),
    },
    fitYByX: {
      analysisKind: "fitYByX",
      supportsGraphPresentation: true,
      supportsReportEmbedding: true,
      create: objectSchema({
        required: ["analysisKind", "sourceDatasetId", "draft"],
        properties: {
          analysisKind: { type: "string", const: "fitYByX" },
          sourceDatasetId: stringSchema(),
          draft: fitYByXDraftCreateSchema,
        },
        additionalProperties: false,
      }),
      update: objectSchema({
        required: ["analysisId", "analysisKind", "expectedConfigRevision", "draft"],
        properties: {
          analysisId: stringSchema(),
          analysisKind: { type: "string", const: "fitYByX" },
          expectedConfigRevision: numberSchema(),
          draft: fitYByXDraftUpdateSchema,
        },
        additionalProperties: false,
      }),
      run: objectSchema({
        required: ["analysisId"],
        properties: {
          analysisId: stringSchema(),
        },
        additionalProperties: false,
      }),
    },
    fitModel: {
      analysisKind: "fitModel",
      supportsGraphPresentation: false,
      supportsReportEmbedding: false,
      create: objectSchema({
        required: ["analysisKind", "sourceDatasetId", "draft"],
        properties: {
          analysisKind: { type: "string", const: "fitModel" },
          sourceDatasetId: stringSchema(),
          draft: fitModelDraftCreateSchema,
        },
        additionalProperties: false,
      }),
      update: objectSchema({
        required: ["analysisId", "analysisKind", "expectedConfigRevision", "draft"],
        properties: {
          analysisId: stringSchema(),
          analysisKind: { type: "string", const: "fitModel" },
          expectedConfigRevision: numberSchema(),
          draft: fitModelDraftUpdateSchema,
        },
        additionalProperties: false,
      }),
      run: objectSchema({
        required: ["analysisId"],
        properties: {
          analysisId: stringSchema(),
        },
        additionalProperties: false,
      }),
    },
    hypothesisTest: {
      analysisKind: "hypothesisTest",
      supportsGraphPresentation: false,
      supportsReportEmbedding: true,
      create: objectSchema({
        required: ["analysisKind", "sourceDatasetId", "draft"],
        properties: {
          analysisKind: { type: "string", const: "hypothesisTest" },
          sourceDatasetId: stringSchema(),
          draft: objectSchema({
            required: ["definition"],
            properties: {
              name: stringSchema(),
              definition: hypothesisDefinitionSchema,
            },
            additionalProperties: false,
          }),
        },
        additionalProperties: false,
      }),
      update: objectSchema({
        required: ["analysisId", "analysisKind", "expectedConfigRevision", "draft"],
        properties: {
          analysisId: stringSchema(),
          analysisKind: { type: "string", const: "hypothesisTest" },
          expectedConfigRevision: numberSchema(),
          draft: objectSchema({
            required: ["definition"],
            properties: {
              definition: hypothesisDefinitionSchema,
              presentation: hypothesisPresentationSchema,
            },
            additionalProperties: false,
          }),
        },
        additionalProperties: false,
      }),
      run: objectSchema({
        required: ["analysisId"],
        properties: {
          analysisId: stringSchema(),
        },
        additionalProperties: false,
      }),
    },
  } satisfies { [Kind in AnalysisKind]: AnalysisCommandSchema<Kind> };
})();

export const analysisCommandFixtures = {
  partialLeastSquares: {
    analysisKind: "partialLeastSquares",
    create: { analysisKind: "partialLeastSquares", sourceDatasetId: "dataset-1",
      draft: { definition: createPartialLeastSquaresDefinition([
        { columnId: "column-dim1", name: "DIM1", type: "continuous" },
        { columnId: "column-dim2", name: "DIM2", type: "continuous" },
      ]) } },
    update: (analysisId, expectedConfigRevision) => ({ analysisId, expectedConfigRevision, analysisKind: "partialLeastSquares",
      draft: { definition: { ...createPartialLeastSquaresDefinition([
        { columnId: "column-dim1", name: "DIM1", type: "continuous" },
        { columnId: "column-dim2", name: "DIM2", type: "continuous" },
      ]), scaleY: false } } }),
    run: (analysisId) => ({ analysisId }),
  },
  discriminant: {
    analysisKind: "discriminant",
    create: { analysisKind: "discriminant", sourceDatasetId: "dataset-1",
      draft: { definition: createDiscriminantDefinition([
        { columnId: "column-dim1", name: "DIM1", type: "continuous" },
        { columnId: "column-dim2", name: "DIM2", type: "nominal" },
      ]) } },
    update: (analysisId, expectedConfigRevision) => ({ analysisId, expectedConfigRevision, analysisKind: "discriminant",
      draft: { definition: { ...createDiscriminantDefinition([
        { columnId: "column-dim1", name: "DIM1", type: "continuous" },
        { columnId: "column-dim2", name: "DIM2", type: "nominal" },
      ]), method: "qda" } } }),
    run: (analysisId) => ({ analysisId }),
  },
  factorAnalysis: {
    analysisKind: "factorAnalysis",
    create: { analysisKind: "factorAnalysis", sourceDatasetId: "dataset-1",
      draft: { definition: createFactorAnalysisDefinition([
        { columnId: "column-dim3", name: "DIM3", type: "continuous" },
        { columnId: "column-dim1", name: "DIM1", type: "continuous" },
        { columnId: "column-dim2", name: "DIM2", type: "continuous" },
      ]) } },
    update: (analysisId, expectedConfigRevision) => ({ analysisId, expectedConfigRevision, analysisKind: "factorAnalysis",
      draft: { definition: { ...createFactorAnalysisDefinition([
        { columnId: "column-dim3", name: "DIM3", type: "continuous" },
        { columnId: "column-dim1", name: "DIM1", type: "continuous" },
        { columnId: "column-dim2", name: "DIM2", type: "continuous" },
      ]), extraction: "principalAxis" } } }),
    run: (analysisId) => ({ analysisId }),
  },
  principalComponents: {
    analysisKind: "principalComponents",
    create: { analysisKind: "principalComponents", sourceDatasetId: "dataset-1",
      draft: { definition: createPrincipalComponentsDefinition([
        { columnId: "column-dim1", name: "DIM1", type: "continuous" },
        { columnId: "column-dim2", name: "DIM2", type: "continuous" },
      ]) } },
    update: (analysisId, expectedConfigRevision) => ({ analysisId, expectedConfigRevision, analysisKind: "principalComponents",
      draft: { definition: { ...createPrincipalComponentsDefinition([
        { columnId: "column-dim1", name: "DIM1", type: "continuous" },
        { columnId: "column-dim2", name: "DIM2", type: "continuous" },
      ]), basis: "covariance" } } }),
    run: (analysisId) => ({ analysisId }),
  },
  multivariateCorrelation: {
    analysisKind: "multivariateCorrelation",
    create: { analysisKind: "multivariateCorrelation", sourceDatasetId: "dataset-1",
      draft: { definition: createMultivariateCorrelationDefinition([
        { columnId: "column-dim1", name: "DIM1", type: "continuous" },
        { columnId: "column-dim2", name: "DIM2", type: "continuous" },
      ]) } },
    update: (analysisId, expectedConfigRevision) => ({ analysisId, expectedConfigRevision, analysisKind: "multivariateCorrelation",
      draft: { definition: { ...createMultivariateCorrelationDefinition([
        { columnId: "column-dim1", name: "DIM1", type: "continuous" },
        { columnId: "column-dim2", name: "DIM2", type: "continuous" },
      ]), method: "spearman" } } }),
    run: (analysisId) => ({ analysisId }),
  },
  ocCurve: {
    analysisKind: "ocCurve",
    create: { analysisKind: "ocCurve", sourceDatasetId: "dataset-1", draft: { definition: createOcCurveDefinition() } },
    update: (analysisId, expectedConfigRevision) => ({ analysisId, expectedConfigRevision, analysisKind: "ocCurve",
      draft: { definition: { ...createOcCurveDefinition(), plotRange: { lowerPercent: 0, upperPercent: 20 } } } }),
    run: (analysisId) => ({ analysisId }),
  },
  processScreening: {
    analysisKind: "processScreening",
    create: { analysisKind: "processScreening", sourceDatasetId: "dataset-1",
      draft: { definition: createProcessScreeningDefinition([{ name: "DIM1", type: "continuous" }]) } },
    update: (analysisId, expectedConfigRevision) => ({ analysisId, expectedConfigRevision, analysisKind: "processScreening",
      draft: { definition: createProcessScreeningDefinition([{ name: "DIM2", type: "continuous" }]) } }),
    run: (analysisId) => ({ analysisId }),
  },
  pareto: {
    analysisKind: "pareto",
    create: { analysisKind: "pareto", sourceDatasetId: "dataset-1",
      draft: { definition: createParetoDefinition({ name: "Defect", type: "nominal" }) } },
    update: (analysisId, expectedConfigRevision) => ({ analysisId, expectedConfigRevision, analysisKind: "pareto",
      draft: { definition: { ...createParetoDefinition({ name: "Defect", type: "nominal" }), frequency: { name: "Count", type: "continuous" } } } }),
    run: (analysisId) => ({ analysisId }),
  },
  controlChart: {
    analysisKind: "controlChart",
    create: { analysisKind: "controlChart", sourceDatasetId: "dataset-1", draft: { definition: createControlChartDefinition({ name: "DIM1", type: "continuous" }) } },
    update: (analysisId, expectedConfigRevision) => ({ analysisId, expectedConfigRevision, analysisKind: "controlChart",
      draft: { definition: { ...createControlChartDefinition({ name: "DIM1", type: "continuous" }), chartType: "run" } } }),
    run: (analysisId) => ({ analysisId }),
  },
  msa: {
    analysisKind:"msa",
    create:{analysisKind:"msa",sourceDatasetId:"dataset-1",draft:{definition:{
      ...createMsaDefinition({name:"DIM1",type:"continuous"}),study:"typeI",settings:{
        ...createMsaDefinition({name:"DIM1",type:"continuous"}).settings,referenceValue:10,
      },
    }}},
    update:(analysisId,expectedConfigRevision)=>({analysisId,expectedConfigRevision,analysisKind:"msa",draft:{definition:{
      ...createMsaDefinition({name:"DIM1",type:"continuous"}),study:"typeI",settings:{
        ...createMsaDefinition({name:"DIM1",type:"continuous"}).settings,referenceValue:10,tolerance:2,
      },
    }}}),
    run:(analysisId)=>({analysisId}),
  },
  distribution: {
    analysisKind: "distribution",
    create: {
      analysisKind: "distribution",
      sourceDatasetId: "dataset-1",
      draft: {
        responses: [{ name: "DIM1", type: "continuous" }],
        weight: null,
        frequency: null,
        by: [],
        nestedSubgroup: null,
        analysis: {
          confidenceLevel: 0.95,
          specLimits: {},
          fitAll: false,
          fitDistributions: ["normal"],
        },
        graphs: {
          overview: createDefaultFitYByXGraphConfig({
            response: { name: "DIM1", type: "continuous" },
            factor: { name: "DIM1", type: "continuous" },
          }),
          boxPlot: createDefaultFitYByXGraphConfig({
            response: { name: "DIM1", type: "continuous" },
            factor: { name: "DIM1", type: "continuous" },
          }),
          ecdf: createDefaultFitYByXGraphConfig({
            response: { name: "DIM1", type: "continuous" },
            factor: { name: "DIM1", type: "continuous" },
          }),
          normalQuantile: createDefaultFitYByXGraphConfig({
            response: { name: "DIM1", type: "continuous" },
            factor: { name: "DIM1", type: "continuous" },
          }),
        },
      },
    },
    update: (analysisId, expectedConfigRevision) => ({
      analysisId,
      analysisKind: "distribution",
      expectedConfigRevision,
      draft: {
        responses: [{ name: "DIM2", type: "continuous" }],
        weight: null,
        frequency: null,
        by: [],
        nestedSubgroup: null,
        analysis: {
          confidenceLevel: 0.9,
          specLimits: {},
          fitAll: false,
          fitDistributions: ["normal"],
        },
        graphs: {
          overview: createDefaultFitYByXGraphConfig({
            response: { name: "DIM2", type: "continuous" },
            factor: { name: "DIM2", type: "continuous" },
          }),
          boxPlot: createDefaultFitYByXGraphConfig({
            response: { name: "DIM2", type: "continuous" },
            factor: { name: "DIM2", type: "continuous" },
          }),
          ecdf: createDefaultFitYByXGraphConfig({
            response: { name: "DIM2", type: "continuous" },
            factor: { name: "DIM2", type: "continuous" },
          }),
          normalQuantile: createDefaultFitYByXGraphConfig({
            response: { name: "DIM2", type: "continuous" },
            factor: { name: "DIM2", type: "continuous" },
          }),
        },
      },
    }),
    run: (analysisId) => ({ analysisId }),
  },
  fitYByX: {
    analysisKind: "fitYByX",
    create: {
      analysisKind: "fitYByX",
      sourceDatasetId: "dataset-1",
      draft: {
        response: { name: "Strength", type: "continuous" },
        factor: { name: "Site", type: "nominal" },
        confidenceLevel: 0.95,
      },
    },
    update: (analysisId, expectedConfigRevision) => ({
      analysisId,
      analysisKind: "fitYByX",
      expectedConfigRevision,
      draft: {
        response: { name: "Strength", type: "continuous" },
        factor: { name: "Temperature", type: "continuous" },
        confidenceLevel: 0.9,
      },
    }),
    run: (analysisId) => ({ analysisId }),
  },
  fitModel: {
    analysisKind: "fitModel",
    create: {
      analysisKind: "fitModel",
      sourceDatasetId: "dataset-1",
      draft: {
        response: { name: "Strength", type: "continuous" },
        construct: { kind: "responseSurface" },
        terms: [
          { kind: "main", columnNames: ["Temperature"] },
          { kind: "power", columnNames: ["Temperature"], exponent: 2 },
        ],
        centeringMethod: "mean",
        confidenceLevel: 0.95,
      },
    },
    update: (analysisId, expectedConfigRevision) => ({
      analysisId,
      analysisKind: "fitModel",
      expectedConfigRevision,
      draft: {
        response: { name: "Strength", type: "continuous" },
        construct: { kind: "manual" },
        terms: [{ kind: "main", columnNames: ["Pressure"] }],
        centeringMethod: "none",
        confidenceLevel: 0.9,
      },
    }),
    run: (analysisId) => ({ analysisId }),
  },
  hypothesisTest: {
    analysisKind: "hypothesisTest",
    create: {
      analysisKind: "hypothesisTest",
      sourceDatasetId: "dataset-1",
      draft: {
        definition: {
          kind: "hypothesisTest",
          roles: {
            layout: "long",
            response: { name: "Strength", type: "continuous" },
            condition: { name: "Site", type: "nominal" },
            subject: null,
          },
          studyDesign: "independent",
          selectionMode: "automatic",
          manualSelection: null,
          alternative: "twoSided",
          alpha: 0.05,
          confidenceLevel: 0.95,
          levelOrder: [],
          referenceLevel: null,
          postHoc: "automatic",
          selectorVersion: "1",
        },
      },
    },
    update: (analysisId, expectedConfigRevision) => ({
      analysisId,
      analysisKind: "hypothesisTest",
      expectedConfigRevision,
      draft: {
        definition: {
          kind: "hypothesisTest",
          roles: {
            layout: "long",
            response: { name: "Strength", type: "continuous" },
            condition: { name: "Site", type: "nominal" },
            subject: null,
          },
          studyDesign: "independent",
          selectionMode: "manual",
          manualSelection: { methodId: "studentTwoSampleT", reason: null },
          alternative: "twoSided",
          alpha: 0.05,
          confidenceLevel: 0.9,
          levelOrder: ["A", "B"],
          referenceLevel: "A",
          postHoc: "off",
          selectorVersion: "1",
        },
      },
    }),
    run: (analysisId) => ({ analysisId }),
  },
} satisfies { [Kind in AnalysisKind]: AnalysisCommandFixture<Kind> };

export function createAnalysisCommandHandlers(
  dependencies: Partial<AnalysisCommandDependencies> = {},
) {
  const resolvedDependencies: AnalysisCommandDependencies = {
    listDatasets: () => useDataStore.getState().datasets,
    listAnalyses: () => useAnalysisStore.getState().items,
    createAnalysisId: () => (
      typeof crypto !== "undefined" && "randomUUID" in crypto
        ? crypto.randomUUID()
        : `analysis-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`
    ),
    createNowIso: () => new Date().toISOString(),
    getColumns: (datasetId) => dataService.getColumns(datasetId),
    getColumnDisplayProps: (datasetId) => dataService.getColumnDisplayProps(datasetId),
    addAnalysis: (analysis) => useAnalysisStore.getState().addAnalysis(analysis),
    updateAnalysis: (id, patch) => useAnalysisStore.getState().updateAnalysis(id, patch),
    activateAnalysis: (analysisId) => {
      useWorkspaceSelectionStore.getState().load(selectWorkspaceDocument("analysis", analysisId));
      useDataStore.getState().setActiveDataset(null);
    },
    markDirty: () => useProjectStore.getState().markDirty(),
    recordAction: (description) => useHistoryStore.getState().record(description),
    getCurrentAnalysis: (analysisId) => useAnalysisStore.getState().items.find((item) => item.id === analysisId) ?? null,
    getCurrentDataset: (datasetId) => useDataStore.getState().datasets.find((item) => item.id === datasetId) ?? null,
    executionRuntime: {
      getDatasetGeneration: (datasetId) => dataService.getDatasetGeneration(datasetId),
      getCurrentAnalysis: () => null,
      getCurrentDataset: () => null,
    },
    ...dependencies,
  };

  async function create(
    input: AnalysisCreateInput,
    controls?: { beginCommit?: () => void },
  ): Promise<AnalysisCommandResult> {
    assertRegisteredAnalysisKind(input.analysisKind);
    const dataset = resolveDataset(resolvedDependencies, input.sourceDatasetId);
    const name = resolveAnalysisName(
      input.analysisKind,
      input.draft.name,
      resolvedDependencies.listAnalyses(),
    );
    const createdAt = resolvedDependencies.createNowIso();
    const item = await analysisCreateAdapters[input.analysisKind].create(input as never, {
      analysisId: resolvedDependencies.createAnalysisId(),
      name,
      sourceDatasetId: dataset.id,
      createdAt,
      getColumns: resolvedDependencies.getColumns,
      getColumnDisplayProps: resolvedDependencies.getColumnDisplayProps,
    });
    const source = dataset.name;

    controls?.beginCommit?.();
    resolvedDependencies.addAnalysis(item);
    resolvedDependencies.activateAnalysis(item.id);
    resolvedDependencies.markDirty();
    resolvedDependencies.recordAction(creationHistoryMessage(item.analysisKind, item.name, source));

    return { item };
  }

  function update(
    input: AnalysisUpdateInput,
    controls?: { beginCommit?: () => void },
  ): { changed: boolean; data: AnalysisCommandResult } {
    const current = normalizePersistedAnalysisDocument(resolveAnalysis(resolvedDependencies, input.analysisId));
    assertRegisteredAnalysisKind(input.analysisKind);
    if (current.analysisKind !== input.analysisKind) {
      throw new CommandExecutionError("invalid_input", "analysisKind must match the persisted document");
    }
    if (current.configRevision !== input.expectedConfigRevision) {
      throw new CommandExecutionError("revision_conflict", "Analysis config revision does not match expected revision", false, {
        id: input.analysisId,
        expected: input.expectedConfigRevision,
        actual: current.configRevision,
      });
    }

    const next = normalizePersistedAnalysisDocument(
      analysisUpdateValidators[input.analysisKind].buildNext(
        current as never,
        input as never,
        resolvedDependencies.createNowIso(),
      ) as AnalysisDocument,
    );
    const patch = createAnalysisPatch(current, next);
    if (!hasAnalysisPatchChanges(patch)) {
      return { changed: false, data: { item: current } };
    }

    controls?.beginCommit?.();
    resolvedDependencies.updateAnalysis(current.id, patch);
    resolvedDependencies.markDirty();
    resolvedDependencies.recordAction(updateHistoryMessage(next.name));

    return { changed: true, data: { item: next } };
  }

  async function run(
    input: AnalysisRunInput,
    controls?: { signal?: AbortSignal },
  ): Promise<AnalysisRunResult> {
    const item = normalizePersistedAnalysisDocument(resolveAnalysis(resolvedDependencies, input.analysisId));
    const dataset = resolveDataset(resolvedDependencies, item.source.datasetId);
    const state = (await executeAnalysisWithFence(item, dataset, {
      ...resolvedDependencies.executionRuntime,
      signal: controls?.signal,
      getCurrentAnalysis: () => resolvedDependencies.getCurrentAnalysis(item.id),
      getCurrentDataset: () => resolvedDependencies.getCurrentDataset(dataset.id),
    })).state;
    return { item, definition: clone(item.definition), dataset, state };
  }

  return { create, update, run,
    shiftProfile:(input:Parameters<typeof runMsaEmpShiftCommand>[0],controls?:{signal?:AbortSignal})=>
      runMsaEmpShiftCommand(input,{...resolvedDependencies,runAnalysis:run},controls?.signal),
  };
}