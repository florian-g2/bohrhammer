use crate::api_client::ApiClient;
use anyhow::Error;
use ureq::http::Method;

#[derive(serde::Deserialize, serde::Serialize, Debug, Clone)]
pub struct Challenge {
    #[serde(rename = "challenge_id")]
    pub id: String,

    #[serde(rename = "difficulty")]
    pub difficulty_hex: String,
    pub no_pre_mine: String,
    pub no_pre_mine_hour: String,
    pub latest_submission: String
}

impl Challenge {
    pub fn last_submission_date(&self) -> chrono::DateTime<chrono::Utc> {
        chrono::DateTime::parse_from_rfc3339(&self.latest_submission)
            .expect("Failed to parse latest submission date")
            .with_timezone(&chrono::Utc)
    }
}

#[derive(serde::Deserialize, Debug)]
pub struct ChallengeResponse {
    challenge: Challenge
}

impl Challenge {
    pub fn fetch_latest(api_client: &ApiClient) -> Result<Challenge, Error> {
        let response = loop {
            let response = api_client.send_request("/challenge", Method::GET)?;

            match serde_json::from_str::<ChallengeResponse>(&response.body) {
                Ok(response) => break response,
                Err(_) => {
                    std::thread::sleep(std::time::Duration::from_secs(10));
                    continue;
                }
            };
        };

        Ok(response.challenge)
    }
}