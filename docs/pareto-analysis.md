# Pareto Analysis

**Analyze > Quality Engineering > Pareto Analysis** creates a saved Analysis.
Choose a defect category and optionally a numeric frequency column. Without
frequencies, each source row counts once. Edit Inputs uses the same revisioned
commands as MCP. Report insertion supports live Pareto embeds.

Rust aggregates occurrences by exact category text, sorts by decreasing count,
and breaks ties by category text (case-sensitive Unicode order, not locale
collation). Labels are not trimmed or merged; null and whitespace-only labels
are errors. Numeric columns can be used as category labels.

Frequencies must be finite, nonnegative integers. Zero-count categories remain
visible. Frequencies and their total cannot exceed 9,007,199,254,740,991 (the
maximum exact JavaScript integer). Fractional DECIMAL values are validated before
numeric conversion. Empty data and an all-zero total are errors. Missing or
invalid inputs are never silently excluded. The initial workflow supports up to
100,000 source rows and explicitly rejects larger inputs rather than truncating.

For category count `n` and total `N`, percent is `100 * n / N`; cumulative
percentage uses the cumulative count over the same full total. Count bars use
the left axis and cumulative percentages use a fixed 0-100% right axis.
Highlighted bars are the smallest leading set reaching or exceeding 80%,
including the crossing category. Exact 80% boundaries do not highlight the next
category. This guide does not imply the data follow an 80/20 law or establish
causation, process stability, significance, or a statistical control limit.

The ranked table pages through all categories in groups of 50. Charts with more
than 20 categories support horizontal navigation; percentages always use the
full total, never the zoomed subset. No top-N or Other aggregation is applied.
Only definitions and presentation identity are saved, not computed results.
Graph Builder editing, cost weighting, grouping facets, and inference are not
part of this workflow. The UI follows Control Charts input controls and the
shared Analysis presentation, theme, and accessibility patterns.
