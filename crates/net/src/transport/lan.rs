//! Zero-config LAN play: finding a host's relay on the local network,
//! trusting its key on first use, and starting a relay on this machine.
//!
//! A relay started for LAN play (`iw4l-master serve … --lan-ca ca.pem`)
//! answers a UDP broadcast on [`DISCOVERY_PORT`] with its QUIC port, its
//! certificate name and its CA certificate. The game shows each host it hears
//! with a short pairing code made from that certificate; the host's lobby
//! shows the same code. Choosing a host the first time saves its certificate
//! under `iw4l-artifacts/lan/trusted/`, and later sessions trust it without
//! asking. Anyone on the LAN can answer a broadcast, so the code is the check:
//! a different code means a different key.

use std::io::Write;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// UDP port the relay answers LAN discovery on (the QUIC relay is 4433, the
/// map share 4434).
pub const DISCOVERY_PORT: u16 = 4435;
/// The relay's QUIC port for LAN play.
pub const RELAY_PORT: u16 = 4433;
/// The name every LAN relay certificate carries.
pub const SERVER_NAME: &str = "iw4l-prod";
pub const QUERY: &[u8] = b"IW4L-LAN?1\n";
pub const ANSWER: &str = "IW4L-LAN!1\n";

/// One relay that answered the broadcast.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanHost {
    /// `ip:port` of its QUIC relay.
    pub address: String,
    pub server_name: String,
    /// The host's lobby name, or the relay's own name when it has none.
    pub name: String,
    /// The CA certificate (PEM) the relay's certificate is signed by.
    pub ca_pem: String,
    /// The pairing code for that certificate (`ABCD-EFGH`).
    pub code: String,
    /// The certificate is already saved as trusted on this machine.
    pub trusted: bool,
}

/// The LAN folder beside the game (`iw4l-artifacts/lan`), shared with the
/// macOS launcher. `IW4L_LAN_DIR` moves it (two test instances on one machine
/// with different keys).
pub fn lan_dir() -> PathBuf {
    std::env::var_os("IW4L_LAN_DIR")
        .filter(|dir| !dir.is_empty())
        .map_or_else(|| PathBuf::from("iw4l-artifacts/lan"), PathBuf::from)
}

/// This machine's own LAN CA and relay certificates (the launcher's folder).
pub fn own_ca_dir() -> PathBuf {
    lan_dir().join("ca")
}

fn trusted_dir() -> PathBuf {
    lan_dir().join("trusted")
}

/// The pairing code of the first certificate in `pem`: the first 40 bits of
/// its SHA-256, in Crockford base32, as `ABCD-EFGH`.
pub fn pairing_code(pem: &str) -> Option<String> {
    let der = rustls_pemfile::certs(&mut pem.as_bytes()).next()?.ok()?;
    let digest = ring::digest::digest(&ring::digest::SHA256, der.as_ref());
    let bytes = &digest.as_ref()[..5];
    let mut bits: u64 = 0;
    for byte in bytes {
        bits = (bits << 8) | u64::from(*byte);
    }
    const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    let chars: String = (0..8)
        .rev()
        .map(|i| ALPHABET[((bits >> (i * 5)) & 31) as usize] as char)
        .collect();
    Some(format!("{}-{}", &chars[..4], &chars[4..]))
}

fn trusted_path(code: &str) -> PathBuf {
    trusted_dir().join(format!("{}.pem", code.replace('-', "")))
}

/// The saved certificate for `pem`, when this machine trusts it: one chosen
/// before, or this machine's own LAN key.
pub fn trusted_ca_path(pem: &str) -> Option<PathBuf> {
    let code = pairing_code(pem)?;
    let own = own_ca_dir().join("ca.pem");
    if std::fs::read_to_string(&own).is_ok_and(|mine| pairing_code(&mine).as_deref() == Some(&code))
    {
        return Some(own);
    }
    let path = trusted_path(&code);
    let saved = std::fs::read_to_string(&path).ok()?;
    (pairing_code(&saved).as_deref() == Some(code.as_str())).then_some(path)
}

/// Saves `pem` as trusted and returns where.
pub fn trust(pem: &str) -> std::io::Result<PathBuf> {
    if let Some(path) = trusted_ca_path(pem) {
        return Ok(path);
    }
    let code = pairing_code(pem)
        .ok_or_else(|| std::io::Error::other("the host sent no certificate"))?;
    std::fs::create_dir_all(trusted_dir())?;
    let path = trusted_path(&code);
    let mut file = std::fs::File::create(&path)?;
    file.write_all(pem.as_bytes())?;
    Ok(path)
}

