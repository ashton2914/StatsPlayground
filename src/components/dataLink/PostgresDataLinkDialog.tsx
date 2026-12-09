import { useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { dataLinkService } from "@/services/dataLinkService";
import { useConnectionProfileStore } from "@/stores/useConnectionProfileStore";
import { createServerConnectionDefinition, sameServerConnectionDefinition } from "@/utils/serverConnectionDefaults";
import { validateServerConnection, type ServerConnectionField } from "@/utils/serverConnectionValidation";
import { createServerImportItems, hasServerImportNameConflict, runServerImportBatch, type ServerImportItem } from "@/utils/serverImportBatch";
import type {
  ConnectionCredentials,
  ConnectionProfile,
  ConnectionDefinition,
  OdbcDataSource,
  DataLinkError,
  PreviewResult,
  PostgresSelection,
  SavedDataLink,
  SourceColumn,
  SourceObjectRef,
} from "@/types/dataLink";

import { parseDataLinkDraftInteger, type DataLinkDraft, type DataLinkObjectDraft } from "@/utils/dataLinkDrafts";

import { PostgresJoinEditor } from "./PostgresJoinEditor";
import { PostgresSqlEditor } from "./PostgresSqlEditor";
import { ConnectionProfilePanel } from "./ConnectionProfilePanel";
import { useProjectStore } from "@/stores/useProjectStore";
import "./dataLink.css";

export interface OpenSavedDataLink {
  link: SavedDataLink;
  tableId: string;
  tableName: string;
  revision: number;
  generation: number;
  refresh: boolean;
}

interface PostgresDataLinkDialogProps {
  draft?: DataLinkDraft;
  draftName?: string;
  onDraftChange?: (patch: Partial<Omit<DataLinkDraft, "id">>) => void;
  persistLinks?: boolean;
  saved?: OpenSavedDataLink;
  readOnly?: boolean;
  onSaveLink?: (link: SavedDataLink) => Promise<void>;
  existingDatasetNames: string[];
  onClose: () => void;
  onImported: (targetName: string, connector: "postgresql" | "mysql" | "odbc") => Promise<void>;
}

function displayValue(value: unknown): string {
  if (value === null) return "NULL";
  if (typeof value === "object") return JSON.stringify(value);
  return String(value);
}

function normalizeSelection(selection: PostgresSelection | undefined): PostgresSelection | undefined {
  if (!selection?.joinPlan) return selection;
  return {
    ...selection,
    joinPlan: {
      ...selection.joinPlan,
      joins: selection.joinPlan.joins.map((join) => ({ ...join, filters: join.filters ?? [] })),
    },
  };
}

function normalizeError(error: unknown): DataLinkError {
  if (typeof error === "string") {
    return { category: "storage", message: error };
  }
  if (error && typeof error === "object" && "category" in error && "message" in error) {
    const candidate = error as Partial<DataLinkError>;
    if (typeof candidate.category === "string" && typeof candidate.message === "string") {
      return candidate as DataLinkError;
    }
  }
  return { category: "query", message: "Database operation could not be completed" };
}

export function PostgresDataLinkDialog({ existingDatasetNames, onClose, onImported, persistLinks, saved, readOnly, onSaveLink, draft, draftName, onDraftChange }: PostgresDataLinkDialogProps) {
  const { t } = useTranslation();
  const [sessionDefinition, setDefinition] = useState<ConnectionDefinition>(() => saved?.link.definition ?? createServerConnectionDefinition("postgresql", false));
  const [sessionCredentials, setCredentials] = useState<ConnectionCredentials>({
    username: saved?.link.username ?? "stats_reader",
    password: "",
    profileId: saved?.link.connectionProfileId,
  });
  const definition: ConnectionDefinition = draft ? {
    ...sessionDefinition,
    connector: draft.connector ?? sessionDefinition.connector,
    authenticationType: draft.authenticationType ?? sessionDefinition.authenticationType,
    odbcDsn: draft.odbcDsn,
    host: draft.host,
    port: parseDataLinkDraftInteger(draft.port),
    database: draft.database,
    tlsMode: draft.tlsMode,
    tlsRootCertificatePem: draft.rootCertificate.trim() ? draft.rootCertificate : undefined,
    connectTimeoutSeconds: parseDataLinkDraftInteger(draft.timeout),
  } : sessionDefinition;
  const credentials = draft ? { ...sessionCredentials, username: draft.username, profileId: draft.connectionProfileId } : sessionCredentials;
  const windows = useConnectionProfileStore((state) => state.windows);
  const [dsns, setDsns] = useState<OdbcDataSource[]>([]);
  const isOdbc = definition.connector === "odbc";
  const importedConnector = isOdbc ? "odbc" : definition.connector === "mysql" ? "mysql" : "postgresql";
  const integrated = isOdbc && definition.authenticationType === "windows";
  const [linkName, setLinkName] = useState(saved?.link.name ?? "");
  const connectionChanged = Boolean(saved && (
    !sameServerConnectionDefinition(definition, saved.link.definition) || credentials.username !== saved.link.username
  ));
  const modified = Boolean(saved && saved.generation !== saved.link.importedGeneration);
  const [connected, setConnected] = useState(false);
  const [objects, setObjects] = useState<SourceObjectRef[]>([]);
  const [selectedObject, setSelectedObject] = useState<SourceObjectRef | null>(null);
  const [columns, setColumns] = useState<SourceColumn[]>([]);
  const [savedSelection, setSavedSelection] = useState(() => normalizeSelection(saved?.link.object.selection));
  const [preview, setPreview] = useState<PreviewResult | null>(null);
  const [items, setItems] = useState<ServerImportItem[]>([]);
  const stopRequested = useRef(false);
  useEffect(() => () => {
    stopRequested.current = true;
  }, []);
  const [stopping, setStopping] = useState(false);
  const [batchProgress, setBatchProgress] = useState<{ done: number; total: number } | null>(null);
  const selectedItem = items.find((item) => item.object === selectedObject);
  const pendingItems = items.filter((item) => item.selected && item.status !== "completed");
  const nameConflict = hasServerImportNameConflict(items, [
    ...existingDatasetNames,
    ...items.filter((item) => item.status === "completed").map((item) => item.targetName),
  ]);
  const updateItem = (key: string, patch: Partial<ServerImportItem>) => {
    setItems((current) => current.map((item) => item.key === key ? { ...item, ...patch } : item));
  };
  const updateObjectDrafts = (keys: string[], patch: DataLinkObjectDraft) => {
    if (!draft || readOnly) return;
    const objects = { ...draft.objects };
    for (const key of keys) objects[key] = { ...objects[key], ...patch };
    onDraftChange?.({ objects });
  };

  const editObject = (key: string, patch: DataLinkObjectDraft) => {
    updateItem(key, patch);
    updateObjectDrafts([key], patch);
  };
  const [busy, setBusy] = useState<"connection" | "preview" | "import" | null>(null);
  const [error, setError] = useState<DataLinkError | null>(null);
  const formId = useId();
  const fieldErrors = validateServerConnection(definition, credentials);
  const hasFieldErrors = Object.keys(fieldErrors).length > 0;
  const fieldProps = (field: ServerConnectionField) => ({
    "aria-labelledby": `${formId}-${field}-label`,
    "aria-invalid": Boolean(fieldErrors[field]),
    "aria-describedby": fieldErrors[field] ? `${formId}-${field}-error` : undefined,
  });
  const fieldHint = (field: ServerConnectionField) => {
    const code = fieldErrors[field];
    if (!code) return null;
    return <span className="postgres-field-error" id={`${formId}-${field}-error`}>
      {t(`postgresDataLink.validation.${code}`, { field: t(field === "odbcDsn" ? "connectionProfiles.dsn" : `postgresDataLink.${field}`) })}
    </span>;
  };

  const resetConnectionResults = () => {
    setConnected(false);
    setObjects([]);
    setSelectedObject(null);
    setColumns([]);
    setPreview(null);
    setItems([]);
    setBatchProgress(null);
    setError(null);
  };

  const updateDraft = (patch: Partial<Omit<DataLinkDraft, "id">>) => {
    onDraftChange?.(patch);
    resetConnectionResults();
  };

  const setDefinitionField = <K extends keyof ConnectionDefinition>(
    key: K,
    value: ConnectionDefinition[K],
  ) => {
    setDefinition((current) => ({ ...current, [key]: value }));
    resetConnectionResults();
  };

  const setCredentialField = <K extends keyof ConnectionCredentials>(
    key: K,
    value: ConnectionCredentials[K],
  ) => {
    setCredentials((current) => ({ ...current, [key]: value }));
    resetConnectionResults();
  };

  const applyProfile = (profile: ConnectionProfile | undefined) => {
    if (profile && !saved?.refresh && (
      !sameServerConnectionDefinition(profile.definition, definition) || profile.username !== credentials.username
    )) {
      if (profile.definition.connector !== definition.connector) setSavedSelection(undefined);
      setDefinition(profile.definition);
      onDraftChange?.({
        connector: profile.definition.connector, authenticationType: profile.definition.authenticationType,
        odbcDsn: profile.definition.odbcDsn, host: profile.definition.host, port: String(profile.definition.port),
        database: profile.definition.database, username: profile.username, tlsMode: profile.definition.tlsMode,
        rootCertificate: profile.definition.tlsRootCertificatePem ?? "", timeout: String(profile.definition.connectTimeoutSeconds),
        connectionProfileId: profile.id, objects: {},
      });
    } else if (draft) onDraftChange?.({ connectionProfileId: profile?.id });
    setCredentials({ username: profile?.username ?? credentials.username, password: "", profileId: profile?.id, useStoredPassword: false });
    resetConnectionResults();
  };
  const profilePanel = <ConnectionProfilePanel definition={definition} credentials={credentials}
    disabled={busy !== null || Boolean(readOnly)} refresh={saved?.refresh} onApply={applyProfile}
    onStoredPassword={(enabled) => setCredentialField("useStoredPassword", enabled)} />;

  const refreshDsns = async () => {
    setBusy("connection"); setError(null);
    try { setDsns(await dataLinkService.listOdbcDataSources()); }
    catch (failure) { setError(normalizeError(failure)); }
    finally { setBusy(null); }
  };

  const connect = async () => {
    if (isBusy || hasFieldErrors) return;
    resetConnectionResults();
    setBusy("connection");
    try {
      const discovered = await dataLinkService.listServerObjects(definition, credentials);
      setObjects(discovered);
      setConnected(true);
      const nextItems = createServerImportItems(discovered, existingDatasetNames)
        .map((item) => ({ ...item, ...draft?.objects?.[item.key] }));
      const original = saved && nextItems.find(({ object }) =>
        object.catalog === saved.link.object.catalog && object.schema === saved.link.object.schema && object.name === saved.link.object.name
      );
      if (original) original.selection = isOdbc ? undefined : savedSelection;
      for (const item of nextItems) item.selection = isOdbc ? undefined : normalizeSelection(item.selection);
      setItems(nextItems);
      if (discovered.length > 0) await selectObject(original?.object ?? discovered[0]);
    } catch (discoveryError) {
      setError(normalizeError(discoveryError));
    } finally {
      setBusy(null);
    }
  };

  const selectObject = async (object: SourceObjectRef) => {
    setSelectedObject(object);
    setColumns([]);
    setPreview(null);
    setBusy("preview");
    setError(null);
    try {
      setColumns(await dataLinkService.getServerSchema(definition, credentials, object));
    } catch (previewError) {
      setError(normalizeError(previewError));
    } finally {
      setBusy(null);
    }
  };

  const defaultSelection: PostgresSelection = { columns: columns.map((column) => column.name), filters: [] };
  const selection = selectedItem ? selectedItem.selection ?? defaultSelection : savedSelection ?? defaultSelection;
  const hasProjectedColumns = selection.columns.length > 0
    || Boolean(selection.joinPlan?.joins.some((join) => join.columns.length > 0));
  const hasIncompleteJoin = selection.joinPlan?.joins.some((join) =>
    join.keys.some(({ base, joined }) => !base || !joined)
    || join.columns.some(({ output }) => !output.trim())
    || join.filters.some(({ column }) => !column),
  );
  const awaitingPreview = pendingItems.some((item) => !item.previewed);
  const updateSelection = (next: PostgresSelection) => {
    if (readOnly) return;
    if (selectedItem) {
      editObject(selectedItem.key, { selection: next, ...(next.customQuery ? { customQueryDraft: next.customQuery } : {}) });
      updateItem(selectedItem.key, { previewed: false });
    } else if (saved) {
      setSavedSelection(!saved.link.object.selection && !next.customQuery ? undefined : next);
    }
    setPreview(null);
  };

  const refreshPreview = async () => {
    if (!selectedItem || isBusy || (!selection.customQuery && (!hasProjectedColumns || hasIncompleteJoin))) return;
    setBusy("preview");
    setError(null);
    setPreview(null);
    updateItem(selectedItem.key, { previewed: false });
    try {
      const result = await dataLinkService.previewServerObject(definition, credentials, {
        ...selectedItem.object,
        selection: isOdbc ? undefined : selection,
      });
      setPreview(result);
      updateItem(selectedItem.key, { selection: isOdbc ? undefined : selection, previewed: true });
    } catch (previewError) {
      setError(normalizeError(previewError));
    } finally {
      setBusy(null);
    }
  };

  const saveLink = async () => {
    if (!saved || !onSaveLink || isBusy || readOnly || !linkName.trim()) return;
    const customQuery = definition.connector === "postgresql" ? selection.customQuery : undefined;
    const configuredObject = customQuery
      ? { ...(selectedItem?.object ?? saved.link.object), selection }
      : selectedItem?.previewed
      ? { ...selectedItem.object, selection: selectedItem.selection }
      : { ...saved.link.object, selection: savedSelection };
    if (!customQuery && (connectionChanged || selectedItem) && !selectedItem?.previewed) return;
    setBusy("import");
    setError(null);
    try {
      if (customQuery) await dataLinkService.validatePostgresQuery(customQuery);
      await onSaveLink({ ...saved.link, name: linkName.trim(), definition, username: credentials.username,
        connectionProfileId: credentials.profileId, object: isOdbc ? { ...configuredObject, selection: undefined } : configuredObject });
      onClose();
    } catch (failure) {
      setError(normalizeError(failure));
    } finally {
      setBusy(null);
    }
  };

  const refreshLink = async (newTable: boolean) => {
    if (!saved || isBusy || readOnly || hasFieldErrors) return;
    let targetName = saved.tableName;
    if (newTable) {
      let suffix = 2;
      const names = new Set(existingDatasetNames.map((name) => name.toLowerCase()));
      do { targetName = `${saved.tableName}_${suffix++}`; } while (names.has(targetName.toLowerCase()));
    }
    setBusy("import");
    setError(null);
    try {
      if (!newTable) {
        const owner = useProjectStore.getState().persistence;
        if (!owner) throw new Error("An open native project is required");
        await owner.flushThrough(owner.captureBarrier());
        if (useProjectStore.getState().persistence !== owner) return;
        const outcome = await dataLinkService.refreshSavedSnapshot({
          tableId:saved.tableId, expectedProjectRevision:owner.snapshot().committedRevision,
          expectedLinkRevision:saved.revision, expectedGeneration:saved.generation, replaceModified:modified,
        }, credentials);
        if (outcome.status !== "refreshed") throw new Error(t(`dataLinkRefresh.status.${outcome.status}`));
        if (useProjectStore.getState().persistence !== owner) return;
        await onImported(targetName, importedConnector);
        onClose();
        return;
      }
      const result = await dataLinkService.importServerSnapshot(definition, credentials, saved.link.object, targetName, {
        linkName: targetName,
      });
      if (result.status !== "completed") throw result.error ?? result.status;
      await onImported(result.imported[0]?.targetName ?? targetName, importedConnector);
      onClose();
    } catch (failure) {
      setError(normalizeError(failure));
    } finally {
      setBusy(null);
    }
  };

  const importSnapshot = async () => {
    if (busy || pendingItems.length === 0 || nameConflict || awaitingPreview) return;
    setBusy("import");
    setError(null);
    stopRequested.current = false;
    setStopping(false);
    setBatchProgress({ done: 0, total: pendingItems.length });
    try {
      await runServerImportBatch(
        pendingItems,
        async (item) => {
          const summary = await dataLinkService.importServerSnapshot(definition, credentials, { ...item.object, selection: isOdbc ? undefined : item.selection }, item.targetName, persistLinks && definition.connector !== "mysql" ? { linkName: `${isOdbc ? "ODBC" : "PostgreSQL"} · ${item.object.schema ?? "public"}.${item.object.name}` } : undefined);
          if (summary.status !== "completed") throw summary.error ?? summary.status;
          return summary.totalRowsWritten;
        },
        (targetName) => onImported(targetName, importedConnector),
        (key, patch) => {
          updateItem(key, patch);
          if (patch.status === "completed" || patch.status === "failed") {
            setBatchProgress((current) => current ? { ...current, done: current.done + 1 } : current);
          }
        },
        () => stopRequested.current,
        (failure) => normalizeError(failure).message,
      );
    } finally {
      setBusy(null);
      setStopping(false);
    }
  };

  const isBusy = busy !== null;

  if (saved?.refresh) return (
    <div className="sp-dialog-overlay datalink-overlay">
      <div className="sp-dialog" role="dialog" aria-modal="true" aria-labelledby={`${formId}-refresh`}>
        <h2 id={`${formId}-refresh`}>{t("postgresDataLink.reimport", { defaultValue: "Reimport DataLink" })}</h2>
        <p>{saved.link.name} → {saved.tableName}</p>
        {modified && <p role="alert">{t("postgresDataLink.modified", {
          defaultValue: "This table has changed since the last import. Replace it or keep it and import into a new table.",
        })}</p>}
        {profilePanel}
        {!integrated && <label>
          {t("postgresDataLink.password", { defaultValue: "Password" })}
          <input type="password" value={credentials.password} autoComplete="current-password"
            onChange={(event) => setCredentials({ ...credentials, password: event.target.value })} disabled={isBusy} />
        </label>}
        {error && <p role="alert">{error.message}</p>}
        <footer className="datalink-actions">
          <button disabled={isBusy} onClick={onClose}>{t("common.cancel")}</button>
          {modified && <button disabled={isBusy || hasFieldErrors} onClick={() => void refreshLink(true)}>
            {t("postgresDataLink.importNewTable", { defaultValue: "Import into a new table" })}
          </button>}
          <button className="btn-primary" disabled={isBusy || hasFieldErrors} onClick={() => void refreshLink(false)}>
            {isBusy ? t("postgresDataLink.importing") : modified
              ? t("postgresDataLink.replaceTable", { defaultValue: "Replace current table" })
              : t("postgresDataLink.reimport", { defaultValue: "Reimport DataLink" })}
          </button>
        </footer>
      </div>
    </div>
  );

  const connectionPanel = (
    <>
      <section className="postgres-connection-panel" aria-label={t("postgresDataLink.connection", { defaultValue: "Connection" })}>
        <div className="datalink-section-title">
          {t("postgresDataLink.connection", { defaultValue: "Connection" })}
          <span className={connected ? "is-connected" : ""}>{connected
            ? t("postgresDataLink.connected", { defaultValue: "Connected" })
            : t("postgresDataLink.notConnected")}</span>
        </div>
        {saved && (
          <label>
            {t("postgresDataLink.linkName", { defaultValue: "DataLink name" })}
            <input value={linkName} disabled={isBusy || readOnly} onChange={(event) => setLinkName(event.target.value)} />
          </label>
        )}
        {profilePanel}
        <label>{t("connectionProfiles.connector")}
          <select aria-label={t("connectionProfiles.connector")} value={definition.connector} disabled={isBusy || readOnly} onChange={(event) => {
            const connector = event.target.value as "postgresql" | "odbc";
            setSavedSelection(undefined);
            setDefinition((current) => ({ ...current, connector, authenticationType: "usernamePassword", odbcDsn: undefined }));
            setCredentials((current) => ({ ...current, profileId: undefined, useStoredPassword: false, password: "" }));
            if (draft) onDraftChange?.({ connector, authenticationType: "usernamePassword", odbcDsn: undefined, connectionProfileId: undefined, objects: {} });
            resetConnectionResults();
          }}>
            <option value="postgresql">PostgreSQL</option>
            <option value="odbc" disabled={!windows}>Windows ODBC</option>
          </select>
        </label>
        {isOdbc && <>
          <label><span id={`${formId}-odbcDsn-label`}>{t("connectionProfiles.dsn")}</span>
            <select {...fieldProps("odbcDsn")} value={definition.odbcDsn ? JSON.stringify([definition.odbcDsn.scope, definition.odbcDsn.name]) : ""}
              disabled={isBusy || readOnly} onChange={(event) => {
                const source = dsns.find((dsn) => JSON.stringify([dsn.scope, dsn.name]) === event.target.value);
                const odbcDsn = source ? { name: source.name, scope: source.scope, driver: source.driver } : undefined;
                if (draft) updateDraft({ odbcDsn }); else setDefinitionField("odbcDsn", odbcDsn);
              }}>
              <option value="">{t("connectionProfiles.selectDsn")}</option>
              {definition.odbcDsn && !dsns.some((dsn) => dsn.scope === definition.odbcDsn?.scope && dsn.name === definition.odbcDsn.name)
                && <option value={JSON.stringify([definition.odbcDsn.scope, definition.odbcDsn.name])}>{definition.odbcDsn.name}</option>}
              {dsns.map((dsn) => <option key={JSON.stringify([dsn.scope, dsn.name])} value={JSON.stringify([dsn.scope, dsn.name])} disabled={!dsn.supported}>
                {dsn.name} ({dsn.scope}) · {dsn.driver}{dsn.unavailableReason ? ` · ${t(`connectionProfiles.${dsn.unavailableReason}`)}` : ""}
              </option>)}
            </select>{fieldHint("odbcDsn")}
          </label>
          <button type="button" disabled={isBusy || !windows} onClick={() => void refreshDsns()}>{t("connectionProfiles.refreshDsns")}</button>
          <label>{t("connectionProfiles.authentication")}
            <select aria-label={t("connectionProfiles.authentication")} value={definition.authenticationType} disabled={isBusy || readOnly} onChange={(event) => {
              const authenticationType = event.target.value as "windows" | "usernamePassword";
              if (draft) updateDraft({ authenticationType }); else setDefinitionField("authenticationType", authenticationType);
              setCredentials((current) => ({ ...current, password: "", useStoredPassword: false }));
            }}>
              <option value="usernamePassword">{t("connectionProfiles.passwordAuth")}</option>
              <option value="windows">{t("connectionProfiles.integratedAuth")}</option>
            </select>
          </label>
          <p>{t("connectionProfiles.odbcNote")}</p>
        </>}
        <div className="postgres-connection-grid">
          {!isOdbc && <><label>
            <span id={`${formId}-host-label`}>{t("postgresDataLink.host", { defaultValue: "Host" })}</span>
            <input {...fieldProps("host")} value={definition.host} onChange={(event) => draft ? updateDraft({ host: event.target.value }) : setDefinitionField("host", event.target.value)} disabled={isBusy || readOnly} />
            {fieldHint("host")}
          </label>
          <label>
            <span id={`${formId}-port-label`}>{t("postgresDataLink.port", { defaultValue: "Port" })}</span>
            <input {...fieldProps("port")} type={draft ? "text" : "number"} inputMode={draft ? "numeric" : undefined} min={1} max={65535} step={1} value={draft?.port ?? definition.port} onChange={(event) => draft ? updateDraft({ port: event.target.value }) : setDefinitionField("port", Number(event.target.value))} disabled={isBusy || readOnly} />
            {fieldHint("port")}
          </label>
          <label>
            <span id={`${formId}-database-label`}>{t("postgresDataLink.database", { defaultValue: "Database" })}</span>
            <input {...fieldProps("database")} value={definition.database} onChange={(event) => draft ? updateDraft({ database: event.target.value }) : setDefinitionField("database", event.target.value)} disabled={isBusy || readOnly} />
            {fieldHint("database")}
          </label></>}
          {!integrated && <><label>
            <span id={`${formId}-username-label`}>{t("postgresDataLink.username", { defaultValue: "Username" })}</span>
            <input {...fieldProps("username")} value={credentials.username} autoComplete="username" onChange={(event) => draft ? updateDraft({ username: event.target.value }) : setCredentialField("username", event.target.value)} disabled={isBusy || readOnly} />
            {fieldHint("username")}
          </label>
          <label className="postgres-password-field">
            <span id={`${formId}-password-label`}>{t("postgresDataLink.password", { defaultValue: "Password" })}</span>
            <input {...fieldProps("password")} type="password" value={credentials.password} autoComplete="current-password" onChange={(event) => setCredentialField("password", event.target.value)} disabled={isBusy} />
            {fieldHint("password")}
          </label></>}
          <label>
            <span id={`${formId}-connectTimeoutSeconds-label`}>{t("postgresDataLink.timeout", { defaultValue: "Timeout (seconds)" })}</span>
            <input {...fieldProps("connectTimeoutSeconds")} type={draft ? "text" : "number"} inputMode={draft ? "numeric" : undefined} min={1} max={300} step={1} value={draft?.timeout ?? definition.connectTimeoutSeconds} onChange={(event) => draft ? updateDraft({ timeout: event.target.value }) : setDefinitionField("connectTimeoutSeconds", Number(event.target.value))} disabled={isBusy || readOnly} />
            {fieldHint("connectTimeoutSeconds")}
          </label>
          <label>
            <span>{t("postgresDataLink.tlsMode", { defaultValue: "TLS mode" })}</span>
            <select value={definition.tlsMode} onChange={(event) => draft ? updateDraft({ tlsMode: event.target.value as ConnectionDefinition["tlsMode"] }) : setDefinitionField("tlsMode", event.target.value as ConnectionDefinition["tlsMode"])} disabled={isBusy || readOnly}>
              <option value="disabled">{t("postgresDataLink.tlsDisabled", { defaultValue: "Disabled" })}</option>
              <option value="required">{t("postgresDataLink.tlsRequired", { defaultValue: "Required" })}</option>
              <option value="verifyCa" disabled={isOdbc}>{t("postgresDataLink.tlsVerifyCa", { defaultValue: "Verify CA" })}</option>
              <option value="verifyFull">{t("postgresDataLink.tlsVerifyFull", { defaultValue: "Verify full" })}</option>
            </select>
          </label>
          {!isOdbc && (definition.tlsMode === "verifyCa" || definition.tlsMode === "verifyFull") && (
            <label className="postgres-ca-field">
              <span>{t("postgresDataLink.rootCertificate", { defaultValue: "Root CA certificates (PEM, optional)" })}</span>
              <textarea
                value={draft?.rootCertificate ?? definition.tlsRootCertificatePem ?? ""}
                onChange={(event) => draft ? updateDraft({ rootCertificate: event.target.value }) : setDefinitionField("tlsRootCertificatePem", event.target.value.trim() ? event.target.value : undefined)}
                disabled={isBusy || readOnly}
                rows={3}
                maxLength={262144}
                spellCheck={false}
                autoCapitalize="off"
              />
            </label>
          )}
        </div>
        <div className="postgres-connection-actions">
          <span><i className="fa-solid fa-shield-halved" aria-hidden="true" /> {draft ? t("postgresDataLink.draftCredentialsNote") : t("postgresDataLink.credentialsNote", { defaultValue: "Password is discarded when this dialog closes" })}</span>
          <button className="btn-primary" onClick={() => void connect()} disabled={isBusy || hasFieldErrors}>
            {busy === "connection" ? t("postgresDataLink.connecting") : t("postgresDataLink.connect")}
          </button>
        </div>
      </section>

      {error && (
        <div className="datalink-error postgres-error" role="alert">
          <strong>{error.category}</strong>
          <span>{error.message}</span>
        </div>
      )}
    </>
  );

  const selectionPanel = !isOdbc && selectedItem && columns.length > 0 && (
    <fieldset className="postgres-selection" disabled={isBusy || readOnly || selectedItem.status === "completed" || Boolean(selection.customQuery)}>
      <legend>{t("postgresDataLink.selectColumns", { defaultValue: "Columns to import" })}</legend>
      <button type="button" className="btn-text"
        onClick={() => updateSelection({ ...selection, columns: columns.map(({ name }) => name) })}>
        {t("postgresDataLink.selectAllColumns", { defaultValue: "Select all columns" })}
      </button>
      <button type="button" className="btn-text"
        onClick={() => updateSelection({ ...selection, columns: [] })}>
        {t("postgresDataLink.clearColumns", { defaultValue: "Clear column selection" })}
      </button>
      <div className="postgres-selection-columns">
        {columns.map((column) => (
          <label key={column.name}>
            <input type="checkbox" checked={selection.columns.includes(column.name)}
              onChange={(event) => {
                const names = new Set(selection.columns);
                if (event.target.checked) names.add(column.name);
                else names.delete(column.name);
                updateSelection({ ...selection, columns: columns.map(({ name }) => name).filter((name) => names.has(name)) });
              }} />
            {column.name}
          </label>
        ))}
      </div>
      {selection.filters.map((filter, index) => {
        const changeFilter = (next: typeof filter) => updateSelection({
          ...selection, filters: selection.filters.map((current, i) => i === index ? next : current),
        });
        return (
          <div className="postgres-connection-grid" key={index}>
            <select aria-label={t("postgresDataLink.filterColumn", { defaultValue: "Filter column" })} value={filter.column}
              onChange={(event) => changeFilter({ ...filter, column: event.target.value })}>
              {columns.map(({ name }) => <option key={name}>{name}</option>)}
            </select>
            <select aria-label={t("postgresDataLink.filterOperator", { defaultValue: "Comparison" })} value={filter.operator}
              onChange={(event) => changeFilter({ ...filter, operator: event.target.value as typeof filter.operator })}>
              <option value="equals">=</option>
              <option value="atLeast">≥</option>
              <option value="atMost">≤</option>
            </select>
            <input aria-label={t("postgresDataLink.filterValue", { defaultValue: "Filter value" })} value={filter.value}
              onChange={(event) => changeFilter({ ...filter, value: event.target.value })} />
            <button type="button" onClick={() => updateSelection({ ...selection, filters: selection.filters.filter((_, i) => i !== index) })}>
              {t("common.remove", { defaultValue: "Remove" })}
            </button>
          </div>
        );
      })}
      <button type="button" className="btn-text"
        onClick={() => updateSelection({ ...selection, filters: [...selection.filters, { column: columns[0].name, operator: "equals", value: "" }] })}>
        {t("postgresDataLink.addFilter", { defaultValue: "Add filter" })}
      </button>
      {definition.connector === "postgresql" && (
        <PostgresJoinEditor
          baseColumns={columns}
          objects={objects}
          joins={selection.joinPlan?.joins ?? []}
          definition={definition}
          credentials={credentials}
          onChange={(joins) => updateSelection({
            ...selection,
            joinPlan: joins.length ? { version: 1, joins } : undefined,
          })}
        />
      )}
    </fieldset>
  );

  const sqlObject = selectedItem?.object ?? saved?.link.object;
  const sqlPanel = definition.connector === "postgresql" && sqlObject && (
    <PostgresSqlEditor
      key={selectedItem?.key ?? saved?.tableId}
      definition={definition}
      credentials={credentials}
      object={sqlObject}
      selection={selection}
      queryDraft={selectedItem?.customQueryDraft}
      disabled={isBusy || selectedItem?.status === "completed"}
      readOnly={readOnly}
      onChange={updateSelection}
    />
  );
  const previewAction = selectedItem && (
    <button type="button" className="btn-primary"
      disabled={isBusy || selectedItem.status === "completed" || (!selection.customQuery && (!hasProjectedColumns || hasIncompleteJoin))}
      onClick={() => void refreshPreview()}>
      {t("postgresDataLink.previewSelection", { defaultValue: "Preview selected data" })}
    </button>
  );

  const targetNameField = (
    <label className="datalink-target-name">
      <span>{t("dataLink.targetName", { defaultValue: "Target dataset name" })}</span>
      <input
        value={selectedItem?.targetName ?? ""}
        onChange={(event) => { if (selectedItem) editObject(selectedItem.key, { targetName: event.target.value }); }}
        disabled={isBusy || selectedItem?.status === "completed"}
      />
    </label>
  );

  const sourceList = (
    <section className="postgres-source-list" aria-label={t("dataLink.objects")}>
      <div className="datalink-section-title">
        {t("dataLink.objects", { defaultValue: "Objects" })}
        <span>{objects.length}</span>
      </div>
      {items.length > 0 && (
        <label className="server-batch-select-all">
          <input type="checkbox"
            checked={items.some((item) => item.status !== "completed") && items.filter((item) => item.status !== "completed").every((item) => item.selected)}
            ref={(element) => { if (element) element.indeterminate = pendingItems.length > 0 && pendingItems.length < items.filter((item) => item.status !== "completed").length; }}
            disabled={isBusy || items.every((item) => item.status === "completed")}
            onChange={(event) => {
              const selected = event.target.checked;
              updateObjectDrafts(items.filter((item) => item.status !== "completed").map((item) => item.key), { selected });
              setItems((current) => current.map((item) => item.status === "completed" ? item : { ...item, selected }));
            }}
          />
          {t("serverBatch.selectAll", { defaultValue: "Select all" })}
          <span>{pendingItems.length}/{items.length}</span>
        </label>
      )}
      {objects.length === 0 ? (
        <div className="datalink-state">{connected
          ? t("postgresDataLink.noAccessibleObjects")
          : t("postgresDataLink.connectPrompt")}</div>
      ) : items.map((item) => {
        const { object, key } = item;
        const isActive = selectedObject?.catalog === object.catalog
          && selectedObject?.schema === object.schema
          && selectedObject?.name === object.name;
        return (
          <div key={key} className={`datalink-object postgres-object server-batch-object${isActive ? " active" : ""}`}>
            <input type="checkbox" checked={item.selected} disabled={isBusy || item.status === "completed"}
              aria-label={t("serverBatch.selectObject", { name: object.name, defaultValue: "Select {{name}}" })}
              onChange={(event) => editObject(key, { selected: event.target.checked })} />
            <i className={`fa-solid ${object.objectType === "view" ? "fa-eye" : "fa-table"}`} aria-hidden="true" />
            <button className="datalink-object-preview" onClick={() => void selectObject(object)} disabled={isBusy}>
              <span>{object.name}</span>
              <small>{object.schema}</small>
            </button>
            <div className="server-batch-result" role="status">
              {item.status !== "pending" && <span>{t(`serverBatch.${item.status}`, { defaultValue: item.status })}{item.rows !== undefined ? ` · ${item.rows.toLocaleString()}` : ""}</span>}
              {item.message && <small className="server-batch-failure">{item.message}</small>}
            </div>
          </div>
        );
      })}
    </section>
  );

  const content = (
    <section
      className={draft ? "datalink-workspace" : "sp-dialog datalink-dialog postgres-datalink-dialog"}
      aria-labelledby={`${formId}-heading`}
      onMouseDown={draft ? undefined : (event) => event.stopPropagation()}
    >
        <header className="datalink-header">
          <div>
            <h2 id={`${formId}-heading`}>{saved ? saved.link.name : draftName ?? "DataLink"}</h2>
            <p>{connected
              ? isOdbc ? definition.odbcDsn?.name : `${definition.host}:${definition.port} / ${definition.database}`
              : draft ? null : t("connectionProfiles.localNote")}</p>
          </div>
          <span>{isOdbc ? "Windows ODBC" : "PostgreSQL"}</span>
          {!draft && <button className="datalink-close" onClick={onClose} title={t("common.cancel")} aria-label={t("common.cancel")} disabled={isBusy}>
            <i className="fa-solid fa-xmark" aria-hidden="true" />
          </button>}
        </header>

        <div className="postgres-datalink-body">
          {!draft && connectionPanel}
          <div className="datalink-content postgres-browser">
            <aside className="datalink-objects">
              {draft && connectionPanel}
              {!draft && sourceList}
              {draft && sqlPanel}
              {draft && selectionPanel}
              {draft && previewAction}
              {draft && preview && targetNameField}
            </aside>

            <main className="datalink-preview">
              {draft && sourceList}
              {!draft && sqlPanel}
              {saved && !selectedItem && (
                <section>
                  <strong>{saved.link.object.schema}.{saved.link.object.name}</strong>
                  <p>{saved.link.object.selection?.columns.join(", ")}</p>
                  {saved.link.object.selection?.filters.map((filter, index) => (
                    <div key={index}>{filter.column} {filter.operator === "equals" ? "=" : filter.operator === "atLeast" ? "≥" : "≤"} {filter.value}</div>
                  ))}
                </section>
              )}
              {!draft && selectionPanel}
              {!draft && previewAction}
              {busy === "preview" ? (
                <div className="datalink-state">{t("dataLink.loadingPreview", { defaultValue: "Loading preview..." })}</div>
              ) : preview ? (
                <>
                  <div className="datalink-preview-heading">
                    <div>
                      <h3>{preview.objectName}</h3>
                      <span>{t("dataLink.previewRows", { count: preview.rows.length, defaultValue: "{{count}} preview rows" })}</span>
                    </div>
                    {preview.truncated && <span>{t("dataLink.limited", { defaultValue: "Limited to 100 rows" })}</span>}
                  </div>
                  {!draft && targetNameField}
                  <div className="datalink-table-wrap">
                    <table className="datalink-table">
                      <thead><tr>{preview.columns.map((column) => <th key={column.name}>{column.name}</th>)}</tr></thead>
                      <tbody>{preview.rows.map((row, rowIndex) => (
                        <tr key={rowIndex}>{row.map((value, columnIndex) => (
                          <td key={columnIndex} className={value === null ? "is-null" : ""}>{displayValue(value)}</td>
                        ))}</tr>
                      ))}</tbody>
                    </table>
                  </div>
                </>
              ) : (!draft || selectedItem) && (
                <div className="datalink-state">{t("dataLink.selectObject", { defaultValue: "Choose columns and filters, then preview the data" })}</div>
              )}
            </main>
          </div>
          {pendingItems.length > 0 && (
            <section className="server-batch-queue" aria-label={t("serverBatch.queue", { defaultValue: "Import queue" })}>
              {pendingItems.map((item) => (
                <label key={item.key}>
                  <span title={`${item.object.schema}.${item.object.name}`}>{item.object.name}</span>
                  <i className="fa-solid fa-arrow-right" aria-hidden="true" />
                  <input value={item.targetName} disabled={isBusy}
                    aria-label={t("serverBatch.targetFor", { name: item.object.name, defaultValue: "Target name for {{name}}" })}
                    onChange={(event) => editObject(item.key, { targetName: event.target.value })} />
                </label>
              ))}
              {!saved && awaitingPreview && <div role="status">{t("postgresDataLink.previewBeforeImport", { defaultValue: "Preview each selected table before importing." })}</div>}
              {nameConflict && <div className="server-batch-failure" role="alert">{t("serverBatch.nameConflict", { defaultValue: "Target names must be nonempty, unique, and different from existing datasets." })}</div>}
            </section>
          )}
        </div>

        <footer className="datalink-actions">
          <span role="status">{batchProgress
            ? t("serverBatch.progress", { ...batchProgress, defaultValue: "{{done}} / {{total}} tables processed" })
            : t("serverBatch.selected", { count: pendingItems.length, defaultValue: "{{count}} selected" })}</span>
          {busy === "import" && <button className="btn-text" disabled={stopping} onClick={() => { stopRequested.current = true; setStopping(true); }}>
            <i className="fa-solid fa-stop" aria-hidden="true" /> {stopping
              ? t("serverBatch.stopping", { defaultValue: "Finishing current table..." })
              : t("serverBatch.stop", { defaultValue: "Stop after current table" })}
          </button>}
          {!draft && <button className="btn-text" onClick={onClose} disabled={isBusy}>{t("serverBatch.close", { defaultValue: "Close" })}</button>}
          {saved ? (
            <button className="btn-primary" onClick={() => void saveLink()} disabled={isBusy || readOnly || !linkName.trim() ||
              (!selection.customQuery && (selectedItem ? !selectedItem.previewed : connectionChanged))}>
              {t("postgresDataLink.saveLink", { defaultValue: "Save DataLink" })}
            </button>
          ) : <button
            className="btn-primary"
            onClick={() => void importSnapshot()}
            disabled={isBusy || readOnly || !connected || pendingItems.length === 0 || nameConflict || awaitingPreview}
          >
            <i className="fa-solid fa-file-import" aria-hidden="true" />{" "}
            {busy === "import"
              ? t("postgresDataLink.importing", { defaultValue: "Importing..." })
              : t("serverBatch.importSelected", { count: pendingItems.length, defaultValue: "Import selected ({{count}})" })}
          </button>}
        </footer>
    </section>
  );
  return draft ? content : (
    <div className="sp-dialog-overlay datalink-overlay" onMouseDown={isBusy ? undefined : onClose}>
      {content}
    </div>
  );
}
