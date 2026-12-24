import assert from "node:assert/strict";

import { createApplicationRuntime } from "@/applicationCommands/applicationRuntime";
import { CommandExecutionError } from "@/applicationCommands/runtime";
import { createProjectPersistenceCoordinator } from "@/projectPersistence/coordinator";
import type { SavedDataLink } from "@/types/dataLink";
import type { ProjectSettingRecord } from "@/types/projectPersistence";

const actor = { kind: "mcp" as const, sessionId: "saved-link-test" };
const link: SavedDataLink = {
  version: 1,
  name: "Saved PostgreSQL query",
  definition: {
    connector: "postgresql", host: "localhost", port: 5432, database: "sample",
    authenticationType: "usernamePassword", tlsMode: "required", connectTimeoutSeconds: 10,
  },
  username: "reader",
  object: {
    catalog: null, schema: "public", name: "measurements", objectType: "table",
    selection: {
      columns: [], filters: [],
      customQuery: {
        version: 1, sql: "SELECT * FROM measurements WHERE id = $1 AND note IS NOT DISTINCT FROM $2",
        parameters: [{ type: "int8", value: "9007199254740993" }, { type: "text", value: null }],
      },
    },
  },
  importedGeneration: 3,
};

function fixture(denyWrites = false) {
  let projectRevision = 8;
  let record: ProjectSettingRecord | null = { key: "datalink:table-1", revision: 2, value: link };
  let readOnly = false;
  let nativeError: string | null = null;
  let beforeRead: (() => void) | undefined;
  const operations: Array<{ command: string; payload: unknown; expectedRevision: number }> = [];
  const persistence = createProjectPersistenceCoordinator({
    projectId: "project-1", epoch: 5, committedRevision: 8,
    now: Date.now, newOperationId: () => "write-link",
    setTimer: setTimeout, clearTimer: (timer) => clearTimeout(timer as ReturnType<typeof setTimeout>),
    async transport(operation, context) {
      operations.push({ command: operation.command, payload: operation.payload, expectedRevision: context.expectedRevision });
      if (operation.command === "commit_project_records") {
        await new Promise((resolve) => setTimeout(resolve, 0));
        projectRevision = 9;
        return {
          operationId: context.operationId, epoch: 5, committedRevision: 9, value: null as never,
          changedDatasetGenerations: [], changedDocumentRevisions: [],
        };
      }
      if (nativeError) throw nativeError;
      assert.equal(operation.command, "update_project_data_link", "Editing must never import, refresh, or execute SQL");
      const payload = operation.payload as { tableId: string; expectedRevision: number; link: SavedDataLink };
      assert.equal(context.expectedRevision, 8);
      assert.equal(payload.tableId, "table-1");
      assert.equal(payload.expectedRevision, 2);
      record = { key: "datalink:table-1", revision: 3, value: payload.link };
      projectRevision = 9;
      return {
        operationId: context.operationId, epoch: 5, committedRevision: 9, value: null as never,
        changedDatasetGenerations: [], changedDocumentRevisions: [],
        changedSettingRevisions: [{ key: record.key, revision: record.revision }],
      };
    },
  });
  const runtime = createApplicationRuntime({
    policy: {
      canExecute: ({ metadata }) => ({ allowed: !(denyWrites && metadata.mode === "mutation") }),
    },
    revision: { isAuthoritative: () => true, get: () => projectRevision, set: (revision) => { projectRevision = revision; } },
    dataLink: {
      getProjectState: () => ({ persistence, readOnly }),
      getProjectSetting: async (epoch, key) => {
        assert.equal(epoch, 5);
        assert.equal(key, "datalink:table-1");
        beforeRead?.();
        return record;
      },
    },
  });
  return {
    runtime, operations,
    setReadOnly: () => { readOnly = true; },
    setMissing: () => { record = null; },
    setNativeError: (message: string) => { nativeError = message; },
    changeRevisionDuringRead: () => { beforeRead = () => { projectRevision = 9; }; },
    queueWriteDuringRead: () => {
      beforeRead = () => {
        beforeRead = undefined;
        void persistence.submit({ command: "commit_project_records", payload: {} });
      };
    },
  };
}

function updateInput() {
  return { tableId: "table-1", expectedLinkRevision: 2, link: { ...link, name: "Edited definition" } };
}

