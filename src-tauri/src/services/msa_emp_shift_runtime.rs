use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use crate::engine::duckdb_engine::DuckDbEngine;
use crate::error::AppError;
use crate::models::msa::{MsaRequest, MsaResponse};
use crate::models::msa_emp_shift::*;
use crate::state::AppState;

use super::{invalid, shift};

const BASIS_LIMIT: usize = 16;
const FIT_LIMIT: usize = 4;
const FIT_BYTES: usize = 16 * 1024 * 1024;
const JOB_LIMIT: usize = 4;
const TOMBSTONE_LIMIT: usize = 32;

#[derive(Clone, PartialEq, Eq)]
pub(super) struct SourceStamp {
    epoch: u64,
    generation: u64,
    created_at: String,
    updated_at: String,
    table_oid: u64,
}

impl SourceStamp {
    pub(super) fn capture(
        state: &AppState,
        db: &DuckDbEngine,
        dataset: &str,
    ) -> Result<Self, AppError> {
        let meta = db.get_dataset_meta(dataset)?;
        let table_oid = db.conn().query_row(
            "SELECT table_oid FROM duckdb_tables() WHERE database_name=current_database() AND schema_name=current_schema() AND table_name=?",
            duckdb::params![DuckDbEngine::internal_table_name(dataset)], |row| row.get::<_, u64>(0),
        ).map_err(|error| AppError::Database(error.to_string()))?;
        Ok(Self {
            epoch: state.graph_new_epoch.load(Ordering::Acquire),
            generation: meta.generation,
            created_at: meta.created_at,
            updated_at: meta.updated_at,
            table_oid,
        })
    }
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct FitKey {
    source: SourceStamp,
    dataset: String,
    definition: String,
}

impl FitKey {
    pub(super) fn new(source: &SourceStamp, request: &MsaRequest) -> Result<Self, AppError> {
        let mut definition = request.definition.clone();
        if let Some(options) = definition.settings.emp_reports.as_mut() {
            options.shift_profile = None;
        }
        Ok(Self {
            source: source.clone(),
            dataset: request.dataset_id.clone(),
            definition: serde_json::to_string(&definition)
                .map_err(|error| AppError::Stats(error.to_string()))?,
        })
    }
}

struct FitEntry {
    key: FitKey,
    result: Arc<MsaResponse>,
    bytes: usize,
}

struct BasisEntry {
    identity: MsaEmpShiftIdentity,
    source: SourceStamp,
    defaults: MsaEmpShiftSettings,
    cached: Option<MsaEmpShiftResponse>,
}

struct Job {
    identity: MsaEmpShiftIdentity,
    cancelled: Arc<AtomicBool>,
}

#[derive(Default)]
struct Runtime {
    fits: VecDeque<FitEntry>,
    bases: VecDeque<BasisEntry>,
    jobs: Vec<Job>,
    cancelled: VecDeque<MsaEmpShiftIdentity>,
}

#[derive(Default)]
pub struct MsaEmpShiftRuntime {
    inner: Mutex<Runtime>,
}

fn same_basis(a: &MsaEmpShiftIdentity, b: &MsaEmpShiftIdentity) -> bool {
    a.analysis_kind == b.analysis_kind
        && a.analysis_id == b.analysis_id
        && a.dataset_id == b.dataset_id
        && a.generation == b.generation
        && a.config_revision == b.config_revision
        && a.request_fingerprint == b.request_fingerprint
        && a.basis_token == b.basis_token
}

fn identity(result: &MsaResponse, token: String) -> MsaEmpShiftIdentity {
    MsaEmpShiftIdentity {
        analysis_kind: result.analysis_kind.clone(),
        analysis_id: result.analysis_id.clone(),
        dataset_id: result.dataset_id.clone(),
        generation: result.generation,
        config_revision: result.config_revision,
        request_fingerprint: result.request_fingerprint.clone(),
        basis_token: token,
        profile_request_id: String::new(),
    }
}

impl MsaEmpShiftRuntime {
    fn lock(&self) -> Result<MutexGuard<'_, Runtime>, AppError> {
        self.inner
            .lock()
            .map_err(|error| AppError::Stats(error.to_string()))
    }

