import { createParetoDocument } from "@/components/analysis/adapters/paretoAnalysisAdapter";
import type { DatasetMeta } from "@/types/data";
import { createParetoDefinition, type ParetoRequest, type ParetoResponse } from "@/types/pareto";

export const paretoDataset: DatasetMeta = {
  id: "pareto-data", name: "Defect reference", sourcePath: null, sourceType: "manual",
  rowCount: 6, colCount: 3, generation: 4, createdAt: "now", updatedAt: "now",
};
export const paretoDefinition = {
  ...createParetoDefinition({ name: "Defect", type: "nominal" }),
  frequency: { name: "Count", type: "continuous" as const },
};
export const paretoDocument = createParetoDocument("pareto-1", "Defect priorities", {
  sourceDatasetId: paretoDataset.id, definition: paretoDefinition,
}, "now");

export function paretoResponse(request: ParetoRequest): ParetoResponse {
  const { definition: _definition, ...identity } = request;
  return {
    ...identity, observations: 6, totalCount: 100, referencePercent: 80, leadingCategoryCount: 3, leadingPercent: 90,
    categories: [
      { category: "Scratch", count: 55, percent: 55, cumulativeCount: 55, cumulativePercent: 55, leadingContributor: true },
      { category: "Dent", count: 20, percent: 20, cumulativeCount: 75, cumulativePercent: 75, leadingContributor: true },
      { category: "Burr", count: 15, percent: 15, cumulativeCount: 90, cumulativePercent: 90, leadingContributor: true },
      { category: "Stain", count: 10, percent: 10, cumulativeCount: 100, cumulativePercent: 100, leadingContributor: false },
      { category: "None", count: 0, percent: 0, cumulativeCount: 100, cumulativePercent: 100, leadingContributor: false },
    ],
  };
}
