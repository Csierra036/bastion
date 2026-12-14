use serde::{Serialize, Serializer};

/// Error único de la aplicación. Se envía a la interfaz como texto legible.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("{0}")]
    Msg(String),
    #[error("Error de archivo: {0}")]
    Io(#[from] std::io::Error),
    #[error("Datos dañados: {0}")]
    Json(#[from] serde_json::Error),
    #[error("SSH: {0}")]
    Ssh(#[from] russh::Error),
    #[error("Clave: {0}")]
    Key(#[from] russh::keys::Error),
    #[error("{0}")]
    Keyring(String),
}

impl From<keyring::Error> for AppError {
    fn from(e: keyring::Error) -> Self {
        match e {
            keyring::Error::NoStorageAccess(_) | keyring::Error::NoDefaultStore => AppError::Keyring(
                "No se pudo abrir el llavero del sistema. En Linux, comprueba que GNOME Keyring \
                 o KWallet están instalados y desbloqueados."
                    .into(),
            ),
            other => AppError::Keyring(format!("Llavero del sistema: {other}")),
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
