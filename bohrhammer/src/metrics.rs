use std::collections::VecDeque;
use crate::core::challenge::Challenge;
use crate::ctrlc::CANCELLATION_TOKEN;
use crate::fs::persistence::PersistenceDataHandle;
use crate::utility::mutex::LockResultExt;
use anyhow::Error;
use chrono::{DateTime, Local};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use crossbeam_utils::atomic::AtomicCell;

pub struct Metrics {
    pub persistence: Arc<RwLock<PersistenceDataHandle>>,

    pub session_start: DateTime<Local>,
    pub session_start_instant: Instant,

    pub current_challenge: Mutex<Option<Challenge>>,
    pub current_attempts: AtomicU64,

    pub workers_total: AtomicUsize,
    pub workers_mining: AtomicUsize,
    pub workers_idle: AtomicUsize,
    pub addresses_consumed: AtomicUsize,

    pub solutions_found_session: AtomicUsize,
    pub solutions_rejected_session: AtomicUsize,

    pub service_online: AtomicBool,
    pub rate_limited: AtomicBool,
    pub service_disruptions: AtomicUsize,
    pub request_start: AtomicCell<Option<Instant>>,
    pub request_last_message: Mutex<Option<String>>,

    pub last_metric_readout: Mutex<MetricReadout>,
}

impl Metrics {
    pub fn new(
        persistence: Arc<RwLock<PersistenceDataHandle>>
    ) -> Metrics {
        Metrics {
            persistence,

            session_start: Local::now(),
            session_start_instant: Instant::now(),

            current_challenge: Mutex::new(None),
            current_attempts: AtomicU64::new(0),
            workers_total: AtomicUsize::new(0),
            workers_mining: AtomicUsize::new(0),
            workers_idle: AtomicUsize::new(0),
            addresses_consumed: AtomicUsize::new(0),

            solutions_found_session: AtomicUsize::new(0),
            solutions_rejected_session: AtomicUsize::new(0),

            service_online: AtomicBool::new(false),
            service_disruptions: AtomicUsize::new(0),
            rate_limited: AtomicBool::new(false),
            request_start: AtomicCell::new(None),
            request_last_message: Mutex::new(None),

            last_metric_readout: Mutex::new(MetricReadout {
                samples: VecDeque::with_capacity(128),
                window: Duration::from_secs(30),
            }),
        }
    }
}

pub struct MetricReadout {
    pub samples: VecDeque<(Instant, u64)>,
    pub window: Duration,
}

pub struct MetricsDisplay {
    pub session_start: String,

    pub challenge_id: String,
    pub challenge_difficulty: String,

    pub hash_rate: String,
    pub solutions_per_hour: String,

    pub workers_total: usize,
    pub workers_idle: usize,
    pub workers_mining: usize,
    pub addresses_registered: usize,
    pub addresses_consumed: usize,

    pub solutions_found: usize,
    pub solutions_rejected_session: usize,

    pub is_shutting_down: bool,
    pub service_status: String,
    pub service_disruptions: usize,
    pub rate_limited: bool,
    pub request_start: String,
    pub request_last_message: String
}

impl MetricsDisplay {
    pub fn from(metrics: &Metrics) -> Result<MetricsDisplay, Error> {
        let now = Instant::now();

        let persistence = metrics.persistence.read().bail_poisoned()?;
        let service_status = {
            let online = metrics.service_online.load(Ordering::Relaxed);
            if online {
                let rate_limited = metrics.rate_limited.load(Ordering::Relaxed);
                if rate_limited {
                    "Degraded".to_string()
                } else {
                    "Healthy".to_string()
                }
            } else {
                "Offline".to_string()
            }
        };


        let challenge_id;
        let challenge_difficulty;
        {
            let challenge = metrics.current_challenge.lock().bail_poisoned()?;
            challenge_id = challenge.as_ref().map(|c| c.id.clone()).unwrap_or_else(|| "N/A".to_string());
            challenge_difficulty = challenge.as_ref().map(|c| c.difficulty_hex.to_string()).unwrap_or_else(|| "N/A".to_string());
        }

        let hash_rate = {
            let now = Instant::now();
            let count = metrics.current_attempts.load(Ordering::Relaxed);

            let mr = &mut *metrics.last_metric_readout.lock().bail_poisoned()?;

            // reset on counter wrap/rollback
            if let Some(&(_, last)) = mr.samples.back() {
                if count < last { mr.samples.clear(); }
            }

            mr.samples.push_back((now, count));

            // evict old
            let cutoff = now - mr.window;
            while matches!(mr.samples.front(), Some((t, _)) if *t < cutoff) {
                mr.samples.pop_front();
            }

            let hash_rate = if mr.samples.len() >= 2 {
                let (t0, c0) = mr.samples.front().copied().unwrap();
                let (t1, c1) = mr.samples.back().copied().unwrap();
                let dt = (t1 - t0).as_secs_f64();
                if dt > 0.0 { c1.saturating_sub(c0) as f64 / dt } else { 0.0 }
            } else { 0.0 };

            format!("{:.0} H/s", hash_rate)
        };

        let solutions_per_hour = {
            let session_duration_hours = metrics.session_start_instant.elapsed().as_secs_f64() / 3600.0;
            let solutions_found = metrics.solutions_found_session.load(Ordering::Relaxed);

            let solutions_per_hour = if session_duration_hours > 0.0 {
                solutions_found as f64 / session_duration_hours
            } else {
                0.0
            };

            format!("{:.0} /h", solutions_per_hour)
        };

        Ok(MetricsDisplay {
            session_start: metrics.session_start.format("%Y-%m-%d %H:%M:%S").to_string(),

            challenge_id,
            challenge_difficulty,

            hash_rate,
            solutions_per_hour,

            workers_total: metrics.workers_total.load(Ordering::Relaxed),
            workers_idle: metrics.workers_idle.load(Ordering::Relaxed),
            workers_mining: metrics.workers_mining.load(Ordering::Relaxed),
            addresses_registered: persistence.data.registered_addresses,
            addresses_consumed: metrics.addresses_consumed.load(Ordering::Relaxed),

            solutions_found: persistence.data.solutions_total(),
            solutions_rejected_session: metrics.solutions_rejected_session.load(Ordering::Relaxed),

            service_status,
            service_disruptions: metrics.service_disruptions.load(Ordering::Relaxed),
            rate_limited: metrics.rate_limited.load(Ordering::Relaxed),
            request_start: metrics.request_start.load().map_or("None".to_string(), |instant| {
                let since = now.duration_since(instant);
                format!("{}ms", since.as_millis())
            }),
            request_last_message: metrics.request_last_message.lock().bail_poisoned()?.clone().unwrap_or_else(|| "None".to_string()),

            is_shutting_down: CANCELLATION_TOKEN.is_cancelled()
        })
    }
}