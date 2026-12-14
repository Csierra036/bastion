//! Sesiones SSH. Cada pestaña de la interfaz es una sesión que corre en su
//! propia tarea asíncrona. La interfaz manda teclas y cambios de tamaño por
//! comandos; Rust devuelve la salida del servidor por un `Channel` de Tauri
//! (bytes sin convertir, directo a xterm.js) y los avisos por otro.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use russh::client::{self, Handle};
use russh::keys::agent::client::AgentClient;
use russh::keys::known_hosts::{check_known_hosts_path, learn_known_hosts_path};
use russh::keys::{HashAlg, PrivateKey, PrivateKeyWithHashAlg, PublicKeyOrCertificate};
use russh::{ChannelMsg, Disconnect};
use serde::Serialize;
use tauri::ipc::{Channel, InvokeResponseBody};
use tokio::sync::{mpsc, oneshot};

use crate::error::{AppError, AppResult};
use crate::store::{Auth, Server};

pub enum Cmd {
    Data(Vec<u8>),
    Resize(u32, u32),
    Close,
}

/// Avisos que recibe la pestaña.
#[derive(Serialize, Clone)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum SshEvent {
    Status {
        message: String,
    },
    /// Servidor desconocido: la interfaz pregunta si se confía en su huella.
    HostKeyUnknown {
        host: String,
        fingerprint: String,
    },
    Connected,
    Closed {
        reason: Option<String>,
    },
    Error {
        message: String,
    },
}

#[derive(Default)]
struct Inner {
    cmds: HashMap<String, mpsc::UnboundedSender<Cmd>>,
    host_prompts: HashMap<String, oneshot::Sender<bool>>,
}

/// Registro de sesiones abiertas, compartido entre comandos y tareas.
#[derive(Default, Clone)]
pub struct Sessions {
    inner: Arc<Mutex<Inner>>,
}

impl Sessions {
    pub fn send(&self, id: &str, cmd: Cmd) -> AppResult<()> {
        let inner = self.inner.lock().unwrap();
        let tx = inner
            .cmds
            .get(id)
            .ok_or_else(|| AppError::msg("La sesión ya no existe"))?;
        tx.send(cmd)
            .map_err(|_| AppError::msg("La sesión está cerrada"))
    }

    pub fn answer_host(&self, id: &str, accept: bool) {
        if let Some(tx) = self.inner.lock().unwrap().host_prompts.remove(id) {
            let _ = tx.send(accept);
        }
    }

    fn register(&self, id: &str, tx: mpsc::UnboundedSender<Cmd>) {
        self.inner.lock().unwrap().cmds.insert(id.into(), tx);
    }

    fn unregister(&self, id: &str) {
        let mut inner = self.inner.lock().unwrap();
        inner.cmds.remove(id);
        inner.host_prompts.remove(id);
    }
}

/// Un servidor con su secreto ya preparado.
pub struct Target {
    pub server: Server,
    pub key: Option<PrivateKey>,
    pub password: Option<String>,
}

pub struct ConnectPlan {
    pub target: Target,
    pub jump: Option<Target>,
    pub known_hosts: PathBuf,
}

struct Client {
    session_id: String,
    host: String,
    port: u16,
    known_hosts: PathBuf,
    events: Channel<SshEvent>,
    sessions: Sessions,
}

impl client::Handler for Client {
    type Error = AppError;

