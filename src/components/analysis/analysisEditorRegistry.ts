import type { AnalysisSummaryEntry } from "@/components/analysis/presentation";
import {
  createDistributionAnalysisPatch,
  createFitModelAnalysisPatch,
  createFitYByXAnalysisPatch,
  createHypothesisTestAnalysisPatch,
  describeDistributionAnalysis,
  describeFitModelAnalysis,
  describeFitYByXAnalysis,
  describeHypothesisTestAnalysis,
  toFitModelEditorItem,
  toDistributionEditorItem,
  toFitYByXEditorItem,
  toHypothesisTestEditorItem,
} from "@/components/analysis/adapters";
import type {
  FitModelAnalysisEditorItem,
  FitYByXAnalysisEditorItem,
  HypothesisTestAnalysisEditorItem,
} from "@/components/analysis/adapters";
import type { AnalysisDocumentByKind, AnalysisDocumentPatch, AnalysisKind } from "@/types/analysis";
import type { DatasetMeta } from "@/types/data";
import type { DistributionItem } from "@/types/distribution";
import { toMsaEditor, patchMsaDocument, type MsaEditorItem } from "./adapters/msaAnalysisAdapter";
import { toControlChartEditor, patchControlChartDocument, type ControlChartEditorItem } from "./adapters/controlChartAnalysisAdapter";
import { toParetoEditor, patchParetoDocument, type ParetoEditorItem } from "./adapters/paretoAnalysisAdapter";
import { toProcessScreeningEditor, patchProcessScreeningDocument, type ProcessScreeningEditorItem } from "./adapters/processScreeningAnalysisAdapter";
import { toOcCurveEditor, patchOcCurveDocument, type OcCurveEditorItem } from "./adapters/ocCurveAnalysisAdapter";
import { toPartialLeastSquaresEditor, patchPartialLeastSquaresDocument, type PartialLeastSquaresEditorItem } from "./adapters/partialLeastSquaresAnalysisAdapter";
import { toDiscriminantEditor, patchDiscriminantDocument, type DiscriminantEditorItem } from "./adapters/discriminantAnalysisAdapter";
import { toFactorAnalysisEditor, patchFactorAnalysisDocument, type FactorAnalysisEditorItem } from "./adapters/factorAnalysisAdapter";
import { toPrincipalComponentsEditor, patchPrincipalComponentsDocument, type PrincipalComponentsEditorItem } from "./adapters/principalComponentsAnalysisAdapter";
import { toMultivariateCorrelationEditor, patchMultivariateCorrelationDocument, type MultivariateCorrelationEditorItem } from "./adapters/multivariateCorrelationAnalysisAdapter";

type Translate = (key: string, values?: Record<string, unknown>) => string;

export type AnalysisEditorItemByKind = {
  partialLeastSquares: PartialLeastSquaresEditorItem;
  discriminant: DiscriminantEditorItem;
  factorAnalysis: FactorAnalysisEditorItem;
  principalComponents: PrincipalComponentsEditorItem;
  multivariateCorrelation: MultivariateCorrelationEditorItem;
  ocCurve: OcCurveEditorItem;
  processScreening: ProcessScreeningEditorItem;
  pareto: ParetoEditorItem;
  controlChart: ControlChartEditorItem;
  msa: MsaEditorItem;
  distribution: DistributionItem;
  fitYByX: FitYByXAnalysisEditorItem;
  fitModel: FitModelAnalysisEditorItem;
  hypothesisTest: HypothesisTestAnalysisEditorItem;
};

interface AnalysisEditorPolicy<Kind extends AnalysisKind> {
  describe: (
    document: AnalysisDocumentByKind[Kind],
    dataset: DatasetMeta | null,
    translate: Translate,
  ) => AnalysisSummaryEntry[];
  toEditor: (document: AnalysisDocumentByKind[Kind]) => AnalysisEditorItemByKind[Kind];
  createPatch: (
    document: AnalysisDocumentByKind[Kind],
    submitted: AnalysisEditorItemByKind[Kind],
    updatedAt: string,
  ) => AnalysisDocumentPatch;
}

