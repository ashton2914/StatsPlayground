import type { ProjectTopology, ProjectTransformLink } from "@/types/projectPersistence";

export function planContentRefresh(topology: ProjectTopology, sourceTableId: string) {
  const byInput = new Map<string, ProjectTransformLink[]>();
  for (const transform of topology.transforms) {
    for (const { tableId } of transform.inputs) {
      const dependents = byInput.get(tableId) ?? [];
      dependents.push(transform);
      byInput.set(tableId, dependents);
    }
  }

  const tables = new Set([sourceTableId]);
  const reachable = new Map<string, ProjectTransformLink>();
  for (const tableId of tables) {
    for (const transform of byInput.get(tableId) ?? []) {
      reachable.set(transform.id, transform);
      tables.add(transform.outputTableId);
    }
  }

  const produced = new Set([...reachable.values()].map(({ outputTableId }) => outputTableId));
  const waiting = new Map([...reachable].map(([id, transform]) => [
    id, new Set(transform.inputs.map(({ tableId }) => tableId).filter((tableId) => produced.has(tableId))),
  ]));
  const transforms = [...reachable.values()].filter(({ id }) => waiting.get(id)?.size === 0);
  for (const transform of transforms) {
    for (const next of new Set(byInput.get(transform.outputTableId) ?? [])) {
      const inputs = waiting.get(next.id);
      if (inputs?.delete(transform.outputTableId) && inputs.size === 0) transforms.push(next);
    }
  }

  return {
    transforms,
    isValid: transforms.length === reachable.size && produced.size === reachable.size && !produced.has(sourceTableId),
    documents: topology.ownedDocuments.filter(({ tableId }) => tables.has(tableId)),
  };
}

export async function runContentRefresh(
  plan: ReturnType<typeof planContentRefresh>,
  execute: (step: ProjectTransformLink) => Promise<void>,
  isCurrent: () => boolean,
) {
  const unavailable = new Set<string>();
  const issues: { name: string; error?: unknown }[] = [];
  let completed = 0;
  for (const step of plan.transforms) {
    if (!isCurrent()) break;
    if (step.inputs.some(({ tableId }) => unavailable.has(tableId))) {
      unavailable.add(step.outputTableId);
      issues.push({ name: step.name });
      continue;
    }
    try {
      await execute(step);
      completed++;
    } catch (error) {
      unavailable.add(step.outputTableId);
      issues.push({ name: step.name, error });
    }
  }
  return {
    completed, issues,
    documents: plan.documents.filter(({ tableId }) => !unavailable.has(tableId)),
  };
}