/// Parses a relay's discovery answer from `from`.
pub fn parse_answer(from: SocketAddr, body: &[u8]) -> Option<LanHost> {
    let text = std::str::from_utf8(body).ok()?;
    let rest = text.strip_prefix(ANSWER)?;
    let (head, pem) = rest.split_once("\n\n")?;
    let mut port = None;
    let mut server_name = SERVER_NAME.to_owned();
    let mut name = String::new();
    for line in head.lines() {
        match line.split_once('=') {
            Some(("port", value)) => port = value.parse::<u16>().ok(),
            Some(("server_name", value)) => server_name = value.to_owned(),
            Some(("name", value)) => name = value.chars().take(48).collect(),
            _ => {}
        }
    }
    let code = pairing_code(pem)?;
    let address = SocketAddr::new(from.ip(), port?).to_string();
    Some(LanHost {
        address,
        server_name,
        name: if name.trim().is_empty() {
            "LAN host".to_owned()
        } else {
            name
        },
        trusted: trusted_ca_path(pem).is_some(),
        ca_pem: pem.to_owned(),
        code,
    })
}

/// Broadcast addresses to ask: every IPv4 interface's own broadcast, the
/// all-ones broadcast, and loopback (a relay on this machine).
fn broadcast_targets() -> Vec<SocketAddr> {
    let mut targets = vec![
        SocketAddr::from((Ipv4Addr::BROADCAST, DISCOVERY_PORT)),
        SocketAddr::from((Ipv4Addr::LOCALHOST, DISCOVERY_PORT)),
    ];
    #[cfg(unix)]
    // SAFETY: getifaddrs fills a list we only read and then free.
    unsafe {
        let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut list) == 0 {
            let mut it = list;
            while !it.is_null() {
                let entry = &*it;
                it = entry.ifa_next;
                let up = entry.ifa_flags & (libc::IFF_UP as u32) != 0;
                let can = entry.ifa_flags & (libc::IFF_BROADCAST as u32) != 0;
                if !up || !can || entry.ifa_addr.is_null() || entry.ifa_netmask.is_null() {
                    continue;
                }
                if i32::from((*entry.ifa_addr).sa_family) != libc::AF_INET {
                    continue;
                }
                let addr = &*(entry.ifa_addr as *const libc::sockaddr_in);
                let mask = &*(entry.ifa_netmask as *const libc::sockaddr_in);
                let ip = u32::from_be(addr.sin_addr.s_addr);
                let mask = u32::from_be(mask.sin_addr.s_addr);
                let broadcast = Ipv4Addr::from(ip | !mask);
                let target = SocketAddr::from((broadcast, DISCOVERY_PORT));
                if !targets.contains(&target) {
                    targets.push(target);
                }
            }
            libc::freeifaddrs(list);
        }
    }
    targets
}

/// Asks the local network for LAN relays and waits `wait` for answers. A
/// relay heard on several addresses is listed once (loopback first, so a
/// relay on this machine is reached directly).
pub fn discover(wait: Duration) -> std::io::Result<Vec<LanHost>> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    socket.set_broadcast(true)?;
    for target in broadcast_targets() {
        let _ = socket.send_to(QUERY, target);
    }
    let until = Instant::now() + wait;
    let mut hosts: Vec<LanHost> = Vec::new();
    let mut buffer = vec![0u8; 8192];
    loop {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        socket.set_read_timeout(Some(left))?;
        let Ok((len, from)) = socket.recv_from(&mut buffer) else {
            break;
        };
        let Some(host) = parse_answer(from, &buffer[..len]) else {
            continue;
        };
        match hosts.iter_mut().find(|known| known.code == host.code) {
            Some(known) => {
                if from.ip().is_loopback() {
                    *known = host;
                }
            }
            None => hosts.push(host),
        }
    }
    hosts.sort_by(|a, b| a.name.cmp(&b.name).then(a.address.cmp(&b.address)));
    Ok(hosts)
}

/// The pairing code of this machine's LAN key, when it has one.
pub fn own_code() -> Option<String> {
    pairing_code(&std::fs::read_to_string(own_ca_dir().join("ca.pem")).ok()?)
}