export const analysisEditorRegistry = {
  partialLeastSquares: {
    describe: (document, _dataset, t) => [
      { key: "predictors", label: t("multivariate.pls.predictors"), value: document.definition.predictors.map(f => f.name).join(", ") },
      { key: "responses", label: t("multivariate.pls.responses"), value: document.definition.responses.map(f => f.name).join(", ") },
    ],
    toEditor: toPartialLeastSquaresEditor,
    createPatch: patchPartialLeastSquaresDocument,
  },
  discriminant: {
    describe: (document, _dataset, t) => [
      { key: "group", label: t("multivariate.discriminant.group"), value: document.definition.group.name },
      { key: "predictors", label: t("multivariate.pls.predictors"), value: document.definition.predictors.map(f => f.name).join(", ") },
    ],
    toEditor: toDiscriminantEditor,
    createPatch: patchDiscriminantDocument,
  },
  factorAnalysis: {
    describe: (document, _dataset, t) => [
      { key: "variables", label: t("multivariate.variables"), value: document.definition.variables.map((f) => f.name).join(", ") },
      { key: "extraction", label: t("multivariate.factor.extraction"), value: t(`multivariate.factor.${document.definition.extraction}`) },
      { key: "count", label: t("multivariate.factor.count"), value: String(document.definition.factorCount) },
    ],
    toEditor: toFactorAnalysisEditor,
    createPatch: patchFactorAnalysisDocument,
  },
  principalComponents: {
    describe: (document, _dataset, t) => [
      { key: "variables", label: t("multivariate.variables"), value: document.definition.variables.map((f) => f.name).join(", ") },
      { key: "basis", label: t("multivariate.pca.basis"), value: t(`multivariate.pca.${document.definition.basis}`) },
    ],
    toEditor: toPrincipalComponentsEditor,
    createPatch: patchPrincipalComponentsDocument,
  },
  multivariateCorrelation: {
    describe: (document, _dataset, t) => [
      { key: "variables", label: t("multivariate.variables"), value: document.definition.variables.map((f) => f.name).join(", ") },
      { key: "method", label: t("multivariate.method"), value: t(`multivariate.correlation.methods.${document.definition.method}`) },
      { key: "missing", label: t("multivariate.missing"), value: t(`multivariate.correlation.${document.definition.missingPolicy}`) },
    ],
    toEditor: toMultivariateCorrelationEditor,
    createPatch: patchMultivariateCorrelationDocument,
  },
  ocCurve: {
    describe: (document, _dataset, t) => [
      { key: "model", label: t("ocCurve.model"), value: t(`ocCurve.models.${document.definition.model.type}`) },
      { key: "context", label: t("ocCurve.title"), value: t("ocCurve.context") },
    ],
    toEditor: toOcCurveEditor,
    createPatch: patchOcCurveDocument,
  },
  processScreening: {
    describe: (document, _dataset, t) => [
      { key: "responses", label: t("processScreening.responses"), value: document.definition.responses.map((f) => f.name).join(", ") },
      { key: "order", label: t("controlChart.order"), value: document.definition.order?.name ?? t("processScreening.rowOrder") },
      { key: "baseline", label: t("processScreening.baseline"), value: t("processScreening.phaseI") },
    ],
    toEditor: toProcessScreeningEditor,
    createPatch: patchProcessScreeningDocument,
  },
  pareto: {
    describe: (document, _dataset, t) => [
      { key: "category", label: t("pareto.category"), value: document.definition.category.name },
      { key: "frequency", label: t("pareto.frequency"), value: document.definition.frequency?.name ?? t("pareto.countRows") },
    ],
    toEditor: toParetoEditor,
    createPatch: patchParetoDocument,
  },
  controlChart: {
    describe: (document, _dataset, t) => [
      { key: "chartType", label: t("controlChart.chartType"), value: t(`controlChart.types.${document.definition.chartType}`) },
      { key: "response", label: t("controlChart.response"), value: document.definition.response.name },
      ...(document.definition.memory ? [
        { key: "historicalBaseline", label: t("controlChart.historicalBaseline"),
          value: `${t("controlChart.targetMean")}: ${document.definition.memory.targetMean}; ${t("controlChart.historicalSigma")}: ${document.definition.memory.sigma}` },
        { key: "memorySettings", label: t("controlChart.settings"), value: document.definition.memory.method === "ewma"
          ? `${t("controlChart.lambda")}: ${document.definition.memory.lambda}; ${t("controlChart.limitMultiplier")}: ${document.definition.memory.limitMultiplier}`
          : `${t("controlChart.referenceValue")}: ${document.definition.memory.referenceValue}; ${t("controlChart.decisionInterval")}: ${document.definition.memory.decisionInterval}` },
      ] : []),
    ],
    toEditor: toControlChartEditor,
    createPatch: patchControlChartDocument,
  },
  msa: {
    describe: (document, _dataset, t) => [
      { key: "study", label: t(document.definition.settings.method ? "msa.methodLabel" : "msa.studyLabel"),
        value: t(document.definition.settings.method ? `msa.methods.${document.definition.settings.method}` : `msa.studies.${document.definition.study}`) },
      { key: "response", label: t("msa.roles.response"), value: document.definition.roles.response.name },
    ],
    toEditor: toMsaEditor,
    createPatch: patchMsaDocument,
  },
  distribution: {
    describe: describeDistributionAnalysis,
    toEditor: toDistributionEditorItem,
    createPatch: createDistributionAnalysisPatch,
  },
  fitYByX: {
    describe: describeFitYByXAnalysis,
    toEditor: toFitYByXEditorItem,
    createPatch: createFitYByXAnalysisPatch,
  },
  fitModel: {
    describe: describeFitModelAnalysis,
    toEditor: toFitModelEditorItem,
    createPatch: createFitModelAnalysisPatch,
  },
  hypothesisTest: {
    describe: describeHypothesisTestAnalysis,
    toEditor: toHypothesisTestEditorItem,
    createPatch: createHypothesisTestAnalysisPatch,
  },
} satisfies { [Kind in AnalysisKind]: AnalysisEditorPolicy<Kind> | null };

