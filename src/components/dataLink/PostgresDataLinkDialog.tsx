import { useEffect, useId, useRef, useState, type Dispatch, type SetStateAction } from "react";
import { useTranslation } from "react-i18next";

import { dataLinkService } from "@/services/dataLinkService";
import { useConnectionProfileStore } from "@/stores/useConnectionProfileStore";
import { useProjectStore } from "@/stores/useProjectStore";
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

const EMPTY_SELECTION: PostgresSelection = { columns: [], filters: [] };

function hasOutputs(selection: PostgresSelection): boolean {
  return Boolean(selection.customQuery || selection.columns.length
    || selection.joinPlan?.joins.some((join) => join.columns.length));
}

function incompleteJoin(selection: PostgresSelection): boolean {
  return Boolean(selection.joinPlan?.joins.some((join) =>
    join.keys.some(({ base, joined }) => !base || !joined)
    || join.columns.some(({ output }) => !output.trim())
    || join.filters.some(({ column }) => !column),
  ));
}

function countProjectedColumns(selection: PostgresSelection | undefined): number {
  return (selection?.columns.length ?? 0)
    + (selection?.joinPlan?.joins.reduce((count, join) => count + join.columns.length, 0) ?? 0);
}

function normalizeError(error: unknown): DataLinkError {
  if (typeof error === "string" || error instanceof Error) {
    return { category: "storage", message: typeof error === "string" ? error : error.message };
  }
  if (error && typeof error === "object" && "category" in error && "message" in error) {
    const candidate = error as Partial<DataLinkError>;
    if (typeof candidate.category === "string" && typeof candidate.message === "string") {
      return candidate as DataLinkError;
    }
  }
  return { category: "query", message: "Database operation could not be completed" };
}

const PREVIEW_DELAY_MS = 250;
const MAX_CONCURRENT_PREVIEWS = 3;

interface PreviewConnection {
  definition: ConnectionDefinition;
  credentials: ConnectionCredentials;
}

type PreviewOutcome = { selection: PostgresSelection } &
  ({ result: PreviewResult; error?: never } | { error: DataLinkError; result?: never });

