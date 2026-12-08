# Core control charts

**Analyze → Quality Engineering → Control Charts** creates a shared Analysis
document. Choose I–MR, X-bar R, X-bar S, Run, P, NP, C or U. Edit Inputs changes
the statistical revision; only definitions and presentation identity are saved.
The same create/update/run commands are available through MCP.

Calculations run in Rust. Charts use the shared Analysis shell, tables and graph
frames, following MSA and Distribution. Graph Builder editing and report embeds
are explicitly unsupported in this initial core increment.

## Inputs and ordering

Use numeric measurements or counts. Default order is the stable table row order;
an optional numeric order column sorts observations with stable row-order ties.
Missing or non-finite role values are errors, never silently excluded. This
prevents moving ranges from bridging omitted measurements. The limit is 100,000
observations; at least two observations are required.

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

All limits are Phase I estimates from the current data. I–MR uses successive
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
Supplementary run rules, overdispersion corrections, Phase II/frozen limits and
automatic baseline selection are not implemented. Control limits are not
specification limits; short baselines require review.

References: NIST/SEMATECH
[Shewhart control charts](https://www.itl.nist.gov/div898/handbook/pmc/section3/pmc3.htm),
[X-bar and R/S charts](https://www.itl.nist.gov/div898/handbook/pmc/section3/pmc321.htm)
and [attribute charts](https://www.itl.nist.gov/div898/handbook/pmc/section3/pmc33.htm).
