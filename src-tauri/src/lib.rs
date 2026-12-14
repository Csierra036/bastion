//! Bastión: núcleo de la aplicación. Todo corre en local; la interfaz llama a
//! estas funciones con `invoke` (comunicación interna, sin red ni puertos).

mod error;
mod fonts;
mod ssh;
mod store;
mod vault;

use std::path::PathBuf;
use std::sync::Mutex;

use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{Manager, State};

use error::{AppError, AppResult};
use fonts::FontInfo;
use ssh::{Cmd, ConnectPlan, Sessions, SshEvent, Target};
use store::{Auth, Data, Group, Server, Settings, Store};
use vault::Vault;

struct AppState {
    store: Mutex<Store>,
    vault: Vault,
    sessions: Sessions,
    known_hosts: PathBuf,
}

type S<'a> = State<'a, AppState>;

fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// Ejecuta un cambio sobre los datos, guarda en disco y devuelve el resultado.
fn mutate(state: &S, f: impl FnOnce(&mut Data) -> AppResult<()>) -> AppResult<Data> {
    let mut store = state.store.lock().unwrap();
    f(&mut store.data)?;
    store.save()?;
    Ok(store.data.clone())
}

// ---------- Datos ----------

#[tauri::command]
fn load_data(state: S) -> Data {
    state.store.lock().unwrap().data.clone()
}

#[tauri::command]
fn save_group(state: S, mut group: Group) -> AppResult<Data> {
    if group.name.trim().is_empty() {
        return Err(AppError::msg("El grupo necesita un nombre"));
    }
    if group.id.is_empty() {
        group.id = new_id();
    }
    mutate(&state, |d| {
        match d.groups.iter_mut().find(|g| g.id == group.id) {
            Some(g) => *g = group,
            None => d.groups.push(group),
        }
        Ok(())
    })
}

#[tauri::command]
fn delete_group(state: S, id: String) -> AppResult<Data> {
    mutate(&state, |d| {
        if d.servers.iter().any(|s| s.group_id == id) {
            return Err(AppError::msg(
                "Mueve o borra antes los servidores de este grupo",
            ));
        }
        d.groups.retain(|g| g.id != id);
        Ok(())
    })
}

#[tauri::command]
fn save_server(state: S, mut server: Server, password: Option<String>) -> AppResult<Data> {
    if server.host.trim().is_empty() || server.user.trim().is_empty() {
        return Err(AppError::msg("Host y usuario son obligatorios"));
    }
    if server.id.is_empty() {
        server.id = new_id();
    }
    if server.name.trim().is_empty() {
        server.name = server.host.clone();
    }
    if let (Auth::Password, Some(p)) = (&server.auth, password.as_deref()) {
        if !p.is_empty() {
            state.vault.set_server_password(&server.id, p)?;
        }
    }
    mutate(&state, |d| {
        match d.servers.iter_mut().find(|s| s.id == server.id) {
            Some(s) => *s = server,
            None => d.servers.push(server),
        }
        Ok(())
    })
}

#[tauri::command]
fn delete_server(state: S, id: String) -> AppResult<Data> {
    state.vault.delete_server_password(&id)?;
    mutate(&state, |d| {
        d.servers.retain(|s| s.id != id);
        for s in d
            .servers
            .iter_mut()
            .filter(|s| s.jump_id.as_deref() == Some(&id))
        {
            s.jump_id = None;
        }
        Ok(())
    })
}

#[tauri::command]
fn import_key(
    state: S,
    path: String,
    name: String,
    passphrase: Option<String>,
    remember_passphrase: bool,
) -> AppResult<Data> {
    let id = new_id();
    let pass = passphrase.as_deref().filter(|p| !p.is_empty());
    let meta = state
        .vault
        .import(&id, &name, &path, pass, remember_passphrase)?;
    mutate(&state, |d| {
        d.keys.push(meta);
        Ok(())
    })
}

#[tauri::command]
fn delete_key(state: S, id: String) -> AppResult<Data> {
    {
        let store = state.store.lock().unwrap();
        let used = store
            .data
            .servers
            .iter()
            .any(|s| matches!(&s.auth, Auth::Key { key_id } if *key_id == id));
        if used {
            return Err(AppError::msg("Hay servidores que usan esta clave"));
        }
    }
    state.vault.delete(&id)?;
    mutate(&state, |d| {
        d.keys.retain(|k| k.id != id);
        Ok(())
    })
}

