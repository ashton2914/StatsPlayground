---
name: sp-process-screening
description: Use when a user asks to screen or prioritize multiple continuous process characteristics, compare Individuals and moving-range signals, or identify characteristics needing investigation in StatsPlayground. Use the existing sp-mcp analysis tools; this is not DOE screening or specification-based capability ranking.
---

# Screen continuous process characteristics

## Establish evidence and applicability

1. Inspect the open project with `statsplayground_project_inspect`. List tables
   with `statsplayground_table_list`, following pagination, then describe the
   selected dataset with `statsplayground_table_describe`.
2. Use the user's actual supplied or selected data. If it is unavailable, ask
   for it and stop data-dependent analysis. Do not generate replacement data.
3. Agree the continuous measurement columns and meaningful observation order.
   Numeric IDs are not measurements. Preserve source ID/name/generation, column
   names, provided units and sampling context. The first release supports 1–64
   continuous characteristics, at most 100,000 rows, and an optional distinct
   numeric order column. Without it, dataset row order is used; order ties use
   dataset row order. Missing/non-finite order values block execution.
4. Explain the baseline: separate Phase I I–MR limits estimated from each
   complete series, not historical limits or specification limits. Subgrouped
   charts, additional signal rules and capability ranking are not supported here.

## Create, run and verify identity

Adapt this illustrative configuration to observed IDs and column names; it is
not evidence that a source exists:

```json
{
  "analysisKind": "processScreening",
  "sourceDatasetId": "<observed dataset ID>",
  "draft": {
    "name": "Process Screening",
    "definition": {
      "kind": "processScreening",
      "responses": [{"name": "Length", "type": "continuous"}],
      "order": null
    }
  }
}
```

Call `statsplayground_analysis_create`, preserve the returned analysis ID and
configuration revision, then call `statsplayground_analysis_run` with
`{"analysisId":"<returned analysis ID>"}`. Creation only stores the definition.
Require `data.state.status == "success"` and matching analysis ID, dataset ID,
generation and configuration revision before interpreting the result. A
successful tool envelope can still contain a domain execution error.

For editing, get the current analysis using `statsplayground_document_get`.
Use `statsplayground_analysis_update` with the observed `analysisId`,
`analysisKind`, `expectedConfigRevision` and complete replacement
`draft.definition`. Re-read/reconcile conflicts and rerun after changes.

## Interpret returned evidence

- Read `data.state.result.totalRows` and `characteristics[]`. Preserve each
  `field`, `status`, `rank`, `observations`, `missing` and `nonFinite`.
- `assessable` rows provide `mean`, Individuals `lower`/`upper`,
  `movingRangeUpper`, `individualsSignals`, `movingRangeSignals` and
  `signalPercent`. These are Rust-computed values; do not reconstruct statistics
  from previews or substitute a frontend calculation.
- The existing I–MR method uses mean ± 3 × average moving range / 1.128 and
  moving-range UCL 3.267 × average moving range. Points exactly on limits are
  not beyond-limit signals.
- Rankings use Individuals signal percentage descending, then Individuals
  signal count descending, then characteristic name ascending. Moving-range
  signals are separate diagnostics, not the ranking denominator.
- `invalidValues`, `insufficient`, `zeroVariation` and `calculationError` are
  explicit unranked outcomes, not zero signals or passes. A characteristic with
  any missing/non-finite measurement is not computed; gaps are not bridged.
- Preserve returned `warnings` and any `error` message. Calculation failures
  retain their actual reason and are not ordinary zero-signal outcomes.
- Report units in their source context; do not compare raw magnitudes across
  unlike units. Do not claim causation, stability, acceptance or specification
  compliance from rankings or absence of signals. Confirm independent continuous
  measurements and adequate, representative baseline data with the user.

Summarize source/settings, ranked investigation priorities, unavailable
characteristics and limitations. Cite actual returned result fields and source
identity. A narrative report can use the existing report tools when requested,
but live Process Screening embeds and Graph Builder editing are not supported.
Save only through the user's authorized project-save workflow; never claim an
unsaved analysis was persisted to disk.
