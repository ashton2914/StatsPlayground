use crate::error::AppError;
use crate::models::msa::MsaMetric;
use crate::models::msa_emp::MsaEmpMisclassificationReport;
use statrs::function::erf::erfc;

fn pdf(z: f64) -> f64 {
    (-0.5 * z * z).exp() / (2.0 * std::f64::consts::PI).sqrt()
}

fn sf(z: f64) -> f64 {
    0.5 * erfc(z / std::f64::consts::SQRT_2)
}

fn interval(a: f64, b: f64, width: f64) -> f64 {
    // Keep an independently computed width: distant-mean subtraction can make a == b.
    if width.is_finite() && width < 0.001 / (1.0 + a.abs()) {
        let half = width / 2.0;
        let mid = a + half;
        return half
            * [
                (0.3399810435848563, 0.6521451548625461),
                (0.8611363115940526, 0.3478548451374538),
            ]
            .iter()
            .map(|(x, w)| w * (pdf(mid - half * x) + pdf(mid + half * x)))
            .sum::<f64>();
    }
    if a >= 0.0 {
        sf(a) - sf(b)
    } else {
        sf(-b) - sf(-a)
    }
}

fn integrate(
    f: &impl Fn(f64) -> f64,
    lower: f64,
    upper: f64,
    budget: &mut usize,
    depth: usize,
) -> Result<f64, AppError> {
    if lower >= upper {
        return Ok(0.0);
    }
    if *budget < 15 {
        return Err(AppError::Stats(
            "EMP normal integration work limit exceeded".into(),
        ));
    }
    *budget -= 15;
    let mid = lower + (upper - lower) / 2.0;
    let half = (upper - lower) / 2.0;
    let center = f(mid);
    let mut kronrod = 0.2094821410847278 * center;
    let mut gauss = 0.4179591836734694 * center;
    for (i, (x, w)) in [
        (0.9914553711208126, 0.02293532201052922),
        (0.9491079123427585, 0.06309209262997855),
        (0.8648644233597691, 0.1047900103222502),
        (0.7415311855993944, 0.1406532597155259),
        (0.5860872354676911, 0.1690047266392679),
        (0.4058451513773972, 0.1903505780647854),
        (0.2077849550078985, 0.2044329400752989),
    ]
    .iter()
    .enumerate()
    {
        let pair = f(mid - half * x) + f(mid + half * x);
        kronrod += w * pair;
        if i % 2 == 1 {
            gauss += [0.1294849661688697, 0.2797053914892766, 0.3818300505051189][i / 2] * pair;
        }
    }
    let value = half * kronrod;
    let error = (half * (kronrod - gauss)).abs();
    if !value.is_finite() || value < 0.0 {
        return Err(AppError::Stats(
            "EMP normal integration produced an invalid probability".into(),
        ));
    }
    if error <= 2e-10 * value + 1e-320 {
        return Ok(value);
    }
    if depth == 0 || mid == lower || mid == upper {
        return Err(AppError::Stats(
            "EMP normal integration did not converge".into(),
        ));
    }
    Ok(integrate(f, lower, mid, budget, depth - 1)? + integrate(f, mid, upper, budget, depth - 1)?)
}

fn normal_integral(
    f: &impl Fn(f64) -> f64,
    lower: f64,
    upper: f64,
    budget: &mut usize,
) -> Result<f64, AppError> {
    let mut total = 0.0;
    for pair in [-40.0_f64, -16.0, -8.0, -4.0, 0.0, 4.0, 8.0, 16.0, 40.0].windows(2) {
        total += integrate(f, lower.max(pair[0]), upper.min(pair[1]), budget, 20)?;
    }
    Ok(total)
}

fn probability(value: f64) -> Result<f64, AppError> {
    if !value.is_finite() || !(-1e-9..=1.0 + 1e-9).contains(&value) {
        return Err(AppError::Stats(
            "EMP misclassification probability outside numerical bounds".into(),
        ));
    }
    Ok(value.clamp(0.0, 1.0))
}

fn metric(code: &str, value: f64) -> Result<MsaMetric, AppError> {
    Ok(MsaMetric {
        code: code.into(),
        value: Some(probability(value)?),
        unavailable_reason: None,
    })
}

fn conditional(
    code: &str,
    joint: f64,
    mass: f64,
    zero_reason: &str,
) -> Result<MsaMetric, AppError> {
    if mass < f64::MIN_POSITIVE {
        return Ok(MsaMetric {
            code: code.into(),
            value: None,
            unavailable_reason: Some(zero_reason.into()),
        });
    }
    metric(code, joint / mass)
}

