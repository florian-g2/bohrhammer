use crate::fs::app_dir::AppDir;
use anyhow::{Context, Error};
use std::collections::HashMap;
use std::fs::File;
use std::io::{Seek, SeekFrom};
use crate::core::challenge::Challenge;

pub struct PersistenceDataHandle {
    file: File,
    pub data: PersistenceData,
}

impl PersistenceDataHandle {
    pub fn open_or_create() -> Result<Self, Error> {
        let app_dir = AppDir::get().expect("Failed to get application directory");
        let path = app_dir.join("persistence.json");

        let file = File::options()
            .read(true)
            .write(true)
            .create(true)
            .open(&path)
            .with_context(|| format!("Failed to open or create persistence.json at {}", path.display()))?;

        let data: PersistenceData = serde_json::from_reader(&file).unwrap_or_else(|_| PersistenceData {
            challenges: Vec::new(),
            registered_addresses: 0,
            solutions_submitted: HashMap::new(),
        });

        Ok(PersistenceDataHandle { file, data })
    }

    pub fn write(&mut self) -> Result<(), Error> {
        self.file.set_len(0).with_context(|| "Failed to truncate persistence.json")?;
        self.file.seek(SeekFrom::Start(0)).with_context(|| "Failed to seek to start of persistence.json")?;

        serde_json::to_writer_pretty(&self.file, &self.data)
            .with_context(|| "Failed to write persistence data to persistence.json")?;
        
        Ok(())
    }
}

#[derive(Debug, serde::Deserialize, serde::Serialize)]
pub struct PersistenceData {
    pub challenges: Vec<Challenge>,
    pub registered_addresses: usize,
    pub solutions_submitted: HashMap<String, usize>
}

impl PersistenceData {
    pub fn solutions_total(&self) -> usize {
        self.solutions_submitted.values().sum()
    }
}