    pub fn invalidate(&self) -> Result<(), AppError> {
        let mut runtime = self.lock()?;
        for job in &runtime.jobs {
            job.cancelled.store(true, Ordering::Release);
        }
        // Running jobs keep their slots until their computation actually exits.
        runtime.bases.clear();
        runtime.fits.clear();
        runtime.cancelled.clear();
        Ok(())
    }

    pub(super) fn reuse(&self, key: &FitKey) -> Result<Option<Arc<MsaResponse>>, AppError> {
        Ok(self
            .lock()?
            .fits
            .iter()
            .find(|entry| &entry.key == key)
            .map(|entry| entry.result.clone()))
    }

    // Called with the DB guard held. No method holding this lock acquires the DB.
    pub(super) fn issue(
        &self,
        state: &AppState,
        source: SourceStamp,
        key: FitKey,
        result: &mut MsaResponse,
        reused: bool,
    ) -> Result<(), AppError> {
        let component = |code: &str| {
            result
                .components
                .iter()
                .find(|c| c.source == code)
                .map(|c| c.variance.sqrt())
                .ok_or_else(|| AppError::Stats(format!("EMP profiler missing {code} basis")))
        };
        let defaults = MsaEmpShiftSettings::from_components(
            component("partVariation")?,
            component("reproducibility")?,
            component("repeatability")?,
        );
        let bytes = serde_json::to_vec(result)
            .map_err(|error| AppError::Stats(error.to_string()))?
            .len()
            + key.definition.len()
            + key.dataset.len();
        let mut runtime = self.lock()?;
        if state.graph_new_epoch.load(Ordering::Acquire) != source.epoch {
            return Err(invalid("EMP profiler project changed; rerun the analysis"));
        }

        let candidate = identity(result, String::new());
        if let Some(entry) = runtime.bases.iter().find(|entry| {
            let mut existing = entry.identity.clone();
            existing.basis_token.clear();
            entry.source == source && same_basis(&existing, &candidate)
        }) {
            result.emp_shift_basis = Some(MsaEmpShiftBasis {
                token: entry.identity.basis_token.clone(),
                defaults: entry.defaults.clone(),
                fit_reused: reused,
            });
            return Ok(());
        }
        if runtime.bases.iter().any(|entry| {
            entry.identity.analysis_id == result.analysis_id
                && entry.identity.config_revision > result.config_revision
        }) {
            return Err(invalid(
                "EMP profiler analysis revision is obsolete; rerun the analysis",
            ));
        }
        let token = uuid::Uuid::new_v4().to_string();
        let new_identity = identity(result, token.clone());
        runtime
            .bases
            .retain(|entry| entry.identity.analysis_id != result.analysis_id);
        for job in &runtime.jobs {
            if job.identity.analysis_id == result.analysis_id {
                job.cancelled.store(true, Ordering::Release);
            }
        }
        if !reused && bytes <= FIT_BYTES {
            runtime.fits.retain(|entry| entry.key != key);
            while runtime.fits.len() >= FIT_LIMIT
                || runtime.fits.iter().map(|entry| entry.bytes).sum::<usize>() + bytes > FIT_BYTES
            {
                runtime.fits.pop_front();
            }
            runtime.fits.push_back(FitEntry {
                key,
                result: Arc::new(result.clone()),
                bytes,
            });
        }
        runtime.bases.push_back(BasisEntry {
            identity: new_identity,
            source,
            defaults: defaults.clone(),
            cached: None,
        });
        while runtime.bases.len() > BASIS_LIMIT {
            if let Some(evicted) = runtime.bases.pop_front() {
                for job in &runtime.jobs {
                    if same_basis(&job.identity, &evicted.identity) {
                        job.cancelled.store(true, Ordering::Release);
                    }
                }
            }
        }
        result.emp_shift_basis = Some(MsaEmpShiftBasis {
            token,
            defaults,
            fit_reused: reused,
        });
        Ok(())
    }

