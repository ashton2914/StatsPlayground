---
name: sp-msa-analyze
description: Use for measurement system analysis, crossed or nested gauge R&R, advanced/expanded random-effect models, destructive testing, attribute agreement, Type I Cg/Cgk, measurement bias/linearity, or stability with StatsPlayground's existing sp-mcp tools.
---

# Measurement system analysis in StatsPlayground

Use the existing `statsplayground_*` tools from sp-mcp. No external analysis
agent or service is involved. Compute statistics only through Rust execution.

## Select a valid study

1. Inspect the project with `statsplayground_project_inspect` and list/describe
   the user's chosen table. Never fabricate a substitute for missing user data.
2. Confirm measurement, part, operator, reference and chronological order roles.
   Numeric identifiers must have nominal/ordinal column roles, not continuous.
   All measurements are in one long-form column. Preserve missing cells as null.
3. Confirm study/design and settings before interpreting results. The application
   choices (confidence 0.95, study multiplier 6, Type I tolerance portion 0.2,
   bounded REML) are explicit, not a claim about JMP's default settings.
   The primary UI methods are EMP, Gauge R&R and Type 1 Gauge. Other MSA studies
   separately retains Attribute R&R, Linearity, Stability and Destructive MSA.
   Quality and Process also has a sibling Variability / Attribute Gauge Study
   launcher, limited to variable Gauge R&R and Attribute R&R. Set optional
   `draft.presentation.launcher:"variabilityGauge"` (with schemaVersion 1 and
   layout `"msa-v1"`) to reopen with that streamlined editor; this is UI
   metadata, not another Analysis kind or a statistical input.
4. Use full tolerance USL−LSL only when supplied. Do not invent tolerance,
   reference or historical process sigma. An absent optional value stays null.

Study identities:

| `study` | Design and roles |
| --- | --- |
| `crossed` | Two random factors, operator A and part B, full A/B crossing and interaction |
| `advanced` | Two-factor main/crossed/two-factor-interaction/nested model |
| `expanded` | Three random factors; requires `third` C and explicit model |
| `destructive` | B(A), unique parts nested within operators; repeated homogeneous subsamples |
| `attribute` | Categorical ratings; complete item/rater crossing with equal repetitions ≥2; optional categorical standard |
| `linearityBias` | Numeric measurement and numeric known reference column, ≥2 distinct references |
| `stability` | Numeric measurement and unique numeric chronological `order`; phase-I I–MR |
| `typeI` | Repeated numeric measurement and scalar `referenceValue` |

Factor order is **A=operator, B=part, C=third**. Expanded model effect sets:
`main`: A,B,C; `crossed`: all main/two-/three-way interactions;
`twoFactorInteractions`: no three-way interaction; `nested`: A,B(A),C(A,B);
`crossedThenNested`: A,B,A*B,C(A,B);
`nestedThenCrossed`: A,B(A),C,A*C,C*B(A).
Nested IDs must uniquely identify their parent, not reused local labels.