    /// Verifica la huella del servidor contra el known_hosts propio de Bastión.
    async fn check_server_key(
        &mut self,
        key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        let pk = match key {
            PublicKeyOrCertificate::PublicKey { key, .. } => key,
            PublicKeyOrCertificate::Certificate(_) => {
                return Err(AppError::msg(
                    "Los certificados de host aún no están soportados",
                ))
            }
        };
        match check_known_hosts_path(&self.host, self.port, pk, &self.known_hosts) {
            Ok(true) => Ok(true),
            Ok(false) => {
                let (tx, rx) = oneshot::channel();
                self.sessions
                    .inner
                    .lock()
                    .unwrap()
                    .host_prompts
                    .insert(self.session_id.clone(), tx);
                let _ = self.events.send(SshEvent::HostKeyUnknown {
                    host: format!("{}:{}", self.host, self.port),
                    fingerprint: pk.fingerprint(HashAlg::Sha256).to_string(),
                });
                let accept = rx.await.unwrap_or(false);
                if accept {
                    learn_known_hosts_path(&self.host, self.port, pk, &self.known_hosts)?;
                }
                Ok(accept)
            }
            Err(russh::keys::Error::KeyChanged { line }) => Err(AppError::msg(format!(
                "¡La huella de {} ha cambiado! Puede ser un ataque o una reinstalación del servidor. \
                 Conexión bloqueada (línea {line} del known_hosts de Bastión).",
                self.host
            ))),
            Err(e) => Err(e.into()),
        }
    }
}

/// Lanza la sesión en segundo plano. Devuelve enseguida.
pub fn spawn(
    sessions: Sessions,
    id: String,
    plan: ConnectPlan,
    cols: u32,
    rows: u32,
    data: Channel<InvokeResponseBody>,
    events: Channel<SshEvent>,
) {
    let (tx, rx) = mpsc::unbounded_channel();
    sessions.register(&id, tx);
    tauri::async_runtime::spawn(async move {
        let result = run(&sessions, &id, plan, cols, rows, rx, &data, &events).await;
        sessions.unregister(&id);
        let _ = events.send(match result {
            Ok(reason) => SshEvent::Closed { reason },
            Err(e) => SshEvent::Error {
                message: e.to_string(),
            },
        });
    });
}

#[allow(clippy::too_many_arguments)]
async fn run(
    sessions: &Sessions,
    id: &str,
    plan: ConnectPlan,
    cols: u32,
    rows: u32,
    mut rx: mpsc::UnboundedReceiver<Cmd>,
    data: &Channel<InvokeResponseBody>,
    events: &Channel<SshEvent>,
) -> AppResult<Option<String>> {
    let keepalive = plan.target.server.keepalive_secs.unwrap_or(30).max(5);
    let cfg = Arc::new(client::Config {
        keepalive_interval: Some(Duration::from_secs(keepalive)),
        keepalive_max: 3,
        ..Default::default()
    });
    let handler = |t: &Target| Client {
        session_id: id.to_string(),
        host: t.server.host.clone(),
        port: t.server.port,
        known_hosts: plan.known_hosts.clone(),
        events: events.clone(),
        sessions: sessions.clone(),
    };
    let status = |m: String| {
        let _ = events.send(SshEvent::Status { message: m });
    };

    // 1. Host de salto (opcional)
    let jump = match &plan.jump {
        Some(j) => {
            status(format!("Conectando al host de salto {} …", j.server.name));
            let mut h = client::connect(
                cfg.clone(),
                (j.server.host.as_str(), j.server.port),
                handler(j),
            )
            .await?;
            authenticate(&mut h, j).await?;
            Some(h)
        }
        None => None,
    };

    // 2. Servidor destino, directo o a través del salto
    let t = &plan.target;
    status(format!(
        "Conectando a {}:{} …",
        t.server.host, t.server.port
    ));
    let mut h = match &jump {
        None => client::connect(cfg, (t.server.host.as_str(), t.server.port), handler(t)).await?,
        Some(j) => {
            let tunnel = j
                .channel_open_direct_tcpip(
                    t.server.host.clone(),
                    t.server.port as u32,
                    "127.0.0.1",
                    0,
                )
                .await?;
            client::connect_stream(cfg, tunnel.into_stream(), handler(t)).await?
        }
    };
    authenticate(&mut h, t).await?;

    // 3. Terminal interactivo
    let mut channel = h.channel_open_session().await?;
    channel
        .request_pty(false, "xterm-256color", cols, rows, 0, 0, &[])
        .await?;
    channel.request_shell(false).await?;
    let _ = events.send(SshEvent::Connected);

    let mut reason = None;
    loop {
        tokio::select! {
            cmd = rx.recv() => match cmd {
                Some(Cmd::Data(bytes)) => channel.data(&bytes[..]).await?,
                Some(Cmd::Resize(c, r)) => channel.window_change(c, r, 0, 0).await?,
                Some(Cmd::Close) | None => break,
            },
            msg = channel.wait() => match msg {
                Some(ChannelMsg::Data { data: d }) | Some(ChannelMsg::ExtendedData { data: d, .. }) => {
                    if data.send(InvokeResponseBody::Raw(d.to_vec())).is_err() {
                        break; // la ventana se cerró
                    }
                }
                Some(ChannelMsg::ExitStatus { exit_status }) => {
                    reason = Some(format!("La sesión terminó (código {exit_status})"));
                }
                Some(ChannelMsg::Eof) | Some(ChannelMsg::Close) | None => break,
                _ => {}
            },
        }
    }

    let _ = h.disconnect(Disconnect::ByApplication, "", "es").await;
    if let Some(j) = jump {
        let _ = j.disconnect(Disconnect::ByApplication, "", "es").await;
    }
    Ok(reason)
}

