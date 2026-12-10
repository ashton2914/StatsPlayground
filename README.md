# StatsPlayground
An ultra-lightweight, open-source, and extensible data analysis tool.

Official website: https://statsplayground.org

## Contributing

Read [AGENTS.md](AGENTS.md) and the [development workflow](docs/standards/development-workflow.md)
before contributing with an AI coding client. Tasks can start from a GitHub issue
or an Azure DevOps work item.

## PostgreSQL DataLink SQL

The DataLink workspace keeps the source browser and original column/filter/join
builder available alongside a custom SQL editor. **Show generated SQL** displays
the connector's source statement and typed bound parameters. The separately
labelled preview wrapper adds a bound fetch limit: at most 100 displayed rows
plus one row used only to detect truncation. This wrapper is never saved as the
source query.

Enable **Use custom SQL** to edit or paste one result-producing PostgreSQL query.
Use numbered placeholders (`$1`, `$2`, ...) and define each parameter as `text`,
`int8`, `float8`, or `bool`; values are strings (preserving 64-bit integers) or
typed `NULL`. Validation rejects multiple statements, mutating CTEs, `SELECT INTO`,
locking clauses, mismatched placeholders and invalid parameter values.
**Validate SQL**, editing and saving do not execute the query. Preview/import are
separate explicit actions; edits invalidate the previous preview.

Saved DataLinks retain their builder selection and versioned custom query in
the native project. Workspace drafts can retain incomplete SQL. Legacy
single-object and builder-only definitions remain supported. PostgreSQL
connections use read-only transactions, a 30-second statement timeout and a
5-second lock timeout. Use a least-privilege read-only database account; these
controls are not a sandbox for untrusted server-side functions or extensions.

## Saved DataLink refresh

The Table Directory offers **Refresh** for one saved link and **Refresh all
DataLinks** for the open native project. Both desktop and MCP use the same guarded
native replacement operation. Refresh All takes a finite snapshot (at most 1,000
links), processes table IDs sequentially, and reports each result. Stop preserves
already committed items; unattempted items are labelled separately.

Compatible refreshes preserve table and column identity, so existing Analysis
bindings remain intact. Snapshot data and the last-successful-refresh time commit
together. Source errors, cancellation, incompatible ordered column names/types,
local edits and stale revision guards leave the old snapshot and timestamp intact.
Older links show no refresh time until their first successful refresh.

Missing credentials open the existing desktop DataLink entry flow for a single
refresh. Only the desktop's explicit replacement action can replace local edits.
Bulk refresh and MCP never replace local edits or accept passwords, source/query
overrides or caller-supplied success timestamps.

MCP tools: `statsplayground_data_link_list`, `statsplayground_data_link_refresh`,
and `statsplayground_data_link_refresh_all`. Mutations require
`control.expectedProjectRevision`; single refresh also requires `tableId`,
`expectedLinkRevision`, and `expectedGeneration` from the list result. Missing
device-local credentials return a structured per-link outcome rather than a
password prompt. An uncertain native receipt stops the batch until persistence
recovery establishes the result.

MCP Stop and deadlines still cancel the active source after earlier items commit.
The response retains those committed outcomes; if completion cannot be confirmed
within the broker grace period, it reports `outcome_uncertain` rather than implying
that committed changes were rolled back.

Run `npm run test:datalink-refresh-bridge` for the native broker unit tests and
cross-language cancellation/deadline regressions through the real application
runtime, persistence coordinator, bridge and broker. Its isolated Rust fixture
imports the production broker/models but substitutes the unused Tauri desktop
adapter and application error wrapper. Sources/persistence transport are seeded
test doubles; this is not desktop, DuckDB, live-source or OS-vault acceptance.

## DataLink diagnostics

StatsPlayground writes DataLink diagnostic events to `~/.statsplayground/datalink.log`
by default. If you encounter a problem, reproduce it and attach the log to your
support report. At 5 MiB the app rotates the active log to
`datalink.previous.log`, keeping one previous file.

Logs stay on your device. Each event includes the app version, connector, operation
ID, timing, and result. Failed operations also include the failure stage and
reason, plus SQLSTATE, native driver codes, or operating-system error codes when
available. For example, PostgreSQL SQLSTATE `28P01` identifies a password rejection,
while an I/O kind of `ConnectionRefused` indicates the connection was refused
before authentication. Drivers may report only a generic status for some failures.

Credentials, raw driver messages, connection strings, SQL, file paths, and database
contents are excluded. To disable logging, launch StatsPlayground with the
environment variable `STATSPLAYGROUND_LOG=off`.

## MCP Command Layer (Phase 1)

- Default-off: the MCP server is stopped until manually started from the app MCP management panel.
- Runtime endpoint: each start binds a random loopback URL in the form `http://127.0.0.1:<port>/mcp`.
- Rotating token: each start generates a new bearer token; stopping the server revokes the token.

### Streamable HTTP Client Configuration

Use any Streamable HTTP compatible MCP client with:

- Endpoint: app-provided loopback endpoint.
- Header: `Authorization: Bearer <token-from-app>`.
- Protocol header: `MCP-Protocol-Version: 2025-11-25`.

The app intentionally keeps endpoint/token out of logs until users explicitly copy them in the MCP panel.

### Command Safety and File Output Semantics

- CSV export uses authorized roots only.
- Callers must provide `{ rootId, relativePath }`; absolute output paths are rejected.
- Overwrite uses in-app confirmation semantics.
- Snapshot behavior matches current manual app semantics; Phase 1 does not broaden snapshot scope.

### Expected Errors

- `app_not_ready`: MCP dispatcher not available yet.
- `401`: missing or invalid bearer token.
- `403`: hostile or disallowed origin/host.
- `revision_conflict`: stale mutation control revision.

### Phase 1 Exclusions

Phase 1 intentionally excludes MCP resources/prompts/sampling/tasks and any automatic remote exposure. The surface is loopback-only Streamable HTTP tool calls for command-layer operations.
