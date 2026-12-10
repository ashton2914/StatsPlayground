import type { AuthenticationType, ConnectorKind, OdbcDsnRef, PostgresQueryDefinition, PostgresSelection, TlsMode } from "@/types/dataLink";
import { createServerConnectionDefinition } from "./serverConnectionDefaults";

export const DATA_LINK_DRAFTS_SETTING = "dataLinkDrafts";

export interface DataLinkObjectDraft {
  selected?: boolean;
  targetName?: string;
  selection?: PostgresSelection;
  customQueryDraft?: PostgresQueryDefinition;
}

export interface DataLinkDraft {
  id: string;
  connector?: ConnectorKind;
  authenticationType?: AuthenticationType;
  odbcDsn?: OdbcDsnRef;
  connectionProfileId?: string;
  host: string;
  port: string;
  database: string;
  username: string;
  tlsMode: TlsMode;
  rootCertificate: string;
  timeout: string;
  objects: Record<string, DataLinkObjectDraft>;
}

export function createDataLinkDraft(id: string): DataLinkDraft {
  const defaults = createServerConnectionDefinition("postgresql", false);
  return {
    id,
    host: defaults.host,
    port: String(defaults.port),
    database: defaults.database,
    username: "stats_reader",
    tlsMode: "disabled",
    rootCertificate: defaults.tlsRootCertificatePem ?? "",
    timeout: String(defaults.connectTimeoutSeconds),
    objects: {},
  };
}


// Keep validation separate from the stored draft so an incomplete number can be restored.
export function parseDataLinkDraftInteger(value: string): number {
  return /^\d+$/.test(value) ? Number(value) : 0;
}