pub(super) fn compute(
    mean: f64,
    part_variance: f64,
    measurement_variance: f64,
    lower: f64,
    upper: f64,
) -> Result<MsaEmpMisclassificationReport, AppError> {
    if [
        mean,
        part_variance,
        measurement_variance,
        lower,
        upper,
        upper - lower,
    ]
    .iter()
    .any(|v| !v.is_finite())
        || part_variance < 0.0
        || measurement_variance < 0.0
        || lower >= upper
    {
        return Err(AppError::InvalidParam(
            "Invalid EMP misclassification model or absolute limits".into(),
        ));
    }
    let part_sd = part_variance.sqrt();
    let error_sd = measurement_variance.sqrt();
    let width = upper - lower;
    let (good, bad, rejected_good, accepted_bad) = if part_sd == 0.0 {
        let good = if lower <= mean && mean <= upper {
            1.0
        } else {
            0.0
        };
        let (measured_good, measured_bad) = if error_sd == 0.0 {
            (good, 1.0 - good)
        } else {
            let a = (lower - mean) / error_sd;
            let b = (upper - mean) / error_sd;
            (interval(a, b, width / error_sd), sf(-a) + sf(b))
        };
        (
            good,
            1.0 - good,
            good * measured_bad,
            (1.0 - good) * measured_good,
        )
    } else {
        let a = (lower - mean) / part_sd;
        let b = (upper - mean) / part_sd;
        let good = interval(a, b, width / part_sd);
        let bad = sf(-a) + sf(b);
        if error_sd == 0.0 {
            (good, bad, 0.0, 0.0)
        } else {
            let mut budget = 262144;
            let (rejected, accepted) = if error_sd <= part_sd {
                // Boundary-distance coordinates retain the thin error layer as correlation tends to one.
                let r = error_sd / part_sd;
                let w = width / error_sd;
                let rejected = r
                    * (integrate(
                        &|t| pdf(a + r * t) * sf(t),
                        0.0,
                        w.min(40.0),
                        &mut budget,
                        20,
                    )? + integrate(
                        &|t| pdf(b - r * t) * sf(t),
                        0.0,
                        w.min(40.0),
                        &mut budget,
                        20,
                    )?);
                let accepted = r
                    * (integrate(
                        &|t| pdf(a - r * t) * interval(t, t + w, w),
                        0.0,
                        40.0,
                        &mut budget,
                        20,
                    )? + integrate(
                        &|t| pdf(b + r * t) * interval(t, t + w, w),
                        0.0,
                        40.0,
                        &mut budget,
                        20,
                    )?);
                (rejected, accepted)
            } else {
                let inverse_r = part_sd / error_sd;
                let noise_lower = (lower - mean) / error_sd;
                let noise_upper = (upper - mean) / error_sd;
                let noise_width = width / error_sd;
                let outside =
                    |z: f64| sf(-(noise_lower - inverse_r * z)) + sf(noise_upper - inverse_r * z);
                let rejected = if width / part_sd < 0.001 / (1.0 + a.abs()) {
                    width / part_sd
                        * integrate(
                            &|t| {
                                let z = a + (width / part_sd) * t;
                                pdf(z) * outside(z)
                            },
                            0.0,
                            1.0,
                            &mut budget,
                            20,
                        )?
                } else {
                    normal_integral(&|z| pdf(z) * outside(z), a, b, &mut budget)?
                };
                let accepted_fn = |z| {
                    pdf(z)
                        * interval(
                            noise_lower - inverse_r * z,
                            noise_upper - inverse_r * z,
                            noise_width,
                        )
                };
                let accepted = normal_integral(&accepted_fn, -40.0, a, &mut budget)?
                    + normal_integral(&accepted_fn, b, 40.0, &mut budget)?;
                (rejected, accepted)
            };
            (good, bad, rejected, accepted)
        }
    };
    Ok(MsaEmpMisclassificationReport {
        mean,
        part_variance,
        measurement_variance,
        lower: Some(lower),
        upper: Some(upper),
        tolerance_width: Some(width),
        method: if part_sd == 0.0 || error_sd == 0.0 {
            "normalDegenerate"
        } else {
            "normalAdaptiveQuadrature"
        }
        .into(),
        probabilities: vec![
            metric("trueGood", good)?,
            metric("rejectedGood", rejected_good)?,
            metric("acceptedBad", accepted_bad)?,
            conditional(
                "rejectGivenGood",
                rejected_good,
                good,
                if part_sd == 0.0 {
                    "noTrueGoodParts"
                } else {
                    "conditioningMassBelowNumericRange"
                },
            )?,
            conditional(
                "acceptGivenBad",
                accepted_bad,
                bad,
                if part_sd == 0.0 {
                    "noTrueBadParts"
                } else {
                    "conditioningMassBelowNumericRange"
                },
            )?,
        ],
        unavailable_reason: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(report: &MsaEmpMisclassificationReport) -> Vec<f64> {
        report
            .probabilities
            .iter()
            .map(|p| p.value.expect("Available probability"))
            .collect()
    }

    #[test]
    fn msa_emp_misclassification_reference_probabilities() {
        for (input, expected) in [
            (
                [0.0, 1.0, 1.0, -1.0, 1.0],
                [
                    0.6826894921370859,
                    0.26048563306540073,
                    0.0982960187413614,
                    0.38155799388383516,
                    0.3097786436490394,
                ],
            ),
            (
                [10.0, 9.0, 4.0, 5.0, 14.0],
                [
                    0.8609984280013174,
                    0.11710100652467703,
                    0.03971490259743071,
                    0.13600606309643326,
                    0.2857154924680069,
                ],
            ),
            (
                [0.0, 1.0, 0.25, 0.01, 0.010001],
                [
                    3.9892233179111095e-7,
                    3.9892201349714145e-7,
                    3.568102308015597e-7,
                    0.9999992021154392,
                    3.5681037314118573e-7,
                ],
            ),
            (
                [0.0, 1.0, 0.25, 8.0, 9.0],
                [
                    6.219831985865787e-16,
                    2.8130138375151373e-16,
                    4.1633796484600913e-13,
                    0.45226524509143506,
                    4.163379648460094e-13,
                ],
            ),
            (
                [0.0, 1.0, 25.0, -1.0, 1.0],
                [
                    0.6826894921370859,
                    0.5750882516516878,
                    0.04787949204166188,
                    0.8423862653157821,
                    0.15089160571495155,
                ],
            ),
            (
                [10.0, 9.0, 25.0, 5.0, 14.0],
                [
                    0.8609984280013174,
                    0.355238912693992,
                    0.05229588467406088,
                    0.4125895020721785,
                    0.37622513128525287,
                ],
            ),
        ] {
            let [mean, p, e, l, u] = input;
            let result = values(&compute(mean, p, e, l, u).unwrap());
            for (actual, reference) in result.iter().zip(expected) {
                assert!(
                    (actual - reference).abs() <= 2e-9 * reference,
                    "{input:?}: {actual} versus {reference}"
                );
                assert!((0.0..=1.0).contains(actual));
            }
            assert!((result[1] - result[0] * result[3]).abs() < 1e-14);
        }
        let quadrant = values(&compute(0.0, 1.0, 1.0, 0.0, 12.0).unwrap());
        assert!((quadrant[1] - 0.125).abs() < 2e-10 * 0.125, "{quadrant:?}");
        assert!((quadrant[2] - 0.125).abs() < 2e-10 * 0.125, "{quadrant:?}");
    }

    #[test]
    fn msa_emp_misclassification_degenerate_and_boundary_cases() {
        let no_error = values(&compute(0.0, 1.0, 0.0, -1.0, 1.0).unwrap());
        assert_eq!(&no_error[1..], &[0.0, 0.0, 0.0, 0.0]);
        let boundary = compute(0.0, 0.0, 1.0, 0.0, 1.0).unwrap();
        assert_eq!(boundary.probabilities[0].value, Some(1.0));
        assert!(
            (boundary.probabilities[1].value.unwrap() - 0.6586552539314571).abs()
                < 2e-10 * 0.6586552539314571,
            "{boundary:?}"
        );
        assert_eq!(boundary.probabilities[4].value, None);
        assert_eq!(
            boundary.probabilities[4].unavailable_reason.as_deref(),
            Some("noTrueBadParts")
        );
        let no_variation = compute(0.0, 0.0, 0.0, -1.0, 1.0).unwrap();
        assert_eq!(no_variation.probabilities[1].value, Some(0.0));
        let outside = compute(2.0, 0.0, 0.0, -1.0, 1.0).unwrap();
        assert_eq!(
            outside.probabilities[3].unavailable_reason.as_deref(),
            Some("noTrueGoodParts")
        );
        assert_eq!(outside.probabilities[4].value, Some(0.0));
        let noisy_outside = compute(2.0, 0.0, 1.0, -1.0, 1.0).unwrap();
        assert!(
            (noisy_outside.probabilities[2].value.unwrap() - 0.15730535589982697).abs()
                < 2e-10 * 0.15730535589982697,
            "{noisy_outside:?}"
        );
    }

    #[test]
    fn msa_emp_misclassification_near_perfect_and_numeric_extremes() {
        let near_perfect = compute(0.0, 1.0, 1e-24, -1.0, 1.0).unwrap();
        let limit = (-0.5_f64).exp() / std::f64::consts::PI;
        for i in [1, 2] {
            assert!((near_perfect.probabilities[i].value.unwrap() / 1e-12 - limit).abs() < 1e-10);
        }
        let tail = compute(0.0, 1.0, 0.25, 40.0, 41.0).unwrap();
        assert_eq!(tail.probabilities[3].value, None);
        assert_eq!(
            tail.probabilities[3].unavailable_reason.as_deref(),
            Some("conditioningMassBelowNumericRange")
        );
        // The small interval must not disappear when subtracting its distant mean.
        let narrow = compute(1e100, 1e200, 1e200, 0.0, 1.0).unwrap();
        assert!(narrow.probabilities[0].value.unwrap() > 0.0);
        assert!(narrow.probabilities[2].value.unwrap() > 0.0);
        for input in [
            [0.0, -1.0, 1.0, -1.0, 1.0],
            [0.0, 1.0, f64::INFINITY, -1.0, 1.0],
            [0.0, 1.0, 1.0, 1.0, 1.0],
        ] {
            let [m, p, e, l, u] = input;
            assert!(compute(m, p, e, l, u).is_err());
        }
    }
}