export function describeAnalysisDocument(
  document: AnalysisDocumentByKind["partialLeastSquares"], dataset: DatasetMeta | null, translate: Translate,
): AnalysisSummaryEntry[];
export function describeAnalysisDocument(
  document: AnalysisDocumentByKind["discriminant"], dataset: DatasetMeta | null, translate: Translate,
): AnalysisSummaryEntry[];
export function describeAnalysisDocument(
  document: AnalysisDocumentByKind["factorAnalysis"], dataset: DatasetMeta | null, translate: Translate,
): AnalysisSummaryEntry[];
export function describeAnalysisDocument(
  document: AnalysisDocumentByKind["principalComponents"], dataset: DatasetMeta | null, translate: Translate,
): AnalysisSummaryEntry[];
export function describeAnalysisDocument(
  document: AnalysisDocumentByKind["multivariateCorrelation"], dataset: DatasetMeta | null, translate: Translate,
): AnalysisSummaryEntry[];
export function describeAnalysisDocument(
  document: AnalysisDocumentByKind["ocCurve"], dataset: DatasetMeta | null, translate: Translate,
): AnalysisSummaryEntry[];
export function describeAnalysisDocument(
  document: AnalysisDocumentByKind["processScreening"], dataset: DatasetMeta | null, translate: Translate,
): AnalysisSummaryEntry[];
export function describeAnalysisDocument(
  document: AnalysisDocumentByKind["pareto"], dataset: DatasetMeta | null, translate: Translate,
): AnalysisSummaryEntry[];
export function describeAnalysisDocument(
  document: AnalysisDocumentByKind["controlChart"], dataset: DatasetMeta | null, translate: Translate,
): AnalysisSummaryEntry[];
export function describeAnalysisDocument(
  document: AnalysisDocumentByKind["msa"], dataset: DatasetMeta | null, translate: Translate,
): AnalysisSummaryEntry[];
export function describeAnalysisDocument(
  document: AnalysisDocumentByKind["hypothesisTest"],
  dataset: DatasetMeta | null,
  translate: Translate,
): AnalysisSummaryEntry[];
export function describeAnalysisDocument(
  document: AnalysisDocumentByKind["fitYByX"],
  dataset: DatasetMeta | null,
  translate: Translate,
): AnalysisSummaryEntry[];
export function describeAnalysisDocument(
  document: AnalysisDocumentByKind["fitModel"],
  dataset: DatasetMeta | null,
  translate: Translate,
): AnalysisSummaryEntry[];
export function describeAnalysisDocument(
  document: AnalysisDocumentByKind["distribution"],
  dataset: DatasetMeta | null,
  translate: Translate,
): AnalysisSummaryEntry[];
export function describeAnalysisDocument(
  document: AnalysisDocumentByKind[AnalysisKind],
  dataset: DatasetMeta | null,
  translate: Translate,
): AnalysisSummaryEntry[] {
  if (document.analysisKind === "partialLeastSquares") return analysisEditorRegistry.partialLeastSquares.describe(document, dataset, translate);
  if (document.analysisKind === "discriminant") return analysisEditorRegistry.discriminant.describe(document, dataset, translate);
  if (document.analysisKind === "factorAnalysis") return analysisEditorRegistry.factorAnalysis.describe(document, dataset, translate);
  if (document.analysisKind === "principalComponents") return analysisEditorRegistry.principalComponents.describe(document, dataset, translate);
  if (document.analysisKind === "multivariateCorrelation") return analysisEditorRegistry.multivariateCorrelation.describe(document, dataset, translate);
  if (document.analysisKind === "ocCurve") return analysisEditorRegistry.ocCurve.describe(document, dataset, translate);
  if (document.analysisKind === "processScreening") return analysisEditorRegistry.processScreening.describe(document, dataset, translate);
  if (document.analysisKind === "pareto") return analysisEditorRegistry.pareto.describe(document, dataset, translate);
  if (document.analysisKind === "controlChart") return analysisEditorRegistry.controlChart.describe(document, dataset, translate);
  if (document.analysisKind === "msa") return analysisEditorRegistry.msa.describe(document, dataset, translate);
  if (document.analysisKind === "distribution") {
    return analysisEditorRegistry.distribution.describe(document, dataset, translate);
  }
  if (document.analysisKind === "fitYByX") {
    return analysisEditorRegistry.fitYByX.describe(document, dataset, translate);
  }
  if (document.analysisKind === "fitModel") {
    return analysisEditorRegistry.fitModel.describe(document, dataset, translate);
  }
  return analysisEditorRegistry.hypothesisTest.describe(document, dataset, translate);
}

