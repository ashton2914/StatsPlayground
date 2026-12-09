import { CommandExecutionError } from "@/applicationCommands/runtime";
import { mapTauriAppError } from "@/applicationCommands/tauriError";
import type { CommandExecutionContext, DataLinkGetInput, DataLinkResult, DataLinkUpdateInput } from "@/applicationCommands/types";
import type { ProjectPersistenceCoordinator } from "@/projectPersistence/coordinator";
import { projectService } from "@/services/projectService";
import { dataLinkService } from "@/services/dataLinkService";
import { useProjectStore } from "@/stores/useProjectStore";
import type { SavedDataLink } from "@/types/dataLink";
import type { ProjectSettingRecord } from "@/types/projectPersistence";
import type { DataLinkListResult, DataLinkRefreshInput, DataLinkRefreshOutcome, DataLinkRefreshAllResult } from "@/types/dataLink";
import { withGroupCancellation } from "@/projectPersistence/groupCancellation";

export interface DataLinkCommandDependencies {
  getProjectState(): { persistence: ProjectPersistenceCoordinator | null; readOnly: boolean };
  getProjectRevision(): number;
  getProjectSetting(epoch: number, key: string): Promise<ProjectSettingRecord | null>;
  listDataLinks(epoch: number): Promise<DataLinkListResult>;
  withRefreshCancellation<T>(signal: AbortSignal, run: (transferId?: string) => Promise<T>): Promise<T>;
}

