# Acceptance-sampling OC curves

StatsPlayground's **Quality Engineering > OC Curves** compares single-sample
attributes acceptance plans. A worksheet is organizational context only; even an
empty worksheet is sufficient. No worksheet columns or observations are consumed.
The initial `n = 50, Ac = 1`, 0-10% chart is an illustration, not a recommended
sampling plan.

## Meaning and assumptions

Count **nonconforming units**, not the number of individual defects. With `X`
nonconforming units in a sample of size `n`, accept if `X <= Ac` and reject if
`X >= Re = Ac + 1`. `Ac = n` always accepts: `Re = n + 1` is unreachable.

| Model | Assumption | Quality input |
|---|---|---|
| Binomial | Independent Bernoulli units with constant probability; sampling with replacement or an explicitly selected large-lot approximation | Percent in the editor; fraction `p` in saved/API inputs |
| Exact hypergeometric | Sample without replacement from `N` units containing exactly `D` nonconforming units | Integer `D`, with the implied `D/N` percentage shown |

The model never switches automatically. Sampling 80 PCBA units from a lot of
1,000 is 8%; this example is not a threshold for choosing a model.

For binomial sampling,
`P(accept) = sum(j=0..Ac) C(n,j) p^j (1-p)^(n-j)`.
For finite lots,
`P(accept) = sum(j=0..Ac) C(D,j) C(N-D,n-j) / C(N,n)`,
restricted to attainable support. Whole-lot sampling (`n = N`) becomes
deterministic.

Rust computes relative log weights around the distribution's mode, independently
accumulates both tails using log-sum-exp, and normalizes them. It does not use
huge factorials, truncate the sum, or obtain a tiny rejection tail by subtracting
an acceptance CDF from one.

## Comparing plans and risks

Add up to eight named plans. Stable IDs preserve associations between curves,
table swatches, risks and interpretation while plans are reordered or removed.
The comparison table shows `n`, `Ac`, `Re`, acceptance at selected quality levels,
achieved risks and specified-target attainment. Selected-quality details also
show rejection probabilities.

AQL and RQL (also called LTPD here) are selected **quality reference points**,
not guarantees. Saved/API inputs retain the field name `ltpd`:

- Producer risk `alpha = P(reject at AQL)`.
- Consumer risk `beta = P(accept at RQL)`.

Supply both reference points with `AQL < RQL`. Desired maximum alpha and/or beta
are optional. Blank targets remain null; absent targets mean **not evaluated**,
not pass. With both targets supplied, both must be met. Rust compares unrounded
probabilities, including positive underflow against a zero target.
For positive targets, comparisons allow relative roundoff of up to
`16 * f64::EPSILON` (about `3.6e-15`) from log/exp evaluation; this is not a
display-rounding tolerance. A zero target always requires mathematical zero.

The report places achieved risks, desired maxima, per-risk attainment and the
plan comparison above the chart. Rust recommends all tied **smallest-sample
entered candidates meeting every supplied target**, not the smallest sample
regardless of risk or the plan with the lowest beta regardless of effort.
With no targets, recommendation is not evaluated; with targets but no qualifying
plan, no candidate is recommended. A one-sided target qualifies candidates only
against that requirement, with an explicit warning about the unspecified risk.
This selects among entered plans; it does not search for new `n`/`Ac` values.

Engineering interpretation identifies all tied minimum-effort/selected-risk
plans and gives named examples with actual sample sizes and achieved risks for
pair-supported trade-offs. Lower `n` means fewer units inspected per lot, not
automatically a more permissive acceptance rule; a higher `Ac` is more permissive
when `n` is held fixed. More inspection can reduce consumer risk; lower producer
risk can come with higher consumer risk. Rankings apply only to the entered plans
and selected reference points. Curves may cross: there is no universal winner.
Consider product criticality, inspection cost and the consequences of accepting
poor quality or rejecting good quality. These results do not establish standards
compliance or automatically determine suitability.

## Bounds, plotting and numerical representation

- Integer `1 <= n <= 10000`, `0 <= Ac <= n`; finite lots additionally require
  `n <= N <= 1000000`.
- One to eight plans, unique nonempty IDs and nonempty names of at most 80
  Unicode characters.
- Zero to eight distinct selected quality levels, independent of plot range.
- Plot range within 0-100%, lower below upper. At most 201 distinct base points
  plus two in-range risk points per plan.
- Finite curves evaluate attainable integer counts only. A range containing no
  attainable count is an error. Sparse output is valid. Stepped, unsmoothed
  connectors do not imply additional intermediate evaluations; tooltips show
  exact evaluated `D/N`.

Probabilities carry `value`, nullable natural `logValue` and `underflowed`.
Mathematical zero is `0/null/false`. A positive probability below floating-point
range is `0/<finite log>/true` and is displayed with an explicit positive-underflow
qualification, never as an ordinary zero.

Changing the model clears incompatible quality/risk inputs with a visible notice,
but retains sample-size/acceptance-number plans. Invalid drafts stay editable;
the application does not silently round counts, clamp parameters or select a
different model.

## Lifecycle and automation

The shared Analysis document stores definitions/presentation only. Results are
recomputed by the typed `run_oc_curve` Rust service. The normal document/source
generation, revision and request-identity stale fences remain active even though
worksheet observations are not read.

Use canonical `analysis.create`, `analysis.update`, `analysis.run` commands or the
corresponding `statsplayground_analysis_*` MCP tools. The instructive
[acceptance-sampling skill](../../.github/skills/acceptance-sampling-oc/SKILL.md)
contains exact input examples. Custom Graph Builder presentation editing is not
supported. Report embeds are live and read-only:
`{{sp-embed kind="ocCurve" id="<analysis-id>"}}`.

The supported scope excludes variables plans, multistage/sequential/skip-lot
sampling, control-chart OC, automatic plan search, Poisson approximation,
AOQ/AOQL/ATI/ASN and inspection-data disposition.

## Reproducible reference checks

`tests/fixtures/generate_oc_curve_reference.py` uses Python integer combinations
and 100-digit Decimal arithmetic, independently of the Rust recurrence. Its
22 cases include both tails, boundary/support cases and large/extreme inputs.
Tests require absolute probability error at most `1e-10`, relative error at most
`1e-8` for reference tails at least `1e-10`, and log error at most `1e-7`.

| Reference | Expected |
|---|---|
| Binomial `n=10, Ac=1, p=0.1` | Acceptance `0.7360989291` |
| Finite `N=10, D=2, n=3, Ac=0` | Acceptance `7/15` |
| Finite `N=10, D=8, n=3, Ac=1` | Acceptance `1/15` |
| `n=1, Ac=0, AQL=.25, LTPD=.5` | Alpha `.25`, beta `.5`; equal maximum targets pass |
| Binomial `n=10000, Ac=0, p=.5` | Positive underflow, log acceptance `-10000 ln(2)` |
| Binomial `n=10000, Ac=9999, AQL=.5` | Positive underflow alpha fails a zero maximum target |

Run the numerical suite with
`cargo test --manifest-path src-tauri/Cargo.toml oc_curve --lib`,
the focused frontend gates with `npm run test:oc-curve`, and the complete Analysis
gate with `npm run test:analysis`. Native save/reopen and visual acceptance,
contributor UAT and any mainstream-tool comparison are separate evidence; passing
the independent reference suite does not establish those checks.
