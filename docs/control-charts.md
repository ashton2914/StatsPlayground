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

Only points **strictly beyond** limits are flagged. Run Charts use a median
centerline without control limits, run tests or three-sigma signals.
Supplementary run rules, overdispersion corrections, historical/frozen limits for
the eight core charts, and automatic baseline selection are not implemented. Control limits are not
specification limits; short baselines require review.

## Historical EWMA and CUSUM

These are individual-observation monitoring charts, **not estimates fitted to the
displayed data**. Enter a finite historical target mean `mu0` and a finite positive
historical process standard deviation `sigma`. Both inputs start blank. Establish
these parameters from an independently reviewed, representative in-control process;
do not substitute specification limits, a tolerance, or a subgroup sample size.
The supplied sigma describes the individual observations being monitored.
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
