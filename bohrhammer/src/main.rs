mod ctrlc;
mod core;
mod fs;
mod utility;
mod metrics;
mod tui;
mod api_client;

use crate::ctrlc::CANCELLATION_TOKEN;

use crate::api_client::ApiClient;
use crate::core::orchestrator::Orchestrator;
use crate::core::worker::{worker, WorkerContext};
use crate::fs::persistence::PersistenceDataHandle;
use crate::fs::summary::Summary;
use crate::metrics::Metrics;
use anyhow::Error;
use ashmaize::many::vm_base_many::VmBaseMany;
use clap::Parser;
use std::sync::{Arc, Mutex, RwLock};
use crate::api_client::mock::challenge::ChallengeDifficulty;

#[cfg(target_feature = "avx2")]
const N_SIMD_LANES: usize = 4;

#[cfg(not(target_feature = "avx2"))]
const N_SIMD_LANES: usize = 1;


#[derive(clap::ValueEnum, Clone, Debug)]
pub enum ApiMode {
    Mock,
    #[cfg(feature = "direct-endpoint-api")]
    DirectEndpoint,
    #[cfg(feature = "browser-headless-api")]
    BrowserHeadless,
    #[cfg(feature = "browser-extension-api")]
    BrowserExtension
}

/// Bohrhammer - Midnight Scavenger Hunt Orchestrator
#[derive(Parser)]
#[command(author, version, about, long_about = None)]
#[command(arg_required_else_help = true)]
pub struct RootCommand {
    #[arg(long)]
    pub api_mode: ApiMode,

    #[arg(long)]
    pub max_threads: Option<usize>,

    #[arg(long)]
    pub challenge_difficulty: Option<String>,
}


fn main() -> Result<(), Error> {
    let args = RootCommand::parse();

    let persistence = Arc::new(RwLock::new(PersistenceDataHandle::open_or_create()?));
    let metrics = Arc::new(Metrics::new(
        persistence.clone()
    ));

    let challenge_difficulty = match args.challenge_difficulty {
        Some(s) => Some(ChallengeDifficulty::from_hex(s)?),
        None => None,
    };

    let api_client = Arc::new(ApiClient::new(args.api_mode, challenge_difficulty, metrics.clone())?);

    let summary = Arc::new(Mutex::new(Summary::open_or_create()?));

    let use_random_addrs = matches!(args.api_mode, ApiMode::Mock);
    let orchestrator = Arc::new(Mutex::new(Orchestrator::new(
        api_client.clone(),
        metrics.clone(),
        persistence.clone(),
        summary.clone(),
        use_random_addrs
    )?));

    let mut handles = vec![];
    {
        let metrics = metrics.clone();
        handles.push(std::thread::spawn(move || {
            let mut terminal = ratatui::init();
            tui::run_tui(&mut terminal, metrics)?;

            ratatui::restore();
            Ok(())
        }));
    }


    let max_threads = args.max_threads.unwrap_or(0);
    let cores = core_affinity::get_core_ids().expect("Failed to get core IDs");
    let num_workers = if max_threads > 0 {
        std::cmp::min(max_threads, cores.len())
    } else {
        cores.len()
    };


    for core in cores.into_iter().take(num_workers) {
        let mut worker_context = WorkerContext {
            api_client: api_client.clone(),
            orchestrator: orchestrator.clone(),
            persistence: persistence.clone(),
            summary: summary.clone(),
            metrics: metrics.clone(),
            vm_base: VmBaseMany::new()
        };

        let handle = std::thread::spawn(move || {
            core_affinity::set_for_current(core);

            worker_context.metrics.workers_total.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            worker_context.metrics.workers_idle.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let result = worker(&mut worker_context);

            worker_context.metrics.workers_total.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);

            if result.is_err() {
                CANCELLATION_TOKEN.cancel();
            }

            result
        });

        handles.push(handle);
    }

    for handle in handles {
        handle.join().unwrap()?;
    }

    println!("Done!");

    Ok(())
}