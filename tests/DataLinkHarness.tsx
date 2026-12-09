import { useEffect, useState } from "react";

import i18n from "../src/i18n";
import { PostgresDataLinkDialog, type OpenSavedDataLink } from "../src/components/dataLink/PostgresDataLinkDialog";
import { createDataLinkDraft } from "../src/utils/dataLinkDrafts";
import { dataLinkService } from "../src/services/dataLinkService";

export function DataLinkHarness({ language = "en", saved, wide = false, workspace = false }: { language?: string; saved?: OpenSavedDataLink; wide?: boolean; workspace?: boolean }) {
  const [draft, setDraft] = useState(() => createDataLinkDraft("test-draft"));
  const [ready, setReady] = useState(false);
  const [importedSelection, setImportedSelection] = useState("");
  const [request, setRequest] = useState("");
  const [closed, setClosed] = useState(false);
  const [connectionCalls, setConnectionCalls] = useState(0);
  const [previewCalls, setPreviewCalls] = useState(0);
  const [previewSelection, setPreviewSelection] = useState("");
  const [savedLink, setSavedLink] = useState("");

  useEffect(() => {
    const previousLanguage = i18n.resolvedLanguage ?? i18n.language;
    const previousListObjects = dataLinkService.listServerObjects;
    const previousGetSchema = dataLinkService.getServerSchema;
    const previousPreviewObject = dataLinkService.previewServerObject;
    const previousImport = dataLinkService.importServerSnapshot;
    const previousValidate = dataLinkService.validatePostgresQuery;
    const previousDescribe = dataLinkService.describePostgresQuery;
    let active = true;

    dataLinkService.importServerSnapshot = async (_, __, object, target, options) => {
      setRequest(JSON.stringify({ target, options }));
      setImportedSelection(JSON.stringify(object.selection));
      return { status: "completed", imported: [], skipped: [], failedTable: null, error: null, totalRowsWritten: 1 };
    };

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
    dataLinkService.validatePostgresQuery = async (query) => {
      if (!query.sql.trim().startsWith("SELECT")) throw "Invalid PostgreSQL query syntax";
      return query;
    };
    dataLinkService.describePostgresQuery = async (_, __, object) => ({
      sql: `SELECT "order_id" FROM "public"."${object.name}"`,
      parameters: [], previewSql: "SELECT ... LIMIT $1", previewLimit: 100, previewFetchLimit: 101,
    });
    dataLinkService.previewServerObject = async (_, __, object) => {
      setPreviewCalls((count) => count + 1);
      setPreviewSelection(JSON.stringify(object.selection));
      return ({
      objectName: "orders",
      columns,
      rows: Array.from({ length: wide ? 100 : 1 }, () => columns.map(() => 42)),
      truncated: false,
      });
    };

    void i18n.changeLanguage(language).then(() => {
      if (active) setReady(true);
    });

    return () => {
      active = false;
      dataLinkService.listServerObjects = previousListObjects;
      dataLinkService.getServerSchema = previousGetSchema;
      dataLinkService.previewServerObject = previousPreviewObject;
      dataLinkService.importServerSnapshot = previousImport;
      dataLinkService.validatePostgresQuery = previousValidate;
      dataLinkService.describePostgresQuery = previousDescribe;
      void i18n.changeLanguage(previousLanguage);
    };
  }, [language, wide]);

  if (!ready) return null;

  return (
    <>
    <output aria-label="Imported selection">{importedSelection}</output>
    <output aria-label="Connection calls">{connectionCalls}</output>
    <output aria-label="Preview calls">{previewCalls}</output>
    <output aria-label="Preview selection">{previewSelection}</output>
    <output aria-label="Saved link">{savedLink}</output>
    <output aria-label="Import request">{request}</output>
    {workspace && <button onClick={() => setClosed(!closed)}>Switch workspace view</button>}
    {!closed && <PostgresDataLinkDialog
      draft={workspace ? draft : undefined}
      draftName={workspace ? "DataLink 1" : undefined}
      onDraftChange={(patch) => setDraft((current) => ({ ...current, ...patch }))}
      saved={saved}
      onSaveLink={async (link) => { setSavedLink(JSON.stringify(link)); }}
      existingDatasetNames={saved ? [saved.tableName] : []}
      onClose={() => setClosed(true)}
      onImported={async () => {}}
    />}
    </>
  );
}
