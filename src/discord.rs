use std::{
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::Path,
    time::Duration,
};

use serde_json::{Value, json};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::windows::named_pipe::{ClientOptions, NamedPipeClient},
    sync::mpsc,
    time::{sleep, timeout},
};
use windows::Win32::{
    Foundation::HANDLE,
    Storage::FileSystem::SECURITY_IDENTIFICATION,
    System::{
        Pipes::GetNamedPipeServerProcessId,
        Threading::{
            OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        },
    },
};
use windows::core::PWSTR;

use crate::{
    discord_auth::{self, AuthError, CLIENT_ID, Pkce, Tokens},
    discord_voice::{CHANNEL_EVENT, CONNECTION_EVENT, Observation, Voice},
};

const HANDSHAKE: u32 = 0;
const FRAME: u32 = 1;
const CLOSE: u32 = 2;
const PING: u32 = 3;
const PONG: u32 = 4;
const MAX_PAYLOAD: usize = 256 * 1024;
const COMMAND_TIMEOUT: Duration = Duration::from_secs(8);
const CONSENT_TIMEOUT: Duration = Duration::from_secs(90);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Presence {
    #[default]
    Unlinked,
    Authorizing,
    Connecting,
    Offline,
    Outside,
    VoiceConnecting,
    InVoice,
    ConsentRequired,
    CredentialError,
    ProtocolError,
}

impl From<Voice> for Presence {
    fn from(voice: Voice) -> Self {
        match voice {
            Voice::Outside => Self::Outside,
            Voice::Joining => Self::VoiceConnecting,
            Voice::In => Self::InVoice,
        }
    }
}

#[derive(Clone, Copy)]
pub enum Command {
    Connect,
    Forget,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Failure {
    Offline,
    Protocol,
    Consent,
    Credentials,
    Network,
}

impl From<AuthError> for Failure {
    fn from(error: AuthError) -> Self {
        match error {
            AuthError::Network => Self::Network,
            AuthError::Consent => Self::Consent,
            AuthError::Storage => Self::Credentials,
            AuthError::Failed => Self::Protocol,
        }
    }
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        if error.kind() == io::ErrorKind::InvalidData {
            Self::Protocol
        } else {
            Self::Offline
        }
    }
}

pub async fn supervise(mut commands: mpsc::Receiver<Command>, events: mpsc::Sender<Presence>) {
    let (mut tokens, initial) = match Tokens::load() {
        Ok(tokens) => (tokens, Presence::Unlinked),
        Err(_) => (None, Presence::CredentialError),
    };
    let mut authorize = false;
    let mut delay = Duration::ZERO;
    let _ = events.send(initial).await;
    loop {
        enum Next {
            Command(Option<Command>),
            Disconnected(Failure, bool),
        }
        let next = if authorize || tokens.is_some() {
            tokio::select! {
                command = commands.recv() => Next::Command(command),
                result = async {
                    if !delay.is_zero() { sleep(delay).await; }
                    let mut synchronized = false;
                    let failure = session(&mut tokens, authorize, &events, &mut synchronized).await
                        .err().unwrap_or(Failure::Offline);
                    (failure, synchronized)
                } => Next::Disconnected(result.0, result.1)
            }
        } else {
            Next::Command(commands.recv().await)
        };

        match next {
            Next::Command(None) => break,
            Next::Command(Some(Command::Connect)) => {
                authorize = tokens.is_none();
                delay = Duration::ZERO;
            }
            Next::Command(Some(Command::Forget)) => {
                authorize = false;
                tokens = None;
                let state = match Tokens::forget() {
                    Ok(()) => Presence::Unlinked,
                    Err(_) => Presence::CredentialError,
                };
                let _ = events.send(state).await;
            }
            Next::Disconnected(error, synchronized) => {
                if synchronized {
                    delay = Duration::ZERO;
                }
                let state = match error {
                    Failure::Offline | Failure::Network => Presence::Offline,
                    Failure::Protocol => Presence::ProtocolError,
                    Failure::Credentials => Presence::CredentialError,
                    Failure::Consent => Presence::ConsentRequired,
                };
                authorize = false;
                if matches!(
                    error,
                    Failure::Consent | Failure::Credentials | Failure::Protocol
                ) {
                    // Stop retrying an authorization or protocol failure automatically. The
                    // user may retry or forget the local grant from the Passage.
                    let _ = events.send(state).await;
                    match commands.recv().await {
                        None => return,
                        Some(Command::Connect) => {
                            authorize = error == Failure::Consent || tokens.is_none();
                            if authorize {
                                tokens = None;
                            }
                            delay = Duration::ZERO;
                        }
                        Some(Command::Forget) => {
                            tokens = None;
                            let state = match Tokens::forget() {
                                Ok(()) => Presence::Unlinked,
                                Err(_) => Presence::CredentialError,
                            };
                            let _ = events.send(state).await;
                        }
                    }
                } else {
                    let _ = events.send(state).await;
                    delay = (delay * 2).clamp(Duration::from_secs(2), Duration::from_secs(30));
                }
            }
        }
    }
}