    pub(super) fn cancel(&self, identity: MsaEmpShiftIdentity) -> Result<(), AppError> {
        if identity.analysis_kind != "msa"
            || identity.profile_request_id.is_empty()
            || identity.basis_token.is_empty()
        {
            return Err(invalid("Invalid EMP profiler cancellation identity"));
        }
        let mut runtime = self.lock()?;
        for job in &runtime.jobs {
            if job.identity == identity {
                job.cancelled.store(true, Ordering::Release);
            }
        }
        if !runtime.cancelled.contains(&identity) {
            runtime.cancelled.push_back(identity);
        }
        while runtime.cancelled.len() > TOMBSTONE_LIMIT {
            runtime.cancelled.pop_front();
        }
        Ok(())
    }

    pub(super) fn profile(
        &self,
        state: &AppState,
        request: MsaEmpShiftRequest,
    ) -> Result<MsaEmpShiftResponse, AppError> {
        shift::validate(&request.settings)?;
        if request.identity.profile_request_id.is_empty()
            || request.identity.profile_request_id.len() > 256
        {
            return Err(invalid("Invalid EMP profiler request identity"));
        }
        let (source, cancel) = {
            let db = state
                .db
                .lock()
                .map_err(|error| AppError::Database(error.to_string()))?;
            let source = SourceStamp::capture(state, &db, &request.identity.dataset_id)?;
            let mut runtime = self.lock()?;
            let basis = runtime
                .bases
                .iter()
                .find(|entry| {
                    same_basis(&entry.identity, &request.identity) && entry.source == source
                })
                .ok_or_else(|| {
                    invalid("EMP profiler basis expired or source changed; rerun the analysis")
                })?;
            if runtime.cancelled.contains(&request.identity) {
                return Err(invalid("EMP profiler request cancelled"));
            }
            if let Some(cached) = basis
                .cached
                .as_ref()
                .filter(|cached| cached.settings == request.settings)
            {
                let mut result = cached.clone();
                result.identity = request.identity;
                return Ok(result);
            }
            if runtime.jobs.len() >= JOB_LIMIT {
                return Err(invalid(
                    "EMP profiler is busy; retry when a calculation finishes",
                ));
            }
            if runtime
                .jobs
                .iter()
                .any(|job| job.identity == request.identity)
            {
                return Err(invalid("EMP profiler request is already running"));
            }
            let cancel = Arc::new(AtomicBool::new(false));
            runtime.jobs.push(Job {
                identity: request.identity.clone(),
                cancelled: cancel.clone(),
            });
            (source, cancel)
        };
        let outcome = shift::compute(&request, &cancel);
        // Remove the job even when source lookup or numerical computation failed.
        let db = state
            .db
            .lock()
            .map_err(|error| AppError::Database(error.to_string()));
        let current = db
            .as_ref()
            .map_err(|error| AppError::Database(error.to_string()))
            .and_then(|db| SourceStamp::capture(state, db, &request.identity.dataset_id));
        let mut runtime = self.lock()?;
        runtime.jobs.retain(|job| job.identity != request.identity);
        if cancel.load(Ordering::Acquire) || runtime.cancelled.contains(&request.identity) {
            return Err(invalid("EMP profiler request cancelled"));
        }
        if current? != source || state.graph_new_epoch.load(Ordering::Acquire) != source.epoch {
            return Err(invalid("EMP profiler source changed; rerun the analysis"));
        }
        let basis = runtime
            .bases
            .iter_mut()
            .find(|entry| same_basis(&entry.identity, &request.identity) && entry.source == source)
            .ok_or_else(|| invalid("EMP profiler basis expired; rerun the analysis"))?;
        let result = outcome?;
        basis.cached = Some(result.clone());
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::msa_service::MsaService;
    use crate::services::msa_tests::{shift_request, shift_service_fixture};
    use std::time::{Duration, Instant};

    fn interrupt_running_profile(replace_project: bool) {
        let (state, request) = shift_service_fixture();
        let fitted = MsaService::new(&state).run(request).unwrap();
        let mut profile = shift_request(&fitted, "running");
        profile.settings.rules.rule2.enabled = true;
        profile.settings.subgroup_count = 128;
        std::thread::scope(|scope| {
            let worker = scope.spawn(|| MsaService::new(&state).profile_shift(profile.clone()));
            let deadline = Instant::now() + Duration::from_secs(10);
            while state.msa_emp_shift.lock().unwrap().jobs.is_empty() {
                assert!(
                    Instant::now() < deadline,
                    "profile must register before computing"
                );
                std::thread::sleep(Duration::from_millis(1));
            }
            let started = Instant::now();
            // Acquiring this while the job runs proves simulation releases the DB.
            drop(state.db.lock().unwrap());
            if replace_project {
                state.reset_db().unwrap();
            } else {
                MsaService::new(&state)
                    .cancel_shift(profile.identity.clone())
                    .unwrap();
            }
            let result = worker.join().unwrap();
            println!(
                "EMP running interruption replace_project={replace_project}: {} ms",
                started.elapsed().as_millis()
            );
            assert!(
                result.is_err(),
                "cancelled/replaced calculations must not publish"
            );
            assert!(
                state.msa_emp_shift.lock().unwrap().jobs.is_empty(),
                "failed jobs must release capacity"
            );
            assert!(state
                .msa_emp_shift
                .lock()
                .unwrap()
                .bases
                .iter()
                .all(|basis| basis.cached.is_none()));
        });
    }

    #[test]
    fn msa_emp_shift_service_cancels_running_work_outside_db_lock() {
        interrupt_running_profile(false);
    }

    #[test]
    fn msa_emp_shift_service_project_reset_cancels_inflight_work() {
        interrupt_running_profile(true);
    }

    #[test]
    fn msa_emp_shift_native_service_latency_and_cached_probability() {
        let (state, request) = shift_service_fixture();
        let fitted = MsaService::new(&state).run(request).unwrap();
        let mut profile = shift_request(&fitted, "latency");
        let started = Instant::now();
        let analytic = MsaService::new(&state)
            .profile_shift(profile.clone())
            .unwrap();
        println!("EMP analytic service: {} us", started.elapsed().as_micros());
        profile.settings.rules.rule2.enabled = true;
        profile.settings.curve = Some(MsaEmpShiftCurve {
            input: MsaEmpShiftAxis::MeanShift,
            lower: -1.0,
            upper: 1.0,
            points: 9,
        });
        let started = Instant::now();
        let sequence = MsaService::new(&state)
            .profile_shift(profile.clone())
            .unwrap();
        println!(
            "EMP native sequence k10, n1, rules1+2, curve9: {} ms",
            started.elapsed().as_millis()
        );
        assert_eq!(sequence.curve.len(), 9);
        assert_eq!(sequence.paths, 65_536);
        assert_eq!(sequence.method, "quasiRandom");
        assert_ne!(analytic.method, sequence.method);
        profile.identity.profile_request_id = "cached-latency".into();
        let started = Instant::now();
        let cached = MsaService::new(&state)
            .profile_shift(profile.clone())
            .unwrap();
        println!(
            "EMP cached native sequence: {} us",
            started.elapsed().as_micros()
        );
        assert_eq!(cached.identity, profile.identity);
        assert_eq!(
            serde_json::to_value(cached.detection).unwrap(),
            serde_json::to_value(sequence.detection).unwrap()
        );
    }
}
