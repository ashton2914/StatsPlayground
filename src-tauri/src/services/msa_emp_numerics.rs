use std::sync::{Mutex, OnceLock};

use statrs::distribution::{Beta, ChiSquared, ContinuousCDF, FisherSnedecor, Normal, StudentsT};

use crate::error::AppError;

pub(super) const CALIBRATION_SAMPLES: usize = 65_536;
type Key = (u8, usize, usize, u64, u64);
type CriticalCache = Mutex<Vec<(Key, (f64, f64))>>;
static CRITICAL_CACHE: OnceLock<CriticalCache> = OnceLock::new();

fn numerical(message: impl Into<String>) -> AppError {
    AppError::Stats(format!("EMP ANOM: {}", message.into()))
}

fn quantile(sorted: &[f64], probability: f64) -> f64 {
    let position = probability * (sorted.len() - 1) as f64;
    let lower = position.floor() as usize;
    let upper = position.ceil() as usize;
    sorted[lower] + (sorted[upper] - sorted[lower]) * position.fract()
}

fn cached(
    key: Key,
    compute: impl FnOnce() -> Result<(f64, f64), AppError>,
) -> Result<(f64, f64), AppError> {
    let cache = CRITICAL_CACHE.get_or_init(|| Mutex::new(Vec::new()));
    if let Some((_, value)) = cache
        .lock()
        .map_err(|_| numerical("critical-value cache poisoned"))?
        .iter()
        .find(|(candidate, _)| *candidate == key)
    {
        return Ok(*value);
    }
    let result = compute()?;
    if !result.0.is_finite() || !result.1.is_finite() || result.0 > result.1 {
        return Err(numerical("nonfinite or unordered critical values"));
    }
    let mut entries = cache
        .lock()
        .map_err(|_| numerical("critical-value cache poisoned"))?;
    if entries.len() == 32 {
        entries.remove(0);
    }
    entries.push((key, result));
    Ok(result)
}

pub(super) fn primes(count: usize) -> Vec<u32> {
    let mut result = vec![];
    let mut candidate = 2;
    while result.len() < count {
        if result.iter().all(|prime| candidate % prime != 0) {
            result.push(candidate);
        }
        candidate += 1;
    }
    result
}

pub(super) fn scramble_word(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^= z >> 31;
    z
}

fn shift(dimension: usize, scramble: usize) -> f64 {
    let z = ((dimension + 1) as u64)
        .wrapping_add(((scramble + 1) as u64).wrapping_mul(0x9e3779b97f4a7c15));
    (scramble_word(z) >> 11) as f64 / (1_u64 << 53) as f64
}

pub(super) fn uniform(sample: usize, dimension: usize, primes: &[u32]) -> f64 {
    let mut index = sample % (CALIBRATION_SAMPLES / 8) + 1;
    let base = primes[dimension] as usize;
    let mut weight = 1.0 / base as f64;
    let mut value = 0.0;
    while index > 0 {
        value += (index % base) as f64 * weight;
        weight /= base as f64;
        index /= base;
    }
    (value + shift(dimension, sample / (CALIBRATION_SAMPLES / 8)))
        .fract()
        .clamp(f64::EPSILON, 1.0 - f64::EPSILON)
}

pub(super) fn calibration_supported(groups: usize, alpha: f64) -> bool {
    (2..=12).contains(&groups) && alpha.is_finite() && (0.001..=0.2).contains(&alpha)
}

pub(super) fn mean_critical(groups: usize, df: f64, alpha: f64) -> Result<f64, AppError> {
    if groups < 2
        || !df.is_finite()
        || df <= 0.0
        || !alpha.is_finite()
        || !(0.0..1.0).contains(&alpha)
        || alpha == 0.0
    {
        return Err(numerical("invalid mean critical-value parameters"));
    }
    if groups == 2 {
        let value = StudentsT::new(0.0, 1.0, df)
            .map_err(|e| numerical(e.to_string()))?
            .inverse_cdf(1.0 - alpha / 2.0);
        return if value.is_finite() {
            Ok(value)
        } else {
            Err(numerical("mean critical value overflow"))
        };
    }
    if !calibration_supported(groups, alpha) {
        return Err(numerical(
            "unsupported simultaneous calibration dimensions or alpha",
        ));
    }
    cached((0, groups, 0, df.to_bits(), alpha.to_bits()), || {
        let normal = Normal::new(0.0, 1.0).map_err(|e| numerical(e.to_string()))?;
        let chi = ChiSquared::new(df).map_err(|e| numerical(e.to_string()))?;
        let primes = primes(groups + 1);
        let mut scores = Vec::with_capacity(CALIBRATION_SAMPLES);
        let mut values = vec![0.0; groups];
        for sample in 0..CALIBRATION_SAMPLES {
            for (dimension, value) in values.iter_mut().enumerate() {
                *value = normal.inverse_cdf(uniform(sample, dimension, &primes));
            }
            let mean = values.iter().sum::<f64>() / groups as f64;
            let largest = values
                .iter()
                .map(|value| (value - mean).abs())
                .fold(0.0, f64::max);
            let denominator = ((1.0 - 1.0 / groups as f64)
                * chi.inverse_cdf(uniform(sample, groups, &primes))
                / df)
                .sqrt();
            let score = largest / denominator;
            if !score.is_finite() {
                return Err(numerical("mean calibration overflow"));
            }
            scores.push(score);
        }
        scores.sort_by(f64::total_cmp);
        let critical = quantile(&scores, 1.0 - alpha);
        Ok((critical, critical))
    })
    .map(|result| result.0)
}

