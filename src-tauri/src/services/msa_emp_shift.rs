use std::sync::atomic::{AtomicBool, Ordering};

use crate::error::AppError;
use crate::models::msa_emp_shift::*;
use statrs::distribution::{ContinuousCDF, Normal};
use statrs::function::erf::erfc;

use super::emp_numerics::{primes, scramble_word, CALIBRATION_SAMPLES};

const WORK_LIMIT: usize = 16_777_216;

fn invalid(message: &str) -> AppError {
    AppError::InvalidParam(format!("EMP shift profiler: {message}"))
}

fn check_cancel(cancel: &AtomicBool) -> Result<(), AppError> {
    if cancel.load(Ordering::Acquire) {
        Err(invalid("request cancelled"))
    } else {
        Ok(())
    }
}

fn uniform(path: usize, dimension: usize, primes: &[u32]) -> f64 {
    let mut index = path % (CALIBRATION_SAMPLES / 8) + 1;
    let batch = path / (CALIBRATION_SAMPLES / 8);
    let base = primes[dimension] as u64;
    let seed =
        (dimension as u64 + 1).wrapping_add((batch as u64 + 1).wrapping_mul(0x9e3779b97f4a7c15));
    let rotation = (scramble_word(seed ^ 0xd1b54a32d192ed03) >> 11) as f64 / (1_u64 << 53) as f64;
    let mut prefix = seed;
    let mut weight = 1.0 / base as f64;
    let mut value = 0.0;
    loop {
        let word = scramble_word(prefix);
        let a = 1 + word % (base - 1);
        let b = scramble_word(word ^ 0x94d049bb133111eb) % base;
        let digit = index as u64 % base;
        value += ((a * digit + b) % base) as f64 * weight;
        prefix = scramble_word(prefix ^ (digit + 1).wrapping_mul(0xbf58476d1ce4e5b9));
        index /= base as usize;
        if weight < 1e-10 {
            break;
        }
        weight /= base as f64;
    }
    (value + rotation)
        .fract()
        .clamp(f64::EPSILON, 1.0 - f64::EPSILON)
}

fn sequence(rules: &MsaEmpShiftRules) -> bool {
    rules.rule2.enabled
        || rules.rule3.enabled
        || rules.rule4.enabled
        || rules.rule5.enabled
        || rules.rule6.enabled
        || rules.rule7.enabled
        || rules.rule8.enabled
}

fn scales(s: &MsaEmpShiftSettings) -> Result<(f64, f64, f64), AppError> {
    let root_n = (s.subgroup_size as f64).sqrt();
    let chart = (s.in_control_part_sd / root_n)
        .hypot(s.bias_sd)
        .hypot(s.repeatability_sd / root_n);
    let shifted = (s.shifted_part_sd / root_n)
        .hypot(s.bias_sd)
        .hypot(s.repeatability_sd / root_n);
    let mean = s.mean_shift / chart;
    let ratio = shifted / chart;
    if chart <= 0.0
        || !chart.is_finite()
        || !shifted.is_finite()
        || !(mean.abs() + 40.0 * ratio).is_finite()
    {
        return Err(invalid(
            "positive finite chart sigma and representable standardized scales required",
        ));
    }
    Ok((mean, ratio, chart))
}

fn with_input(s: &MsaEmpShiftSettings, axis: MsaEmpShiftAxis, value: f64) -> MsaEmpShiftSettings {
    let mut point = s.clone();
    match axis {
        MsaEmpShiftAxis::MeanShift => point.mean_shift = value,
        MsaEmpShiftAxis::ShiftedPartSd => point.shifted_part_sd = value,
        MsaEmpShiftAxis::BiasSd => point.bias_sd = value,
        MsaEmpShiftAxis::RepeatabilitySd => point.repeatability_sd = value,
        MsaEmpShiftAxis::InControlPartSd => point.in_control_part_sd = value,
    }
    point
}

