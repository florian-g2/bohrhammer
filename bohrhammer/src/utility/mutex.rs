use anyhow::{anyhow, Error};

pub trait LockResultExt<T> {
    fn bail_poisoned(self) -> Result<T, Error>;
}

impl <T> LockResultExt<T> for std::sync::LockResult<T> {
    fn bail_poisoned(self) -> Result<T, Error> {
        match self {
            Ok(guard) => Ok(guard),
            Err(_) => {
                Err(anyhow!("Mutex poisoned"))
            }
        }
    }
}