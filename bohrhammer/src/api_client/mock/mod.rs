use crate::api_client::mock::challenge::{ChallengeDifficulty, ChallengeId, MockChallenge};
use crate::api_client::{ApiClientTrait, FetchResponseRaw};
use anyhow::{bail, Error};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use std::collections::HashMap;
use std::ops::Range;
use std::thread;
use std::time::Duration;
use ureq::http::{Method, StatusCode};

pub mod challenge;

pub struct MockClient {
    rng: StdRng,
    challenge_difficulty: ChallengeDifficulty,
    challenges: HashMap<ChallengeId, MockChallenge>,
    latency_range_ms: Range<u64>,
}

impl MockClient {
    pub fn new(challenge_difficulty: ChallengeDifficulty, latency_range_ms: Range<u64>) -> Self {
        MockClient {
            rng: StdRng::from_os_rng(),
            challenge_difficulty,
            challenges: HashMap::new(),
            latency_range_ms,
        }
    }
}

pub enum Route {
    GetChallenge,
    PostAddrRegistration,
    PostSolution
}

impl Route {
    pub fn from_path(path: &str) -> Result<Self, Error> {
        Ok(match path {
            "/challenge" => Route::GetChallenge,
            p if p.starts_with("/register") => Route::PostAddrRegistration,
            p if p.starts_with("/solution") => Route::PostSolution,
            _ => bail!("Unknown API path: {}", path),
        })
    }
}

impl ApiClientTrait for MockClient {
    fn send_request(&mut self, path: &str, _method: Method) -> Result<FetchResponseRaw, Error> {
        let route = Route::from_path(path)?;

        let simulated_latency_ms = self.rng.random_range(self.latency_range_ms.clone());
        thread::sleep(Duration::from_millis(simulated_latency_ms));

        let response_body = match route {
            Route::GetChallenge => {
                let challenge_id = ChallengeId::current();
                let mock_challenge = self.challenges.entry(challenge_id.clone()).or_insert_with(||
                    MockChallenge::new(&mut self.rng, challenge_id, self.challenge_difficulty.clone())
                );

                format!("{{ \"challenge\": {} }}", serde_json::to_string(mock_challenge)?)
            },
            Route::PostAddrRegistration => {
                r#"{ "preimage": "xyz" }"#.to_string()
            },
            Route::PostSolution => {
                r#"{ "crypto_receipt": { "preimage": "xyz" } }"#.to_string()
            },
        };

        Ok(FetchResponseRaw {
            status: StatusCode::OK.as_u16(),
            body: response_body,
        })
    }
}