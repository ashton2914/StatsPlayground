import assert from "node:assert/strict";
import { createApplicationRuntime } from "@/applicationCommands/applicationRuntime";
import { createProjectPersistenceCoordinator } from "@/projectPersistence/coordinator";
import type { DataLinkListItem, DataLinkRefreshOutcome } from "@/types/dataLink";

const item = (tableId: string): DataLinkListItem => ({
  tableId, name: tableId, tableName: tableId, linkRevision: 1, generation: 0,
  locallyModified: false, lastSuccessfulRefreshAt: null,
});
const outcome = (tableId: string, status = "refreshed"): DataLinkRefreshOutcome => ({
  tableId, status, rowsWritten: status === "refreshed" ? 7 : null,
  lastSuccessfulRefreshAt: status === "refreshed" ? "2026-12-09T05:00:00Z" : null,
});

function fixture(mode: "mixed" | "uncertain" | "cancel" | "drift" | "readOnly" | "lostAck" = "mixed") {
  let revision = 4;
  let n = 0;
  const sent: string[] = [];
  let runtime!: ReturnType<typeof createApplicationRuntime>;
  let cancelId = "";
  let pendingOperation = "";
  let published: import("@/types/projectPersistence").ProjectCommit<unknown> | undefined;
  const queue = createProjectPersistenceCoordinator({
    projectId: "p", epoch: 2, committedRevision: 4, newOperationId: () => `op-${++n}`,
    now: Date.now, setTimer: setTimeout, clearTimer: t => clearTimeout(t as ReturnType<typeof setTimeout>),
    async transport<T>(operation: import("@/projectPersistence/coordinator").ProjectOperation<T>, context: import("@/types/projectPersistence").ProjectWriteContext) {
      const request = (operation.payload as { request: { tableId: string; expectedProjectRevision: number } }).request;
      assert.equal(operation.command, "refresh_project_data_link");
      assert.equal(request.expectedProjectRevision, context.expectedRevision);
      sent.push(request.tableId);
      pendingOperation = context.operationId;
      if (request.tableId === "a" && (mode === "mixed" || mode === "uncertain")) {
        throw outcome("a", "credential_required");
      }
      revision++;
      if (mode === "cancel") assert.equal(runtime.cancel(cancelId), true);
      const commit = { operationId: context.operationId, epoch: 2, committedRevision: revision,
        changedDatasetGenerations: [{id: request.tableId, generation: 1}], changedDocumentRevisions: [],
        changedSettingRevisions: [{key: `datalink:${request.tableId}`, revision: 2}],
        value: outcome(request.tableId) as T };
      if (mode === "lostAck" && request.tableId === "a") {
        published = commit;
        throw new Error("acknowledgement lost");
      }
      return commit;
    },
    async resolveOperation() {
      if (mode === "uncertain") throw new Error("receipt unavailable");
      if (published) return {status:"committed",commit:published};
      return {status: "cancelled", operationId: pendingOperation, epoch: 2, committedRevision: revision};
    },
  });
  runtime = createApplicationRuntime({
    revision: {isAuthoritative: () => true, get: () => revision, set: v => {revision = v;}},
    dataLink: {
      getProjectState: () => ({persistence: queue, readOnly: mode === "readOnly"}),
      listDataLinks: async () => ({items: [item("a"), item("b")], projectRevision: revision}),
      withRefreshCancellation: async (_signal, run) => {
        if (mode === "drift") revision++;
        return run("request-id");
      },
    },
  });
  return {runtime, sent, queue, setCancelId: (id: string) => {cancelId = id;}};
}

for (const mode of ["mixed", "uncertain", "cancel", "drift", "lostAck"] as const) {
  const f = fixture(mode);
  const pending = f.runtime.execute({type: "dataLink.refreshAll", input: {}, control: {expectedProjectRevision: 4}},
    {kind: "mcp", sessionId: "refresh"});
  f.setCancelId(pending.requestId);
  const result = await pending;
  assert.equal(result.data.outcomes.length, 2);
  if (mode === "mixed") {
    assert.deepEqual(result.data.outcomes.map(o => o.status), ["credential_required", "refreshed"]);
    assert.deepEqual(f.sent, ["a", "b"], "resolved failure must not block later links");
    assert.equal(result.projectRevision, 5);
  } else if (mode === "lostAck") {
    assert.deepEqual(result.data.outcomes.map(o => o.status), ["refreshed", "refreshed"]);
    assert.deepEqual(f.sent, ["a", "b"], "recovered publication advances once without reexecuting the source");
    assert.equal(result.projectRevision, 6);
  } else if (mode === "cancel") {
    assert.deepEqual(result.data.outcomes.map(o => o.status), ["refreshed", "not_attempted"]);
    assert.equal(result.changed, true, "published first item must remain reported as committed");
    assert.deepEqual(f.sent, ["a"]);
  } else {
    assert.equal(result.data.outcomes[1].status, "not_attempted");
    assert.equal(f.sent.length, mode === "drift" ? 0 : 1);
  }
  if (mode !== "uncertain") await f.queue.close();
}

{
  const f = fixture("readOnly");
  await assert.rejects(f.runtime.execute({type:"dataLink.refreshAll",input:{},control:{expectedProjectRevision:4}},
    {kind:"mcp",sessionId:"refresh"}), (error: unknown) => (error as {code:string}).code === "read_only");
  assert.deepEqual(f.sent, []);
}

console.log("DataLink refresh command tests passed");
