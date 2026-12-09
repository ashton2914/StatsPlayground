import { createProcessScreeningDocument } from "@/components/analysis/adapters/processScreeningAnalysisAdapter";
import type { DatasetMeta } from "@/types/data";
import { createProcessScreeningDefinition, type ProcessScreeningRequest, type ProcessScreeningResponse } from "@/types/processScreening";

// Synthetic component/contract fixture; numerical calculations are tested in Rust.
export const screeningDataset: DatasetMeta = {
  id: "screening-data", name: "Synthetic screening", sourcePath: null, sourceType: "manual",
  rowCount: 20, colCount: 3, generation: 4, createdAt: "now", updatedAt: "now",
};
export const screeningDefinition = createProcessScreeningDefinition([
  { name: "Length", type: "continuous" }, { name: "Width", type: "continuous" },
]);
export const screeningDocument = createProcessScreeningDocument("screen-1", "Synthetic process priorities", {
  sourceDatasetId: screeningDataset.id, definition: screeningDefinition,
}, "now");

export function screeningResponse(request: ProcessScreeningRequest): ProcessScreeningResponse {
  const { definition: _definition, ...identity } = request;
  return {
    ...identity, totalRows: 20,
    characteristics: [
      { field: { name: "Length", type: "continuous" }, rank: 1, status: "assessable", error: null, warnings: [], observations: 20,
        missing: 0, nonFinite: 0, mean: 10, lower: 8, upper: 12, movingRangeUpper: 4,
        individualsSignals: 1, movingRangeSignals: 2, signalPercent: 5 },
      { field: { name: "Width", type: "continuous" }, rank: null, status: "invalidValues", error: null, warnings: [], observations: 19,
        missing: 1, nonFinite: 0, mean: null, lower: null, upper: null, movingRangeUpper: null,
        individualsSignals: null, movingRangeSignals: null, signalPercent: null },
    ],
  };
}