export function toAnalysisEditorItem(document: AnalysisDocumentByKind["partialLeastSquares"]): PartialLeastSquaresEditorItem;
export function toAnalysisEditorItem(document: AnalysisDocumentByKind["discriminant"]): DiscriminantEditorItem;
export function toAnalysisEditorItem(document: AnalysisDocumentByKind["factorAnalysis"]): FactorAnalysisEditorItem;
export function toAnalysisEditorItem(document: AnalysisDocumentByKind["principalComponents"]): PrincipalComponentsEditorItem;
export function toAnalysisEditorItem(document: AnalysisDocumentByKind["multivariateCorrelation"]): MultivariateCorrelationEditorItem;
export function toAnalysisEditorItem(document: AnalysisDocumentByKind["ocCurve"]): OcCurveEditorItem;
export function toAnalysisEditorItem(document: AnalysisDocumentByKind["processScreening"]): ProcessScreeningEditorItem;
export function toAnalysisEditorItem(document: AnalysisDocumentByKind["pareto"]): ParetoEditorItem;
export function toAnalysisEditorItem(document: AnalysisDocumentByKind["controlChart"]): ControlChartEditorItem;
export function toAnalysisEditorItem(document: AnalysisDocumentByKind["msa"]): MsaEditorItem;
export function toAnalysisEditorItem(
  document: AnalysisDocumentByKind["hypothesisTest"],
): HypothesisTestAnalysisEditorItem;
export function toAnalysisEditorItem(
  document: AnalysisDocumentByKind["fitYByX"],
): FitYByXAnalysisEditorItem;
export function toAnalysisEditorItem(
  document: AnalysisDocumentByKind["fitModel"],
): FitModelAnalysisEditorItem;
export function toAnalysisEditorItem(
  document: AnalysisDocumentByKind["distribution"],
): DistributionItem;
export function toAnalysisEditorItem(
  document: AnalysisDocumentByKind[AnalysisKind],
): AnalysisEditorItemByKind[AnalysisKind] {
  if (document.analysisKind === "partialLeastSquares") return analysisEditorRegistry.partialLeastSquares.toEditor(document);
  if (document.analysisKind === "discriminant") return analysisEditorRegistry.discriminant.toEditor(document);
  if (document.analysisKind === "factorAnalysis") return analysisEditorRegistry.factorAnalysis.toEditor(document);
  if (document.analysisKind === "principalComponents") return analysisEditorRegistry.principalComponents.toEditor(document);
  if (document.analysisKind === "multivariateCorrelation") return analysisEditorRegistry.multivariateCorrelation.toEditor(document);
  if (document.analysisKind === "ocCurve") return analysisEditorRegistry.ocCurve.toEditor(document);
  if (document.analysisKind === "processScreening") return analysisEditorRegistry.processScreening.toEditor(document);
  if (document.analysisKind === "pareto") return analysisEditorRegistry.pareto.toEditor(document);
  if (document.analysisKind === "controlChart") return analysisEditorRegistry.controlChart.toEditor(document);
  if (document.analysisKind === "msa") return analysisEditorRegistry.msa.toEditor(document);
  if (document.analysisKind === "distribution") {
    return analysisEditorRegistry.distribution.toEditor(document);
  }
  if (document.analysisKind === "fitYByX") {
    return analysisEditorRegistry.fitYByX.toEditor(document);
  }
  if (document.analysisKind === "fitModel") {
    return analysisEditorRegistry.fitModel.toEditor(document);
  }
  return analysisEditorRegistry.hypothesisTest.toEditor(document);
}

