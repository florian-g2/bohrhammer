use crate::core::challenge::Challenge;
use crate::core::pre_image::PreImage;
use crate::core::rom::create_rom;
use crate::ctrlc::CANCELLATION_TOKEN;
use crate::fs::addr_source::AddrSource;
use crate::fs::persistence::PersistenceDataHandle;
use crate::fs::summary::Summary;
use crate::metrics::Metrics;
use crate::utility::mutex::LockResultExt;
use anyhow::{bail, Error};
use ashmaize::Rom;
use chrono::Utc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use tokio_util::sync::CancellationToken;
use crate::api_client::ApiClient;
use crate::N_SIMD_LANES;

pub struct Orchestrator {
    api_client: Arc<ApiClient>,
    persistence_handle: Arc<RwLock<PersistenceDataHandle>>,
    addr_source: AddrSource,
    metrics: Arc<Metrics>,

    last_challenge_fetch: Option<std::time::Instant>,

    current_challenge: Option<Challenge>,
    current_challenge_rom: Option<Arc<Rom>>,

    current_work_package: Option<WorkPackage>,
}

#[derive(Clone)]
pub struct WorkPackage {
    pub rom: Arc<Rom>,
    pub pre_images: [PreImage; N_SIMD_LANES],
    pub difficulty_value: u32,
    pub nonce: Arc<AtomicU64>,
    pub cancellation_token: CancellationToken,
}

impl Orchestrator {
    pub fn new(
        api_client: Arc<ApiClient>,
        metrics: Arc<Metrics>,
        persistence_handle: Arc<RwLock<PersistenceDataHandle>>,
        summary: Arc<Mutex<Summary>>,
        use_random_addrs: bool,
    ) -> Result<Self, Error> {
        let addr_source = AddrSource::open(
            api_client.clone(),
            metrics.clone(),
            persistence_handle.clone(),
            summary.clone(),
            use_random_addrs,
        )?;

        Ok(Self {
            api_client,
            persistence_handle,
            addr_source,
            metrics,
            last_challenge_fetch: None,

            current_challenge: None,
            current_challenge_rom: None,

            current_work_package: None,
        })
    }

    fn maybe_fetch_latest_challenge(&mut self) -> Result<(), Error> {
        if let Some(last_challenge_fetch) = &self.last_challenge_fetch {
            let now = std::time::Instant::now();
            let duration_since_last_fetch = now.duration_since(last_challenge_fetch.clone());

            if duration_since_last_fetch.as_secs() < 60 * 10 {
                return Ok(());
            }
        }

        let challenge = Challenge::fetch_latest(&self.api_client)?;
        self.last_challenge_fetch = Some(std::time::Instant::now());

        let mut persistence = self.persistence_handle.write().bail_poisoned()?;
        let existing = persistence.data.challenges.iter_mut().find(|c| c.id == challenge.id);
        if let Some(slot) = existing {
            *slot = challenge;
            persistence.write()?;
            return Ok(());
        }

        persistence.data.challenges.push(challenge);
        persistence.write()?;

        Ok(())
    }

    pub fn update_work_package(&mut self) -> Result<WorkPackage, Error> {
        if let Some(package) = &self.current_work_package {
            package.cancellation_token.cancel();
        }

        let challenge = self.current_challenge.as_ref().ok_or_else(|| anyhow::anyhow!("No current challenge available"))?.clone();
        let rom = self.current_challenge_rom.as_ref().ok_or_else(|| anyhow::anyhow!("No current challenge available"))?.clone();

        let Some(addr) = self.addr_source.get_addr()? else {
            bail!("No more addresses available");
        };

        let pre_images = std::array::from_fn(|_| PreImage::new(&challenge, &addr));
        let cancellation_token = CANCELLATION_TOKEN.child_token();

        let work_package = WorkPackage {
            rom,
            pre_images,
            difficulty_value: u32::from_str_radix(&challenge.difficulty_hex, 16)?,
            nonce: Arc::new(AtomicU64::new(0)),
            cancellation_token,
        };

        self.current_work_package = Some(work_package.clone());
        Ok(work_package)
    }


    pub fn get_work_package(&mut self) -> Result<WorkPackage, Error> {
        let (challenge, solutions_submitted) = 'a: loop {
            self.maybe_fetch_latest_challenge()?;
            let persistence = self.persistence_handle.read().bail_poisoned()?;

            for stepping in [64, 128, 256, 512, 1024, 2048].iter() {
                for challenge in persistence.data.challenges.iter().rev() {
                    let now = Utc::now();
                    let over_deadline = challenge.last_submission_date() <= now + chrono::Duration::minutes(1);
                    if over_deadline {
                        continue;
                    }

                    let solutions_submitted = *persistence.data.solutions_submitted.get(&challenge.id).unwrap_or(&0);
                    if solutions_submitted < *stepping {
                        break 'a (challenge.clone(), solutions_submitted);
                    }

                    continue;
                }
            }

            bail!("No solutions available");
        };

        let is_different_challenge = self.current_challenge.as_ref().map_or(true, |c| c.id != challenge.id);

        let work_package = if is_different_challenge {
            self.current_challenge = Some(challenge.clone());
            self.current_challenge_rom = Some(Arc::new(create_rom(&challenge)));

            self.addr_source.set_line_cursor(solutions_submitted)?;

            self.metrics.current_challenge.lock().bail_poisoned()?.replace(challenge.clone());

            Some(self.update_work_package()?)
        } else {
            self.current_work_package.clone()
        };

        let work_package = match work_package {
            Some(package) => package,
            None => self.update_work_package()?,
        };

        Ok(work_package)
    }

    pub fn notify_work_package_completion(&mut self) -> Result<(), Error> {
        if let Some(package) = &self.current_work_package {
            package.cancellation_token.cancel();
        }

        self.metrics.solutions_found_session.fetch_add(1, Ordering::Relaxed);
        self.current_work_package = None;

        Ok(())
    }
}