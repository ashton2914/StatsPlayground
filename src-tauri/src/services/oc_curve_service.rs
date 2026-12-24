use std::collections::HashSet;

use crate::error::AppError;
use crate::models::oc_curve::*;
use crate::state::AppState;

pub struct OcCurveService<'a> {
    state: &'a AppState,
}

impl<'a> OcCurveService<'a> {
    pub fn new(state: &'a AppState) -> Self {
        Self { state }
    }

    pub fn run(&self, request: OcCurveRequest) -> Result<OcCurveResponse, AppError> {
        validate_definition(&request.definition)?;
        if request.analysis_kind != "ocCurve"
            || request.analysis_id.trim().is_empty()
            || request.dataset_id.trim().is_empty()
            || request.config_revision == 0
            || request.request_fingerprint.trim().is_empty()
        {
            return Err(invalid("Invalid OC request identity"));
        }
        self.check_source(&request)?;
        let result = compute_oc_curve(&request.definition)?;
        self.check_source(&request)?;
        Ok(OcCurveResponse {
            analysis_kind: request.analysis_kind,
            analysis_id: request.analysis_id,
            dataset_id: request.dataset_id,
            generation: request.generation,
            config_revision: request.config_revision,
            request_fingerprint: request.request_fingerprint,
            result,
        })
    }

    fn check_source(&self, request: &OcCurveRequest) -> Result<(), AppError> {
        let db = self
            .state
            .db
            .lock()
            .map_err(|e| AppError::Database(e.to_string()))?;
        if db.get_dataset_generation(&request.dataset_id)? != request.generation {
            return Err(invalid("Stale OC worksheet generation"));
        }
        Ok(())
    }
}

fn invalid(message: &str) -> AppError {
    AppError::InvalidParam(message.into())
}

fn valid_probability(value: f64) -> bool {
    value.is_finite() && (0.0..=1.0).contains(&value)
}

fn level_fraction(model: &OcCurveModel, level: &OcQualityLevel) -> Result<f64, AppError> {
    match (model, level) {
        (OcCurveModel::Binomial {}, OcQualityLevel::Fraction { value })
            if valid_probability(*value) =>
        {
            Ok(*value)
        }
        (OcCurveModel::Hypergeometric { lot_size }, OcQualityLevel::LotCount { value })
            if *lot_size > 0 && value <= lot_size =>
        {
            Ok(*value as f64 / *lot_size as f64)
        }
        _ => Err(invalid(
            "OC quality level must match the selected model and its valid range",
        )),
    }
}

fn finite_plot_bounds(range: &OcPlotRange, lot_size: u64) -> (u64, u64) {
    let percent = |count: u64| 100.0 * count as f64 / lot_size as f64;
    let mut lower = (range.lower_percent * lot_size as f64 / 100.0).ceil() as u64;
    let mut upper = (range.upper_percent * lot_size as f64 / 100.0).floor() as u64;
    // Compare in the input's percentage units to undo scaled-integer roundoff.
    if lower > 0 && percent(lower - 1) >= range.lower_percent {
        lower -= 1;
    } else if percent(lower) < range.lower_percent {
        lower += 1;
    }
    if upper < lot_size && percent(upper + 1) <= range.upper_percent {
        upper += 1;
    } else if percent(upper) > range.upper_percent {
        upper -= 1;
    }
    (lower, upper)
}