function errorCode(code: string) {
  return (error: unknown) => error instanceof CommandExecutionError && error.code === code;
}

{
  const { runtime, operations } = fixture(true);
  const read = await runtime.execute({ type: "dataLink.get", input: { tableId: "table-1" } }, actor);
  assert.equal(read.data.linkRevision, 2);
  await assert.rejects(runtime.execute({
    type: "dataLink.update", input: updateInput(), control: { expectedProjectRevision: 8 },
  }, actor), errorCode("user_denied"));
  assert.deepEqual(operations, [], "Existing command policy must authorize saved-link writes");
  await runtime.shutdown();
}

{
  const { runtime, operations, queueWriteDuringRead } = fixture();
  queueWriteDuringRead();
  await assert.rejects(runtime.execute({
    type: "dataLink.update", input: updateInput(), control: { expectedProjectRevision: 8 },
  }, actor), errorCode("revision_conflict"));
  assert.equal(operations.filter((operation) => operation.command === "update_project_data_link").length, 0,
    "A queued UI write must not silently rebase the MCP expected project revision");
  await runtime.shutdown();
}

{
  const { runtime, operations } = fixture();
  const result = await runtime.execute({ type: "dataLink.get", input: { tableId: "table-1" } }, actor);
  assert.deepEqual(result.data, { tableId: "table-1", linkRevision: 2, link });
  assert.equal(result.changed, false);
  assert.equal(result.projectRevision, 8);
  assert.deepEqual(operations, []);
  await runtime.shutdown();
}

{
  const { runtime, operations } = fixture();
  const input = updateInput();
  const result = await runtime.execute({
    type: "dataLink.update", input, control: { expectedProjectRevision: 8 },
  }, actor);
  assert.deepEqual(result.data, { tableId: "table-1", linkRevision: 3, link: input.link });
  assert.equal(result.projectRevision, 9);
  assert.equal(result.changed, true);
  assert.deepEqual(operations, [{
    command: "update_project_data_link",
    payload: { tableId: "table-1", expectedRevision: 2, link: input.link },
    expectedRevision: 8,
  }]);
  const persisted = await runtime.execute({ type: "dataLink.get", input: { tableId: "table-1" } }, actor);
  assert.deepEqual(persisted.data, result.data);
  await runtime.shutdown();
}

for (const scenario of ["missing-project-revision", "stale-project", "stale-link", "read-only", "changed-during-read"] as const) {
  const fixtureState = fixture();
  const { runtime, operations } = fixtureState;
  if (scenario === "read-only") fixtureState.setReadOnly();
  if (scenario === "changed-during-read") fixtureState.changeRevisionDuringRead();
  const input = updateInput();
  if (scenario === "stale-link") input.expectedLinkRevision = 1;
  await assert.rejects(runtime.execute({
    type: "dataLink.update", input,
    control: scenario === "missing-project-revision" ? undefined : {
      expectedProjectRevision: scenario === "stale-project" ? 7 : 8,
    },
  }, actor), errorCode(
    scenario === "read-only" ? "read_only" : scenario === "missing-project-revision" ? "invalid_input" : "revision_conflict",
  ), scenario);
  assert.deepEqual(operations, [], `${scenario} must not persist`);
  await runtime.shutdown();
}

{
  const { runtime, setMissing } = fixture();
  setMissing();
  await assert.rejects(
    runtime.execute({ type: "dataLink.get", input: { tableId: "table-1" } }, actor),
    errorCode("not_found"),
  );
  await runtime.shutdown();
}

{
  const { runtime, operations, setNativeError } = fixture();
  setNativeError("Invalid parameter: postgres_custom_query_invalid");
  await assert.rejects(runtime.execute({
    type: "dataLink.update", input: updateInput(), control: { expectedProjectRevision: 8 },
  }, actor), errorCode("invalid_input"));
  assert.equal(operations.length, 1, "The native saved-write validator is authoritative");
  await runtime.shutdown();
}

{
  const { runtime, setNativeError } = fixture();
  setNativeError("Invalid parameter: project_setting_revision_stale");
  await assert.rejects(runtime.execute({
    type: "dataLink.update", input: updateInput(), control: { expectedProjectRevision: 8 },
  }, actor), errorCode("revision_conflict"));
  await runtime.shutdown();
}

console.log("application command saved DataLink tests passed");
