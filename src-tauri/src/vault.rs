//! Almacén cifrado de claves privadas.
//!
//! - Cada .pem se guarda cifrado (XChaCha20-Poly1305) en `<datos>/keys/<id>.key`.
//! - La llave maestra (32 bytes) vive en el llavero del sistema:
//!   Administrador de credenciales en Windows, Secret Service en Linux.
//!   Se usa una llave maestra porque el Administrador de credenciales de Windows
//!   no admite secretos de más de 2.560 bytes y una clave RSA 4096 los supera.
//! - Las frases de paso y contraseñas también van al llavero del sistema.

use std::fs;
use std::path::PathBuf;

use chacha20poly1305::aead::{Aead, AeadCore, KeyInit, OsRng};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use russh::keys::{decode_secret_key, HashAlg, PrivateKey};

use crate::error::{AppError, AppResult};
use crate::store::KeyMeta;

const SERVICE: &str = "bastion-ssh";
const NONCE_LEN: usize = 24;

pub struct Vault {
    dir: PathBuf,
}

fn entry(name: &str) -> AppResult<keyring::Entry> {
    Ok(keyring::Entry::new(SERVICE, name)?)
}

/// Lee un secreto del llavero; `None` si no existe.
fn get_secret(name: &str) -> AppResult<Option<String>> {
    match entry(name)?.get_password() {
        Ok(v) => Ok(Some(v)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn delete_secret(name: &str) -> AppResult<()> {
    match entry(name)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.into()),
    }
}

impl Vault {
    pub fn new(data_dir: PathBuf) -> AppResult<Self> {
        let dir = data_dir.join("keys");
        fs::create_dir_all(&dir)?;
        Ok(Self { dir })
    }

    fn cipher(&self) -> AppResult<XChaCha20Poly1305> {
        let e = entry("vault-master-key")?;
        let key_bytes = match e.get_secret() {
            Ok(k) if k.len() == 32 => k,
            Ok(_) => return Err(AppError::msg("La llave maestra del almacén está dañada")),
            Err(keyring::Error::NoEntry) => {
                let k = XChaCha20Poly1305::generate_key(&mut OsRng);
                e.set_secret(k.as_slice())?;
                k.to_vec()
            }
            Err(err) => return Err(err.into()),
        };
        Ok(XChaCha20Poly1305::new(Key::from_slice(&key_bytes)))
    }

    fn file(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.key"))
    }

    /// Importa un archivo .pem: lo valida, lo cifra y devuelve sus datos públicos.
    pub fn import(
        &self,
        id: &str,
        name: &str,
        pem_path: &str,
        passphrase: Option<&str>,
        remember_passphrase: bool,
    ) -> AppResult<KeyMeta> {
        let pem = fs::read_to_string(pem_path)?;
        let key = decode_secret_key(&pem, passphrase).map_err(|e| match e {
            russh::keys::Error::KeyIsEncrypted => {
                AppError::msg("La clave está protegida: escribe su frase de paso")
            }
            other => other.into(),
        })?;

        let cipher = self.cipher()?;
        let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
        let sealed = cipher
            .encrypt(&nonce, pem.as_bytes())
            .map_err(|_| AppError::msg("No se pudo cifrar la clave"))?;
        let mut out = nonce.to_vec();
        out.extend_from_slice(&sealed);
        fs::write(self.file(id), out)?;

        let encrypted = passphrase.is_some();
        if let (Some(p), true) = (passphrase, remember_passphrase) {
            entry(&format!("key-pass:{id}"))?.set_password(p)?;
        }

        Ok(KeyMeta {
            id: id.into(),
            name: name.into(),
            algorithm: key.algorithm().to_string(),
            fingerprint: key.public_key().fingerprint(HashAlg::Sha256).to_string(),
            encrypted,
        })
    }

    /// Descifra una clave para usarla al conectar. Nunca sale de Rust.
    pub fn load(&self, id: &str, passphrase: Option<&str>) -> AppResult<PrivateKey> {
        let raw = fs::read(self.file(id))
            .map_err(|_| AppError::msg("La clave ya no está en el almacén"))?;
        if raw.len() <= NONCE_LEN {
            return Err(AppError::msg("Archivo de clave dañado"));
        }
        let (nonce, sealed) = raw.split_at(NONCE_LEN);
        let pem = self
            .cipher()?
            .decrypt(XNonce::from_slice(nonce), sealed)
            .map_err(|_| AppError::msg("No se pudo descifrar la clave"))?;
        let pem = String::from_utf8(pem).map_err(|_| AppError::msg("Clave no válida"))?;

        let saved = get_secret(&format!("key-pass:{id}"))?;
        let pass = passphrase.map(str::to_owned).or(saved);
        decode_secret_key(&pem, pass.as_deref()).map_err(|e| match e {
            russh::keys::Error::KeyIsEncrypted => AppError::msg("PASSPHRASE_REQUIRED"),
            other => other.into(),
        })
    }

    pub fn delete(&self, id: &str) -> AppResult<()> {
        let f = self.file(id);
        if f.exists() {
            fs::remove_file(f)?;
        }
        delete_secret(&format!("key-pass:{id}"))
    }

    pub fn set_server_password(&self, server_id: &str, password: &str) -> AppResult<()> {
        Ok(entry(&format!("server-pass:{server_id}"))?.set_password(password)?)
    }

    pub fn server_password(&self, server_id: &str) -> AppResult<Option<String>> {
        get_secret(&format!("server-pass:{server_id}"))
    }

    pub fn delete_server_password(&self, server_id: &str) -> AppResult<()> {
        delete_secret(&format!("server-pass:{server_id}"))
    }
}

// Prueba con el llavero real del sistema:
//   BASTION_TEST_DIR=/ruta/con/claves cargo test vault -- --ignored
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore]
    fn importar_cifrar_y_recuperar() {
        let keys = PathBuf::from(std::env::var("BASTION_TEST_DIR").unwrap());
        let data = std::env::temp_dir().join("bastion-vault-test");
        let _ = fs::remove_dir_all(&data);
        let v = Vault::new(data.clone()).unwrap();

        // .pem de AWS sin frase de paso
        let meta = v
            .import(
                "k1",
                "aws",
                keys.join("aws.pem").to_str().unwrap(),
                None,
                false,
            )
            .unwrap();
        assert!(meta.fingerprint.starts_with("SHA256:"));
        let on_disk = fs::read(data.join("keys/k1.key")).unwrap();
        assert!(
            !String::from_utf8_lossy(&on_disk).contains("PRIVATE KEY"),
            "la clave quedó sin cifrar"
        );
        let original =
            decode_secret_key(&fs::read_to_string(keys.join("aws.pem")).unwrap(), None).unwrap();
        assert_eq!(
            v.load("k1", None).unwrap().public_key(),
            original.public_key()
        );

        // Clave protegida: sin frase falla con aviso claro; recordada en el llavero funciona
        let path = keys.join("protegida");
        let err = v
            .import("k2", "p", path.to_str().unwrap(), None, false)
            .unwrap_err();
        assert!(err.to_string().contains("frase de paso"));
        v.import(
            "k2",
            "p",
            path.to_str().unwrap(),
            Some("frase secreta"),
            true,
        )
        .unwrap();
        assert!(v.load("k2", None).is_ok(), "no usó la frase guardada");

        // Sin recordar la frase: se pide al conectar
        v.import(
            "k3",
            "p",
            path.to_str().unwrap(),
            Some("frase secreta"),
            false,
        )
        .unwrap();
        assert_eq!(
            v.load("k3", None).unwrap_err().to_string(),
            "PASSPHRASE_REQUIRED"
        );
        assert!(v.load("k3", Some("frase secreta")).is_ok());

        // Contraseñas de servidor
        v.set_server_password("s1", "hola").unwrap();
        assert_eq!(v.server_password("s1").unwrap().as_deref(), Some("hola"));
        v.delete_server_password("s1").unwrap();
        assert_eq!(v.server_password("s1").unwrap(), None);

        for k in ["k1", "k2", "k3"] {
            v.delete(k).unwrap();
        }
        assert!(!data.join("keys/k1.key").exists());
    }
}
