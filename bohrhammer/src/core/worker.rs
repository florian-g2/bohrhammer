use crate::core::mine::mine;
use crate::core::orchestrator::Orchestrator;
use crate::ctrlc::CANCELLATION_TOKEN;
use crate::fs::persistence::PersistenceDataHandle;
use crate::fs::summary::Summary;
use crate::metrics::Metrics;
use crate::utility::mutex::LockResultExt;
use anyhow::Error;
use std::sync::{Arc, Mutex, RwLock};
use ashmaize::many::vm_base_many::VmBaseMany;
use crate::api_client::ApiClient;

#[derive(serde::Serialize)]
pub struct SummarySubmissionEntry<'a> {
    #[serde(rename = "type")]
    pub _type: &'a str,
    pub timestamp: &'a str,
    pub challenge_id: &'a str,
    pub address: &'a str,
    pub solution: &'a str,
    pub status_code: u16,
    pub response: Option<&'a str>
}

pub struct WorkerContext {
    pub api_client: Arc<ApiClient>,
    pub orchestrator: Arc<Mutex<Orchestrator>>,
    pub persistence: Arc<RwLock<PersistenceDataHandle>>,
    pub summary: Arc<Mutex<Summary>>,
    pub metrics: Arc<Metrics>,
    pub vm_base: VmBaseMany,
}

pub fn worker(context: &mut WorkerContext) -> Result<(), Error> {
    loop {
        let mut work_package = {
            let mut orchestrator = context.orchestrator.lock().bail_poisoned()?;
            orchestrator.get_work_package()?
        };
        
        context.vm_base.update_rom_digest(&work_package.rom.digest);

        let cancellation_token = work_package.cancellation_token.clone();

        // calculate solution
        context.metrics.workers_idle.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
        context.metrics.workers_mining.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let result = mine(&mut context.vm_base, &mut work_package, &context.metrics);
        context.metrics.workers_mining.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
        context.metrics.workers_idle.fetch_add(1, std::sync::atomic::Ordering::Relaxed);

        if cancellation_token.is_cancelled() {
            let is_global_cancelled = CANCELLATION_TOKEN.is_cancelled();
            if is_global_cancelled {
                // globally cancelled
                return Ok(());
            }

            continue;
        }

        let Some(solution) = result else { continue; };

        {
            let mut orchestrator = context.orchestrator.lock().bail_poisoned()?;
            orchestrator.notify_work_package_completion()?
        };

        solution.submit(&context)?;
    }
}