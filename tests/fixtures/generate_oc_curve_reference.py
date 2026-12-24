"""Independent exact-integer OC references; run from the repository root."""

import json
import math
from decimal import Decimal, localcontext
from pathlib import Path


def probability(numerator, denominator):
    with localcontext() as context:
        context.prec = 100
        value = Decimal(numerator) / Decimal(denominator)
        return {
            "decimal": str(value),
            "log": None if numerator == 0 else str(value.ln()),
        }


def reference(model, n, c, numerator, denominator, **level):
    return {
        "model": model, "sampleSize": n, "acceptanceNumber": c, **level,
        "acceptance": probability(numerator, denominator),
        "rejection": probability(denominator - numerator, denominator),
    }


cases = []
for n, c, a, b in [
    (10, 1, 1, 10), (50, 1, 1, 100), (50, 1, 1, 20),
    (32, 1, 1, 20), (80, 2, 1, 20), (125, 2, 1, 20),
    (10_000, 0, 1, 2), (10_000, 9_999, 1, 2),
    (10_000, 0, 1, 1_000_000), (10, 0, 0, 1), (10, 9, 1, 1),
]:
    denominator = b**n
    numerator = denominator - a**n if c == n - 1 else sum(
        math.comb(n, k) * a**k * (b-a)**(n-k) for k in range(c+1))
    cases.append(reference(
        "binomial", n, c, numerator, denominator, fraction=a/b))

for N, D, n, c in [
    (10, 2, 3, 0), (10, 8, 3, 1), (1_000, 10, 80, 1),
    (1_000, 50, 80, 2), (1_000, 500, 80, 40),
    (1_000_000, 100, 10_000, 0), (1_000_000, 500_000, 10_000, 0),
    (1_000_000, 0, 10_000, 0), (1_000, 5, 1_000, 4),
    (1_000, 5, 1_000, 5), (10, 10, 3, 3),
]:
    denominator = math.comb(N, n)
    numerator = sum(math.comb(D, k) * math.comb(N-D, n-k)
                    for k in range(max(0, n-(N-D)), min(c, n, D)+1))
    cases.append(reference(
        "hypergeometric", n, c, numerator, denominator,
        lotSize=N, lotNonconforming=D))

output = Path("tests") / "fixtures" / "oc-curve-reference.json"
output.write_text(json.dumps({
    "provenance": "generate_oc_curve_reference.py; exact math.comb integer ratios; Decimal precision=100; natural logs",
    "cases": cases,
}, indent=2) + "\n", encoding="utf-8")
print(f"Generated {len(cases)} independent reference cases")
