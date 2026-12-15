# Control charts

**Analyze → Quality Engineering → Control Charts** creates a shared Analysis
document. Choose I–MR, X-bar R, X-bar S, Run, P, NP, C, U, EWMA or CUSUM. Edit Inputs changes
the statistical revision; only definitions and presentation identity are saved.
The same create/update/run commands are available through MCP.

Calculations run in Rust. Charts use the shared Analysis shell, tables and graph
frames, following MSA and Distribution. Graph Builder editing and report embeds
remain explicitly unsupported.

## Inputs and ordering

Use numeric measurements or counts. Default order is the stable table row order;
an optional numeric order column sorts observations with stable row-order ties.
Missing or non-finite role values are errors, never silently excluded. This
prevents moving ranges from bridging omitted measurements. The limit is 100,000
observations; at least two observations are required for the eight core charts.
Historical EWMA/CUSUM accept one or more individual observations.

X-bar charts require at least two contiguous, equal-sized subgroups, each with
at least two measurements. A closed subgroup ID cannot reappear. X-bar R
supports sizes 2–10. X-bar S supports larger balanced subgroups.

P and NP take counts of **nonconforming units**, not percentages or defect counts,
and positive integer inspected sample sizes. Counts cannot exceed inspected
size. P permits variable sizes; NP requires a constant size. C takes integer
defect counts with equal inspection opportunity. U takes integer defect counts
and positive, potentially varying opportunity (units, area or time). Opportunity
can be a constant or numeric column.

## Estimation

The eight core charts use Phase I estimates from the current data. I–MR uses successive
absolute differences, sigma = average MR / 1.128 and MR UCL = 3.267 × average MR.
X-bar R uses standard NIST/SEMATECH A2, D3 and D4 factors. X-bar S uses unbiased
c4-based estimates with sample standard deviations. These control-chart factors
are shared with MSA.

P uses pooled p = sum(nonconforming) / sum(inspected); NP plots n × pooled p.
C uses the mean count. U uses sum(defects) / sum(opportunity). Three-sigma limits
use binomial or Poisson normal approximations, not exact distribution quantiles.
Lower count/rate limits are bounded by zero; binomial limits respect their
physical upper bound. Zero estimated variation produces coincident limits and
an explicit warning.

By default, only points **strictly beyond** limits are flagged. I–MR optionally
supports supplementary tests as described below. Run Charts use a median
centerline without control limits, run tests or three-sigma signals.
Supplementary rules for other chart types, overdispersion corrections, historical/frozen limits for
the eight core charts, and automatic baseline selection are not implemented. Control limits are not
specification limits; short baselines require review.

## Historical EWMA and CUSUM

These are individual-observation monitoring charts, **not estimates fitted to the
displayed data**. Enter a finite historical target mean `mu0` and a finite positive
historical process standard deviation `sigma`. Both inputs start blank. Establish
these parameters from an independently reviewed, representative in-control process;
do not substitute specification limits, a tolerance, or a subgroup sample size.
The supplied sigma describes the individual observations being monitored.
## I–MR engineering diagnostics

Edit Inputs offers beyond-limit-only (the unchanged legacy/default behavior),
Nelson and Western Electric presets, and individual rule checkboxes. Nelson
selects tests 1–8 below; Western Electric selects 1, 5, 6 and a same-side run of
8 instead of Nelson's 9. Supplementary normal-zone rules apply **only to
Individuals**. MR retains its own beyond-limit test; its distribution is not
treated as normal.

| Test | Exact predicate |
| --- | --- |
| 1 | One value strictly outside mean ± 3 sigma |
| 2 | 9 consecutive values strictly on the same side of the mean |
| 3 | 6 consecutive values strictly increasing or decreasing |
| 4 | 14 consecutive values strictly alternating up and down |
| 5 | At least 2 of 3 values strictly beyond 2 sigma on the same side |
| 6 | At least 4 of 5 values strictly beyond 1 sigma on the same side |
| 7 | 15 consecutive values strictly inside mean ± 1 sigma |
| 8 | 8 consecutive values strictly outside mean ± 1 sigma, either or both sides |

Every full sliding window is evaluated, including overlapping windows. A hit
marks the window's **endpoint**, not every value in the window. Rule-hit counts
and unique flagged endpoints are separate; neither is a count of independent
process episodes. Equality does not exceed a zone boundary. Ties break trends
and alternation; center-line values break same-side runs. With zero estimated
sigma, zone tests are disabled and the existing zero-variation warning remains.
Additional rules increase false alarms. No detected signal is not proof of
stability, especially with a short, autocorrelated or non-normal Phase I baseline.

The summary above the charts shows the mean, average moving range, estimated
sigma, both panels' limits and separate signal/specification counts. Display
formatting is locale-aware with up to six significant digits; internal results
remain full precision. Observation indices follow the actual configured order,
not row IDs. The paired charts share one legend. Slider navigators start hidden;
enable them in Edit Inputs. Mouse/touch inside-zoom remains available.

Measurement name, units and source context are optional user inputs (up to 256
characters); absent units remain unavailable, and the table name is the default
source label. Select up to six timestamp, lot or other metadata columns.
Rule evidence is grouped into collapsed rule rows with full hit and episode
counts. Expanding a rule shows its episode windows: overlapping windows within
that rule merge transitively, but adjacent non-overlapping windows and windows
from different rules do not. This is presentation only; original hit counts,
flagged endpoints and raw AI evidence stay unchanged. Every triggered rule is
listed, with **Show more episodes** and **More observations** revealing details
beyond the first 30 episodes per rule or flagged observations per episode.