async fn authenticate(h: &mut Handle<Client>, t: &Target) -> AppResult<()> {
    let user = t.server.user.clone();
    let ok = match &t.server.auth {
        Auth::Key { .. } => {
            let key = t
                .key
                .clone()
                .ok_or_else(|| AppError::msg("Falta la clave"))?;
            let hash = h.best_supported_rsa_hash().await?.flatten();
            h.authenticate_publickey(
                user.clone(),
                PrivateKeyWithHashAlg::new(Arc::new(key), hash),
            )
            .await?
            .success()
        }
        Auth::Password => {
            let pass = t
                .password
                .clone()
                .ok_or_else(|| AppError::msg("PASSWORD_REQUIRED"))?;
            h.authenticate_password(user.clone(), pass).await?.success()
        }
        Auth::Agent => agent_auth(h, &user).await?,
    };
    if ok {
        Ok(())
    } else {
        Err(AppError::msg(format!(
            "{} rechazó la autenticación de {user}",
            t.server.name
        )))
    }
}

#[cfg(unix)]
async fn agent() -> AppResult<AgentClient<tokio::net::UnixStream>> {
    AgentClient::connect_env()
        .await
        .map_err(|e| AppError::msg(format!("No se encontró ssh-agent ({e})")))
}

#[cfg(windows)]
async fn agent() -> AppResult<AgentClient<tokio::net::windows::named_pipe::NamedPipeClient>> {
    AgentClient::connect_named_pipe(r"\\.\pipe\openssh-ssh-agent")
        .await
        .map_err(|e| AppError::msg(format!("No se encontró el agente OpenSSH de Windows ({e})")))
}

async fn agent_auth(h: &mut Handle<Client>, user: &str) -> AppResult<bool> {
    let mut agent = agent().await?;
    let identities = agent.request_identities().await?;
    if identities.is_empty() {
        return Err(AppError::msg("El agente SSH no tiene claves cargadas"));
    }
    let hash = h.best_supported_rsa_hash().await?.flatten();
    for identity in identities {
        let pk = identity.public_key().into_owned();
        match h
            .authenticate_publickey_with(user, pk, hash, &mut agent)
            .await
        {
            Ok(r) if r.success() => return Ok(true),
            Ok(_) => continue,
            Err(e) => return Err(AppError::msg(format!("El agente no pudo firmar: {e:?}"))),
        }
    }
    Ok(false)
}

