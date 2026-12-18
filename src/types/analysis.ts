import type { FieldRef } from "../graphCore/types";
import type { MsaDefinition, MsaPresentation } from "./msa";
import type { ControlChartDefinition, ControlChartPresentation } from "./controlChart";
import type { ParetoDefinition, ParetoPresentation } from "./pareto";
import type { ProcessScreeningDefinition, ProcessScreeningPresentation } from "./processScreening";
import type { OcCurveDefinition, OcCurvePresentation } from "./ocCurve";
import type { PartialLeastSquaresDefinition, PartialLeastSquaresPresentation } from "./partialLeastSquares";
import type { DiscriminantDefinition, DiscriminantPresentation } from "./discriminant";
import type { FactorAnalysisDefinition, FactorAnalysisPresentation } from "./factorAnalysis";
import type { PrincipalComponentsDefinition, PrincipalComponentsPresentation } from "./principalComponents";
import type { MultivariateCorrelationDefinition, MultivariateCorrelationPresentation } from "./multivariateCorrelation";

import type { DistributionAnalysisConfig, DistributionItem } from "./distribution";
import type { EmbeddedGraphConfig } from "./graphBuilder";
import type {
  FitModelCenteringMethod,
  FitModelConstruct,
  FitModelLoadIssue,
  FitModelTerm,
} from "./fitModel";
import type { FitYByXPersonality } from "./fitYByX";
import type {
  HypothesisTestAnalysisDefinition,
  HypothesisTestAnalysisPresentation,
} from "./hypothesisTest";

export type AnalysisKind = "distribution" | "fitYByX" | "fitModel" | "hypothesisTest" | "msa" | "controlChart" | "pareto" | "processScreening" | "ocCurve" | "multivariateCorrelation" | "partialLeastSquares" | "discriminant" | "factorAnalysis" | "principalComponents";

export interface DistributionAnalysisPresentation {
  schemaVersion: 1;
  layout: "distribution-v1";
  launcher?: "processCapability";
}

export interface FitYByXAnalysisPresentation {
  schemaVersion: 1;
  layout: "fit-y-by-x-v1";
  graph: EmbeddedGraphConfig;
}

export interface FitModelAnalysisPresentation {
  schemaVersion: 1;
  layout: "fit-model-v1";
}

export type AnalysisPresentation =
  | DistributionAnalysisPresentation
  | FitYByXAnalysisPresentation
  | FitModelAnalysisPresentation
  | MsaPresentation
  | ControlChartPresentation
  | ParetoPresentation
  | ProcessScreeningPresentation
  | OcCurvePresentation
  | PartialLeastSquaresPresentation
  | DiscriminantPresentation
  | FactorAnalysisPresentation
  | PrincipalComponentsPresentation
  | MultivariateCorrelationPresentation
  | HypothesisTestAnalysisPresentation;

export interface DistributionAnalysisDefinition {
  kind: "distribution";
  responses: FieldRef[];
  weight: FieldRef | null;
  frequency: FieldRef | null;
  by: FieldRef[];
  nestedSubgroup: FieldRef | null;
  analysis: DistributionAnalysisConfig;
  graphs: DistributionItem["graphs"];
}

export interface FitYByXAnalysisDefinition {
  kind: "fitYByX";
  response: FieldRef;
  factor: FieldRef;
  personality: FitYByXPersonality;
  confidenceLevel: number;
}

export interface FitModelAnalysisDefinition {
  kind: "fitModel";
  response: FieldRef;
  construct: FitModelConstruct;
  terms: FitModelTerm[];
  centeringMethod: FitModelCenteringMethod;
  confidenceLevel: number;
  migrationIssue?: FitModelLoadIssue;
}

export interface DistributionAnalysisDocument {
  schemaVersion: 1;
  documentType: "analysis";
  id: string;
  name: string;
  analysisKind: "distribution";
  configRevision: number;
  source: { datasetId: string };
  definition: DistributionAnalysisDefinition;
  presentation: DistributionAnalysisPresentation;
  createdAt: string;
  updatedAt: string;
}

export interface FitYByXAnalysisDocument {
  schemaVersion: 1;
  documentType: "analysis";
  id: string;
  name: string;
  analysisKind: "fitYByX";
  configRevision: number;
  source: { datasetId: string };
  definition: FitYByXAnalysisDefinition;
  presentation: FitYByXAnalysisPresentation;
  createdAt: string;
  updatedAt: string;
}

export interface FitModelAnalysisDocument {
  schemaVersion: 1;
  documentType: "analysis";
  id: string;
  name: string;
  analysisKind: "fitModel";
  configRevision: number;
  source: { datasetId: string };
  definition: FitModelAnalysisDefinition;
  presentation: FitModelAnalysisPresentation;
  createdAt: string;
  updatedAt: string;
}

