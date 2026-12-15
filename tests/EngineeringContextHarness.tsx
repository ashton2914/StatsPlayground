import { useEffect, useState } from "react";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";

import { EngineeringContextPanel } from "@/components/engineeringContext/EngineeringContextPanel";
import { createProjectPersistenceCoordinator } from "@/projectPersistence/coordinator";
import { projectService } from "@/services/projectService";
import { useProjectStore } from "@/stores/useProjectStore";
import i18n from "@/i18n";
import type { DatasetMeta } from "@/types/data";
import type { EngineeringContextRequest } from "@/types/engineeringContext";
import type { ProjectRecordPatch, ProjectWriteContext } from "@/types/projectPersistence";
import "../src/index.css";
import "../src/App.css";

const scope = {};
const datasets: DatasetMeta[] = ["first", "second"].map((id) => ({
  id, name: id, sourceType: "csv", sourcePath: null, generation: 0,
  rowCount: 6, colCount: 3, createdAt: "now", updatedAt: "now",
}));

export function EngineeringContextHarness({ locale = "en", dark = false, failFirst = false, failSave = false, readOnly = false }: {
  locale?: string; dark?: boolean; failFirst?: boolean; failSave?: boolean; readOnly?: boolean;
}) {
  const [ready, setReady] = useState(false);
  useEffect(() => {
    let reads = 0;
    let revision = 0;
    const saved: Record<string, { revision: number; values: unknown }> = {};
    mockIPC((command, args) => {
      if (command === "commit_project_records") {
        if (failSave) throw new Error("Context save failed");
        const { patch, context } = args as { patch: ProjectRecordPatch; context: ProjectWriteContext };
        const settings = patch.settings ?? [];
        for (const setting of settings) saved[setting.key] = {
          revision: (setting.expectedRevision ?? 0) + 1,
          values: (setting.value as { values: unknown }).values,
        };
        return { operationId: context.operationId, projectId: "context-ui", epoch: 1,
          committedRevision: ++revision, changedDocumentRevisions: [], changedDatasetGenerations: [],
          changedSettingRevisions: settings.map(setting => ({ key: setting.key, revision: saved[setting.key].revision })),
          result: null };
      }
      if (command !== "get_engineering_context") throw new Error(`Unexpected command: ${command}`);
      if (failFirst && reads++ === 0) throw new Error("Source read failed");
      const { request } = args as { request: EngineeringContextRequest };
      const contextId = String(request.offset + 1).padStart(64, "0");
      const id = request.datasetId === "second" ? "unclassified" : contextId;
      const record = saved[`engineeringContext:${request.datasetId}:${id}`];
      const manualValues = record ? { [id]: record } : {};
      if (request.datasetId === "second") return {
        schemaVersion: 1, ...request, totalContexts: 0, totalRows: 6, columns: [], contexts: [], manualValues,
      };
      return {
        schemaVersion: 1, ...request, totalContexts: 6, totalRows: 12, manualValues,
        columns: [
          { field: "partNumber", columnId: "pn", columnName: "P/N" },
          { field: "dimId", columnId: "dim", columnName: "DIM ID" },
          { field: "revisionNumber", columnId: "rev", columnName: "Part Revision" },
          { field: "developmentStage", columnId: "stage", columnName: "Development Stage" },
        ],
        contexts: [{ contextId, sourceRowId: String(request.offset + 1), rowCount: 2, values: [
          { columnId: "pn", value: `00${request.offset + 1}-A`, truncated: false },
          { columnId: "dim", value: `D${request.offset + 1}`, truncated: false },
          { columnId: "rev", value: "03", truncated: false },
          { columnId: "stage", value: "EVT2", truncated: false },
        ] }],
      };
    });
    const persistence = createProjectPersistenceCoordinator({
      projectId: "context-ui", epoch: 1, committedRevision: 0, writable: !readOnly,
      now: Date.now, newOperationId: () => crypto.randomUUID(),
      setTimer: (run, delay) => window.setTimeout(run, delay), clearTimer: timer => window.clearTimeout(Number(timer)),
      transport: projectService.commitOperation,
    });
    useProjectStore.setState({ project: { name: "Context", filePath: "", createdAt: "now" }, persistence, readOnly });
    document.documentElement.dataset.theme = dark ? "dark" : "light";
    void i18n.changeLanguage(locale).then(() => setReady(true));
    return () => { useProjectStore.setState({ persistence: null }); clearMocks(); };
  }, [locale, dark, failFirst, failSave, readOnly]);
  return ready ? <EngineeringContextPanel datasets={datasets} sourceDatasetId="first" scope={scope} /> : null;
}