// Pruebas contra un servidor SSH real. `scripts/test-sshd.sh` lo prepara y
// `scripts/test-integration.sh` las ejecuta (ver README, sección Pruebas).
// Variables: BASTION_TEST_DIR (claves), BASTION_TEST_USER, BASTION_TEST_PASSWORD.
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex as StdMutex;
    use std::time::Instant;

    fn dir() -> PathBuf {
        PathBuf::from(std::env::var("BASTION_TEST_DIR").expect("define BASTION_TEST_DIR"))
    }

    fn test_user() -> String {
        std::env::var("BASTION_TEST_USER").unwrap_or_else(|_| "tester".into())
    }

    fn test_password() -> String {
        std::env::var("BASTION_TEST_PASSWORD").unwrap_or_else(|_| "Clave-de-prueba-1".into())
    }

    fn server(id: &str, auth: Auth, jump: Option<&str>) -> Server {
        Server {
            id: id.into(),
            name: id.into(),
            group_id: "general".into(),
            host: "127.0.0.1".into(),
            port: 2222,
            user: test_user(),
            auth,
            jump_id: jump.map(Into::into),
            tags: vec![],
            keepalive_secs: None,
        }
    }

    fn key(file: &str, pass: Option<&str>) -> PrivateKey {
        let pem = std::fs::read_to_string(dir().join(file)).unwrap();
        russh::keys::decode_secret_key(&pem, pass).unwrap()
    }

    fn key_target(id: &str, file: &str, pass: Option<&str>) -> Target {
        Target {
            server: server(
                id,
                Auth::Key {
                    key_id: file.into(),
                },
                None,
            ),
            key: Some(key(file, pass)),
            password: None,
        }
    }

    struct Run {
        output: String,
        events: Vec<String>,
    }

    /// Conecta, ejecuta `echo` y sale. Acepta la huella si se pregunta.
    fn run_session(plan: ConnectPlan, trust: bool) -> Run {
        tauri::async_runtime::block_on(async move {
            let sessions = Sessions::default();
            let id = "prueba".to_string();
            let out = Arc::new(StdMutex::new(Vec::<u8>::new()));
            let evs = Arc::new(StdMutex::new(Vec::<String>::new()));

            let o = out.clone();
            let data = Channel::new(move |b| {
                if let InvokeResponseBody::Raw(v) = b {
                    o.lock().unwrap().extend(v);
                }
                Ok(())
            });
            let (e, s, i) = (evs.clone(), sessions.clone(), id.clone());
            let events = Channel::new(move |b| {
                if let InvokeResponseBody::Json(j) = b {
                    if j.contains("hostKeyUnknown") {
                        s.answer_host(&i, trust);
                    }
                    e.lock().unwrap().push(j);
                }
                Ok(())
            });

            spawn(sessions.clone(), id.clone(), plan, 100, 30, data, events);

            let wait = |what: &'static str, from_events: bool| {
                let (out, evs) = (out.clone(), evs.clone());
                async move {
                    let t = Instant::now();
                    while t.elapsed() < Duration::from_secs(15) {
                        let found = if from_events {
                            evs.lock().unwrap().iter().any(|e| e.contains(what))
                        } else {
                            String::from_utf8_lossy(&out.lock().unwrap()).contains(what)
                        };
                        if found {
                            return true;
                        }
                        tokio::time::sleep(Duration::from_millis(50)).await;
                    }
                    false
                }
            };

            if wait("\"connected\"", true).await {
                sessions.send(&id, Cmd::Resize(120, 40)).unwrap();
                sessions
                    .send(
                        &id,
                        Cmd::Data(b"stty size; echo BASTION_$((40+2))\n".to_vec()),
                    )
                    .unwrap();
                assert!(
                    wait("BASTION_42", false).await,
                    "no llegó la salida del comando"
                );
                sessions.send(&id, Cmd::Data(b"exit\n".to_vec())).unwrap();
                assert!(wait("\"closed\"", true).await, "la sesión no se cerró");
            } else {
                // Sin conexión: esperar el error final.
                wait("\"error\"", true).await;
            }
            let output = String::from_utf8_lossy(&out.lock().unwrap()).to_string();
            let events = evs.lock().unwrap().clone();
            Run { output, events }
        })
    }

    fn plan(target: Target, jump: Option<Target>, kh: &std::path::Path) -> ConnectPlan {
        ConnectPlan {
            target,
            jump,
            known_hosts: kh.to_path_buf(),
        }
    }

    #[test]
    #[ignore]
    fn clave_ed25519_y_huella_recordada() {
        let kh = dir().join("kh_ed25519");
        let _ = std::fs::remove_file(&kh);
        let r = run_session(plan(key_target("ed", "ed25519", None), None, &kh), true);
        assert!(
            r.events.iter().any(|e| e.contains("hostKeyUnknown")),
            "{:?}",
            r.events
        );
        assert!(r.output.contains("BASTION_42"));
        assert!(
            r.output.contains("40 120"),
            "el cambio de tamaño no llegó: {}",
            r.output
        );
        // Segunda vez: la huella ya está guardada, no se pregunta.
        let r2 = run_session(plan(key_target("ed", "ed25519", None), None, &kh), true);
        assert!(
            !r2.events.iter().any(|e| e.contains("hostKeyUnknown")),
            "{:?}",
            r2.events
        );
        assert!(r2.output.contains("BASTION_42"));
    }

    #[test]
    #[ignore]
    fn pem_rsa_de_aws() {
        let kh = dir().join("kh_rsa");
        let r = run_session(plan(key_target("aws", "aws.pem", None), None, &kh), true);
        assert!(r.output.contains("BASTION_42"), "{:?}", r.events);
    }

    #[test]
    #[ignore]
    fn clave_con_frase_de_paso() {
        let pem = std::fs::read_to_string(dir().join("protegida")).unwrap();
        assert!(matches!(
            russh::keys::decode_secret_key(&pem, None),
            Err(russh::keys::Error::KeyIsEncrypted)
        ));
        let kh = dir().join("kh_prot");
        let r = run_session(
            plan(
                key_target("p", "protegida", Some("frase secreta")),
                None,
                &kh,
            ),
            true,
        );
        assert!(r.output.contains("BASTION_42"), "{:?}", r.events);
    }

    #[test]
    #[ignore]
    fn contrasena() {
        let kh = dir().join("kh_pass");
        let t = Target {
            server: server("pw", Auth::Password, None),
            key: None,
            password: Some(test_password()),
        };
        let r = run_session(plan(t, None, &kh), true);
        assert!(r.output.contains("BASTION_42"), "{:?}", r.events);

        let mal = Target {
            server: server("pw", Auth::Password, None),
            key: None,
            password: Some("incorrecta".into()),
        };
        let r = run_session(plan(mal, None, &kh), true);
        assert!(
            r.events
                .iter()
                .any(|e| e.contains("rechazó la autenticación")),
            "{:?}",
            r.events
        );
    }

    #[test]
    #[ignore]
    fn host_de_salto() {
        let kh = dir().join("kh_jump");
        let jump = key_target("bastion", "ed25519", None);
        let mut target = key_target("interno", "aws.pem", None);
        target.server.jump_id = Some("bastion".into());
        let r = run_session(plan(target, Some(jump), &kh), true);
        assert!(
            r.events.iter().any(|e| e.contains("host de salto")),
            "{:?}",
            r.events
        );
        assert!(r.output.contains("BASTION_42"), "{:?}", r.events);
    }

    #[test]
    #[ignore]
    fn huella_rechazada_o_cambiada() {
        // Rechazada por el usuario
        let kh = dir().join("kh_reject");
        let _ = std::fs::remove_file(&kh);
        let r = run_session(plan(key_target("ed", "ed25519", None), None, &kh), false);
        assert!(
            r.events.iter().any(|e| e.contains("\"error\"")),
            "{:?}",
            r.events
        );
        assert!(!r.output.contains("BASTION_42"));

        // Huella distinta a la guardada: se bloquea sin preguntar
        let kh = dir().join("kh_changed");
        let otra = key("ed25519", None).public_key().to_openssh().unwrap();
        std::fs::write(&kh, format!("[127.0.0.1]:2222 {otra}\n")).unwrap();
        let r = run_session(plan(key_target("ed", "ed25519", None), None, &kh), true);
        assert!(
            r.events.iter().any(|e| e.contains("ha cambiado")),
            "{:?}",
            r.events
        );
        assert!(!r.events.iter().any(|e| e.contains("hostKeyUnknown")));
    }
}