function AutomaticPreview({ connection, objectKey, object, selection, setPreviews }: {
  connection: PreviewConnection;
  objectKey: string;
  object: SourceObjectRef;
  selection: PostgresSelection;
  setPreviews: Dispatch<SetStateAction<Record<string, PreviewOutcome>>>;
}) {
  useEffect(() => {
    let cancelled = false;
    const preview = async () => {
      try {
        const result = await dataLinkService.previewServerObject(
          connection.definition, connection.credentials, { ...object, selection: connection.definition.connector === "odbc" ? undefined : selection },
        );
        if (!cancelled) setPreviews((current) => ({ ...current, [objectKey]: { selection, result } }));
      } catch (error) {
        if (!cancelled) setPreviews((current) => ({
          ...current, [objectKey]: { selection, error: normalizeError(error) },
        }));
      }
    };
    const timer = window.setTimeout(() => void preview(), PREVIEW_DELAY_MS);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [connection, objectKey, object, selection, setPreviews]);

  return null;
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
  const connectorLabel = isOdbc ? "ODBC" : definition.connector === "mysql" ? "MySQL" : "PostgreSQL";
  const integrated = isOdbc && definition.authenticationType === "windows";
  const needsManualPreview = (selection: PostgresSelection) =>
    Boolean(isOdbc || selection.customQuery || selection.joinPlan?.joins.length);
  const [linkName, setLinkName] = useState(saved?.link.name ?? "");
  const connectionChanged = Boolean(saved && (
    !sameServerConnectionDefinition(definition, saved.link.definition) || credentials.username !== saved.link.username
  ));
  const modified = Boolean(saved && saved.generation !== saved.link.importedGeneration);
  const [previewConnection, setPreviewConnection] = useState<PreviewConnection | null>(null);
  const connected = previewConnection !== null;
  const connectionToggle = useRef<HTMLButtonElement>(null);
  const [showConnection, setShowConnection] = useState(true);
  const [objectSearch, setObjectSearch] = useState("");
  const [activeKey, setActiveKey] = useState<string | null>(null);
  const [schemas, setSchemas] = useState<Record<string, SourceColumn[]>>({});
  const [previews, setPreviews] = useState<Record<string, PreviewOutcome>>({});
  const [savedSelection, setSavedSelection] = useState(() => normalizeSelection(saved?.link.object.selection));
  const [manualPreviews, setManualPreviews] = useState<Record<string, PostgresSelection>>({});
  const [items, setItems] = useState<ServerImportItem[]>([]);
  const stopRequested = useRef(false);
  useEffect(() => () => {
    stopRequested.current = true;
  }, []);
  const [stopping, setStopping] = useState(false);
  const [batchProgress, setBatchProgress] = useState<{ done: number; total: number } | null>(null);
  const selectedItem = items.find((item) => item.key === activeKey);
  const columns = activeKey ? schemas[activeKey] ?? [] : [];
  const previewFor = (item: ServerImportItem) => {
    const outcome = previews[item.key];
    return outcome?.selection === item.selection ? outcome : undefined;
  };
  const preview = selectedItem ? previewFor(selectedItem) : undefined;
  const previewResult = preview?.result;
  const pendingItems = items.filter((item) => item.selected && item.status !== "completed");
  const selectedColumnCount = pendingItems.reduce((total, item) => total + countProjectedColumns(item.selection), 0);
  const nameConflict = hasServerImportNameConflict(items, [
    ...existingDatasetNames,
    ...items.filter((item) => item.status === "completed").map((item) => item.targetName),
  ]);
  const updateItem = (key: string, patch: Partial<ServerImportItem>) => {
    setItems((current) => current.map((item) => item.key === key ? { ...item, ...patch } : item));
  };
  const editObject = (key: string, patch: DataLinkObjectDraft) => {
    const updated = patch.selection ? { ...patch, selected: hasOutputs(patch.selection) } : patch;
    updateItem(key, updated);
    if (draft && !readOnly) {
      onDraftChange?.({ objects: { ...draft.objects, [key]: { ...draft.objects[key], ...updated } } });
    }
  };
  const [busy, setBusy] = useState<"connection" | "schema" | "import" | null>(null);
  const isBusy = busy !== null;
  const [error, setError] = useState<DataLinkError | null>(null);
  const [refreshCommitted, setRefreshCommitted] = useState(false);
  const formId = useId();
  const reimportTitle = useRef<HTMLHeadingElement>(null);
  const isReimport = saved?.refresh === true;
  useEffect(() => {
    if (!isReimport) return;
    const opener = document.activeElement;
    reimportTitle.current?.focus();
    return () => {
      if (opener instanceof HTMLElement && opener.isConnected) opener.focus();
    };
  }, [isReimport]);
  const fieldErrors = validateServerConnection(definition, credentials);
  const hasFieldErrors = Object.keys(fieldErrors).length > 0;
  const fieldProps = (field: ServerConnectionField) => ({
    "aria-labelledby": `${formId}-${field}-label`,
    "aria-invalid": Boolean(fieldErrors[field]),
    "aria-describedby": fieldErrors[field] ? `${formId}-${field}-error` : undefined,
  });
  const fieldErrorText = (field: ServerConnectionField) => {
    const code = fieldErrors[field];
    return code ? t(`postgresDataLink.validation.${code}`, { field: t(field === "odbcDsn" ? "connectionProfiles.dsn" : `postgresDataLink.${field}`) }) : undefined;
  };
  const fieldHint = (field: ServerConnectionField) => {
    const message = fieldErrorText(field);
    return message && <span className="postgres-field-error" id={`${formId}-${field}-error`} hidden={field === "password"}>
      {message}
    </span>;
  };

  const resetConnectionResults = () => {
    setPreviewConnection(null);
    setObjectSearch("");
    setActiveKey(null);
    setSchemas({});
    setPreviews({});
    setManualPreviews({});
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
      const nextItems = createServerImportItems(discovered, existingDatasetNames).map((item) => {
        const previous = draft?.objects[item.key];
        if (!previous) return item;
        // Older drafts could configure columns without opting the object into import.
        const restored = isOdbc ? undefined : normalizeSelection(previous.selection);
        const selection = previous.selected === false && restored ? { ...restored, columns: [] } : restored;
        return {
          ...item, ...previous, selection,
          selected: previous.selected ?? (selection ? hasOutputs(selection) : false),
        };
      });
      const original = saved && nextItems.find(({ object }) =>
        object.catalog === saved.link.object.catalog && object.schema === saved.link.object.schema && object.name === saved.link.object.name
      );
      if (original) {
        original.selection = isOdbc ? undefined : savedSelection;
        original.selected = !original.selection || hasOutputs(original.selection);
      }
      setItems(nextItems);
      setPreviewConnection({ definition, credentials });
      setShowConnection(false);
      connectionToggle.current?.focus();
      const firstItem = original || nextItems.find((item) => item.selected) || nextItems[0];
      if (firstItem) await selectObject(firstItem, true);
    } catch (discoveryError) {
      setError(normalizeError(discoveryError));
    } finally {
      setBusy(null);
    }
  };

  const selectObject = async (item: ServerImportItem, reload = false) => {
    setActiveKey(item.key);
    setError(null);
    if (!reload && schemas[item.key]) return;
    setBusy("schema");
    try {
      const schema = await dataLinkService.getServerSchema(definition, credentials, item.object);
      setSchemas((current) => ({ ...current, [item.key]: schema }));
      if (item.selected && !item.selection) {
        // A legacy whole-object selection becomes an explicit column selection.
        updateItem(item.key, {
          selection: { columns: schema.map(({ name }) => name), filters: [] },
          selected: schema.length > 0,
        });
      }
    } catch (schemaError) {
      setError(normalizeError(schemaError));
    } finally {
      setBusy(null);
    }
  };

  const selection = selectedItem
    ? selectedItem.selection ?? EMPTY_SELECTION
    : savedSelection ?? EMPTY_SELECTION;
  const awaitingPreview = pendingItems.some((item) => !previewFor(item)?.result);
  const previewFailed = pendingItems.some((item) => previewFor(item)?.error);
  const jobs = pendingItems.flatMap((item) => {
    const current = item.selection;
    return current && hasOutputs(current) && !previewFor(item)
      && (!needsManualPreview(current) || manualPreviews[item.key] === current)
      ? [{ item, selection: current }] : [];
  }).slice(0, MAX_CONCURRENT_PREVIEWS);
  const canEditSelection = Boolean(selectedItem && columns.length && !isBusy && !readOnly
    && selectedItem.status !== "completed" && !selection.customQuery);

  const retryPreview = (key: string) => {
    setPreviews((current) => {
      const next = { ...current };
      delete next[key];
      return next;
    });
  };

  const updateSelection = (next: PostgresSelection) => {
    if (readOnly) return;
    if (selectedItem) {
      editObject(selectedItem.key, { selection: next, ...(next.customQuery ? { customQueryDraft: next.customQuery } : {}) });
      setBatchProgress(null);
    } else if (saved) {
      setSavedSelection(!saved.link.object.selection && !next.customQuery ? undefined : next);
    }
    setError(null);
  };

  const saveLink = async () => {
    if (!saved || !onSaveLink || isBusy || readOnly || !linkName.trim()) return;
    const customQuery = definition.connector === "postgresql" ? selection.customQuery : undefined;
    const configuredObject = customQuery
      ? { ...(selectedItem?.object ?? saved.link.object), selection }
      : selectedItem && previewResult
      ? { ...selectedItem.object, selection: selectedItem.selection }
      : { ...saved.link.object, selection: savedSelection };
    if (!customQuery && (connectionChanged || selectedItem) && !previewResult) return;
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
    if (!saved || isBusy || readOnly || hasFieldErrors || refreshCommitted) return;
    let targetName = saved.tableName;
    if (newTable) {
      let suffix = 2;
      const names = new Set(existingDatasetNames.map((name) => name.toLowerCase()));
      do { targetName = `${saved.tableName}_${suffix++}`; } while (names.has(targetName.toLowerCase()));
    }
    setBusy("import");
    setError(null);
    try {
      // Check credentials before submitting a durable project operation.
      await dataLinkService.testServerConnection(definition, credentials);
      if (!newTable) {
        const owner = useProjectStore.getState().persistence;
        if (!owner) throw new Error("An open native project is required");
        await owner.flushThrough(owner.captureBarrier());
        if (useProjectStore.getState().persistence !== owner) return;
        const outcome = await dataLinkService.refreshSavedSnapshot({
          tableId: saved.tableId,
          expectedProjectRevision: owner.snapshot().committedRevision,
          expectedLinkRevision: saved.revision,
          expectedGeneration: saved.generation,
          replaceModified: modified,
        }, credentials);
        if (outcome.status !== "refreshed") throw new Error(t(`dataLinkRefresh.status.${outcome.status}`));
        if (useProjectStore.getState().persistence !== owner) return;
        setRefreshCommitted(true);
        await onImported(targetName, importedConnector);
        onClose();
        return;
      }
      const result = await dataLinkService.importServerSnapshot(definition, credentials, saved.link.object, targetName, {
        linkName: targetName,
        sourceDraftId: saved.link.sourceDraftId,
      });
      if (result.status !== "completed") throw result.error ?? result.status;
      setRefreshCommitted(true);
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
          const link = persistLinks && definition.connector !== "mysql"
            ? { linkName: `${connectorLabel} · ${item.object.schema ?? "public"}.${item.object.name}`, sourceDraftId: draft?.id }
            : undefined;
          const summary = await dataLinkService.importServerSnapshot(
            definition, credentials, { ...item.object, selection: isOdbc ? undefined : item.selection }, item.targetName, link,
          );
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

  if (saved?.refresh) return (
    <div className="sp-dialog-overlay datalink-overlay">
      <div className="sp-dialog datalink-reimport-dialog" role="dialog" aria-modal="true" aria-labelledby={`${formId}-refresh`}
        onKeyDown={(event) => {
          if (event.key !== "Tab") return;
          const controls = event.currentTarget.querySelectorAll<HTMLElement>("button:enabled, input:enabled, select:enabled");
          const first = controls[0];
          const last = controls[controls.length - 1];
          if (!first || (event.shiftKey ? event.target === first || event.target === reimportTitle.current : event.target === last)) {
            event.preventDefault();
            (event.shiftKey ? last : first)?.focus();
          }
        }}>
        <header className="datalink-header datalink-reimport-header">
          <h2 ref={reimportTitle} tabIndex={-1} id={`${formId}-refresh`}>{t("postgresDataLink.reimport", { defaultValue: "Reimport DataLink" })}</h2>
          <p>{saved.link.name} → {saved.tableName}</p>
        </header>
        <div className="sp-dialog-body datalink-reimport-body">
          {modified && !refreshCommitted && <p className="datalink-reimport-warning" role="alert">{t("postgresDataLink.modified", {
            defaultValue: "This table has changed since the last import. Replace it or keep it and import into a new table.",
          })}</p>}
          {refreshCommitted && error && <p role="status">{t("postgresDataLink.refreshDisplayFailed")}</p>}
          {!refreshCommitted && profilePanel}
          {!refreshCommitted && !integrated && <label className="datalink-reimport-password">
            <span id={`${formId}-password-label`}>{t("postgresDataLink.password")}</span>
            <input {...fieldProps("password")} className="sp-dialog-input" type="password"
              placeholder={fieldErrorText("password")} value={credentials.password} autoComplete="current-password"
              onChange={(event) => setCredentials({ ...credentials, password: event.target.value })} disabled={isBusy} />
            {fieldHint("password")}
          </label>}
          {error && <p className="sp-dialog-error" role="alert">{error.message}</p>}
        </div>
        <footer className="sp-dialog-actions datalink-reimport-actions">
          <button type="button" className="sp-dialog-btn" disabled={isBusy} onClick={onClose}>
            {t(refreshCommitted ? "serverBatch.close" : "common.cancel")}
          </button>
          {!refreshCommitted && modified && <button type="button" className="sp-dialog-btn"
            disabled={isBusy || hasFieldErrors} onClick={() => void refreshLink(true)}>
            {t("postgresDataLink.importNewTable", { defaultValue: "Import into a new table" })}
          </button>}
          {(!refreshCommitted || isBusy) && <button type="button" className="sp-dialog-btn sp-dialog-btn-primary"
            disabled={isBusy || hasFieldErrors} onClick={() => void refreshLink(false)}>
            {isBusy ? t("postgresDataLink.importing") : modified
              ? t("postgresDataLink.replaceTable", { defaultValue: "Replace current table" })
              : t("postgresDataLink.reimport", { defaultValue: "Reimport DataLink" })}
          </button>}
        </footer>
      </div>
    </div>
  );

  const connectionPanel = (
    <section className="postgres-connection-panel" aria-label={t("postgresDataLink.connection")}>
      <button ref={connectionToggle} type="button" className="postgres-connection-toggle" aria-expanded={showConnection}
        aria-controls={`${formId}-connection`} onClick={() => setShowConnection((current) => !current)}>
        <i className="fa-solid fa-sliders" aria-hidden="true" />
        {t("postgresDataLink.connection")}
        <span className={connected ? "is-connected" : ""}>{connected
          ? t("postgresDataLink.connected")
          : t("postgresDataLink.notConnected")}</span>
        <i className={`fa-solid ${showConnection ? "fa-chevron-up" : "fa-chevron-down"}`} aria-hidden="true" />
      </button>
      <div id={`${formId}-connection`} hidden={!showConnection}>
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
            <input {...fieldProps("password")} type="password" placeholder={fieldErrorText("password")} value={credentials.password} autoComplete="current-password" onChange={(event) => setCredentialField("password", event.target.value)} disabled={isBusy} />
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
      </div>
    </section>
  );

  const selectionPanel = (
    <section className="postgres-columns-pane" id={`${formId}-columns-pane`} aria-labelledby={`${formId}-columns`}>
      <header className="postgres-pane-heading">
        <h3 id={`${formId}-columns`}>{t("postgresDataLink.selectColumns")}</h3>
        {!isOdbc && selectedItem && columns.length > 0 && <span>{selection.columns.length} / {columns.length}</span>}
      </header>
      {selectedItem && <div className="postgres-columns-source" title={selectedItem.object.name}>
        {[selectedItem.object.schema, selectedItem.object.name].filter(Boolean).join(".")}
      </div>}
      {columns.length > 0 ? isOdbc ? (
        <label className="postgres-column">
          <input type="checkbox" checked={Boolean(selectedItem?.selected)} disabled={!canEditSelection}
            onChange={(event) => updateSelection({
              columns: event.target.checked ? columns.map(({ name }) => name) : [],
              filters: [],
            })} />
          <span>{t("serverBatch.selectObject", { name: selectedItem?.object.name })}</span>
        </label>
      ) : (
        <>
          <div className="postgres-column-actions">
            <button type="button" className="btn-text" disabled={!canEditSelection || columns.every(({ name }) => selection.columns.includes(name))}
              onClick={() => updateSelection({ ...selection, columns: columns.map(({ name }) => name) })}>
              {t("serverBatch.selectAll")}
            </button>
            <button type="button" className="btn-text" disabled={!canEditSelection || selection.columns.length === 0}
              onClick={() => updateSelection({ ...selection, columns: [] })}>
              {t("postgresDataLink.clearColumns")}
            </button>
          </div>
          <div className="postgres-selection-columns" role="group" aria-labelledby={`${formId}-columns`}>
            {columns.map((column) => (
              <label key={column.name} className="postgres-column">
                <input type="checkbox" disabled={!canEditSelection} checked={selection.columns.includes(column.name)}
                  onChange={(event) => {
                    const names = new Set(selection.columns);
                    if (event.target.checked) names.add(column.name);
                    else names.delete(column.name);
                    updateSelection({ ...selection, columns: columns.map(({ name }) => name).filter((name) => names.has(name)) });
                  }} />
                <span title={column.name}>{column.name}</span>
                <small aria-hidden="true" title={column.sourceType}>{column.sourceType}</small>
              </label>
            ))}
          </div>
        </>
      ) : <div className="datalink-state" role="status">{busy === "schema"
        ? t("postgresDataLink.loadingColumns")
        : !selectedItem ? t("postgresDataLink.browseObjects")
        : schemas[selectedItem.key] ? t("postgresDataLink.noColumns") : t("postgresDataLink.retryColumns")}</div>}
    </section>
  );

  const filters = !isOdbc && columns.length > 0 && (
    <fieldset className="postgres-filters" aria-label={t("postgresDataLink.filters")} disabled={!canEditSelection}>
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
            <button type="button" className="btn-text" onClick={() => updateSelection({ ...selection, filters: selection.filters.filter((_, i) => i !== index) })}>
              {t("common.remove", { defaultValue: "Remove" })}
            </button>
          </div>
        );
      })}
      <button type="button" className="btn-text"
        onClick={() => updateSelection({ ...selection, filters: [...selection.filters, { column: columns[0].name, operator: "equals", value: "" }] })}>
        {t("postgresDataLink.addFilter", { defaultValue: "Add filter" })}
      </button>
    </fieldset>
  );

  const joinPanel = previewConnection?.definition.connector === "postgresql" && selectedItem && columns.length > 0 && (
    <PostgresJoinEditor
      key={`join-${selectedItem.key}`}
      baseColumns={columns}
      objects={items.map(({ object }) => object)}
      joins={selection.joinPlan?.joins ?? []}
      definition={previewConnection.definition}
      credentials={previewConnection.credentials}
      disabled={!canEditSelection}
      onChange={(joins) => updateSelection({
        ...selection,
        joinPlan: joins.length ? { version: 1, joins } : undefined,
      })}
    />
  );
  const sqlObject = selectedItem?.object ?? saved?.link.object;
  const sqlPanel = definition.connector === "postgresql" && sqlObject && (
    <PostgresSqlEditor
      key={`sql-${selectedItem?.key ?? saved?.tableId}`}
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
  const previewAction = selectedItem && hasOutputs(selection) && needsManualPreview(selection) && (
    <button type="button" className="btn-primary"
      disabled={isBusy || selectedItem.status === "completed"
        || (selection.customQuery ? !selection.customQuery.sql.trim() : incompleteJoin(selection))}
      onClick={() => {
        if (!selectedItem.selected) editObject(selectedItem.key, { selection });
        setManualPreviews((current) => ({ ...current, [selectedItem.key]: selection }));
        retryPreview(selectedItem.key);
      }}>
      {t("postgresDataLink.previewSelection", { defaultValue: "Preview selected data" })}
    </button>
  );

  const targetNameField = (
    <label className="datalink-target-name">
      <span>{t("dataLink.targetName", { defaultValue: "Target dataset name" })}</span>
      <input
        value={selectedItem?.targetName ?? ""}
        onChange={(event) => { if (selectedItem) editObject(selectedItem.key, { targetName: event.target.value }); }}
        disabled={isBusy || readOnly || selectedItem?.status === "completed"}
      />
    </label>
  );

  const query = objectSearch.trim().toLowerCase();
  const visibleItems = items.filter(({ object }) =>
    [object.schema, object.name].filter(Boolean).join(".").toLowerCase().includes(query)
  );
  const sourceList = (
    <section className="postgres-source-list" aria-labelledby={`${formId}-objects`}>
      <header className="postgres-pane-heading">
        <h3 id={`${formId}-objects`}>{t("dataLink.objects")}</h3>
        {connected && <span>{query ? `${visibleItems.length} / ${items.length}` : items.length}</span>}
      </header>
      {items.length > 0 && <div className="postgres-object-search">
        <i className="fa-solid fa-magnifying-glass" aria-hidden="true" />
        <input type="search" value={objectSearch} aria-label={t("postgresDataLink.searchObjects")}
          placeholder={t("postgresDataLink.searchObjects")} onChange={(event) => setObjectSearch(event.target.value)} />
      </div>}
      <div className="postgres-source-rows">
        {visibleItems.length === 0 ? (
          <div className="datalink-state" role="status">{!connected
            ? t("postgresDataLink.connectPrompt")
            : items.length === 0 ? t("postgresDataLink.noAccessibleObjects") : t("postgresDataLink.noMatchingObjects")}</div>
        ) : visibleItems.map((item) => {
          const { object, key } = item;
          const active = key === activeKey;
          const outcome = previewFor(item);
          return (
            <div key={key} className="postgres-source-row">
              <button type="button" className="postgres-object-button" aria-current={active ? "true" : undefined}
                aria-controls={`${formId}-columns-pane`} aria-disabled={isBusy}
                onClick={() => { if (!isBusy) void selectObject(item); }}>
                <i className={`fa-solid ${object.objectType === "view" ? "fa-eye" : "fa-table"}`} aria-hidden="true" />
                <span className="postgres-object-name" title={object.name}>{object.name}<small>{object.schema}</small></span>
                <i className="fa-solid fa-chevron-right" aria-hidden="true" />
              </button>
              {(item.selected || item.status !== "pending") && <div className="postgres-object-meta">
                {item.status !== "pending"
                  ? <span role="status">{t(`serverBatch.${item.status}`)}{item.rows !== undefined ? ` · ${item.rows.toLocaleString()}` : ""}</span>
                  : <>
                    <span>{item.selection ? t("postgresDataLink.selectedColumns", { count: countProjectedColumns(item.selection) }) : t("postgresDataLink.selectAllColumns")}</span>
                    {outcome?.result && <span className="is-ready">
                      <i className="fa-solid fa-check" aria-hidden="true" />
                      {t("postgresDataLink.previewReady")}
                    </span>}
                    {outcome?.error && <span className="server-batch-failure">{t("postgresDataLink.previewFailed")}</span>}
                  </>}
                {item.message && <small className="server-batch-failure">{item.message}</small>}
              </div>}
            </div>
          );
        })}
      </div>
    </section>
  );

  const content = (
    <section
      className={draft ? "datalink-workspace" : "sp-dialog datalink-dialog postgres-datalink-dialog"}
      aria-labelledby={`${formId}-heading`}
      onMouseDown={draft ? undefined : (event) => event.stopPropagation()}
    >
        {previewConnection && jobs.map(({ item, selection: jobSelection }) => (
          <AutomaticPreview key={item.key} connection={previewConnection} objectKey={item.key}
            object={item.object} selection={jobSelection} setPreviews={setPreviews} />
        ))}
        <header className="datalink-header">
          <div>
            <h2 id={`${formId}-heading`}>{saved ? saved.link.name : draftName ?? "DataLink"}</h2>
            <p>{connected
              ? isOdbc ? definition.odbcDsn?.name : `${definition.host}:${definition.port} / ${definition.database}`
              : draft ? null : t("connectionProfiles.localNote")}</p>
          </div>
          <span>{isOdbc ? "Windows ODBC" : connectorLabel}</span>
          {!draft && <button className="datalink-close" onClick={onClose} title={t("common.cancel")} aria-label={t("common.cancel")} disabled={isBusy}>
            <i className="fa-solid fa-xmark" aria-hidden="true" />
          </button>}
        </header>

        <div className="postgres-datalink-body">
          {connectionPanel}
          {error && (
            <div className="datalink-error postgres-error" role="alert">
              <strong>{error.category}</strong>
              <span>{error.message}</span>
            </div>
          )}
          <div className="postgres-browser">
            {sourceList}
            {selectionPanel}
            <main className="datalink-preview">
              <header className="postgres-preview-toolbar">
                <h3>{t("postgresDataLink.previewHeading")}</h3>
              </header>
              <div className="postgres-preview-content">
                {!saved && selectedItem?.selected && targetNameField}
                {filters}
                {joinPanel}
                {sqlPanel}
                {previewAction}
                {saved && !selectedItem && (
                  <section>
                    <strong>{saved.link.object.schema}.{saved.link.object.name}</strong>
                    <p>{saved.link.object.selection?.columns.join(", ")}</p>
                    {saved.link.object.selection?.filters.map((filter, index) => (
                      <div key={index}>{filter.column} {filter.operator === "equals" ? "=" : filter.operator === "atLeast" ? "≥" : "≤"} {filter.value}</div>
                    ))}
                  </section>
                )}
                {preview?.error && selectedItem ? (
                  <div className="datalink-error" role="alert">
                    <span>{preview.error.message}</span>
                    <button type="button" className="btn-text" disabled={isBusy} onClick={() => retryPreview(selectedItem.key)}>
                      {t("postgresDataLink.retryPreview")}
                    </button>
                  </div>
                ) : previewResult ? (
                  <>
                    <div className="datalink-preview-heading">
                      <div>
                        <h3>{previewResult.objectName}</h3>
                        <span>{t("dataLink.previewRows", { count: previewResult.rows.length, defaultValue: "{{count}} preview rows" })}</span>
                      </div>
                      {previewResult.truncated && <span>{t("dataLink.limited", { defaultValue: "Limited to 100 rows" })}</span>}
                    </div>
                    <div className="datalink-table-wrap">
                      <table className="datalink-table">
                        <thead><tr>{previewResult.columns.map((column) => <th scope="col" key={column.name}>{column.name}</th>)}</tr></thead>
                        <tbody>{previewResult.rows.map((row, rowIndex) => (
                          <tr key={rowIndex}>{row.map((value, columnIndex) => (
                            <td key={columnIndex} className={value === null ? "is-null" : ""}>{displayValue(value)}</td>
                          ))}</tr>
                        ))}</tbody>
                      </table>
                    </div>
                  </>
                ) : (
                  <div className="datalink-state postgres-preview-empty" role="status">{t(!hasOutputs(selection)
                    ? isOdbc ? "dataLink.selectObject" : "postgresDataLink.chooseColumns"
                    : needsManualPreview(selection) && selectedItem && manualPreviews[selectedItem.key] !== selection
                      ? "postgresDataLink.previewBeforeImport" : "dataLink.loadingPreview")}</div>
                )}
              </div>
            </main>
          </div>
        </div>

        <footer className="datalink-actions">
          <div className="postgres-import-status" role="status">
            <span>{batchProgress
              ? t("serverBatch.progress", batchProgress)
              : t("postgresDataLink.importSummary", {
                count: pendingItems.length,
                selection: t("postgresDataLink.selectedColumns", { count: selectedColumnCount }),
              })}</span>
            {!saved && nameConflict ? <small className="server-batch-failure" role="alert">{t("serverBatch.nameConflict")}</small>
              : !saved && awaitingPreview && <small>{t(previewFailed
                ? "postgresDataLink.fixPreviewBeforeImport" : "postgresDataLink.previewBeforeImport")}</small>}
          </div>
          {busy === "import" && !saved && <button className="btn-text" disabled={stopping} onClick={() => { stopRequested.current = true; setStopping(true); }}>
            <i className="fa-solid fa-stop" aria-hidden="true" /> {stopping
              ? t("serverBatch.stopping", { defaultValue: "Finishing current table..." })
              : t("serverBatch.stop", { defaultValue: "Stop after current table" })}
          </button>}
          {!draft && <button className="btn-text" onClick={onClose} disabled={isBusy}>{t("serverBatch.close", { defaultValue: "Close" })}</button>}
          {saved ? (
            <button className="btn-primary" onClick={() => void saveLink()} disabled={isBusy || readOnly || !linkName.trim() ||
              (!selection.customQuery && (selectedItem ? !previewResult : connectionChanged))}>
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
