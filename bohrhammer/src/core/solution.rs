use crate::core::pre_image::PreImage;
use crate::core::worker::{SummarySubmissionEntry, WorkerContext};
use crate::utility::mutex::LockResultExt;
use anyhow::Error;
use chrono::Utc;
use ureq::http::{Method, StatusCode};

pub struct Solution<'a> {
    pub pre_image: &'a PreImage,
    pub nonce_hex: String
}

impl Solution<'_> {
    fn write_summary(
        &self,
        status_code: u16,
        body: Option<String>,
        worker_context: &WorkerContext
    ) -> Result<(), Error> {
        let mut summary = worker_context.summary.lock().bail_poisoned()?;

        let timestamp = Utc::now().to_rfc3339();
        summary.write_entry(&SummarySubmissionEntry {
            _type: "submission",
            timestamp: &timestamp,
            challenge_id: &self.pre_image.challenge_id(),
            address: &self.pre_image.address(),
            solution: &self.nonce_hex,
            status_code,
            response: body.as_ref().map(|x| x.as_str())
        })?;

        Ok(())
    }

    pub fn write_persistence(
        &self,
        worker_context: &WorkerContext
    ) -> Result<(), Error> {
        let mut persistence = worker_context.persistence.write().bail_poisoned()?;
        let count = persistence.data.solutions_submitted.entry(self.pre_image.challenge_id().to_string()).or_insert(0);
        *count += 1;

        persistence.write()?;

        Ok(())
    }
    
    pub fn submit(
        &self,
        worker_context: &WorkerContext
    ) -> Result<(), Error> {
        let url = format!("/solution/{}/{}/{}", self.pre_image.address(), self.pre_image.challenge_id(), self.nonce_hex);

        let response;
        loop {
            response = worker_context.api_client.send_request(&url, Method::POST)?;

            if response.status == StatusCode::BAD_REQUEST {
                worker_context.metrics.solutions_rejected_session.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                self.write_summary(response.status.as_u16(), None, worker_context)?;
                self.write_persistence(worker_context)?;
                return Ok(());

                // bad_request_retries += 1;
                // if bad_request_retries > 3 {
                //     worker_context.metrics.solutions_rejected_session.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                //     self.write_summary(response.status.as_u16(), None, work_package, worker_context)?;
                //     self.write_persistence(work_package, worker_context)?;
                //     return Ok(());
                // }
                //
                // // println!("Received BAD_REQUEST when submitting solution, retrying in 10 seconds...");
                // std::thread::sleep(std::time::Duration::from_secs(10));
                // continue;
            }

            break;
        }

        let status_code = response.status.as_u16();
        if !response.status.is_success() {
            return Err(anyhow::anyhow!("Failed to submit solution: statusCode: {}, body: {}", status_code, response.body));
        }

        self.write_summary(status_code, Some(response.body), worker_context)?;
        self.write_persistence(worker_context)?;

        Ok(())
    }
}