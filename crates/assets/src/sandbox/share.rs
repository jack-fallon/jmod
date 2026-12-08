//! Authenticated transfer of the host's map snapshot for the current match.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::layout::SandboxMap;
use frame::{LocalLoadKey, MatchKey};
use rustls::{
    ClientConfig, ClientConnection, RootCertStore, ServerConfig, ServerConnection, StreamOwned,
};

pub const SHARE_PORT: u16 = 4434;
const MAX_MAP_BYTES: usize = 16 * 1024 * 1024;

struct PublishedMap {
    load_key: LocalLoadKey,
    name: String,
    bytes: Option<Arc<[u8]>>,
}

struct MapPublication {
    staged: Option<PublishedMap>,
    active: Option<PublishedMap>,
}

static MAP: Mutex<MapPublication> = Mutex::new(MapPublication {
    staged: None,
    active: None,
});

/// A LAN game the menu set up (no launcher environment): the relay's
/// address, its certificate name and the CA that signs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanShare {
    pub hosting: bool,
    pub relay: String,
    pub server_name: String,
    pub ca: PathBuf,
}

static LAN: Mutex<Option<LanShare>> = Mutex::new(None);

/// Sets the LAN game the menu joined or hosts (None when it left).
pub fn set_lan(lan: Option<LanShare>) {
    let mut current = LAN.lock().unwrap();
    if *current != lan {
        *current = lan;
    }
}

fn lan() -> Option<LanShare> {
    LAN.lock().unwrap().clone()
}

pub(crate) fn hosting() -> bool {
    std::env::var_os("IW4L_LOCAL_DRAFT").is_none()
        && ((std::env::var_os("IW4L_MASTER_HOST_NAME").is_some()
            && std::env::var_os("IW4L_MASTER_CA_CERT").is_some())
            || lan().is_some_and(|lan| lan.hosting))
}

fn host_ca() -> Option<PathBuf> {
    match lan() {
        Some(lan) if lan.hosting => Some(lan.ca),
        _ => std::env::var_os("IW4L_MASTER_CA_CERT").map(PathBuf::from),
    }
}

pub(crate) fn stage(
    load_key: LocalLoadKey,
    name: String,
    map: Option<&SandboxMap>,
) -> Result<(), String> {
    let mut publication = MAP.lock().unwrap();
    publication.staged = None;
    let bytes = map
        .map(serde_json::to_vec)
        .transpose()
        .map_err(|error| error.to_string())?;
    if bytes
        .as_ref()
        .is_some_and(|body| body.len() > MAX_MAP_BYTES)
    {
        return Err("Map exceeds the LAN sharing limit of 16 MiB".into());
    }
    publication.staged = Some(PublishedMap {
        load_key,
        name,
        bytes: bytes.map(Arc::from),
    });
    Ok(())
}

/// A host loads locally first, then the master assigns the installed revision its epoch.
pub fn bind_installed_match(key: MatchKey, request_id: u64) {
    let mut publication = MAP.lock().unwrap();
    if publication
        .active
        .as_ref()
        .is_some_and(|map| map.load_key.match_key == key)
        || !publication
            .staged
            .as_ref()
            .is_some_and(|map| map.load_key.local_load_request_id == request_id)
    {
        return;
    }
    let mut map = publication.staged.take().unwrap();
    map.load_key.match_key = key;
    publication.active = Some(map);
}

fn guest_host() -> Option<(String, String, PathBuf)> {
    if hosting() || std::env::var_os("IW4L_LOCAL_DRAFT").is_some() {
        return None;
    }
    let lan = lan().filter(|lan| !lan.hosting);
    let address = match &lan {
        Some(lan) => lan.relay.clone(),
        None => std::env::var("IW4L_MASTER_ADDR").ok()?,
    };
    let (host, _) = address.rsplit_once(':')?;
    let host = host.trim_matches(['[', ']']);
    let local = match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(ip)) => ip.is_private() || ip.is_loopback() || ip.is_link_local(),
        Ok(std::net::IpAddr::V6(ip)) => {
            ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local()
        }
        Err(_) => host.ends_with(".local"),
    };
    if !local {
        return None;
    }
    match lan {
        Some(lan) => Some((host.to_owned(), lan.server_name, lan.ca)),
        None => Some((
            host.to_owned(),
            std::env::var("IW4L_MASTER_SERVER_NAME").ok()?,
            std::env::var_os("IW4L_MASTER_CA_CERT")?.into(),
        )),
    }
}

fn certificates(path: &Path) -> io::Result<Vec<rustls::pki_types::CertificateDer<'static>>> {
    rustls_pemfile::certs(&mut BufReader::new(std::fs::File::open(path)?)).collect()
}

pub(crate) fn serve_if_hosting() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    if hosting() {
        STARTED.call_once(|| {
            if let Err(error) = start_server() {
                diag::warn!(World, "LAN map sharing: {error}");
            }
        });
    }
}

