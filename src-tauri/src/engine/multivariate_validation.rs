use crate::error::AppError;
use rand::{rngs::StdRng, seq::SliceRandom, SeedableRng};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum ValidationDefinition {
    None,
    KFold { folds: usize, seed: u32 },
    LeaveOneOut,
}

pub struct ValidationFold {
    pub train: Vec<usize>,
    pub test: Vec<usize>,
}

pub fn make_validation_folds(
    row_ids: &[String],
    definition: &ValidationDefinition,
    strata: Option<&[String]>,
) -> Result<Vec<ValidationFold>, AppError> {
    let n = row_ids.len();
    let (count, seed) = match *definition {
        ValidationDefinition::None => return Ok(Vec::new()),
        ValidationDefinition::KFold { folds, seed } => (folds, seed),
        ValidationDefinition::LeaveOneOut => (n, 0),
    };
    if !(2..=n).contains(&count)
        || count.saturating_mul(n) > 4_000_000
        || strata.is_some_and(|s| s.len() != n)
        || row_ids.iter().collect::<BTreeSet<_>>().len() != n
    {
        return Err(AppError::InvalidParam(
            "Validation requires distinct rows, 2 to N folds and at most 4000000 row-fold entries"
                .into(),
        ));
    }
    let mut groups = BTreeMap::new();
    for i in 0..n {
        groups
            .entry(strata.map(|s| &s[i]))
            .or_insert_with(Vec::new)
            .push(i);
    }
    let mut rng = StdRng::seed_from_u64(seed.into());
    let mut assignment = vec![0; n];
    let mut next = 0;
    for group in groups.values_mut() {
        if strata.is_some()
            && matches!(definition, ValidationDefinition::KFold { .. })
            && group.len() < count
        {
            return Err(AppError::InvalidParam(
                "Stratified validation needs at least one row per class in every fold".into(),
            ));
        }
        group.sort_by_key(|&i| &row_ids[i]);
        group.shuffle(&mut rng);
        for &i in group.iter() {
            assignment[i] = next % count;
            next += 1;
        }
    }
    Ok((0..count)
        .map(|k| {
            let (test, train) = (0..n).partition(|&i| assignment[i] == k);
            ValidationFold { train, test }
        })
        .collect())
}
