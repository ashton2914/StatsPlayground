import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createInterface } from "node:readline";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import { createApplicationRuntime } from "@/applicationCommands/applicationRuntime";
import { createProjectPersistenceCoordinator } from "@/projectPersistence/coordinator";
import type { ProjectOperation } from "@/projectPersistence/coordinator";
import { createApplicationCommandBridge } from "@/services/applicationCommandBridge";
import type { DataLinkListItem, DataLinkRefreshOutcome } from "@/types/dataLink";
import type { ProjectCommit, ProjectWriteContext } from "@/types/projectPersistence";

const executable = process.env.STATSPG_MCP_BROKER_HARNESS
  ?? fileURLToPath(new URL(`./fixtures/mcp-broker/target/debug/mcp-broker-contract${process.platform === "win32" ? ".exe" : ""}`, import.meta.url));

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>(done => { resolve = done; });
  return { promise, resolve };
}

for (const mode of ["cancel", "timeout", "uncertain", "unregister"] as const) {
  test(`MCP Refresh All ${mode} retains earlier publications across bridge and native broker`, { timeout: 15_000 }, async () => {
    const child = spawn(executable, [], { stdio: ["pipe", "pipe", "pipe"] });
    const lines = createInterface({ input: child.stdout });
    let stderr = "";
    child.stderr.on("data", data => { stderr += String(data); });
    const listeners = new Map<string, (event: { payload: never }) => void>();
    const terminal = deferred<{
      response?: { changed: boolean; projectRevision: number; data: { outcomes: DataLinkRefreshOutcome[]; stopped: boolean } };
      error?: { code: string };
    }>();
    const exited = deferred<void>();
    const secondStarted = deferred<void>();
    const stopped = deferred<void>();
    let revision = 4;
    let operation = 0;
    let activeSignal: AbortSignal | undefined;
    let failedOperation = "";
    const sent: string[] = [];
    const write = (value: unknown) => child.stdin.write(`${JSON.stringify(value)}\n`);
    child.on("error", error => terminal.resolve({ error: { code: String(error) } }));
    child.on("exit", code => {
      if (code !== 0 && code !== null) terminal.resolve({ error: { code: `exit ${code}: ${stderr}` } });
      exited.resolve();
    });
    lines.on("line", line => {
      const event = JSON.parse(line);
      if (event.event === "result") terminal.resolve(event);
      else listeners.get(event.event)?.({ payload: event.payload });
    });
    const queue = createProjectPersistenceCoordinator({
      projectId: "p", epoch: 2, committedRevision: 4, newOperationId: () => `op-${++operation}`,
      now: Date.now, setTimer: setTimeout, clearTimer: timer => clearTimeout(timer as ReturnType<typeof setTimeout>),
      async transport<T>(request: ProjectOperation<T>, context: ProjectWriteContext): Promise<ProjectCommit<T>> {
        const tableId = (request.payload as { request: { tableId: string } }).request.tableId;
        sent.push(tableId);
        if (tableId === "b") {
          failedOperation = context.operationId;
          secondStarted.resolve();
          return new Promise((_resolve, reject) => {
            activeSignal!.addEventListener("abort", () => {
              stopped.resolve();
              if (mode !== "uncertain") reject(new Error("source cancelled"));
            }, { once: true });
          });
        }
        revision++;
        return {
          operationId: context.operationId, epoch: 2, committedRevision: revision,
          changedDatasetGenerations: [{ id: tableId, generation: 1 }],
          changedDocumentRevisions: [], changedSettingRevisions: [],
          value: { tableId, status: "refreshed", rowsWritten: 7, lastSuccessfulRefreshAt: "2026-12-09T05:00:00Z" } as T,
        };
      },
      async resolveOperation() {
        return { status: "cancelled", operationId: failedOperation, epoch: 2, committedRevision: revision };
      },
    });
    const runtime = createApplicationRuntime({
      revision: { isAuthoritative: () => true, get: () => revision, set: value => { revision = value; } },
      dataLink: {
        getProjectState: () => ({ persistence: queue, readOnly: false }),
        listDataLinks: async () => ({
          projectRevision: revision,
          items: ["a", "b", "c"].map((tableId): DataLinkListItem => ({
            tableId, name: tableId, tableName: tableId, linkRevision: 1, generation: 0,
            locallyModified: false, lastSuccessfulRefreshAt: null,
          })),
        }),
        withRefreshCancellation: async (signal, run) => {
          activeSignal = signal;
          return run("transfer");
        },
      },
    });
    const bridge = createApplicationCommandBridge({
      runtime,
      listen: async (event, listener) => {
        listeners.set(event, listener as never);
        return () => { listeners.delete(event); };
      },
      invoke: async (command, args) => {
        if (command === "complete_application_command") {
          const update = (args as { update: { kind: string } }).update;
          write({ kind: update.kind, update });
        } else if (command === "unregister_application_command_dispatcher") {
          write({ kind: "unregister" });
        }
        return undefined as never;
      },
    });
    const lease = await bridge.start();
    try {
      write({
        kind: "dispatch", id: mode, timeoutMs: mode === "timeout" ? 2_000 : 10_000,
        command: { type: "dataLink.refreshAll", input: {}, control: { expectedProjectRevision: 4 } },
      });
      await Promise.race([
        secondStarted.promise,
        terminal.promise.then(result => { throw new Error(`broker completed before second item: ${JSON.stringify(result)}`); }),
      ]);
      if (mode === "unregister") await lease.dispose();
      else if (mode !== "timeout") write({ kind: "cancel", id: mode });
      const result = await terminal.promise;
      assert.equal(activeSignal?.aborted, true, "Stop/deadline must still reach the current source");
      await stopped.promise;
      assert.equal(revision, 5, "earlier snapshot/timestamp remains committed");
      assert.deepEqual(sent, ["a", "b"], "third item must never start");
      if (mode === "uncertain") {
        assert.equal(result.error?.code, "outcome_uncertain", "missing acknowledgement must not imply rollback");
      } else {
        assert.equal(result.error, undefined, "do not replace committed partial results with ordinary cancellation/timeout");
        assert.equal(result.response?.changed, true);
        assert.equal(result.response?.projectRevision, 5);
        assert.equal(result.response?.data.stopped, true);
        assert.deepEqual(result.response?.data.outcomes.map(outcome => outcome.status), ["refreshed", "cancelled", "not_attempted"]);
        assert.equal(result.response?.data.outcomes[0].lastSuccessfulRefreshAt, "2026-12-09T05:00:00Z");
      }
    } finally {
      await lease.dispose();
      lines.close();
      if (mode !== "uncertain") await queue.close();
      child.stdin.end(`${JSON.stringify({ kind: "stop" })}\n`);
      const shutdown = setTimeout(() => child.kill(), 1_000);
      await exited.promise;
      clearTimeout(shutdown);
      assert.equal(child.exitCode, 0, `contract harness must exit cleanly: ${stderr}`);
    }
  });
}
