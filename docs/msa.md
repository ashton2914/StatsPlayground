# Measurement System Analysis

Analyze → Quality Engineering → Measurement System Analysis creates a shared
Analysis document. Definitions, not computed outputs, are saved in projects.
Editing increments the configuration revision; source changes invalidate results.
The same create/update/run/report lifecycle is available through sp-mcp, with
the bundled `sp-msa-analyze` skill.

## Study models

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

## Chart dispersion type

Continuous gauge studies (crossed, advanced, expanded and destructive) offer
**Range** and **Standard Deviation** radio options. The choice changes the
dispersion chart, not the selected REML/EMS GR&R estimator or its variance
components. It is not exposed for attribute, linearity/bias, stability or Type I.
Existing definitions without `settings.chartDispersionType` remain valid and use
Range; newly created definitions explicitly record `"range"`. MCP create/update
accept `"range"` or `"standardDeviation"` through the same typed settings.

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
documentation. The launch documentation separately describes **EMP-specific**
estimator coupling; EMP is not implemented here. This chart does not implement
JMP's control-limit/shading or separator options and is not a full JMP chart
parity claim.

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

- **Type I:** sample SD, bias, t-test and bias confidence interval, drift,
  hysteresis, Cg=p×Tol/(k×s), Cgk=(p×Tol−2×|bias|)/(k×s).
  Optional tolerance-dependent values remain unavailable without tolerance.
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