pub fn validate_definition(d: &OcCurveDefinition) -> Result<(), AppError> {
    let r = &d.plot_range;
    if d.kind != "ocCurve"
        || d.plans.is_empty()
        || d.plans.len() > 8
        || d.evaluation_points.len() > 8
        || !r.lower_percent.is_finite()
        || !r.upper_percent.is_finite()
        || r.lower_percent < 0.0
        || r.upper_percent > 100.0
        || r.lower_percent >= r.upper_percent
    {
        return Err(invalid(
            "OC curves require 1-8 plans, at most 8 evaluations and a valid 0-100% plot range",
        ));
    }
    if let OcCurveModel::Hypergeometric { lot_size } = d.model {
        if !(1..=1_000_000).contains(&lot_size) {
            return Err(invalid(
                "Finite lot size must be an integer from 1 to 1000000",
            ));
        }
        let (lower, upper) = finite_plot_bounds(r, lot_size);
        if lower > upper {
            return Err(invalid(
                "The plot range contains no attainable finite-lot nonconforming count",
            ));
        }
    }
    let mut ids = HashSet::new();
    for plan in &d.plans {
        if plan.id.trim().is_empty()
            || plan.name.trim().is_empty()
            || plan.id.chars().count() > 80
            || plan.name.chars().count() > 80
            || !ids.insert(&plan.id)
            || !(1..=10_000).contains(&plan.sample_size)
            || plan.acceptance_number > plan.sample_size
            || matches!(d.model, OcCurveModel::Hypergeometric { lot_size } if plan.sample_size > lot_size)
        {
            return Err(invalid("OC plans require distinct nonempty IDs/names of at most 80 characters, 1 <= n <= 10000 and 0 <= Ac <= n <= N"));
        }
    }
    let mut levels = Vec::new();
    for level in &d.evaluation_points {
        let fraction = level_fraction(&d.model, level)?;
        if levels.contains(&fraction) {
            return Err(invalid("Selected OC quality levels must be distinct"));
        }
        levels.push(fraction);
    }
    if let Some(risk) = &d.risk_points {
        if level_fraction(&d.model, &risk.aql)? >= level_fraction(&d.model, &risk.ltpd)?
            || risk.alpha_target.is_some_and(|x| !valid_probability(x))
            || risk.beta_target.is_some_and(|x| !valid_probability(x))
        {
            return Err(invalid(
                "AQL must be below LTPD and optional risk targets must be probabilities in [0,1]",
            ));
        }
    }
    Ok(())
}

fn log_add(a: f64, b: f64) -> f64 {
    if a == f64::NEG_INFINITY {
        return b;
    }
    if b == f64::NEG_INFINITY {
        return a;
    }
    let maximum = a.max(b);
    maximum + (a.min(b) - maximum).exp().ln_1p()
}

fn probability(log_mass: f64, log_total: f64) -> Result<OcProbability, AppError> {
    if log_mass == f64::NEG_INFINITY {
        return Ok(OcProbability {
            value: 0.0,
            log_value: None,
            underflowed: false,
        });
    }
    let log_value = log_mass - log_total;
    let value = log_value.exp();
    if !log_value.is_finite() || !valid_probability(value) {
        return Err(AppError::Stats(
            "OC probability calculation was not finite or normalized".into(),
        ));
    }
    Ok(OcProbability {
        value,
        log_value: Some(log_value),
        underflowed: value == 0.0,
    })
}

fn tails(
    model: &OcCurveModel,
    n: u64,
    c: u64,
    level: &OcQualityLevel,
) -> Result<(OcProbability, OcProbability), AppError> {
    let p = level_fraction(model, level)?;
    let (lo, hi, mode) = match (model, level) {
        (OcCurveModel::Binomial {}, _) => {
            if p == 0.0 {
                (0, 0, 0)
            } else if p == 1.0 {
                (n, n, n)
            } else {
                (0, n, (((n + 1) as f64 * p).floor() as u64).min(n))
            }
        }
        (
            OcCurveModel::Hypergeometric { lot_size: total },
            OcQualityLevel::LotCount { value: d },
        ) => {
            let lo = n.saturating_sub(total - d);
            let hi = n.min(*d);
            let mode = ((n + 1) * (d + 1) / (total + 2)).clamp(lo, hi);
            (lo, hi, mode)
        }
        _ => return Err(invalid("OC model and quality level do not match")),
    };
    if c < lo {
        return Ok((probability(f64::NEG_INFINITY, 0.0)?, probability(0.0, 0.0)?));
    }
    if c >= hi {
        return Ok((probability(0.0, 0.0)?, probability(f64::NEG_INFINITY, 0.0)?));
    }

    // Relative log weights centered at the mode avoid huge factorials and underflow
    // before normalization; accumulate both tails independently, not as 1 - CDF.
    let log_ratio = |x: u64| -> f64 {
        match (model, level) {
            (OcCurveModel::Binomial {}, _) => {
                ((n - x) as f64).ln() - ((x + 1) as f64).ln() + p.ln() - (-p).ln_1p()
            }
            (
                OcCurveModel::Hypergeometric { lot_size: total },
                OcQualityLevel::LotCount { value: d },
            ) => {
                ((d - x) as f64).ln() - ((x + 1) as f64).ln() + ((n - x) as f64).ln()
                    - ((*total as i64 - *d as i64 - n as i64 + x as i64 + 1) as f64).ln()
            }
            _ => f64::NAN,
        }
    };
    let mut lower = f64::NEG_INFINITY;
    let mut upper = f64::NEG_INFINITY;
    let mut add = |x: u64, weight: f64| {
        if x <= c {
            lower = log_add(lower, weight);
        } else {
            upper = log_add(upper, weight);
        }
    };
    add(mode, 0.0);
    let mut weight = 0.0;
    for x in mode..hi {
        weight += log_ratio(x);
        add(x + 1, weight);
    }
    weight = 0.0;
    for x in (lo..mode).rev() {
        weight -= log_ratio(x);
        add(x, weight);
    }
    let total = log_add(lower, upper);
    Ok((probability(lower, total)?, probability(upper, total)?))
}