fn inputs(s: &MsaEmpShiftSettings) -> Vec<(f64, MsaEmpShiftSettings)> {
    let mut points = vec![(0.0, s.clone())];
    if let Some(curve) = &s.curve {
        for i in 0..curve.points {
            let t = i as f64 / (curve.points - 1) as f64;
            let value = (1.0 - t) * curve.lower + t * curve.upper;
            points.push((value, with_input(s, curve.input, value)));
        }
    }
    points
}

pub(super) fn validate(s: &MsaEmpShiftSettings) -> Result<(), AppError> {
    let r = &s.rules;
    if s.schema_version != 1
        || !(1..=10000).contains(&s.subgroup_size)
        || !(1..=256).contains(&s.subgroup_count)
        || !s.mean_shift.is_finite()
        || [
            s.shifted_part_sd,
            s.in_control_part_sd,
            s.bias_sd,
            s.repeatability_sd,
        ]
        .iter()
        .any(|sd| !sd.is_finite() || *sd < 0.0)
        || [
            r.rule1.threshold,
            r.rule5.threshold,
            r.rule6.threshold,
            r.rule7.threshold,
            r.rule8.threshold,
        ]
        .iter()
        .any(|v| !v.is_finite() || *v <= 0.0 || *v > 12.0)
        || !(2..=256).contains(&r.rule2.window)
        || !(2..=256).contains(&r.rule3.window)
        || !(3..=256).contains(&r.rule4.window)
        || [
            r.rule5.window,
            r.rule6.window,
            r.rule7.window,
            r.rule8.window,
        ]
        .iter()
        .any(|v| !(1..=256).contains(v))
        || r.rule5.count == 0
        || r.rule5.count > r.rule5.window
        || r.rule6.count == 0
        || r.rule6.count > r.rule6.window
    {
        return Err(invalid(
            "invalid version, inputs or rule windows/thresholds",
        ));
    }
    if let Some(c) = &s.curve {
        if !(2..=21).contains(&c.points)
            || !c.lower.is_finite()
            || !c.upper.is_finite()
            || c.lower >= c.upper
            || (c.input != MsaEmpShiftAxis::MeanShift && c.lower < 0.0)
        {
            return Err(invalid("invalid continuous-input curve"));
        }
    }
    let points = inputs(s);
    if sequence(r) && (points.len() + 1) * CALIBRATION_SAMPLES * s.subgroup_count > WORK_LIMIT {
        return Err(invalid(
            "point-path-subgroup work exceeds 16777216; reduce subgroups or curve points",
        ));
    }
    for (_, point) in &points {
        scales(point)?;
    }
    Ok(())
}

fn update_counts(counts: &mut [usize; 2], value: f64, expired: Option<f64>, threshold: f64) {
    counts[0] += usize::from(value > threshold);
    counts[1] += usize::from(value < -threshold);
    if let Some(value) = expired {
        counts[0] -= usize::from(value > threshold);
        counts[1] -= usize::from(value < -threshold);
    }
}

fn sign(value: f64) -> i8 {
    if value > 0.0 {
        1
    } else if value < 0.0 {
        -1
    } else {
        0
    }
}

