# PostgreSQL DataLink review fixture

This disposable PostgreSQL database exercises column selection, server-side
filters, saved DataLinks, and reimport. The synthetic electronics manufacturer
dataset has 6,683,640 rows across 25 related tables in four schemas, plus a
measurement results view and the original 10,000 battery readings. The generated data is identical on
each fresh start.

| Schema | Example analysis |
| --- | --- |
| `operations` | Compare yield by product and shift. Investigate a temperature increase on work center 12 after April 1, 2025. |
| `quality` | Join measurements to inspection specifications on `product_id` and `feature_no` to calculate out-of-spec rates. Missing readings have a NULL measurement. |
| `supply` | Left join purchase order lines to receipts on `po_id` and `line_no` to identify unreceived lines and late deliveries. |
| `fulfillment` | Join shipments, sales order lines, and returns to compare delivery performance and return rates by product family. |

Start with `operations.production_lots` and `operations.lot_output` joined on
`lot_id` for a preview across approximately 120,000 lots. The left join keeps
lots with no reported output. For a large import, use
`operations.machine_telemetry`, which has 1,920,000 readings.

From a checkout with the project dependencies installed, run:

```sh
npm run fixture:datalink-postgres
```

The command needs installed PostgreSQL server and client binaries. If they
are outside PATH, set `STATSPG_POSTGRES_BIN` to their bin directory. If port
55432 is already in use, set `STATSPG_REVIEW_PORT` to a free port. Ctrl+C stops
the fixture and removes its temporary database. The fixture listens only on
IPv4 loopback and uses public test credentials. Allow time and free temporary
disk space for PostgreSQL to generate and index the data. The initialized
database used about 560 MB on PostgreSQL 16. Wait for
the fixture-ready message before connecting.

In another terminal run `npm run tauri -- dev`. In PostgreSQL DataLink, connect
to host `127.0.0.1`, port `55432` (or the chosen override), database
`statspg_review`, user `stats_reader`, and password
`statspg-fixture-reader`. Use TLS Disabled for this loopback fixture.

Select `public.cell_a_raw` and project `Rec#`, `Current (A)`, and
`Voltage (V)`. Filter `Rec#` to 1000 through 1999 inclusive. Preview shows a
sample. Import writes 4,000 rows. Save and reopen the project to check that the
DataLink is still available. Edit a destination cell, then reimport to check
the confirmation for replacing edited data.

Run the native integration test against the running fixture with:

```sh
STATSPG_REVIEW_PASSWORD=statspg-fixture-reader \
  cargo test --manifest-path src-tauri/Cargo.toml --locked --lib \
  project_v5_imports_only_previewed_postgres_selection -- --ignored
```

Pass the same `STATSPG_REVIEW_PORT` to the test if you changed the fixture port.

## Query builder acceptance cases

The fixture also contains two small synthetic table groups for query builder
acceptance. Its initialization asserts the following reference SQL row counts;
compare both the DataLink preview and imported table against them:

| Base and joined source | Keys | INNER rows | LEFT rows |
| --- | --- | --- | --- |
| `public.cells` and `public.cells_meta` | `cell_id` | 2 | 3 |
| `public.cycler_test_data` and `public.cycler_test_data_cycle_stats` | `cell_id`, `cycle_no` | 3 | 4 |

Project `serial` and an aliased joined `batch` in the first case. LEFT keeps
`CELL-003` with NULL batch. In the second case, project `cell_id`, `cycle_no`,
`sample_no` and joined `capacity`; add both join keys. The unmatched reading
is cell 2, cycle 1. An INNER join with joined `capacity >= 97` returns two
rows. A LEFT join with the same post-join filter also returns two rows,
because the filter removes NULL/unmatched joined values.

After each preview, import, save and reopen the project and confirm that the
join type, keys, output aliases and typed filters are retained. Switching away
from an unsaved DataLink workspace and reconnecting must retain its definition
but require a new preview before importing.

Native application and live PostgreSQL acceptance for the December 9 conflict
reconciliation are intentionally deferred to another device; the original
10,000-row fixture, manufacturing data and integration-test commands above
remain available.
