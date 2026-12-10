export interface SourceColumn {
  name: string;
  sourceType: string;
  nullable: boolean;
  primaryKey: boolean;
  precision: number | null;
  scale: number | null;
}

export type ConnectorKind = "sqlite" | "postgresql" | "mysql" | "sqlServer" | "odbc";

export type AuthenticationType = "usernamePassword" | "windows" | "entraId";

export type TlsMode = "disabled" | "required" | "verifyCa" | "verifyFull";

export interface ConnectionDefinition {
  connector: ConnectorKind;
  host: string;
  port: number;
  database: string;
  authenticationType: AuthenticationType;
  tlsMode: TlsMode;
  tlsRootCertificatePem?: string;
  connectTimeoutSeconds: number;
  odbcDsn?: OdbcDsnRef;
}

export interface OdbcDsnRef {
  name: string;
  scope: "user" | "system";
  driver: string;
}

export interface OdbcDataSource extends OdbcDsnRef {
  supported: boolean;
  unavailableReason?: string;
}

export interface ConnectionProfile {
  id: string;
  revision: number;
  name: string;
  definition: ConnectionDefinition;
  username: string;
}

export interface ProfileWrite {
  id?: string;
  expectedRevision?: number;
  name: string;
  definition: ConnectionDefinition;
  username: string;
}

export interface ConnectionCredentials {
  username: string;
  password: string;
  profileId?: string;
  useStoredPassword?: boolean;
}

export type SourceObjectType = "table" | "view";

export interface PostgresSelection {
  customQuery?: PostgresQueryDefinition;
  columns: string[];
  filters: PostgresFilter[];
  joinPlan?: { version: 1; joins: PostgresJoin[] };
}

export interface PostgresQueryParameter {
  type: "text" | "int8" | "float8" | "bool";
  value: string | null;
}

export interface PostgresQueryDefinition {
  version: 1;
  sql: string;
  parameters: PostgresQueryParameter[];
}

export interface PostgresQueryDescription {
  sql: string;
  parameters: PostgresQueryParameter[];
  previewSql: string;
  previewLimit: number;
  previewFetchLimit: number;
}

export interface PostgresFilter {
  column: string;
  operator: "equals" | "atLeast" | "atMost";
  value: string;
}

export interface PostgresJoin {
  source: SourceObjectRef;
  kind: "inner" | "left";
  keys: { base: string; joined: string }[];
  columns: { column: string; output: string }[];
  filters: PostgresFilter[];
}

export interface SourceObjectRef {
  selection?: PostgresSelection;
  catalog: string | null;
  schema: string | null;
  name: string;
  objectType: SourceObjectType;
}

export interface ConnectorCapabilities {
  supportsViews: boolean;
  supportsPrimaryKeys: boolean;
  supportsCustomQuery: boolean;
  supportsCancellation: boolean;
}

export type DataLinkErrorCategory =
  | "network"
  | "authentication"
  | "tls"
  | "permission"
  | "query"
  | "conversion"
  | "storage"
  | "cancelled";

export interface DataLinkError {
  category: DataLinkErrorCategory;
  code?: string;
  message: string;
}

export interface SourceObject {
  name: string;
  objectType: "table" | "view";
  columns: SourceColumn[];
}

export interface PreviewResult {
  objectName: string;
  columns: SourceColumn[];
  rows: unknown[][];
  truncated: boolean;
}

export interface SqliteImportSelection {
  sourceName: string;
  targetName: string;
  action: "create" | "append" | "skip";
}

export interface ImportTableSummary {
  sourceName: string;
  targetName: string;
  action: "create" | "append" | "skip";
  rowsWritten: number;
}

export interface ImportSummary {
  status: "completed" | "failed" | "cancelled";
  imported: ImportTableSummary[];
  skipped: ImportTableSummary[];
  failedTable: string | null;
  error: string | null;
  totalRowsWritten: number;
}

export interface ImportProgress {
  tableName: string;
  tableIndex: number;
  tableTotal: number;
  rowsDone: number;
  rowsTotal: number;
}


export interface SavedDataLink {
  version: 1;
  name: string;
  definition: ConnectionDefinition;
  username: string;
  object: SourceObjectRef;
  importedGeneration: number;
  sourceDraftId?: string;
  lastSuccessfulRefreshAt?: string | null;
  connectionProfileId?: string;
}

export interface DataLinkListItem {
  tableId: string;
  name: string;
  tableName: string;
  linkRevision: number;
  generation: number;
  locallyModified: boolean;
  lastSuccessfulRefreshAt: string | null;
}

export interface DataLinkListResult {
  items: DataLinkListItem[];
  projectRevision: number;
}

export interface DataLinkRefreshInput {
  tableId: string;
  expectedLinkRevision: number;
  expectedGeneration: number;
}

export interface DataLinkRefreshOutcome {
  tableId: string;
  status: string;
  rowsWritten: number | null;
  lastSuccessfulRefreshAt: string | null;
}

export interface DataLinkRefreshAllResult {
  outcomes: DataLinkRefreshOutcome[];
  refreshed: number;
  stopped: boolean;
}

export interface DataLinkRefresh {
  tableId: string;
  expectedRevision: number;
  expectedGeneration: number;
  replaceModified: boolean;
}
