import { useEffect, useState } from "react";

import i18n from "../src/i18n";
import { PostgresDataLinkDialog, type OpenSavedDataLink } from "../src/components/dataLink/PostgresDataLinkDialog";
import { createDataLinkDraft, type DataLinkDraft } from "../src/utils/dataLinkDrafts";
import { dataLinkService } from "../src/services/dataLinkService";
import type { ConnectionProfile } from "../src/types/dataLink";
import { useConnectionProfileStore } from "../src/stores/useConnectionProfileStore";
import { useProjectStore } from "../src/stores/useProjectStore";
import { createProjectPersistenceCoordinator } from "../src/projectPersistence/coordinator";

export function DataLinkHarness({ language = "en", saved, wide = false, workspace = false, localProfiles = [], initialDraft }: { language?: string; saved?: OpenSavedDataLink; wide?: boolean; workspace?: boolean; localProfiles?: ConnectionProfile[]; initialDraft?: DataLinkDraft }) {
  const [draft, setDraft] = useState(() => initialDraft ?? createDataLinkDraft("test-draft"));
  const [ready, setReady] = useState(false);
  const [importedSelection, setImportedSelection] = useState("");
  const [request, setRequest] = useState("");
  const [closed, setClosed] = useState(false);
  const [connectionCalls, setConnectionCalls] = useState(0);
  const [previewCalls, setPreviewCalls] = useState(0);
  const [previewSelection, setPreviewSelection] = useState("");
  const [savedLink, setSavedLink] = useState("");
  const [credentialFlags, setCredentialFlags] = useState("");

  useEffect(() => {
    const previousLanguage = i18n.resolvedLanguage ?? i18n.language;
    const previousListObjects = dataLinkService.listServerObjects;
    const previousGetSchema = dataLinkService.getServerSchema;
    const previousPreviewObject = dataLinkService.previewServerObject;
    const previousImport = dataLinkService.importServerSnapshot;
    const previousRefresh = dataLinkService.refreshSavedSnapshot;
    const previousOwner = useProjectStore.getState().persistence;
    const refreshOwner = saved ? createProjectPersistenceCoordinator({
      projectId:"fixture",epoch:1,committedRevision:10,newOperationId:()=>crypto.randomUUID(),
      now:Date.now,setTimer:setTimeout,clearTimer:t=>clearTimeout(t as ReturnType<typeof setTimeout>),
      transport:async()=>{throw new Error("Unexpected native write in component fixture");},
    }) : null;
    if (refreshOwner) useProjectStore.setState({persistence:refreshOwner});
    const previousValidate = dataLinkService.validatePostgresQuery;
    const previousDescribe = dataLinkService.describePostgresQuery;
    const previousProfiles = dataLinkService.listConnectionProfiles;
    const previousSaveProfile = dataLinkService.saveConnectionProfile;
    const previousDeleteProfile = dataLinkService.deleteConnectionProfile;
    const previousDsns = dataLinkService.listOdbcDataSources;
    const previousCapabilities = dataLinkService.connectionStorageCapabilities;
    dataLinkService.connectionStorageCapabilities = async () => true;
    useConnectionProfileStore.setState({ profiles: [], error: null, windows: true });
    const profiles: ConnectionProfile[] = [...localProfiles];
    dataLinkService.listConnectionProfiles = async () => [...profiles];
    dataLinkService.saveConnectionProfile = async (input) => {
      const profile = { id: input.id ?? "local-profile", revision: (input.expectedRevision ?? 0) + 1,
        name: input.name, username: input.username, definition: input.definition };
      profiles.splice(0, profiles.length, profile);
      return profile;
    };
    dataLinkService.deleteConnectionProfile = async () => { profiles.splice(0); };
    dataLinkService.listOdbcDataSources = async () => [
      { name: "Fixture DSN", scope: "system", driver: "ODBC Driver 18 for SQL Server", supported: true },
      { name: "Unsupported DSN", scope: "user", driver: "Unknown driver", supported: false, unavailableReason: "unsupportedDriver" },
    ];
    let active = true;

    dataLinkService.importServerSnapshot = async (_, credentials, object, target, options) => {
      setCredentialFlags(JSON.stringify({ profileId: credentials.profileId, useStoredPassword: Boolean(credentials.useStoredPassword), hasPassword: Boolean(credentials.password) }));
      setRequest(JSON.stringify({ target, options }));
      setImportedSelection(JSON.stringify(object.selection));
      return { status: "completed", imported: [], skipped: [], failedTable: null, error: null, totalRowsWritten: 1 };
    };
    dataLinkService.refreshSavedSnapshot = async (request, credentials) => {
      setCredentialFlags(JSON.stringify({profileId:credentials.profileId,useStoredPassword:Boolean(credentials.useStoredPassword),hasPassword:Boolean(credentials.password)}));
      setRequest(JSON.stringify({command:"refresh_project_data_link",request}));
      return {tableId:request.tableId,status:"refreshed",rowsWritten:1,lastSuccessfulRefreshAt:"2026-12-09T05:00:00Z"};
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
      dataLinkService.refreshSavedSnapshot = previousRefresh;
      if (refreshOwner) {
        useProjectStore.setState({persistence:previousOwner});
        void refreshOwner.close();
      }
      dataLinkService.validatePostgresQuery = previousValidate;
      dataLinkService.describePostgresQuery = previousDescribe;
      dataLinkService.listConnectionProfiles = previousProfiles;
      dataLinkService.saveConnectionProfile = previousSaveProfile;
      dataLinkService.deleteConnectionProfile = previousDeleteProfile;
      dataLinkService.listOdbcDataSources = previousDsns;
      dataLinkService.connectionStorageCapabilities = previousCapabilities;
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
    <output aria-label="Credential flags">{credentialFlags}</output>
    <output aria-label="Object drafts">{JSON.stringify(draft.objects)}</output>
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
