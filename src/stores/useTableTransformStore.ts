import { emitProjectRecordMutation } from "../projectPersistence/recordMutations";
import { useProjectStore } from "./useProjectStore";
import { assertProjectMutable } from "../utils/saveReadOnly";
import { create } from "zustand";
import { createStore, type StoreApi } from "zustand/vanilla";

import {
  tableTransformService,
  type TableTransformServiceClient,
} from "@/services/tableTransformService";
import { useWorkflowStore } from "@/stores/useWorkflowStore";
import type {
  TableTransformBindingState,
  TableTransformCommandResult,
  TableTransformDefinition,
  TableTransformDraft,
  TableTransformExecutionResult,
  TableTransformProjectBinding,
} from "@/types/tableTransform";
import type { ProjectLineageGraph } from "@/types/workflow";

export interface TableTransformStore {
  definitions: TableTransformDefinition[];
  bindings: TableTransformBindingState[];
  pendingById: Record<string, number>;
  preflightCreateAndRun: (draft: TableTransformDraft) => Promise<void>;
  preflightRun: (transformId: string) => Promise<void>;
  loadFromProject: (
    definitions: TableTransformDefinition[],
    bindings: TableTransformProjectBinding[],
  ) => void;
  createAndRun: (draft: TableTransformDraft) => Promise<TableTransformExecutionResult>;
  rebindAndRun: (
    transformId: string,
    role: string,
    tableDocumentId: string,
  ) => Promise<TableTransformExecutionResult>;
  rerun: (
    transformId: string,
    preserveOutputEdits?: boolean,
  ) => Promise<TableTransformExecutionResult>;
  remove: (transformId: string) => void;
  reset: () => void;
}

interface TableTransformStoreDependencies {
  service: TableTransformServiceClient;
  getLineage: () => ProjectLineageGraph;
  setLineage: (lineage: ProjectLineageGraph) => void;
}

function clone<T>(value: T): T {
  return structuredClone(value);
}

function findDefinition(state: TableTransformStore, transformId: string): TableTransformDefinition {
  const definition = state.definitions.find((item) => item.id === transformId);
  if (!definition) throw new Error(`Unknown table transform: ${transformId}`);
  return definition;
}

function findBinding(state: TableTransformStore, transformId: string): TableTransformBindingState {
  const binding = state.bindings.find((item) => item.definitionId === transformId);
  if (!binding) throw new Error(`Missing table transform binding: ${transformId}`);
  return binding;
}

