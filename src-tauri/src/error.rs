use serde::{Serialize, Serializer};

/// The app's single error type. Sent to the UI as readable text.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("{0}")]
    Msg(String),
    #[error("File error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Corrupted data: {0}")]
    Json(#[from] serde_json::Error),
    #[error("SSH: {0}")]
    Ssh(#[from] russh::Error),
    #[error("Key: {0}")]
    Key(#[from] russh::keys::Error),
    #[error("{0}")]
    Keyring(String),
}

impl From<keyring::Error> for AppError {
    fn from(e: keyring::Error) -> Self {
        match e {
            keyring::Error::NoStorageAccess(_) | keyring::Error::NoDefaultStore => {
                AppError::Keyring(
                    "Could not open the system keyring. On Linux, check that GNOME Keyring \
                 or KWallet is installed and unlocked."
                        .into(),
                )
            }
            other => AppError::Keyring(format!("System keyring: {other}")),
        }
    }
}

impl AppError {
    pub fn msg(text: impl Into<String>) -> Self {
        AppError::Msg(text.into())
    }
}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;
