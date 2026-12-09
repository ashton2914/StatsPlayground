import { CommandExecutionError } from "@/applicationCommands/runtime";
import { mapTauriAppError } from "@/applicationCommands/tauriError";
import type { CommandExecutionContext, DataLinkGetInput, DataLinkResult, DataLinkUpdateInput } from "@/applicationCommands/types";
import type { ProjectPersistenceCoordinator } from "@/projectPersistence/coordinator";
import { projectService } from "@/services/projectService";
import { useProjectStore } from "@/stores/useProjectStore";
import type { SavedDataLink } from "@/types/dataLink";
import type { ProjectSettingRecord } from "@/types/projectPersistence";

export interface DataLinkCommandDependencies {
  getProjectState(): { persistence: ProjectPersistenceCoordinator | null; readOnly: boolean };
  getProjectRevision(): number;
  getProjectSetting(epoch: number, key: string): Promise<ProjectSettingRecord | null>;
}

export function createDataLinkCommandHandlers(dependencies: Partial<DataLinkCommandDependencies> = {}) {
  const deps: DataLinkCommandDependencies = {
    getProjectState: () => useProjectStore.getState(),
    getProjectRevision: () => useProjectStore.getState().projectRevision,
    getProjectSetting: projectService.getProjectSetting,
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

  return { get, update };
}
