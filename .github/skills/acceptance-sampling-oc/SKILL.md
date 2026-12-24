---
name: acceptance-sampling-oc
description: Create, update and interpret StatsPlayground single-sample attributes acceptance-sampling OC curves. Use for lot acceptance, comparing sample size and acceptance number, binomial versus exact finite-lot hypergeometric models, AQL/LTPD producer-consumer risks and desired risk targets. Not for control-chart OC, variables plans, multistage sampling or automatic plan optimization.
---

# Acceptance-sampling OC curves

Use the shared `ocCurve` Analysis kind through `analysis.create`, `analysis.update`
and `analysis.run`. The MCP tools are `statsplayground_analysis_create`,
`statsplayground_analysis_update` and `statsplayground_analysis_run`; their arguments
are the corresponding command inputs, not an additional command envelope.

An existing worksheet provides organizational context only. An empty worksheet is
sufficient: do not request or invent measurement columns or observations.

## Choose the model explicitly

- Use `{"type":"binomial"}` for independent Bernoulli units with constant
  nonconforming probability, replacement sampling or an explicitly chosen
  large-lot approximation.
- Use `{"type":"hypergeometric","lotSize":1000}` for exact sampling without
  replacement from a finite lot. Supply exact integer nonconforming lot counts,
  not rounded percentages. A sample of 80 out of 1,000 is 8%; that example is not
  an automatic model-selection threshold.
- Count **nonconforming units**, not individual defects. Accept when `X <= Ac`;
  reject at `Re = Ac + 1`. When `Ac = n`, rejection is unreachable.

## Reproducible create/run example

Resolve the real source worksheet ID first. Submit this `analysis.create` input:

```json
{
  "analysisKind": "ocCurve",
  "sourceDatasetId": "<existing-worksheet-id>",
  "draft": {
    "name": "Illustrative acceptance sampling",
    "definition": {
      "kind": "ocCurve",
      "model": { "type": "binomial" },
      "plans": [
        { "id": "plan-a", "name": "A", "sampleSize": 10, "acceptanceNumber": 1 }
      ],
      "plotRange": { "lowerPercent": 0, "upperPercent": 10 },
      "evaluationPoints": [{ "kind": "fraction", "value": 0.1 }],
      "riskPoints": null
    }
  }
}
```

Run `analysis.run` with `{"analysisId":"<returned-item-id>"}`. At 10%
nonconforming, this example has acceptance probability `0.7360989291`.
Use the actual run result; do not compute a frontend or agent-side replacement
for an unavailable or failed application result.

For finite-lot input, select the hypergeometric model and change every quality
level to `{"kind":"lotCount","value":10}` for exactly 10 nonconforming units.
Keep common sample-size/acceptance-number plans when changing models, but obtain
new quality levels and risk settings because their units change.

## Risks and revisioned edits

Specify both ordered reference points, with nullable optional targets:

```json
{
  "aql": { "kind": "fraction", "value": 0.01 },
  "ltpd": { "kind": "fraction", "value": 0.05 },
  "alphaTarget": 0.05,
  "betaTarget": 0.1
}
```

These are illustrative choices, not default standards. Producer risk is
`alpha = P(reject at AQL)`; consumer risk is `beta = P(accept at LTPD)`.
Targets are optional maxima, not achieved risks. If neither is supplied,
attainment is **not evaluated**, not a pass. Both supplied targets must be met.

For `analysis.update`, provide `analysisId`, `analysisKind:"ocCurve"`,
the current `expectedConfigRevision` and `draft.definition`. Re-read after a
revision conflict rather than overwriting a newer edit. Preserve stable plan IDs
while renaming or reordering plans. Run again after an accepted input update.

## Bounds and interpretation

Allow 1-8 plans, integer `1 <= n <= 10000`, `0 <= Ac <= n`, and finite
`n <= N <= 1000000`. IDs/names are nonempty and at most 80 characters; IDs are
unique. Allow 0-8 distinct selected quality levels. Plot bounds are percentages
in `[0,100]`, lower below upper. Finite-lot ranges need an attainable integer
count. Evaluation levels may be outside the plot.

Report achieved alpha/beta, all tied least-inspection/risk plan IDs and specified
target attainment from Rust. Explain inspection/protection and producer/consumer
trade-offs; do not infer a universal winner or global dominance from two
reference points. Positive underflow remains positive: display the underflow
qualification and finite `log(P)`, never an unqualified zero.

Saved projects retain inputs, not results. A live read-only report can embed:
`{{sp-embed kind="ocCurve" id="<analysis-id>"}}`.

Do not claim standards compliance, release acceptance or automatic suitability.
Variables/multistage plans, automatic n/Ac search, AOQ/AOQL/ATI/ASN and
inspection-data disposition are outside this feature.

See [the method guide](../../../docs/analysis-methods/acceptance-sampling-oc.md)
for assumptions, reference cases and verification commands.
