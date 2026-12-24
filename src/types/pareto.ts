import type { FieldRef } from "@/graphCore/types";

export interface ParetoDefinition {
  kind: "pareto";
  category: FieldRef;
  frequency: FieldRef | null;
}

export interface ParetoPresentation {
  schemaVersion: 1;
  layout: "pareto-v1";
}

export interface ParetoRequest {
  analysisKind: "pareto";
  analysisId: string;
  datasetId: string;
  generation: number;
  configRevision: number;
  requestFingerprint: string;
  definition: ParetoDefinition;
}

export interface ParetoCategory {
  category: string;
  count: number;
  percent: number;
  cumulativeCount: number;
  cumulativePercent: number;
  leadingContributor: boolean;
}

export interface ParetoResponse extends Omit<ParetoRequest, "definition"> {
  observations: number;
  totalCount: number;
  referencePercent: number;
  leadingCategoryCount: number;
  leadingPercent: number;
  categories: ParetoCategory[];
}

export function createParetoDefinition(category: FieldRef): ParetoDefinition {
  return { kind: "pareto", category: { ...category, type: "nominal" }, frequency: null };
}