export function createDataLinkCommandHandlers(dependencies: Partial<DataLinkCommandDependencies> = {}) {
  const deps: DataLinkCommandDependencies = {
    getProjectState: () => useProjectStore.getState(),
    getProjectRevision: () => useProjectStore.getState().projectRevision,
    getProjectSetting: projectService.getProjectSetting,
    listDataLinks: dataLinkService.listSavedLinks,
    withRefreshCancellation: withGroupCancellation,
    ...dependencies,
  };

  function project(tableId: string, context: CommandExecutionContext, write: boolean) {
    if (typeof tableId !== "string" || !tableId.trim()) {
      throw new CommandExecutionError("invalid_input", "tableId is required");
    }
    const state = deps.getProjectState();
    if (!state.persistence) {
      throw new CommandExecutionError("project_required", "An open native project is required");
    }
    const persistence = state.persistence;
    const check = () => {
      context.assertCurrent?.();
      if (context.signal.aborted) throw new CommandExecutionError("cancelled", "Command cancelled");
      const current = deps.getProjectState();
      if (current.persistence !== persistence) {
        throw new CommandExecutionError("cancelled", "Project changed");
      }
      if (write && current.readOnly) throw new CommandExecutionError("read_only", "Project is read-only");
      if (write && deps.getProjectRevision() !== context.expectedProjectRevision) {
        throw new CommandExecutionError("revision_conflict", "Project revision does not match expected revision");
      }
    };
    check();
    return { persistence, check };
  }

  async function load(tableId: string, epoch: number): Promise<DataLinkResult> {
    let setting: ProjectSettingRecord | null;
    try {
      setting = await deps.getProjectSetting(epoch, `datalink:${tableId}`);
    } catch (error) {
      throw mapTauriAppError(error);
    }
    if (!setting || setting.value === null) {
      throw new CommandExecutionError("not_found", "Saved DataLink was not found");
    }
    return { tableId, linkRevision: setting.revision, link: setting.value as SavedDataLink };
  }

  async function get(input: DataLinkGetInput, context: CommandExecutionContext): Promise<DataLinkResult> {
    const { persistence, check } = project(input.tableId, context, false);
    await persistence.flushThrough(persistence.captureBarrier());
    check();
    const result = await load(input.tableId, persistence.snapshot().epoch);
    check();
    return result;
  }

  async function update(input: DataLinkUpdateInput, context: CommandExecutionContext): Promise<DataLinkResult> {
    if (typeof context.expectedProjectRevision !== "number"
      || !Number.isSafeInteger(context.expectedProjectRevision) || context.expectedProjectRevision < 0
      || !Number.isSafeInteger(input.expectedLinkRevision) || input.expectedLinkRevision < 1) {
      throw new CommandExecutionError("invalid_input", "Expected project and link revisions are required");
    }
    const { persistence, check } = project(input.tableId, context, true);
    await persistence.flushThrough(persistence.captureBarrier());
    check();
    const current = await load(input.tableId, persistence.snapshot().epoch);
    check();
    if (current.linkRevision !== input.expectedLinkRevision) {
      throw new CommandExecutionError("revision_conflict", "Saved DataLink revision does not match expected revision");
    }
    const snapshot = persistence.snapshot();
    if (snapshot.committedRevision !== context.expectedProjectRevision
      || snapshot.pendingSequence !== snapshot.acknowledgedSequence) {
      throw new CommandExecutionError("revision_conflict", "Project changed while reading the saved DataLink");
    }
    context.beginCommit();
    try {
      const commit = await persistence.submit<null>({
        command: "update_project_data_link",
        payload: { tableId: input.tableId, expectedRevision: input.expectedLinkRevision, link: input.link },
      });
      context.acknowledgeCommit?.();
      const revision = commit.changedSettingRevisions?.find((setting) => setting.key === `datalink:${input.tableId}`)?.revision;
      if (revision === undefined) {
        throw new CommandExecutionError("execution_failed", "Saved DataLink acknowledgement is missing");
      }
      return { tableId: input.tableId, linkRevision: revision, link: input.link };
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      if (/project_(?:setting_revision_stale|revision_stale)/.test(message)) {
        throw new CommandExecutionError("revision_conflict", "Saved DataLink or project revision changed");
      }
      throw mapTauriAppError(error);
    }
  }

  function refreshOwner(context: CommandExecutionContext, write: boolean) {
    const state = deps.getProjectState();
    if (!state.persistence) throw new CommandExecutionError("project_required", "An open native project is required");
    const persistence = state.persistence;
    const check = (revision?: number) => {
      context.assertCurrent?.();
      const current = deps.getProjectState();
      if (current.persistence !== persistence) throw new CommandExecutionError("cancelled", "Project changed");
      if (write && current.readOnly) throw new CommandExecutionError("read_only", "Project is read-only");
      if (revision !== undefined && (deps.getProjectRevision() !== revision || persistence.snapshot().committedRevision !== revision)) {
        throw new CommandExecutionError("revision_conflict", "Project changed during refresh");
      }
    };
    check();
    if (write && (!Number.isSafeInteger(context.expectedProjectRevision) || context.expectedProjectRevision! < 0)) {
      throw new CommandExecutionError("invalid_input", "Expected project revision is required");
    }
    return { persistence, check };
  }

  async function list(_input: Record<string, never>, context: CommandExecutionContext): Promise<DataLinkListResult> {
    const {persistence, check} = refreshOwner(context, false);
    await persistence.flushThrough(persistence.captureBarrier());
    check();
    const result = await deps.listDataLinks(persistence.snapshot().epoch);
    check();
    return result;
  }

  async function runRefresh(input: DataLinkRefreshInput, revision: number, context: CommandExecutionContext,
    owner: ReturnType<typeof refreshOwner>): Promise<{outcome: DataLinkRefreshOutcome; uncertain?: boolean}> {
    if (!input.tableId?.trim() || !Number.isSafeInteger(input.expectedLinkRevision) || input.expectedLinkRevision < 1
      || !Number.isSafeInteger(input.expectedGeneration) || input.expectedGeneration < 0) {
      throw new CommandExecutionError("invalid_input", "Table, link revision and generation are required");
    }
    const {persistence, check} = owner;
    try {
      const commit = await deps.withRefreshCancellation(context.signal, async (transferId) => {
        check(revision);
        if (context.signal.aborted) throw new CommandExecutionError("cancelled", "Refresh cancelled");
        return persistence.submit<DataLinkRefreshOutcome>({
          command: "refresh_project_data_link",
          payload: {request: {...input, expectedProjectRevision: revision, replaceModified: false}, transferId},
          datasetGenerations: [{id: input.tableId, generation: input.expectedGeneration}],
        });
      });
      context.acknowledgeCommit?.();
      return {outcome: commit.value};
    } catch (error) {
      // Only a resolved native receipt permits advancing the queue after an error.
      if (persistence.snapshot().status === "error") {
        try {
          const recovered = await persistence.resolveFailedOperation();
          if (recovered) {
            const value = recovered.value as DataLinkRefreshOutcome;
            if (value.tableId !== input.tableId || value.status !== "refreshed") throw new Error("Unexpected refresh receipt");
            context.acknowledgeCommit?.();
            return {outcome: value};
          }
        } catch {
          return {outcome: failedOutcome(input.tableId, "persistence_uncertain"), uncertain: true};
        }
      }
      const failure = error instanceof Error && "nativeError" in error ? error.nativeError : error;
      if (failure && typeof failure === "object" && "status" in failure && "tableId" in failure
        && failure.tableId === input.tableId && typeof failure.status === "string") {
        return {outcome: failure as DataLinkRefreshOutcome};
      }
      if (error instanceof CommandExecutionError) return {outcome: failedOutcome(input.tableId, error.code)};
      return {outcome: failedOutcome(input.tableId, context.signal.aborted ? "cancelled" : "failed")};
    }
  }

  async function refresh(input: DataLinkRefreshInput, context: CommandExecutionContext): Promise<DataLinkRefreshOutcome> {
    const owner = refreshOwner(context, true);
    await owner.persistence.flushThrough(owner.persistence.captureBarrier());
    owner.check(context.expectedProjectRevision);
    return (await runRefresh(input, context.expectedProjectRevision!, context, owner)).outcome;
  }

  async function refreshAll(_input: Record<string, never>, context: CommandExecutionContext): Promise<DataLinkRefreshAllResult> {
    const owner = refreshOwner(context, true);
    await owner.persistence.flushThrough(owner.persistence.captureBarrier());
    owner.check(context.expectedProjectRevision);
    const snapshot = await deps.listDataLinks(owner.persistence.snapshot().epoch);
    owner.check(context.expectedProjectRevision);
    if (snapshot.projectRevision !== context.expectedProjectRevision) throw new CommandExecutionError("revision_conflict", "Project changed while listing DataLinks");
    const outcomes: DataLinkRefreshOutcome[] = [];
    let revision = context.expectedProjectRevision!;
    let stopped = false;
    for (const item of snapshot.items) {
      if (stopped || context.signal.aborted) {
        stopped = true;
        outcomes.push(failedOutcome(item.tableId, "not_attempted"));
        continue;
      }
      const result = await runRefresh({
        tableId:item.tableId, expectedLinkRevision:item.linkRevision, expectedGeneration:item.generation,
      }, revision, context, owner);
      outcomes.push(result.outcome);
      if (result.outcome.status === "refreshed") revision++;
      stopped = Boolean(result.uncertain) || ["revision_conflict", "cancelled", "read_only"].includes(result.outcome.status);
      context.reportProgress({stage:"refresh", percent:100 * outcomes.length / snapshot.items.length});
    }
    return {outcomes, refreshed:outcomes.filter(item => item.status === "refreshed").length, stopped:stopped || context.signal.aborted};
  }

  return { get, update, list, refresh, refreshAll };
}

function failedOutcome(tableId: string, status: string): DataLinkRefreshOutcome {
  return {tableId, status, rowsWritten:null, lastSuccessfulRefreshAt:null};
}