fn point(
    d: &OcCurveDefinition,
    plan: &OcCurvePlan,
    level: &OcQualityLevel,
) -> Result<OcCurvePoint, AppError> {
    let (acceptance, rejection) = tails(&d.model, plan.sample_size, plan.acceptance_number, level)?;
    Ok(OcCurvePoint {
        fraction_nonconforming: level_fraction(&d.model, level)?,
        lot_nonconforming: match level {
            OcQualityLevel::LotCount { value } => Some(*value),
            _ => None,
        },
        acceptance,
        rejection,
    })
}

fn meets(value: &OcProbability, target: f64) -> bool {
    if target == 0.0 {
        return value.log_value.is_none();
    }
    if value.underflowed {
        return value.log_value.is_some_and(|x| x <= target.ln());
    }
    // A small relative allowance covers log/exp roundoff, never a zero target.
    value.value <= target || value.value - target <= 16.0 * f64::EPSILON * target
}

fn log_rank(probability: &OcProbability) -> f64 {
    probability.log_value.unwrap_or(f64::NEG_INFINITY)
}

fn summarize(plans: &[OcCurvePlanResult]) -> OcCurveComparison {
    let least = plans.iter().map(|p| p.sample_size).min();
    let alpha = plans
        .iter()
        .filter_map(|p| p.risks.as_ref().map(|r| log_rank(&r.alpha)))
        .min_by(f64::total_cmp);
    let beta = plans
        .iter()
        .filter_map(|p| p.risks.as_ref().map(|r| log_rank(&r.beta)))
        .min_by(f64::total_cmp);
    let id_set = |predicate: &dyn Fn(&OcCurvePlanResult) -> bool| {
        plans
            .iter()
            .filter(|p| predicate(p))
            .map(|p| p.plan_id.clone())
            .collect::<Vec<_>>()
    };
    let qualifies = |p: &OcCurvePlanResult| {
        p.risks
            .as_ref()
            .is_some_and(|r| r.meets_targets == Some(true))
    };
    let targets_evaluated = plans
        .iter()
        .any(|p| p.risks.as_ref().is_some_and(|r| r.meets_targets.is_some()));
    let least_qualifying = plans
        .iter()
        .filter(|p| qualifies(p))
        .map(|p| p.sample_size)
        .min();
    let tradeoff_pair = |predicate: &dyn Fn(&OcCurvePlanResult, &OcCurvePlanResult) -> bool| {
        plans.iter().find_map(|a| {
            plans
                .iter()
                .find(|b| predicate(a, b))
                .map(|b| [a.plan_id.clone(), b.plan_id.clone()])
        })
    };
    let inspection_pair = tradeoff_pair(&|a, b| match (&a.risks, &b.risks) {
        (Some(ar), Some(br)) => {
            a.sample_size < b.sample_size && log_rank(&ar.beta) > log_rank(&br.beta)
        }
        _ => false,
    });
    let risk_pair = tradeoff_pair(&|a, b| match (&a.risks, &b.risks) {
        (Some(ar), Some(br)) => {
            log_rank(&ar.alpha) < log_rank(&br.alpha) && log_rank(&ar.beta) > log_rank(&br.beta)
        }
        _ => false,
    });
    OcCurveComparison {
        least_inspection_plan_ids: id_set(&|p| Some(p.sample_size) == least),
        lowest_producer_risk_plan_ids: id_set(&|p| {
            p.risks
                .as_ref()
                .is_some_and(|r| Some(log_rank(&r.alpha)) == alpha)
        }),
        lowest_consumer_risk_plan_ids: id_set(&|p| {
            p.risks
                .as_ref()
                .is_some_and(|r| Some(log_rank(&r.beta)) == beta)
        }),
        plans_meeting_targets: targets_evaluated.then(|| id_set(&qualifies)),
        recommended_plan_ids: targets_evaluated
            .then(|| id_set(&|p| qualifies(p) && Some(p.sample_size) == least_qualifying)),
        inspection_protection_tradeoff: inspection_pair.is_some(),
        producer_consumer_tradeoff: risk_pair.is_some(),
        inspection_protection_tradeoff_plans: inspection_pair,
        producer_consumer_tradeoff_plans: risk_pair,
    }
}

