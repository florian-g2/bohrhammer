use crate::fs::persistence::PersistenceDataHandle;
use crate::fs::summary::Summary;
use crate::metrics::Metrics;
use crate::utility::mutex::LockResultExt;
use anyhow::{bail, Context, Error};
use std::fs::File;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::sync::{Arc, Mutex, RwLock};
use rand::distr::{Alphanumeric, SampleString};
use ureq::http::Method;
use crate::api_client::ApiClient;
use crate::core::pre_image::ADDRESS_SIZE;

pub struct AddrSource {
    api_client: Arc<ApiClient>,
    persistence_handle: Arc<RwLock<PersistenceDataHandle>>,
    summary: Arc<Mutex<Summary>>,
    metrics: Arc<Metrics>,
    use_random_addrs: bool,

    reader: Option<BufReader<File>>,
    line: usize
}

#[derive(serde::Serialize, Debug)]
pub struct RegistrationSummaryEntry<'a> {
    #[serde(rename = "type")]
    pub _type: &'a str,
    pub timestamp: &'a str,
    pub addr: &'a str,
    pub status: u16,
    pub response: &'a str,
}

#[derive(serde::Deserialize, Debug)]
pub struct AddrEntry {
    addr: String,
    signature: String,

    #[serde(rename = "publicKey")]
    public_key: String
}

impl AddrSource {
    fn read_line(&mut self) -> Option<Result<String, std::io::Error>> {
        if self.use_random_addrs {
            return self.read_line_mock();
        }

        let Some(reader) = &mut self.reader else {
            return None;
        };

        let mut buf = String::new();
        match reader.read_line(&mut buf) {
            Ok(0) => None,
            Ok(_n) => {
                if buf.ends_with('\n') {
                    buf.pop();
                    if buf.ends_with('\r') {
                        buf.pop();
                    }
                }

                self.line += 1;
                Some(Ok(buf))
            }
            Err(e) => Some(Err(e)),
        }
    }

    fn read_line_mock(&mut self) -> Option<Result<String, std::io::Error>> {
        let mut rng = rand::rng();
        let addr = Alphanumeric.sample_string(&mut rng, ADDRESS_SIZE);
        let signature = Alphanumeric.sample_string(&mut rng, 778);
        let public_key = Alphanumeric.sample_string(&mut rng, 64);

        let json = format!(r#"{{"addr":"{}","signature":"{}","publicKey":"{}"}}"#, addr, signature, public_key).to_string();
        Some(Ok(json))
    }


    pub fn open(
        api_client: Arc<ApiClient>,
        metrics: Arc<Metrics>,
        persistence_handle: Arc<RwLock<PersistenceDataHandle>>,
        summary: Arc<Mutex<Summary>>,
        use_random_addrs: bool
    ) -> Result<Self, Error> {
        let reader = if use_random_addrs {
            None
        } else {
            let current_dir = std::env::current_dir().with_context(|| "Failed to get current working directory")?;
            let path = current_dir.join("addresses.jsonl");
            if path.exists() == false {
                bail!("Address source file not found at {}", path.display());
            }

            let file = File::open(&path).with_context(|| format!("Failed to open addresses.jsonl at {}", path.display()))?;
            let reader = BufReader::new(file);
            Some(reader)
        };
        
        Ok(AddrSource {
            api_client,
            metrics,
            persistence_handle,
            summary,
            use_random_addrs,
            reader,
            line: 0
        })
    }

    pub fn set_line_cursor(&mut self, to_line: usize) -> Result<(), Error> {
        if self.use_random_addrs {
            self.line = to_line;
            return Ok(());
        }

        let Some(reader) = &mut self.reader else {
            bail!("Address source file not opened");
        };

        reader.seek(SeekFrom::Start(0))?;
        self.line = 0;

        loop {
            if self.line == to_line {
                break
            }

            if self.read_line().is_none() {
                break;
            }
        }

        Ok(())
    }

    fn register_addr(&self, entry: &AddrEntry) -> Result<(), Error> {
        let url = format!("/register/{}/{}/{}", entry.addr, entry.signature, entry.public_key);

        let response = self.api_client.send_request(&url, Method::POST)?;
        if !response.status.is_success() {
            bail!("Failed to register address: statusCode: {}, body: {}", response.status, response.body);
        }

        {
            let mut persistence = self.persistence_handle.write().bail_poisoned()?;
            persistence.data.registered_addresses += 1;
        }

        {
            let mut summary = self.summary.lock().bail_poisoned()?;

            let timestamp = chrono::Utc::now().to_rfc3339();
            summary.write_entry(&RegistrationSummaryEntry {
                _type: "registration",
                timestamp: &timestamp,
                addr: &entry.addr,
                status: response.status.as_u16(),
                response: &response.body
            })?;
        }

        Ok(())
    }

    pub fn get_addr(&mut self) -> Result<Option<String>, Error> {
        let line_index = self.line;
        let Some(line_str) = self.read_line() else {
            return Ok(None);
        };

        let entry = serde_json::from_str::<AddrEntry>(&line_str?).with_context(|| format!("Failed to parse address entry on line {}", line_index + 1))?;

        {
            let persistence = self.persistence_handle.read().bail_poisoned()?;
            if line_index < persistence.data.registered_addresses {
                self.metrics.addresses_consumed.store(line_index + 1, std::sync::atomic::Ordering::Relaxed);
                return Ok(Some(entry.addr));
            }
        }

        self.register_addr(&entry)?;
        self.metrics.addresses_consumed.store(line_index + 1, std::sync::atomic::Ordering::Relaxed);

        Ok(Some(entry.addr))
    }
}