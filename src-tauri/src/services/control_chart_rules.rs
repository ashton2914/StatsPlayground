use crate::models::control_chart::{ImrRuleHit, SpcRule};

pub(super) fn rule_window_length(rule: SpcRule) -> usize {
    use SpcRule::*;
    match rule {
        Beyond3 => 1,
        Run9 => 9,
        Run8 | Outside8 => 8,
        Trend6 => 6,
        Alternating14 => 14,
        TwoOfThree2 => 3,
        FourOfFive1 => 5,
        Within15 => 15,
    }
}

pub(super) fn evaluate_imr_rules(
    values: &[f64],
    center: f64,
    sigma: f64,
    rules: &[SpcRule],
) -> Vec<ImrRuleHit> {
    use SpcRule::*;
    let mut hits = Vec::new();
    if sigma <= 0.0 || !sigma.is_finite() {
        return hits;
    }
    for &rule in rules {
        let length = rule_window_length(rule);
        for (start, window) in values.windows(length).enumerate() {
            let zone_count = |direction: f64, threshold: f64| {
                window
                    .iter()
                    .filter(|&&v| {
                        if direction > 0.0 {
                            v > center + threshold * sigma
                        } else {
                            v < center - threshold * sigma
                        }
                    })
                    .count()
            };
            let triggered = match rule {
                Beyond3 => window[0] < center - 3.0 * sigma || window[0] > center + 3.0 * sigma,
                Run8 | Run9 => zone_count(1.0, 0.0) == length || zone_count(-1.0, 0.0) == length,
                Trend6 => {
                    window.windows(2).all(|p| p[1] > p[0]) || window.windows(2).all(|p| p[1] < p[0])
                }
                Alternating14 => window
                    .windows(3)
                    .all(|p| (p[1] > p[0] && p[2] < p[1]) || (p[1] < p[0] && p[2] > p[1])),
                TwoOfThree2 => zone_count(1.0, 2.0) >= 2 || zone_count(-1.0, 2.0) >= 2,
                FourOfFive1 => zone_count(1.0, 1.0) >= 4 || zone_count(-1.0, 1.0) >= 4,
                Within15 => window
                    .iter()
                    .all(|&v| v > center - sigma && v < center + sigma),
                Outside8 => window
                    .iter()
                    .all(|&v| v < center - sigma || v > center + sigma),
            };
            if triggered {
                hits.push(ImrRuleHit {
                    rule,
                    start,
                    end: start + length - 1,
                });
            }
        }
    }
    hits.sort_by_key(|h| (h.end, h.rule));
    hits
}
