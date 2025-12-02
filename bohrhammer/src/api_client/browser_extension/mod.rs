mod server;

use crate::api_client::browser_extension::server::RequestPayload;
use crate::api_client::{ApiClientTrait, FetchResponseRaw};
use crate::ctrlc::CANCELLATION_TOKEN;
use anyhow::{bail, Error};
use std::thread;
use std::thread::JoinHandle;
use std::time::Duration;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;
use tokio::sync::oneshot::error::TryRecvError;
use ureq::http::{Method, StatusCode};

pub struct BrowserExtensionClient {
    request_tx: UnboundedSender<RequestPayload>,
    response_tx_tx: UnboundedSender<oneshot::Sender<FetchResponseRaw>>,
    server_handle: Option<JoinHandle<Result<(), Error>>>
}


impl BrowserExtensionClient {
    pub fn new() -> Result<Self, Error> {
        let (request_tx, response_tx_tx, server_handle) = server::start_server()?;

        Ok(Self {
            request_tx,
            response_tx_tx,
            server_handle: Some(server_handle)
        })
    }

    pub fn verify_availability(&mut self) -> Result<(), Error> {
        if self.server_handle.is_none() {
            bail!("ChromeExtensionClient server handle is missing");
        };

        if self.server_handle.as_ref().unwrap().is_finished() {
            self.server_handle.take().unwrap().join().unwrap()?;
            bail!("ChromeExtensionClient server has stopped");
        }

        Ok(())
    }
}

impl ApiClientTrait for BrowserExtensionClient {
    fn send_request(&mut self, path: &str, method: Method) -> Result<FetchResponseRaw, Error> {
        let url = format!("/api{}", path);

        let (response_tx, mut response_rx) = oneshot::channel();

        self.verify_availability()?;

        self.response_tx_tx.send(response_tx)?;
        self.request_tx.send(RequestPayload {
            method: method.to_string(),
            path: url.to_string(),
        })?;

        let start = std::time::Instant::now();
        let response = loop {
            if CANCELLATION_TOKEN.is_cancelled() {
                bail!("Cancelling ChromeExtensionClient");
            }

            self.verify_availability()?;
            match response_rx.try_recv() {
                Ok(response) => break response,
                Err(TryRecvError::Empty) => {
                    if CANCELLATION_TOKEN.is_cancelled() {
                        bail!("Cancelling ChromeExtensionClient");
                    }

                    if start.elapsed() > Duration::from_secs(30) {
                        return Ok(FetchResponseRaw {
                            status: StatusCode::REQUEST_TIMEOUT.as_u16(),
                            body: "Could not handle request.".to_string()
                        });
                    }

                    thread::sleep(Duration::from_millis(100));
                    continue;
                },
                Err(err) => return Err(err.into())
            }
        };

        Ok(response)
    }
}