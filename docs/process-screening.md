# Process Screening

Open **Analyze > Quality Engineering > Process Screening** with a dataset
selected. Choose 1–64 continuous measurement columns and, optionally, a distinct
numeric observation-order column. Maximum input size is 100,000 rows. Numeric
identifiers should not be treated as measurements.

## Method and ranking

The Rust screening service reuses the control-chart I–MR calculation. Each
complete characteristic gets its own Phase I baseline: Individuals limits are
the mean plus/minus three times the average moving range divided by 1.128;
the moving-range upper limit is 3.267 times the average moving range. Only
points strictly outside the limits are counted.

The numeric order column sorts ascending, with dataset row order and row ID
breaking ties. Without an order column, dataset row order is used. Missing or
non-finite order values are errors. Sampling order matters; this is not an
unordered distribution comparison.

Assessable characteristics rank by Individuals beyond-limit percentage
descending, then signal count descending, then characteristic name ascending
(Rust string ordering, independent of UI locale). Moving-range signals are
displayed separately. Counts, limits and a ranked percentage chart retain the
characteristic's source column identity. Measurement units remain those of the
source columns; no unit conversion or cross-characteristic pooling is performed.

## Explicit unavailable outcomes

- Any missing/non-finite measurement leaves that characteristic unranked, with
  finite, missing and non-finite counts displayed. No rows are silently excluded
  and moving ranges never bridge missing observations.
- Fewer than two complete observations, zero/unresolved variation, or numerical
  overflow leave the characteristic unranked with an explicit status.
- Unknown/non-numeric/stale column identities, duplicate roles, stale dataset
  generations and oversized input are errors, not partial successful analyses.

No signals does not establish stability. Rankings prioritize investigation; they
do not identify proven causes, accept a process, or establish specification
compliance. Review continuous-data assumptions, independence, sampling context
and baseline adequacy before interpreting.

## Integration and boundaries

The Analysis workspace supports create, edit, rerun, folders, history and project
save/open. Only authored definitions and presentation are persisted; results are
recomputed with the shared stale-result fence.

The approved `statsplayground_analysis_create`, `statsplayground_analysis_update`
and `statsplayground_analysis_run` MCP tools use `analysisKind: "processScreening"`.
The bundled [process-screening skill](../built-in-skills/sp-process-screening/SKILL.md)
guides source discovery, setup, identity checks and interpretation. Graph Builder
editing and live report embedding are explicitly unsupported in this release.
Specification/capability ranking, historical limits, subgrouped methods,
additional signal rules and DOE screening are outside scope.

## Verification

Synthetic backend tests compare limits and signals to the existing I–MR
implementation and a hand-calculated reference, with ranking, ordering,
missing/non-finite, zero-variation and invalid-identity cases. Archive and Rust
MCP tests cover actual persisted/transport shapes. TypeScript contracts cover
stale fences, persisted edits, localization and UI/MCP application-command parity;
component tests cover setup, errors, keyboard handling and constrained layouts.

Run `npm run test:process-screening`, the shared `npm run test:analysis` gate,
`npm run build`, and the focused Rust `process_screening` tests plus
`analysis_kind_manifest_matches_validator_contracts`. These automated checks
are not independent statistical-tool benchmarking or native/user acceptance.