async fn session(
    tokens: &mut Option<Tokens>,
    authorize: bool,
    events: &mpsc::Sender<Presence>,
    synchronized: &mut bool,
) -> Result<(), Failure> {
    let mut rpc = Rpc::new(open_discord()?);
    events
        .send(if authorize {
            Presence::Authorizing
        } else {
            Presence::Connecting
        })
        .await
        .map_err(|_| Failure::Offline)?;
    rpc.handshake().await?;

    if authorize {
        let pkce = Pkce::new()?;
        let data = rpc
            .command(
                "AUTHORIZE",
                None,
                json!({
                    "client_id": CLIENT_ID, "scopes": ["rpc", "rpc.voice.read"],
                    "code_challenge": pkce.challenge, "code_challenge_method": "S256",
                }),
                CONSENT_TIMEOUT,
            )
            .await
            .map_err(|error| {
                if error == Failure::Consent || error == Failure::Protocol {
                    Failure::Consent
                } else {
                    error
                }
            })?;
        let code = data
            .get("code")
            .and_then(Value::as_str)
            .filter(|code| !code.is_empty() && code.len() <= 2048)
            .ok_or(Failure::Consent)?
            .to_owned();
        let grant = pkce.exchange(code).await?;
        grant.save()?;
        *tokens = Some(grant);
    }

    let grant = tokens.as_mut().ok_or(Failure::Consent)?;
    if grant.needs_refresh() {
        let refreshed = discord_auth::refresh(&grant.refresh).await?;
        refreshed.save()?;
        *grant = refreshed;
    }
    if let Err(error) = rpc.authenticate(&grant.access).await {
        if error != Failure::Consent {
            return Err(error);
        }
        let refreshed = discord_auth::refresh(&grant.refresh).await?;
        refreshed.save()?;
        *grant = refreshed;
        rpc.authenticate(&grant.access).await?;
    }
    let initial = Presence::from(rpc.subscribe_and_snapshot().await?);
    events.send(initial).await.map_err(|_| Failure::Offline)?;
    *synchronized = true;

    let mut last = initial;
    loop {
        let packet = rpc.next_json().await?;
        if let Some(presence) = rpc.observation.dispatch(&packet).map(Presence::from)
            && presence != last
        {
            events.send(presence).await.map_err(|_| Failure::Offline)?;
            last = presence;
        }
    }
}

struct Rpc<T> {
    pipe: T,
    nonce: u64,
    observation: Observation,
}

impl<T: AsyncRead + AsyncWrite + Unpin> Rpc<T> {
    fn new(pipe: T) -> Self {
        Self {
            pipe,
            nonce: 0,
            observation: Observation::default(),
        }
    }

