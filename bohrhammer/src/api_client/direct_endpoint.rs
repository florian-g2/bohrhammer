use crate::api_client::{ApiClientTrait, FetchResponseRaw};
use anyhow::{Context, Error};
use std::time::Duration;
use ureq::http::{Method, Request, StatusCode};
use ureq::Agent;

pub struct DirectEndpointClient {
    agent: Agent
}


impl DirectEndpointClient {
    pub fn new() -> Result<Self, Error> {
        let config = Agent::config_builder()
            .user_agent("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36 Edg/142.0.0.0")
            .timeout_global(Some(Duration::from_secs(60)))
            .http_status_as_error(false)
            .build();

        let agent = Agent::from(config);

        Ok(DirectEndpointClient { agent })
    }
}

impl ApiClientTrait for DirectEndpointClient {
    fn send_request(&mut self, path: &str, method: Method) -> Result<FetchResponseRaw, Error> {
        let url = format!("https://scavenger.prod.gd.midnighttge.io{}", path);
        let request = Request::builder()
            .method(method)
            .uri(&url)
            .body(())
            .expect("Failed to build request");

        let result = self.agent.run(request);
        let response = match result {
            Ok(response) => response,
            Err(ureq::Error::Timeout(_)) => {
                return Ok(FetchResponseRaw {
                    status: StatusCode::REQUEST_TIMEOUT.as_u16(),
                    body: String::new()
                })
            },
            Err(err) => return Err(anyhow::anyhow!("Failed to fetch {}: {}", path, err))
        };

        let status = response.status();
        let body = response.into_body().read_to_string()
            .with_context(|| format!("Failed to read response body from {}", path))?;

        Ok(FetchResponseRaw {
            status: status.as_u16(),
            body
        })
    }
}