pub fn compute_oc_curve(d: &OcCurveDefinition) -> Result<OcCurveResult, AppError> {
    validate_definition(d)?;
    let r = &d.plot_range;
    let mut levels = match d.model {
        OcCurveModel::Binomial {} => (0..=200)
            .map(|i| OcQualityLevel::Fraction {
                value: match i {
                    0 => r.lower_percent / 100.0,
                    200 => r.upper_percent / 100.0,
                    _ => ((r.lower_percent
                        + (r.upper_percent - r.lower_percent) * i as f64 / 200.0)
                        / 100.0)
                        .clamp(r.lower_percent / 100.0, r.upper_percent / 100.0),
                },
            })
            .collect::<Vec<_>>(),
        OcCurveModel::Hypergeometric { lot_size } => {
            let (lower, upper) = finite_plot_bounds(r, lot_size);
            let steps = 200.min(upper - lower);
            (0..=steps)
                .map(|i| OcQualityLevel::LotCount {
                    value: if steps == 0 {
                        lower
                    } else {
                        lower + (upper - lower) * i / steps
                    },
                })
                .collect()
        }
    };
    if let Some(risk) = &d.risk_points {
        for level in [&risk.aql, &risk.ltpd] {
            let percent = level_fraction(&d.model, level)? * 100.0;
            if percent >= r.lower_percent && percent <= r.upper_percent {
                levels.push(level.clone());
            }
        }
    }
    // All levels were validated above; sorting never substitutes a model or value.
    levels.sort_by(|a, b| {
        let value = |x: &OcQualityLevel| match x {
            OcQualityLevel::Fraction { value } => *value,
            OcQualityLevel::LotCount { value } => *value as f64,
        };
        value(a).total_cmp(&value(b))
    });
    levels.dedup_by(|a, b| match (a, b) {
        (OcQualityLevel::Fraction { value: a }, OcQualityLevel::Fraction { value: b }) => a == b,
        (OcQualityLevel::LotCount { value: a }, OcQualityLevel::LotCount { value: b }) => a == b,
        _ => false,
    });
    let mut plans = Vec::with_capacity(d.plans.len());
    for plan in &d.plans {
        let risks = match &d.risk_points {
            None => None,
            Some(risk) => {
                let aql = point(d, plan, &risk.aql)?;
                let ltpd = point(d, plan, &risk.ltpd)?;
                let alpha = aql.rejection.clone();
                let beta = ltpd.acceptance.clone();
                let a = risk.alpha_target.map(|t| meets(&alpha, t));
                let b = risk.beta_target.map(|t| meets(&beta, t));
                Some(OcRiskResult {
                    aql,
                    ltpd,
                    alpha,
                    beta,
                    alpha_meets_target: a,
                    beta_meets_target: b,
                    meets_targets: if a.is_some() || b.is_some() {
                        Some(a != Some(false) && b != Some(false))
                    } else {
                        None
                    },
                })
            }
        };
        plans.push(OcCurvePlanResult {
            plan_id: plan.id.clone(),
            sample_size: plan.sample_size,
            acceptance_number: plan.acceptance_number,
            rejection_number: plan.acceptance_number + 1,
            curve: levels
                .iter()
                .map(|l| point(d, plan, l))
                .collect::<Result<_, _>>()?,
            evaluations: d
                .evaluation_points
                .iter()
                .map(|l| point(d, plan, l))
                .collect::<Result<_, _>>()?,
            risks,
        });
    }
    let comparison = summarize(&plans);
    Ok(OcCurveResult { plans, comparison })
}
