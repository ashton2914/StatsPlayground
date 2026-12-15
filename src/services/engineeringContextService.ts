import { invoke } from "@tauri-apps/api/core";

import { useProjectStore } from "@/stores/useProjectStore";
import { EDITABLE_ENGINEERING_CONTEXT_FIELDS } from "@/types/engineeringContext";
import type { EngineeringContext, EngineeringContextEditRequest, EngineeringContextManualRecord, EngineeringContextRequest } from "@/types/engineeringContext";
import type { ProjectRecordPatch } from "@/types/projectPersistence";
import { assertProjectMutable } from "@/utils/saveReadOnly";

export function assertEngineeringContextResponse(value: EngineeringContext, request: EngineeringContextRequest): void {
  if (value.schemaVersion !== 1 || value.datasetId !== request.datasetId
    || value.generation !== request.generation || value.offset !== request.offset || value.limit !== request.limit
    || !Number.isSafeInteger(value.totalContexts) || value.totalContexts < 0
    || !Number.isSafeInteger(value.totalRows) || value.totalRows < 0
    || !Array.isArray(value.columns) || value.columns.length > 32
    || !Array.isArray(value.contexts) || value.contexts.length > request.limit) {
    throw new Error("Engineering context response does not match the requested source");
  }
}

export const engineeringContextService = {
  async read(request: EngineeringContextRequest): Promise<EngineeringContext> {
    const result = await invoke<EngineeringContext>("get_engineering_context", { request });
    assertEngineeringContextResponse(result, request);
    return result;
  },
  async save({ source, contextId, expectedRevision, values }: EngineeringContextEditRequest): Promise<EngineeringContextManualRecord> {
    const owner = useProjectStore.getState();
    assertProjectMutable(owner.readOnly);
    if (!owner.persistence) throw new Error("Save or reopen this project before editing engineering context");
    if (!source.datasetId || (contextId !== "unclassified" && !/^[a-f0-9]{64}$/.test(contextId))
      || (expectedRevision !== null && (!Number.isSafeInteger(expectedRevision) || expectedRevision < 1))) {
      throw new Error("Invalid engineering context edit");
    }
    for (const [field, value] of Object.entries(values)) {
      if (!EDITABLE_ENGINEERING_CONTEXT_FIELDS.some(key => key === field) || typeof value !== "string"
        || new TextEncoder().encode(value).length > 256) throw new Error("Engineering context edits must not exceed 256 UTF-8 bytes per field");
    }
    const key = `engineeringContext:${source.datasetId}:${contextId}`;
    const savedValues = { ...values };
    const commit = await owner.persistence.submit({
      command: "commit_project_records",
      payload: { settings: [{ key, expectedRevision, value: { sourceGeneration: source.generation, values: savedValues } }] } satisfies ProjectRecordPatch,
      datasetGenerations: [{ id: source.datasetId, generation: source.generation }],
    });
    if (useProjectStore.getState().persistence !== owner.persistence) throw new Error("Project changed while saving engineering context");
    const revision = commit.changedSettingRevisions?.find(setting => setting.key === key)?.revision;
    if (typeof revision !== "number" || !Number.isSafeInteger(revision) || revision <= (expectedRevision ?? 0)) {
      throw new Error("Engineering context save acknowledgement is invalid; reload context before editing again");
    }
    return { revision, values: savedValues };
  },
};
