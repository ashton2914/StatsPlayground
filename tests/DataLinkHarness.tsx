import { useEffect, useState } from "react";

import i18n from "../src/i18n";
import { PostgresDataLinkDialog, type OpenSavedDataLink } from "../src/components/dataLink/PostgresDataLinkDialog";
import { createDataLinkDraft, type DataLinkObjectDraft } from "../src/utils/dataLinkDrafts";
import { dataLinkService } from "../src/services/dataLinkService";

export function DataLinkHarness({ language = "en", saved, wide = false, workspace = false, previewRace = false, initialObjects, downstreamProblems }: {
  language?: string;
  saved?: OpenSavedDataLink;
  wide?: boolean;
  workspace?: boolean;
  previewRace?: boolean;
  downstreamProblems?: string[];
  initialObjects?: Record<string, DataLinkObjectDraft>;
}) {
  const [draft, setDraft] = useState(() => ({
    ...createDataLinkDraft("test-draft"),
    objects: initialObjects ?? {},
  }));
  const [ready, setReady] = useState(false);
  const [importedSelection, setImportedSelection] = useState("");
  const [request, setRequest] = useState("");
  const [downstreamTableId, setDownstreamTableId] = useState("");
  const [closed, setClosed] = useState(false);
  const [previewRequests, setPreviewRequests] = useState(0);
  const [finishedPreviews, setFinishedPreviews] = useState(0);
  const [connectionCalls, setConnectionCalls] = useState(0);

  useEffect(() => {
    const previousLanguage = i18n.resolvedLanguage ?? i18n.language;
    const previousTestConnection = dataLinkService.testServerConnection;
    const previousListObjects = dataLinkService.listServerObjects;
    const previousGetSchema = dataLinkService.getServerSchema;
    const previousPreviewObject = dataLinkService.previewServerObject;
    const previousImport = dataLinkService.importServerSnapshot;
    let active = true;

    dataLinkService.importServerSnapshot = async (_, __, object, target, options) => {
      setRequest(JSON.stringify({ target, options }));
      setImportedSelection(JSON.stringify(object.selection));
      return { status: "completed", imported: [], skipped: [], failedTable: null, error: null, totalRowsWritten: 1 };
    };

    dataLinkService.testServerConnection = async () => {};
    dataLinkService.listServerObjects = async () => {
      setConnectionCalls((count) => count + 1);
      return [
        { catalog: "sales", schema: "public", name: "orders", objectType: "table" },
        { catalog: "sales", schema: "reporting", name: "customers", objectType: "table" },
      ];
    };
    const columns = Array.from({ length: wide ? 24 : 1 }, (_, index) => ({
      name: index === 0 ? "order_id" : `Measurement channel ${index} (mAh)`,
      sourceType: "INTEGER",
      nullable: false,
      primaryKey: true,
      precision: null,
      scale: null,
    }));
    dataLinkService.getServerSchema = async () => columns;
    dataLinkService.previewServerObject = async (_, __, object) => {
      const projected = columns.filter(({ name }) => object.selection?.columns.includes(name));
      if (previewRace) {
        setPreviewRequests((count) => count + 1);
        if (projected.length === 1) await new Promise((resolve) => window.setTimeout(resolve, 800));
        setFinishedPreviews((count) => count + 1);
      }
      return {
        objectName: object.name,
        columns: projected,
        rows: Array.from({ length: wide ? 100 : 1 }, () => projected.map(() => 42)),
        truncated: false,
      };
    };

    void i18n.changeLanguage(language).then(() => {
      if (active) setReady(true);
    });

    return () => {
      active = false;
      dataLinkService.testServerConnection = previousTestConnection;
      dataLinkService.listServerObjects = previousListObjects;
      dataLinkService.getServerSchema = previousGetSchema;
      dataLinkService.previewServerObject = previousPreviewObject;
      dataLinkService.importServerSnapshot = previousImport;
      void i18n.changeLanguage(previousLanguage);
    };
  }, [language, wide, previewRace]);

  if (!ready) return null;

  return (
    <>
    <output aria-label="Imported selection">{importedSelection}</output>
    <output aria-label="Connection calls">{connectionCalls}</output>
    {previewRace && <output aria-label="Preview requests">{previewRequests}</output>}
    {previewRace && <output aria-label="Finished previews">{finishedPreviews}</output>}
    <output aria-label="Import request">{request}</output>
    <output aria-label="Downstream table">{downstreamTableId}</output>
    {workspace && <button onClick={() => setClosed(!closed)}>Switch workspace view</button>}
    {!closed && <PostgresDataLinkDialog
      draft={workspace ? draft : undefined}
      draftName={workspace ? "DataLink 1" : undefined}
      persistLinks={workspace}
      onDraftChange={(patch) => setDraft((current) => ({ ...current, ...patch }))}
      saved={saved}
      existingDatasetNames={saved ? [saved.tableName] : []}
      onClose={() => setClosed(true)}
      onImported={async () => {}}
      onRefreshDownstream={downstreamProblems ? async (tableId) => {
        setDownstreamTableId(tableId);
        return downstreamProblems;
      } : undefined}
    />}
    </>
  );
}
