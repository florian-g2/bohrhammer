use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use anyhow::{anyhow, Error};

static APP_DIR: OnceLock<Result<AppDir, Error>> = OnceLock::new();

#[derive(Debug)]
pub struct AppDir(PathBuf);

impl Deref for AppDir {
    type Target = Path;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl AppDir {
    pub fn get() -> Result<&'static Self, Error> {
        match APP_DIR.get_or_init(AppDir::new) {
            Ok(app_dir) => Ok(app_dir),
            Err(err) => Err(anyhow!("Failed to get app dir: {}", err))
        }
    }

    fn new() -> Result<Self, Error> {
        let programs_dir = {
            #[cfg(target_os = "windows")]
            {
                PathBuf::from(std::env::var("LOCALAPPDATA").expect("No LOCALAPPDATA environment variable found")).join("Programs")
            }

            #[cfg(target_os = "macos")]
            {
                PathBuf::from(std::env::var("HOME").expect("No HOME environment variable found")).join("Library").join("Application Support")
            }

            #[cfg(target_os = "linux")]
            {
                PathBuf::from(std::env::var("HOME").expect("No HOME environment variable found"))
            }
        };

        let app_dir = programs_dir.join("Bohrhammer");
        if !app_dir.exists() {
            std::fs::create_dir_all(&app_dir)?;
        }

        Ok(AppDir(app_dir))
    }
}