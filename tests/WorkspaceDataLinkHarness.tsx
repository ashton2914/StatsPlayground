import { useEffect, useState } from "react";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";

import { Workspace } from "../src/components/Workspace";
import i18n from "../src/i18n";
import { createProjectPersistenceCoordinator } from "../src/projectPersistence/coordinator";
import { installProjectRecordMutationSink } from "../src/projectPersistence/recordMutations";
import { useProjectCatalogStore } from "../src/stores/useProjectCatalogStore";
import { useProjectStore } from "../src/stores/useProjectStore";
import { useWorkspaceSelectionStore } from "../src/stores/useWorkspaceSelectionStore";
import { createDataLinkDraft, DATA_LINK_DRAFTS_SETTING } from "../src/utils/dataLinkDrafts";

export function WorkspaceDataLinkHarness({ readOnly = false }: { readOnly?: boolean }) {
  const [ready, setReady] = useState(false);

  useEffect(() => {
    const project = useProjectStore.getState();
    const catalog = useProjectCatalogStore.getState();
    const selection = useWorkspaceSelectionStore.getState().selection;
    const epoch = 1;
    const key = DATA_LINK_DRAFTS_SETTING;
    const drafts = JSON.parse(sessionStorage.getItem(key) ?? "null") ?? (readOnly ? [createDataLinkDraft("first"), createDataLinkDraft("second")] : []);
    const owner = createProjectPersistenceCoordinator({
      projectId: "fixture", epoch, committedRevision: 0, now: Date.now,
      newOperationId: () => crypto.randomUUID(),
      setTimer: (callback, delay) => window.setTimeout(callback, delay),
      clearTimer: (timer) => window.clearTimeout(timer as number),
      transport: async () => { throw new Error("Unexpected write"); },
    });
    const uninstall = installProjectRecordMutationSink((mutation) => {
      if (mutation.kind !== "settings") return;
      for (const setting of mutation.settings) {
        if (setting.key === key) sessionStorage.setItem(key, JSON.stringify(setting.value));
      }
    });

    mockIPC((command) => {
      if (command === "list_datasets" || command === "list_connection_profiles") return [];
      if (command === "connection_storage_capabilities") return false;
      if (command === "get_project_topology") {
        return { epoch, committedRevision: 0, tables: [], transforms: [], ownedDocuments: [], diagnostics: [] };
      }
      return null;
    }, { shouldMockEvents: true });
    useProjectCatalogStore.setState({
      epoch, projectId: "fixture",
      settings: { [key]: { status: "ready", revision: 1, record: { key, revision: 1, value: drafts } } },
    });
    useProjectStore.setState({ project: { name: "Fixture", filePath: "", createdAt: "2026-12-09" } });
    project.installPersistence(owner, readOnly);
    void i18n.changeLanguage("en").then(() => setReady(true));

    return () => {
      uninstall();
      project.installPersistence(null);
      useProjectStore.setState(project, true);
      useProjectCatalogStore.setState(catalog, true);
      useWorkspaceSelectionStore.getState().load(selection);
      clearMocks();
    };
  }, [readOnly]);

  return ready ? <>
    <button type="button" onClick={() => useWorkspaceSelectionStore.getState().activate("tabulate", "fixture-tabulate")}>
      Activate downstream document
    </button>
    <Workspace />
  </> : null;
}