For the JMP-style primary workflow set `calculationMode:"jmpMethodV1"` and
`method:"emp"|"grr"|"typeI"`. EMP uses `estimator:"auto"` and defaults to
Range/Crossed in the launcher. GR&R chart dispersion does not select the
estimator: Range and Standard Deviation both support all six models.
Three-factor mixed models require a third role. EMP supports one-factor
Main/Crossed with part and no operator; otherwise grouping roles follow the
table. EMP automatically uses EMS for supported balanced one/two-factor
designs and bounded REML for other designs, including all three-factor models.
Inspect `result.emp`: calculation basis, test-retest error, probable error,
ICCs, bias impacts and monitor classes. Range-based EMP Results apply only to
replicated balanced one-factor/two-factor Crossed designs; other cases use
model variances even with Range charts. The variance-component report always
uses variances. Do not equate range-based EMP with AIAG Average-and-Range.
Effective REML error degrees of freedom are unavailable.
Inspect `result.empReports` for separate variance-based EMP/AIAG Gauge R&R and
effective-resolution reports. EMP excludes interactions from reproducibility
unless `settings.empReports.includeInteractionsInReproducibility` is true;
AIAG includes them. Percentages retain the full model total and excluded
interactions are explicit. Do not add subtotal rows or study percentages.
Optional report settings use `schemaVersion:1`, `alpha:0.05`,
`includeInteractionsInReproducibility:false`, `measurementIncrement:null`,
`lowerTolerance:null` and `upperTolerance:null`. Supply a positive recording
increment only if known. An inferred increment is not verified instrument
resolution. The resolution bounds are .1/.22/2.2 times probable error.
AIAG labels and discrimination-ratio visibility live in presentation
`charts.emp`, not statistical settings. The Shift Detection Profiler is a
separate capability, not a Gauge R&R or effective-resolution output.
`empReports.misclassification` requires both absolute `lowerTolerance` and
`upperTolerance` in the versioned report settings. The working tolerance width
is their difference; conflicting explicit widths reject. Width-only legacy
studies remain valid but cannot locate an acceptance interval.
The model assumes independent normal true parts and measurement error, sharing
the grand mean. Error variance includes all fitted repeatability/bias/interaction
components regardless of the EMP R&R display preference. Inspect `trueGood`,
`rejectedGood`, `acceptedBad`, `rejectGivenGood` and `acceptGivenBad`: the first
three are unconditional/joint probabilities, the last two are conditional.
Values are 0–1, not percentages or observed error rates. Read each conditional
unavailability reason rather than substituting zero for an impossible or
numerically vanishing conditioning event. Do not invent endpoints from a
target, width or observed mean. Adaptive integration is a numerical approximation;
normality and independence remain assumptions.
`result.empReports.comparisons` contains formal operator bias and test-retest
ANOM comparisons for eligible complete, equally replicated two-factor Crossed
designs. Bias uses the operator-by-part interaction mean square and actual DF.
SD dispersion compares pooled within-cell variances; Range compares average
within-cell ranges. Inspect alpha, method, critical-value method, numerical
path count, per-group decisions and explicit unavailability reasons. Joint
Halton calibration is approximate, not reference-platform table parity.
Calibration supports 2–12 operators, alpha .001–.2 and, for ranges, at most
32 cells and 50 repeats per cell. Exact two-group t/F limits do not use those
calibration bounds. `charts.comparisons` controls `centerLine`, `limits`,
`shading` and `style:"points"|"needles"|"connected"` without changing statistics.
For integrated EMP Linearity/Bias, assign numeric `roles.reference` to Standard.
`empReports.linearity` contains complete-pair counts, separate exclusions,
OLS coefficients/tests, regression ANOVA, overall/per-Standard bias and plot
points. Missing/nonfinite optional Standards never change the core EMP sample,
including with the Error missing policy. Constant Standards or fewer than
three complete pairs are explicitly unavailable. Historical-span linearity
still requires historical sigma. Mean-response confidence curves are not
prediction intervals, and per-Standard tests are not multiplicity-adjusted.
`charts.linearity` stores `rawObservations`, `fit`, `confidenceCurves`,
`overallMeanBias`, `averageBias`; all default on except `overallMeanBias`.
EMP chart display preferences under `presentation.charts.diagnostics` are
`centerLine`, `connectPoints`, `limits`, `limitLabels`, `shading`, `separators`
and `rawObservations`. They do not change statistical inputs. Raw observations
apply only to the Average chart; unsupported control limits and their shaded
band stay absent even when enabled.

The older `calculationMode:"dispersionMethodV1"` definitions defaulted to
`chartDispersionType:"standardDeviation", estimator:"reml"`. Gauge SD offers
all six models, not only the initial crossed choice; the mixed three-factor
models require `study:"expanded"` and a third role. Destructive permits only
SD/nested. Other study categories do not have gauge method selectors.

SD gauge studies use explicit `estimator:"reml"` or `"ems"`. EMS supports only
balanced two-factor crossed/nested models with nonnegative estimates. Negative
EMS estimates, failed REML convergence, confounding and invalid designs return
errors, never silently switch to ANOVA. Dense REML currently supports ≤500 rows.
Unequal replication is supported by REML; missing factor-level combinations in
crossed designs are rejected. Bayesian/vendor automatic method selection and
variance-component confidence intervals are not implemented.

For explicit new gauge Range methods, set
`calculationMode:"dispersionMethodV1", chartDispersionType:"range",
estimator:"averageRange"` and a two-factor crossed model. Require complete
balanced repeats, 2–20 parts/operators/trials, no missing observations.
Reject nested/expanded/unbalanced Range; require switching to SD, never fall
back or silently change the design. Average-and-Range uses finite-g
`D(g,m)=sqrt(d2(m)^2+Var(normal range_m)/g)`: EV=mean cell range/D(parts*operators,trials),
AV²=max(0,(operator-mean range/D(1,operators))²−EV²/(parts*trials)),
PV=part-mean range/D(1,parts), GRR²=EV²+AV², TV²=GRR²+PV².
No interaction, BLUP, EMP or full JMP parity is claimed. See `docs/msa.md`
for public Minitab/SAS and MSA-workgroup references and constant precision.