fn signals(values: &[f64], r: &MsaEmpShiftRules) -> bool {
    let (mut side_run, mut previous_side) = (0, 0);
    let (mut trend_run, mut alternating_run, mut previous_direction) = (1, 1, 0);
    let (mut within_run, mut outside_run) = (0, 0);
    let (mut fifth, mut sixth) = ([0; 2], [0; 2]);
    for (i, &v) in values.iter().enumerate() {
        if r.rule1.enabled && v.abs() > r.rule1.threshold {
            return true;
        }
        let side = sign(v);
        side_run = if side == 0 {
            0
        } else if side == previous_side {
            side_run + 1
        } else {
            1
        };
        previous_side = side;
        if r.rule2.enabled && side_run >= r.rule2.window {
            return true;
        }
        if i > 0 {
            // Compare, rather than subtract, to retain order at large finite scales.
            let direction = if v > values[i - 1] {
                1
            } else if v < values[i - 1] {
                -1
            } else {
                0
            };
            trend_run = if direction == 0 {
                1
            } else if direction == previous_direction {
                trend_run + 1
            } else {
                2
            };
            alternating_run = if direction == 0 {
                1
            } else if previous_direction != 0 && direction != previous_direction {
                alternating_run + 1
            } else {
                2
            };
            previous_direction = direction;
            if r.rule3.enabled && trend_run >= r.rule3.window {
                return true;
            }
            if r.rule4.enabled && alternating_run >= r.rule4.window {
                return true;
            }
        }
        if r.rule5.enabled {
            update_counts(
                &mut fifth,
                v,
                i.checked_sub(r.rule5.window).map(|j| values[j]),
                r.rule5.threshold,
            );
            if i + 1 >= r.rule5.window && fifth.iter().any(|count| *count >= r.rule5.count) {
                return true;
            }
        }
        if r.rule6.enabled {
            update_counts(
                &mut sixth,
                v,
                i.checked_sub(r.rule6.window).map(|j| values[j]),
                r.rule6.threshold,
            );
            if i + 1 >= r.rule6.window && sixth.iter().any(|count| *count >= r.rule6.count) {
                return true;
            }
        }
        within_run = if v.abs() < r.rule7.threshold {
            within_run + 1
        } else {
            0
        };
        outside_run = if v.abs() > r.rule8.threshold {
            outside_run + 1
        } else {
            0
        };
        if r.rule7.enabled && within_run >= r.rule7.window {
            return true;
        }
        if r.rule8.enabled && outside_run >= r.rule8.window {
            return true;
        }
    }
    false
}

fn analytic(mean: f64, ratio: f64, settings: &MsaEmpShiftSettings) -> MsaEmpShiftEstimate {
    let r = &settings.rules.rule1;
    let p = if !r.enabled {
        0.0
    } else if ratio == 0.0 {
        if mean.abs() > r.threshold {
            1.0
        } else {
            0.0
        }
    } else {
        let sf = |z: f64| 0.5 * erfc(z / std::f64::consts::SQRT_2);
        (sf((r.threshold - mean) / ratio) + sf((r.threshold + mean) / ratio)).clamp(0.0, 1.0)
    };
    MsaEmpShiftEstimate {
        probability: -(settings.subgroup_count as f64 * (-p).ln_1p()).exp_m1(),
        standard_error: 0.0,
    }
}

fn response(
    request: &MsaEmpShiftRequest,
    mut points: Vec<MsaEmpShiftPoint>,
    false_alarm: MsaEmpShiftEstimate,
    sampled: bool,
) -> MsaEmpShiftResponse {
    let current = points.remove(0);
    MsaEmpShiftResponse {
        identity: request.identity.clone(),
        settings: request.settings.clone(),
        detection: current.detection,
        false_alarm,
        chart_sigma: current.chart_sigma,
        method: if sampled { "quasiRandom" } else { "analytic" }.into(),
        paths: if sampled { CALIBRATION_SAMPLES } else { 0 },
        batches: if sampled { 8 } else { 0 },
        work: if sampled {
            (points.len() + 2) * CALIBRATION_SAMPLES * request.settings.subgroup_count
        } else {
            0
        },
        fresh_history: true,
        curve: points,
    }
}

pub(super) fn compute(
    request: &MsaEmpShiftRequest,
    cancel: &AtomicBool,
) -> Result<MsaEmpShiftResponse, AppError> {
    check_cancel(cancel)?;
    validate(&request.settings)?;
    if sequence(&request.settings.rules) {
        return simulate(request, cancel);
    }
    let false_alarm = analytic(0.0, 1.0, &request.settings);
    let points = inputs(&request.settings)
        .iter()
        .map(|(input, s)| {
            let (mean, ratio, chart_sigma) = scales(s)?;
            Ok(MsaEmpShiftPoint {
                input: *input,
                detection: analytic(mean, ratio, s),
                false_alarm: false_alarm.clone(),
                chart_sigma,
            })
        })
        .collect::<Result<Vec<_>, AppError>>()?;
    Ok(response(request, points, false_alarm, false))
}

