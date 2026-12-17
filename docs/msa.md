# Measurement System Analysis

Analyze → Quality Engineering → Measurement System Analysis creates a shared
Analysis document. Definitions, not computed outputs, are saved in projects.
Editing increments the configuration revision; source changes invalidate results.
The same create/update/run/report lifecycle is available through sp-mcp, with
the bundled `sp-msa-analyze` skill.

Every assigned role must use a distinct, nonempty column. Invalid role selections
are rejected before changing the document. Apply closes the editor only after
the project acknowledges the save; a save failure stays visible beside Apply so
the inputs can be corrected and retried. A previously rejected draft can be
replaced by queued corrections only after its operation is confirmed cancelled,
without reordering intervening project mutations.

## Study models

The primary launcher uses the following order:
**MSA Method** (EMP (Evaluating the Measurement Process), Gauge R&R, Type 1
Gauge), **Chart Dispersion Type** (Range, Standard Deviation), then **Model
Type** (Main, Crossed, Crossed with Two Factor Interactions, Nested, Crossed
then Nested (3 Factors Only), Nested then Crossed (3 Factors Only)).
New launches default to EMP / Range / Crossed. Type 1 uses its own reference
value and repeated-measurement inputs, not grouping models.

Under **Analyze → Quality Engineering**, **Variability / Attribute Gauge
Study** is a sibling of **Measurement System Analysis (MSA)**, not nested
inside it. Its Study selector offers Variability Gauge Study and Attribute
R&R only; variable studies reuse the GR&R dispersion/model/estimator controls.
MSA retains EMP, Gauge R&R and Type 1 Gauge. The presentation's optional
`launcher:"variabilityGauge"` remembers the separate editor without changing
statistical inputs, result fingerprints or the shared MSA Analysis kind.
Older documents without a launcher continue opening in MSA.

Dialog guidance focuses on tolerance inputs, random-effects assumptions, nested
factor IDs and the REML observation limit, without product-comparison disclaimers.
Historical workflow identifiers remain unchanged for saved-project compatibility.

All six models remain available for either gauge chart dispersion. The two
mixed models require a third factor; selecting a third factor maps to the
stored expanded design for any model. Crossed/advanced/expanded are internal
design identifiers, not additional methods or a required design dropdown.
**Other MSA studies** separately retains Attribute R&R (ARR), Linearity Study,
Stability Analysis and Destructive Testing MSA (Nested). Destructive retains
its SD/nested workflow. Analysis settings contains estimator and convergence
options; changing a GR&R chart to Range does not select Average-and-Range.

All gauge models have a constant fixed mean and independent normal random
effects. A is operator, B is part, C is the optional third grouping factor.
Crossed studies use A+B+A×B. Advanced exposes two-factor model choices.
Expanded requires three factors and exposes:

| Model | Effects |
| --- | --- |
| Main | A, B, C |
| Crossed | A, B, C, A×B, A×C, B×C, A×B×C |
| Two-factor interactions | A, B, C, A×B, A×C, B×C |
| Nested | A, B(A), C(A,B) |
| Crossed then nested | A, B, A×B, C(A,B) |
| Nested then crossed | A, B(A), C, A×C, C×B(A) |

