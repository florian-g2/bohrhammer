use crate::fs::app_dir::AppDir;
use anyhow::Error;
use serde::Serialize;
use std::fs::File;
use std::io::{Seek, SeekFrom};

pub struct Summary {
    file: File
}

impl Summary {
    pub fn open_or_create() -> Result<Self, Error> {
        let app_dir = AppDir::get()?;
        let summary_path = app_dir.join("summary.jsonl");

        let mut file = File::options()
            .read(true)
            .append(true)
            .create(true)
            .open(&summary_path)?;

        file.seek(SeekFrom::End(0))?;

        Ok(Summary { file })
    }

    pub fn write_entry(&mut self, entry: &impl Serialize) -> Result<(), Error> {
        use std::io::Write;

        let json = serde_json::to_string(entry)?;
        writeln!(self.file, "{}", json)?;

        Ok(())
    }
}