fn start_server() -> Result<(), Box<dyn std::error::Error>> {
    let ca = host_ca().ok_or("Missing LAN key")?;
    let certs = certificates(&ca.with_file_name("server.pem"))?;
    let key = rustls_pemfile::private_key(&mut BufReader::new(std::fs::File::open(
        ca.with_file_name("server.key"),
    )?))?
    .ok_or("Missing LAN server private key")?;
    let config = Arc::new(
        ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(certs, key)?,
    );
    let listener = bind_listener()?;
    std::thread::Builder::new()
        .name("LAN map share".into())
        .spawn(move || {
            for socket in listener.incoming().flatten() {
                let deadline = Instant::now() + Duration::from_secs(3);
                let Ok(connection) = ServerConnection::new(config.clone()) else {
                    continue;
                };
                let mut stream = StreamOwned::new(
                    connection,
                    DeadlineSocket {
                        socket,
                        deadline,
                        progress: None,
                    },
                );
                let _ = answer(&mut stream);
            }
        })?;
    Ok(())
}

fn bind_listener() -> io::Result<TcpListener> {
    use socket2::{Domain, Protocol, Socket, Type};
    let dual_stack = || -> io::Result<TcpListener> {
        let socket = Socket::new(Domain::IPV6, Type::STREAM, Some(Protocol::TCP))?;
        socket.set_only_v6(false)?;
        socket.bind(&std::net::SocketAddr::from(([0; 8], SHARE_PORT)).into())?;
        socket.listen(32)?;
        Ok(socket.into())
    };
    dual_stack().or_else(|_| TcpListener::bind(("0.0.0.0", SHARE_PORT)))
}

fn route(key: MatchKey, name: &str) -> String {
    let session: String = key
        .session_id
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("{session}/{}/{name}\n", key.match_epoch)
}

fn answer(stream: &mut (impl Read + Write)) -> io::Result<()> {
    let mut request = String::new();
    BufReader::new((&mut *stream).take(160)).read_line(&mut request)?;
    let published = {
        let map = MAP.lock().unwrap();
        map.active
            .as_ref()
            .filter(|map| request == route(map.load_key.match_key, &map.name))
            .map(|map| map.bytes.clone())
    };
    match published {
        None => stream.write_all(&[0]),
        Some(None) => stream.write_all(&[1]),
        Some(Some(bytes)) => {
            stream.write_all(&[2])?;
            stream.write_all(&(bytes.len() as u32).to_be_bytes())?;
            stream.write_all(&bytes)
        }
    }
}

/// Outer None means a local load. Inner None means the host has no retail edits.
pub(crate) fn fetch_for_match(
    key: MatchKey,
    name: &str,
    progress: &crate::LoadProgress,
) -> Result<Option<Option<SandboxMap>>, String> {
    let Some((host, server_name, ca)) = guest_host().filter(|_| !key.is_none()) else {
        return Ok(None);
    };
    if name.len() > 96
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    {
        return Err(format!("Invalid LAN map name: {name}"));
    }
    fetch(key, name, &host, server_name, &ca, progress)
        .map(Some)
        .map_err(|error| format!("Could not load the host’s map {name}: {error}"))
}

fn fetch(
    key: MatchKey,
    name: &str,
    host: &str,
    server_name: String,
    ca: &Path,
    progress: &crate::LoadProgress,
) -> Result<Option<SandboxMap>, Box<dyn std::error::Error>> {
    // Each try gets 10 s to connect and answer. A host that answers "still
    // loading" (a slower machine that started the match moments ago) is
    // waited for, up to five minutes.
    let attempt = || Instant::now() + Duration::from_secs(10);
    let give_up = Instant::now() + Duration::from_secs(300);
    let deadline = attempt();
    let mut roots = RootCertStore::empty();
    for cert in certificates(ca)? {
        roots.add(cert)?;
    }
    let config = Arc::new(
        ClientConfig::builder()
            .with_root_certificates(roots)
            .with_no_client_auth(),
    );
    let server_name = rustls::pki_types::ServerName::try_from(server_name)?;
    let addresses = resolve_host(host, deadline, progress)?;
    let request = route(key, name);
    loop {
        let deadline = attempt();
        let socket = connect(&addresses, deadline, progress)?;
        let connection = ClientConnection::new(config.clone(), server_name.clone())?;
        let mut stream = StreamOwned::new(
            connection,
            DeadlineSocket {
                socket,
                deadline,
                progress: Some(progress),
            },
        );
        stream.write_all(request.as_bytes())?;
        match read_reply(&mut stream)? {
            Reply::Waiting => {
                if Instant::now() > give_up {
                    return Err("the host had not finished loading after 5 minutes".into());
                }
                time_left(give_up, Some(progress))?;
                std::thread::sleep(Duration::from_millis(250));
            }
            Reply::Original => return Ok(None),
            Reply::Map(map) => return Ok(Some(map)),
        }
    }
}