pub(super) fn dispersion_critical(
    groups: usize,
    ranges_per_group: usize,
    n: usize,
    alpha: f64,
    ranges: bool,
) -> Result<(f64, f64), AppError> {
    if groups < 2
        || ranges_per_group == 0
        || n < 2
        || !alpha.is_finite()
        || alpha <= 0.0
        || alpha >= 1.0
    {
        return Err(numerical("invalid dispersion critical-value parameters"));
    }
    let df = (ranges_per_group * (n - 1)) as f64;
    if !ranges && groups == 2 {
        let f = FisherSnedecor::new(df, df)
            .map_err(|e| numerical(e.to_string()))?
            .inverse_cdf(alpha / 2.0);
        let lower = 2.0 * f / (1.0 + f);
        if !lower.is_finite() || lower <= 0.0 {
            return Err(numerical("variance critical value underflow"));
        }
        return Ok((lower, 2.0 - lower));
    }
    if !calibration_supported(groups, alpha) || ranges && (groups * ranges_per_group > 32 || n > 50)
    {
        return Err(numerical(
            "unsupported simultaneous calibration dimensions or alpha",
        ));
    }
    cached(
        (
            if ranges { 1 } else { 2 },
            groups,
            ranges_per_group,
            n as u64,
            alpha.to_bits(),
        ),
        || {
            let normal = Normal::new(0.0, 1.0).map_err(|e| numerical(e.to_string()))?;
            let chi = ChiSquared::new(df).map_err(|e| numerical(e.to_string()))?;
            let beta = Beta::new(df / 2.0, (groups - 1) as f64 * df / 2.0)
                .map_err(|e| numerical(e.to_string()))?;
            let primes = primes(if ranges {
                2 * groups * ranges_per_group
            } else {
                groups
            });
            let mut extremes = Vec::with_capacity(CALIBRATION_SAMPLES);
            let mut marginal = Vec::with_capacity(if ranges {
                CALIBRATION_SAMPLES * groups
            } else {
                0
            });
            let mut values = vec![0.0; groups];
            for sample in 0..CALIBRATION_SAMPLES {
                for (group, value) in values.iter_mut().enumerate() {
                    *value = if ranges {
                        let mut sum = 0.0;
                        for replicate in 0..ranges_per_group {
                            let dimension = 2 * (group * ranges_per_group + replicate);
                            let u = uniform(sample, dimension, &primes);
                            let v = uniform(sample, dimension + 1, &primes);
                            // Conditional uniform order statistics give an exact normal range draw.
                            let min_cdf = -((-u).ln_1p() / n as f64).exp_m1();
                            let max_cdf =
                                min_cdf + (1.0 - min_cdf) * (v.ln() / (n - 1) as f64).exp();
                            sum += normal
                                .inverse_cdf(max_cdf.clamp(f64::EPSILON, 1.0 - f64::EPSILON))
                                - normal
                                    .inverse_cdf(min_cdf.clamp(f64::EPSILON, 1.0 - f64::EPSILON));
                        }
                        sum / ranges_per_group as f64
                    } else {
                        chi.inverse_cdf(uniform(sample, group, &primes))
                    };
                }
                let mean = values.iter().sum::<f64>() / groups as f64;
                if !mean.is_finite() || mean <= 0.0 {
                    return Err(numerical("invalid dispersion calibration"));
                }
                let mut lower = f64::INFINITY;
                let mut upper: f64 = 0.0;
                for value in &values {
                    let ratio = value / mean;
                    lower = lower.min(ratio);
                    upper = upper.max(ratio);
                    if ranges {
                        marginal.push(ratio);
                    }
                }
                extremes.push((lower, upper));
            }
            marginal.sort_by(f64::total_cmp);
            let bounds = |tail: f64| {
                if ranges {
                    (quantile(&marginal, tail), quantile(&marginal, 1.0 - tail))
                } else {
                    (
                        groups as f64 * beta.inverse_cdf(tail),
                        groups as f64 * beta.inverse_cdf(1.0 - tail),
                    )
                }
            };
            let (mut low, mut high) = (0.0, alpha / 2.0);
            for _ in 0..28 {
                let tail = (low + high) / 2.0;
                let (lower, upper) = bounds(tail);
                let rejected = extremes
                    .iter()
                    .filter(|(min, max)| *min < lower || *max > upper)
                    .count();
                if rejected as f64 / CALIBRATION_SAMPLES as f64 > alpha {
                    high = tail;
                } else {
                    low = tail;
                }
            }
            Ok(bounds((low + high) / 2.0))
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn msa_emp_anom_joint_critical_values_match_independent_references() {
        // Independent NumPy normal/chi-square draws, seed 945321, 1,048,576 paths.
        let critical = mean_critical(3, 12.0, 0.05).unwrap();
        println!("ANOM mean k3 df12 critical: {critical:.9}");
        assert!((critical - 2.665118).abs() < 0.025);
        let (lower, upper) = dispersion_critical(5, 2, 5, 0.05, false).unwrap();
        println!("ANOMV k5 df8 limits: {lower:.9} {upper:.9}");
        assert!((lower / 5.0 - 0.038445).abs() < 0.0015);
        assert!((upper / 5.0 - 0.466119).abs() < 0.003);
        let (lower, upper) = dispersion_critical(4, 2, 4, 0.05, true).unwrap();
        println!("ANOMR k4 b2 n4 limits: {lower:.9} {upper:.9}");
        assert!((lower - 0.41165).abs() < 0.015);
        assert!((upper - 1.69442).abs() < 0.015);
        assert!(mean_critical(3, 0.0, 0.05).is_err());
        assert!(mean_critical(3, 12.0, f64::NAN).is_err());
        assert!(dispersion_critical(12, 4, 4, 0.05, true).is_err());
    }
}
