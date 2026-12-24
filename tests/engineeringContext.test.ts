import assert from "node:assert/strict";

import { createProjectPersistenceCoordinator, type ProjectOperation } from "../src/projectPersistence/coordinator.ts";
import { engineeringContextService } from "../src/services/engineeringContextService.ts";
import { useProjectStore } from "../src/stores/useProjectStore.ts";
import { createEngineeringContextStore } from "../src/stores/useEngineeringContextStore.ts";
import type { EngineeringContext, EngineeringContextRequest } from "../src/types/engineeringContext.ts";
import type { ProjectCommit, ProjectRecordPatch, ProjectWriteContext } from "../src/types/projectPersistence.ts";

const request: EngineeringContextRequest = { datasetId: "same-id", generation: 0, offset: 0, limit: 5 };
const packet = (part: string): EngineeringContext => ({
  schemaVersion: 1, ...request, totalContexts: 1, totalRows: 2, manualValues: {},
  columns: [{ field: "partNumber", columnId: "pn", columnName: "P/N" }],
  contexts: [{ contextId: "a".repeat(64), sourceRowId: "1", rowCount: 2, values: [{ columnId: "pn", value: part, truncated: false }] }],
});
const pending: Array<{ resolve: (value: EngineeringContext) => void; reject: (error: Error) => void }> = [];
const store = createEngineeringContextStore(() => new Promise<EngineeringContext>((resolve, reject) => {
  pending.push({ resolve, reject });
}));
const firstProject = {};
const secondProject = {};
const first = store.getState().load(firstProject, request);
const second = store.getState().load(secondProject, request);
pending[1].resolve(packet("NEW"));
await second;
pending[0].resolve(packet("OLD"));
await first;
assert.equal(store.getState().scope, secondProject);
assert.equal(store.getState().data?.contexts[0].values[0].value, "NEW", "late replies from a previous project with identical table IDs must not leak");
const failed = store.getState().load(secondProject, request);
assert.equal(store.getState().data, null, "previous identities must be masked while a new read is pending");
pending[2].reject(new Error("Source read failed"));
await failed;
assert.equal(store.getState().status, "error");
assert.match(store.getState().error!, /Source read failed/);
const retry = store.getState().load(secondProject, request);
pending[3].resolve(packet("RETRIED"));
await retry;
assert.equal(store.getState().status, "ready");
assert.equal(store.getState().error, null);
const abandoned = store.getState().load(secondProject, request);
store.getState().clear();
pending[4].reject(new Error("Late error"));
await abandoned;
assert.equal(store.getState().status, "idle", "unmounted project reads must not restore errors or data");
const invalid = createEngineeringContextStore(async () => ({ ...packet("WRONG"), generation: 1 }));
await invalid.getState().load(secondProject, request);
assert.equal(invalid.getState().data, null);
assert.equal(invalid.getState().status, "error");
assert.match(invalid.getState().error!, /does not match/);

let finishSave: ((value: { revision: number; values: { developmentStage: string } }) => void) | undefined;
const editable = createEngineeringContextStore(async () => packet("FILE-PN"),
  () => new Promise(resolve => { finishSave = resolve; }));
await editable.getState().load(firstProject, request);
const edit = { source: request, contextId: "a".repeat(64), expectedRevision: null, values: { developmentStage: "DVT" } };
const saving = editable.getState().save(firstProject, edit);
assert.equal(editable.getState().saving, true);
finishSave!({ revision: 1, values: edit.values });
assert.equal(await saving, true);
assert.equal(editable.getState().data?.manualValues[edit.contextId].values.developmentStage, "DVT");
assert.equal(editable.getState().data?.contexts[0].values[0].value, "FILE-PN", "manual edits never replace extracted file evidence");
const lateSave = editable.getState().save(firstProject, { ...edit, expectedRevision: 1 });
await editable.getState().load(secondProject, request);
finishSave!({ revision: 2, values: { developmentStage: "OLD-PROJECT" } });
assert.equal(await lateSave, false);
assert.deepEqual(editable.getState().data?.manualValues, {}, "a completed old-project save cannot project manual context into a new project");
const failedSave = createEngineeringContextStore(async () => packet("FILE"), async () => { throw new Error("Save denied"); });
await failedSave.getState().load(firstProject, request);
assert.equal(await failedSave.getState().save(firstProject, edit), false);
assert.match(failedSave.getState().saveError!, /Save denied/);
assert.equal(failedSave.getState().data?.contexts[0].values[0].value, "FILE");

let attempts = 0;
let projectRevision = 0;
let settingRevision = 0;
let immutableGeneration: unknown;
const queue = createProjectPersistenceCoordinator({
  projectId: "context-edit-test", epoch: 1, committedRevision: 0,
  now: Date.now, newOperationId: () => crypto.randomUUID(), setTimer: () => 0, clearTimer: () => {},
  transport: async <T>(operation: ProjectOperation<T>, context: ProjectWriteContext): Promise<ProjectCommit<T>> => {
    const setting = (operation.payload as ProjectRecordPatch).settings?.[0];
    if (setting && attempts++ === 0) throw new Error("Temporary storage failure");
    if (setting) immutableGeneration = (setting.value as Record<string, unknown>).sourceGeneration;
    return { operationId: context.operationId, epoch: 1, committedRevision: ++projectRevision,
      value: undefined as T, changedDocumentRevisions: [],
      changedDatasetGenerations: setting ? [] : [{ id: request.datasetId, generation: 1 }],
      changedSettingRevisions: setting ? [{ key: setting.key, revision: ++settingRevision }] : [] };
  },
});
useProjectStore.setState({ persistence: queue, readOnly: false });
try {
  await assert.rejects(engineeringContextService.save(edit), /Temporary storage failure/);
  await queue.flushThrough(queue.captureBarrier());
  const recovered = await engineeringContextService.save(edit);
  assert.equal(recovered.revision, 2, "a recovered prior save may legitimately rebase the acknowledged setting revision");
  await queue.submit({ command: "update_cells", payload: {} });
  await engineeringContextService.save({ ...edit, expectedRevision: 2 });
  assert.equal(immutableGeneration, 0, "source extraction generation must survive coordinator rebasing");
  useProjectStore.setState({ readOnly: true });
  await assert.rejects(engineeringContextService.save(edit), /read.only/i);
} finally {
  useProjectStore.setState({ persistence: null, readOnly: false });
  await queue.close();
}
console.log("engineering context: cross-project fencing, in-flight masking, error/retry and response identity passed");
