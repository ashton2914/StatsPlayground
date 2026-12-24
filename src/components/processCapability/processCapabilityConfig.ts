import type { DistributionAnalysisCreateDraft } from "@/applicationCommands/types";
import { createDistributionItem, type DistributionFieldInfo } from "@/components/distribution/distributionConfig";
import type { DistributionItem } from "@/types/distribution";

export function capabilitySpecification(field: DistributionFieldInfo | undefined) {
  const raw = field?.extras?.spec;
  const spec = raw && typeof raw === "object" && !Array.isArray(raw) ? raw as Record<string, unknown> : {};
  const read = (key: string) => {
    const value = spec[key];
    return typeof value === "number" && Number.isFinite(value) ? value : null;
  };
  const lsl = read("lsl"), target = read("target"), usl = read("usl");
  const valid = Object.keys(spec).every((key) => ["lsl", "target", "usl"].includes(key))
    && ["lsl","target","usl"].every((key) => spec[key] == null || typeof spec[key] === "number" && Number.isFinite(spec[key]))
    && (lsl != null || usl != null) && !(lsl != null && usl != null && lsl >= usl)
    && !(target != null && (lsl != null && target < lsl || usl != null && target > usl));
  return { lsl, target, usl, valid };
}

export function createCapabilityItem(input: {
  datasetId: string; name: string; response: DistributionFieldInfo; by: DistributionFieldInfo | null;
  subgroup: DistributionFieldInfo | null; confidenceLevel: number; columns: DistributionFieldInfo[]; initial?: DistributionItem;
}): DistributionItem {
  const item = createDistributionItem({
    id: input.initial?.id ?? crypto.randomUUID(), name: input.name.trim(), sourceDatasetId: input.datasetId,
    responses: [input.response.field], by: input.by ? [input.by.field] : [], weight: null, frequency: null,
    nestedSubgroup: input.subgroup?.field ?? null, columns: input.columns,
    analysis: { confidenceLevel: input.confidenceLevel, specLimits: {}, fitAll: false, fitDistributions: ["normal"] },
    createdAt: input.initial?.createdAt ?? new Date().toISOString(),
  });
  return input.initial ? { ...item, graphs: structuredClone(input.initial.graphs) } : item;
}

export function capabilityCommandDraft(item: DistributionItem): DistributionAnalysisCreateDraft {
  return {
    name: item.name, responses: item.responses, by: item.by, weight: null, frequency: null,
    nestedSubgroup: item.nestedSubgroup, analysis: item.analysis, graphs: item.graphs,
    presentation: { schemaVersion: 1, layout: "distribution-v1", launcher: "processCapability" },
  };
}