function stateCreator(
  dependencies: TableTransformStoreDependencies,
): (set: StoreApi<TableTransformStore>["setState"], get: StoreApi<TableTransformStore>["getState"]) => TableTransformStore {
  return (set, get) => {
    let createRequestCounter = 0;

    const beginRequest = (transformId: string): number => {
      const token = (get().pendingById[transformId] ?? 0) + 1;
      set((state) => ({ pendingById: { ...state.pendingById, [transformId]: token } }));
      return token;
    };

    const endRequest = (requestKey: string, token: number): void => {
      set((state) => {
        if (state.pendingById[requestKey] !== token) {
          return state;
        }
        const { [requestKey]: _removed, ...pendingById } = state.pendingById;
        return { ...state, pendingById };
      });
    };

    const applyResult = (
      result: TableTransformCommandResult,
      token: number,
      requestKey: string,
    ): TableTransformExecutionResult => {
      if (get().pendingById[requestKey] !== token) return result.execution;
      const definition = result.definition;
      dependencies.setLineage(clone(result.lineageGraph));
      set((state) => ({
        definitions: state.definitions.some((item) => item.id === definition.id)
          ? state.definitions.map((item) => item.id === definition.id ? clone(definition) : item)
          : [...state.definitions, clone(definition)],
        bindings: [
          ...state.bindings.filter((item) => item.definitionId !== definition.id),
          {
            ...clone(result.execution.binding),
            lastRun: clone(result.execution.runState),
            schemaReports: clone(result.execution.schemaReports),
          },
        ],
      }));
      return result.execution;
    };

    return {
      definitions: [],
      bindings: [],
      pendingById: {},
      preflightCreateAndRun: async (draft) => {
        await dependencies.service.preflightCreateAndRun(
          clone(draft),
          clone(dependencies.getLineage()),
        );
      },
      preflightRun: async (transformId) => {
        const definition = findDefinition(get(), transformId);
        const binding = findBinding(get(), transformId);
        await dependencies.service.preflightRun(
          clone(definition),
          clone(binding),
          clone(dependencies.getLineage()),
        );
      },
      loadFromProject: (definitions, bindings) => set({
        definitions: clone(definitions),
        bindings: clone(bindings),
        pendingById: {},
      }),
      createAndRun: async (draft) => {
        createRequestCounter += 1;
        const requestKey = `create:${createRequestCounter}`;
        const token = beginRequest(requestKey);
        try {
          const result = await dependencies.service.createAndRun(
            clone(draft),
            clone(dependencies.getLineage()),
          );
          return applyResult(result, token, requestKey);
        } finally {
          endRequest(requestKey, token);
        }
      },
      rebindAndRun: async (transformId, role, tableDocumentId) => {
        const definition = findDefinition(get(), transformId);
        const binding = findBinding(get(), transformId);
        const inputs = binding.inputs.map((input) => input.role === role
          ? { ...input, tableDocumentId }
          : input);
        if (!inputs.some((input) => input.role === role)) {
          throw new Error(`Unknown table transform input role: ${role}`);
        }
        const token = beginRequest(transformId);
        const result = await dependencies.service.rebindAndRun(
          clone(definition),
          clone(binding),
          clone(inputs),
          clone(dependencies.getLineage()),
        );
        return applyResult(result, token, transformId);
      },
      rerun: async (transformId, preserveOutputEdits) => {
        const definition = findDefinition(get(), transformId);
        const binding = findBinding(get(), transformId);
        const token = beginRequest(transformId);
        const result = await dependencies.service.run(
          clone(definition),
          clone(binding),
          clone(dependencies.getLineage()),
          preserveOutputEdits,
        );
        return applyResult(result, token, transformId);
      },
      remove: (transformId) => {
        assertProjectMutable(useProjectStore.getState().readOnly);
        const lineage = dependencies.getLineage();
        const operationIds = new Set(lineage.nodes
          .filter((node) => node.nodeType === "operation"
            && node.documentRef?.kind === "tableTransform"
            && node.documentRef.id === transformId)
          .map((node) => node.id));
        const nextLineage = {
          ...lineage,
          graphHash: "",
          nodes: lineage.nodes.filter((node) => !operationIds.has(node.id)),
          edges: lineage.edges.filter((edge) => !operationIds.has(edge.source.nodeId)
            && !operationIds.has(edge.target.nodeId)),
        };
        emitProjectRecordMutation({ kind: "removeTransform", id: transformId, lineage: nextLineage });
        dependencies.setLineage(nextLineage);
        set((state) => {
          const { [transformId]: _removed, ...pendingById } = state.pendingById;
          return {
            definitions: state.definitions.filter((item) => item.id !== transformId),
            bindings: state.bindings.filter((item) => item.definitionId !== transformId),
            pendingById,
          };
        });
      },
      reset: () => set({ definitions: [], bindings: [], pendingById: {} }),
    };
  };
}

export function createTableTransformStore(
  dependencies: TableTransformStoreDependencies,
): StoreApi<TableTransformStore> {
  return createStore<TableTransformStore>(stateCreator(dependencies));
}

export const useTableTransformStore = create<TableTransformStore>(stateCreator({
  service: tableTransformService,
  getLineage: () => useWorkflowStore.getState().lineageGraph,
  setLineage: (lineageGraph) => useWorkflowStore.setState({ lineageGraph }),
}));