fn run_openssl(dir: &Path, args: &[&str]) -> Result<(), String> {
    let output = Command::new("openssl")
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("openssl: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

/// Makes this machine's LAN CA and relay certificate once, the same files the
/// macOS launcher makes (`ca.key`, `ca.pem`, `server.key`, `server.pem`).
pub fn ensure_certs() -> Result<PathBuf, String> {
    let dir = own_ca_dir();
    let names = ["ca.key", "ca.pem", "server.key", "server.pem"];
    let have = names.iter().filter(|name| dir.join(name).exists()).count();
    if have == names.len() {
        return Ok(dir);
    }
    if have != 0 {
        return Err(format!(
            "{} holds only some of its keys. Move it aside to make new ones.",
            dir.display()
        ));
    }
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    std::fs::write(
        dir.join("server.ext"),
        "basicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature,keyEncipherment\n\
         extendedKeyUsage=serverAuth\nsubjectAltName=DNS:iw4l-prod,DNS:iw4l-dev\n",
    )
    .map_err(|error| error.to_string())?;
    let steps: [&[&str]; 5] = [
        &["genpkey", "-algorithm", "RSA", "-pkeyopt", "rsa_keygen_bits:3072", "-out", "ca.key"],
        &["req", "-x509", "-new", "-sha256", "-days", "3650", "-key", "ca.key", "-out", "ca.pem",
          "-subj", "/CN=jmod LAN CA"],
        &["genpkey", "-algorithm", "RSA", "-pkeyopt", "rsa_keygen_bits:3072", "-out", "server.key"],
        &["req", "-new", "-key", "server.key", "-out", "server.csr", "-subj", "/CN=iw4l-prod"],
        &["x509", "-req", "-sha256", "-days", "825", "-in", "server.csr", "-CA", "ca.pem",
          "-CAkey", "ca.key", "-CAserial", "ca.srl", "-CAcreateserial", "-extfile", "server.ext",
          "-out", "server.pem"],
    ];
    for step in steps {
        run_openssl(&dir, step)?;
    }
    for leftover in ["server.csr", "server.ext"] {
        let _ = std::fs::remove_file(dir.join(leftover));
    }
    #[cfg(unix)]
    for key in ["ca.key", "server.key"] {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir.join(key), std::fs::Permissions::from_mode(0o600));
    }
    Ok(dir)
}

fn relay_port_taken() -> bool {
    UdpSocket::bind((Ipv4Addr::UNSPECIFIED, RELAY_PORT)).is_err()
}

fn discovery_answered_locally() -> bool {
    let Ok(socket) = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)) else {
        return false;
    };
    let _ = socket.set_read_timeout(Some(Duration::from_millis(300)));
    if socket
        .send_to(QUERY, (Ipv4Addr::LOCALHOST, DISCOVERY_PORT))
        .is_err()
    {
        return false;
    }
    let mut buffer = [0u8; 8192];
    socket
        .recv_from(&mut buffer)
        .is_ok_and(|(len, _)| buffer[..len].starts_with(ANSWER.as_bytes()))
}

static RELAY: Mutex<Option<Child>> = Mutex::new(None);

fn master_binary() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let name = if cfg!(windows) { "iw4l-master.exe" } else { "iw4l-master" };
    let path = exe.parent()?.join(name);
    path.exists().then_some(path)
}