    async fn handshake(&mut self) -> Result<(), Failure> {
        let payload = json!({"v":1, "client_id":CLIENT_ID});
        timeout(COMMAND_TIMEOUT, async {
            write_frame(
                &mut self.pipe,
                HANDSHAKE,
                &serde_json::to_vec(&payload).map_err(|_| Failure::Protocol)?,
            )
            .await?;
            let reply = self.next_json().await?;
            if reply.get("cmd").and_then(Value::as_str) != Some("DISPATCH")
                || reply.get("evt").and_then(Value::as_str) != Some("READY")
            {
                return Err(Failure::Protocol);
            }
            Ok(())
        })
        .await
        .map_err(|_| Failure::Offline)?
    }

    async fn subscribe_and_snapshot(&mut self) -> Result<Voice, Failure> {
        for event in [CHANNEL_EVENT, CONNECTION_EVENT] {
            let acknowledgement = self
                .command("SUBSCRIBE", Some(event), json!({}), COMMAND_TIMEOUT)
                .await?;
            if acknowledgement.get("evt").and_then(Value::as_str) != Some(event) {
                return Err(Failure::Protocol);
            }
        }
        let initial = self
            .command(
                "GET_SELECTED_VOICE_CHANNEL",
                None,
                json!({}),
                COMMAND_TIMEOUT,
            )
            .await?;
        self.observation.initial(&initial).ok_or(Failure::Protocol)
    }

    async fn authenticate(&mut self, access: &str) -> Result<(), Failure> {
        let reply = self
            .command(
                "AUTHENTICATE",
                None,
                json!({ "access_token": access }),
                COMMAND_TIMEOUT,
            )
            .await?;
        let scopes = reply
            .get("scopes")
            .and_then(Value::as_array)
            .ok_or(Failure::Consent)?;
        if !["rpc", "rpc.voice.read"]
            .into_iter()
            .all(|required| scopes.iter().any(|scope| scope == required))
        {
            return Err(Failure::Consent);
        }
        Ok(())
    }

    async fn command(
        &mut self,
        command: &str,
        event: Option<&str>,
        args: Value,
        deadline: Duration,
    ) -> Result<Value, Failure> {
        self.nonce += 1;
        let nonce = self.nonce.to_string();
        let mut request = json!({ "cmd": command, "args": args, "nonce": nonce });
        if let Some(event) = event {
            request["evt"] = Value::String(event.to_owned());
        }
        let payload = serde_json::to_vec(&request).map_err(|_| Failure::Protocol)?;
        timeout(deadline, async {
            write_frame(&mut self.pipe, FRAME, &payload).await?;
            loop {
                let mut reply = self.next_json().await?;
                if reply.get("nonce").and_then(Value::as_str) == Some(nonce.as_str()) {
                    if reply.get("evt").and_then(Value::as_str) == Some("ERROR") {
                        return Err(
                            if matches!(command, "AUTHORIZE" | "AUTHENTICATE" | "SUBSCRIBE") {
                                Failure::Consent
                            } else {
                                Failure::Protocol
                            },
                        );
                    }
                    if reply.get("cmd").and_then(Value::as_str) != Some(command) {
                        return Err(Failure::Protocol);
                    }
                    return reply
                        .as_object_mut()
                        .and_then(|reply| reply.remove("data"))
                        .ok_or(Failure::Protocol);
                }
                self.observation.dispatch(&reply);
            }
        })
        .await
        .map_err(|_| {
            if command == "AUTHORIZE" {
                Failure::Consent
            } else {
                Failure::Offline
            }
        })?
    }

    async fn next_json(&mut self) -> Result<Value, Failure> {
        loop {
            let (opcode, payload) = read_frame(&mut self.pipe).await?;
            match opcode {
                FRAME => return serde_json::from_slice(&payload).map_err(|_| Failure::Protocol),
                CLOSE => {
                    let error = serde_json::from_slice::<Value>(&payload).ok();
                    return Err(
                        match error
                            .as_ref()
                            .and_then(|error| error.get("code"))
                            .and_then(Value::as_i64)
                        {
                            Some(4001..=4004) => Failure::Protocol,
                            Some(4006 | 4008) => Failure::Consent,
                            _ => Failure::Offline,
                        },
                    );
                }
                PING => write_frame(&mut self.pipe, PONG, &payload).await?,
                PONG => {}
                _ => return Err(Failure::Protocol),
            }
        }
    }
}