Click a point or select a flagged observation in an episode's **Inspect** menu for keyboard-accessible
investigation. Source rows are fetched on demand: at most two rows and eight
columns, with each text cell limited to 256 characters and truncation indicated.
The response is fenced by analysis identity, revision, request fingerprint,
dataset generation and selection token. Changing the source masks prior
inspection immediately; missing metadata is never fabricated.

Optional finite LSL/USL must satisfy LSL < USL when both are supplied.
Specification lines are dotted and appear on Individuals only. Exceedances
are counted separately and do not alter estimates, limits or rule signals.

**Copy AI interpretation evidence** creates a bounded, structured packet for
the user's existing MCP-connected assistant: identity, engineering context,
estimates/limits, full counts, the first 30 rule windows, and up to 10 MR
examples. Truncation is explicit. Copying is user-initiated; nothing is sent to
an AI provider automatically, and the report does not pretend to generate AI.
Paste the packet into that assistant to generate the engineering interpretation.
The built-in MCP guide requires verifying the current study and source first,
citing windows/row evidence, disclosing assumptions, and presenting
investigations as hypotheses rather than root-cause or acceptance claims.

All settings use the existing optional `definition.imr` contract and survive
save/reopen. Older definitions without that property retain their behavior.
Computed diagnostics and inspection results are never saved in the project.
Switching to another chart type removes I–MR-only settings.

Rule reference: [NIST/SEMATECH variables control charts and WECO rules](https://www.itl.nist.gov/div898/handbook/pmc/section3/pmc32.htm).
Nelson test numbering follows Lloyd S. Nelson, *The Shewhart Control Chart—Tests
for Special Causes*, Journal of Quality Technology 16(4), 1984, pp. 237–239.
The strict tie/zone conventions and endpoint marking above define this
implementation explicitly.

Subgroup and sample-size-column roles are unavailable for these methods.

The existing Control Charts dialog and shared Analysis results are the UI
reference. Inputs, method settings, assumptions, flagged-point counts and chart
data remain in that workflow; errors stay inline. Switching between EWMA and
CUSUM retains the historical baseline but initializes the newly selected method's
parameters. Switching to a core chart removes memory-chart settings.

### EWMA

With `0 < lambda <= 1` and positive limit multiplier `L`:

```
z0 = mu0
zt = lambda * xt + (1 - lambda) * z(t-1)
width(t) = L * sigma * sqrt(lambda / (2 - lambda) * (1 - (1 - lambda)^(2*t)))
LCL(t) = mu0 - width(t)
UCL(t) = mu0 + width(t)
```

The first plotted point is `z1`; no synthetic initialization observation is
plotted. Limits use **finite-time startup variance**, widening toward the
steady-state limits. They are not fixed three-sigma limits on the raw
measurements. `lambda = 1` gives the original measurements with limits
`mu0 +/- L * sigma`. An equivalent standard-deviation recurrence,
`spread(t) = hypot((1 - lambda) * spread(t-1), lambda)`, starts at zero
and avoids cancellation and squared underflow. Limit factors are multiplied
smallest-by-largest first to avoid intermediate overflow. Nonfinite results and
unrepresentable, collapsed limits are errors.
Default starting settings: `lambda = 0.2`, `L = 3`.

### Two-sided tabular CUSUM

With positive reference value `k` and decision interval `h`, both in **sigma
units**:

```
Cplus(0) = Cminus(0) = 0
yt = (xt - mu0) / sigma
Cplus(t) = max(0, Cplus(t-1) + yt - k)
Cminus(t) = max(0, Cminus(t-1) - yt - k)
```

Separate upward and downward panels display nonnegative accumulators, each
signaling only when **strictly greater than h**. Equality is not a signal. There
is no head start or automatic reset after a signal. Consecutive flagged points
can belong to one episode: counts are flagged points, not independent episodes.
Default starting settings: `k = 0.5`, `h = 5`.

### Assumptions and persistence

Defaults are application starting values, not universal acceptance thresholds or
an average-run-length guarantee. Review settings for the intended shift size and
false-alarm behavior. These charts assume independent, normally distributed
individual measurements and a stable sigma. Baseline estimation/selection,
subgroup adjustment, V-masks, ARL design, supplemental rules and automatic
post-signal restarts are not implemented. They do not show the core charts'
Phase I or short-estimated-baseline warnings.

Changing inputs or source data replays the **entire ordered series** from its
initial state; this is not a streaming accumulator carried across runs. Save/open
persists method settings, not computed statistics or accumulator state. Earlier
definitions without `memory` remain valid. EWMA/CUSUM require a matching tagged
`definition.memory` object through UI/MCP, Rust execution and archive validation:

```json
{"method":"ewma","targetMean":50,"sigma":2.0539,"lambda":0.3,"limitMultiplier":3}
```

```json
{"method":"cusum","targetMean":325,"sigma":0.635,"referenceValue":0.5,"decisionInterval":6.6077}
```

Unknown, missing, nonfinite, incompatible or nonpositive method parameters are
rejected. Memory settings on a core chart are rejected. The NIST EWMA fixture
checks the published rounded statistics but uses the finite-time limits above,
not the example's asymptotic limits. The NIST CUSUM fixture uses the standard
deviation of its supplied observations, `0.635`, and first signals at point 14.

References: NIST/SEMATECH
[Shewhart control charts](https://www.itl.nist.gov/div898/handbook/pmc/section3/pmc3.htm),
[X-bar and R/S charts](https://www.itl.nist.gov/div898/handbook/pmc/section3/pmc321.htm)
and [attribute charts](https://www.itl.nist.gov/div898/handbook/pmc/section3/pmc33.htm);
[EWMA](https://www.itl.nist.gov/div898/handbook/pmc/section3/pmc324.htm)
and [tabular CUSUM](https://www.itl.nist.gov/div898/handbook/pmc/section3/pmc313.htm).