Legacy definitions **omit calculationMode**, retaining the old chart-only
REML/EMS semantics. An omitted chart type means Range. Do not opt old analyses
in while changing unrelated settings/roles/name. Only explicit method selection
converts them. Verify returned workflow/model/executed estimator identity.
Inspect
`dispersion.subgroups`: each is a part/operator/(expanded third-factor)
combination, with actual count and range or sample SD (n−1). Singleton groups
have a null value and explicit reason, not zero; the average excludes them.
Inspect the additive `charts` diagnostics as well: subgroup row identities,
means/counts/ranges/sample SDs, operator/facet summaries and explicitly eligible
X-bar/R/S limits; categorical confusion counts; ordered I/MR and Type I
histogram bins. Rust supplies all chart statistics. Limits require complete
balanced two-factor crossed subgroups, at least two repeats per cell, nonzero
dispersion and independent approximately normal repeated errors. R constants
support n=2..10; S uses c4. Other models remain descriptive with a reason,
including singleton/unbalanced designs. Do not invent missing cells or
interpret nested-only roles as crossed interactions. Full EMP/vendor chart
equivalence is not claimed; see `docs/msa.md` for formulas and public sources.

## Create and execute

Read `references/examples.json` for complete contract examples. Adapt actual
column names, IDs and settings; examples are illustrations, not user data.
`statsplayground_analysis_create` receives:

```json
{
  "analysisKind": "msa",
  "sourceDatasetId": "<observed dataset ID>",
  "draft": {
    "name": "Reference repeatability",
    "definition": {
      "kind": "msa",
      "study": "typeI",
      "roles": {
        "response": {"name":"Measurement","type":"continuous"},
        "part":null,"operator":null,"third":null,"reference":null,"order":null
      },
      "settings": {
        "model":"main","estimator":"reml","calculationMode":"dispersionMethodV1",
        "chartDispersionType":"standardDeviation","confidenceLevel":0.95,
        "sigmaMultiplier":6,"tolerance":null,"referenceValue":10,
        "tolerancePortion":0.2,"historicalSigma":null,
        "maxIterations":200,"convergenceLimit":0.000001,"missingPolicy":"exclude"
      }
    }
  }
}
```

Reference 10 here is illustrative: use the user's known standard. Creation
stores the definition, not results. Preserve returned `data.item.id` and
`configRevision`. Run `statsplayground_analysis_run({"analysisId":"<returned ID>"})`.
Require `data.state.status:"success"` and `data.state.analysisKind:"msa"`.
Verify the result's analysis/source/generation/revision/fingerprint and study
match the request. Do not interpret an error state inside a successful transport
envelope. `metrics[].value:null` means unavailable, not zero; read its reason.

Inspect `components` (variance, study variation, contribution/study/tolerance
percentages, boundary), `agreements` (counts, score intervals, kappa), `points`,
`exclusions`, `warnings`, `estimator`, iterations and convergence score.
Boundary estimates are legitimate zero components, not convergence failures.

Attribute comparisons use Cohen kappa over all repeat combinations within each
item, overall Fleiss kappa, within-rater unanimity and unanimous between-rater
agreement. Wilson score intervals are not cluster-adjusted. Do not claim JMP
numeric parity for this repeat convention without matched reference evidence.
Stability flags only points beyond phase-I 3-sigma limits; it does not implement
subgroup charts, extra run rules, or prove stability from a small sample.
When stability rows are excluded, adjacent MR and limits are suppressed,
not recomputed across missing observations. Constant series retain zeros
without claimed control limits. Attribute ARR remains categorical; confusion
counts require a reference, never numerical averages/ranges of category codes.
Linearity confidence bands concern mean bias, not control limits. Type I
histograms use backend bins without a fitted-normal or process capability claim.
Type I Cg=p*Tol/(k*s), Cgk=(p*Tol−2*abs(bias))/(k*s). A zero denominator is
undefined. Linearity regresses measurement−reference on reference using OLS;
the inference assumes independent repeated standards.

## Report and persist

Write source, study/design, explicit settings, exclusions, available statistics,
assumptions and practical limitations. Do not paste a raw JSON response or apply
an acceptance threshold unless the user supplied the decision rule.

For a requested new report, use `statsplayground_report_create({})`, preserve
returned report ID and document revision, then `statsplayground_report_update`
with `reportId`, `expectedDocumentRevision`, and complete Markdown. Embed the
actual analysis ID on a standalone line outside a code fence:

```text
{{sp-embed kind="msa" id="<returned analysis ID>"}}
```

Read back with `statsplayground_document_get`. Save only when a project path is
established using `statsplayground_project_save({})`. Report path-required errors
honestly. Updating an analysis requires `analysisId`, `analysisKind:"msa"`,
`expectedConfigRevision` and `draft.definition` (the complete definition).
Optional `draft.presentation` preserves `{schemaVersion:1,layout:"msa-v1",
charts:{section:"overview"|"pattern"|"diagnostics",
percentage:"contributionPercent"|"studyPercent",facet:"<level>",operator:"<rater>"}}`.
These chart choices are presentation-only, survive project save/reopen and
are reused by report embeds. They do not change the statistical revision.
Rerun after input changes and revise static conclusions. Never guess revisions
or recreate duplicate documents after uncertain writes.