fn resolve_host(
    host: &str,
    deadline: Instant,
    progress: &crate::LoadProgress,
) -> io::Result<Vec<SocketAddr>> {
    if let Ok(ip) = host.parse::<IpAddr>() {
        return Ok(vec![SocketAddr::new(ip, SHARE_PORT)]);
    }
    let (send, receive) = std::sync::mpsc::sync_channel(1);
    let host = host.to_owned();
    std::thread::Builder::new()
        .name("LAN map DNS".into())
        .spawn(move || {
            let result = (host, SHARE_PORT)
                .to_socket_addrs()
                .map(|addresses| addresses.collect());
            let _ = send.send(result);
        })?;
    loop {
        let remaining = time_left(deadline, Some(progress))?;
        match receive.recv_timeout(remaining.min(Duration::from_millis(100))) {
            Ok(result) => return result,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                return Err(io::Error::other("LAN host lookup stopped"));
            }
        }
    }
}

fn connect(
    addresses: &[SocketAddr],
    deadline: Instant,
    progress: &crate::LoadProgress,
) -> io::Result<TcpStream> {
    let mut last = io::Error::new(io::ErrorKind::NotFound, "LAN host address not found");
    for address in addresses {
        let remaining = time_left(deadline, Some(progress))?;
        match TcpStream::connect_timeout(address, remaining.min(Duration::from_secs(2))) {
            Ok(socket) => return Ok(socket),
            Err(error) => last = error,
        }
    }
    Err(last)
}

enum Reply {
    Waiting,
    Original,
    Map(SandboxMap),
}

fn read_reply(stream: &mut impl Read) -> io::Result<Reply> {
    let mut status = [0];
    stream.read_exact(&mut status)?;
    match status[0] {
        0 => Ok(Reply::Waiting),
        1 => Ok(Reply::Original),
        2 => {
            let mut length = [0; 4];
            stream.read_exact(&mut length)?;
            let length = u32::from_be_bytes(length) as usize;
            if length > MAX_MAP_BYTES {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "LAN map exceeds 16 MiB",
                ));
            }
            let mut bytes = vec![0; length];
            stream.read_exact(&mut bytes)?;
            serde_json::from_slice(&bytes)
                .map(Reply::Map)
                .map_err(io::Error::other)
        }
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Unknown LAN map response",
        )),
    }
}

struct DeadlineSocket<'a> {
    socket: TcpStream,
    deadline: Instant,
    progress: Option<&'a crate::LoadProgress>,
}

fn time_left(deadline: Instant, progress: Option<&crate::LoadProgress>) -> io::Result<Duration> {
    if progress.is_some_and(crate::LoadProgress::is_canceled) {
        return Err(io::Error::other("Map load canceled"));
    }
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "LAN map transfer timed out",
        ));
    }
    Ok(remaining)
}

impl Read for DeadlineSocket<'_> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        self.socket
            .set_read_timeout(Some(time_left(self.deadline, self.progress)?))?;
        self.socket.read(bytes)
    }
}

impl Write for DeadlineSocket<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.socket
            .set_write_timeout(Some(time_left(self.deadline, self.progress)?))?;
        self.socket.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.socket.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_complete_map_and_rejects_a_truncated_payload() {
        let map = SandboxMap {
            title: "shared".into(),
            ..Default::default()
        };
        let payload = serde_json::to_vec(&map).unwrap();
        let mut bytes = vec![2];
        bytes.extend((payload.len() as u32).to_be_bytes());
        bytes.extend(payload);
        assert!(
            matches!(read_reply(&mut bytes.as_slice()), Ok(Reply::Map(got)) if got.title == map.title)
        );
        bytes.pop();
        assert_eq!(
            read_reply(&mut bytes.as_slice()).err().unwrap().kind(),
            io::ErrorKind::UnexpectedEof
        );
    }

    #[test]
    fn a_staged_rebuild_is_visible_only_through_the_new_match_epoch() {
        let first = MatchKey::new([7; 16], 1);
        let second = MatchKey::new([7; 16], 2);
        let name = "test";
        let load = |request_id| LocalLoadKey::from_request(request_id, MatchKey::NONE, 1);
        let map = |title: &str| SandboxMap {
            title: title.into(),
            ..Default::default()
        };
        let request = |key| {
            let line = route(key, name).into_bytes();
            let length = line.len();
            let mut stream = io::Cursor::new(line);
            answer(&mut stream).unwrap();
            read_reply(&mut &stream.get_ref()[length..]).unwrap()
        };

        stage(load(0), name.into(), Some(&map("initial"))).unwrap();
        bind_installed_match(first, 0);
        stage(load(1), name.into(), Some(&map("rebuilt"))).unwrap();
        bind_installed_match(first, 1);
        assert!(matches!(request(first), Reply::Map(map) if map.title == "initial"));
        bind_installed_match(second, 0);
        assert!(matches!(request(second), Reply::Waiting));
        bind_installed_match(second, 1);
        assert!(matches!(request(second), Reply::Map(map) if map.title == "rebuilt"));
        assert!(matches!(request(first), Reply::Waiting));
    }
}