export interface HypothesisTestAnalysisDocument {
  schemaVersion: 1;
  documentType: "analysis";
  id: string;
  name: string;
  analysisKind: "hypothesisTest";
  configRevision: number;
  source: { datasetId: string };
  definition: HypothesisTestAnalysisDefinition;
  presentation: HypothesisTestAnalysisPresentation;
  createdAt: string;
  updatedAt: string;
}

export type AnalysisDocument =
  | DistributionAnalysisDocument
  | FitYByXAnalysisDocument
  | FitModelAnalysisDocument
  | HypothesisTestAnalysisDocument
  | MsaAnalysisDocument
  | ControlChartAnalysisDocument
  | ParetoAnalysisDocument
  | ProcessScreeningAnalysisDocument
  | OcCurveAnalysisDocument
  | PartialLeastSquaresAnalysisDocument
  | DiscriminantAnalysisDocument
  | FactorAnalysisDocument
  | PrincipalComponentsAnalysisDocument
  | MultivariateCorrelationAnalysisDocument;

export interface PartialLeastSquaresAnalysisDocument {
  schemaVersion: 1; documentType: "analysis"; analysisKind: "partialLeastSquares";
  id: string; name: string; configRevision: number; source: { datasetId: string };
  definition: PartialLeastSquaresDefinition; presentation: PartialLeastSquaresPresentation;
  createdAt: string; updatedAt: string;
}

export interface DiscriminantAnalysisDocument {
  schemaVersion: 1; documentType: "analysis"; analysisKind: "discriminant";
  id: string; name: string; configRevision: number; source: { datasetId: string };
  definition: DiscriminantDefinition; presentation: DiscriminantPresentation;
  createdAt: string; updatedAt: string;
}

export interface FactorAnalysisDocument {
  schemaVersion: 1; documentType: "analysis"; analysisKind: "factorAnalysis";
  id: string; name: string; configRevision: number; source: { datasetId: string };
  definition: FactorAnalysisDefinition; presentation: FactorAnalysisPresentation;
  createdAt: string; updatedAt: string;
}

export interface PrincipalComponentsAnalysisDocument {
  schemaVersion: 1; documentType: "analysis"; analysisKind: "principalComponents";
  id: string; name: string; configRevision: number; source: { datasetId: string };
  definition: PrincipalComponentsDefinition; presentation: PrincipalComponentsPresentation;
  createdAt: string; updatedAt: string;
}

export interface MultivariateCorrelationAnalysisDocument {
  schemaVersion: 1; documentType: "analysis"; analysisKind: "multivariateCorrelation";
  id: string; name: string; configRevision: number; source: { datasetId: string };
  definition: MultivariateCorrelationDefinition; presentation: MultivariateCorrelationPresentation;
  createdAt: string; updatedAt: string;
}

export interface OcCurveAnalysisDocument {
  schemaVersion: 1; documentType: "analysis"; analysisKind: "ocCurve";
  id: string; name: string; configRevision: number; source: { datasetId: string };
  definition: OcCurveDefinition; presentation: OcCurvePresentation;
  createdAt: string; updatedAt: string;
}

export interface ProcessScreeningAnalysisDocument {
  schemaVersion: 1; documentType: "analysis"; analysisKind: "processScreening";
  id: string; name: string; configRevision: number; source: { datasetId: string };
  definition: ProcessScreeningDefinition; presentation: ProcessScreeningPresentation;
  createdAt: string; updatedAt: string;
}

export interface ParetoAnalysisDocument {
  schemaVersion: 1; documentType: "analysis"; analysisKind: "pareto";
  id: string; name: string; configRevision: number; source: { datasetId: string };
  definition: ParetoDefinition; presentation: ParetoPresentation;
  createdAt: string; updatedAt: string;
}

export interface ControlChartAnalysisDocument {
  schemaVersion: 1; documentType: "analysis"; analysisKind: "controlChart";
  id: string; name: string; configRevision: number; source: { datasetId: string };
  definition: ControlChartDefinition; presentation: ControlChartPresentation;
  createdAt: string; updatedAt: string;
}

export interface MsaAnalysisDocument {
  schemaVersion: 1;
  documentType: "analysis";
  id: string;
  name: string;
  analysisKind: "msa";
  configRevision: number;
  source: { datasetId: string };
  definition: MsaDefinition;
  presentation: MsaPresentation;
  createdAt: string;
  updatedAt: string;
}

export type AnalysisDocumentByKind = {
  [Document in AnalysisDocument as Document["analysisKind"]]: Document;
};

export type AnalysisDocumentPatch = Partial<Pick<
  AnalysisDocument,
  "name" | "definition" | "presentation" | "source" | "configRevision" | "updatedAt"
>>;