async fn read_frame(pipe: &mut (impl AsyncRead + Unpin)) -> io::Result<(u32, Vec<u8>)> {
    let opcode = pipe.read_u32_le().await?;
    let length = pipe.read_u32_le().await? as usize;
    if length > MAX_PAYLOAD {
        return Err(io::Error::from(io::ErrorKind::InvalidData));
    }
    let mut payload = vec![0; length];
    pipe.read_exact(&mut payload).await?;
    Ok((opcode, payload))
}

async fn write_frame(
    pipe: &mut (impl AsyncWrite + Unpin),
    opcode: u32,
    payload: &[u8],
) -> io::Result<()> {
    let mut bytes = Vec::with_capacity(8 + payload.len());
    bytes.extend_from_slice(&opcode.to_le_bytes());
    bytes.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    bytes.extend_from_slice(payload);
    pipe.write_all(&bytes).await
}

fn open_discord() -> Result<NamedPipeClient, Failure> {
    let base = std::env::var_os("LOCALAPPDATA").ok_or(Failure::Offline)?;
    for index in 0..10 {
        let path = format!(r"\\.\pipe\discord-ipc-{index}");
        if let Ok(pipe) = ClientOptions::new()
            .security_qos_flags(SECURITY_IDENTIFICATION.0)
            .open(path)
            && is_discord_server(&pipe, Path::new(&base))
        {
            return Ok(pipe);
        }
    }
    Err(Failure::Offline)
}

fn is_discord_server(pipe: &NamedPipeClient, base: &Path) -> bool {
    let mut pid = 0;
    let handle = HANDLE(pipe.as_raw_handle());
    if unsafe { GetNamedPipeServerProcessId(handle, &mut pid) }.is_err() {
        return false;
    }
    let Ok(process) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) })
    else {
        return false;
    };
    let process = unsafe { OwnedHandle::from_raw_handle(process.0) };
    let mut name = [0u16; 1024];
    let mut length = name.len() as u32;
    if unsafe {
        QueryFullProcessImageNameW(
            HANDLE(process.as_raw_handle()),
            PROCESS_NAME_WIN32,
            PWSTR(name.as_mut_ptr()),
            &mut length,
        )
    }
    .is_err()
    {
        return false;
    }
    let path = String::from_utf16_lossy(&name[..length as usize]);
    allowed_client_path(Path::new(&path), base)
}