These effect sets follow JMP 19.2's public
[variance-component details](https://www.jmp.com/support/help/en/19.2/jmp/statistical-details-for-variance-components.shtml).
The application settings are explicit, **not claimed JMP defaults**.

The dense bounded REML estimator minimizes the restricted Gaussian likelihood
with nonnegative variance components and checks projected score convergence.
Covariance-kernel identifiability, line-search failure and iteration exhaustion
are explicit errors, with no ANOVA fallback. Unequal replication is supported;
complete factor crossing is required. Current dense solver limit: 500 retained
observations. EMS is selectable only for balanced two-factor crossed or nested
designs; negative EMS estimates are an error recommending explicit REML.
Bayesian automatic selection and variance-component confidence intervals are
not implemented. No full JMP numerical parity is asserted.

Reproducibility includes all components except the designated part component
and residual repeatability. Gauge R&R is their sum. Percent contribution uses
variance; study percentages use standard deviations. Study variation is the
configured sigma multiplier times standard deviation. Tolerance means USL−LSL.
Gauge reports include variance decomposition and conditional fitted values
(BLUPs), with residual-versus-fitted diagnostics calculated by Rust.
Distinct categories are floor(1.41×part SD/gauge R&R SD); zero denominator is
unavailable, not infinity. A historical sigma can be supplied separately.

Destructive studies require globally unique parts nested within operators.
Replicates must be homogeneous subsamples of the same part/batch. Otherwise
within-part heterogeneity is confounded with equipment repeatability.

### Summary-first nested studies

Nested gauge studies show the engineering conclusion, expanded variation
decomposition and classical ANOVA before charts. The conclusion compares fitted
repeatability and reproducibility **variances** and suggests investigation leads,
not established causes or a pass/fail certification. Evidence includes Gauge R&R
study percentage, distinct categories and tolerance percentage when defined.
Without a tolerance result, tolerance-based suitability is not assessed.
Different parts are measured by different appraisers, so these results cannot
identify a worst appraiser.

The conclusion also summarizes each available classical ANOVA test with its
p-value and significance threshold, `alpha = 1 - configured confidence level`.
A p-value at or below alpha is labeled statistically significant. An unavailable
test is not labeled nonsignificant; nonsignificance does not establish no
variation or equivalence. These tests are evidence about the classical
random-effects variance sources, not practical acceptance decisions or tests of
REML estimates. The actual Gauge R&R contribution, study/tolerance percentages
and distinct categories provide practical context; suitability still depends on
the intended measurement requirements, not the p-value alone.

The decomposition retains variance, standard deviation, study variation,
%Contribution and %Study Variation. Aggregate rows overlap the model sources;
do not sum them as additional sources. Study percentages are not additive.
Its collapsed **Method and assumptions** disclosure explains that
`%Contribution = 100 * component variance / total variance`, whereas
`%Study Variation = 100 * component SD / total SD`. The configured study sigma
multiplier cancels from the latter ratio. For example, 9% variance contribution
corresponds to 30% study variation; the two columns are not interchangeable.

Classical ANOVA is available for balanced two-factor nested designs with at least
two appraisers, two parts per appraiser and two repeats per part. With `a`
appraisers, `b` parts per appraiser and `r` repeats:

| Source | DF | F denominator |
| --- | --- | --- |
| Appraiser | a - 1 | MS[Part(Appraiser)], DF = a(b - 1) |
| Part(Appraiser) | a(b - 1) | MS[Repeatability], DF = ab(r - 1) |
| Repeatability | ab(r - 1) | Not tested |
| Total | abr - 1 | Not tested |

SS partitions the centered observations into between-appraiser, within-appraiser
part and within-part residual sums of squares; MS = SS/DF. Each F test uses the
upper tail of its stated F distribution. These are classical balanced-design
random-effects tests, **not tests of REML variance estimates**, even when the
component estimates use REML. Independent normal random effects and homogeneous
residual variance remain model assumptions, not validated conclusions.

Unequal repeats, unequal part counts, third-factor designs, zero denominator MS
and numerical overflow receive explicit unavailable reasons rather than
misleading F statistics or p-values. Supported REML component estimates remain
visible when classical ANOVA is unavailable. Computed reports are transient;
opening saved definitions recomputes them. Appraiser diagnostics, additional
measurement-pattern analysis, variance-component intervals and Bayesian
estimation are outside this P0 enhancement.

## Method workflow and compatibility

The primary launcher records `settings.calculationMode:"jmpMethodV1"` and
`settings.method:"emp"|"grr"|"typeI"`. EMP records `estimator:"auto"`:
EMS for supported balanced one-factor or two-factor crossed/nested designs,
bounded REML otherwise (including three-factor models). GR&R uses explicitly
selected REML, applicable two-factor EMS, or Average-and-Range. Chart dispersion
is independent of the GR&R estimator. Automatic EMS truncates negative EMP
variance estimates to zero with a visible boundary warning; explicit GR&R EMS
continues to reject negative estimates instead of silently replacing them.

Existing definitions with `dispersionMethodV1` retain the older Range-to-
Average-and-Range coupling. Definitions omitting `calculationMode` retain the
original chart-only REML/EMS behavior. An omitted chart type means Range.
Opening/submitting an editor, changing tolerance or renaming does not migrate
either format. Explicit method/model/dispersion or third-factor design edits
adopt the new workflow. Native/archive validation and MCP retain all three
formats; response fencing checks method, workflow, model, chart type and actual
estimator, and requires an EMP payload for EMP requests.

## EMP core results

Rust computes Test-Retest Error, Probable Error, ICC without bias, ICC with bias,
Bias Impact and potential/current monitor classes. Variance-based crossed
models also show ICC with bias and interactions and their combined impact.
For product variance P, pure-error variance E, bias-factor variance B and
interaction variance I, the ICCs are `P/(P+E)`, `P/(P+B+E)` and
`P/(P+B+I+E)`. Probable error is `Phi^-1(.75)*sqrt(E)`. Impacts are the
differences from no-bias ICC. Monitor thresholds are .8, .5 and .2 for First
through Fourth Class; an undefined ratio has no classification.

EMP Results use ranges only for replicated, balanced one-factor or two-factor
Crossed designs with Range selected. One-factor EMP uses the part role alone
(Operator empty), with Main or Crossed. Other models/unequal replication or SD
selection use model variance components, with the basis explicitly reported.
The variance-component table/chart always stays variance-based, independent of
the EMP Results basis. Its Gauge R&R aggregates include interactions (AIAG
convention); it is not an EMP Gauge R&R report.

For p parts, a operators and r trials, range-based EMP uses
`E=(mean(cell ranges)/d2(r))^2`,
`B=max(0,(range(operator means)/D(1,a))^2-E/(p*r))` (zero for one operator),
and `P=max(0,(range(part means)/D(1,p))^2-E/(a*r))`.
Unlike the Average-and-Range convention below, EMP uses ordinary d2 for
repeatability and subtracts repeat-error noise from product variance.
The same normal-range moments support 2-20 levels/trials.
For m independent ranges, `A=2*d3(r)^2/(m*d2(r)^2)` and error degrees of
freedom use `1/A-3*A/16+3*A^2/64+.25`. Balanced EMS uses pure-error residual
degrees of freedom. Effective REML error degrees of freedom are explicitly
unavailable, not replaced with a residual-count approximation.

References: JMP [launch rules](https://www.jmp.com/support/help/en/19.2/jmp/launch-the-measurement-systems-analysis-platform.shtml),
[EMP Results](https://www.jmp.com/support/help/en/19.2/jmp/emp-results-report.shtml),
[ICC/probable-error formulas](https://www.jmp.com/support/help/en/19.2/jmp/statistical-details-for-measurement-systems-analysis.shtml),
[range degrees of freedom](https://www.jmp.com/support/help/en/19.2/jmp/statistical-details-for-degrees-of-freedom-calculation.shtml),
and the public [Wheeler range example](https://www.spcforexcel.com/knowledge/measurement-systems-analysis-gage-rr/evaluating-measurement-process-part-2/).
The Gasket fixture matches the published JMP rounded test-retest error,
probable error and ICCs. Range degrees of freedom differ slightly with constant
table precision. This is not a blanket claim of JMP numerical/default parity.

Core charts reuse the existing average/dispersion, parallelism and
variance-component views. The advanced reports below are separate from the
core EMP summary.

### Dedicated EMP and AIAG Gauge R&R

Every EMP result includes optional-versioned `empReports` output. These
reports use the fitted model variance components even when core EMP Results
use ranges. EMP reproducibility excludes interaction variance by default;
`settings.empReports.includeInteractionsInReproducibility` includes it.
AIAG reproducibility always includes interactions. Gauge R&R is repeatability
plus the applicable reproducibility. The original component table is unchanged.

Both reports retain the full fitted-model total variance as the percentage
denominator, with excluded EMP interaction variance explicitly identified.
Rows contain subtotals and must not be added together. Study percentages use
standard deviations and are not additive. This explicit denominator convention
has not been matched against a reference-platform interaction-report fixture.
The reports include `floor(1.41*partSD/gaugeSD)`, study variation, and applicable
tolerance/historical-sigma comparisons. A zero denominator is unavailable.
AIAG labels and discrimination-ratio visibility are presentation preferences,
not statistical inputs.

For each factor variance P and full fitted total T, discrimination ratio is
`sqrt(2*P/(T-P)+1)`; the implementation sums remaining components rather than
subtracting nearly equal totals. The reference is the published
[discrimination-ratio definition](https://www.jmp.com/support/help/en/19.2/jmp/statistical-details-for-the-discrimination-ratio.shtml).

### Effective resolution

Lower-bound, smallest-effective and largest-effective increments are
`0.1*probableError`, `0.22*probableError` and `2.2*probableError`, respectively,
following the independently published
[effective-resolution formulas](https://support.minitab.com/en-us/minitab/help-and-how-to/quality-and-process-improvement/measurement-system-analysis/how-to/gage-study/evaluate-measurement-process-emp-crossed/methods-and-formulas/effective-resolution-of-measurements/).
An explicit positive measurement increment takes precedence. Otherwise a common
decimal recording grid is inferred over powers from 10^-12 through 10^12,
with a four-machine-epsilon scaled tolerance and an integer-magnitude guard.
This is numerical recording precision, not verified physical instrument
resolution. Ambiguous precision and zero test-retest error have explicit
unavailability reasons; overflow is an error, not a null success.

Advanced options are optional under `settings.empReports` with `schemaVersion:1`.
Legacy definitions remain unchanged; presentation-only edits do not add options
or change estimators. Separate comparison, integrated linearity,
misclassification and shift-profiler reports are described below.

### Formal ANOM comparisons

EMP adds **ANOM Bias Comparison** and **ANOM Test-Retest Error Comparison**
for complete, equally replicated, two-factor Crossed designs with at least two
operators, two parts and two repeats per cell. They compare operator levels,
not part-to-part variation. Unequal replication and other supported core models
retain their original results but do not receive unsupported inferential limits.
Incomplete crossings remain an existing core validation error. A missing operator
or zero error stratum/dispersion has an explicit reason, not zero-width limits.

Bias comparisons use the operator-by-part interaction mean square, denominator
DF `(a-1)(b-1)` and standard error
`sqrt(MSinteraction/(b*n) * (1-1/a))` for each operator mean minus the grand mean.
Their simultaneous critical distribution is
`max(abs(Zi-Zbar))/sqrt(1-1/a)/sqrt(ChiSquare(df)/df)`.
Two groups reduce exactly to a two-sided Student t critical value.
Product differences cancel from these contrasts; they do not inflate the error
term. These are simultaneous ANOM decisions, not separate Bonferroni t tests.

With Standard Deviation selected, the dispersion comparison uses pooled
within-cell **variances** by operator (not standard deviations), each with
`v=b*(n-1)` actual DF. Under independent normal errors, their proportions have
the joint `Dirichlet(v/2,...,v/2)` distribution. Two groups reduce exactly to the
F-ratio transform. With Range selected, each operator contributes the average
of `b` independent within-cell normal ranges of size `n`; the joint null law
is calibrated directly, without inventing t/F degrees of freedom for ranges.

Other simultaneous critical values use 65,536 Halton points across eight
deterministic random shifts. Mean limits calibrate the maximum absolute
studentized centered contrast. Variance/range limits use equal marginal tails
and calibrate the joint probability that **any** group crosses either bound to
alpha. Normal-range draws use conditional uniform order statistics followed by
the normal quantile transform. Range marginal quantiles are calibrated from the
joint sample; variance marginal quantiles use the beta distribution. Results
identify this numerical approximation and path count. Decisions very near a
limit should not be treated as exact. Only distribution parameters enter the
bounded critical-value cache; source data and fitted results are not cached.

Numerical calibration is supported for 2–12 operators and alpha .001–.2.
Range calibration additionally requires at most 32 cells and 50 repeats per
cell. Outside this scope, the comparison explains why limits are unavailable;
it never silently lowers the numerical budget or substitutes independent tests.
The exact two-group t/F procedures are not subject to those calibration bounds.
`settings.empReports.alpha` is a statistical input. Chart preferences
`presentation.charts.comparisons` (`centerLine`, `limits`, `shading`,
`style:"points"|"needles"|"connected"`) are presentation only.

References: the [ANOM simultaneous-model formulation](https://rdrr.io/cran/ANOM/man/ANOM.html),
[Nelson's ANOM critical values](https://www.jstor.org/stable/1269290),
[ANOM-type normal-variance test](https://www.jstor.org/stable/1271132)
and [Wheeler's range examples](https://www.qualitydigest.com/inside/statistics-column/analysis-means-techniques-070819.html).
Independent normal/chi-square simulation checks the three-group mean critical
value (about 2.665 at DF 12 and alpha .05), variance-proportion limits, and
replicated-range limits. Published range/variance tables can be conservative;
these numerically joint-calibrated limits are not claimed to reproduce their
rounded values or another platform's defaults exactly.

### Integrated EMP Linearity and Bias

Assign an optional numeric **Known reference / standard** role in an EMP study.
The auxiliary report reuses the standalone OLS implementation, regressing
`measurement - Standard` on Standard. It includes coefficient estimates,
confidence intervals and tests, regression ANOVA, overall bias, per-Standard
bias tests, raw observations, a fitted line and mean-response confidence curves.
Linearity over the historical process span is available only when historical
sigma is configured; it is not inferred from the observed Standard span.

Missing or nonfinite optional Standards exclude only those pairs from this
report, even when the main missing policy is **Error**. They never remove an
otherwise valid measurement from the core EMP fit, its observation count,
charts, components or exclusions. The auxiliary retained count and excluded
row IDs/reasons are reported separately. Fewer than three complete pairs or
constant Standards produce an explicit unavailable report, not a fallback fit.
Standard column type and identity are still validated.

Inference assumes independent normal errors with constant variance.
Mean-response curves are not prediction intervals; per-Standard tests are
individual, not multiplicity-adjusted. Zero error variation leaves undefined
test statistics unavailable rather than inventing infinite values.
`presentation.charts.linearity` stores five independent display switches:
`rawObservations`, `fit`, `confidenceCurves`, `overallMeanBias`, `averageBias`.
All default on except `overallMeanBias`; changing them does not rerun or revise
the statistical definition. EMP model/dispersion edits retain Standard, while
switching to an incompatible method clears it. Older projects need no new key.

### EMP misclassification probabilities

Supply both finite, ordered absolute tolerance endpoints in **EMP report
settings**. Their difference is the working tolerance width for all EMP
component percentages. A conflicting explicit width is rejected by the editor,
application commands, Rust and saved-project validation; clear the width to
derive it from endpoints. Older width-only studies remain valid, but cannot
locate an acceptance interval and therefore do not receive this report.
Neither target nor the observed mean is used to invent missing endpoints.

The model is `X ~ Normal(grand mean, part variance)` and `Y = X + E`, where
independent `E ~ Normal(0, measurement variance)`. Measurement variance is the
sum of full-model repeatability, bias and interaction components, irrespective
of the EMP R&R interaction-display preference or selected chart dispersion.
This assumes the same true/measured mean; it does not add a separately estimated
systematic bias or certify the underlying normal/independence assumptions.
Both endpoints are included in the good interval. The report distinguishes:

- `trueGood`: pi = P(X good).
- `rejectedGood`: delta = P(X good, Y bad).
- `acceptedBad`: beta = P(X bad, Y good).
- `rejectGivenGood`: delta/pi.
- `acceptGivenBad`: beta/P(X bad).

These are probabilities on 0–1, not observed defect rates or percentages.
Zero part/error variances have explicit point-mass branches, including a mean
on an endpoint. Impossible conditioning events are unavailable, not zero.
True-bad probability uses a sum of tails, not subtraction from a rounded pi.
Conditioning mass below the normal floating-point range is also explicitly
unavailable; a tiny joint probability must not imply a falsely perfect
conditional result.

Nondegenerate probabilities use adaptive 7/15-point Gauss–Kronrod normal
integration, relative target 2e-10 with a 1e-320 absolute floor, at most
262,144 function evaluations and depth 20. The cutoff is 40 standard deviations.
Small-error calculations integrate distance from each tolerance boundary,
preserving the thin misclassification layer as correlation approaches one.
Larger-error calculations integrate in true-part standard coordinates.
Narrow intervals retain their independently computed width to avoid CDF
cancellation. Convergence/work failures are explicit errors; only probability
roundoff within 1e-9 of [0,1] is clipped. These numerical bounds are not claims
of distributional or reference-platform parity.

### EMP Shift Detection Profiler method

The profiler models independent normal subgroup means with fresh rule history.
Their variance is `part SD^2/n + bias SD^2 + repeatability SD^2/n`: bias is
constant within each subgroup, not reduced by subgroup size. In-control part
SD determines the chart sigma; shifted part SD determines the alternative.
The mean shift is an additive change in measurement units. Initial component
SDs use the fitted full model, including interaction in the bias component,
independently of the EMP R&R interaction-display preference. Defaults are ten
subgroups of size one, zero mean shift and only rule 1 enabled.

The eight Nelson-style rules use standardized subgroup means about the
in-control center. Defaults are: one point beyond 3 sigma; nine points on one
side; six strictly increasing/decreasing; fourteen strictly alternating;
two of three beyond 2 sigma on the same side; four of five beyond 1 sigma on
the same side; fifteen strictly within 1 sigma; eight strictly outside 1 sigma
on either side. Threshold comparisons are strict. Ties break trends and
alternation; center points break same-side runs. Window rules require their
entire window, never source-data history. Combined rules mean any signal,
not the sum of separate rule probabilities. Windows and positive thresholds
are configurable. Disabling every rule gives no signals.

Rule 1 alone uses normal tails and `-expm1(k*log1p(-p))`; zero shifted variance
has an explicit point-mass interpretation. Sequence rules use 65,536 paths
in eight deterministically scrambled Halton batches, with nested affine digit
permutations, independent additive rotations, normal inverse-CDF draws and
common paths for all curve points. Digit expansion continues below 1e-10;
this avoids the high-dimensional sequence correlations of additive shifts
alone. Reported uncertainty is the
standard error across eight batch estimates, not a certified confidence bound.
False-alarm probability is calculated separately under the in-control model.
The independent reference-grid acceptance target is absolute probability error
at most .003; numerical validation results are recorded with acceptance evidence.

Bounds are 1-256 subgroups, size 1-10,000, at most 21 curve points, and
16,777,216 point-path-subgroup evaluations, including the current input and
false alarm. Excess work is rejected, never met by reducing the path count.
Curve axes are the five continuous inputs; subgroup size/count are not curve
axes. Every point must have finite representable scales and positive control
sigma. Only settings persist in the Analysis definition; fitted bases, tokens,
requests and results are ephemeral and server-owned. Missing/expired/stale
bases require rerunning the analysis, never frontend-fitted substitutes.

Open **Shift Detection Profiler** in the EMP report to start a preview.
Closing its frame cancels outstanding computation. Editing inputs previews
without changing the document, coalescing edits for 300 ms before calculation;
**Save profiler settings** uses the common
revisioned Analysis update. Failed saves retain editable inputs and offer a
retry, including failures reported after a document update. Read-only report
embeddings display persisted inputs and probabilities but cannot edit or save.

The read application command `analysis.msaShiftProfile`, exposed as
`statsplayground_analysis_msa_shift_profile`, accepts `analysisId` and optional
complete `settings`. Omitting settings uses the saved profile or server-issued
full-model defaults. It does not mutate the Analysis or project revision.
Its native calculation runs on a blocking worker, outside the UI/DB lock.
Responses echo the complete Analysis, dataset, revision, request and basis
identity; obsolete results are hidden before paint.

The ephemeral server cache holds at most 16 fitted bases, four core fits
within a 16 MiB serialized-response/key budget, four active calculations and
32 cancellation identities.
Core reuse excludes only `shiftProfile` from the fit key. Project incarnation,
physical dataset table identity, generation and metadata versions fence reuse;
project replacement cancels active work. A profile result can be reused only
for matching basis/settings, with the new request identity echoed.

### EMP chart display

EMP Average/Range/Standard Deviation display controls are stored under
`presentation.charts.diagnostics`: `centerLine`, `connectPoints`, `limits`,
`limitLabels`, `shading`, `separators` and `rawObservations`. Omitting them
retains the original display. Raw observations are overlaid only on the Average
chart and retain their subgroup/row identity; dispersion charts never mix raw
measurement units with ranges or standard deviations. Shading and control-limit
lines require eligible backend limits, independently of descriptive centers.
These controls do not change estimates, source rows or statistical revisions.

### Average-and-Range convention

This is a normal-error **Average-and-Range GR&R**, not EMP or a relabeled REML
fit. The equations follow the public
[Minitab Xbar/R variance formulas](https://support.minitab.com/en-us/minitab/help-and-how-to/quality-and-process-improvement/measurement-system-analysis/how-to/gage-study/crossed-gage-r-r-study/methods-and-formulas/gage-r-r-table/)
and [SAS/QC Average and Range method](https://support.sas.com/documentation/cdl/en/qcug/66114/HTML/default/qcug_grr_sect017.htm).
The exact finite-group convention is
`D(g,m) = sqrt(d2(m)^2 + Var(W_m)/g)`, where `W_m` is the range of m
independent standard normal observations. This is the d2* derivation in
Gruska/MSA workgroup's *The d-two-star tables uncovered*, Table 1 and p.4
([public text](https://pdfcoffee.com/the-d2star-table-exposed-gruska-pdf-free.html)).
Use finite g throughout rather than SAS's large-g substitution. For m=2 and 3
the moments are analytic: `d2(2)=2/sqrt(pi)`, `Var(W_2)=2−4/pi`,
`d2(3)=3/sqrt(pi)`, `E(W_3²)=2+3*sqrt(3)/pi`.
For m=4–20, use twelve-decimal moments independently integrated from the
standard normal joint min/max density
`m*(m−1)*phi(x)*phi(y)*(Phi(y)−Phi(x))^(m−2), x<y`.
Integrating `(y−x)^k` gives moments k=1,2. Composite Simpson quadrature over
[−9,9] with steps .03 and .015 agreed within 2e−12 for these sizes.
This avoids small rounding/transcription errors in the old five-place table
(notably d2(15)=3.471826889882, not 3.47193). These are deterministic normal
moments, not simulated/fitted constants. This convention may differ slightly
from rounded AIAG worksheet factors or a vendor's large-group approximation.

For p parts, a operators and r trials per complete crossed cell:

- `EV = mean(cell ranges) / D(p*a,r)`.
- `AV² = max(0, (range(operator means)/D(1,a))² − EV²/(p*r))`.
- `PV = range(part means)/D(1,p)` (no additional noise subtraction).
- `GRR² = EV²+AV²`; `TV² = GRR²+PV²`.
- Contribution percentages use squared values; study percentages use SD ratios.
  Study variation is the configured multiplier times SD. Tolerance and
  historical percentages use their explicit optional denominators.
  ndc is `floor(1.41*PV/GRR)` where GRR>0, matching existing report convention.

Only complete, balanced, two-factor crossed repeated designs with 2–20 parts,
operators and trials are supported by these constants. Missing/nonfinite
observations reject Range even under the exclusion policy. Nested, expanded,
main-only, unequal replication and absent cells reject Range with no fallback.
Zero operator estimates truncate to zero; zero repeatability/part/all variation
are legitimate boundaries. Zero denominators produce unavailable ratios.
Range does not estimate an interaction or produce REML convergence scores,
BLUPs or fitted-residual diagnostics. This is not a full JMP parity claim.

### Subgroup charts

Rust groups retained measurements by operator and part, plus the third factor
for every expanded model. Nested identifiers retain their parent context.
Range is max−min; standard deviation is the sample SD with denominator n−1,
not the fitted residual SD or population SD. Unequal subgroup sizes use their
actual counts. Groups with fewer than two observations have null dispersion,
a visible reason and a gap in either chart; they are not fabricated zeros.
The average line is an unweighted mean of valid subgroup statistics. Constant
replicated groups legitimately have zero dispersion. Nonfinite overflow fails
explicitly. Existing design validation still applies before plotting.

This follows the subgroup-statistic semantics in JMP 19.2's public
[Dispersion Chart](https://www.jmp.com/support/help/en/19.2/jmp/dispersion-chart.shtml)
documentation. The launch documentation describes **EMP-specific**
estimator coupling; the explicit workflow here implements Average-and-Range
GR&R, not full EMP. The core dashboard below adds explicitly eligible NIST
X-bar/R/S limits; it does not reproduce JMP's full EMP limits, shading or
separator options and is not a full JMP chart parity claim.

## Native project persistence

Native catalog subtype validation shares the registered archive Analysis-kind
contracts, including MSA. Regression coverage saves an isolated synthetic native
draft database to a real `.spprj`, validates the resulting catalog, closes it,
and reopens it with the analysis and source table intact. This is separate from
the older archive-only serialization test.

A Rust fix requires a newly built process; an already-running binary is not
patched by compiling. Do not restart an unsaved user session to apply this fix
without independently securing its draft/recovery state. The fix neither
deletes nor automatically migrates user recovery data.

## Other studies

- **Type I:** sample SD, bias, t-test and bias confidence interval,
  Cg=p×Tol/(k×s), Cgk=(p×Tol−2×|bias|)/(k×s).
  Full tolerance (USL−LSL) is beside the reference and tolerance portion in
  the main inputs. Use at least three repeated measurements of one reference
  part, not observation numbers or different nominal sizes.
  The first result is a capability assessment: both indices ≥1.33 means
  Pass; both ≥1.00 but either below 1.33 means Conditional; otherwise Fail.
  These are configurable application defaults, not universal acceptance
  criteria. Missing tolerance, zero variation or undefined indices means
  Not assessed. Optional `settings.typeICriteria` persists the selected
  `conditionalMinimum` and `passMinimum`; old definitions use defaults.
  Sequence/distribution evidence does not silently change this capability
  verdict, which is not measurement-system certification.
  Endpoint change is last−first, not a drift/trend estimate. The separate
  OLS slope is per retained observation in source-row order, not necessarily
  time; its Student-t confidence interval uses n−2 residual degrees of freedom.
  Zero/numerically negligible residual variation has no inferential interval.
  The descriptive sequence plot shows measurements, reference and mean,
  without control limits or stability certification. Hysteresis is N/A:
  no paired approach-direction protocol is collected.
  Collapsed distribution diagnostics contain a normal Q–Q plot using Blom
  positions `(i−0.375)/(n+0.25)` plus descriptive uncorrected moment-ratio
  skewness and excess kurtosis. Constant-data moments are unavailable.
  This is not a formal normality test; small samples and dependence limit
  interpretation. Short evidence-based next steps are suggestions, not
  confirmed root causes.
  [Public Type I report](https://www.jmp.com/support/help/en/19.2/jmp/the-type-1-gauge-study-report.shtml).
- **Linearity/bias:** OLS of measurement−reference on reference, slope and
  intercept t inference, confidence bands and bias by standard. Requires at
  least two distinct reference values and independent repeated standards.
  Historical process sigma supplies the process span for linearity magnitude.
- **Attribute:** equal repeated ratings of all items by all raters;
  within-rater unanimity, overall between-rater unanimity, rater/reference and
  pairwise Cohen kappa using all repeat combinations, and overall Fleiss kappa.
  Wilson score intervals are not cluster-adjusted. Trial pairing, kappa CIs and
  vendor-specific repeated-rating equivalence are not claimed.
  [Public agreement reports](https://www.jmp.com/support/help/en/19.2/jmp/agreement-reports.shtml).
- **Stability:** phase-I individuals and moving-range charts in explicit unique
  numeric chronological order; sigma=mean moving range/1.128, 3-sigma
  individuals limits, MR upper=3.267×mean MR. Only beyond-limit points are
  counted. Subgroup charts and additional run rules are not implemented.

Missing/nonfinite role cells are either excluded with row IDs/reasons or reject
the study, according to the selected policy. Exclusion can invalidate a balanced
or complete design; the solver does not fill absent observations.

## Numerical evidence

The Rust `msa` tests use shareable synthetic fixtures with independent arithmetic:

- Crossed EMS: operator variance 16, part 13, interaction 5.75, residual 0.5;
  bounded REML must agree on this balanced interior solution.
- Average-and-Range: 2 parts × 2 operators × 2 trials, operator offset 4,
  part offset 10 and within-cell errors ±1. Independently,
  `EV²=4/(1/2+3/pi)`, `AV²=8−EV²/4`, `PV²=50`.
  Three-level part variation checks `E(W_3²)=2+3*sqrt(3)/pi`.
  Tests cover finite operator correction, boundaries, missing/unbalanced/
  incomplete/nested/expanded rejection, legacy solver invariance and identity.
- Nested EMS: operator 292/6, part(operator) 3.75, residual 0.5.
- Type I measurements 10,11,12, reference 10, Tol=30, p=.2, k=6:
  sample SD=1, bias=1, Cg=1, Cgk=2/3.
- OLS standards 0,10,20 with bias 2+.1×standard and repeated noise −1,0,1:
  slope .1, intercept 2, residual SD=sqrt(6/7).
- I–MR 10,12,11,13: center 11.5, mean MR=5/3, sigma=(5/3)/1.128.
- Four-item repeated attribute fixture: Cohen kappa=.5, Fleiss kappa=29/45.
- Expanded full-crossed fixture: A=12, B=12.75, C=10/3, AB=4.5,
  AC=8, BC=.5, ABC=2.75, repeatability=.5. Main and two-factor-only
  models are checked against independently pooled orthogonal mean squares.
- Expanded nested: A=146/3, B(A)=3, C(A,B)=1.75, repeatability=.5.
  Crossed-then-nested: A=16, B=13, AB=5, C(A,B)=1.75,
  repeatability=.5. Nested-then-crossed: A=44.25, B(A)=3.75, C=3.5,
  AC=53/6, C×B(A)=.25, repeatability=.5.

These verify published formulas and model arithmetic, not a licensed JMP
export comparison. Expanded balanced-model arithmetic checks are separate
from vendor-known-answer validation. Further vendor comparison is needed before
claiming equivalent outputs for every expanded model and boundary case.

Run `npm run test:msa` for request/stale-fence, broker-transport, persistence,
skill-example and locale contracts; run `cargo test --manifest-path
src-tauri/Cargo.toml msa --lib` for numerical, dataset and archive tests.
On Windows, the test linker selects common-controls v6, as native dialogs
require `TaskDialogIndirect` even in unit-test executables.

## Core chart dashboard

The six study families share the existing Analysis frames, graph primitive,
ECharts engine/GraphCore theme, source/stale fences, project lifecycle and report
embeds. Overview, Measurement pattern and Diagnostics show study-specific views
instead of a wall of duplicate plots. Selected section, variance percentage,
third-factor facet and attribute operator are presentation-only preferences:
they survive save/reopen and appear in report embeds without changing a
statistical revision. Legacy documents without preferences remain valid.
All applicable chart sections stay visible: the active section and percentage
metric use an accent border, tinted background and bold label; inactive options
remain outlined. Both selectors support keyboard focus and light/dark themes.
Chart preference saves do not use blocking native error popups. The selected
chart remains visible while saving; controls briefly pause to avoid duplicate
updates. If saving fails, a localized inline message offers Retry and points to
project-save recovery. The preview is not a confirmation that the preference is
durable; the underlying error is logged and a project save failure is not hidden.
General Graph Builder editing is not advertised for these custom diagnostic
charts. Results and ECharts options are never saved in the project.

- **GR&R (crossed/advanced/expanded):** disjoint repeatability, reproducibility
  and part-to-part components, selectable %contribution or %study variation;
  actual individual measurements, part means by operator, optional operator
  means, and the selected subgroup R or sample S (n−1). Composite tuple IDs
  prevent delimiter collisions. Third-factor levels are selectable facets.
  Only observed cells exist; missing series cells are gaps. Means are
  descriptive, not fitted model predictions or inferential comparisons.
- **Destructive/nested:** parent/part identities remain distinct; no crossed
  interaction is implied by nested-only roles. Nested and mixed three-factor
  models have descriptive means/dispersion and explicitly unavailable limits.
- **Attribute ARR:** categorical within-rater, between-rater and reference
  agreement with the backend Wilson intervals and existing kappa table.
  Reference × rating counts are separated by operator when references exist.
  Numeric-looking category labels remain categories, never R/S measurements.
- **Linearity:** every observation's measurement-minus-reference bias,
  OLS mean-bias regression/confidence curves and actual horizontal zero bias.
  These curves are not prediction intervals or control limits.
- **Stability:** numeric chronological order (never lexical order), adjacent
  absolute differences and existing retrospective I/MR calculations.
  When any role row is excluded, only unconnected descriptive observations
  remain: adjacent MR estimates, limits and beyond-limit counts are suppressed,
  rather than silently connecting across an unknown missing observation.
  Constant series retain zeros but have no claimed control limits.
- **Type I:** Rust equal-width count bins, `ceil(sqrt(n))` bins capped at 30;
  interior bins are left-closed/right-open and the last includes its upper
  endpoint. Constant samples use one centered bin of width
  `max(1, .01*abs(value))`. Reference and sample mean accompany the existing
  bias, bias CI and Cg/Cgk summary. There is no fitted normality assumption or
  process capability substitute.

### Subgroup limits and interpretation

Limits are retrospective three-sigma **within-cell repeat error** diagnostics,
not the REML/EMS/Average-and-Range variance-component estimator and not a
promise of statistical control. Eligibility is deliberately conservative:
complete, balanced, two-factor **crossed** design with at least two parts,
two operators and two repeats in every cell; nonzero average dispersion.
All other supported models remain available with descriptive facet centers
and explicit reasons, including singleton and unequal-count cells.

For subgroup size n=2..10, X-bar/R uses the published NIST A2, D3 and D4
table (including its rounded constants): X-bar limits = grand mean ± A2×Rbar;
R limits = D3×Rbar and D4×Rbar. For S, c4 =
sqrt(2/(n−1)) Γ(n/2)/Γ((n−1)/2), evaluated using log-gamma; X-bar limits =
grand mean ± 3×Sbar/(c4 sqrt(n)); S limits =
Sbar×max(0,1−3 sqrt(1−c4²)/c4) and Sbar×(1+3 sqrt(1−c4²)/c4).
R sizes above 10 have descriptive centers only. These methods require
independent approximately normal repeated errors and stable within-cell
variance; deliberate part differences are not evidence of process incapability.
Short Phase I studies have uncertain limits. I/MR needs at least three retained
observations with distinct explicit chronological values and nonzero MRbar;
sigma=MRbar/1.128, I=mean±3sigma, MR=[0,3.267MRbar]. These core charts do not
add extra run rules, modeled misclassification or process Cp/Cpk/Pp/Ppk.
The dedicated EMP reports and formal comparisons above are separate outputs.

Public formula/scope references:
- [NIST X-bar/R/S formulas and constants](https://www.itl.nist.gov/div898/handbook/pmc/section3/pmc321.htm)
- [NIST individuals and adjacent moving ranges](https://www.itl.nist.gov/div898/handbook/pmc/section3/pmc322.htm)
- [JMP Gauge R&R report scope](https://www.jmp.com/support/help/en/19.2/jmp/gauge-rr-report.shtml)
- [JMP agreement report scope](https://www.jmp.com/support/help/en/19.2/jmp/agreement-reports.shtml)

Rust chart tests independently check R/S/X-bar known answers, subgroup
means/counts, zero and singleton cells, unequal replication, unsupported
models, composite identities/facets, histogram endpoints, categorical counts,
excluded-row stability and native archive round-trips. Frontend tests exercise
presentation persistence and chart geometry/series composition, not statistical
reconstruction. No full JMP parity is claimed.

## Advanced EMP acceptance

The advanced EMP workflow in [#325](https://github.com/ashton2914/StatsPlayground/issues/325)
adds the following within the existing MSA Analysis, not a separate study kind:

| Capability | Delivered behavior |
| --- | --- |
| Average/Range/SD controls | Centers, limits, labels, connections, shading, factor separators and Average-chart raw observations |
| ANOM bias comparison | Simultaneous decisions, error-stratum explanation and configurable display |
| ANOM test-retest comparison | Range/variance comparisons with simultaneous decision limits |
| Shift Detection Profiler | Eight configurable rules, separate false alarms, probability curves, cancellation and saved settings |
| Effective Resolution | Measurement-increment guidance with explicit missing-input reasons |
| EMP Gauge R&R | Separate interaction treatment and EMP variance summaries |
| AIAG Gauge R&R | Separate full-model summaries, optional labels and discrimination ratios |
| Misclassification | Joint/conditional probabilities using explicit absolute tolerance endpoints |
| Integrated Linearity/Bias | Auxiliary Standard role without changing the core retained measurements |

These are published-method implementations with explicit eligibility and
approximation limits, not a claim of identical proprietary output for every
design. Undefined ratios and unsupported comparisons remain unavailable.

### Automated evidence

Recorded against the completed implementation on Windows:

| Command | Outcome |
| --- | --- |
| `npm run test:msa` | Passed, including actual queued chart/profiler-save preservation and rendered narrow-chart label bounds |
| `npm run test:analysis:typecheck` | Passed |
| `npm run test:analysis:contracts` | Passed |
| `npm run test:analysis:kinds` | Passed |
| `npm run test:analysis:ui -- --workers=1` | Controlled full run: 160 passed; see test-host limitation below |
| `npm run test:analysis` | Equivalent full gate passed with the same controlled test host |
| `npx playwright test -c playwright-ct.config.ts msa.spec.tsx --workers=1` | Final affected UI run: 50 passed, with the original test host |
| `cargo test --manifest-path src-tauri\Cargo.toml --lib msa_ -- --nocapture` | 73 passed |
| `cargo test --manifest-path src-tauri\Cargo.toml analysis_kind_manifest_matches_validator_contracts` | 1 matching test passed |
| `npm run build` | Passed; large-bundle warning remains |
| `cargo build --manifest-path src-tauri\Cargo.toml` | Passed; existing compiler warnings remain |
| `git diff --check` | Passed |

The full UI gate initially had 159 passes and one failure: the Distribution
painted-graph test observed a 404 for the test host's missing `/favicon.ico`.
An explicit temporary data favicon isolated that resource failure; all 160
then passed. The host change and diagnostic instrumentation were removed,
not committed. The final ANOM label placement change was followed by the
Analysis kind/typecheck gates, all 50 MSA UI cases and the frontend build.

The independent profiler grid contains 21 cases with 1,048,576 independent
reference paths per case. The largest observed absolute probability error was
about .001759, within the .003 target. This is grid evidence, not a uniform
guarantee over all settings. Regression tests also reproduce and prevent loss
of a small atomic bias component beside an interaction variance of 1e16.

The unrelated native mutation-guard suite remains 16 passed / 2 failed:
`command_classification_covers_every_registered_handler` and
`mutating_commands_in_guarded_families_require_permit_acquisition`.
Baseline source checks reproduced missing classifications for unrelated
commands and the existing `delete_dataset` permit assertion. Those contracts
were not repaired as part of EMP.

### Native desktop evidence

The worktree's rebuilt Tauri executable opened an older reference project,
saved the integrated acceptance project, closed and reopened it. Saved
profiler inputs, rules and curve survived the real process restart.
The integrated fixture has 30 measurements and synthetic per-part Standards;
the Standards are illustrative, not certified references.

- Rule 1, unit sigma, mean shift 1, ten subgroups: detection .205826,
  false alarm .0266723.
- Rules 1+2 with a nine-point curve: detection .392776, false alarm .0318146,
  65,536 paths and 7,208,960 work units. The read-only Report embed displayed
  the same values with disabled inputs and no profiler-save action.
- Absolute endpoints 40/110 persisted with derived width 70. The native
  misclassification and Linearity/Bias reports rendered positive results;
  omitting Standard showed the explicit unavailable state.
- Range/Crossed, SD/Main and SD/Crossed edits reran natively. Main used REML
  and explicitly withheld unavailable error degrees of freedom. Changing
  comparison alpha to .1 updated both ANOM reports.
- Native chart preferences saved, including raw-observation display.
  Light/English and experimental Dark/Simplified Chinese were inspected.
  Keyboard navigation reached the endpoint controls.

Native narrow-content acceptance used the existing summary splitter to
constrain the report area to 814 physical pixels; profiler inputs wrapped and
wide decision tables retained their shared horizontal scrolling. This exposed
ANOM reference labels outside the chart, corrected to use the established
inside-end placement and rechecked visually plus actual ECharts geometry.
OS-level outer-window resizing could not be verified through desktop
automation; this is not represented as a successful resize. The splitter and
English/light preferences were restored afterward.

Contributor UAT and validation with certified engineering reference data remain
separate from these automated and executor-owned native checks.
