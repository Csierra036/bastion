//! Encrypted vault for private keys.
//!
//! - Each .pem is stored encrypted (XChaCha20-Poly1305) in `<data>/keys/<id>.key`.
//! - The master key (32 bytes) lives in the system keyring:
//!   Credential Manager on Windows, Secret Service on Linux.
//!   A master key is used because the Windows Credential Manager does not
//!   accept secrets larger than 2,560 bytes, and an RSA 4096 key exceeds that.
//! - Passphrases and passwords also go into the system keyring.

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

/// Reads a secret from the keyring; `None` if it does not exist.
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
            Ok(_) => return Err(AppError::msg("The vault master key is corrupted")),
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

    /// Imports a .pem file: validates it, encrypts it and returns its public details.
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
                AppError::msg("The key is protected: enter its passphrase")
            }
            other => other.into(),
        })?;

        let cipher = self.cipher()?;
        let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
        let sealed = cipher
            .encrypt(&nonce, pem.as_bytes())
            .map_err(|_| AppError::msg("Could not encrypt the key"))?;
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

    /// Decrypts a key to use it when connecting. It never leaves Rust.
    pub fn load(&self, id: &str, passphrase: Option<&str>) -> AppResult<PrivateKey> {
        let raw = fs::read(self.file(id))
            .map_err(|_| AppError::msg("The key is no longer in the vault"))?;
        if raw.len() <= NONCE_LEN {
            return Err(AppError::msg("Corrupted key file"));
        }
        let (nonce, sealed) = raw.split_at(NONCE_LEN);
        let pem = self
            .cipher()?
            .decrypt(XNonce::from_slice(nonce), sealed)
            .map_err(|_| AppError::msg("Could not decrypt the key"))?;
        let pem = String::from_utf8(pem).map_err(|_| AppError::msg("Invalid key"))?;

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

// Test against the real system keyring:
//   BASTION_TEST_DIR=/path/to/keys cargo test vault -- --ignored
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore]
    fn import_encrypt_and_load() {
        let keys = PathBuf::from(std::env::var("BASTION_TEST_DIR").unwrap());
        let data = std::env::temp_dir().join("bastion-vault-test");
        let _ = fs::remove_dir_all(&data);
        let v = Vault::new(data.clone()).unwrap();

        // AWS .pem without a passphrase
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
            "the key was left unencrypted"
        );
        let original =
            decode_secret_key(&fs::read_to_string(keys.join("aws.pem")).unwrap(), None).unwrap();
        assert_eq!(
            v.load("k1", None).unwrap().public_key(),
            original.public_key()
        );

        // Protected key: without a passphrase it fails with a clear message;
        // remembered in the keyring, it works
        let path = keys.join("protected");
        let err = v
            .import("k2", "p", path.to_str().unwrap(), None, false)
            .unwrap_err();
        assert!(err.to_string().contains("passphrase"));
        v.import(
            "k2",
            "p",
            path.to_str().unwrap(),
            Some("secret passphrase"),
            true,
        )
        .unwrap();
        assert!(
            v.load("k2", None).is_ok(),
            "did not use the saved passphrase"
        );

        // Passphrase not remembered: it is asked for when connecting
        v.import(
            "k3",
            "p",
            path.to_str().unwrap(),
            Some("secret passphrase"),
            false,
        )
        .unwrap();
        assert_eq!(
            v.load("k3", None).unwrap_err().to_string(),
            "PASSPHRASE_REQUIRED"
        );
        assert!(v.load("k3", Some("secret passphrase")).is_ok());

        // Server passwords
        v.set_server_password("s1", "hello").unwrap();
        assert_eq!(v.server_password("s1").unwrap().as_deref(), Some("hello"));
        v.delete_server_password("s1").unwrap();
        assert_eq!(v.server_password("s1").unwrap(), None);

        for k in ["k1", "k2", "k3"] {
            v.delete(k).unwrap();
        }
        assert!(!data.join("keys/k1.key").exists());
    }
}