/// A LAN relay on this machine for hosting: the one already running (the
/// launcher's), or a new `iw4l-master` beside the game that stops when the
/// game does. Returns the relay's address and this machine's CA.
pub fn ensure_relay() -> Result<(String, PathBuf), String> {
    let dir = ensure_certs()?;
    let ca = dir.join("ca.pem");
    let address = format!("127.0.0.1:{RELAY_PORT}");
    let mut relay = RELAY.lock().expect("lan relay poisoned");
    if let Some(child) = relay.as_mut()
        && child.try_wait().ok().flatten().is_none()
    {
        return Ok((address, ca));
    }
    if relay_port_taken() {
        if !discovery_answered_locally() {
            diag::warn!(
                Net,
                "LAN relay: port {RELAY_PORT} is in use by a relay without LAN discovery; \
                 joiners must type this machine's address"
            );
        }
        return Ok((address, ca));
    }
    let binary = master_binary().ok_or("LAN hosting needs iw4l-master beside the game")?;
    std::fs::create_dir_all("iw4l-artifacts/logs").ok();
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("iw4l-artifacts/logs/lan-master.log")
        .map_err(|error| error.to_string())?;
    let child = Command::new(&binary)
        .arg("serve")
        .args(["--bind", &format!("0.0.0.0:{RELAY_PORT}")])
        .arg("--cert")
        .arg(dir.join("server.pem"))
        .arg("--key")
        .arg(dir.join("server.key"))
        .arg("--lan-ca")
        .arg(&ca)
        .args(["--parent-pid", &std::process::id().to_string()])
        .stdin(Stdio::null())
        .stdout(log.try_clone().map_err(|error| error.to_string())?)
        .stderr(log)
        .spawn()
        .map_err(|error| format!("{}: {error}", binary.display()))?;
    diag::info!(Net, "LAN relay started pid={} on port {RELAY_PORT}", child.id());
    *relay = Some(child);
    drop(relay);
    let until = Instant::now() + Duration::from_secs(3);
    while Instant::now() < until && !relay_port_taken() {
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok((address, ca))
}

/// Stops the relay this game started, if any (at quit).
pub fn stop_relay() {
    if let Ok(mut relay) = RELAY.lock()
        && let Some(mut child) = relay.take()
    {
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// True for an address on this machine or a private network.
pub fn is_local_address(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.is_private() || ip.is_loopback() || ip.is_link_local(),
        IpAddr::V6(ip) => ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local(),
    }
}

/// The LAN game this process is in, for the map share (which otherwise reads
/// the launcher's environment variables).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanSession {
    pub hosting: bool,
    /// The relay's `ip:port`.
    pub relay: String,
    pub server_name: String,
    /// The host's CA certificate (a joiner's trusted copy, or the host's own).
    pub ca: PathBuf,
}

static SESSION: Mutex<Option<LanSession>> = Mutex::new(None);
static HOSTED_CODE: Mutex<Option<String>> = Mutex::new(None);

pub fn set_session(session: Option<LanSession>) {
    *SESSION.lock().expect("lan session poisoned") = session;
}

pub fn session() -> Option<LanSession> {
    SESSION.lock().expect("lan session poisoned").clone()
}

/// Notes the relay this game hosts on: when it is on this machine or the LAN
/// and trusts a CA file, the lobby shows that CA's pairing code.
pub fn note_hosting(address: &str, ca: Option<&Path>) {
    let local = address
        .parse::<SocketAddr>()
        .is_ok_and(|address| is_local_address(address.ip()));
    let code = ca
        .filter(|_| local)
        .and_then(|ca| std::fs::read_to_string(ca).ok())
        .and_then(|pem| pairing_code(&pem));
    *HOSTED_CODE.lock().expect("hosted code poisoned") = code;
}

/// The pairing code joiners see for the LAN game this machine hosts.
pub fn hosted_code() -> Option<String> {
    HOSTED_CODE.lock().expect("hosted code poisoned").clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    // A throwaway self-signed certificate, only for the code's shape.
    const PEM: &str = "-----BEGIN CERTIFICATE-----\nMIIBZDCCAQqgAwIBAgIUIUXoFNAnuqNDpjA8Er4pu/c3dZAwCgYIKoZIzj0EAwIw\nGDEWMBQGA1UEAwwNam1vZC1sYW4tdGVzdDAeFw0yNjEyMDYyMTQ3MDBaFw0zNjEy\nMDMyMTQ3MDBaMBgxFjAUBgNVBAMMDWptb2QtbGFuLXRlc3QwWTATBgcqhkjOPQIB\nBggqhkjOPQMBBwNCAARvpd6ykZ4xmHw3Wo8GyZxFIXc1Zne+038iXGW7SbNHYEYg\nTLtrLE9oj7wbJhMQvmqONCKysWnS0UzhPqKSrgctozIwMDAdBgNVHQ4EFgQU+hW3\nDGYG/gm7J84pituJoHn5XPcwDwYDVR0TAQH/BAUwAwEB/zAKBggqhkjOPQQDAgNI\nADBFAiEAmcc7HBX+YDv8U1J6uC0IgxFNgGdoBBA9GojgdGhPY+sCICmACr6JzYGg\nxqWYLkw9zX4IbyebbeP2vC3KDstLihU2\n-----END CERTIFICATE-----\n";

    #[test]
    fn a_pairing_code_is_eight_base32_characters() {
        let code = pairing_code(PEM).expect("code");
        assert_eq!(code.len(), 9);
        assert_eq!(&code[4..5], "-");
        assert!(code.chars().all(|c| c == '-' || c.is_ascii_alphanumeric()));
        assert_eq!(pairing_code(PEM), Some(code));
        assert_eq!(pairing_code("no certificate"), None);
    }

    #[test]
    fn an_answer_names_the_relay_at_the_sender_address() {
        let body = format!("{ANSWER}port=4433\nserver_name=iw4l-prod\nname=Jack's game\n\n{PEM}");
        let from: SocketAddr = "192.168.1.211:4435".parse().unwrap();
        let host = parse_answer(from, body.as_bytes()).expect("answer");
        assert_eq!(host.address, "192.168.1.211:4433");
        assert_eq!(host.name, "Jack's game");
        assert_eq!(host.server_name, "iw4l-prod");
        assert!(parse_answer(from, b"IW4L-LAN!1\nport=4433\n\nnot pem").is_none());
        assert!(parse_answer(from, b"hello").is_none());
    }
}