export function createAnalysisEditorPatch(document: AnalysisDocumentByKind["partialLeastSquares"], submitted: PartialLeastSquaresEditorItem, updatedAt: string): AnalysisDocumentPatch;
export function createAnalysisEditorPatch(document: AnalysisDocumentByKind["discriminant"], submitted: DiscriminantEditorItem, updatedAt: string): AnalysisDocumentPatch;
export function createAnalysisEditorPatch(document: AnalysisDocumentByKind["factorAnalysis"], submitted: FactorAnalysisEditorItem, updatedAt: string): AnalysisDocumentPatch;
export function createAnalysisEditorPatch(document: AnalysisDocumentByKind["principalComponents"], submitted: PrincipalComponentsEditorItem, updatedAt: string): AnalysisDocumentPatch;
export function createAnalysisEditorPatch(document: AnalysisDocumentByKind["multivariateCorrelation"], submitted: MultivariateCorrelationEditorItem, updatedAt: string): AnalysisDocumentPatch;
export function createAnalysisEditorPatch(document: AnalysisDocumentByKind["ocCurve"], submitted: OcCurveEditorItem, updatedAt: string): AnalysisDocumentPatch;
export function createAnalysisEditorPatch(document: AnalysisDocumentByKind["processScreening"], submitted: ProcessScreeningEditorItem, updatedAt: string): AnalysisDocumentPatch;
export function createAnalysisEditorPatch(document: AnalysisDocumentByKind["pareto"], submitted: ParetoEditorItem, updatedAt: string): AnalysisDocumentPatch;
export function createAnalysisEditorPatch(document: AnalysisDocumentByKind["controlChart"], submitted: ControlChartEditorItem, updatedAt: string): AnalysisDocumentPatch;
export function createAnalysisEditorPatch(document: AnalysisDocumentByKind["msa"], submitted: MsaEditorItem, updatedAt: string): AnalysisDocumentPatch;
export function createAnalysisEditorPatch(
  document: AnalysisDocumentByKind["hypothesisTest"],
  submitted: HypothesisTestAnalysisEditorItem,
  updatedAt: string,
): AnalysisDocumentPatch;
export function createAnalysisEditorPatch(
  document: AnalysisDocumentByKind["fitYByX"],
  submitted: FitYByXAnalysisEditorItem,
  updatedAt: string,
): AnalysisDocumentPatch;
export function createAnalysisEditorPatch(
  document: AnalysisDocumentByKind["fitModel"],
  submitted: FitModelAnalysisEditorItem,
  updatedAt: string,
): AnalysisDocumentPatch;
export function createAnalysisEditorPatch(
  document: AnalysisDocumentByKind["distribution"],
  submitted: DistributionItem,
  updatedAt: string,
): AnalysisDocumentPatch;
export function createAnalysisEditorPatch(
  document: AnalysisDocumentByKind[AnalysisKind],
  submitted: AnalysisEditorItemByKind[AnalysisKind],
  updatedAt: string,
): AnalysisDocumentPatch {
  if (document.analysisKind === "partialLeastSquares") return analysisEditorRegistry.partialLeastSquares.createPatch(document, submitted as PartialLeastSquaresEditorItem, updatedAt);
  if (document.analysisKind === "discriminant") return analysisEditorRegistry.discriminant.createPatch(document, submitted as DiscriminantEditorItem, updatedAt);
  if (document.analysisKind === "factorAnalysis") return analysisEditorRegistry.factorAnalysis.createPatch(document, submitted as FactorAnalysisEditorItem, updatedAt);
  if (document.analysisKind === "principalComponents") return analysisEditorRegistry.principalComponents.createPatch(document, submitted as PrincipalComponentsEditorItem, updatedAt);
  if (document.analysisKind === "multivariateCorrelation") return analysisEditorRegistry.multivariateCorrelation.createPatch(document, submitted as MultivariateCorrelationEditorItem, updatedAt);
  if (document.analysisKind === "ocCurve") return analysisEditorRegistry.ocCurve.createPatch(document, submitted as OcCurveEditorItem, updatedAt);
  if (document.analysisKind === "processScreening") return analysisEditorRegistry.processScreening.createPatch(document, submitted as ProcessScreeningEditorItem, updatedAt);
  if (document.analysisKind === "pareto") return analysisEditorRegistry.pareto.createPatch(document, submitted as ParetoEditorItem, updatedAt);
  if (document.analysisKind === "controlChart") return analysisEditorRegistry.controlChart.createPatch(document, submitted as ControlChartEditorItem, updatedAt);
  if (document.analysisKind === "msa") return analysisEditorRegistry.msa.createPatch(document, submitted as MsaEditorItem, updatedAt);
  if (document.analysisKind === "distribution") {
    return analysisEditorRegistry.distribution.createPatch(document, submitted as DistributionItem, updatedAt);
  }
  if (document.analysisKind === "fitYByX") {
    return analysisEditorRegistry.fitYByX.createPatch(document, submitted as FitYByXAnalysisEditorItem, updatedAt);
  }
  if (document.analysisKind === "fitModel") {
    return analysisEditorRegistry.fitModel.createPatch(document, submitted as FitModelAnalysisEditorItem, updatedAt);
  }
  return analysisEditorRegistry.hypothesisTest.createPatch(
    document,
    submitted as HypothesisTestAnalysisEditorItem,
    updatedAt,
  );
}