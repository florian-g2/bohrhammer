use std::sync::{Arc, Mutex};
use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};
use anyhow::{bail, Error};
use ureq::http::{Method, StatusCode};
use crate::api_client::mock::challenge::ChallengeDifficulty;
use crate::ApiMode;
use crate::ctrlc::CANCELLATION_TOKEN;
use crate::metrics::Metrics;
use crate::utility::mutex::LockResultExt;

pub mod mock;

#[cfg(feature = "direct-endpoint-api")]
pub mod direct_endpoint;

#[cfg(feature = "browser-headless-api")]
pub mod browser;

#[cfg(feature = "browser-extension-api")]
pub mod browser_extension;


pub trait ApiClientTrait {
    fn send_request(&mut self, path: &str, method: Method) -> Result<FetchResponseRaw, Error>;
}

pub struct FetchResponse {
    pub status: StatusCode,
    pub body: String
}

#[derive(serde::Deserialize, Debug)]
pub struct FetchResponseRaw {
    pub status: u16,
    pub body: String
}

pub struct ApiClient {
    backend: Mutex<ApiClientBackend>,
    metrics: Arc<Metrics>,
}

pub enum ApiClientBackend {
    #[cfg(feature = "browser-headless-api")]
    Browser(browser::BrowserClient),

    #[cfg(feature = "direct-endpoint-api")]
    DirectEndpoint(direct_endpoint::DirectEndpointClient),

    #[cfg(feature = "browser-extension-api")]
    ChromeExtension(browser_extension::BrowserExtensionClient),

    Mock(mock::MockClient),
}

impl ApiClient {
    pub fn new(mode: ApiMode, challenge_difficulty: Option<ChallengeDifficulty>, metrics: Arc<Metrics>) -> Result<Self, Error> {
        let backend = match mode {
            ApiMode::Mock => {
                let challenge_difficulty = challenge_difficulty.unwrap_or(ChallengeDifficulty("00001FFF".to_string()));
                let latency_range_ms = 50..1500;

                let client = mock::MockClient::new(
                    challenge_difficulty,
                    latency_range_ms
                );

                ApiClientBackend::Mock(client)
            }

            #[cfg(feature = "direct-endpoint-api")]
            ApiMode::DirectEndpoint => {
                let client = direct_endpoint::DirectEndpointClient::new()?;
                ApiClientBackend::DirectEndpoint(client)
            }

            #[cfg(feature = "browser-headless-api")]
            ApiMode::BrowserHeadless => {
                let client = browser::BrowserClient::new()?;
                ApiClientBackend::Browser(client)
            },

            #[cfg(feature = "browser-extension-api")]
            ApiMode::BrowserExtension => {
                let client = browser_extension::BrowserExtensionClient::new()?;
                ApiClientBackend::ChromeExtension(client)
            }
        };

        Ok(ApiClient {
            backend: Mutex::new(backend),
            metrics
        })
    }

    pub fn send_request(&self, url: &str, method: Method) -> Result<FetchResponse, Error> {
        let mut guard = self.backend.lock().bail_poisoned()?;
        let backend = match &mut *guard {
            ApiClientBackend::Mock(client) => client as &mut dyn ApiClientTrait,
            #[cfg(feature = "direct-endpoint-api")]
            ApiClientBackend::DirectEndpoint(client) => client as &mut dyn ApiClientTrait,
            #[cfg(feature = "browser-headless-api")]
            ApiClientBackend::Browser(client) => client as &mut dyn ApiClientTrait,
            #[cfg(feature = "browser-extension-api")]
            ApiClientBackend::ChromeExtension(client) => client as &mut dyn ApiClientTrait,
        };

        let mut disrupted = false;
        loop {
            if CANCELLATION_TOKEN.is_cancelled() {
                bail!("ApiClient: Operation cancelled");
            }

            self.metrics.request_start.store(Some(Instant::now()));
            let response = backend.send_request(url, method.clone())?;

            self.metrics.request_start.store(None);

            if response.status == 0 {
                if !disrupted {
                    disrupted = true;
                    self.metrics.service_disruptions.fetch_add(1, Ordering::Relaxed);
                    self.metrics.service_online.store(false, Ordering::Relaxed);
                }

                thread::sleep(Duration::from_secs(10));
                continue;
            }

            let status = StatusCode::from_u16(response.status)?;

            self.metrics.request_last_message.lock().bail_poisoned()?
                .replace(format!("Status: {}", status));

            if [StatusCode::INTERNAL_SERVER_ERROR, StatusCode::BAD_GATEWAY, StatusCode::REQUEST_TIMEOUT, StatusCode::GATEWAY_TIMEOUT, StatusCode::SERVICE_UNAVAILABLE].contains(&status) {
                if !disrupted {
                    disrupted = true;
                    self.metrics.service_disruptions.fetch_add(1, Ordering::Relaxed);
                    self.metrics.service_online.store(false, Ordering::Relaxed);
                }

                thread::sleep(Duration::from_secs(30));
                continue;
            }

            if [StatusCode::TOO_MANY_REQUESTS, StatusCode::FORBIDDEN].contains(&status) {
                self.metrics.rate_limited.store(true, Ordering::Relaxed);
                thread::sleep(Duration::from_secs(60));
                self.metrics.rate_limited.store(false, Ordering::Relaxed);
                continue;
            }


            self.metrics.service_online.store(true, Ordering::Relaxed);
            return Ok(FetchResponse {
                status,
                body: response.body
            });
        }
    }
}