fn simulate(
    request: &MsaEmpShiftRequest,
    cancel: &AtomicBool,
) -> Result<MsaEmpShiftResponse, AppError> {
    check_cancel(cancel)?;
    validate(&request.settings)?;
    let k = request.settings.subgroup_count;
    let points = inputs(&request.settings);
    if (points.len() + 1) * CALIBRATION_SAMPLES * k > WORK_LIMIT {
        return Err(invalid("simulation work limit exceeded"));
    }
    let prepared = points
        .iter()
        .map(|(_, s)| scales(s))
        .collect::<Result<Vec<_>, _>>()?;
    let primes = primes(k);
    let normal = Normal::new(0.0, 1.0).map_err(|e| AppError::Stats(e.to_string()))?;
    let mut counts = vec![[0_usize; 8]; points.len() + 1];
    let mut draws = [0.0; 256];
    let mut shifted = [0.0; 256];
    for path in 0..CALIBRATION_SAMPLES {
        if path % 64 == 0 {
            check_cancel(cancel)?;
        }
        let batch = path / (CALIBRATION_SAMPLES / 8);
        for (i, draw) in draws[..k].iter_mut().enumerate() {
            *draw = normal.inverse_cdf(uniform(path, i, &primes));
        }
        counts[0][batch] += usize::from(signals(&draws[..k], &request.settings.rules));
        for (point, &(mean, ratio, _)) in prepared.iter().enumerate() {
            for i in 0..k {
                shifted[i] = mean + ratio * draws[i];
            }
            counts[point + 1][batch] +=
                usize::from(signals(&shifted[..k], &request.settings.rules));
        }
    }
    check_cancel(cancel)?;
    let estimate = |counts: &[usize; 8]| {
        let probability = counts.iter().sum::<usize>() as f64 / CALIBRATION_SAMPLES as f64;
        let variance = counts
            .iter()
            .map(|count| (*count as f64 / (CALIBRATION_SAMPLES / 8) as f64 - probability).powi(2))
            .sum::<f64>()
            / 56.0;
        MsaEmpShiftEstimate {
            probability,
            standard_error: variance.sqrt(),
        }
    };
    let false_alarm = estimate(&counts[0]);
    let output = points
        .iter()
        .enumerate()
        .map(|(i, (input, _))| MsaEmpShiftPoint {
            input: *input,
            detection: estimate(&counts[i + 1]),
            false_alarm: false_alarm.clone(),
            chart_sigma: prepared[i].2,
        })
        .collect();
    Ok(response(request, output, false_alarm, true))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> MsaEmpShiftSettings {
        MsaEmpShiftSettings::from_components(1.0, 0.0, 0.0)
    }

    fn only(rule: usize) -> MsaEmpShiftRules {
        let mut r = settings().rules;
        r.rule1.enabled = rule == 1;
        r.rule2.enabled = rule == 2;
        r.rule3.enabled = rule == 3;
        r.rule4.enabled = rule == 4;
        r.rule5.enabled = rule == 5;
        r.rule6.enabled = rule == 6;
        r.rule7.enabled = rule == 7;
        r.rule8.enabled = rule == 8;
        r
    }

    fn request(settings: MsaEmpShiftSettings) -> MsaEmpShiftRequest {
        MsaEmpShiftRequest {
            identity: MsaEmpShiftIdentity {
                analysis_kind: "msa".into(),
                analysis_id: "a".into(),
                dataset_id: "d".into(),
                generation: 1,
                config_revision: 2,
                request_fingerprint: "fit".into(),
                basis_token: "server".into(),
                profile_request_id: "request".into(),
            },
            settings,
        }
    }

    macro_rules! rule_case {
        ($name:ident,$rule:expr,$yes:expr,$no:expr) => {
            #[test]
            fn $name() {
                let rules = only($rule);
                assert!(signals(&$yes, &rules), "must detect the full rule window");
                assert!(
                    !signals(&$no, &rules),
                    "strict boundaries or incomplete history must not signal"
                );
            }
        };
    }

    rule_case!(msa_emp_shift_rule1, 1, [0.0, 3.01], [0.0, -3.0, 3.0]);
    rule_case!(
        msa_emp_shift_rule2,
        2,
        [0.2; 9],
        [0.2, 0.2, 0.2, 0.2, 0.0, 0.2, 0.2, 0.2, 0.2]
    );
    rule_case!(
        msa_emp_shift_rule3,
        3,
        [-1.0, -0.5, 0.0, 0.2, 0.3, 0.4],
        [-1.0, -0.5, 0.0, 0.0, 0.3, 0.4]
    );
    rule_case!(
        msa_emp_shift_rule4,
        4,
        [0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0],
        [0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0]
    );
    rule_case!(msa_emp_shift_rule5, 5, [2.1, 0.0, 2.2], [-2.1, 0.0, 2.2]);
    rule_case!(
        msa_emp_shift_rule6,
        6,
        [1.1, 1.2, 0.0, 1.4, 1.5],
        [1.1, -1.2, 0.0, 1.4, -1.5]
    );
    rule_case!(msa_emp_shift_rule7, 7, [0.5; 15], [1.0; 15]);
    rule_case!(
        msa_emp_shift_rule8,
        8,
        [-1.1, 1.1, -1.1, 1.1, -1.1, 1.1, -1.1, 1.1],
        [1.1; 7]
    );

    #[test]
    fn msa_emp_shift_overlap_and_fresh_history() {
        let mut r = only(2);
        r.rule6.enabled = true;
        assert!(signals(&[1.2; 9], &r));
        assert!(!signals(&[0.2; 8], &r));
        assert!(
            !signals(&[0.2], &r),
            "a new path cannot inherit the last path's run"
        );
        assert!(signals(&[-1.2, -1.2, -1.2, -1.2, 0.0], &only(6)));
        assert!(
            !signals(&[2.2, 2.2], &only(5)),
            "count rules require the complete window"
        );
    }

    #[test]
    fn msa_emp_shift_analytic_false_alarm_and_subgroup_bias() {
        let mut input = settings();
        let baseline = compute(&request(input.clone()), &AtomicBool::new(false)).unwrap();
        assert!((baseline.detection.probability - 0.026672310491361827).abs() < 2e-10);
        assert_eq!(
            baseline.detection.probability,
            baseline.false_alarm.probability
        );
        assert_eq!(baseline.method, "analytic");
        assert_eq!(baseline.paths, 0);
        input.mean_shift = 1.0;
        let shifted = compute(&request(input.clone()), &AtomicBool::new(false)).unwrap();
        assert!((shifted.detection.probability - 0.20582638579274345).abs() < 2e-10);
        assert_eq!(
            shifted.false_alarm.probability,
            baseline.false_alarm.probability
        );
        input.in_control_part_sd = 5.0;
        input.shifted_part_sd = 3.0;
        input.bias_sd = 2.0;
        input.repeatability_sd = 1.0;
        input.subgroup_size = 4;
        let grouped = compute(&request(input), &AtomicBool::new(false)).unwrap();
        assert!(
            (grouped.chart_sigma - 10.5_f64.sqrt()).abs() < 1e-14,
            "bias variance is not divided by subgroup size"
        );
    }

    #[test]
    fn msa_emp_shift_sequence_matches_analytic_and_is_reproducible() {
        let mut input = settings();
        input.mean_shift = 1.0;
        let req = request(input);
        let exact = compute(&req, &AtomicBool::new(false)).unwrap();
        let sampled = simulate(&req, &AtomicBool::new(false)).unwrap();
        assert!((sampled.detection.probability - exact.detection.probability).abs() <= 0.003);
        assert!((sampled.false_alarm.probability - exact.false_alarm.probability).abs() <= 0.003);
        assert_eq!(sampled.paths, 65536);
        assert_eq!(sampled.batches, 8);
        let again = simulate(&req, &AtomicBool::new(false)).unwrap();
        assert_eq!(
            serde_json::to_value(sampled).unwrap(),
            serde_json::to_value(again).unwrap()
        );
    }

    #[test]
    fn msa_emp_shift_validation_work_curves_and_cancellation() {
        let mut input = settings();
        assert!(validate(&input).is_ok());
        input.subgroup_size = 0;
        assert!(validate(&input).is_err());
        input.subgroup_size = 1;
        input.rules.rule5.count = 4;
        assert!(validate(&input).is_err());
        input.rules.rule5.count = 2;
        input.rules.rule2.enabled = true;
        input.subgroup_count = 256;
        assert!(
            compute(&request(input.clone()), &AtomicBool::new(false)).is_err(),
            "reject excess work"
        );
        input.subgroup_count = 10;
        input.curve = Some(MsaEmpShiftCurve {
            input: MsaEmpShiftAxis::MeanShift,
            lower: -1.0,
            upper: 1.0,
            points: 3,
        });
        let output = compute(&request(input.clone()), &AtomicBool::new(false)).unwrap();
        assert_eq!(output.curve.len(), 3);
        assert_eq!(output.curve[0].input, -1.0);
        assert_eq!(output.curve[2].input, 1.0);
        assert_eq!(output.work, 5 * 65536 * 10);
        assert!(compute(&request(input.clone()), &AtomicBool::new(true)).is_err());
        input.curve.as_mut().unwrap().input = MsaEmpShiftAxis::BiasSd;
        assert!(
            validate(&input).is_err(),
            "negative SD curve points must be rejected"
        );
    }

    #[test]
    fn msa_emp_shift_degenerate_alternative_and_disabled_rules() {
        let mut input = settings();
        input.shifted_part_sd = 0.0;
        input.mean_shift = 3.0;
        let output = compute(&request(input.clone()), &AtomicBool::new(false)).unwrap();
        assert_eq!(
            output.detection.probability, 0.0,
            "strict 3 sigma threshold"
        );
        input.mean_shift = 4.0;
        let output = compute(&request(input.clone()), &AtomicBool::new(false)).unwrap();
        assert_eq!(output.detection.probability, 1.0);
        input.rules = only(0);
        let output = compute(&request(input.clone()), &AtomicBool::new(false)).unwrap();
        assert_eq!(output.detection.probability, 0.0);
        assert_eq!(output.false_alarm.probability, 0.0);
        input.in_control_part_sd = 0.0;
        assert!(
            validate(&input).is_err(),
            "zero chart sigma cannot standardize rules"
        );
    }

    #[test]
    fn msa_emp_shift_persisted_settings_reject_invalid() {
        let mut settings: crate::models::msa::MsaSettings = serde_json::from_value(serde_json::json!({
            "model":"crossed","estimator":"auto","method":"emp","calculationMode":"jmpMethodV1",
            "confidenceLevel":0.95,"sigmaMultiplier":6.0,"tolerance":null,"referenceValue":null,
            "tolerancePortion":0.2,"historicalSigma":null,"maxIterations":200,"convergenceLimit":1e-8,
            "missingPolicy":"exclude"
        })).unwrap();
        let mut options = crate::models::msa_emp::MsaEmpReportSettings::default();
        options.shift_profile = Some(self::settings());
        settings.emp_reports = Some(options);
        assert!(super::super::emp_reports::validate_settings(&settings).is_ok());
        settings
            .emp_reports
            .as_mut()
            .unwrap()
            .shift_profile
            .as_mut()
            .unwrap()
            .subgroup_size = 0;
        assert!(
            super::super::emp_reports::validate_settings(&settings).is_err(),
            "saved-project and core-run validation must not ignore persisted profiler inputs"
        );
    }

    #[test]
    fn msa_emp_shift_independent_million_path_reference_grid() {
        // Independent iid-normal/window detector, N=1,048,576, worst SE .000489.
        let cases = [
            (1, 20, 0.0, 1.0, 0.0526618958, 0.0526618958),
            (2, 20, 0.0, 1.0, 0.0254783630, 0.0254783630),
            (4, 20, 0.0, 1.0, 0.0356588364, 0.0356588364),
            (8, 20, 0.0, 1.0, 0.0146179199, 0.0146179199),
            (16, 20, 0.0, 1.0, 0.0358171463, 0.0358171463),
            (32, 20, 0.0, 1.0, 0.0565547943, 0.0565547943),
            (64, 20, 0.0, 1.0, 0.0083684921, 0.0083684921),
            (128, 20, 0.0, 1.0, 0.0009450912, 0.0009450912),
            (2, 20, 0.75, 1.5, 0.1586341858, 0.0252943039),
            (16, 20, 0.75, 1.5, 0.6871891022, 0.0355939865),
            (32, 20, 0.75, 1.5, 0.5966844559, 0.0561246872),
            (64, 20, 0.75, 1.5, 0.0000162125, 0.0085372925),
            (128, 20, 0.75, 1.5, 0.0573339462, 0.0009679794),
            (255, 10, 0.0, 1.0, 0.0774574280, 0.0774574280),
            (255, 20, 0.5, 1.0, 0.4918069839, 0.1999082565),
            (255, 20, 1.0, 0.5, 0.9948444366, 0.1995887756),
            (255, 20, 0.0, 1.5, 0.7844972610, 0.1990833282),
            (255, 64, 0.0, 1.0, 0.5796146393, 0.5796146393),
            (255, 64, 0.5, 1.0, 0.9168586731, 0.5803184509),
            (51, 10, 0.5, 1.0, 0.2277202606, 0.0659990311),
            (255, 20, 0.5, 0.0, 1.0, 0.1995744705),
        ];
        let mut errors = Vec::new();
        for (mask, k, mean, ratio, expected, false_alarm) in cases {
            let mut input = settings();
            input.mean_shift = mean;
            input.shifted_part_sd = ratio;
            input.subgroup_count = k;
            let r = &mut input.rules;
            r.rule1.enabled = mask & 1 != 0;
            r.rule2.enabled = mask & 2 != 0;
            r.rule3.enabled = mask & 4 != 0;
            r.rule4.enabled = mask & 8 != 0;
            r.rule5.enabled = mask & 16 != 0;
            r.rule6.enabled = mask & 32 != 0;
            r.rule7.enabled = mask & 64 != 0;
            r.rule8.enabled = mask & 128 != 0;
            let output = simulate(&request(input), &AtomicBool::new(false)).unwrap();
            let detection_error = (output.detection.probability - expected).abs();
            let false_alarm_error = (output.false_alarm.probability - false_alarm).abs();
            println!("shift grid mask={mask} k={k} mean={mean} ratio={ratio}: p={:.9} false={:.9} errors={detection_error:.6}/{false_alarm_error:.6} SE={:.6}",
                output.detection.probability,output.false_alarm.probability,output.detection.standard_error);
            if detection_error > 0.003 || false_alarm_error > 0.003 {
                errors.push((mask, k, mean, ratio, detection_error, false_alarm_error));
            }
        }
        assert!(
            errors.is_empty(),
            "Independent reference-grid errors exceed .003: {errors:?}"
        );
    }
}