#[tauri::command]
fn save_settings(state: S, settings: Settings) -> AppResult<Data> {
    mutate(&state, |d| {
        d.settings = settings;
        Ok(())
    })
}

#[tauri::command]
async fn list_fonts() -> Vec<FontInfo> {
    tauri::async_runtime::spawn_blocking(fonts::system_fonts)
        .await
        .unwrap_or_default()
}

// ---------- SSH ----------

fn resolve(
    vault: &Vault,
    server: Server,
    passphrase: Option<String>,
    password: Option<String>,
    is_jump: bool,
) -> AppResult<Target> {
    let name = server.name.clone();
    let jump_err = |e: AppError| match (is_jump, e.to_string().as_str()) {
        (true, "PASSPHRASE_REQUIRED") => AppError::msg(format!(
            "El host de salto {name} necesita una frase de paso guardada"
        )),
        (true, "PASSWORD_REQUIRED") => AppError::msg(format!(
            "El host de salto {name} necesita una contraseña guardada"
        )),
        _ => e,
    };
    let (key, password) = match &server.auth {
        Auth::Key { key_id } => (
            Some(
                vault
                    .load(key_id, passphrase.as_deref())
                    .map_err(jump_err)?,
            ),
            None,
        ),
        Auth::Password => {
            let pass = match password.filter(|p| !p.is_empty()) {
                Some(p) => p,
                None => vault
                    .server_password(&server.id)?
                    .ok_or_else(|| jump_err(AppError::msg("PASSWORD_REQUIRED")))?,
            };
            (None, Some(pass))
        }
        Auth::Agent => (None, None),
    };
    Ok(Target {
        server,
        key,
        password,
    })
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn ssh_connect(
    state: S,
    server_id: String,
    cols: u32,
    rows: u32,
    passphrase: Option<String>,
    password: Option<String>,
    on_data: Channel<InvokeResponseBody>,
    on_event: Channel<SshEvent>,
) -> AppResult<String> {
    let (server, jump) = {
        let store = state.store.lock().unwrap();
        let server = store
            .server(&server_id)
            .cloned()
            .ok_or_else(|| AppError::msg("El servidor ya no existe"))?;
        let jump = match &server.jump_id {
            Some(j) => Some(
                store
                    .server(j)
                    .cloned()
                    .ok_or_else(|| AppError::msg("El host de salto ya no existe"))?,
            ),
            None => None,
        };
        (server, jump)
    };
    let target = resolve(&state.vault, server, passphrase, password, false)?;
    let jump = jump
        .map(|j| resolve(&state.vault, j, None, None, true))
        .transpose()?;

    let id = new_id();
    ssh::spawn(
        state.sessions.clone(),
        id.clone(),
        ConnectPlan {
            target,
            jump,
            known_hosts: state.known_hosts.clone(),
        },
        cols,
        rows,
        on_data,
        on_event,
    );
    Ok(id)
}

#[tauri::command]
fn ssh_write(state: S, session_id: String, data: String) -> AppResult<()> {
    state
        .sessions
        .send(&session_id, Cmd::Data(data.into_bytes()))
}

#[tauri::command]
fn ssh_resize(state: S, session_id: String, cols: u32, rows: u32) -> AppResult<()> {
    state.sessions.send(&session_id, Cmd::Resize(cols, rows))
}

#[tauri::command]
fn ssh_close(state: S, session_id: String) -> AppResult<()> {
    // Si ya estaba cerrada no es un error.
    let _ = state.sessions.send(&session_id, Cmd::Close);
    Ok(())
}

#[tauri::command]
fn ssh_trust_host(state: S, session_id: String, accept: bool) {
    state.sessions.answer_host(&session_id, accept);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let config_dir = app.path().app_config_dir()?;
            let data_dir = app.path().app_data_dir()?;
            app.manage(AppState {
                store: Mutex::new(Store::open(config_dir)?),
                vault: Vault::new(data_dir.clone())?,
                sessions: Sessions::default(),
                known_hosts: data_dir.join("known_hosts"),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            load_data,
            save_group,
            delete_group,
            save_server,
            delete_server,
            import_key,
            delete_key,
            save_settings,
            list_fonts,
            ssh_connect,
            ssh_write,
            ssh_resize,
            ssh_close,
            ssh_trust_host
        ])
        .run(tauri::generate_context!())
        .expect("no se pudo iniciar Bastión");
}