fn allowed_client_path(path: &Path, base: &Path) -> bool {
    let Some(app_dir) = path.parent() else {
        return false;
    };
    let Some(product_dir) = app_dir.parent() else {
        return false;
    };
    let Some(local_dir) = product_dir.parent() else {
        return false;
    };
    if !local_dir
        .to_string_lossy()
        .eq_ignore_ascii_case(&base.to_string_lossy())
    {
        return false;
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let folder = product_dir
        .file_name()
        .unwrap_or_default()
        .to_string_lossy();
    let version = app_dir.file_name().unwrap_or_default().to_string_lossy();
    version.starts_with("app-")
        && [
            "Discord",
            "DiscordPTB",
            "DiscordCanary",
            "DiscordDevelopment",
        ]
        .into_iter()
        .any(|edition| {
            folder.eq_ignore_ascii_case(edition)
                && name.eq_ignore_ascii_case(&format!("{edition}.exe"))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_server_process_path_before_exchanging_credentials() {
        let home = Path::new(r"C:\Users\Test\AppData\Local");
        assert!(allowed_client_path(
            Path::new(r"C:\Users\Test\AppData\Local\Discord\app-1.0.0\Discord.exe"),
            home
        ));
        assert!(!allowed_client_path(
            Path::new(r"C:\Downloads\Discord\app-1.0.0\Discord.exe"),
            home
        ));
        assert!(!allowed_client_path(
            Path::new(r"C:\Users\Test\AppData\Local\Discord\app-1.0.0\other.exe"),
            home
        ));
    }

    #[test]
    fn ipc_frames_are_little_endian_and_bounded() {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let (mut writer, mut reader) = tokio::io::duplex(64);
                write_frame(&mut writer, FRAME, b"example").await.unwrap();
                assert_eq!(reader.read_u32_le().await.unwrap(), FRAME);
                assert_eq!(reader.read_u32_le().await.unwrap(), 7);
                assert_eq!(reader.read_u8().await.unwrap(), b'e');
                writer.write_u32_le(FRAME).await.unwrap();
                writer.write_u32_le(MAX_PAYLOAD as u32 + 1).await.unwrap();
                let mut skipped = [0; 6];
                reader.read_exact(&mut skipped).await.unwrap();
                assert_eq!(
                    read_frame(&mut reader).await.unwrap_err().kind(),
                    io::ErrorKind::InvalidData
                );
            });
    }

    #[test]
    fn replies_to_ping_and_waits_for_the_matching_command_response() {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
            let (client, mut server) = tokio::io::duplex(8192);
            let mut session = Rpc::new(client);
            let client = async {
                let response = session.command(
                    "GET_SELECTED_VOICE_CHANNEL", None, json!({}), COMMAND_TIMEOUT
                ).await.unwrap();
                assert!(response.is_null());
                assert_eq!(session.observation.initial(&response), Some(Voice::Joining));
                let packet = session.next_json().await.unwrap();
                assert_eq!(session.observation.dispatch(&packet), Some(Voice::In));
                let packet = session.next_json().await.unwrap();
                assert_eq!(session.observation.dispatch(&packet), Some(Voice::Outside));
            };
            let server = async {
                let (op, payload) = read_frame(&mut server).await.unwrap();
                assert_eq!(op, FRAME);
                let request: Value = serde_json::from_slice(&payload).unwrap();
                let nonce = request.get("nonce").unwrap();
                write_frame(&mut server, PING, b"heartbeat").await.unwrap();
                assert_eq!(read_frame(&mut server).await.unwrap(), (PONG, b"heartbeat".to_vec()));

                for packet in [
                    json!({"cmd":"GET_SELECTED_VOICE_CHANNEL","nonce":"stale","data":{"id":"3"}}),
                    json!({"cmd":"DISPATCH","evt":CHANNEL_EVENT,"data":{"channel_id":"42"}}),
                    json!({"cmd":"GET_SELECTED_VOICE_CHANNEL","nonce":nonce,"data":null}),
                    json!({"cmd":"DISPATCH","evt":CONNECTION_EVENT,"data":{"state":"VOICE_CONNECTED"}}),
                    json!({"cmd":"DISPATCH","evt":CHANNEL_EVENT,"data":{"channel_id":null}}),
                ] {
                    write_frame(&mut server, FRAME, &serde_json::to_vec(&packet).unwrap()).await.unwrap();
                }
            };
            tokio::join!(client, server);
        });
    }

    #[test]
    #[ignore = "read-only probe; requires an already authorized Discord Desktop session"]
    fn real_authorized_discord_subscribes_and_reads_the_voice_snapshot() {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let grant = Tokens::load().ok().flatten().expect("local Discord grant");
                assert!(
                    !grant.needs_refresh(),
                    "the running Aeziol window must refresh this grant first"
                );
                let mut rpc = Rpc::new(open_discord().expect("Discord pipe"));
                rpc.handshake().await.expect("Discord READY");
                rpc.authenticate(&grant.access)
                    .await
                    .expect("read-only Discord scopes");
                let snapshot = rpc
                    .subscribe_and_snapshot()
                    .await
                    .expect("voice subscriptions and snapshot");
                println!("Authenticated Discord voice state: {snapshot:?}");
            });
    }

    #[test]
    #[ignore = "read-only probe; requires Discord Desktop running"]
    fn real_discord_pipe_accepts_handshake_without_authorization() {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                Rpc::new(open_discord().expect("Discord pipe"))
                    .handshake()
                    .await
                    .expect("Discord READY");
            });
    }
}
