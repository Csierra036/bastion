//! App data (groups, servers, keys and settings) stored in a local JSON file.
//! Private keys are NOT here: see `vault.rs`.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::error::AppResult;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub id: String,
    pub name: String,
    /// Group label color, e.g. "#F59E0B".
    pub color: String,
}

/// How a server authenticates.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Auth {
    /// .pem file imported into the encrypted vault.
    Key { key_id: String },
    /// Password stored in the system keyring (or asked for when connecting).
    Password,
    /// ssh-agent (Linux) or the Windows OpenSSH agent.
    Agent,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Server {
    pub id: String,
    pub name: String,
    pub group_id: String,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub auth: Auth,
    /// Intermediate server (bastion) to jump through, if any.
    #[serde(default)]
    pub jump_id: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub keepalive_secs: Option<u64>,
}

/// Public details of an imported key (never its contents).
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct KeyMeta {
    pub id: String,
    pub name: String,
    pub algorithm: String,
    pub fingerprint: String,
    pub encrypted: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub ui_font: String,
    pub mono_font: String,
    pub ui_size: u32,
    pub mono_size: u32,
    pub line_height: f32,
    pub font_weight: u32,
    pub ligatures: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            ui_font: "Inter".into(),
            mono_font: "JetBrains Mono".into(),
            ui_size: 13,
            mono_size: 13,
            line_height: 1.2,
            font_weight: 400,
            ligatures: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Data {
    pub groups: Vec<Group>,
    pub servers: Vec<Server>,
    pub keys: Vec<KeyMeta>,
    pub settings: Settings,
}

impl Default for Data {
    fn default() -> Self {
        Self {
            groups: vec![Group {
                id: "general".into(),
                name: "General".into(),
                color: "#5EEAD4".into(),
            }],
            servers: vec![],
            keys: vec![],
            settings: Settings::default(),
        }
    }
}

pub struct Store {
    path: PathBuf,
    pub data: Data,
}

impl Store {
    pub fn open(dir: PathBuf) -> AppResult<Self> {
        fs::create_dir_all(&dir)?;
        let path = dir.join("bastion.json");
        let data = match fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Data::default(),
            Err(e) => return Err(e.into()),
        };
        Ok(Self { path, data })
    }

    /// Saves atomically: writes a temporary file and renames it.
    pub fn save(&self) -> AppResult<()> {
        let tmp = self.path.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(&self.data)?)?;
        fs::rename(&tmp, &self.path)?;
        Ok(())
    }

    pub fn server(&self, id: &str) -> Option<&Server> {
        self.data.servers.iter().find(|s| s.id == id)
    }
}
